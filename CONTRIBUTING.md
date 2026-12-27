# Contributing

Thanks for taking the time. Bug reports, fixes and ideas are all welcome.

## Before you start

- For a bug, open an issue with the steps to reproduce it. The issue form asks for what I need.
- For a new feature or a larger change, open an issue first so we can agree on the shape of it
  before you write the code.
- Small fixes (typos, docs, an obvious bug) can go straight to a pull request.
- Security problems do not go in public issues. See [SECURITY.md](SECURITY.md).

## Setting up

You need Rust 1.85 or newer. On Linux you also need the ALSA and D-Bus headers
(`libasound2-dev libdbus-1-dev` on Debian and Ubuntu, `alsa-lib dbus` on Arch).

```bash
git clone --recurse-submodules https://github.com/jtieri/plaza-desktop
cd plaza-desktop
just run
```

The desktop app also needs Node 24 and the Tauri system libraries.
[desktop/README.md](desktop/README.md) covers that setup.

## Checks

CI runs these on Linux, macOS and Windows, and a pull request needs them green:

```bash
just ci            # format check, clippy (-D warnings), tests, docs
just desktop-ci    # the same for the desktop app and its UI
```

You only need `just desktop-ci` if you touched `desktop/` or one of the crates it uses
(`plaza-api`, `plaza-audio`).

## What a good change looks like

- One topic per pull request. Unrelated clean-ups go in their own.
- Tests for new behaviour, and for the failure cases, not only the happy path. Nothing in the
  default test run talks to the network. Tests that need the live stream are `#[ignore]`d and
  run with `just smoke`.
- No new warnings. Clippy runs with `-D warnings`.
- Public items in the library crates are documented.
- User-facing changes come with the matching README or docs update.

## Commits

Commits follow [Conventional Commits](https://www.conventionalcommits.org):

```
fix(tui): let "g" be typed on the login screen
feat(desktop): spectrum visualizer
```

The types in use are `feat`, `fix`, `docs`, `test`, `refactor`, `build`, `ci`, `style` and
`chore`. The scope is the crate or area: `api`, `audio`, `tui`, `desktop`, `recording`.
Write the subject as what the change does, in the imperative, without a trailing full stop.

## The upstream web client

`desktop/upstream` is the Nightwave Plaza web client as a git submodule, and it is used
unmodified. Please don't send changes to files under it here. If something in the web client
itself needs fixing, that belongs [upstream](https://github.com/nightwaveplaza/plaza).

## Licence

The project is dual-licensed under MIT and Apache-2.0. By contributing you agree that your
work is licensed the same way.
