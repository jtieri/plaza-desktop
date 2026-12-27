# Releasing

A release is cut by pushing a version tag. The
[release workflow](../.github/workflows/release.yml) builds everything, and what comes out is
a **draft** on GitHub that nobody else can see until it is published.

## Steps

1. Bump `version` under `[workspace.package]` in `Cargo.toml`, and the matching `version` in
   `desktop/package.json`. Run `cargo check` so `Cargo.lock` follows.
2. Run `just ci` and `just desktop-ci`.
3. Merge that to `main`.
4. Tag the merge commit and push the tag:

   ```bash
   git tag -s v0.2.0 -m "v0.2.0"
   git push origin v0.2.0
   ```

5. Wait for the workflow. It takes about twenty minutes, most of it the Intel macOS build.
6. Open the draft under [Releases](https://github.com/jtieri/plaza-desktop/releases), read the
   generated notes, tidy them, and publish.

A tag with a hyphen in it, such as `v0.2.0-rc.1`, becomes a pre-release. That is the way to
try the whole process without announcing anything.

## What the workflow checks and produces

- The tag has to match the version in `Cargo.toml`, or the run stops before building.
- For Linux (x86_64, aarch64), macOS (aarch64, x86_64) and Windows (x86_64):
  - `plaza-tui` as an archive with the README and licences
  - Plaza Desktop as `.deb`, `.rpm` and `.AppImage`, `.dmg`, or `.msi` and `-setup.exe`
- `SHA256SUMS` over all of it.
- A build provenance attestation for every file, which is what
  `gh attestation verify <file> --repo jtieri/plaza-desktop` checks.

The release notes are GitHub's generated list of merged pull requests under the fixed header
in [`.github/release-notes.md`](../.github/release-notes.md). Pull request titles end up in
front of users, so they are worth writing well.

## If something goes wrong

- **A build fails.** Nothing has been published. Fix it on `main`, delete the tag
  (`git push --delete origin v0.2.0`, `git tag -d v0.2.0`), and tag again.
- **The draft looks wrong.** Delete the draft and the tag, and start over. A draft has no
  public URL and no notifications went out.
- **After publishing.** Don't replace files on a published release: people may have verified
  the old ones. Cut a patch release instead.

## Changing the workflow

A pull request that touches `.github/workflows/release.yml` or `.github/scripts/` runs all
the builds without publishing, so the change is tested before a tag depends on it. The final
job, which writes the checksums, attests and creates the draft, only runs for a tag.

## Not done yet

The installers are not code-signed. Signing needs an Apple Developer ID with notarization for
macOS and a code-signing certificate for Windows. Until then the release notes tell people
how to get past the first-launch warnings.
