# Sidecar binaries

Tauri bundles `aria2c` as an `externalBin` (`"externalBin": ["binaries/aria2c"]` in
`src-tauri/tauri.conf.json`). The platform binaries are **not** committed to git
(see `.gitignore`); populate them locally before running `pnpm tauri build`.

## macOS (Apple Silicon)

```sh
brew install aria2
mkdir -p src-tauri/binaries
cp "$(brew --prefix)/bin/aria2c" src-tauri/binaries/aria2c-aarch64-apple-darwin
chmod +x src-tauri/binaries/aria2c-aarch64-apple-darwin
```

Replace `aarch64-apple-darwin` with `x86_64-apple-darwin` for Intel Macs.

## Other platforms

Download a `aria2c` binary for the host target triple and name it
`aria2c-<target-triple>` (or `aria2c-<target-triple>.exe` on Windows) in this
directory. Find your target triple with `rustc -vV | grep host`.

At bundle time Tauri strips the target-triple suffix, so inside the app bundle it
is `Omini ORION.app/Contents/MacOS/aria2c` — which is where
`crates/orion-core/src/downloader.rs` (`find_aria2c`) looks for it next to the
executable.
