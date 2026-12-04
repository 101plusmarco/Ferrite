![Ferrite](ferrite-wide.png)

# Ferrite

a native discord client written in rust with egui. no electron, no bundled chromium, and no giant ram bill just to sit in a text channel.

forked from [VRonGitHub/RustCord](https://github.com/VRonGitHub/RustCord) with fixes for windows defender / virustotal false positives, memory bloat, and everyday usability issues.

> third-party discord clients are against discord's terms of service. use at your own risk.

## features

### chat & media
- **messaging**: full markdown, syntax-highlighted code blocks, spoilers, quotes, masked links, replies, forwarding, edits, pins, threads, forum channels, and bot buttons/selects/modals
- **attachments & players**: inline image viewer (with zoom, copy, and save), inline video playback, audio attachment player with download and hover volume control, and waveform voice message playback (ogg opus)
- **expressions**: custom & standard emoji picker with frecency, gif search (tenor), stickers (including lottie), reactions, and animated avatars/banners/decorations
- **search**: server and dm message search with filter dropdown (`from:`, `mentions:`, `has:`, `in:`, `before:`, `during:`, `after:`, `pinned:`, `author_type:`), `New` / `Old` sorting, pagination, direct jumping to older messages, and scrolling smoothly back forward or jumping to present

### voice, video & calls
- **encrypted voice calls**: end-to-end encrypted voice (dave / mls) with opus audio, noise suppression / voice isolation, echo cancellation, agc, input sensitivity, and push-to-talk
- **video & go live**: webcam calls (windows), screen sharing and watching streams, soundboard playback, and per-user volume/mute controls

### servers, dms & customisation
- **navigation**: server folders, favourites, dms and group dms, friends page with active now cards, quick switcher (`Ctrl+K`), inbox/mentions popout, back/forward history, and `Esc` to jump to bottom and mark read
- **profiles & server settings**: profile popouts and full profiles, server tags, badges, spotify activity & playback controls, rich presence (local rpc), and server/channel settings
- **themes**: supports discord gradients and translates vencord / betterdiscord css theme variables (`--background-primary`, `--text-normal`, `--brand-experiment`, etc.) into native colours
- **ferrite plugins**: built-in native plugin system inspired by vencord, including `MessageLogger`, `ClearURLs`, and `MessageSelect`

### accounts & footprint
- **multi-account**: switch between saved accounts, with tokens stored in your os credential store (windows credential manager, macos keychain, or linux secret service) and local caches sealed with `chacha20poly1305`
- **lightweight**: offscreen culling, bounded gpu texture & animation budgets, lazy webviews/spellcheck, and an in-app process viewer so you can see exactly what ferrite is using

## building from source

needs rust 1.88+ (and visual studio c++ build tools on windows):

```powershell
# try the offline demo without logging in
cargo run --release -p ferrite -- --demo

# run normally
cargo run --release -p ferrite
```

on windows, you can also build the standalone installer (`dist\FerriteSetup-<version>.exe`) with:

```powershell
.\build-installer.cmd
```

## licence

kept under the [PolyForm Noncommercial License 1.0.0](LICENSE) from upstream (`crates/voice` stays under MIT OR Apache-2.0, see [crates/voice/NOTICE.md](crates/voice/NOTICE.md) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)).

Required Notice: Copyright (c) 2026 VRonGitHub (https://github.com/VRonGitHub/RustCord)

---

## what changed from upstream

### antivirus / defender false positives

upstream triggered trojan/infostealer/keylogger heuristics because of several api and shell patterns inside unsigned, stripped binaries:

- **tts**: swapped hidden `powershell.exe` spawning for native windows sapi 5 com (`ISpVoice`, xml parsing disabled)
- **single instance & installer shutdown**: replaced hidden `taskkill.exe /F` with `EnumWindows` + `WM_CLOSE` (and a quit message to the tray window)
- **push-to-talk & paste**: removed `GetAsyncKeyState` polling and the `4..=254` key scan loop; shortcut recording and paste now use focused egui events, and global ptt uses event-driven raw input (`RegisterRawInputDevices`) only while enabled
- **process viewer**: dropped `OpenProcess(..., PROCESS_VM_READ)` and `K32QueryWorkingSet` in favour of `PROCESS_QUERY_LIMITED_INFORMATION` with `PROCESS_MEMORY_COUNTERS_EX2`, and removed `SetUnhandledExceptionFilter`
- **local cache encryption**: replaced direct `CryptProtectData`/`CryptUnprotectData` dpapi calls with `chacha20poly1305` using a per-user key in the os keyring (works on linux and macos too)
- **windows login**: replaced embedded js xhr/`fetch` token-hooking strings with a native webview2 `WebResourceRequested` handler
- **tray & explorer**: removed undocumented ordinal `LoadLibraryW("uxtheme.dll")` / `GetProcAddress` calls and switched bare `"explorer"` to `%SystemRoot%\explorer.exe`
- **uninstaller & updater**: removed `CredEnumerateW("discord-token*")`/`CredDeleteW` (already handled by `ferrite.exe --logout-all`), removed hidden `cmd.exe /c ping ... & del` self-deletion, and stopped downloading/running updater installers silently out of `%TEMP%`
- **pe metadata**: added a windows app manifest (`asInvoker`, win10/11, per-monitor dpi), completed `VERSIONINFO`, set `SetDefaultDllDirectories`, and replaced `strip = true` with split pdb debug info + `/PDBALTPATH:%_PDB%`

### memory usage

- **embed webviews**: removed the 100 ms hover pre-warming that spawned 5-7 `msedgewebview2.exe` processes whenever the mouse crossed a youtube/spotify/twitch link; webviews now only spin up on click, idle timeout dropped from 120s to 15s, and idle webviews drop on minimise
- **font atlas**: switched `egui_glow` font uploads from 4-byte `SRGB8_ALPHA8` (plus a 4x temp buffer) to direct 1-byte `GL_R8`, capped atlas width to 4096 instead of 8192, quantised font sizes to 0.5 px, dropped unused default egui fonts, and trimmed the icon fallback chain
- **offscreen culling**: added `ui.is_rect_visible()` checks to the server rail, folders, dm list, voice participants, and soundboard so offscreen avatars/decorations/nameplates don't load at startup
- **images & textures**: added a 64 mb budget + periodic/idle sweep to `LruTextures`, downscaled oversized static images above 2048 px before rgba upload, skipped mipmaps on large photos, removed redundant `Arc<[u8]>` copies, and capped thumbhash previews at 96 entries
- **animations**: replaced the `3x` frame buffer spike in `video.rs` with streaming power-of-2 decimation, lowered frame caps, packed large lottie stickers into yuv+alpha, reduced apng/webp decode caps to 360x620, and added a 40 mb global clip budget
- **lazy spellcheck**: deferred windows com spellcheck dictionary loading until you actually type
- **state & leaks**: capped loaded channels at 20 (while still letting `MessageLogger` keep channels with logged edits/deletes pinned), capped history at 600 messages, pruned `member_lists` on server switch, stopped fetching full profiles on member hover, capped `profiles` and `api_results` at 64 entries, cleared remote camera textures on voice disconnect, shrank `gateway::zbuf` after `READY`, and lowered ogg opus soundboard decode cap to 8s

### client & ux fixes

- **voice messages & audio player**: added waveform voice message cards with ogg opus playback/scrubbing, download buttons on audio attachments and voice messages, a hover volume slider integrated into the mute button, and stopping audio when you switch channels
- **search & jumping**: added discord search filters (`from:`, `mentions:`, `has:`, `in:`, `before:`, `during:`, `after:`, `pinned:`, `author_type:`) with an autocomplete dropdown, `New` / `Old` sorting and pagination, direct `/messages?around=` jumping with forward `/messages?after=` scrolling and a "Jump To Present" bar
- **chat & sidebar fixes**: fixed translucent status dot cutouts on selected/hovered DMs and members, fixed "Mark as Read" on muted servers/channels/threads, made `Esc` jump back to the bottom of a scrolled-up channel and mark it read, fixed spotify album art flashing on the friends page, and sped up mouse wheel scrolling
- **branding**: renamed the app to Ferrite, moved the app crate to `apps/ferrite`, switched to the Ferrite logo/icon, and renamed built-in plugins to Ferrite Plugins
