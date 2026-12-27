#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""The release tooling (docs/release.md). Run through `task release:*`.

The version lives in one place, `[workspace.package] version` in Cargo.toml. Everything else that
carries it is a copy this script writes and checks: crates/editor-app/tauri.conf.json (the
installers' version) and our own crates in Cargo.lock.

Subcommands:
  version                 print the version
  check [--tag vX.Y.Z]    every copy agrees and CHANGELOG.md is well formed; with --tag, also that
                          the tag names this version and the changelog has its entry
  prepare X.Y.Z [--date]  bump every copy and move CHANGELOG.md's Unreleased entries under a new
                          X.Y.Z heading
  notes X.Y.Z             print the changelog entry for X.Y.Z (the release's text)
  updater-manifest DIR --base-url URL --out FILE [--beta VERSION]
                          Tauri's latest.json from the signed installers in DIR
  beta-version            print the version of a beta built now
  set-version X.Y.Z-beta.N
                          write a beta's version everywhere, for one build: never commit it
  stale-betas --keep N    read tags, and print those of all but the newest N betas
  promotion               say whether this commit has the code of the newest beta
"""

from __future__ import annotations

import argparse
import datetime
import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WORKSPACE = ROOT / "Cargo.toml"
LOCK = ROOT / "Cargo.lock"
TAURI_CONF = ROOT / "crates" / "editor-app" / "tauri.conf.json"
CHANGELOG = ROOT / "CHANGELOG.md"
REPO_URL = "https://github.com/scnerd/castcutter"

VERSION_RE = re.compile(r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$")
BETA_RE = re.compile(r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)-beta\.([1-9]\d*)$")
HEADING_RE = re.compile(r"^## \[([^\]]+)\](?: - (\d{4}-\d{2}-\d{2}))?\s*$")
UNRELEASED = "Unreleased"


class ReleaseError(Exception):
    pass


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def write(path: Path, text: str) -> None:
    path.write_bytes(text.encode("utf-8"))


def parse_version(text: str) -> tuple[int, int, int]:
    m = VERSION_RE.match(text)
    if not m:
        raise ReleaseError(f"'{text}' is not a release version (X.Y.Z, digits only)")
    return (int(m[1]), int(m[2]), int(m[3]))


def workspace_version() -> str:
    return tomllib.loads(read(WORKSPACE))["workspace"]["package"]["version"]


# ---------------------------------------------------------------------------
# The copies of the version


def lock_versions() -> dict[str, str]:
    """Our own crates (those without a `source`) and their versions."""
    packages = tomllib.loads(read(LOCK)).get("package", [])
    return {p["name"]: p["version"] for p in packages if "source" not in p}


def copies() -> list[tuple[str, str]]:
    """(where, version) for every copy of the version."""
    conf = (TAURI_CONF.relative_to(ROOT).as_posix(), json.loads(read(TAURI_CONF)).get("version", "<none>"))
    return [conf] + [(f"Cargo.lock ({name})", v) for name, v in sorted(lock_versions().items())]


def replace_once(text: str, pattern: str, new: str, where: str) -> str:
    out, n = re.subn(pattern, new, text, count=1, flags=re.MULTILINE)
    if n != 1:
        raise ReleaseError(f"{where}: no version line matched")
    return out


def bump_copies(old: str, new: str) -> None:
    o = re.escape(old)
    head, sep, tail = read(WORKSPACE).partition("[workspace.package]")
    if not sep:
        raise ReleaseError("Cargo.toml has no [workspace.package]")
    write(WORKSPACE, head + sep + replace_once(tail, rf'^version = "{o}"', f'version = "{new}"', "Cargo.toml"))
    write(TAURI_CONF, replace_once(read(TAURI_CONF), rf'^(\s*"version": )"{o}"', rf'\g<1>"{new}"', "tauri.conf.json"))
    # Dependency lists name our own crates without a version, so nothing else in the lockfile moves.
    blocks = read(LOCK).split("\n[[package]]\n")
    for i, block in enumerate(blocks[1:], start=1):
        if "\nsource = " not in block:
            blocks[i] = re.sub(r'^version = ".*"$', f'version = "{new}"', block, count=1, flags=re.MULTILINE)
    write(LOCK, "\n[[package]]\n".join(blocks))


# ---------------------------------------------------------------------------
# CHANGELOG.md (keep-a-changelog)


def changelog_sections(text: str) -> list[tuple[str, str | None, list[str]]]:
    """(name, date, body lines) per `## [name] - date` heading, in file order."""
    sections: list[tuple[str, str | None, list[str]]] = []
    for line in text.splitlines():
        m = HEADING_RE.match(line)
        if m:
            sections.append((m[1], m[2], []))
        elif line.startswith("## "):
            raise ReleaseError(f"CHANGELOG.md: heading '{line}' is not '## [X.Y.Z] - YYYY-MM-DD'")
        elif sections and not re.match(r"^\[[^\]]+\]: ", line):
            sections[-1][2].append(line)
    return sections


def has_entries(body: list[str]) -> bool:
    return any(line.lstrip().startswith(("- ", "* ")) for line in body)


def check_changelog(version: str, require_entry: bool) -> None:
    sections = changelog_sections(read(CHANGELOG))
    names = [s[0] for s in sections]
    if not names or names[0] != UNRELEASED:
        raise ReleaseError("CHANGELOG.md: the first section must be '## [Unreleased]'")
    for name, date, _ in sections[1:]:
        parse_version(name)
        if not date:
            raise ReleaseError(f"CHANGELOG.md: '## [{name}]' has no ' - YYYY-MM-DD' date")
    released = [parse_version(n) for n in names[1:]]
    if released != sorted(released, reverse=True) or len(set(released)) != len(released):
        raise ReleaseError("CHANGELOG.md: released sections must be newest first, each once")
    entry = next((s for s in sections if s[0] == version), None)
    if entry is None:
        if not released and not require_entry:
            return  # Nothing was released yet.
        raise ReleaseError(f"CHANGELOG.md has no '## [{version}]' section (task release:prepare writes it)")
    if require_entry and not has_entries(entry[2]):
        raise ReleaseError(f"CHANGELOG.md: '## [{version}]' lists no changes")


def changelog_links(versions: list[str]) -> list[str]:
    """Reference links for every heading (`versions` newest first), sorted by label
    as mdformat (the hygiene hook) writes them."""
    if not versions:
        return [f"[unreleased]: {REPO_URL}/commits/main"]
    links = [f"[unreleased]: {REPO_URL}/compare/v{versions[0]}...HEAD"]
    for newer, older in zip(versions, versions[1:] + [None]):
        if older:
            links.append(f"[{newer}]: {REPO_URL}/compare/v{older}...v{newer}")
        else:
            links.append(f"[{newer}]: {REPO_URL}/releases/tag/v{newer}")
    return sorted(links)


def release_changelog(version: str, date: str) -> None:
    text = read(CHANGELOG)
    sections = changelog_sections(text)
    if not has_entries(sections[0][2]):
        raise ReleaseError("CHANGELOG.md: [Unreleased] lists no changes; nothing to release")
    lines = [line for line in text.splitlines() if not re.match(r"^\[[^\]]+\]: ", line)]
    at = lines.index(f"## [{UNRELEASED}]")
    lines[at + 1 : at + 1] = ["", f"## [{version}] - {date}"]
    while lines and not lines[-1].strip():
        lines.pop()
    versions = [version] + [s[0] for s in sections[1:]]
    write(CHANGELOG, "\n".join(lines + [""] + changelog_links(versions)) + "\n")


def notes(version: str) -> str:
    for name, _, body in changelog_sections(read(CHANGELOG)):
        if name == version:
            return "\n".join(body).strip() + "\n"
    raise ReleaseError(f"CHANGELOG.md has no '## [{version}]' section")


# ---------------------------------------------------------------------------
# Betas (docs/release.md)

# What a release's own pull request changes. A release that changes nothing else since a beta has its code.
RELEASE_FILES = {"Cargo.toml", "Cargo.lock", "crates/editor-app/tauri.conf.json", "CHANGELOG.md"}


def parse_beta(text: str) -> tuple[int, int, int, int]:
    m = BETA_RE.match(text)
    if not m:
        raise ReleaseError(f"'{text}' is not a beta version (X.Y.Z-beta.N, digits only)")
    return (int(m[1]), int(m[2]), int(m[3]), int(m[4]))


def beta_version(now: datetime.datetime) -> str:
    """After the version that is there, and before the next one."""
    major, minor, patch = parse_version(workspace_version())
    return f"{major}.{minor}.{patch + 1}-beta.{now:%Y%m%d%H%M}"


def set_version(new: str) -> None:
    parse_beta(new)
    bump_copies(workspace_version(), new)


def betas_of(tags: list[str]) -> list[str]:
    """The tags of betas, newest first."""
    betas = [tag for tag in tags if tag.startswith("v") and BETA_RE.match(tag[1:])]
    return sorted(betas, key=lambda tag: parse_beta(tag[1:]), reverse=True)


def git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True, text=True).stdout


def promotion() -> str:
    betas = betas_of(git("tag", "--merged", "HEAD", "--list", "v*-beta.*").split())
    if not betas:
        return "::warning::nothing in this release was tried as a beta (docs/release.md, Betas)"
    changed = [name for name in git("diff", "--name-only", betas[0], "HEAD").splitlines() if name not in RELEASE_FILES]
    if changed:
        return f"::warning::{len(changed)} files changed since {betas[0]}, the newest beta: {', '.join(changed[:10])}"
    return f"release: this is the code of {betas[0]}"


# ---------------------------------------------------------------------------
# Tauri's updater manifest

# What the updater looks for, and the end of the name of the file it installs. The macOS build is for
# both kinds of processor. On Linux the key names the package, so that no other kind of installation
# ever takes it.
UPDATER_ARTIFACTS = {
    "windows-x86_64": "-setup.exe",
    "darwin-x86_64": ".app.tar.gz",
    "darwin-aarch64": ".app.tar.gz",
    "linux-x86_64-deb": ".deb",
}


def updater_manifest(directory: Path, version: str, base_url: str, notes_text: str, keys=tuple(UPDATER_ARTIFACTS)) -> dict:
    """latest.json: where each system's file is, and the text of its .sig file. Every one of `keys`
    must be there, or there is no manifest at all."""
    files = {p.name for p in directory.iterdir() if p.is_file()}
    platforms = {}
    for key in keys:
        suffix = UPDATER_ARTIFACTS[key]
        found = sorted(f for f in files if f.endswith(suffix) and f + ".sig" in files)
        if len(found) != 1:
            raise ReleaseError(f"updater: expected one signed *{suffix} for {key}, found {found}")
        signature = read(directory / (found[0] + ".sig")).strip()
        platforms[key] = {"signature": signature, "url": f"{base_url.rstrip('/')}/{found[0]}"}
    return {
        "version": version,
        "notes": notes_text.strip(),
        "pub_date": datetime.datetime.now(datetime.UTC).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": platforms,
    }


# ---------------------------------------------------------------------------


def check(tag: str | None) -> None:
    version = workspace_version()
    parse_version(version)
    wrong = [f"  {where}: {v}" for where, v in copies() if v != version]
    if wrong:
        raise ReleaseError(
            f"these copies disagree with the workspace version {version} "
            "(Cargo.toml); task release:prepare writes them all:\n" + "\n".join(wrong)
        )
    check_changelog(version, require_entry=tag is not None)
    if tag is not None and tag != f"v{version}":
        raise ReleaseError(f"tag {tag} does not match the workspace version {version} (expected v{version})")
    print(f"release: version {version} consistent" + (f", tag {tag} matches" if tag else ""))


def prepare(new: str, date: str) -> None:
    old = workspace_version()
    released = [name for name, _, _ in changelog_sections(read(CHANGELOG)) if name != UNRELEASED]
    # The first release may be of the version that is there already.
    if parse_version(new) < parse_version(old) or new in released:
        raise ReleaseError(f"{new} is not newer than the current version {old}")
    check(None)
    release_changelog(new, date)
    bump_copies(old, new)
    check(f"v{new}")
    print(f"release: prepared {new}. Review `git diff`, then open a pull request (docs/release.md).")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="cmd", required=True)
    sub.add_parser("version")
    p = sub.add_parser("check")
    p.add_argument("--tag")
    p = sub.add_parser("prepare")
    p.add_argument("version")
    p.add_argument("--date", default=datetime.date.today().isoformat())
    p = sub.add_parser("notes")
    p.add_argument("version")
    p = sub.add_parser("updater-manifest")
    p.add_argument("dir", type=Path)
    p.add_argument("--base-url", required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--beta", metavar="VERSION")
    sub.add_parser("beta-version")
    p = sub.add_parser("set-version")
    p.add_argument("version")
    p = sub.add_parser("stale-betas")
    p.add_argument("--keep", type=int, required=True)
    sub.add_parser("promotion")
    args = parser.parse_args()
    try:
        if args.cmd == "version":
            print(workspace_version())
        elif args.cmd == "check":
            check(args.tag)
        elif args.cmd == "prepare":
            prepare(args.version, args.date)
        elif args.cmd == "notes":
            sys.stdout.write(notes(args.version))
        elif args.cmd == "updater-manifest":
            if args.beta:
                parse_beta(args.beta)
            version = args.beta or workspace_version()
            text = notes(UNRELEASED if args.beta else version)
            manifest = updater_manifest(args.dir, version, args.base_url, text)
            write(args.out, json.dumps(manifest, indent=2) + "\n")
            print(f"updater: wrote {args.out} for {version} ({', '.join(manifest['platforms'])})")
        elif args.cmd == "beta-version":
            print(beta_version(datetime.datetime.now(datetime.UTC)))
        elif args.cmd == "set-version":
            set_version(args.version)
            print(f"release: every copy says {args.version}, for this build only")
        elif args.cmd == "stale-betas":
            print("\n".join(betas_of(sys.stdin.read().split())[args.keep :]))
        elif args.cmd == "promotion":
            print(promotion())
    except ReleaseError as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
