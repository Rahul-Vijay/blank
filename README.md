# blank

A Rust desktop application built with [GPUI](https://gpui.rs), organized as a Cargo workspace monorepo.

## Workspace Layout

```text
crates/
├── blank/        # Desktop application binary, window lifecycle, menus, and keybindings
├── blank_core/   # Pure Rust domain logic, app metadata, and state (no GPUI dependency)
├── blank_theme/  # Semantic Light/Dark color tokens and GPUI Global theme state
└── blank_ui/     # Reusable GPUI UI primitives and components (Button, TitleBar, etc.)
```

## Quick Start

```bash
# Run the desktop application
cargo run

# Run all workspace tests (including GPUI component & window tests)
cargo test --workspace

# Lint and format checks
cargo clippy --workspace --all-targets
cargo fmt --all --check
```

## Adding a New Crate

1. Create a directory under `crates/<name>/` with its own `Cargo.toml`.
2. Inherit workspace metadata and lints:
   ```toml
   [package]
   name = "<name>"
   version.workspace = true
   edition.workspace = true
   publish.workspace = true

   [lints]
   workspace = true
   ```
3. Register the crate in `[workspace.dependencies]` in the root `Cargo.toml` if other workspace crates depend on it.
   Because `members = ["crates/*"]`, Cargo discovers it automatically.

## Keyboard Shortcuts

- `Cmd+N` — Open a new window
- `Cmd+Shift+T` — Toggle Light / Dark theme
- `Cmd+W` — Close active window
- `Cmd+Q` — Quit application

## License

Licensed under the [GNU Affero General Public License v3.0](LICENSE).
