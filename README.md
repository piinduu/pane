# Pane

A macOS-style desktop shell for Windows 11: a menu bar at the top and a dock at the bottom,
built with Tauri 2, Rust and Vue 3.

The goal is to look good while staying light enough for low-end hardware. The menu
bar is clear, and Rust picks the colour of its text from the wallpaper behind it. The glass of the
dock is not rendered live: Rust blurs the wallpaper once per change and the web view only shows a
still image, so there are no animation loops and CPU use at idle is close to zero. If Windows has
transparency effects off or battery saver on, Pane falls back to a solid background.

## What it does

- **Menu bar** on every monitor, reserving its space with an AppBar so maximized windows stay
  below it. It has a clock that opens Windows' notifications and calendar, now-playing controls,
  network, volume with a list of output devices, battery, a control center with Wi-Fi, Bluetooth
  and appearance, a button that opens the hidden tray icons, and the Pane menu to lock, sleep,
  restart, shut down, sign out or quit Pane.
- **Dock** at the bottom of one monitor at a time. It shows the apps pinned in `config.toml`
  and a mark under the ones that are running, opens live previews of an app's windows, and has a
  button for Start. It stays on the primary monitor and moves to another one only while a
  fullscreen app covers the primary or a game runs there, also in a window.
- **Windows taskbar** hidden while Pane runs and put back when it exits, also after a crash or a
  restart of Explorer. Pane does not replace `explorer.exe`.
- **Autostart**: a release build starts at sign-in, through a scheduled task that the uninstaller
  removes. `general.autostart` in `config.toml` turns it off.

## Status

It is used daily on Windows 11 (build 26300), with one and two monitors at 100% scale, and has been
tried at 125%. Laptops with a battery and Wi-Fi have only been tested with unit tests. Memory is
dominated by WebView2: about 220 MB in total with one monitor and 270 MB with two.

Installers are on the [releases page](https://github.com/piinduu/pane/releases), or you can build
one (see below). They are not code signed, so SmartScreen will warn when you run one.

## Settings

`%APPDATA%\com.piinduu.pane\config.toml` is created on the first run and applies as soon as it
is saved. Every key is optional, and the file below is what Pane does without it.

```toml
[general]
autostart = true             # start at sign-in; false removes the scheduled task
hide_in_fullscreen = true    # hide the bars on a monitor with a fullscreen app or a game
shell = "pane"               # "windows" gives the taskbar back and draws no dock

[menubar]
# From left to right, before the clock, which is always last.
widgets = ["hidden-icons", "music", "network", "volume", "battery", "control-center"]

[theme]
glass = "auto"               # "off" draws solid bars and panels

[dock]
size = 1.0                   # 0.5 to 1.5, on top of the size that fits the monitor

[[dock.apps]]                # the apps pinned to the dock, each with an optional name and icon
app = "Microsoft.Windows.Explorer"
```

A file that does not parse is ignored until it does, and Pane keeps what it had.

## Log

An installed Pane writes its errors, and when it starts and exits, to
`%LOCALAPPDATA%\com.piinduu.pane\pane.log`. The file starts over at 512 KB and the one before it
stays as `pane.old.log`. It never leaves the computer, but it can contain names of apps and paths of
files, so read it before attaching it to an issue.

## Requirements

- Windows 11
- Node.js 22.12 or later
- Rust (stable, MSVC toolchain) and the Visual Studio C++ Build Tools
- WebView2 runtime (preinstalled on Windows 11)

## Development

```sh
npm install
npm run tauri dev       # development
npm run tauri build     # installer, in src-tauri/target/release/bundle/nsis/
```

Checks run in CI:

```sh
npm run check                                   # lint, typecheck, tests
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## License

[PolyForm Noncommercial 1.0.0](LICENSE). You can use, change and share Pane for any noncommercial
purpose, but not sell it or use it in a commercial product.
