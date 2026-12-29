# 07 — Développement

[English](en/07-development.md) · **Français** · [Documentation](README.fr.md)

## Mise en place

Installer Rust (version minimale déclarée dans `Cargo.toml` : **1.95**) et les [paquets Linux](06-installation.md#dépendances-système-sous-linux) si nécessaire.

```sh
git clone https://github.com/abnd-corp/Abcom.git
cd Abcom
git config core.hooksPath .githooks
cargo build --locked
```

La configuration des services optionnels est décrite dans le [guide d'installation](06-installation.md). Ne jamais versionner de secret.

Python 3 est nécessaire au contrôle documentaire, sans paquet Python supplémentaire. Il ne fait pas partie des dépendances d’exécution d’Abcom.

## Contrôles avant contribution

```sh
make check
# Documentation only / Documentation seule
make check-docs
```

`make check` exécute :

```sh
cargo fmt --all --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --all-features --locked
```

Pour vérifier aussi la configuration minimale :

```sh
cargo check --all-targets --no-default-features --locked
cargo test --no-default-features --locked
```

Les tests réseau ouvrent de vraies sockets locales : un bac à sable qui les interdit produit des échecs de permissions. Ne pas confondre cette restriction avec une régression réseau.

Dernière validation locale du 11 novembre 2026 sur macOS : **642 tests réussis** avec toutes les fonctionnalités, **640** sans fonctionnalités par défaut. Répartition : 634 ou 632 dans la bibliothèque, 2 dans le binaire, 1 scénario P2P et 5 tests d'interaction externes. Le test KSNI sur bus D-Bus privé est réservé à la CI Linux ; son exécution et le rendu sur un vrai bureau Linux restent à confirmer. Le [compte rendu](08-historique-et-audits.md) précise l'environnement et les contrôles non effectués. Ce relevé daté ne remplace pas une nouvelle exécution.

## Organisation des tests

Les tests unitaires vivent dans `src/tests/`, raccordés au module testé :

```rust
#[cfg(test)]
#[path = "../tests/test_app_groups.rs"]
mod tests;
```

Un nouveau module reçoit son fichier de tests. Quelques modules historiques gardent des tests inline ; les scénarios de `tests/` utilisent l'API publique. `bash scripts/integration_test.sh` rejoue uniquement l'échange P2P authentifié sur TCP. La découverte entre processus et les intégrations natives restent au [cahier de tests](10-cahier-de-tests.md).

## Tests e2e natifs

`scripts/e2e/` lance l'application **réelle** sur l'hôte macOS et sur les machines virtuelles du laboratoire local : deux instances isolées (`ABCOM_INSTANCE=91` et `92`), puis vérification du démarrage, de la fenêtre (Windows), de la découverte mutuelle, du tray et de l'arrêt, avec journaux, et captures d'écran dans les VM seulement : l'hôte montre les fenêtres personnelles de l'utilisateur.

| Profil | Tray attendu |
| --- | --- |
| `host` (macOS), `windows`, `linux-kde`, `linux-xfce`, `linux-gnome-tray` | présent : chaque instance s'enregistre |
| `linux-gnome` (GNOME standard) | absent : l'application annonce que la croix la quittera au lieu de la cacher |

Rien n'est compilé dans les VM. Le job CI « Binaire e2e » publie pour chaque exécution `abcom-linux-aarch64`, `abcom-windows-x86_64.exe`, `abcom-windows-aarch64.exe` (avec leurs installateurs) et `abcom-macos-aarch64`, conservés sept jours ; il vérifie aussi la construction du binaire macOS universel de la release :

```bash
gh run download <id-du-run> -p 'e2e-*' -D e2e-artifacts
export ABCOM_LAB=/chemin/absolu/vers/Test-local/lab.py
make e2e P=all A=e2e-artifacts        # ou P="host linux-kde"
```

Le laboratoire n'est jamais copié dans le dépôt : `run.py` appelle `lab.py` par son chemin absolu, démarre un profil à la fois, y dépose le binaire et le scénario, l'exécute dans la session de l'utilisateur de test, récupère les résultats puis restaure l'instantané propre. Les résultats arrivent dans `results/abcom-e2e-<date>/` du laboratoire (`summary.json`, un dossier par profil). L'échange de messages, de fichiers et d'événements de groupe s'ajoutera avec le pair scripté de l'issue #86.

## Banc d'essai de la mise à jour

`make update-lab` rejoue la mise à jour automatique de bout en bout, sous macOS, Linux ou Windows, sans publier de release. Le script `scripts/update_lab.py` :
- construit trois versions du même code en release avec la feature `update-test` : N (1.0.0-beta.90), N+1 et N+2 volontairement cassée ;
- les empaquette au format de la release et les signe avec `scripts/sign_release.sh`, le script de la CI, avec une clé jetable ;
- sert une fausse API GitHub sur `127.0.0.1` ;
- installe N dans un dossier d'essai (`--install-dir ~/Applications/…` pour un emplacement réel) et le lance sur l'instance 9, avec ports et données séparés. Le profil de l'utilisateur n'est jamais touché.

Le scénario vérifie :
- l'installation de N+1 au même emplacement ;
- le redémarrage supervisé et la confirmation (copie de secours retirée) ;
- puis le refus de la version cassée, le retour à N+1, son relancement, et qu'elle n'est pas réinstallée ensuite.

`make update-lab-manual` lance N et laisse cliquer soi-même sur « Redémarrer pour mettre à jour ». Le workflow `update-lab.yml` rejoue le scénario sous Ubuntu (x86-64 et ARM64), macOS et Windows (x86-64 et ARM64) à chaque PR qui touche la mise à jour. Sous Windows x86-64, `--installer` installe aussi N avec l'installateur Inno Setup et vérifie la version affichée par « Applications installées » après le retour arrière. Un succès ne laisse rien ; un échec garde le dossier d'essai et les journaux.

La feature `update-test` ne change que la liste des releases, la clé de confiance et la version annoncée. Tout le reste est le code de production. Elle n'est jamais compilée dans une release, et sans elle les variables `ABCOM_UPDATE_TEST_*` n'ont aucun effet (test unitaire).

## Contribution et workflow

Les règles de code et de commit sont dans [CONTRIBUTING.md](../CONTRIBUTING.md) ; la [charte Abnd](https://github.com/abnd-corp/gouvernance/blob/main/CHARTE.md) fixe le fonctionnement de l'organisation. Ces fichiers de gouvernance ne sont pas dupliqués ni réécrits dans la documentation.

- Travailler sur une branche `feature/…`, avec une issue et un jalon pour la PR selon la charte.
- Proposer les changements par PR ; suivre le flux de promotion de l'organisation.
- Conserver les commits `type(scope): description` en français, à l'impératif, sans majuscule après `:` ni point final. Une intention par commit.
- Les agents ne poussent jamais sans accord explicite et n'ajoutent aucun trailer `Co-Authored-By`. Un merge demande une instruction humaine explicite et les validations requises.

Pour la documentation : mettre à jour les deux langues et exécuter le contrôle de liens. Le [sommaire](README.fr.md#maintenir-ces-guides) décrit le contrat de traduction.

## Intégration continue

| Workflow | Rôle |
|---|---|
| [ci-dev.yml](../.github/workflows/ci-dev.yml) | Format, Clippy, release, tests Linux, MSRV, compilation minimale, checks macOS/Windows, couverture, audit |
| [ci-main.yml](../.github/workflows/ci-main.yml) | Contrôles de livraison et scénario P2P |
| [release.yml](../.github/workflows/release.yml) | Archives Linux x86-64 et ARM64 (glibc d'Ubuntu 22.04), app macOS universelle (Apple silicon et Intel), Windows x86-64 et ARM64 avec leurs installateurs, et `SHA256SUMS.txt` sur tag `v*` ou lancement manuel. Les builds tournent dans l'environnement GitHub `release` (tags `v*` et `main` seulement), qui fournit le secret `ABCOM_KLIPY_API_KEY` : sans lui, la release échoue |
| [dependencies.yml](../.github/workflows/dependencies.yml) | Veille des dépendances |

La MSRV vient de `rust-version` dans `Cargo.toml`, pas du nom « stable ». Les contrôles de compilation CI ne certifient pas le tray, les notifications, les sélecteurs natifs ou l'accessibilité sur les trois OS.

## Dépendances et sécurité

```sh
cargo audit
cargo deny --locked check licenses sources bans
cargo deny --locked check advisories
```

`Cargo.lock` est versionné. Justifier les nouvelles dépendances, limiter leurs fonctionnalités et ne pas monter leurs versions dans un correctif sans rapport. Le [relevé du 11 novembre](08-historique-et-audits.md) signale des avis RustSec non résolus ; les tests applicatifs verts ne rendent pas cet audit vert.

### Signature des releases

Chaque fichier de release est signé avec [minisign](https://jedisct1.github.io/minisign/) par le job de publication (`scripts/sign_release.sh`). Le commentaire de confiance `abcom <version> <fichier>` lie le fichier à sa version : la mise à jour automatique refuse un ancien artefact signé resservi comme nouveau. La clé secrète n'existe que dans le secret `ABCOM_UPDATE_SIGNING_KEY` de l'environnement GitHub `release`, réservé aux tags `v*` et à `main`. La publication échoue si le tag ne désigne pas un commit de `main`, si le secret manque ou si une signature ne se vérifie pas avec `assets/update/release.pub`.

Création, une seule fois et par un dirigeant (R18) : `scripts/create_update_keys.sh`. Le script envoie la clé de release dans le secret sans l'afficher, crée une clé de secours protégée par mot de passe à garder hors ligne, et écrit les deux clés publiques dans `assets/update/`. L'application fait confiance aux deux : si la clé de release est perdue ou compromise, une nouvelle clé signée par la release suivante, publiée avec la clé de secours, prend le relais sans casser les installations.

Le rendu utilise eframe/egui **0.37** avec **wgpu**. Ne pas réactiver les features par défaut d'eframe qui introduiraient le renderer Glow. Sur macOS, la chaîne actuelle ne doit pas relier Glow ; ailleurs wgpu peut tirer sa propre dépendance GLES de repli.

Le profil release utilise LTO thin, une unité de codegen, suppression des symboles et `panic = "abort"`. Les mesures de temps et de mémoire destinées à une publication doivent être faites en release et datées.

## Scripts utiles

| Script | Rôle |
|---|---|
| [run-multi.sh](../scripts/run-multi.sh) | Plusieurs instances locales |
| [seed-demo.py](../scripts/seed-demo.py) | Données de démonstration |
| [integration_test.sh](../scripts/integration_test.sh) | Test P2P headless |
| [check_docs.py](../scripts/check_docs.py) | Paires EN/FR, liens, ancres et identifiants de tests |
| [generate_branding.py](../scripts/generate_branding.py) | Sources SVG et liste des exports graphiques |
| [build-and-distribute.sh](../scripts/build-and-distribute.sh) | Archive de distribution locale |
| [install-windows.ps1](../scripts/install-windows.ps1) | Installation Windows |
| [abcom-install.sh](../scripts/abcom-install.sh) | Installation Linux depuis un binaire |
| [uninstall.sh](../scripts/uninstall.sh) | Désinstallation Linux |

## Ressources embarquées

Le code est sous [AGPL-3.0-or-later](../LICENSE). Les polices et emojis ont leurs propres licences, présentes dans les ressources et dans Paramètres → Crédits. Noto Sans, Noto Sans Symbols 2, Inter et les polices proposées sont sous OFL-1.1 ; GNU Unifont offre OFL-1.1 ou GPLv2+ avec exception d'embarquement. Consulter les notices de [assets/fonts](../assets/fonts/) pour les textes applicables.

Les glyphes de repli couvrent les écritures non latines ; les emojis des conversations utilisent les PNG embarqués. Vérifier les tests de couverture avant de modifier cette chaîne.

Le [pack graphique SVG/PNG](../assets/branding/README.fr.md) contient les symboles, logotypes et variantes d'icônes. Sa documentation décrit les exports reproductibles avec la dépendance SVG déjà présente et l'usage des masques du tray macOS.
