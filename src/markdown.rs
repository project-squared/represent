use crate::color::{accent_color, code_surface_color, contrasting_text_color, muted_text_color};
use eframe::egui::{
    self, text::LayoutJob, Color32, FontFamily, FontId, Margin, Rect, RichText, Stroke,
    TextFormat, Ui, Vec2,
};
use eframe::emath::GuiRounding as _;
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

#[derive(Debug, Clone)]
struct Span {
    text: String,
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: Option<String>,
}

#[derive(Debug, Clone)]
enum SlideBlock {
    Heading { level: u8, spans: Vec<Span> },
    Paragraph { spans: Vec<Span> },
    ListItem { ordered_index: Option<u64>, depth: usize, spans: Vec<Span> },
    BlockQuote { spans: Vec<Span> },
    CodeBlock { lang: String, code: String },
}

fn parse_blocks(md: &str) -> Vec<SlideBlock> {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_STRIKETHROUGH);

    let parser = Parser::new_ext(md, options);
    let mut blocks = Vec::new();
    let mut spans: Vec<Span> = Vec::new();

    let mut bold = false;
    let mut italic = false;
    let mut strike = false;
    let mut link: Option<String> = None;

    let mut heading_level: Option<u8> = None;
    let mut in_blockquote = false;
    let mut in_code_block = false;
    let mut code_lang = String::new();
    let mut code_buf = String::new();

    // Stack of (is_ordered, next_number)
    let mut list_stack: Vec<(bool, u64)> = Vec::new();
    let mut current_item_index: Option<u64> = None;

    let flush_spans = |spans: &mut Vec<Span>| -> Vec<Span> { std::mem::take(spans) };

    for event in parser {
        match event {
            Event::Start(tag) => match tag {
                Tag::Heading { level, .. } => {
                    heading_level = Some(match level {
                        HeadingLevel::H1 => 1,
                        HeadingLevel::H2 => 2,
                        HeadingLevel::H3 => 3,
                        _ => 4,
                    });
                }
                Tag::Paragraph => {}
                Tag::BlockQuote(_) => {
                    in_blockquote = true;
                }
                Tag::CodeBlock(kind) => {
                    in_code_block = true;
                    code_buf.clear();
                    code_lang = match kind {
                        CodeBlockKind::Fenced(lang) => lang.to_string(),
                        CodeBlockKind::Indented => String::new(),
                    };
                }
                Tag::List(start) => {
                    list_stack.push((start.is_some(), start.unwrap_or(1)));
                }
                Tag::Item => {
                    if let Some((ordered, num)) = list_stack.last_mut() {
                        if *ordered {
                            current_item_index = Some(*num);
                            *num += 1;
                        } else {
                            current_item_index = None;
                        }
                    }
                }
                Tag::Strong => bold = true,
                Tag::Emphasis => italic = true,
                Tag::Strikethrough => strike = true,
                Tag::Link { dest_url, .. } => link = Some(dest_url.to_string()),
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Heading(_) => {
                    let level = heading_level.take().unwrap_or(1);
                    let s = flush_spans(&mut spans);
                    if !s.is_empty() {
                        blocks.push(SlideBlock::Heading { level, spans: s });
                    }
                }
                TagEnd::Paragraph => {
                    let s = flush_spans(&mut spans);
                    if !s.is_empty() {
                        if in_blockquote {
                            blocks.push(SlideBlock::BlockQuote { spans: s });
                        } else if !list_stack.is_empty() {
                            blocks.push(SlideBlock::ListItem {
                                ordered_index: current_item_index.take(),
                                depth: list_stack.len().saturating_sub(1),
                                spans: s,
                            });
                        } else {
                            blocks.push(SlideBlock::Paragraph { spans: s });
                        }
                    }
                }
                TagEnd::BlockQuote(_) => {
                    let s = flush_spans(&mut spans);
                    if !s.is_empty() {
                        blocks.push(SlideBlock::BlockQuote { spans: s });
                    }
                    in_blockquote = false;
                }
                TagEnd::CodeBlock => {
                    in_code_block = false;
                    blocks.push(SlideBlock::CodeBlock {
                        lang: std::mem::take(&mut code_lang),
                        code: code_buf.trim_end_matches('\n').to_string(),
                    });
                    code_buf.clear();
                }
                TagEnd::List(_) => {
                    list_stack.pop();
                }
                TagEnd::Item => {
                    let s = flush_spans(&mut spans);
                    if !s.is_empty() {
                        blocks.push(SlideBlock::ListItem {
                            ordered_index: current_item_index.take(),
                            depth: list_stack.len().saturating_sub(1),
                            spans: s,
                        });
                    }
                }
                TagEnd::Strong => bold = false,
                TagEnd::Emphasis => italic = false,
                TagEnd::Strikethrough => strike = false,
                TagEnd::Link => link = None,
                _ => {}
            },
            Event::Text(text) => {
                if in_code_block {
                    code_buf.push_str(&text);
                } else {
                    spans.push(Span {
                        text: text.to_string(),
                        bold,
                        italic,
                        strike,
                        code: false,
                        link: link.clone(),
                    });
                }
            }
            Event::Code(text) => {
                spans.push(Span {
                    text: text.to_string(),
                    bold,
                    italic,
                    strike,
                    code: true,
                    link: link.clone(),
                });
            }
            Event::SoftBreak => {
                if in_code_block {
                    code_buf.push('\n');
                } else {
                    spans.push(Span {
                        text: " ".to_string(),
                        bold,
                        italic,
                        strike,
                        code: false,
                        link: link.clone(),
                    });
                }
            }
            Event::HardBreak => {
                if in_code_block {
                    code_buf.push('\n');
                } else {
                    spans.push(Span {
                        text: "\n".to_string(),
                        bold,
                        italic,
                        strike,
                        code: false,
                        link: link.clone(),
                    });
                }
            }
            _ => {}
        }
    }

    blocks
}

fn build_layout_job(spans: &[Span], base_size: f32, bg: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let fg = contrasting_text_color(bg);
    let link_color = accent_color(bg);
    let code_bg = code_surface_color(bg);

    for span in spans {
        let family = if span.code {
            FontFamily::Monospace
        } else {
            FontFamily::Proportional
        };
        let size = if span.code { base_size * 0.9 } else { base_size };
        let color = if span.link.is_some() { link_color } else { fg };

        let mut fmt = TextFormat {
            font_id: FontId::new(size, family),
            color,
            italics: span.italic,
            ..Default::default()
        };
        if span.bold {
            // egui simulates bold via slightly heavier stroke or distinct color;
            // we use a subtle stroke for crisp emphasis.
            fmt.extra_letter_spacing = 0.2;
        }
        if span.strike {
            fmt.strikethrough = Stroke::new(1.5, color);
        }
        if span.link.is_some() {
            fmt.underline = Stroke::new(1.2, link_color);
        }
        if span.code {
            fmt.background = code_bg;
        }

        job.append(&span.text, 0.0, fmt);
    }
    job
}

/// Renders a single slide inside `rect` (assumed 16:9) with `bg` fill.
pub fn render_slide(ui: &mut Ui, rect: Rect, slide_md: &str, bg: Color32) {
    ui.painter().rect_filled(rect, 0.0, bg);

    let scale = (rect.width() / 1280.0).max(0.1);
    let pad_x = 80.0 * scale;
    let pad_y = 64.0 * scale;
    let content_rect = rect.shrink2(Vec2::new(pad_x, pad_y)).round_ui();

    let blocks = parse_blocks(slide_md);
    let fg = contrasting_text_color(bg);
    let muted = muted_text_color(bg);
    let accent = accent_color(bg);
    let code_bg = code_surface_color(bg);

    ui.scope_builder(egui::UiBuilder::new().max_rect(content_rect), |ui| {
        ui.set_clip_rect(content_rect);
        ui.spacing_mut().item_spacing = Vec2::new(0.0, (14.0 * scale).round());

        for block in blocks {
            match block {
                SlideBlock::Heading { level, spans } => {
                    let size = match level {
                        1 => 56.0 * scale,
                        2 => 42.0 * scale,
                        3 => 32.0 * scale,
                        _ => 28.0 * scale,
                    };
                    let job = build_layout_job(&spans, size, bg);
                    ui.label(job);
                    ui.add_space((4.0 * scale).round());
                }
                SlideBlock::Paragraph { spans } => {
                    let job = build_layout_job(&spans, 26.0 * scale, bg);
                    ui.label(job);
                }
                SlideBlock::ListItem {
                    ordered_index,
                    depth,
                    spans,
                } => {
                    let indent = (depth as f32 * 28.0 + 8.0) * scale;
                    let bullet = match ordered_index {
                        Some(n) => format!("{n}."),
                        None => "•".to_string(),
                    };
                    ui.horizontal_top(|ui| {
                        ui.add_space(indent);
                        ui.label(
                            RichText::new(bullet)
                                .size(26.0 * scale)
                                .color(muted),
                        );
                        ui.add_space(8.0 * scale);
                        let job = build_layout_job(&spans, 26.0 * scale, bg);
                        ui.label(job);
                    });
                }
                SlideBlock::BlockQuote { spans } => {
                    let frame = egui::Frame::new()
                        .inner_margin(Margin::symmetric((16.0 * scale) as i8, (8.0 * scale) as i8))
                        .fill(code_bg);
                    let resp = frame.show(ui, |ui| {
                        let job = build_layout_job(&spans, 25.0 * scale, bg);
                        ui.label(job);
                    });
                    let bar_rect = Rect::from_min_max(
                        resp.response.rect.left_top(),
                        egui::pos2(
                            resp.response.rect.left() + 4.0 * scale,
                            resp.response.rect.bottom(),
                        ),
                    );
                    ui.painter().rect_filled(bar_rect, 0.0, accent);
                }
                SlideBlock::CodeBlock { lang, code } => {
                    let frame = egui::Frame::new()
                        .fill(code_bg)
                        .corner_radius(6.0 * scale)
                        .inner_margin(Margin::same((16.0 * scale) as i8));
                    frame.show(ui, |ui| {
                        if !lang.is_empty() {
                            ui.label(
                                RichText::new(&lang)
                                    .size(16.0 * scale)
                                    .color(muted)
                                    .monospace(),
                            );
                        }
                        ui.label(
                            RichText::new(&code)
                                .size(21.0 * scale)
                                .color(fg)
                                .monospace(),
                        );
                    });
                }
            }
        }
    });
}
