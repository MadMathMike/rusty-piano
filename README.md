# Description
A terminal app (built with Rust) that can play collected albums from your ~~Pandora~~ Bandcamp music account.

Demo video (intentionally no audio): [rusty-piano-demo.webm](https://github.com/user-attachments/assets/4a68b114-abe4-4961-905b-30d96d353154)

# v0.7
- [x] Play local mp3 on default media output device
- [x] Authenticate with ~~Pandora~~ Bandcamp API
- [x] Find a way to store/re-use auth-token
- [x] Request album list
- [x] Play single song from album
- [x] Pull down (and cache?) entire collection (must use paging)
- [x] Play songs from album consecutively
- [x] Add download all functionality (hidden)
- [x] UI: Download state
  - [x] Show when album is downloaded
  - [x] Show when album is downloading
  - [x] Show when album download failed
- [x] UI: View albums
- [x] UI: Playback controls
  - [x] Play/pause (space bar?)
  - [x] Track navigation
- [x] UI: Show currently playing album
- [x] UI: Show currently playing song
- [x] UI: Navigation while album playing
- [x] UI: Controls
- [x] UI: Inlude artist in album list

# vNext
- [ ] Use modal instead of terminal for login
- [ ] Update authorization pattern
  - [x] Store refresh token
  - [x] Use refresh token to init bandcamp client
  - [ ] Add logout to clear stored refresh token
- [ ] Switch from horizontal split to tabbed display
  - [x] Switch from split view to tabs
  - [ ] Bandcamp tab
    - [x] Collapse collection with bandcamp
    - [ ] Album display should switch from list to grid (resizeable?)
    - [ ] Supports login modal
    - [x] Supports playback if auth fails but local collection is initialized
    - [ ] Support refresh collection action
      - [ ] Doesn't remove downloaded albums
  - [ ] Player tab
    - [ ] Ensure playback controls (at least play/pause/next/previous) work globally
    - [ ] Show time display and track time remaining
- [ ] Global app loop processes as many events as possible before rerendering next frame (30 fps target)
- [ ] Support configurable download location
  - [ ] Write to `~/Music` by default
- [ ] Queue tab
  - [ ] Autoplay next album
- [ ] Sort albums by
  - [ ] artist
  - [ ] release date
  - [ ] date acquired
  - [ ] album
- [ ] Search albums
- [ ] Preview songs in album before playing
- [ ] Dynamically parse BandCamp responses to error model vs happy-path model
- [ ] Downloading progress bar (for slow connections)
- [ ] Debug logging for trouble shooting?
- [ ] Integrate with subvert
- [ ] Integrate with Pandora

# Lessons
### Directories
[directories crate](https://crates.io/crates/directories/6.0.0) provides platform specific local data directories. For linux, the bandcamp collection is being push in `~/.local/share/rusty-piano`

### Playback
Tried playback provided via [playback-rs](https://crates.io/crates/playback-rs/0.4.4).
 - Seems to require libasound2-dev (Ubuntu only?)
   - https://askubuntu.com/a/1396206
 - Seems to also require nightly/beta rust compiler (which I don't want to do)
   - https://askubuntu.com/a/1396206
```
   Compiling playback-rs v0.4.4
error[E0554]: `#![feature]` may not be used on the stable release channel
```

Switched to [rodio](https://crates.io/crates/rodio).
 - Similar dependencies: https://github.com/RustAudio/rodio?tab=readme-ov-file#dependencies-linux-only

### Keyring
Crate:
 - Seems to require dbus-devel

### Bandcamp
Thank the gods for this guy: https://mijailovic.net/2024/04/04/bandcamp-auth/ and https://github.com/Metalnem/bandcamp-downloader

## Archive
### Pandora
Pandora web app uses REST API: https://6xq.net/pandora-apidoc

Using cookies and setting a user-agent header help prevent xperimeter from flagging as a bot and issuing Captcha challenge
(ChatGPT really helped me figure this out)

Useful webtools filter `-collector -stats -/radio-health -getVersion -tzm.px-cloud.net -ingest.sentry.io`
