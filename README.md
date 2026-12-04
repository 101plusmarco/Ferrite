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

screw your stupid "required notice"

---