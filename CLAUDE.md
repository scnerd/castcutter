# Castcutter

A free, open-source desktop app for the first pass over a recorded podcast. This file is a pointer:
[docs/spec.md](docs/spec.md) has the numbered rules, which tests name, and [CONTEXT.md](CONTEXT.md)
the vocabulary.

- **Write ASCII everywhere you author**: source, prints, markdown, YAML. A hygiene hook enforces it.
- **`task` is the entry point.** `task --list`. `task check` must pass before work is done, and
  `task page` when the page or what answers it changed.
- **The page is compiled into the binary**: after a change to `crates/editor-ui/page`, build again
  before a page test.
- **`editor-core` is pure**: no disk, audio, network or clock. The other crates are adapters.
- **Never use mocks by default.** Tests use the real thing, on made-up audio.
- **Every commit is public for good.** No show audio, transcripts, names of people on a show, or
  anything learned from them.
- **Never write to a recording or a session that the person opened.**
- **Text in the app** follows [docs/ui-text.md](docs/ui-text.md).
- **Python tooling goes through `uv`/`uvx`, never pip.**
