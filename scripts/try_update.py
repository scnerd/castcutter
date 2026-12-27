#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Has an installed app update itself, on a CI machine of its own. Installs and changes programs: not
for anyone's own computer.

Builds the app for a key made here and for updates from this machine, installs it, and takes away one
of its files. An update signed with another key must be refused, and so must one that was signed as
another version than it is offered as, a beta too. One signed with the right key must bring the file
back.

Takes the build's FEATURES, EXTRA_CONFIG and TARGET_ARGS from the environment, as `task bundle` does.
"""

from __future__ import annotations

import http.server
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import release  # noqa: E402

PASSWORD = "only for this test"
# The version that the app is told there is. It is really the same one again.
OFFERED = "99.0.0"
BETA = "99.0.1-beta.202701020304"
NOTICE = Path("licenses") / "whisper.cpp-and-ggml-LICENSE.txt"
SYSTEM = platform.system()


def run(*command: str | Path, **more) -> None:
    print("+", *command, flush=True)
    subprocess.run([str(part) for part in command], check=True, **more)


def make_key(path: Path) -> str:
    """Makes a key and gives its public half."""
    run("cargo", "tauri", "signer", "generate", "--ci", "-w", path, "-p", PASSWORD, stdout=subprocess.DEVNULL)
    return release.read(Path(f"{path}.pub")).strip()


def sign(package: Path, key: Path) -> None:
    """Signs a package as the version that is offered."""
    run(
        *("cargo", "tauri", "signer", "sign", "-f", key, "-p", PASSWORD, "--app-version", OFFERED, package),
        stdout=subprocess.DEVNULL,
    )


def build(config: dict, key: Path) -> Path:
    """Builds the app, and gives the folder with its installers."""
    name = "tauri.try-update.conf.json"
    release.write(release.ROOT / "crates" / "editor-app" / name, json.dumps(config))
    bundles = {"Windows": "nsis", "Darwin": "app", "Linux": "deb"}[SYSTEM]
    env = os.environ | {"TAURI_SIGNING_PRIVATE_KEY": release.read(key), "TAURI_SIGNING_PRIVATE_KEY_PASSWORD": PASSWORD}
    extra = f"{os.environ.get('EXTRA_CONFIG', '')} --config {name}"
    target = os.environ.get("TARGET_ARGS", "").split()
    run(
        "task",
        "bundle",
        f"FEATURES={os.environ['FEATURES']}",
        f"EXTRA_CONFIG={extra}",
        "--",
        "--bundles",
        bundles,
        *target,
        cwd=release.ROOT,
        env=env,
    )
    folder = release.ROOT / "target" / Path(*target[1:]) / "release" / "bundle"
    return folder / {"Windows": "nsis", "Darwin": "macos", "Linux": "deb"}[SYSTEM]


def only(folder: Path, pattern: str) -> Path:
    found = list(folder.glob(pattern))
    if len(found) != 1:
        raise SystemExit(f"expected one {pattern} in {folder}, found {found}")
    return found[0]


def install(built: Path, work: Path) -> tuple[Path, Path]:
    """Installs what was built, and gives the program and one of the files that come with it."""
    if SYSTEM == "Windows":
        folder = work / "app"
        # The setup program wants its folder last and without quotes.
        run(only(built, "*-setup.exe"), "/S", f"/D={folder}")
        return folder / "castcutter.exe", folder / NOTICE
    if SYSTEM == "Darwin":
        app = work / "Castcutter.app"
        run("cp", "-R", only(built, "*.app"), app)
        return app / "Contents" / "MacOS" / "castcutter", app / "Contents" / "Resources" / NOTICE
    package = only(built, "*.deb")
    run("sudo", "apt-get", "install", "-y", "--reinstall", "--allow-downgrades", package)
    files = subprocess.run(["dpkg", "-L", "castcutter"], check=True, capture_output=True, text=True).stdout
    notice = next(line for line in files.splitlines() if line.endswith(NOTICE.as_posix()))
    return Path("/usr/bin/castcutter"), Path(notice)


def serve(folder: Path) -> str:
    """Serves a folder on this machine, and gives its address."""

    class Handler(http.server.SimpleHTTPRequestHandler):
        def __init__(self, *args) -> None:
            super().__init__(*args, directory=str(folder))

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return f"http://127.0.0.1:{server.server_port}"


def update(program: Path, *which: str) -> str:
    """Has the app update itself, and gives what it says."""
    command = [str(program), "--smoke-update", *which]
    if SYSTEM == "Linux":
        command = ["xvfb-run", "-a", *command]
    env = os.environ | {"WEBKIT_DISABLE_DMABUF_RENDERER": "1"}
    done = subprocess.run(command, capture_output=True, text=True, timeout=300, env=env)
    said = done.stdout + done.stderr
    print(said, flush=True)
    return said


def main() -> None:
    if not os.environ.get("CI"):
        raise SystemExit("this installs programs and changes them: only for CI")
    # Resolved, since the updater refuses a program behind a link, as the folder for these is on macOS.
    work = Path(tempfile.mkdtemp(prefix="try-update-")).resolve()
    feed = work / "feed"
    feed.mkdir()
    address = serve(feed)
    key, other = work / "right.key", work / "other.key"
    public = make_key(key)
    make_key(other)
    updater = {
        "pubkey": public,
        "endpoints": [f"{address}/latest.json"],
        "betaEndpoints": [f"{address}/beta.json"],
        "requireSignedVersion": True,
        "dangerousInsecureTransportProtocol": True,
    }
    built = build({"bundle": {"createUpdaterArtifacts": True}, "plugins": {"updater": updater}}, key)
    program, notice = install(built, work)

    keys = {
        "Windows": ["windows-x86_64"],
        "Darwin": ["darwin-x86_64", "darwin-aarch64"],
        "Linux": ["linux-x86_64-deb"],
    }[SYSTEM]
    package = only(built, "*" + release.UPDATER_ARTIFACTS[keys[0]])
    offered = feed / package.name

    def offer(version: str = OFFERED, name: str = "latest.json") -> None:
        release.write(feed / name, json.dumps(release.updater_manifest(feed, version, address, "A test", keys)))

    if not notice.is_file():
        raise SystemExit(f"{notice} was not installed")
    run(*(["sudo"] if SYSTEM == "Linux" else []), sys.executable, "-c", "import os, sys; os.remove(sys.argv[1])", notice)

    shutil.copy(package, offered)
    sign(offered, other)
    offer()
    said = update(program)
    if not re.search(r"UPDATE_FAILED .*UPDATE-SIGNATURE: The signature ", said) or "UPDATE_DOWNLOADED" in said:
        raise SystemExit("an update signed with another key was not refused for that")
    if notice.exists():
        raise SystemExit("an update signed with another key was installed")

    # As it was signed by the build: for its own version, which is not the one that is announced.
    shutil.copy(f"{package}.sig", f"{offered}.sig")
    offer()
    said = update(program)
    if not re.search(r"UPDATE_FAILED .*UPDATE-SIGNATURE: signed for version ", said) or notice.exists():
        raise SystemExit("an update announced as a newer one than it is was not refused for that")

    # Only the release is signed as what it is offered as, so a refusal shows that the beta was taken.
    sign(offered, key)
    offer()
    offer(BETA, "beta.json")
    said = update(program, "beta")
    if not re.search(r"UPDATE_FAILED .*UPDATE-SIGNATURE: signed for version ", said) or notice.exists():
        raise SystemExit("the newer beta was not taken, or not checked like a release")

    # With no beta to be found, the release is still taken.
    (feed / "beta.json").unlink()
    if f"UPDATE_DOWNLOADED {OFFERED}" not in update(program, "beta"):
        raise SystemExit("the update was not downloaded")
    # The Windows setup program goes on after the app is gone.
    for _ in range(120):
        if notice.exists():
            break
        time.sleep(1)
    else:
        raise SystemExit("the update was not installed")
    print("UPDATE_TRIED: the wrong key and the wrong version were refused, a beta was found, and the right one installed")


if __name__ == "__main__":
    main()
