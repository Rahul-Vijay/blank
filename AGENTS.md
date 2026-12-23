# Working on Blank

Blank is a native Rust desktop app built on GPUI 0.3.0. The crates live in `crates/`.
These rules apply to every change, by a person or by a coding agent.

## Commits

- One small, meaningful change per commit. A commit does one thing and is named for
  what it does, in a short imperative line: `Open the window larger by default`.
- Every commit builds and passes the checks below on its own.
- Never bundle unrelated edits, and never commit work in progress.
- Do not push, open pull requests or switch branches unless asked.

## Tests

- Keep tests to a minimum. Add one only for logic that is easy to get wrong and cheap
  to test without a window or a database.
- No GPUI window tests.

## Build folder

Builds are large. Keep them from multiplying:

- Never run `cargo build --release`, `cargo doc`, `cargo clean` or `cargo install`. The one
  exception is `packaging/release.sh mac`, which builds the Mac download for a release.
- Never set `CARGO_TARGET_DIR` or pass `--target-dir`.
- Check your work with exactly these:
  - `cargo clippy --workspace --all-targets` (no warnings allowed)
  - `cargo fmt --all --check`
  - `cargo test -p <crate>`, only for a crate whose tests you changed
  - `cargo run`, only when you need to see the app
  - `cargo run -q -p blank_db --example demo -- <new folder>` builds a sample workspace in a folder that does not exist yet, and keeps it.
  - `cargo run -q -p blank_server --example say -- <agent> <folder> <words>` asks the named AI for one thing on a workspace folder, keeps the folder, and prints how the AI stands, how the turn goes and what waits on Today.
  - `BLANK_STATE_DIR=<folder> cargo run` opens the app on that folder instead of the normal one.
  - `cargo run -p blank --features shots --bin blank-shots` saves pictures of the UI in `target/shots` without opening a window (macOS only).
  - `cargo run -p blank --features shots --bin blank-shots -- --workspace <folder>` saves pictures of the window on a real workspace folder in `target/shots/live`. It approves the first waiting row and undoes it again, asks a stand-in for an AI for a few things through the bar, sets a stand-in AI up through Settings, goes through a first run with a stand-in AI on an empty folder of its own, changes a value on a sheet and takes it back with Cmd+Z, adds a row through the new-row form and deletes it from its menu, and moves a card on a page and runs its action and takes both back, so give it a sample folder and it leaves the sample as it found it.

## Code

- GPUI is 0.3.0 (December 2026) and newer than most write-ups. Read the source before
  using an API: `~/.cargo/registry/src/index.crates.io-*/gpui-0.3.0/` has `src/`,
  `examples/` and `docs/`. GPUI ships no widgets: no button, text input or scrollbar.
- No new dependencies unless the task names them.
- Nothing about a particular business is hardcoded. List names, columns and labels come
  from the workspace's database, never from Rust code.
- Text on screen is plain sentence case, with no emoji.

## Editors

`editors/` holds one program per kind of file (`sheet`, `word`, `pdf`), each its own
Cargo workspace and never part of `cargo clippy --workspace`. Blank downloads them on
first use and runs them beside itself, never linked into Blank.

For a change in one of them, run inside its folder: `cargo clippy --all-targets` and
`cargo fmt --all --check`. Their build folders are large; remove them when done.

To run Blank with editors built on this computer, build a program with
`cargo build --locked` in its folder (never `--release`, as above) and gzip it from
`target/debug/` to `editors-local/`. Put an `editors.json` there too (fields in
`crates/blank_editors/src/fetch.rs`) whose entries point at those `.gz` files on the
same local address, with their `size` and `sha256`.
Serve that folder on loopback and point `BLANK_EDITORS_URL` at the list; plain `http`
is allowed only on `127.0.0.1` or `localhost`:

```bash
python3 -m http.server 8000 --bind 127.0.0.1 --directory editors-local
BLANK_EDITORS_URL=http://127.0.0.1:8000/editors.json cargo run
```
