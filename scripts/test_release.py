"""Tests for scripts/release.py: task release:check."""

from __future__ import annotations

import datetime
import shutil
import subprocess
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import release  # noqa: E402

CHANGELOG = """# Changelog

## [Unreleased]

### Added

- Something new.
"""


@pytest.fixture
def repo(tmp_path: Path, monkeypatch) -> Path:
    """A copy of the files that carry the version, with a changelog before the first release."""
    for name in ["WORKSPACE", "LOCK", "TAURI_CONF"]:
        source = getattr(release, name)
        copy = tmp_path / source.relative_to(release.ROOT)
        copy.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(source, copy)
        monkeypatch.setattr(release, name, copy)
    monkeypatch.setattr(release, "CHANGELOG", tmp_path / "CHANGELOG.md")
    monkeypatch.setattr(release, "ROOT", tmp_path)
    release.bump_copies(release.workspace_version(), "0.1.0")
    release.write(release.CHANGELOG, CHANGELOG)
    return tmp_path


def test_the_first_release_may_be_of_the_version_that_is_there(repo: Path):
    release.check(None)
    with pytest.raises(release.ReleaseError, match="no '## \\[0.1.0\\]'"):
        release.check("v0.1.0")
    release.prepare("0.1.0", "2027-01-02")
    release.check("v0.1.0")
    assert "Something new." in release.notes("0.1.0")
    with pytest.raises(release.ReleaseError, match="not newer"):
        release.prepare("0.1.0", "2027-01-03")


def test_a_later_release_writes_every_copy_and_needs_changes(repo: Path):
    release.prepare("0.1.0", "2027-01-02")
    with pytest.raises(release.ReleaseError, match="nothing to release"):
        release.prepare("0.2.0", "2027-01-03")
    text = release.read(release.CHANGELOG)
    release.write(release.CHANGELOG, text.replace("## [Unreleased]\n", "## [Unreleased]\n\n- More.\n"))
    release.prepare("0.2.0", "2027-01-03")
    assert {version for _, version in release.copies()} == {"0.2.0"}
    assert release.notes("0.2.0") == "- More.\n"
    assert "[0.2.0]: https://github.com/scnerd/castcutter/compare/v0.1.0...v0.2.0" in release.read(release.CHANGELOG)
    with pytest.raises(release.ReleaseError, match="does not match"):
        release.check("v0.1.0")


def test_the_manifest_has_every_system_or_there_is_none(tmp_path: Path):
    names = ["Castcutter_0.1.0_x64-setup.exe", "Castcutter.app.tar.gz", "Castcutter_0.1.0_amd64.deb"]
    for name in names:
        (tmp_path / name).write_text("bytes")
        (tmp_path / f"{name}.sig").write_text(f"sig of {name}\n")
    (tmp_path / "Castcutter_0.1.0_universal.dmg").write_text("bytes")
    platforms = release.updater_manifest(tmp_path, "0.1.0", "https://x/v0.1.0/", "Notes")["platforms"]
    assert set(platforms) == set(release.UPDATER_ARTIFACTS)
    assert platforms["linux-x86_64-deb"] == {
        "signature": "sig of Castcutter_0.1.0_amd64.deb",
        "url": "https://x/v0.1.0/Castcutter_0.1.0_amd64.deb",
    }
    (tmp_path / "Castcutter.app.tar.gz.sig").unlink()
    with pytest.raises(release.ReleaseError, match="darwin"):
        release.updater_manifest(tmp_path, "0.1.0", "https://x", "Notes")


def test_a_beta_is_between_two_releases_and_in_every_copy(repo: Path):
    version = release.beta_version(datetime.datetime(2027, 1, 2, 3, 4))
    assert version == "0.1.1-beta.202701020304"
    release.set_version(version)
    assert release.workspace_version() == version
    assert {copy for _, copy in release.copies()} == {version}
    with pytest.raises(release.ReleaseError, match="not a release version"):
        release.check(None)
    with pytest.raises(release.ReleaseError, match="not a beta version"):
        release.set_version("0.1.1")


def test_only_betas_get_stale_and_the_newest_stay():
    tags = ["v0.1.1-beta.202701020304", "v0.1.0", "v0.1.10-beta.202702020304", "v0.1.9-beta.202702010304", "other"]
    assert release.betas_of(tags) == [tags[2], tags[3], tags[0]]


def test_a_release_says_whether_a_beta_had_its_code(repo: Path):
    def commit(name: str) -> None:
        release.write(repo / name, name)
        release.git("add", "-A")
        release.git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", name)

    subprocess.run(["git", "init", "-q", repo], check=True)
    commit("code.rs")
    assert "nothing in this release was tried" in release.promotion()
    release.git("tag", "v0.1.1-beta.202701020304")
    commit("CHANGELOG.md")
    assert release.promotion() == "release: this is the code of v0.1.1-beta.202701020304"
    commit("more.rs")
    assert "1 files changed since v0.1.1-beta.202701020304" in release.promotion()
