# DeskFolders

A Rust-native Windows desktop folder widget manager.

DeskFolders creates separate native windows for folder widgets. The widgets can be moved and resized independently of the manager window. They currently stay above normal application windows; they are not embedded into the Windows desktop layer.

## Current implementation

- Native Windows GUI executable (no console window in Windows builds).
- Folder widgets rendered as separate native, movable and resizable windows.
- Folder position and size are saved and restored between launches.
- Closing a widget removes that folder; it can also be deleted from the manager.
- Folder creation and deletion.
- Light, dark, and system themes.
- Configurable placement grid for newly created folders.
- Settings persisted locally in the user's configuration directory, with visible save errors and a recoverable backup during replacement.
- Per-user installer that upgrades an existing DeskFolders installation in place.

Shortcuts are not yet imported or launched from widgets. Application discovery and drag-and-drop shortcut support remain planned features.

## Installer

Download **DeskFolders-Setup.exe** from the latest GitHub Release and run it. The installer uses a stable application ID and the same per-user install directory for every version, so installing a newer release updates the existing installation while retaining the user's settings.

## Build

On Windows with the stable Rust toolchain:

```powershell
cargo test
cargo check --target x86_64-pc-windows-msvc
cargo build --release --target x86_64-pc-windows-msvc
```

The release workflow builds the Windows executable, packages it with Inno Setup, and publishes the installer as the release asset.

## Roadmap

- [x] Rust-native Windows GUI
- [x] Hide the console window in Windows builds
- [x] Native movable and resizable folder widget windows
- [x] Persist widget positions and sizes
- [x] Light, dark, and system themes
- [x] Configurable initial placement grid
- [x] Upgrade-capable Windows installer
- [ ] Discover installed applications and Windows shortcuts
- [ ] Launch applications from folder widgets
- [ ] Drag-and-drop shortcuts into folder widgets
- [ ] Expand/collapse folder contents
- [ ] Per-monitor DPI polish and widget layout refinement
