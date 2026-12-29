**English** · [Français](stack.fr.md)

# Stack and upstream maintenance

The exact resolved versions are in `Cargo.lock`; direct requirements and features are in `Cargo.toml`. Read upstream release notes before changing these requirements. A version is adopted seven days after its publication, security fixes excepted.

| Component | Current requirement | Upstream changes |
| --- | --- | --- |
| Rust | 1.95 minimum | [Release notes](https://doc.rust-lang.org/stable/releases.html) |
| egui / eframe | 0.38.1 | [Changelog](https://github.com/emilk/egui/blob/main/CHANGELOG.md) |
| Tokio | 1.55.0 | [Changelog](https://github.com/tokio-rs/tokio/blob/master/tokio/CHANGELOG.md) |
| rusqlite | 0.44.0, bundled SQLite | [Changelog](https://github.com/rusqlite/rusqlite/blob/master/CHANGELOG.md) |
| tray-icon | 0.28.0, KSNI backend | [Releases](https://github.com/tauri-apps/tray-icon/releases) |
| Linux accessibility / D-Bus | AccessKit, AT-SPI and KSNI ported to zbus 6 | [Local patches and provenance](../vendor/README.md) |

## Held back

| Component | Kept at | Reason |
| --- | --- | --- |
| ehttp | 0.7.3 | `egui_extras` 0.38 still requires 0.7; 0.8 would add a second copy |
| ureq | ~3.5.2 | 3.6 switches TLS from `ring` to `aws-lc-rs`, which needs a C toolchain with CMake and NASM |
| KSNI | 0.3.7, patched | 0.3.8 and 0.3.9 stay on zbus 5; `tray-icon` does not accept 0.4 yet |
| AT-SPI | 0.29, patched | AccessKit requires this series |
| windows-sys | 0.61.2 | Shared with eframe and winit; a newer direct requirement would add a second copy |

The D-Bus maintenance decision and removal conditions are recorded in [ADR 0001](adr/0001-dbus-maintained.md). General VM configuration and results belong to the shared Test-local workspace, not this repository.
