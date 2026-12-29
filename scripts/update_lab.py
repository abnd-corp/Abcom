#!/usr/bin/env python3
"""Banc d'essai local de la mise à jour automatique (macOS, Linux et Windows).

Construit trois versions du même code avec la feature `update-test` : N, N+1 et N+2
volontairement cassée. Il les empaquette et les signe comme la CI de release
(`scripts/sign_release.sh`, clé de test jetable), puis sert une fausse API GitHub sur
127.0.0.1. Il installe N dans un dossier d'essai et le lance sur une instance isolée
(ports et données séparés, profil de l'utilisateur jamais touché).

Tout le reste est le code de production : client HTTP, signature, extraction, essai
`--version`, échange en place, superviseur, compteur de démarrages, retour arrière.

  python3 scripts/update_lab.py            scénario automatique vérifié (N → N+1, N+2 → retour à N+1)
  python3 scripts/update_lab.py --manual   N lancé : cliquer soi-même sur « Redémarrer pour mettre à jour »
  python3 scripts/update_lab.py --installer  Windows : N installée par l'installateur Inno Setup
  python3 scripts/update_lab.py --export DIR  exporte les paquets signés et les listes de releases
                                              pour un serveur de test sur http://localhost:8765
"""

import argparse
import functools
import json
import os
import platform
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import zipfile
from contextlib import closing
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASE, NEXT, BROKEN = "1.0.0-beta.90", "1.0.0-beta.91", "1.0.0-beta.92"
INSTANCE = "9"
TIMEOUT = 180


def log(message):
    print(f"[banc] {message}", flush=True)


def run(command, **kwargs):
    subprocess.run([str(part) for part in command], check=True, **kwargs)


def system():
    if sys.platform == "darwin":
        return "macos"
    if sys.platform.startswith("linux"):
        return "linux"
    if sys.platform == "win32":
        return "windows"
    sys.exit("Banc d'essai prévu pour macOS, Linux et Windows.")


def arch():
    """Architecture de la machine, comme l'application : un Python émulé ne doit pas la masquer."""
    if system() == "windows":
        import winreg
        key = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment"
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, key) as handle:
            machine = winreg.QueryValueEx(handle, "PROCESSOR_ARCHITECTURE")[0]
    else:
        machine = platform.machine()
    machine = machine.lower()
    return {"arm64": "aarch64", "amd64": "x86_64"}.get(machine, machine)


def binary_name():
    return "abcom.exe" if system() == "windows" else "abcom"


def bash():
    """Sous Windows, « bash » seul désignerait celui de WSL : on prend celui de Git."""
    if system() != "windows":
        return "bash"
    git = shutil.which("git")
    candidates = [Path(git).resolve().parents[1] / "bin/bash.exe"] if git else []
    candidates.append(Path(os.environ.get("ProgramFiles", r"C:\Program Files")) / "Git/bin/bash.exe")
    for candidate in candidates:
        if candidate.is_file():
            return candidate
    sys.exit("Git Bash est nécessaire pour signer comme la CI.")


def powershell(script, **variables):
    result = subprocess.run(["powershell.exe", "-NoProfile", "-Command", script],
                            capture_output=True, text=True, env=dict(os.environ, **variables))
    return result.stdout.strip()


def windows_display_version():
    import winreg
    key = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\corp.abnd.abcom_is1"
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as handle:
        return winreg.QueryValueEx(handle, "DisplayVersion")[0]


def data_dir():
    if system() == "windows":
        base = Path(os.environ["APPDATA"])
    else:
        base = Path.home() / ("Library/Application Support" if system() == "macos" else ".local/share")
    path = base / f"abcom-{INSTANCE}"
    assert path.name == f"abcom-{INSTANCE}"
    return path


def write_listing(path, url, versions):
    releases = []
    for version in versions:
        release_url = f"{url}/v{version}"
        assets = [{
            "name": asset.name,
            "size": asset.stat().st_size,
            "browser_download_url": f"{release_url}/{asset.name}",
        } for asset in sorted((path.parent / f"v{version}").iterdir())]
        releases.append({
            "tag_name": f"v{version}",
            "draft": False,
            "prerelease": True,
            "html_url": f"{release_url}/",
            "assets": assets,
        })
    path.write_text(json.dumps(releases, indent=2))


class Lab:
    def __init__(self, work, install_dir=None):
        self.work = work
        self.server_dir = work / "serveur"
        self.install_dir = install_dir or work / "installation"
        self.key = work / "cle-de-test"
        self.published = []
        self.processes = []
        self.installed_by_setup = False
        for path in (self.server_dir, self.install_dir):
            path.mkdir(parents=True, exist_ok=True)

    # -- Construction, comme la CI ---------------------------------------------------------

    def create_test_key(self):
        # minisign 2 crée par défaut des clés SLH-DSA, que l'application ne vérifie pas.
        usage = subprocess.run(["minisign", "-h"], capture_output=True, text=True)
        ed25519 = ["-E"] if "\n-E " in usage.stdout + usage.stderr else []
        run(["minisign", "-G", "-W", *ed25519, "-p", f"{self.key}.pub", "-s", f"{self.key}.key"],
            stdout=subprocess.DEVNULL)

    def build(self, version, broken=False):
        env = dict(os.environ, ABCOM_TEST_VERSION=version)
        env.pop("ABCOM_TEST_CRASH", None)
        if broken:
            env["ABCOM_TEST_CRASH"] = "1"
        log(f"build release {version}{' (cassée)' if broken else ''}")
        target = ROOT / "target" / "update-lab"
        run(["cargo", "build", "--release", "--locked", "--features", "update-test",
             "--target-dir", target], cwd=ROOT, env=env)
        binary = self.work / f"abcom-{version}{Path(binary_name()).suffix}"
        shutil.copy2(target / "release" / binary_name(), binary)
        return binary

    def artifact_name(self):
        if system() == "macos":
            return "abcom-macos-universal.tar.gz"
        if system() == "windows":
            return f"abcom-windows-{arch()}.zip"
        return f"abcom-linux-{arch()}.tar.gz"

    def package(self, binary, version):
        """Même format que la release ; renvoie l'élément installable (.app ou binaire)."""
        stage = self.work / f"paquet-{version}"
        stage.mkdir(exist_ok=True)
        release_dir = self.server_dir / f"v{version}"
        release_dir.mkdir(exist_ok=True)
        archive = release_dir / self.artifact_name()
        if system() == "macos":
            run([sys.executable, ROOT / "scripts/package_macos.py", binary, stage / "Abcom.app"],
                stdout=subprocess.DEVNULL)
            run(["tar", "-czf", archive, "-C", stage, "Abcom.app"])
            installable = stage / "Abcom.app"
        elif system() == "windows":
            installable = stage / "abcom.exe"
            shutil.copy2(binary, installable)
            with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as bundle:
                bundle.write(installable, "abcom.exe")
        else:
            shutil.copy2(binary, stage / "abcom")
            run(["tar", "-czf", archive, "-C", stage, "abcom"])
            installable = stage / "abcom"
        env = dict(os.environ, SIGNING_KEY=Path(f"{self.key}.key").read_text())
        run([bash(), (ROOT / "scripts/sign_release.sh").as_posix(), release_dir.as_posix(), version,
             Path(f"{self.key}.pub").as_posix()], env=env, stdout=subprocess.DEVNULL)
        return installable

    # -- Fausse API GitHub -------------------------------------------------------------------

    def serve(self):
        handler = functools.partial(QuietHandler, directory=str(self.server_dir))
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.url = f"http://127.0.0.1:{self.server.server_address[1]}"
        write_listing(self.server_dir / "releases.json", self.url, self.published)
        log(f"fausse API GitHub : {self.url}/releases.json")

    def publish(self, version):
        self.published.insert(0, version)
        write_listing(self.server_dir / "releases.json", self.url, self.published)
        log(f"release publiée : v{version}")

    # -- Installation et lancement -----------------------------------------------------------

    def install(self, installable):
        target = self.install_dir / installable.name
        if installable.is_dir():
            run(["ditto", installable, target])
        else:
            shutil.copy2(installable, target)
        self.target = target
        self.executable = target / "Contents/MacOS/abcom" if target.suffix == ".app" else target

    def build_installer(self, binary, setup_dir):
        run(["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
             ROOT / "scripts/package_windows.ps1", "-BinaryPath", binary, "-OutputPath", setup_dir,
             "-Arch", arch()])
        return next(Path(setup_dir).glob("*-setup.exe"))

    def export(self, folder, base):
        """Paquets signés, clé publique et, sous Windows, installateur de N."""
        folder.mkdir(parents=True)
        server = folder / "serveur"
        shutil.copytree(self.server_dir, server)
        shutil.copy2(f"{self.key}.pub", folder / "test.pub")
        url = "http://localhost:8765"
        write_listing(server / "releases1.json", url, [NEXT])
        write_listing(server / "releases2.json", url, [BROKEN, NEXT])
        if system() == "windows":
            shutil.copy2(self.build_installer(base, self.work / "installateur"), folder)
        log(f"exporté dans {folder}")

    def run_installer(self, binary):
        """Installe N comme un utilisateur Windows : installateur Inno Setup, sans droits admin."""
        setup = self.build_installer(binary, self.work / "installateur")
        self.install_dir = Path(os.environ["LOCALAPPDATA"]) / "Programs/Abcom"
        if self.install_dir.exists():
            sys.exit(f"{self.install_dir} existe déjà : Abcom est installé, l'essai l'écraserait.")
        run([setup, "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
        self.target = self.executable = self.install_dir / "abcom.exe"
        self.installed_by_setup = True
        assert self.executable.is_file(), f"l'installateur n'a pas posé {self.executable}"

    def uninstall(self):
        uninstaller = self.install_dir / "unins000.exe"
        if uninstaller.is_file():
            run([uninstaller, "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])

    def launch(self, automatic):
        env = dict(os.environ,
                   ABCOM_INSTANCE=INSTANCE,
                   ABCOM_UPDATE_TEST_URL=f"{self.url}/releases.json",
                   ABCOM_UPDATE_TEST_KEY=f"{self.key}.pub")
        env.pop("ABCOM_UPDATE_TEST_AUTORESTART", None)
        if automatic:
            env["ABCOM_UPDATE_TEST_AUTORESTART"] = "1"
        output = open(self.work / "application.log", "ab")
        self.processes.append(subprocess.Popen([self.executable, "labo"], env=env,
                                               stdout=output, stderr=output))
        log(f"version installée lancée : {self.installed_version()}")

    def installed_version(self):
        result = subprocess.run([self.executable, "--version"], capture_output=True, text=True)
        return result.stdout.strip().removeprefix("abcom ")

    def running(self):
        """Une instance lancée depuis l'emplacement d'essai tourne (hors superviseur)."""
        if system() == "windows":
            return bool(powershell(
                "Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -eq $env:LAB_EXE "
                "-and $_.CommandLine -notmatch 'update-supervise' -and $_.CommandLine -match 'labo' }",
                LAB_EXE=str(self.executable)))
        result = subprocess.run(["pgrep", "-f", f"{self.executable} labo"], capture_output=True)
        return result.returncode == 0

    def backup_exists(self):
        return (self.target.parent / f".{self.target.name}.old").exists()

    def pending(self):
        return (data_dir() / "updates/pending").exists()

    def failed_versions(self):
        path = data_dir() / "updates/failed"
        return path.read_text().split() if path.exists() else []

    def save_message(self, content, message_hash):
        path = data_dir() / "abcom.db"
        if not path.is_file():
            return False
        with closing(sqlite3.connect(path, timeout=1)) as conn, conn:
            try:
                table = conn.execute(
                    "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='messages'"
                ).fetchone()
                if not table:
                    return False
                conn.execute(
                    "INSERT INTO messages (hash, from_user, content, timestamp) VALUES (?, ?, ?, ?)",
                    (message_hash, "labo", content, "12:00"),
                )
            except sqlite3.OperationalError as error:
                if error.sqlite_errorcode in (sqlite3.SQLITE_BUSY, sqlite3.SQLITE_LOCKED):
                    return False
                raise
        return True

    def saved_messages(self):
        with closing(sqlite3.connect(data_dir() / "abcom.db")) as conn:
            return {content for (content,) in conn.execute("SELECT content FROM messages")}

    def diagnose(self):
        """Ce qu'il faut pour comprendre un échec depuis les journaux de la CI."""
        if system() == "windows":
            log("processus abcom en cours :")
            print(powershell("Get-CimInstance Win32_Process -Filter \"Name like '%abcom%'\" | "
                             "ForEach-Object { '{0} {1}' -f $_.ExecutablePath, $_.CommandLine }"))
        log(f"attendu : {self.executable} (version {self.installed_version()})")
        for path in [self.work / "application.log", *sorted((data_dir() / "logs").glob("*"))]:
            if path.is_file():
                log(f"--- fin de {path.name}")
                print("\n".join(path.read_text(errors="replace").splitlines()[-40:]))

    def stop(self):
        # Les versions relancées par le superviseur ne sont pas nos fils : on les retrouve
        # par leur chemin, propre au banc d'essai.
        if system() == "windows":
            powershell("Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and "
                       "$_.ExecutablePath.StartsWith($env:LAB_DIR) } | ForEach-Object { "
                       "Stop-Process -Id $_.ProcessId -Force }", LAB_DIR=str(self.install_dir))
            time.sleep(2)
        else:
            subprocess.run(["pkill", "-f", str(self.install_dir)], check=False)
        for process in self.processes:
            if process.poll() is None:
                process.send_signal(signal.SIGTERM)
        if hasattr(self, "server"):
            self.server.shutdown()


class QuietHandler(SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


def use_utf8_output():
    """La console de la CI Windows n'est pas en UTF-8 : sans cela, les accents sont perdus."""
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")


def wait_for(what, condition, timeout=TIMEOUT):
    started = time.monotonic()
    while time.monotonic() - started < timeout:
        if condition():
            log(f"OK  {what} ({time.monotonic() - started:.0f} s)")
            return
        time.sleep(1)
    raise AssertionError(f"ÉCHEC : {what} (après {timeout} s)")


def automatic(lab):
    before_update = "message avant la mise à jour"
    before_rollback = "message après la mise à jour"
    lab.launch(automatic=True)
    wait_for("message d'essai écrit avant la mise à jour", lambda: lab.save_message(before_update, 1))
    lab.publish(NEXT)
    wait_for(f"{NEXT} installée au même emplacement", lambda: lab.installed_version() == NEXT)
    # Sous Windows, la copie de secours en cours d'exécution ne part qu'au démarrage suivant.
    wait_for("redémarrage supervisé puis mise à jour confirmée",
             lambda: lab.processes[0].poll() is not None and not lab.pending()
             and lab.installed_version() == NEXT and (system() == "windows" or not lab.backup_exists()))
    wait_for(f"{NEXT} en marche après le redémarrage", lab.running)
    assert before_update in lab.saved_messages(), "message perdu pendant la mise à jour"

    wait_for("message d'essai écrit avant le retour arrière", lambda: lab.save_message(before_rollback, 2))
    lab.publish(BROKEN)
    wait_for(f"{BROKEN} (cassée) refusée et version {NEXT} restaurée",
             lambda: BROKEN in lab.failed_versions() and lab.installed_version() == NEXT)
    time.sleep(25)
    assert lab.installed_version() == NEXT, f"{BROKEN} réinstallée malgré le retour arrière"
    assert lab.running(), f"{NEXT} n'a pas été relancée après le retour arrière"
    assert {before_update, before_rollback} <= lab.saved_messages(), "message perdu au retour arrière"
    log("OK  messages conservés après la mise à jour et le retour arrière")
    log(f"OK  {BROKEN} écartée ensuite, {NEXT} conservée et en marche")
    if lab.installed_by_setup:
        assert windows_display_version() == NEXT, \
            f"Windows annonce {windows_display_version()} au lieu de {NEXT}"
        log(f"OK  « Applications installées » annonce bien {NEXT}")
    log("SCÉNARIO RÉUSSI")


def manual(lab):
    lab.publish(NEXT)
    lab.launch(automatic=False)
    log("Dans quelques secondes, « Redémarrer pour mettre à jour » apparaît en haut à droite")
    log(f"et dans le tray (Paramètres → Général → Mises à jour : version {NEXT} installée).")
    input("[banc] Entrée pour publier la version cassée (après avoir redémarré en N+1)… ")
    lab.publish(BROKEN)
    log("Redémarrez pour mettre à jour : la version cassée doit échouer et N+1 revenir avec un message.")
    input("[banc] Entrée pour arrêter et nettoyer… ")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--manual", action="store_true", help="laisser cliquer soi-même")
    parser.add_argument("--keep", action="store_true", help="garder le dossier d'essai et le profil")
    parser.add_argument("--install-dir", type=Path,
                        help="emplacement d'installation (ex. ~/Applications/abcom-banc-essai)")
    parser.add_argument("--export", type=Path, help="exporter les versions au lieu de les essayer")
    parser.add_argument("--installer", action="store_true",
                        help="Windows : installer N avec l'installateur Inno Setup")
    use_utf8_output()
    args = parser.parse_args()
    if args.installer and (system() != "windows" or args.install_dir):
        sys.exit("--installer ne vaut que sous Windows, sans --install-dir.")
    if shutil.which("minisign") is None:
        sys.exit("minisign est nécessaire (brew install minisign, ou apt install minisign).")
    if not args.export and data_dir().exists():
        shutil.rmtree(data_dir())

    # Chemin complet : le dossier temporaire de Windows est donné en noms courts (RUNNER~1), et
    # l'application relancée annonce le nom long.
    work = Path(tempfile.mkdtemp(prefix="abcom-banc-maj-")).resolve()
    install_dir = args.install_dir.expanduser().resolve() if args.install_dir else None
    if install_dir and install_dir.exists():
        sys.exit(f"{install_dir} existe déjà : choisir un dossier neuf.")
    lab = Lab(work, install_dir)
    log(f"dossier d'essai : {work}")
    succeeded = False
    try:
        lab.create_test_key()
        binaries = {BASE: lab.build(BASE), NEXT: lab.build(NEXT), BROKEN: lab.build(BROKEN, broken=True)}
        installables = {version: lab.package(binary, version) for version, binary in binaries.items()}
        base = installables[BASE]
        if args.export:
            lab.export(args.export.resolve(), base)
            succeeded = True
            return 0
        lab.run_installer(base) if args.installer else lab.install(base)
        lab.serve()
        manual(lab) if args.manual else automatic(lab)
        succeeded = True
        return 0
    except AssertionError as error:
        log(str(error))
        lab.diagnose()
        log(f"conservés pour analyse : {work} (application.log) et {data_dir() / 'logs'}")
        return 1
    finally:
        lab.stop()
        if lab.installed_by_setup and not args.keep:
            lab.uninstall()
        # Un échec garde tout pour l'analyse ; un succès ne laisse rien derrière lui.
        if succeeded and not args.keep:
            shutil.rmtree(work, ignore_errors=True)
            if not args.export:
                shutil.rmtree(data_dir(), ignore_errors=True)
            if install_dir:
                shutil.rmtree(install_dir, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
