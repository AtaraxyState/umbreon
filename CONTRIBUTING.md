# Contributing

A personal project: ideas and fixes are welcome, answers may take a while. For anything large, open an issue first.

## Building

See [Build](README.md#build) in the README. No Visual Studio is needed. [DESIGN.md](DESIGN.md) explains how it works and why.

- `cargo test` runs the tests that do not need Windows, on Linux too.
- The scenarios in `tools\windows\essais` take over the mouse and the keyboard, and some close programs. Read their `LISEZMOI.md`
  first, and never run them while a game with an anti-cheat is open.

## Rules of the code

- Nothing runs when nothing moves: no polling where Windows can tell us.
- The Windows program uses neither the C library nor `std`.
- `strip-core`, `umbreon-config` and `umbreon-ui` never call Windows, so that they can be tested anywhere.
- The log never contains window titles.
- Comments in plain English. What users see is in English, as in Noctalia; the log is in French.
- Nothing from GPL or AGPL projects, nor from komorebi. What comes from elsewhere goes in `THIRD-PARTY.md` and `licences/`.

## Making a release

1. Set `version` in `Cargo.toml` (one line, at the top) and run `cargo build`, which updates `Cargo.lock`.
2. Add a section for that version to `CHANGELOG.md`.
3. Commit, push, and wait for CI to pass.
4. `git tag v0.1.0`, then `git push origin v0.1.0`.

GitHub then checks that the tag, the version and the changelog agree, builds, tries the installer on a real Windows, and publishes the
files with their checksums. A version such as `0.2.0-beta.1` becomes a pre-release.
