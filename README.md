# Represent

> **A fast, native Markdown presentation app written in Rust** — featuring a live split-pane editor, built-in Vim modal editing, automatic contrast-aware theming, and distraction-free fullscreen presentation mode.

![Rust](https://img.shields.io/badge/rust-1.85%2B-orange?logo=rust)
![Edition](https://img.shields.io/badge/edition-2024-blue)

![Represent](docs/screenshot.png)

## Why Represent?

Most Markdown presentation tools are either web-based (requiring a browser, Node.js, or Electron) or terminal-only (limiting typography and layout). **Represent** is a single, native desktop binary with:

- **Zero web/Electron overhead** — Instant startup and low memory footprint powered by `eframe`/`egui`.
- **Editor + Presenter in one** — No switching between a text editor and a browser tab; edit on the left, see the exact slide on the right with cursor-to-slide sync.
- **First-class Vim keybindings** — Built-in modal editing (`Normal`, `Insert`, `Visual`, `Visual Line`, `Visual Block`) without external plugins.
- **Accessible by default** — Set any background color and let Represent automatically compute WCAG relative luminance for high-contrast text.

## Features

- **Live Split-Pane Editing & Preview** — Write Markdown on the left and see your slide rendered in real time on the right, with cursor-to-slide sync.
- **Built-in Vim Modal Editing** — Edit decks with `Normal`, `Insert`, `Visual`, `Visual Line`, and `Visual Block` (`Ctrl+V`) modes, yank/delete/paste buffers, word motions, and undo history.
- **Contrast-Aware Theming** — Set any hex (`#rgb`, `#rrggbb`, `#rrggbbaa`) or CSS named background color; Represent computes WCAG relative luminance to automatically pick high-contrast foreground text.
- **Flexible Slide Layout** — Configure horizontal (`left`, `center`, `right`) and vertical (`top`, `center`, `bottom`) alignment via YAML frontmatter.
- **Fullscreen Presentation Mode** — Press `F5` to present cleanly with keyboard navigation and `Esc` to return to editing.
- **Native Desktop Experience** — Built with `eframe`/`egui` and native OS file dialogs (`rfd`).

## Quick Start

Requires **Rust 1.85+** (2024 edition).

```bash
# Run directly
cargo run

# Open an existing Markdown deck
cargo run -- path/to/deck.md

# Build release binary
cargo build --release

# Run unit tests
cargo test
```

## Installation on macOS

### Quick Install (One-Liner)

Download the pre-built Apple Silicon (`arm64`) binary for `v1.0.0` directly into `~/.local/bin/represent`:

```bash
mkdir -p ~/.local/bin && \
curl -fsSL https://github.com/project-squared/represent/releases/download/v1.0.0/represent -o ~/.local/bin/represent && \
chmod +x ~/.local/bin/represent
```

### PATH Setup

Ensure `~/.local/bin` is in your `$PATH` (e.g., in `~/.zshrc`):

```bash
export PATH="$HOME/.local/bin:$PATH"
```

### macOS Gatekeeper Note

If macOS blocks execution of the unnotarized binary, clear the quarantine attribute:

```bash
xattr -d com.apple.quarantine ~/.local/bin/represent
```

### Building from Source

Alternatively, build the release binary from source with Cargo:

```bash
cargo build --release
```

## Deck Format

Decks are plain Markdown files. Separate slides with `---` and optionally configure deck-wide styling in YAML frontmatter:

```markdown
---
background: "#1e1e2e"
align: center
valign: center
---

# Welcome to Represent

Write slides in **Markdown**, present natively in **Rust**.

---

## Second Slide

- Live preview as you type
- Vim keybindings built in
- Automatic light/dark text contrast
```

## Keyboard Shortcuts

### Presentation Mode
| Key | Action |
| --- | --- |
| `F5` | Start presentation |
| `Right` / `Down` / `Space` / `PageDown` | Next slide |
| `Left` / `Up` / `Backspace` / `PageUp` | Previous slide |
| `Esc` | Exit presentation |

### Editor (Vim Mode)
- `i` / `a` / `o` — Enter Insert mode (`Esc` returns to Normal)
- `v` / `V` / `Ctrl+V` — Visual, Visual Line, and Visual Block modes
- `h` `j` `k` `l`, `w` `b` `e`, `0` `$` — Navigation & word motions
- `y`, `d`, `p`, `u` — Yank, delete, paste, and undo

## Architecture

Represent is structured as a clean, modular Rust crate:

- `src/app.rs` — `eframe::App` state, split-pane editor/preview UI, cursor-to-slide sync, and fullscreen presentation mode.
- `src/vim.rs` — Self-contained Vim modal editing engine (`Normal`, `Insert`, `Visual`, `Visual Line`, `Visual Block`), motions, operators, and undo stack.
- `src/deck.rs` — YAML frontmatter parser and `---` slide splitter.
- `src/markdown.rs` — `pulldown-cmark` AST-to-`egui` slide renderer with alignment and typography support.
- `src/color.rs` — Hex/CSS color parser and WCAG relative luminance contrast calculation.

## Tech Stack

- **Language:** Rust (Edition 2024)
- **GUI:** [`eframe`](https://github.com/emilk/egui) (`egui`)
- **Markdown:** [`pulldown-cmark`](https://github.com/pulldown-cmark/pulldown-cmark)
- **File Dialogs:** [`rfd`](https://github.com/PolyMeilex/rfd)

## MCP Server

Looking to connect Represent with AI assistants and MCP clients? Check out the companion MCP server: [represent-mcp](https://github.com/leouofa/represent-mcp).
