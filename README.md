# FerriteCord

fork of [VRonGitHub/RustCord](https://github.com/VRonGitHub/RustCord) focused on fixing windows defender / virustotal trojan false positives and bringing ram usage down from electron levels.

third-party discord clients are against discord's tos, use at your own risk.

## what changed from upstream

### antivirus / defender false positives

upstream triggered trojan/infostealer/keylogger heuristics because of several api and shell patterns inside unsigned, stripped binaries:

- **tts**: swapped hidden `powershell.exe` spawning for native windows sapi 5 com (`ISpVoice`, xml parsing disabled)
- **single instance & installer shutdown**: replaced hidden `taskkill.exe /F` with `EnumWindows` + `WM_CLOSE` (and a quit message to the tray window)
- **push-to-talk & paste**: removed `GetAsyncKeyState` polling and the `4..=254` key scan loop; shortcut recording and paste now use focused egui events, and global ptt uses event-driven raw input (`RegisterRawInputDevices`) only while enabled
- **process viewer**: dropped `OpenProcess(..., PROCESS_VM_READ)` and `K32QueryWorkingSet` in favor of `PROCESS_QUERY_LIMITED_INFORMATION` with `PROCESS_MEMORY_COUNTERS_EX2`, and removed `SetUnhandledExceptionFilter`
- **local cache encryption**: replaced direct `CryptProtectData`/`CryptUnprotectData` dpapi calls with `chacha20poly1305` using a per-user key in the os keyring (works on linux and macos too)
- **windows login**: replaced embedded js xhr/`fetch` token-hooking strings with a native webview2 `WebResourceRequested` handler
- **tray & explorer**: removed undocumented ordinal `LoadLibraryW("uxtheme.dll")` / `GetProcAddress` calls and switched bare `"explorer"` to `%SystemRoot%\explorer.exe`
- **uninstaller & updater**: removed `CredEnumerateW("discord-token*")`/`CredDeleteW` (already handled by `rustcord.exe --logout-all`), removed hidden `cmd.exe /c ping ... & del` self-deletion, and stopped downloading/running updater installers silently out of `%TEMP%`
- **pe metadata**: added a windows app manifest (`asInvoker`, win10/11, per-monitor dpi), completed `VERSIONINFO`, set `SetDefaultDllDirectories`, and replaced `strip = true` with split pdb debug info + `/PDBALTPATH:%_PDB%`

### memory usage

- **embed webviews**: removed the 100 ms hover pre-warming that spawned 5-7 `msedgewebview2.exe` processes whenever the mouse crossed a youtube/spotify/twitch link; webviews now only spin up on click, idle timeout dropped from 120s to 15s, and idle webviews drop on minimize
- **font atlas**: switched `egui_glow` font uploads from 4-byte `SRGB8_ALPHA8` (plus a 4x temp buffer) to direct 1-byte `GL_R8`, capped atlas width to 4096 instead of 8192, quantized font sizes to 0.5 px, dropped unused default egui fonts, and trimmed the icon fallback chain
- **offscreen culling**: added `ui.is_rect_visible()` checks to the server rail, folders, dm list, voice participants, and soundboard so offscreen avatars/decorations/nameplates don't load at startup
- **images & textures**: added a 64 mb budget + periodic/idle sweep to `LruTextures`, downscaled oversized static images above 2048 px before rgba upload, skipped mipmaps on large photos, removed redundant `Arc<[u8]>` copies, and capped thumbhash previews at 96 entries
- **animations**: replaced the `3x` frame buffer spike in `video.rs` with streaming power-of-2 decimation, lowered frame caps, packed large lottie stickers into yuv+alpha, reduced apng/webp decode caps to 360x620, and added a 40 mb global clip budget
- **lazy spellcheck**: deferred windows com spellcheck dictionary loading until you actually type
- **state & leaks**: capped loaded channels at 20 (and stopped `MessageLogger` from pinning every visited channel forever), capped history at 600 messages, pruned `member_lists` on server switch, stopped fetching full profiles on member hover, capped `profiles` and `api_results` at 64 entries, cleared remote camera textures on voice disconnect, shrank `gateway::zbuf` after `READY`, and lowered ogg opus soundboard decode cap to 8s

## building from source

needs rust 1.88+ and visual studio c++ build tools on windows:

```powershell
cargo run --release -- --demo
cargo run --release
```

## license

kept under the [PolyForm Noncommercial License 1.0.0](LICENSE) from upstream (`crates/voice` stays under MIT OR Apache-2.0, see [crates/voice/NOTICE.md](crates/voice/NOTICE.md) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)).

Required Notice: Copyright (c) 2026 VRonGitHub (https://github.com/VRonGitHub/RustCord)
