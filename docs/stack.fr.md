[English](stack.md) · **Français**

# Stack et entretien des dépendances

`Cargo.lock` contient les versions exactes résolues ; `Cargo.toml` fixe les dépendances directes et fonctionnalités. Lire les notes amont avant de modifier ces contraintes. Une version est adoptée sept jours après sa publication, hors correctif de sécurité.

| Composant | Contrainte actuelle | Changements amont |
| --- | --- | --- |
| Rust | 1.95 minimum | [Notes de version](https://doc.rust-lang.org/stable/releases.html) |
| egui / eframe | 0.38.1 | [Changelog](https://github.com/emilk/egui/blob/main/CHANGELOG.md) |
| Tokio | 1.55.0 | [Changelog](https://github.com/tokio-rs/tokio/blob/master/tokio/CHANGELOG.md) |
| rusqlite | 0.44.0, SQLite embarqué | [Changelog](https://github.com/rusqlite/rusqlite/blob/master/CHANGELOG.md) |
| tray-icon | 0.28.0, backend KSNI | [Versions](https://github.com/tauri-apps/tray-icon/releases) |
| Accessibilité Linux / D-Bus | AccessKit, AT-SPI et KSNI portés vers zbus 6 | [Correctifs locaux et provenance](../vendor/README.fr.md) |

## Composants retenus

| Composant | Version gardée | Raison |
| --- | --- | --- |
| ehttp | 0.7.3 | `egui_extras` 0.38 demande encore 0.7 ; 0.8 ajouterait une seconde copie |
| ureq | ~3.5.2 | 3.6 fait passer TLS de `ring` à `aws-lc-rs`, qui demande une chaîne C avec CMake et NASM |
| KSNI | 0.3.7, corrigé | 0.3.8 et 0.3.9 restent sur zbus 5 ; `tray-icon` n'accepte pas encore 0.4 |
| AT-SPI | 0.29, corrigé | AccessKit demande cette série |
| windows-sys | 0.61.2 | Partagé avec eframe et winit ; une contrainte directe plus récente ajouterait une seconde copie |

La décision D-Bus et les conditions de retrait figurent dans [l'ADR 0001](adr/0001-dbus-maintained.fr.md). Configuration et résultats des VM restent dans le workspace partagé Test-local, hors de ce dépôt.
