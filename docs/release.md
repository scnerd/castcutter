# Releasing Castcutter

A release is a `vX.Y.Z` tag on `main`. It has installers for Windows, macOS and Linux, and
`latest.json`, from which installed apps learn that there is a newer version.

## Every day

- Add a line under `## [Unreleased]` in [CHANGELOG.md](../CHANGELOG.md) for any change that a person
  using the app would notice.
- Never edit the version by hand. It is in `Cargo.toml`, and `task release:check` (in CI) fails if a
  copy of it disagrees.

## Steps

1. **Prepare**, on a branch from `main`: `task release:prepare VERSION=X.Y.Z`. It writes the version
   everywhere and moves the changelog's entries under it. Open a pull request and merge it.

2. **Tag** the merged commit:

   ```
   git fetch origin
   git tag -a vX.Y.Z origin/main -m "Castcutter X.Y.Z"
   git push origin vX.Y.Z
   ```

3. **Check the draft.** The Release workflow checks the tag, builds the installers, tries each of them
   and makes a draft release. It has a `-setup.exe`, a `.dmg`, an `.app.tar.gz`, a `.deb`, their
   `.sig` files and `latest.json`. Install one.

4. **Publish** the draft. Installed apps find it the next time that they look.

If something is wrong with a draft, delete it and its tag, fix it on `main` and tag again. The number
of a published release is never used again.

## One-time setup: the signing key

Apps only install updates that were signed with this key. Without it the Release workflow stops at once.
**The private key must never enter the repository.** Whoever loses it can never update the installed
apps again, and whoever gets hold of it can.

1. On your own machine, with a password:

   ```
   cargo tauri signer generate -w ~/.tauri/castcutter.key
   ```

   Back up `castcutter.key`, `castcutter.key.pub` and the password.

2. Give them to the repository:

   ```
   gh secret set TAURI_SIGNING_PRIVATE_KEY -R scnerd/castcutter < ~/.tauri/castcutter.key
   gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD -R scnerd/castcutter
   gh variable set TAURI_UPDATER_PUBKEY -R scnerd/castcutter < ~/.tauri/castcutter.key.pub
   ```

3. Start the Release workflow by hand (Actions, Release, Run workflow). It signs a small file and
   checks it as an installed app would, and makes no release.

The installers themselves are not signed for Windows or macOS, so both warn before the first start.

## Updates

What the app does is in [spec.md](spec.md), rules S3 and S4. Updates only work while the repository is
public, since the app reads the newest release without an account. A build that was not made by the
Release workflow has no updates.

Every run of the Installers workflow tries an update for real (`scripts/try_update.py`): the installed
app has to refuse one that was signed with another key and install one that was signed with the right
one.
