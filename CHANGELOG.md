# Changelog

Notable changes to Castcutter, newest first, in the
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) format. Versions follow
[Semantic Versioning](https://semver.org/). Add an entry under `[Unreleased]` with any change a
person using the app would notice.

## [Unreleased]

## [0.1.0] - 2026-12-27

### Added

- The first version: opens an Audition session or the recordings, finds ums, long pauses, retakes,
  stray sounds and chatter around the show, plays each cut before and after, and writes a cut copy.
- The speech model is downloaded once from GitHub, when the app first starts, and no longer comes with
  every installer. For a computer that cannot download it, there is a full installer with the model
  inside.
- Episodes, shows and settings from the trial builds, then called Podcast Editor, are copied over
  the first time Castcutter starts.
- Castcutter updates itself: a newer version is downloaded in the background and installed when you
  close the app, or at once with "Restart to update" on the start page. "Update automatically" turns
  the checks off.
- Settings, behind the gear on the start page and in the editor: colours, playback, the language model
  and updates. What is saved for a show is under "Show style".
- "Beta updates" in Settings brings new versions sooner, with less testing. It is off at first.

[0.1.0]: https://github.com/scnerd/castcutter/releases/tag/v0.1.0
[unreleased]: https://github.com/scnerd/castcutter/compare/v0.1.0...HEAD
