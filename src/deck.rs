use crate::color::{parse_color, DEFAULT_BG};
use eframe::egui::Color32;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeckMetadata {
    pub background: Option<String>,
}

impl DeckMetadata {
    pub fn background_color(&self) -> Color32 {
        self.background
            .as_deref()
            .and_then(parse_color)
            .unwrap_or(DEFAULT_BG)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slide {
    pub index: usize,
    pub markdown: String,
    pub start_line: usize,
    pub end_line: usize,
}

impl Slide {
    /// Returns a short title/snippet for the slide sidebar.
    pub fn title_snippet(&self) -> String {
        for line in self.markdown.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let cleaned = trimmed.trim_start_matches('#').trim();
            if !cleaned.is_empty() {
                return cleaned.chars().take(40).collect();
            }
        }
        format!("Slide {}", self.index + 1)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deck {
    pub metadata: DeckMetadata,
    pub slides: Vec<Slide>,
}

impl Deck {
    /// Maps a 0-based editor line number to the corresponding slide index.
    pub fn slide_index_for_line(&self, line: usize) -> usize {
        if let Some(first) = self.slides.first() {
            if line < first.start_line {
                return first.index;
            }
        }
        for slide in &self.slides {
            if line >= slide.start_line && line <= slide.end_line {
                return slide.index;
            }
        }
        self.slides.len().saturating_sub(1)
    }
}

/// Parses a Marp-style Markdown deck with optional top `---` frontmatter.
pub fn parse_deck(source: &str) -> Deck {
    let lines: Vec<&str> = source.lines().collect();
    let mut metadata = DeckMetadata::default();
    let mut body_start = 0;

    // Check for top frontmatter block: starts with `---` on first non-empty line.
    let first_non_empty = lines.iter().position(|l| !l.trim().is_empty());
    if let Some(start_idx) = first_non_empty {
        if lines[start_idx].trim() == "---" {
            if let Some(rel_end) = lines[start_idx + 1..]
                .iter()
                .position(|l| l.trim() == "---")
            {
                let end_idx = start_idx + 1 + rel_end;
                for line in &lines[start_idx + 1..end_idx] {
                    if let Some((key, val)) = line.split_once(':') {
                        if key.trim().eq_ignore_ascii_case("background") {
                            let v = val.trim().trim_matches('"').trim_matches('\'');
                            if !v.is_empty() {
                                metadata.background = Some(v.to_string());
                            }
                        }
                    }
                }
                body_start = end_idx + 1;
            }
        }
    }

    // Split body into slides on standalone `---` lines outside fenced code blocks.
    let mut slides = Vec::new();
    let mut current_lines: Vec<&str> = Vec::new();
    let mut slide_start_line = body_start;
    let mut in_fence = false;
    let mut fence_char = '\0';

    for (offset, &line) in lines[body_start..].iter().enumerate() {
        let line_idx = body_start + offset;
        let trimmed = line.trim();

        if !in_fence {
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                in_fence = true;
                fence_char = trimmed.chars().next().unwrap_or('`');
            } else if trimmed == "---" {
                let md = current_lines.join("\n").trim().to_string();
                slides.push(Slide {
                    index: slides.len(),
                    markdown: md,
                    start_line: slide_start_line,
                    end_line: line_idx.saturating_sub(1).max(slide_start_line),
                });
                current_lines.clear();
                slide_start_line = line_idx;
                continue;
            }
        } else if trimmed.starts_with(&fence_char.to_string().repeat(3)) {
            in_fence = false;
        }

        current_lines.push(line);
    }

    let final_md = current_lines.join("\n").trim().to_string();
    let final_end = lines.len().saturating_sub(1).max(slide_start_line);
    slides.push(Slide {
        index: slides.len(),
        markdown: final_md,
        start_line: slide_start_line,
        end_line: final_end,
    });

    Deck { metadata, slides }
}

/// Updates or inserts `background: <hex>` in the top `---` frontmatter block.
pub fn set_background_in_source(source: &str, hex: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let first_non_empty = lines.iter().position(|l| !l.trim().is_empty());

    if let Some(start_idx) = first_non_empty {
        if lines[start_idx].trim() == "---" {
            if let Some(rel_end) = lines[start_idx + 1..]
                .iter()
                .position(|l| l.trim() == "---")
            {
                let end_idx = start_idx + 1 + rel_end;
                let mut out: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
                let mut replaced = false;
                for line in &mut out[start_idx + 1..end_idx] {
                    if let Some((key, _)) = line.split_once(':') {
                        if key.trim().eq_ignore_ascii_case("background") {
                            *line = format!("background: {hex}");
                            replaced = true;
                            break;
                        }
                    }
                }
                if !replaced {
                    out.insert(end_idx, format!("background: {hex}"));
                }
                let mut joined = out.join("\n");
                if source.ends_with('\n') {
                    joined.push('\n');
                }
                return joined;
            }
        }
    }

    format!("---\nbackground: {hex}\n---\n\n{source}")
}

pub fn default_deck() -> String {
    r#"---
background: #eee
---

# Represent

A minimal, text-only **Markdown** presentation deck editor.

- Edit Markdown on the left
- Preview slides live on the right
- Press **F5** (or click **Present**) for fullscreen

---

## Formatting Support

You can use standard slide Markdown:

- **Bold**, *italic*, ~~strikethrough~~, and `inline code`
- Numbered and bulleted lists
- [Links](https://marp.app/) and blockquotes

> Simplicity is the ultimate sophistication.

---

## Code Blocks

```rust
fn main() {
    println!("Hello, Represent!");
}
```

Separators (`---`) inside fenced code blocks won't split your slide!
"#
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frontmatter_and_slides() {
        let src = "---\nbackground: #1e1e2e\n---\n\n# Slide 1\n\n---\n\n# Slide 2\n";
        let deck = parse_deck(src);
        assert_eq!(deck.metadata.background.as_deref(), Some("#1e1e2e"));
        assert_eq!(deck.slides.len(), 2);
        assert_eq!(deck.slides[0].markdown, "# Slide 1");
        assert_eq!(deck.slides[1].markdown, "# Slide 2");
    }

    #[test]
    fn ignores_separator_inside_fenced_code_block() {
        let src = "---\nbackground: #eee\n---\n\n# Code\n\n```md\n---\n```\n\n---\n\n# Next\n";
        let deck = parse_deck(src);
        assert_eq!(deck.slides.len(), 2);
        assert!(deck.slides[0].markdown.contains("```md\n---\n```"));
        assert_eq!(deck.slides[1].markdown, "# Next");
    }

    #[test]
    fn updates_or_inserts_background_in_source() {
        let src = "---\nbackground: #eee\n---\n\n# Hi\n";
        let updated = set_background_in_source(src, "#222222");
        assert!(updated.contains("background: #222222"));
        assert!(!updated.contains("#eee"));

        let no_fm = "# Hi\n";
        let inserted = set_background_in_source(no_fm, "#ffffff");
        assert!(inserted.starts_with("---\nbackground: #ffffff\n---\n\n# Hi"));
    }

    #[test]
    fn slide_index_for_line_in_frontmatter_returns_first_slide() {
        let src = "---\nbackground: #eee\n---\n\n# Slide 1\n\n---\n\n# Slide 2\n";
        let deck = parse_deck(src);
        assert_eq!(deck.slide_index_for_line(0), 0);
        assert_eq!(deck.slide_index_for_line(1), 0);
        assert_eq!(deck.slide_index_for_line(2), 0);
        assert_eq!(deck.slide_index_for_line(4), 0);
        assert_eq!(deck.slide_index_for_line(8), 1);
    }

    #[test]
    fn slide_index_for_line_on_separator_selects_following_slide() {
        let src = "# Slide 1\n\n---\n\n# Slide 2\n\n---\n\n# Slide 3\n";
        let deck = parse_deck(src);
        assert_eq!(deck.slide_index_for_line(0), 0);
        assert_eq!(deck.slide_index_for_line(2), 1);
        assert_eq!(deck.slide_index_for_line(4), 1);
        assert_eq!(deck.slide_index_for_line(6), 2);
        assert_eq!(deck.slide_index_for_line(8), 2);
    }
}
