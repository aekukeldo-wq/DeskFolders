# DeskFolders

A Rust-first desktop folder widget manager for Windows.

> Development snapshot / v0.1.0

DeskFolders is designed around small, resizable folder widgets that can be arranged on a fine invisible grid. The current application is an early native control-app prototype with light/dark/system themes, a configurable grid step, folder creation, basic folder-card interaction, and local settings persistence.

## Current status

This is a **layout and interaction prototype**, not a finished desktop-widget application. The canvas is an in-app preview. Folder cards are currently laid out by the prototype UI; their saved desktop coordinates are not yet used to position independent desktop windows.

The following capabilities are not implemented yet:
- Independent transparent widget windows on the Windows desktop
- Windows shortcut discovery and real drag-and-drop
- Integration with the Windows shell
- Expand/collapse animation and production-ready widget resizing

## Tech

- Rust
- eframe / egui native desktop UI
- JSON settings stored in the platform config directory

## Build

On Windows with the stable Rust toolchain:

```powershell
cargo check --target x86_64-pc-windows-msvc
cargo build --release --target x86_64-pc-windows-msvc
```

The GitHub Actions CI workflow runs these checks on pushes to `main` and pull requests targeting `main`.

## Roadmap

- [x] Rust-native application foundation
- [x] Light, dark, and system themes
- [x] Configurable snap-grid setting
- [x] Folder creation and local settings persistence
- [ ] Position folder cards from their saved coordinates on a canvas
- [ ] Independent transparent desktop widget windows
- [ ] Real Windows shortcut discovery and drag-and-drop
- [ ] Folder expand/collapse animation
- [ ] Widget sizing presets and per-monitor DPI support
