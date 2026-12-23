<p align="center">
  <a href="https://runblank.com">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset=".github/assets/blank-lockup-dark.svg">
      <img src=".github/assets/blank-lockup-light.svg" alt="blank" width="220">
    </picture>
  </a>
</p>

<p align="center">
  The AI workspace that starts blank and becomes the software your business runs on.
</p>

<p align="center">
  <a href="https://runblank.com">Website</a> ·
  <a href="#run-it-from-source">Run it</a> ·
  <a href="#contributing">Contributing</a> ·
  <a href="LICENSE">AGPL-3.0</a>
</p>

<p align="center">
  <img src=".github/assets/blank-window.png" alt="A list of leads in the Blank window" width="900">
</p>

> **Beta.** Blank is under active development. Expect rough edges, and keep a copy of
> anything you cannot afford to lose.

## What Blank is

Blank is a desktop app for small businesses. It opens empty. You describe your business
and the tools you use today, and your AI builds the workspace for it: the lists, the
records, the pages and the rules. There are no templates to pick and nothing to
configure, and nothing about a particular kind of business is built in.

After that, Blank works the way software should:

- **You look at your work directly.** Lists, records, boards, calendars and charts are
  real screens you open and edit by hand. You never have to ask an AI to show you
  something.
- **Excel, Word and PDF files open in Blank.** Blank downloads an editor the first
  time you open one of those files and saves your changes in place. The editors are
  built from the open source GridCraft, WordCraft and PdfCraft projects by the ArtCraft
  team.
- **You hand work to the AI in one sentence.** Type what you want changed, or paste an
  email, a note or a CSV. The AI prepares the change and puts it on Today.
- **Nothing happens until you approve it.** Every change the AI prepares waits for your
  approval, shows exactly what it will do, and can be undone afterwards.
- **You bring your own AI.** Blank runs the AI you already pay for on your own
  computer. Claude Code is supported today, and more are planned.
- **Your data stays with you.** A workspace is a private PostgreSQL database on your
  computer. Blank is free and open source.

## Status

| | |
|---|---|
| Platforms | macOS today. Windows and Linux are planned. |
| AI | [Claude Code](https://www.anthropic.com/claude-code). Blank installs it and starts its sign-in for you. |
| Account | A free Blank account. You sign in once in your browser. |
| Downloads | No packaged download yet. For now, run Blank from source as described below. |

A hosted, always-on Blank is planned for teams that do not want to run their own
computer. See [runblank.com](https://runblank.com).

## Run it from source

You need a Mac, the Xcode command line tools (`xcode-select --install`) and
[Rust](https://rustup.rs) (the stable toolchain; `rustup` picks it up from
`rust-toolchain.toml`).

```bash
git clone https://github.com/runblank/blank.git
cd blank
cargo run
```

The first build takes a few minutes. The first start also downloads PostgreSQL for the
workspace, which takes a few more.

Then, in the window:

1. **Sign in.** Your browser opens. Create a Blank account or sign in, and come back.
2. **Connect your AI.** Blank sets up Claude Code and starts its own sign-in.
3. **Describe your business.** Say what you do and which tools you use now. Blank shows
   you the workspace it built. Approve it and start working.

Settings are behind the gear at the top right, or `Cmd+,`.

To try Blank without touching your real workspace, give it a folder of its own:

```bash
BLANK_STATE_DIR=/tmp/blank-try cargo run
```

## How it is built

Blank is a native Rust app on [GPUI](https://gpui.rs), with no web view. The window
talks to a small Blank server that owns the workspace database and runs the AI. On your
own computer the server is the same program, started by the app.

```text
crates/
├── blank/           The desktop app: window, views, menus and key bindings
├── blank_ui/        The UI kit: every control is drawn here, GPUI ships none
├── blank_theme/     Light and dark colours and metrics
├── blank_core/      Plain Rust types shared by everything, no GPUI
├── blank_protocol/  What the app and the Blank server say to each other
├── blank_client/    The app's side of the protocol, and the browser sign-in
├── blank_server/    The Blank server: answers the app, runs turns, serves the AI's tools
├── blank_agent/     One adapter per AI. Claude Code today
└── blank_db/        The workspace's private PostgreSQL and everything read from it
```

## Contributing

Issues and pull requests are welcome. Before you write code, read
[AGENTS.md](AGENTS.md): it holds the rules every change follows, for people and for
coding agents alike. In short:

- One small, meaningful change per commit, named for what it does.
- `cargo clippy --workspace --all-targets` with no warnings, and `cargo fmt --all --check`.
- No new dependencies without a reason, and nothing about a particular business in code.

Two tools help while you work:

```bash
# Build a sample workspace with data in a new folder, then open Blank on it
cargo run -q -p blank_db --example demo -- /tmp/blank-sample
BLANK_STATE_DIR=/tmp/blank-sample cargo run

# Save pictures of every screen to target/shots without opening a window (macOS)
cargo run -p blank --features shots --bin blank-shots
```

## License

Blank is licensed under the [GNU Affero General Public License v3.0](LICENSE).
