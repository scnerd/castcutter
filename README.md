# Castcutter

<img src="crates/editor-app/icons/src/icon.svg" alt="" width="96">

A desktop app for the first pass over a recorded podcast. It finds ums, long pauses, retakes,
stray sounds and chatter around the show, plays each cut before and after, and writes a cut copy to
go on editing in Audition or Audacity. Your recordings and sessions are never changed.

- Opens an Audition session, or the recordings themselves (WAV or FLAC, one per person).
- Every cut is yours: drag its edges, accept, reject, or leave a marker for later.
- Everything runs on your computer, the speech recognition too. It wants a graphics card; without
  one, expect listening to take hours.
- The speech model (574 MB) is downloaded once, when the app first starts, unless it came with the
  full installer. Otherwise the app only goes online to look for a newer version of itself, unless you set up a language model of your own.
- What you answer adjusts the rest of the episode, and the show's next one.

It goes well with [Castcorder](https://github.com/scnerd/castcorder), which records podcasts, but
does not need it.

- [docs/spec.md](docs/spec.md): what is settled, with numbered rules the tests name
- [CONTEXT.md](CONTEXT.md): vocabulary, on top of Castcorder's

Something wrong? **Report a bug** in the app, or
[on GitHub](https://github.com/scnerd/castcutter/issues/new?template=bug_report.yml).
[docs/errors.md](docs/errors.md) lists the error codes.

## Working on it

Needs Rust (pinned by `rust-toolchain.toml`), [Task](https://taskfile.dev),
[uv](https://docs.astral.sh/uv/), cmake and clang, and Node for the page tests.

- `task check` must pass, and `task page` drives the app's page in a browser.
- `task app` runs the app.
- `task hooks` runs the hygiene hooks before each commit.
- No show audio, transcripts, details about the people on a show, or anything learned from them.
  Test audio is made up.

## Licence

MIT or Apache-2.0, as you prefer.
