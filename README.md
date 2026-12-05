# Represent

A fast, native Markdown presentation app written in Rust—featuring a live split-pane editor, built-in Vim modal editing, automatic contrast-aware theming, and distraction-free fullscreen presentation mode.

## Features

- **Live Split-Pane Editing & Preview** — Write Markdown on the left and see your slide rendered in real time on the right, with cursor-to-slide sync.
- **Built-in Vim Modal Editing** — Edit decks with `Normal`, `Insert`, `Visual`, `Visual Line`, and `Visual Block` (`Ctrl+V`) modes, yank/delete/paste buffers, word motions, and undo history.
- **Contrast-Aware Theming** — Set any hex (`#rgb`, `#rrggbb`, `#rrggbbaa`) or CSS named background color; Represent computes WCAG relative luminance to automatically pick high-contrast foreground text.
- **Flexible Slide Layout** — Configure horizontal (`left`, `center`, `right`) and vertical (`top`, `center`, `bottom`) alignment via YAML frontmatter.
- **Fullscreen Presentation Mode** — Press `F5` to present cleanly with keyboard navigation and `Esc` to return to editing.
- **Native Desktop Experience** — Built with `eframe`/`egui` and native OS file dialogs (`rfd`), with zero web/Electron overhead.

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

## Tech Stack

- **Language:** Rust (Edition 2024)
- **GUI:** [`eframe`](https://github.com/emilk/egui) (`egui`)
- **Markdown:** [`pulldown-cmark`](https://github.com/pulldown-cmark/pulldown-cmark)
- **File Dialogs:** [`rfd`](https://github.com/PolyMeilex/rfd)
