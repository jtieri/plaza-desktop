<div align="center">

# ＰＬＡＺＡ

**Nightwave Plaza on your desktop and in your terminal**

プラザ · 24/7 vaporwave radio · unofficial clients

[![CI](https://github.com/jtieri/plaza-desktop/actions/workflows/ci.yml/badge.svg)](https://github.com/jtieri/plaza-desktop/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/jtieri/plaza-desktop?include_prereleases&label=release&color=ff6ac1)](https://github.com/jtieri/plaza-desktop/releases)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-3df2ff)](#license)

<img src="docs/screenshots/desktop.webp" alt="Plaza Desktop: the Windows 98 style player, play history and a song's details over an animated background" width="860">

</div>

Two clients for [Nightwave Plaza](https://plaza.one/), the vaporwave internet radio station,
built on one shared Rust core:

- **Plaza Desktop** is the station's own web client, Windows 98 desktop and all, running as a
  native app.
- **plaza-tui** is the same station in a terminal.

Both play the live stream, show what's on, and let you sign in to favourite and react to
songs. Sign in to one and the other is signed in too.

> These are unofficial clients. The music, artwork and backgrounds belong to their authors and
> are streamed from Plaza's servers. If you enjoy the station,
> [support it](https://plaza.one/).

## Contents

- [Install](#install)
- [Plaza Desktop](#plaza-desktop)
- [plaza-tui](#plaza-tui)
- [Building from source](#building-from-source)
- [How it fits together](#how-it-fits-together)
- [Development](#development)
- [License](#license)

## Install

Installers and binaries for Linux, macOS and Windows are attached to each
[release](https://github.com/jtieri/plaza-desktop/releases).

| | Linux | macOS | Windows |
| --- | --- | --- | --- |
| **Plaza Desktop** | `.deb`, `.rpm`, `.AppImage` | `.dmg` | `-setup.exe`, `.msi` |
| **plaza-tui** | `.tar.gz` | `.tar.gz` | `.zip` |

`x86_64` is Intel/AMD. `aarch64` is ARM, which includes Apple Silicon.

The installers are not code-signed, so macOS and Windows warn on first launch. On macOS,
right-click the app and choose Open. On Windows, choose "More info", then "Run anyway".

### Verifying a download

Every release file is built by this repository's
[release workflow](.github/workflows/release.yml) and carries a signed attestation saying so.
With the [GitHub CLI](https://cli.github.com):

```sh
gh attestation verify plaza-desktop-*.AppImage --repo jtieri/plaza-desktop
```

Each release also has a `SHA256SUMS` file:

```sh
sha256sum --check --ignore-missing SHA256SUMS
```

## Plaza Desktop

The interface is [nightwaveplaza/plaza](https://github.com/nightwaveplaza/plaza), the
station's open-source web client, compiled unmodified. What you get is what the website
gives you: the draggable Win98 windows, the Start menu, the taskbar, 83 animated backgrounds,
wallpapers, themes, play history, ratings, favourites and reactions.

<table>
  <tr>
    <td><img src="docs/screenshots/desktop-start-menu.webp" alt="The Start menu over a neon grid background"></td>
    <td><img src="docs/screenshots/desktop-ratings.webp" alt="The all-time ratings chart"></td>
    <td><img src="docs/screenshots/desktop-settings.webp" alt="The settings window with the background picker"></td>
  </tr>
</table>

What the native side adds:

- **Audio that works everywhere.** The stream and song previews are decoded and played in
  Rust, so playback doesn't depend on what the system's webview can do.
- **Media keys and now-playing.** Play, pause and stop keys work, and the current song shows
  up wherever your desktop shows it (MPRIS on Linux, the system equivalents on macOS and
  Windows).
- **The visualizer**, driven by the audio as it is actually played.
- **A session that stays out of the page.** Your login token is kept in the OS keyring and
  never handed to the web content.
- **Links open in your browser**, and the app itself never navigates anywhere else.

More in [desktop/README.md](desktop/README.md), including troubleshooting.

### Differences from the website

- "Low quality" plays the 96 kbps MP3 stream whichever format is selected.
- There is no "remember me" box. Sessions always persist, in the keyring.
- Password reset emails link to plaza.one, so that flow finishes in the browser.

## plaza-tui

<div align="center">
<img src="docs/screenshots/tui.png" alt="plaza-tui showing the current song with album art in a terminal" width="760">
</div>

- **Every Plaza stream format**: MP3, Opus and adaptive HLS/AAC, all decoded in-process.
- **Live updates**: song changes, listener counts and reactions arrive over a WebSocket that
  reconnects on its own.
- **History, favourites, charts, news**: browse and page through everything Plaza exposes.
- **Album art in the terminal**: sixel, kitty and iTerm2 image protocols, with a fallback.
- **Account features**: log in to favourite tracks, send reactions and see your stats.

### Usage

```bash
plaza-tui                          # launch
plaza-tui --stream-quality ogg     # pick a stream (see below)
plaza-tui --reset-auth             # forget the saved login token
plaza-tui --log-level debug        # more verbose file logging
```

#### Stream qualities

Pass `--stream-quality <name>`, or set it in the config file. MP3 is the default — it plays
everywhere with no extra setup.

| Name | Codec | Bitrate |
|------|-------|---------|
| `mp3` (default) | MP3 | 128 kbps |
| `mp3-low` | MP3 | 96 kbps |
| `ogg` | Opus | 64 kbps |
| `ogg-low` | Opus | 96 kbps |
| `hls` | AAC (adaptive) | up to ~141 kbps |

> HLS buffers a few seconds for smooth playback, so the "Now Playing" panel can run slightly
> ahead of the audio; the lower-latency MP3 and Opus streams stay closely in sync.

### Keyboard shortcuts

| Key | Action |
|-----|--------|
| `1`–`6` | Switch view (Now Playing, History, Favorites, Charts, News, Profile) |
| `j` / `k` | Scroll down / up |
| `J` / `K` | Scroll five lines |
| `g` / `G` | Jump to top / bottom |
| `Enter` | View song details |
| `Space` | Play / pause |
| `+` / `-` | Volume up / down |
| `f` | Toggle favorite (current or selected song) |
| `r` | Send a reaction to the current song |
| `h` / `l` | Previous / next chart range |
| `d` | Remove favorite (Favorites view) |
| `p` | Play / stop a song's preview (in the detail popup) |
| `L` | Log out (Profile view) |
| `?` | Toggle the help overlay |
| `Esc` | Continue as a guest (login screen) |
| `q` / `Ctrl-C` | Quit |

### Configuration

`~/.config/plaza-tui/config.toml` (or the platform equivalent), created on first run:

```toml
stream_quality = "mp3"   # mp3 | mp3-low | ogg | ogg-low | hls
volume = 0.8             # 0.0 to 1.0
image_protocol = ""      # "" = auto-detect | "kitty" | "sixel" | "iterm2"
```

Logs are written to `~/.local/share/plaza-tui/plaza-tui.log` (the platform data directory).

## Building from source

Both apps need a Rust toolchain ([rustup.rs](https://rustup.rs)), a C compiler and **CMake**
(the Opus decoder builds libopus from source).

On Linux, add the ALSA and D-Bus development headers: `libasound2-dev libdbus-1-dev pkg-config`
on Debian/Ubuntu, `alsa-lib dbus pkgconf` on Arch.

### plaza-tui

Rust 1.85 or newer.

```bash
git clone https://github.com/jtieri/plaza-desktop
cd plaza-desktop
cargo install --path crates/plaza-tui
```

### Plaza Desktop

Rust 1.92 or newer, Node 24, and on Linux WebKitGTK (`libwebkit2gtk-4.1-dev librsvg2-dev
libxdo-dev` on Debian/Ubuntu, `webkit2gtk-4.1 librsvg xdotool` on Arch).

```bash
git clone --recurse-submodules https://github.com/jtieri/plaza-desktop
cd plaza-desktop
just desktop-setup
just desktop-build      # binary and installers under target/release
```

[desktop/README.md](desktop/README.md) has the details.

## How it fits together

```
crates/
  plaza-api/     REST client, WebSocket feed, auth and keyring, response models
  plaza-audio/   the Player, a codec-agnostic PcmSource pipeline, and the
                 MP3 / Opus / HLS-AAC decoders (with a small MPEG-TS demuxer)
  plaza-tui/     the terminal app: config, application state, and the ratatui UI
desktop/
  upstream/      the station's web client, as a git submodule, never edited
  src/           the desktop target for that client, and its bridge to Rust
  src-tauri/     the native side: API bridge, session, audio, visualizer, media keys
```

`plaza-api` and `plaza-audio` don't depend on each other or on any UI. The two apps wire them
together. Each library has its own `thiserror` error type.

The desktop crate is a workspace member but not a default one, so a plain `cargo build` or
`cargo test` only touches the terminal app and the libraries.

## Development

```bash
just ci            # format check, clippy (-D warnings), tests, docs
just run           # run the terminal app
just smoke         # live decode tests against radio.plaza.one (normally skipped)

just desktop-dev   # run the desktop app with hot reload
just desktop-ci    # the same gate for the desktop app and its UI
```

[`just`](https://github.com/casey/just) is optional. Each recipe is a thin wrapper around the
`cargo` or `npm` command it names. CI runs the same gates on Linux, macOS and Windows.

Cutting a release is described in [docs/RELEASING.md](docs/RELEASING.md).

Contributions are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) covers setup, the checks and the
commit style, and [SECURITY.md](SECURITY.md) how to report a vulnerability.

## Acknowledgements

- [Nightwave Plaza](https://plaza.one/) for the station, and for publishing its
  [web client](https://github.com/nightwaveplaza/plaza) under the MIT licence.
- The artists behind the backgrounds in the screenshots: madeonish, KidMoGraph, Mark Ferrari
  and Robness.

## License

Licensed under either of [Apache-2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT) at your option.

Plaza Desktop bundles the [Nightwave Plaza web client](https://github.com/nightwaveplaza/plaza),
© Alexander Morozov, under the
[MIT licence](https://github.com/nightwaveplaza/plaza/blob/master/LICENSE). A copy of that
licence ships with the app.

<div align="center">

ｅｎｊｏｙ　ｔｈｅ　ｐｌａｚａ

</div>
