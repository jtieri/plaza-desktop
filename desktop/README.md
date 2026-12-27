# Plaza Desktop

Nightwave Plaza's Windows 98 desktop as a native app. The UI is the station's own
open-source web client ([nightwaveplaza/plaza](https://github.com/nightwaveplaza/plaza), MIT),
compiled unmodified from a submodule; audio, API access, and login run in Rust on top of
`plaza-api` and `plaza-audio`.

This is an unofficial client. All music, artwork, and backgrounds belong to their authors and
are streamed from Plaza's servers, never bundled. The web client's MIT licence is shipped
with the app, under `licenses/` in its resources.

## Setup

```bash
mise install          # Node 24 + just, as pinned in ../mise.toml
just desktop-setup    # fetch desktop/upstream, install the JavaScript dependencies
```

On Linux, Tauri needs WebKitGTK and a few libraries next to the ALSA and D-Bus headers the
TUI already uses:

- Arch: `webkit2gtk-4.1 librsvg xdotool`
- Debian/Ubuntu: `libwebkit2gtk-4.1-dev librsvg2-dev libxdo-dev`

No GStreamer plugins are required. Audio never goes through the webview.
`cd desktop && npx tauri info` confirms everything is in place.

## Day to day

```bash
just desktop-dev      # run against the Vite dev server, with hot reload
just desktop-build    # release binary and installers, under target/release
just desktop-ci       # everything CI runs for the desktop app
```

The plain recipes (`just lint`, `just test`, `just ci`) leave the desktop crate out, and so
does a bare `cargo build`. Nothing here is needed to work on the TUI.

The Rust side embeds the built UI from `desktop/dist`, so `cargo` commands that name
`plaza-desktop` fail until the UI has been built once (`just desktop-ui`, or any of the
recipes above).

## Layout

| Path | What it is |
| --- | --- |
| `upstream/` | The station's web client, as a submodule. Never edited. |
| `src/` | The desktop target: `platform.ts` implements upstream's `Platform` interface, `bridge/` talks to Rust. |
| `src-tauri/src/api.rs`, `session.rs` | REST bridge and the keyring-backed session. |
| `src-tauri/src/audio.rs` | The live and preview channels on top of `plaza-audio`. |
| `src-tauri/src/spectrum.rs` | The visualizer's analysis. |
| `src-tauri/src/media.rs`, `links.rs` | Media keys, and where links may lead. |

## Troubleshooting

- **Logs** go to stderr. `RUST_LOG=debug` (or `plaza_audio=debug`, and so on) turns them up.
  Windows release builds have no console, so run a debug build to see them.
- **No sound** — no audio device is opened until Play is pressed, and a failure shows in an
  alert with the reason. The device is reopened on the next attempt, so plugging one in and
  pressing Play again is enough.
- **Media keys do nothing** — on Linux they need a session D-Bus and something that speaks
  MPRIS (most desktops; `playerctl` otherwise). The app says so in the log when it can't
  register, and carries on without them.
- **Signing in** shares the TUI's keyring entry: sign in to one and the other is signed in too.

## Scripting a development build

Debug builds evaluate the JavaScript file named by `PLAZA_DESKTOP_EVAL` once the page has
loaded. It is how the UI is driven for checks and screenshots without a pointer. Release
builds don't contain the hook.

## Updating the upstream UI

```bash
git -C desktop/upstream fetch && git -C desktop/upstream checkout <commit>
cd desktop && npm run check:upstream-deps
```

The check fails if upstream added or bumped a dependency that `package.json` doesn't mirror.
The submodule's sources resolve packages from `desktop/node_modules`, so the two lists have
to agree.

## Checking the result by eye

Scripted runs are how the screenshots in the top-level README were taken: a
debug build, a headless compositor, and a `PLAZA_DESKTOP_EVAL` script that opens windows and
arranges them. Run such sessions with their own `XDG_DATA_HOME`, or they will share your
profile and your login.
