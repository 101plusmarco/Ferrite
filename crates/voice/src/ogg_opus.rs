//! Decode a whole Ogg Opus file to 48 kHz PCM: Discord serves many soundboard
//! sounds this way, and rodio's decoders have no Opus. Ogg pages are parsed
//! here (no checksum check: the file comes over TLS from Discord's CDN) and
//! the packets go through the same libopus the calls use.

use opus2::{Application, Bitrate, Channels, Decoder, Encoder};

/// Longest sound we decode (Discord caps soundboard sounds at 5.2 s).
const MAX_SECONDS: usize = 8;

/// Standard Ogg CRC-32 (polynomial 0x04C11DB7, MSB-first, init 0, no final xor).
fn ogg_crc32(data: &[u8]) -> u32 {
    let mut crc = 0u32;
    for &byte in data {
        crc ^= u32::from(byte) << 24;
        for _ in 0..8 {
            if crc & 0x8000_0000 != 0 {
                crc = (crc << 1) ^ 0x04C1_1DB7;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// Build one RFC 3533 Ogg page with valid lacing table and CRC-32.
fn build_ogg_page(header_type: u8, granule: u64, serial: u32, seq: u32, packets: &[&[u8]]) -> Vec<u8> {
    let mut segments = Vec::new();
    let mut body_len = 0usize;
    for pkt in packets {
        body_len += pkt.len();
        let mut rem = pkt.len();
        while rem >= 255 {
            segments.push(255u8);
            rem -= 255;
        }
        segments.push(rem as u8);
    }
    let mut page = Vec::with_capacity(27 + segments.len() + body_len);
    page.extend_from_slice(b"OggS");
    page.push(0); // stream_structure_version
    page.push(header_type);
    page.extend_from_slice(&granule.to_le_bytes());
    page.extend_from_slice(&serial.to_le_bytes());
    page.extend_from_slice(&seq.to_le_bytes());
    page.extend_from_slice(&0u32.to_le_bytes()); // CRC placeholder
    page.push(segments.len() as u8);
    page.extend_from_slice(&segments);
    for pkt in packets {
        page.extend_from_slice(pkt);
    }
    let crc = ogg_crc32(&page);
    page[22..26].copy_from_slice(&crc.to_le_bytes());
    page
}

/// Encode mono 48 kHz f32 PCM into an RFC 7845 Ogg Opus file for Discord voice messages.
pub fn encode_ogg_opus(pcm: &[f32]) -> Result<Vec<u8>, &'static str> {
    if pcm.is_empty() {
        return Err("Recording is empty");
    }
    let mut enc = Encoder::new(48_000, Channels::Mono, Application::Voip)
        .map_err(|_| "Could not start Opus encoder")?;
    let _ = enc.set_bitrate(Bitrate::Bits(48_000));
    let pre_skip = enc
        .get_lookahead()
        .unwrap_or(312)
        .clamp(0, u16::MAX as i32) as u16;

    let mut serial_bytes = [0u8; 4];
    let _ = getrandom::fill(&mut serial_bytes);
    let serial = u32::from_le_bytes(serial_bytes).max(1);

    // OpusHead (RFC 7845 section 5.1)
    let mut head = Vec::with_capacity(19);
    head.extend_from_slice(b"OpusHead");
    head.push(1); // version
    head.push(1); // channel count (mono)
    head.extend_from_slice(&pre_skip.to_le_bytes());
    head.extend_from_slice(&48_000u32.to_le_bytes());
    head.extend_from_slice(&0i16.to_le_bytes()); // output gain
    head.push(0); // channel mapping family

    // OpusTags (RFC 7845 section 5.2)
    let vendor = b"Ferrite";
    let mut tags = Vec::with_capacity(16 + vendor.len());
    tags.extend_from_slice(b"OpusTags");
    tags.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    tags.extend_from_slice(vendor);
    tags.extend_from_slice(&0u32.to_le_bytes()); // no comments

    let mut out = build_ogg_page(0x02, 0, serial, 0, &[&head]);
    out.extend_from_slice(&build_ogg_page(0x00, 0, serial, 1, &[&tags]));

    // Pad with pre_skip trailing silence so decoders recover all input samples after pre-skip.
    let total_samples = pcm.len() + usize::from(pre_skip);
    let frame_count = total_samples.div_ceil(960);
    let mut packets: Vec<Vec<u8>> = Vec::with_capacity(frame_count);
    let mut frame_buf = [0.0f32; 960];
    let mut pkt_buf = [0u8; 4000];
    for f in 0..frame_count {
        frame_buf.fill(0.0);
        let start = f * 960;
        if start < pcm.len() {
            let take = (pcm.len() - start).min(960);
            frame_buf[..take].copy_from_slice(&pcm[start..start + take]);
        }
        let n = enc
            .encode_float(&frame_buf, &mut pkt_buf)
            .map_err(|_| "Opus encoding failed")?;
        packets.push(pkt_buf[..n].to_vec());
    }

    // Group packets into ~1 s Ogg pages (staying within 255 lacing segments per page).
    let mut seq = 2u32;
    let mut idx = 0usize;
    let final_granule = pcm.len() as u64 + u64::from(pre_skip);
    while idx < packets.len() {
        let page_start = idx;
        let mut segs = 0usize;
        while idx < packets.len() && idx - page_start < 50 {
            let needed = packets[idx].len() / 255 + 1;
            if segs + needed > 255 {
                break;
            }
            segs += needed;
            idx += 1;
        }
        let is_last = idx == packets.len();
        let header_type = if is_last { 0x04 } else { 0x00 };
        let granule = if is_last {
            final_granule
        } else {
            (idx as u64) * 960
        };
        let refs: Vec<&[u8]> = packets[page_start..idx].iter().map(Vec::as_slice).collect();
        out.extend_from_slice(&build_ogg_page(header_type, granule, serial, seq, &refs));
        seq += 1;
    }

    Ok(out)
}

/// Downsample mono 48 kHz PCM into 1..=256 amplitude bytes (0..=255) for Discord's waveform field.
pub fn compute_waveform(pcm: &[f32]) -> Vec<u8> {
    if pcm.is_empty() {
        return vec![0];
    }
    let secs = pcm.len() as f64 / 48_000.0;
    let bars = ((secs * 12.0).round() as usize).clamp(16, 256).min(pcm.len());
    let mut rms = Vec::with_capacity(bars);
    for i in 0..bars {
        let start = (i * pcm.len()) / bars;
        let end = (((i + 1) * pcm.len()) / bars).max(start + 1).min(pcm.len());
        let slice = &pcm[start..end];
        let energy: f32 = slice.iter().map(|s| s * s).sum();
        rms.push((energy / slice.len() as f32).sqrt());
    }
    let peak = rms.iter().copied().fold(0.0f32, f32::max);
    let scale = 1.0 / peak.max(0.08);
    rms.into_iter()
        .map(|v| ((v * scale).powf(0.75).clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect()
}

/// `(channels, interleaved 48 kHz f32 samples)`, or None if this isn't an
/// Ogg Opus file we can play (one or two channels).
pub fn decode_ogg_opus(bytes: &[u8]) -> Option<(u16, Vec<f32>)> {
    decode_ogg_opus_max(bytes, MAX_SECONDS)
}

/// Same as [`decode_ogg_opus`], with a caller-chosen maximum duration in seconds
/// (used for voice messages, which can be minutes long).
pub fn decode_ogg_opus_max(bytes: &[u8], max_seconds: usize) -> Option<(u16, Vec<f32>)> {
    let packets = ogg_packets(bytes)?;
    let mut it = packets.into_iter();
    let head = it.next()?;
    if head.len() < 19 || &head[..8] != b"OpusHead" {
        return None;
    }
    let channels = head[9];
    let pre_skip = u16::from_le_bytes([head[10], head[11]]) as usize;
    let gain_db = i16::from_le_bytes([head[16], head[17]]) as f32 / 256.0;
    let (layout, n) = match channels {
        1 => (Channels::Mono, 1usize),
        2 => (Channels::Stereo, 2usize),
        _ => return None,
    };
    // OpusTags.
    let tags = it.next()?;
    if !tags.starts_with(b"OpusTags") {
        return None;
    }
    let mut decoder = Decoder::new(48_000, layout).ok()?;
    let mut out = Vec::new();
    let mut buf = vec![0f32; 5760 * n];
    for packet in it {
        if packet.is_empty() {
            continue;
        }
        let frames = decoder.decode_float(&packet, &mut buf, false).ok()?;
        out.extend_from_slice(&buf[..frames * n]);
        if out.len() > max_seconds * 48_000 * n {
            break;
        }
    }
    let skip = (pre_skip * n).min(out.len());
    out.drain(..skip);
    if gain_db != 0.0 {
        let g = 10f32.powf(gain_db / 20.0);
        out.iter_mut().for_each(|s| *s *= g);
    }
    Some((channels as u16, out))
}

/// The packets of the first logical stream in an Ogg file.
fn ogg_packets(bytes: &[u8]) -> Option<Vec<Vec<u8>>> {
    let mut packets = Vec::new();
    let mut current = Vec::new();
    let mut pos = 0usize;
    let mut serial: Option<u32> = None;
    while pos + 27 <= bytes.len() {
        if &bytes[pos..pos + 4] != b"OggS" {
            return if packets.is_empty() { None } else { Some(packets) };
        }
        let page_serial = u32::from_le_bytes(bytes[pos + 14..pos + 18].try_into().ok()?);
        let segments = bytes[pos + 26] as usize;
        let table = pos + 27;
        let mut data = table + segments;
        if data > bytes.len() {
            break;
        }
        let ours = *serial.get_or_insert(page_serial) == page_serial;
        for i in 0..segments {
            let len = bytes[table + i] as usize;
            let end = (data + len).min(bytes.len());
            if ours {
                current.extend_from_slice(&bytes[data..end]);
                if len < 255 {
                    packets.push(std::mem::take(&mut current));
                }
            }
            data = end;
        }
        pos = data;
    }
    (!packets.is_empty()).then_some(packets)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One Ogg page holding `packets` (each under 255 bytes).
    fn page(serial: u32, seq: u32, packets: &[&[u8]]) -> Vec<u8> {
        let mut p = b"OggS".to_vec();
        p.push(0);
        p.push(if seq == 0 { 2 } else { 0 });
        p.extend_from_slice(&0u64.to_le_bytes());
        p.extend_from_slice(&serial.to_le_bytes());
        p.extend_from_slice(&seq.to_le_bytes());
        p.extend_from_slice(&0u32.to_le_bytes());
        p.push(packets.len() as u8);
        for pk in packets {
            p.push(pk.len() as u8);
        }
        for pk in packets {
            p.extend_from_slice(pk);
        }
        p
    }

    #[test]
    fn decodes_an_encoded_ogg_opus_stream() {
        // 100 ms of a 440 Hz tone, encoded with the same libopus.
        let mut enc = opus2::Encoder::new(48_000, Channels::Mono, opus2::Application::Audio).unwrap();
        let mut head = b"OpusHead".to_vec();
        head.extend_from_slice(&[1, 1]);
        head.extend_from_slice(&312u16.to_le_bytes());
        head.extend_from_slice(&48_000u32.to_le_bytes());
        head.extend_from_slice(&0i16.to_le_bytes());
        head.push(0);
        let mut file = page(7, 0, &[&head]);
        file.extend(page(7, 1, &[b"OpusTags\0\0\0\0\0\0\0\0"]));
        let mut seq = 2;
        for f in 0..5 {
            let pcm: Vec<f32> = (0..960).map(|i| ((f * 960 + i) as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5).collect();
            let mut packet = vec![0u8; 250];
            let n = enc.encode_float(&pcm, &mut packet).unwrap();
            packet.truncate(n);
            file.extend(page(7, seq, &[&packet]));
            seq += 1;
        }
        let (channels, pcm) = decode_ogg_opus(&file).expect("decodes");
        assert_eq!(channels, 1);
        assert_eq!(pcm.len(), 5 * 960 - 312);
        assert!(pcm.iter().any(|s| s.abs() > 0.2), "the tone survives");
        assert!(decode_ogg_opus(b"ID3\x03 not ogg").is_none());
    }

    #[test]
    fn encodes_and_decodes_voice_message_with_valid_crc() {
        // 1.25 s of 440 Hz tone
        let n = 60_000usize;
        let input: Vec<f32> = (0..n)
            .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.4)
            .collect();
        let ogg = encode_ogg_opus(&input).expect("encodes");
        assert!(ogg.starts_with(b"OggS"));

        // Verify every page's CRC-32 and check BOS + EOS flags.
        let mut pos = 0usize;
        let mut pages = 0usize;
        let mut saw_bos = false;
        let mut saw_eos = false;
        while pos < ogg.len() {
            assert_eq!(&ogg[pos..pos + 4], b"OggS");
            let flags = ogg[pos + 5];
            if flags & 0x02 != 0 {
                saw_bos = true;
            }
            if flags & 0x04 != 0 {
                saw_eos = true;
            }
            let segs = ogg[pos + 26] as usize;
            let body: usize = ogg[pos + 27..pos + 27 + segs].iter().map(|&b| usize::from(b)).sum();
            let page_len = 27 + segs + body;
            let mut copy = ogg[pos..pos + page_len].to_vec();
            let stored = u32::from_le_bytes(copy[22..26].try_into().unwrap());
            copy[22..26].fill(0);
            assert_eq!(stored, ogg_crc32(&copy), "page {pages} crc mismatch");
            pos += page_len;
            pages += 1;
        }
        assert!(saw_bos && saw_eos && pages >= 3);

        let (channels, decoded) = decode_ogg_opus(&ogg).expect("decodes");
        assert_eq!(channels, 1);
        assert!(decoded.len() >= n);
        assert!(decoded.iter().any(|s| s.abs() > 0.2));

        let wave = compute_waveform(&input);
        assert!((16..=256).contains(&wave.len()));
        assert!(wave.iter().any(|&v| v > 150));
    }
}
