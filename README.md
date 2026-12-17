<div align="center">

<img src="assets/icon-256.png" width="144" alt="Дзиґа icon">

# Дзиґа

**A small, fast YouTube Music player that lives in the macOS menu bar.**

*«Дзиґа» (dzyga) is Ukrainian for a spinning top.*

![macOS 13+](https://img.shields.io/badge/macOS-13%2B-black?logo=apple)
![Apple Silicon](https://img.shields.io/badge/Apple%20Silicon-arm64-555)
![Rust](https://img.shields.io/badge/Rust-native-b7410e?logo=rust)
![License: MIT](https://img.shields.io/badge/license-MIT-blue)
[![Latest release](https://img.shields.io/github/v/release/mabab/ytmusic-tray?color=ec4899)](https://github.com/mabab/ytmusic-tray/releases/latest)

[Download](https://github.com/mabab/ytmusic-tray/releases/latest) ·
[Install](#install) ·
[How it works](#how-it-works) ·
[Build from source](#build-from-source)

<br>

<img src="docs/screenshots/playlists.png" width="250" alt="Playlists: generated for you, library and mixes">
<img src="docs/screenshots/likes.png" width="250" alt="Liked songs">
<img src="docs/screenshots/queue.png" width="250" alt="Queue">

<sub>Screenshots from the built-in demo mode: invented songs, drawn covers.</sub>

</div>

## Features

- **Menu bar only.** Click the icon, a panel drops down; click away and it hides. The icon shows
  whether music plays (a record while it does); right-click it to play or pause, Option-click for
  the menu with Quit. No Dock icon, no window to manage.
- **Player always in view.** The current track, its controls, the progress and the volume stay at
  the top with the tabs; only the list below scrolls. The playing track spins as a record.
- **Native and light.** Rust and egui, no Electron and no web engine, so it opens instantly. While
  music plays with the panel closed it uses well under 1% of a CPU core; nothing moves or redraws
  unless you look at it.
- **No separate login.** It uses the YouTube session of Chrome's default profile, YouTube Premium
  included.
- **Your library.** Playlists, liked songs, podcasts and the mixes from the YouTube Music home page.
- **Search** for songs and play them right away.
- **Generated for you.** Three playlists of songs you have not liked yet, similar to the ones you
  have.
- **No gaps.** Links for the next tracks are prepared ahead, so one song flows into the next.
- **Radio** keeps playing similar songs after the last track of the queue.
- **Media keys** and the macOS Now Playing widget.
- **Ukrainian or English.** The interface is in Ukrainian when Ukrainian comes first among the
  languages set in macOS (or chosen for the app in System Settings, General, Language & Region),
  in English otherwise. Library and home texts from YouTube follow the same language.
- **Accessible.** Every control is named for VoiceOver, the icon-only tabs included (their names
  also show on hover); Tab and the arrow keys move through the panel, Space plays or pauses, Esc
  closes it and Cmd+F opens the search. With "Reduce transparency" or "Increase contrast" turned on
  in macOS, the panel uses a solid background. Text and buttons are sized and colored to stay
  readable. With "Reduce motion" the record of the playing track does not spin.

## Install

You need an Apple Silicon Mac with macOS 13 or later, Google Chrome signed in to YouTube, and
[Homebrew](https://brew.sh).

1. Install the two tools the player relies on:

   ```bash
   brew install yt-dlp deno
   ```

2. Download `dzyga-<version>-arm64.zip` from the
   [latest release](https://github.com/mabab/ytmusic-tray/releases/latest), unpack it and move
   `Дзиґа.app` to Applications.
3. Open it. macOS warns that it cannot check the developer, because the app is not signed with an
   Apple certificate: click Done, then System Settings → Privacy & Security → **Open Anyway**.
4. Click the menu bar icon, then **Sign in with Chrome** (**Увійти через Chrome** in Ukrainian).
   macOS blocks reading Chrome's data at first: click **Open Settings** (**Відкрити
   налаштування**) and drag the app's icon from the panel into the Full Disk Access list. Restart
   the app and sign in again.
5. When macOS asks whether Дзиґа may use "Chrome Safe Storage" in the Keychain, choose
   **Always Allow**.

The zip also carries the same steps in Ukrainian, `Як встановити.txt`. If songs stop playing one
day, `brew upgrade yt-dlp` usually fixes it.

## How it works

```
Chrome cookies ──► YouTube Music (InnerTube API) ──► your library, mixes, search
                                  │
                          yt-dlp stream link ──► ranged download ──► decoder ──► speakers
```

- The YouTube session is read from Chrome's cookie database, in the app's own process.
- Lists come from the same InnerTube API the YouTube Music website uses.
- yt-dlp turns a video id into an audio stream link (Opus or AAC). The app downloads it in ranges
  and decodes it with symphonia and libopus.

## Privacy and security

- **Only YouTube cookies** are read from Chrome. The "Chrome Safe Storage" password is read
  in-process through Security.framework, so a Keychain "Always Allow" trusts this app and no shared
  helper.
- **The session stays in memory.** yt-dlp gets it through a 0600 file in a private 0700 folder
  under `$TMPDIR`, deleted when yt-dlp exits. Quit stops running yt-dlp processes and deletes the
  files, and the next start deletes what a crash left. Logs and errors never carry cookie values.
- **yt-dlp is locked down.** It runs from a path owned by you or root and writable by nobody else,
  with `--ignore-config --no-plugin-dirs` and a cleared environment. Video ids and stream links are
  checked before use.
- **Hardened runtime.** Nothing can be injected into the process that holds Full Disk Access.
  Files the app writes are readable by you only.
- **What stays on disk:** the likes journal and the generated playlists in
  `~/Library/Application Support/ytmusic-tray`, and cached covers in `~/Library/Caches/ytmusic-tray`
  (dropped after 30 days unseen).
- **Sanitized test data.** Fixtures captured from a real account go through
  `scripts/trim_fixture.py --sanitize`: ids become placeholders and every free-text or opaque field
  becomes `Text N`.

## Build from source

Requirements: Rust stable (`rustup`) and

```bash
brew install yt-dlp deno opus
```

`yt-dlp` and `deno` are needed at run time, `opus` only to build (it is linked statically).

```bash
cargo run --release   # run from the terminal
cargo test            # offline tests against sanitized fixtures
```

Run from a terminal, the app reads Chrome's data with the terminal's own permission. Useful
switches:

| Variable | Effect |
| --- | --- |
| `YTMUSIC_TRACE=1` | Prints timings of link preparation, loading and track ends to stderr: counts and durations only, never titles or cookies. |
| `YTMUSIC_NO_BLUR=1` | Turns off the translucent panel background. |
| `YTMUSIC_LANG=uk\|en` | Interface language instead of the one set in macOS; for screenshots in either language. |
| `YTMUSIC_DEMO=<tab>` | Debug builds only: demo mode with invented data, no Chrome and no network. Tabs: `playlists`, `queue`, `likes`, `podcasts`. |

Tests marked `#[ignore]` talk to YouTube with your Chrome session; run one by name with
`cargo test <name> -- --ignored`.

### The app bundle

```bash
scripts/make-signing-cert.sh  # once per Mac: a local code signing certificate
scripts/bundle.sh             # target/Дзиґа.app
scripts/bundle.sh --install   # and copy it to ~/Applications
scripts/bundle.sh --zip       # and pack target/dzyga-<version>-arm64.zip with the install note
```

`make-signing-cert.sh` creates a self-signed certificate, "ytmusic-tray local signing". Whoever can
sign with its key can make code that the app's grants trust, so the key cannot be exported and
lives in its own keychain, `ytmusic-tray-signing.keychain-db`, with its own password: macOS asks
for it at every build, and `bundle.sh` locks the keychain right after signing. Signed with it, the
app keeps Full Disk Access and the Keychain grant across rebuilds. Without it the signature is
ad-hoc, and both grants have to be given again after each rebuild. The binary is built with the
builder's home folder removed from it.

The icon is drawn by `scripts/make-icon.py` (needs Pillow). The screenshots come from the demo
mode:

```bash
for tab in playlists queue likes podcasts; do
  YTMUSIC_LANG=uk YTMUSIC_NO_BLUR=1 YTMUSIC_DEMO=$tab YTMUSIC_DEMO_SHOT=docs/screenshots/$tab.png cargo run
done
```

## When YouTube changes

- **Songs stop playing or links are refused:** `brew upgrade yt-dlp`.
- **Lists come back empty or fail to parse:** the InnerTube responses changed. See what they look
  like now with the `live_diagnose_*` tests in `src/ytm/client.rs`, fix the parser in
  `src/ytm/parse.rs`, and refresh its fixtures with the `capture_*` tests. They write sanitized
  copies to `tests/fixtures/`:

  ```bash
  cargo test capture_home_fixtures -- --ignored
  ```

The design and its decisions are in
[`openspec/changes/add-tray-player/`](openspec/changes/add-tray-player/).

## License

[MIT](LICENSE).

## Disclaimer

Дзиґа is an unofficial client, not affiliated with or endorsed by Google or YouTube. It uses your
own account, which Google could in theory notice; use it at your own discretion.
