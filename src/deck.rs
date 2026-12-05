use crate::color::{parse_color, DEFAULT_BG};
use eframe::egui::Color32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HorizontalAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl HorizontalAlign {
    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "left" => Some(Self::Left),
            "center" => Some(Self::Center),
            "right" => Some(Self::Right),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VerticalAlign {
    #[default]
    Top,
    Center,
    Bottom,
}

impl VerticalAlign {
    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "top" => Some(Self::Top),
            "center" => Some(Self::Center),
            "bottom" => Some(Self::Bottom),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Center => "center",
            Self::Bottom => "bottom",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeckMetadata {
    pub background: Option<String>,
    pub align: HorizontalAlign,
    pub valign: VerticalAlign,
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
                        let k = key.trim();
                        let v = val.trim().trim_matches('"').trim_matches('\'');
                        if k.eq_ignore_ascii_case("background") {
                            if !v.is_empty() {
                                metadata.background = Some(v.to_string());
                            }
                        } else if k.eq_ignore_ascii_case("align") {
                            if let Some(a) = HorizontalAlign::from_str_opt(v) {
                                metadata.align = a;
                            }
                        } else if k.eq_ignore_ascii_case("valign") {
                            if let Some(va) = VerticalAlign::from_str_opt(v) {
                                metadata.valign = va;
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

/// Updates or inserts `key: value` in the top `---` frontmatter block.
fn set_frontmatter_key_in_source(source: &str, key_name: &str, value: &str) -> String {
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
                        if key.trim().eq_ignore_ascii_case(key_name) {
                            *line = format!("{key_name}: {value}");
                            replaced = true;
                            break;
                        }
                    }
                }
                if !replaced {
                    out.insert(end_idx, format!("{key_name}: {value}"));
                }
                let mut joined = out.join("\n");
                if source.ends_with('\n') {
                    joined.push('\n');
                }
                return joined;
            }
        }
    }

    format!("---\n{key_name}: {value}\n---\n\n{source}")
}

/// Updates or inserts `background: <hex>` in the top `---` frontmatter block.
pub fn set_background_in_source(source: &str, hex: &str) -> String {
    set_frontmatter_key_in_source(source, "background", hex)
}

/// Updates or inserts `align: <left|center|right>` in the top `---` frontmatter block.
pub fn set_align_in_source(source: &str, align: HorizontalAlign) -> String {
    set_frontmatter_key_in_source(source, "align", align.as_str())
}

/// Updates or inserts `valign: <top|center|bottom>` in the top `---` frontmatter block.
pub fn set_valign_in_source(source: &str, valign: VerticalAlign) -> String {
    set_frontmatter_key_in_source(source, "valign", valign.as_str())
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

    #[test]
    fn parses_alignment_frontmatter_and_defaults() {
        let default_src = "---\nbackground: #eee\n---\n\n# Hi\n";
        let default_deck = parse_deck(default_src);
        assert_eq!(default_deck.metadata.align, HorizontalAlign::Left);
        assert_eq!(default_deck.metadata.valign, VerticalAlign::Top);

        let aligned_src = "---\nalign: \"CENTER\"\nvalign: bottom\n---\n\n# Hi\n";
        let aligned_deck = parse_deck(aligned_src);
        assert_eq!(aligned_deck.metadata.align, HorizontalAlign::Center);
        assert_eq!(aligned_deck.metadata.valign, VerticalAlign::Bottom);

        let invalid_src = "---\nalign: diagonal\nvalign: middle\n---\n\n# Hi\n";
        let invalid_deck = parse_deck(invalid_src);
        assert_eq!(invalid_deck.metadata.align, HorizontalAlign::Left);
        assert_eq!(invalid_deck.metadata.valign, VerticalAlign::Top);
    }

    #[test]
    fn updates_and_inserts_alignment_in_source() {
        let src = "---\nbackground: #eee\n---\n\n# Hi\n";
        let with_align = set_align_in_source(src, HorizontalAlign::Center);
        assert!(with_align.contains("align: center"));
        assert!(with_align.contains("background: #eee"));

        let with_valign = set_valign_in_source(&with_align, VerticalAlign::Bottom);
        assert!(with_valign.contains("valign: bottom"));

        let updated = set_align_in_source(&with_valign, HorizontalAlign::Right);
        assert!(updated.contains("align: right"));
        assert!(!updated.contains("align: center"));

        let no_fm = "# Hi\n";
        let inserted = set_valign_in_source(no_fm, VerticalAlign::Center);
        assert!(inserted.starts_with("---\nvalign: center\n---\n\n# Hi"));
    }
}
