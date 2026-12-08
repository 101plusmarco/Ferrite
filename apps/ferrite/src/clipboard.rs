//! Pasting into the message box like Discord: text goes into the box, and
//! files or a picture on the clipboard (a screenshot, "Copy image") become
//! uploads. egui itself only ever pastes text, and on Windows, Ctrl+V with no
//! text on the clipboard is reported as nothing at all, so the key is watched
//! here too. Elsewhere the vendored egui-winit reports it as an empty paste.

use eframe::egui;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// What a paste brings in.
pub enum Clip {
    Text(String),
    Files(Vec<PathBuf>),
    /// A picture, as Discord names it: image.png.
    Image(Vec<u8>),
}

/// Open the clipboard with a couple of brief retries in case another app
/// (e.g. Snipping Tool right after a screenshot) still holds the Windows lock.
fn open_clipboard() -> Option<arboard::Clipboard> {
    for attempt in 0..3 {
        if let Ok(cb) = arboard::Clipboard::new() {
            return Some(cb);
        }
        if attempt < 2 {
            std::thread::sleep(std::time::Duration::from_millis(6));
        }
    }
    None
}

/// The clipboard's contents, files and pictures first (Discord uploads
/// those rather than pasting any text that came with them).
pub fn read() -> Option<Clip> {
    let mut cb = open_clipboard()?;
    if let Ok(files) = cb.get().file_list() {
        if !files.is_empty() {
            return Some(Clip::Files(files));
        }
    }
    if let Ok(img) = cb.get_image() {
        if let Some(png) = encode_png(img.width, img.height, img.bytes.into_owned()) {
            return Some(Clip::Image(png));
        }
    }
    cb.get_text().ok().filter(|t| !t.is_empty()).map(|t| Clip::Text(t.replace("\r\n", "\n")))
}

/// Just the attachments (files / a picture), or None for text or nothing.
pub fn read_attachments() -> Option<Clip> {
    read().filter(|c| !matches!(c, Clip::Text(_)))
}

fn encode_png(width: usize, height: usize, rgba: Vec<u8>) -> Option<Vec<u8>> {
    let img = image::RgbaImage::from_raw(width as u32, height as u32, rgba)?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

#[cfg(windows)]
fn win_paste_combo_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
    let down = |vk: i32| unsafe { (GetKeyState(vk) as u16) & 0x8000 != 0 };
    let ctrl = down(0x11); // VK_CONTROL
    let alt = down(0x12); // VK_MENU
    let shift = down(0x10); // VK_SHIFT
    let v = down(0x56); // VK_V
    let ins = down(0x2D); // VK_INSERT
    (ctrl && !alt && v) || (shift && !ctrl && !alt && ins)
}

/// Ctrl+V / Cmd+V or Shift+Insert pressed while the window is focused.
///
/// egui-winit 0.29 swallows `Ctrl+V` key-down whenever the clipboard holds no
/// text (like a screenshot or copied image), so on Windows we also watch the
/// thread-local key state (`GetKeyState`) on the repaint that winit triggers.
pub fn paste_pressed(ctx: &egui::Context) -> bool {
    static WAS_DOWN: AtomicBool = AtomicBool::new(false);
    let focused = ctx.input(|i| i.focused);
    if !focused {
        WAS_DOWN.store(false, Ordering::Relaxed);
        return false;
    }

    #[cfg(windows)]
    let win_edge = {
        let now_down = win_paste_combo_down();
        let prev = WAS_DOWN.swap(now_down, Ordering::Relaxed);
        now_down && !prev
    };
    #[cfg(not(windows))]
    let win_edge = false;

    let egui_ev = ctx.input(|i| {
        i.events.iter().any(|e| match e {
            egui::Event::Paste(_) => true,
            egui::Event::Key { key: egui::Key::V, pressed: true, repeat: false, modifiers, .. } => {
                modifiers.command && !modifiers.alt
            }
            egui::Event::Key { key: egui::Key::Insert, pressed: true, repeat: false, modifiers, .. } => {
                modifiers.shift && !modifiers.command && !modifiers.alt
            }
            // Non-Windows fallback when egui-winit swallows Ctrl+V press on an image clipboard.
            #[cfg(not(windows))]
            egui::Event::Key { key: egui::Key::V, pressed: false, modifiers, .. } => {
                modifiers.command && !modifiers.alt
            }
            _ => false,
        })
    });

    win_edge || egui_ev
}

#[cfg(test)]
mod tests {
    #[test]
    fn pasted_pictures_become_pngs() {
        let rgba = vec![255u8, 0, 0, 255, 0, 255, 0, 128];
        let png = super::encode_png(2, 1, rgba.clone()).expect("encodes");
        let back = image::load_from_memory(&png).expect("decodes").to_rgba8();
        assert_eq!((back.width(), back.height()), (2, 1));
        assert_eq!(back.into_raw(), rgba);
    }
}
