# Security

## Reporting a vulnerability

Please report it privately, not in a public issue:

1. Go to the repository's **Security** tab.
2. Choose **Report a vulnerability**.

That opens a private advisory only you and I can see. Include what you found, how to
reproduce it and which version or commit you tested.

I maintain this in my spare time. I will reply as soon as I can, normally within a week, and
keep you posted until a fix is released. I am happy to credit you in the release notes if you
would like that.

## Supported versions

Fixes land on `main` and go out in the next release. Only the latest release is supported.

## What is in scope

- The terminal app, the desktop app and the library crates in this repository.
- How the apps store and send your Plaza login. The session token is kept in the operating
  system's keyring, with a private file as the fallback where no keyring is available.
- The release workflow and the artifacts it publishes.

Problems with plaza.one itself, its API or the upstream web client are for the
[Nightwave Plaza](https://plaza.one) team, not this project.

## Checking a download

Release files are built by this repository's release workflow and carry a signed build
attestation. The README explains how to
[verify a download](README.md#verifying-a-download).
