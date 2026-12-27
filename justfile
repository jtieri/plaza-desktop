# Developer tasks for plaza-tui. Run `just <recipe>`, or `just` to list them.
#
# The plain recipes cover the terminal app and its libraries. The desktop app needs
# Node and a webview toolchain on top, so it has its own `desktop-*` recipes and
# stays out of the way of anyone who only works on the TUI.

# Every crate except the desktop app.
core := "--workspace --exclude plaza-desktop"

# List available recipes.
default:
    @just --list

# Format all code.
fmt:
    cargo fmt --all

# Check formatting without writing changes.
fmt-check:
    cargo fmt --all --check

# Lint the TUI and libraries, denying warnings.
lint:
    cargo clippy {{core}} --all-targets --all-features -- -D warnings

# Run the test suite.
test:
    cargo test {{core}}

# Build the API docs.
doc:
    RUSTDOCFLAGS="-D warnings" cargo doc {{core}} --no-deps

# Run the full local quality gate (mirrors CI): formatting, lints, tests, docs.
ci: fmt-check lint test doc

# Run the application (e.g. `just run --stream-quality ogg`).
run *args:
    cargo run -p plaza-tui -- {{args}}

# Build an optimized release binary.
release:
    cargo build --release -p plaza-tui

# Run the live-network smoke tests against radio.plaza.one (normally skipped).
smoke:
    cargo test -p plaza-audio -- --ignored --nocapture

# Fetch the upstream UI and install the desktop app's JavaScript dependencies.
desktop-setup:
    git submodule update --init desktop/upstream
    cd desktop && npm ci --ignore-scripts

# Run the desktop app against the Vite dev server, with hot reload.
desktop-dev:
    cd desktop && npx tauri dev

# Build the desktop app and its installers for this platform.
desktop-build *args:
    cd desktop && npx tauri build {{args}}

# Type-check, test and bundle the desktop UI. The bundle is what the Rust side embeds.
desktop-ui:
    cd desktop && npm run check:upstream-deps
    cd desktop && npm test
    cd desktop && npm run build

# Lint the desktop app's Rust side, denying warnings.
desktop-lint:
    cargo clippy -p plaza-desktop --all-targets --all-features -- -D warnings

# Run the desktop app's Rust tests.
desktop-test:
    cargo test -p plaza-desktop

# Build the desktop app's API docs.
desktop-doc:
    RUSTDOCFLAGS="-D warnings" cargo doc -p plaza-desktop --no-deps

# Run the desktop quality gate (mirrors CI). The UI goes first: the crate embeds it.
desktop-ci: fmt-check desktop-ui desktop-lint desktop-test desktop-doc
