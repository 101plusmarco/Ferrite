![Ferrite](ferrite-wide.png)

# Ferrite

a native discord client written in rust with egui. no electron, no bundled chromium, and no giant ram bill just to sit in a text channel.

forked from [VRonGitHub/RustCord](https://github.com/VRonGitHub/RustCord) with fixes for windows defender / virustotal false positives, memory bloat, and everyday usability issues.

> third-party discord clients are against discord's terms of service. use at your own risk.

## features

### chat & media
- **messaging**: full markdown, syntax-highlighted code blocks, spoilers, quotes, masked links, replies, forwarding, edits, pins, threads, forum channels, bot buttons/selects/modals, and smooth scroll animations when sending, receiving, or jumping to bottom (`Esc`) in any channel
- **attachments & players**: paste images and files directly with `Ctrl+V` (`Esc` removes queued uploads), inline image viewer (with zoom, copy, and save), inline video playback, and audio attachment player with download and hover volume control
- **voice messages**: record, preview, and send native ogg opus voice messages with live waveforms (reusing your voice & video mic, volume, agc, and noise suppression settings) alongside waveform playback
- **expressions**: custom & standard emoji picker with frecency, gif search (tenor), stickers (including lottie), reactions, and animated avatars/banners/decorations
- **search**: server and dm message search with filter dropdown (`from:`, `mentions:`, `has:`, `in:`, `before:`, `during:`, `after:`, `pinned:`, `author_type:`), `New` / `Old` sorting, pagination, direct jumping to older messages, and scrolling smoothly back forward or jumping to present

### voice, video & calls
- **encrypted voice calls**: end-to-end encrypted voice (dave / mls) with opus audio, noise suppression / voice isolation, echo cancellation, agc, input sensitivity, and push-to-talk
- **video & go live**: webcam calls (windows), screen sharing and watching streams, soundboard playback, and per-user volume/mute controls

### servers, dms & customisation
- **navigation**: server folders (with right-click mark entire folder as read), dedicated favourites rail button for pinning channels and dms (synced with your discord account), dms and group dms, friends page with active now cards, quick switcher (`Ctrl+K`), inbox/mentions popout, back/forward history, and `Esc` to jump to bottom and mark read
- **profiles & server settings**: 2-column profile editor with live two-colour gradient preview, profile popouts and full profiles, server tags, badges, spotify activity & playback controls, rich presence (local rpc), and server/channel settings
- **billing & nitro**: in-client management for subscriptions (switch plans, payment methods, cancel/resubscribe), server boosts (apply, transfer, unboost, cancel/re-enable slots), payment methods & expandable transaction receipts, and gift inventory (redeem, generate, copy, revoke)
- **themes**: supports discord gradients and translates vencord / betterdiscord css theme variables (`--background-primary`, `--text-normal`, `--brand-experiment`, etc.) into native colours
- **ferrite plugins**: built-in native plugin system inspired by vencord, including `MessageLogger`, `ClearURLs`, and `MessageSelect`

### accounts & footprint
- **multi-account**: switch between saved accounts, with tokens stored in your os credential store (windows credential manager, macos keychain, or linux secret service), local caches sealed with `chacha20poly1305`, and account settings with one-at-a-time email/phone reveal that auto-hides when leaving the tab
- **lightweight**: offscreen culling, bounded gpu texture & animation budgets, lazy webviews/spellcheck, no external registry/badge backend, and an in-app process viewer so you can see exactly what ferrite is using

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

## contributing

looking for contributors to help modernize the profile editing page

contributions are welcome AND needed! feel free to open issues for bug reports or feature suggestions, and submit pull requests for improvements.

please keep changes consistent with the project's rust/egui architecture, prioritize performance, and test your changes before submitting.

all contributions are licenced under the project's MIT licence.

## licence

this project is licensed under the MIT licence. see the LICENSE file for details

---