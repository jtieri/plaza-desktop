## Downloads

| | Linux | macOS | Windows |
| --- | --- | --- | --- |
| **Plaza Desktop** | `.deb`, `.rpm`, `.AppImage` | `.dmg` | `-setup.exe`, `.msi` |
| **plaza-tui** | `.tar.gz` | `.tar.gz` | `.zip` |

`x86_64` is Intel/AMD. `aarch64` is ARM, which includes Apple Silicon.

The installers are not code-signed. macOS will refuse to open the app the first time: right-click it and choose Open, or run `xattr -dr com.apple.quarantine "/Applications/Plaza Desktop.app"`. Windows SmartScreen shows a warning with a "Run anyway" option under "More info".

## Verifying a download

Every file here was built by this repository's release workflow, and each carries a signed attestation saying so. With the [GitHub CLI](https://cli.github.com):

```sh
gh attestation verify <file> --repo {{repo}}
```

Or check the file against the checksum list:

```sh
sha256sum --check --ignore-missing SHA256SUMS
```
