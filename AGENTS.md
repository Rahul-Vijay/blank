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

- Never run `cargo build --release`, `cargo doc`, `cargo clean` or `cargo install`.
- Never set `CARGO_TARGET_DIR` or pass `--target-dir`.
- Check your work with exactly these:
  - `cargo clippy --workspace --all-targets` (no warnings allowed)
  - `cargo fmt --all --check`
  - `cargo test -p <crate>`, only for a crate whose tests you changed
  - `cargo run`, only when you need to see the app
  - `cargo run -q -p blank_db --example <name>` runs a database check on a throwaway data folder (`boot`, `dry_run`, `migrations`, `proposals`, `lists`, `facts`, `sheets`, `turns`, `map`).
  - `cargo run -q -p blank_db --example demo -- <new folder>` builds a sample workspace in a folder that does not exist yet, and keeps it.
  - `cargo run -q -p blank_db --example edits` runs a database check on a throwaway data folder for changes a person makes by hand.
  - `cargo run -q -p blank_db --example acts` runs a database check on a throwaway data folder for actions a sheet or a page offers and a card's move on a board.
  - `cargo run -q -p blank_server --example serve` starts the Blank server on a throwaway data folder and checks what it answers.
  - `cargo run -q -p blank_server --example serve -- <folder>` does the same on a sample workspace folder, and keeps the folder. It approves the first waiting row and undoes it again.
  - `cargo run -q -p blank_db --example pages` runs a database check of pages, blocks, list tiles and the blocks and actions a sheet shows on a throwaway data folder.
  - `cargo run -q -p blank_server --example ask` starts the Blank server with a stand-in for an AI on a throwaway data folder, asks it for things and checks how the turns go.
  - `cargo run -q -p blank_server --example setup` starts the Blank server on throwaway data folders with stand-ins for an AI that is not set up yet, asks it to set the AI up and checks what the app is told; it takes about ten seconds.
  - `cargo run -q -p blank_server --example say -- <agent> <folder> <words>` asks the named AI for one thing on a workspace folder, keeps the folder, and prints how the AI stands, how the turn goes and what waits on Today.
  - `cargo run -q -p blank_server --example tools` starts the Blank server with a stand-in for an AI on a throwaway data folder, has it use Blank's tools and checks what they say.
  - `cargo run -q -p blank_agent --example claude` runs Blank's adapter for Claude Code on stand-in programs and checks how requests go, how Claude Code stands, and its installer and sign-in; it takes about half a minute.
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
