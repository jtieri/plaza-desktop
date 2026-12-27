#!/usr/bin/env bash
# Gather what one platform's release build produced into a directory of
# consistently named files, ready to attach to a GitHub release.
#
# usage: collect-release-assets.sh <version> <platform> <out-dir>
#   version   the release version without the leading "v", e.g. 0.2.0
#   platform  <os>-<arch>, e.g. linux-x86_64, macos-aarch64, windows-x86_64
#
# Expects `cargo build --release -p plaza-tui` and `tauri build` to have run.
# Fails if anything the platform should have produced is missing, so a release
# can't quietly go out short of an installer.
set -euo pipefail

if [ $# -ne 3 ]; then
    sed -n '2,10p' "$0" >&2
    exit 2
fi

version=$1
platform=$2
out=$3
os=${platform%%-*}

root=$(cd "$(dirname "$0")/../.." && pwd)
release="$root/target/release"
bundles="$release/bundle"

mkdir -p "$out"
out=$(cd "$out" && pwd)

# The terminal app: the binary with the README and licences beside it.
tui="plaza-tui-$version-$platform"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/$tui"
cp "$root"/README.md "$root"/LICENSE-MIT "$root"/LICENSE-APACHE "$stage/$tui/"

if [ "$os" = windows ]; then
    cp "$release/plaza-tui.exe" "$stage/$tui/"
    (cd "$stage" && 7z a -bso0 "$out/$tui.zip" "$tui")
else
    cp "$release/plaza-tui" "$stage/$tui/"
    tar -C "$stage" -czf "$out/$tui.tar.gz" "$tui"
fi

# The desktop app's installers. Tauri names them after the product ("Plaza
# Desktop_0.2.0_amd64.deb"), with its own idea of each architecture's name.
case $os in
    linux) kinds="deb/*.deb rpm/*.rpm appimage/*.AppImage" ;;
    macos) kinds="dmg/*.dmg" ;;
    windows) kinds="msi/*.msi nsis/*.exe" ;;
    *)
        echo "unknown platform: $platform" >&2
        exit 2
        ;;
esac

for kind in $kinds; do
    dir=${kind%%/*}
    ext=${kind##*.}
    shopt -s nullglob
    found=("$bundles/$dir"/*."$ext")
    shopt -u nullglob
    if [ ${#found[@]} -ne 1 ]; then
        echo "expected one .$ext in $bundles/$dir, found ${#found[@]}" >&2
        exit 1
    fi
    # Windows has two installers; the NSIS one is the plain setup program.
    suffix=""
    [ "$dir" = nsis ] && suffix="-setup"
    cp "${found[0]}" "$out/plaza-desktop-$version-$platform$suffix.$ext"
done

ls -l "$out"
