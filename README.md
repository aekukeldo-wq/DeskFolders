# DeskFolders

A Rust-first desktop folder widget manager for Windows.

> Early foundation / v0.1.0

DeskFolders is designed around small, resizable folder widgets that can be arranged on a fine invisible grid. The current foundation includes a native Rust control app, light/dark/system themes, a configurable grid step, folder creation, drag interaction, and local settings persistence.

## Current status

This first build is a **layout and interaction prototype**. The canvas is an in-app preview: actual independent desktop overlay widgets, Windows shortcut discovery/drag-and-drop, and shell integration are planned next and are not claimed as implemented yet.

## Tech

- Rust
- eframe / egui native desktop UI
- JSON settings stored in the platform config directory

## Build

```powershell
cargo build --release
```

## Roadmap

- [x] Rust-native application foundation
- [x] Light, dark, and system themes
- [x] Fine configurable snap grid
- [x] Folder creation and saved layout
- [ ] Independent transparent desktop widget windows
- [ ] Real Windows shortcut drag-and-drop
- [ ] Folder expand/collapse animation
- [ ] Widget sizing presets and per-monitor DPI support
