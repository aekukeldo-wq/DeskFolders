# DeskFolders

A Rust-native Windows desktop folder widget manager.

DeskFolders keeps the Windows desktop as the desktop: each folder is rendered as its own native, movable, resizable widget window. The small DeskFolders manager window is used to create folders and adjust appearance.

## Current implementation

- Native Windows GUI executable (no console window in Windows builds).
- Folder widgets rendered as separate native windows, positioned from saved coordinates and kept above other windows.
- Folder creation and deletion.
- Light, dark, and system themes.
- Configurable placement grid.
- Settings persisted locally in the user's configuration directory.
- Per-user installer that upgrades an existing DeskFolders installation in place.

## Installer

Download **DeskFolders-Setup.exe** from the latest GitHub Release and run it. The installer uses a stable application ID and the same per-user install directory for every version, so installing a newer release updates the existing installation while retaining the user's settings.

## Build

On Windows with the stable Rust toolchain:

```powershell
cargo build --release --target x86_64-pc-windows-msvc
```

The release workflow builds the Windows executable, packages it with Inno Setup, and publishes the installer as the release asset.

## Roadmap

- [x] Rust-native Windows GUI
- [x] Hide the console window in Windows builds
- [x] Native folder widget windows on the desktop
- [x] Light, dark, and system themes
- [x] Configurable grid and saved folder positions
- [x] Upgrade-capable Windows installer
- [ ] Discover installed applications and Windows shortcuts
- [ ] Drag-and-drop shortcuts into folder widgets
- [ ] Expand/collapse folder contents
- [ ] Per-monitor DPI polish and widget layout refinement
