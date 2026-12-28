# 07 — Development

**English** · [Français](../07-developpement.md) · [Documentation](../README.md)

## Setup

Install Rust satisfying `rust-version` in `Cargo.toml` (**1.95** minimum), plus [Linux packages](06-installation.md#linux-build-dependencies) when applicable.

```sh
git clone https://github.com/abnd-corp/Abcom.git
cd Abcom
git config core.hooksPath .githooks
cargo build --locked
```

Optional service configuration is covered by [installation](06-installation.md). Never commit credentials.

Python 3 is required for documentation checks, with no additional Python packages. It is not an Abcom runtime dependency.

## Checks before contributing

```sh
make check
# Documentation only / Documentation seule
make check-docs
```

`make check` runs:

```sh
cargo fmt --all --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --all-features --locked
```

Also check the minimal configuration:

```sh
cargo check --all-targets --no-default-features --locked
cargo test --no-default-features --locked
```

Network tests use real local sockets. A sandbox that prohibits them produces permission failures; distinguish that restriction from an application regression.

The 11 November 2026 local validation on macOS passed **642 tests** with all features and **640** with default features disabled: 634 or 632 library tests, 2 binary tests, 1 P2P integration test and 5 external interaction tests. The KSNI test on a private D-Bus session is reserved for Linux CI; its execution and rendering on an actual Linux desktop remain to be confirmed. The [audit log](08-history-and-audits.md) records the environment and checks not performed. This dated result does not replace rerunning the checks.

## Test organization

Unit tests live in `src/tests/`, connected from their corresponding module:

```rust
#[cfg(test)]
#[path = "../tests/test_app_groups.rs"]
mod tests;
```

New modules get their own test file. A few historical modules retain inline tests. Scenarios in `tests/` use the public API. `bash scripts/integration_test.sh` runs only the authenticated TCP P2P exchange. Process-level discovery and native integrations remain in the [manual checklist](10-testing.md).

## Native e2e tests

`scripts/e2e/` runs the **real** application on the macOS host and on the local lab virtual machines: two isolated instances (`ABCOM_INSTANCE=91` and `92`), then checks start-up, the window (Windows), mutual discovery, the tray and shutdown, with logs, and screenshots in the VMs only: the host shows the user's personal windows.

| Profile | Expected tray |
| --- | --- |
| `host` (macOS), `windows`, `linux-kde`, `linux-xfce`, `linux-gnome-tray` | present: each instance registers |
| `linux-gnome` (stock GNOME) | absent: the application reports that the close button will quit instead of hiding it |

Nothing is compiled inside the VMs. The "Binaire e2e" CI job publishes `abcom-linux-aarch64`, `abcom-windows-x86_64.exe`, `abcom-windows-aarch64.exe` (with their installers) and `abcom-macos-aarch64` for every run, kept for seven days; it also checks that the release's universal macOS binary builds:

```bash
gh run download <run-id> -p 'e2e-*' -D e2e-artifacts
export ABCOM_LAB=/absolute/path/to/Test-local/lab.py
make e2e P=all A=e2e-artifacts        # or P="host linux-kde"
```

The lab is never copied into the repository: `run.py` calls `lab.py` by its absolute path, starts one profile at a time, uploads the binary and the scenario, runs it in the test user's session, collects the results and restores the clean snapshot. Results land in the lab's `results/abcom-e2e-<date>/` (`summary.json`, one folder per profile). Message, file and group event exchanges will be added with the scripted peer from issue #86.

## Update test bench

`make update-lab` replays automatic updates end to end on macOS, Linux or Windows, without publishing a release. `scripts/update_lab.py`:
- builds three release versions of the same code with the `update-test` feature: N (1.0.0-beta.90), N+1 and a deliberately broken N+2;
- packages them in the release format and signs them with the CI script `scripts/sign_release.sh`, using a throwaway key;
- serves a fake GitHub API on `127.0.0.1`;
- installs N in a test folder (`--install-dir ~/Applications/…` for a real location) and starts it as instance 9, with separate ports and data. The user's profile is never touched.

The scenario checks:
- in-place installation of N+1;
- the supervised restart and the confirmation (backup removed);
- then the rejection of the broken version, the return to N+1, its relaunch, and that it is not reinstalled afterwards.

`make update-lab-manual` starts N and lets you click “Restart to update” yourself. The `update-lab.yml` workflow replays the scenario on Ubuntu (x86-64 and ARM64), macOS and Windows (x86-64 and ARM64) for every PR touching updates. On Windows x86-64, `--installer` also installs N with the Inno Setup installer and checks the version shown in “Installed apps” after the rollback. Success leaves nothing behind; failure keeps the test folder and logs.

The `update-test` feature only changes the release listing, the trusted key and the reported version. Everything else is production code. It is never built into a release, and without it the `ABCOM_UPDATE_TEST_*` variables have no effect (unit test).

## Contribution and workflow

[CONTRIBUTING.md](../../CONTRIBUTING.md) contains the repository's code and commit rules in French. The [Abnd charter](https://github.com/abnd-corp/gouvernance/blob/main/CHARTE.md), also in French, governs organization workflow. These authoritative files are not duplicated or rewritten in the guides.

- Work on a `feature/…` branch; associate a PR with an issue and milestone as required by the charter.
- Propose changes through a PR and follow the organization's promotion flow.
- Commit messages use `type(scope): description` in French, imperative, lowercase after `:` and no final period. Keep one intention per commit.
- Agents never push without explicit approval and never add a `Co-Authored-By` trailer. Merging requires an explicit human instruction and the required checks and reviews.

For documentation changes, update both languages and run the link checker. The [documentation index](../README.md#maintaining-these-guides) explains the translation contract.

## Continuous integration

| Workflow | Purpose |
|---|---|
| [ci-dev.yml](../../.github/workflows/ci-dev.yml) | Formatting, Clippy, release build, Linux tests, MSRV, minimal build, macOS/Windows checks, coverage and dependency audit |
| [ci-main.yml](../../.github/workflows/ci-main.yml) | Delivery checks and P2P scenario |
| [release.yml](../../.github/workflows/release.yml) | Linux x86-64 and ARM64 archives (Ubuntu 22.04 glibc), universal macOS app (Apple silicon and Intel), Windows x86-64 and ARM64 with their installers, and `SHA256SUMS.txt` on `v*` tags or manual dispatch. Builds run in the `release` GitHub environment (`v*` tags and `main` only), which provides the `ABCOM_KLIPY_API_KEY` secret; without it the release fails |
| [dependencies.yml](../../.github/workflows/dependencies.yml) | Dependency monitoring |

The MSRV comes from `rust-version`, not from whichever toolchain is currently stable. Compilation checks do not certify tray behavior, notifications, native pickers or accessibility on all three platforms.

## Dependencies and security

```sh
cargo audit
cargo deny --locked check licenses sources bans
cargo deny --locked check advisories
```

`Cargo.lock` is versioned. Justify new dependencies, enable only the necessary features, and keep unrelated dependency upgrades separate. The [11 November audit](08-history-and-audits.md) records unresolved RustSec advisories; passing application tests does not make that audit pass.

### Release signatures

The publish job signs every release file with [minisign](https://jedisct1.github.io/minisign/) (`scripts/sign_release.sh`). The trusted comment `abcom <version> <file>` binds each file to its version, so automatic updates reject an old signed artefact served as a new one. The secret key only exists in the `ABCOM_UPDATE_SIGNING_KEY` secret of the `release` GitHub environment, limited to `v*` tags and `main`. Publishing fails if the tag is not on `main`, if the secret is missing or if a signature does not verify with `assets/update/release.pub`.

Key creation happens once, by a maintainer (R18): `scripts/create_update_keys.sh` sends the release key straight into the secret without displaying it, creates a password-protected backup key to keep offline, and writes both public keys to `assets/update/`. The application trusts both: if the release key is lost or compromised, the next release, published with the backup key, can introduce a new key without breaking installations.

The renderer uses eframe/egui **0.37** with **wgpu**. Do not restore eframe's default features and accidentally add its Glow renderer. On macOS the current graph should not link Glow; on other systems wgpu can include its own GLES fallback dependency.

Release builds use thin LTO, one codegen unit, stripped symbols and `panic = "abort"`. Publish timing and memory measurements with their date and release-build environment.

## Useful scripts

| Script | Purpose |
|---|---|
| [run-multi.sh](../../scripts/run-multi.sh) | Multiple local instances |
| [seed-demo.py](../../scripts/seed-demo.py) | Demo data |
| [integration_test.sh](../../scripts/integration_test.sh) | Headless P2P test |
| [check_docs.py](../../scripts/check_docs.py) | EN/FR pairs, links, anchors and test IDs |
| [generate_branding.py](../../scripts/generate_branding.py) | SVG sources and graphic export manifest |
| [build-and-distribute.sh](../../scripts/build-and-distribute.sh) | Local distribution archive |
| [install-windows.ps1](../../scripts/install-windows.ps1) | Windows installation |
| [abcom-install.sh](../../scripts/abcom-install.sh) | Linux binary installation |
| [uninstall.sh](../../scripts/uninstall.sh) | Linux removal |

## Bundled assets

Application code is licensed under [AGPL-3.0-or-later](../../LICENSE). Fonts and emojis retain their own licenses, recorded in their assets and Settings → Credits. Noto Sans, Noto Sans Symbols 2, Inter and the suggested fonts use OFL-1.1. GNU Unifont offers OFL-1.1 or GPLv2+ with the font embedding exception. Read the applicable notices in [assets/fonts](../../assets/fonts/).

Fallback glyphs cover non-Latin scripts; conversation emojis use embedded PNG artwork. Check coverage tests before changing that chain.

The [SVG/PNG asset pack](../../assets/branding/README.md) contains symbols, wordmarks and icon variants. Its documentation covers reproducible exports with the existing SVG dependency and the use of macOS tray template masks.
