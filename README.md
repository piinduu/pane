# Pane

A lightweight macOS-style desktop shell for Windows 11: a top menu bar and a bottom dock,
built with Tauri 2, Rust and Vue 3.

The goal is to look good while staying light enough for low-end hardware: near-zero CPU
at idle, no animation loops, and glass effects rendered by DWM instead of the web view.

## Status

Early development. Nothing is usable yet.

## Requirements

- Windows 11
- Node.js 22.12 or later
- Rust (stable, MSVC toolchain) and the Visual Studio C++ Build Tools
- WebView2 runtime (preinstalled on Windows 11)

## Development

```sh
npm install
npm run tauri dev
```

Checks run in CI:

```sh
npm run check                                   # lint, typecheck, tests
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
