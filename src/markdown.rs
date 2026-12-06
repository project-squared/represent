use crate::color::{accent_color, code_surface_color, contrasting_text_color, muted_text_color};
use crate::deck::{HorizontalAlign, VerticalAlign};
use eframe::egui::{
    self, text::LayoutJob, Align, Color32, FontFamily, FontId, Layout, Margin, Rect, RichText,
    Stroke, TextFormat, Ui, Vec2,
};
use eframe::emath::GuiRounding as _;
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

#[derive(Debug, Clone)]
pub(crate) struct Span {
    pub(crate) text: String,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) strike: bool,
    pub(crate) code: bool,
    pub(crate) link: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) enum SlideBlock {
    Heading { level: u8, spans: Vec<Span> },
    Paragraph { spans: Vec<Span> },
    ListItem { ordered_index: Option<u64>, depth: usize, spans: Vec<Span> },
    BlockQuote { spans: Vec<Span> },
    CodeBlock { lang: String, code: String },
}

pub(crate) fn parse_blocks(md: &str) -> Vec<SlideBlock> {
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

fn build_layout_job(
    spans: &[Span],
    base_size: f32,
    bg: Color32,
    max_width: f32,
    halign: Align,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = max_width;
    job.halign = halign;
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

fn to_egui_align(halign: HorizontalAlign) -> Align {
    match halign {
        HorizontalAlign::Left => Align::LEFT,
        HorizontalAlign::Center => Align::Center,
        HorizontalAlign::Right => Align::RIGHT,
    }
}

fn aligned_x(content_rect: Rect, box_width: f32, halign: HorizontalAlign) -> f32 {
    match halign {
        HorizontalAlign::Left => content_rect.left(),
        HorizontalAlign::Center => content_rect.center().x - box_width * 0.5,
        HorizontalAlign::Right => content_rect.right() - box_width,
    }
}

struct MeasuredListItem {
    indent: f32,
    bullet: String,
    job: LayoutJob,
    height: f32,
}

enum RenderItem {
    Heading {
        job: LayoutJob,
        height: f32,
        extra_space: f32,
    },
    Paragraph {
        job: LayoutJob,
        height: f32,
    },
    ListGroup {
        items: Vec<MeasuredListItem>,
        width: f32,
        height: f32,
    },
    BlockQuote {
        job: LayoutJob,
        margin: Margin,
        width: f32,
        height: f32,
    },
    CodeBlock {
        lang: Option<String>,
        code: String,
        margin: Margin,
        width: f32,
        height: f32,
    },
}

/// Renders a single slide inside `rect` (assumed 16:9) with `bg` fill and presentation alignment.
pub fn render_slide(
    ui: &mut Ui,
    rect: Rect,
    slide_md: &str,
    bg: Color32,
    halign: HorizontalAlign,
    valign: VerticalAlign,
) {
    ui.painter().rect_filled(rect, 0.0, bg);

    let scale = (rect.width() / 1280.0).max(0.1);
    let pad_x = 80.0 * scale;
    let pad_y = 64.0 * scale;
    let content_rect = rect.shrink2(Vec2::new(pad_x, pad_y)).round_ui();

    let blocks = parse_blocks(slide_md);
    if blocks.is_empty() {
        return;
    }

    let fg = contrasting_text_color(bg);
    let muted = muted_text_color(bg);
    let accent = accent_color(bg);
    let code_bg = code_surface_color(bg);
    let item_spacing = (14.0 * scale).round();
    let egui_halign = to_egui_align(halign);
    let max_w = content_rect.width().max(1.0);

    // Measure and group blocks so we can compute total content height for vertical alignment
    // and box widths for horizontal alignment.
    let mut items: Vec<RenderItem> = Vec::new();
    let mut idx = 0;
    while idx < blocks.len() {
        match &blocks[idx] {
            SlideBlock::Heading { level, spans } => {
                let size = match level {
                    1 => 56.0 * scale,
                    2 => 42.0 * scale,
                    3 => 32.0 * scale,
                    _ => 28.0 * scale,
                };
                let job = build_layout_job(spans, size, bg, max_w, egui_halign);
                let h = ui.painter().layout_job(job.clone()).size().y;
                let extra_space = (4.0 * scale).round();
                items.push(RenderItem::Heading {
                    job,
                    height: h,
                    extra_space,
                });
                idx += 1;
            }
            SlideBlock::Paragraph { spans } => {
                let job = build_layout_job(spans, 26.0 * scale, bg, max_w, egui_halign);
                let h = ui.painter().layout_job(job.clone()).size().y;
                items.push(RenderItem::Paragraph { job, height: h });
                idx += 1;
            }
            SlideBlock::ListItem { .. } => {
                let mut group_items = Vec::new();
                let mut group_w: f32 = 0.0;
                let mut group_h: f32 = 0.0;
                while idx < blocks.len() {
                    let SlideBlock::ListItem {
                        ordered_index,
                        depth,
                        spans,
                    } = &blocks[idx]
                    else {
                        break;
                    };
                    let indent = (*depth as f32 * 28.0 + 8.0) * scale;
                    let bullet = match ordered_index {
                        Some(n) => format!("{n}."),
                        None => "•".to_string(),
                    };
                    let mut bullet_job = LayoutJob::default();
                    bullet_job.append(
                        &bullet,
                        0.0,
                        TextFormat {
                            font_id: FontId::proportional(26.0 * scale),
                            color: muted,
                            ..Default::default()
                        },
                    );
                    let bullet_size = ui.painter().layout_job(bullet_job).size();
                    let prefix_w = indent + bullet_size.x + 8.0 * scale;
                    let text_max_w = (max_w - prefix_w).max(1.0);
                    let job = build_layout_job(spans, 26.0 * scale, bg, text_max_w, Align::LEFT);
                    let text_size = ui.painter().layout_job(job.clone()).size();
                    let row_w = (prefix_w + text_size.x).min(max_w);
                    let row_h = bullet_size.y.max(text_size.y);
                    group_w = group_w.max(row_w);
                    if !group_items.is_empty() {
                        group_h += item_spacing;
                    }
                    group_h += row_h;
                    group_items.push(MeasuredListItem {
                        indent,
                        bullet,
                        job,
                        height: row_h,
                    });
                    idx += 1;
                }
                items.push(RenderItem::ListGroup {
                    items: group_items,
                    width: group_w,
                    height: group_h,
                });
            }
            SlideBlock::BlockQuote { spans } => {
                let pad_h = (16.0 * scale) as i8;
                let pad_v = (8.0 * scale) as i8;
                let margin = Margin::symmetric(pad_h, pad_v);
                let inner_max_w = (max_w - 2.0 * pad_h as f32).max(1.0);
                let job = build_layout_job(spans, 25.0 * scale, bg, inner_max_w, Align::LEFT);
                let text_size = ui.painter().layout_job(job.clone()).size();
                let box_w = (text_size.x + 2.0 * pad_h as f32).min(max_w);
                let box_h = text_size.y + 2.0 * pad_v as f32;
                items.push(RenderItem::BlockQuote {
                    job,
                    margin,
                    width: box_w,
                    height: box_h,
                });
                idx += 1;
            }
            SlideBlock::CodeBlock { lang, code } => {
                let pad = (16.0 * scale) as i8;
                let margin = Margin::same(pad);
                let inner_max_w = (max_w - 2.0 * pad as f32).max(1.0);

                let mut inner_w: f32 = 0.0;
                let mut inner_h: f32 = 0.0;

                if !lang.is_empty() {
                    let mut lang_job = LayoutJob::default();
                    lang_job.wrap.max_width = inner_max_w;
                    lang_job.append(
                        lang,
                        0.0,
                        TextFormat {
                            font_id: FontId::monospace(16.0 * scale),
                            color: muted,
                            ..Default::default()
                        },
                    );
                    let lang_size = ui.painter().layout_job(lang_job).size();
                    inner_w = inner_w.max(lang_size.x);
                    inner_h += lang_size.y + item_spacing;
                }

                let mut code_job = LayoutJob::default();
                code_job.wrap.max_width = inner_max_w;
                code_job.append(
                    code,
                    0.0,
                    TextFormat {
                        font_id: FontId::monospace(21.0 * scale),
                        color: fg,
                        ..Default::default()
                    },
                );
                let code_size = ui.painter().layout_job(code_job).size();
                inner_w = inner_w.max(code_size.x);
                inner_h += code_size.y;

                let box_w = (inner_w + 2.0 * pad as f32).min(max_w);
                let box_h = inner_h + 2.0 * pad as f32;

                items.push(RenderItem::CodeBlock {
                    lang: if lang.is_empty() {
                        None
                    } else {
                        Some(lang.clone())
                    },
                    code: code.clone(),
                    margin,
                    width: box_w,
                    height: box_h,
                });
                idx += 1;
            }
        }
    }

    let mut total_h: f32 = 0.0;
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            total_h += item_spacing;
        }
        total_h += match item {
            RenderItem::Heading {
                height,
                extra_space,
                ..
            } => *height + *extra_space,
            RenderItem::Paragraph { height, .. }
            | RenderItem::ListGroup { height, .. }
            | RenderItem::BlockQuote { height, .. }
            | RenderItem::CodeBlock { height, .. } => *height,
        };
    }

    let extra_y = (content_rect.height() - total_h).max(0.0);
    let start_y = match valign {
        VerticalAlign::Top => content_rect.top(),
        VerticalAlign::Center => content_rect.top() + extra_y * 0.5,
        VerticalAlign::Bottom => content_rect.top() + extra_y,
    };

    let aligned_rect = Rect::from_min_max(
        egui::pos2(content_rect.left(), start_y),
        content_rect.right_bottom(),
    );

    ui.scope_builder(egui::UiBuilder::new().max_rect(aligned_rect), |ui| {
        ui.set_clip_rect(content_rect);
        ui.spacing_mut().item_spacing = Vec2::new(0.0, item_spacing);

        for item in items {
            match item {
                RenderItem::Heading {
                    job,
                    height,
                    extra_space,
                } => {
                    ui.allocate_ui_with_layout(
                        Vec2::new(max_w, height),
                        Layout::top_down(egui_halign),
                        |ui| {
                            ui.label(job);
                        },
                    );
                    ui.add_space(extra_space);
                }
                RenderItem::Paragraph { job, height } => {
                    ui.allocate_ui_with_layout(
                        Vec2::new(max_w, height),
                        Layout::top_down(egui_halign),
                        |ui| {
                            ui.label(job);
                        },
                    );
                }
                RenderItem::ListGroup {
                    items: list_items,
                    width,
                    ..
                } => {
                    let box_x = aligned_x(content_rect, width, halign);
                    let row_top = ui.cursor().top();
                    let group_rect = Rect::from_min_size(
                        egui::pos2(box_x, row_top),
                        Vec2::new(width.max(1.0), ui.available_height().max(1.0)),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(group_rect), |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, item_spacing);
                        for li in list_items {
                            ui.allocate_ui_with_layout(
                                Vec2::new(width.max(1.0), li.height),
                                Layout::left_to_right(Align::TOP),
                                |ui| {
                                    ui.add_space(li.indent);
                                    ui.label(
                                        RichText::new(&li.bullet)
                                            .size(26.0 * scale)
                                            .color(muted),
                                    );
                                    ui.add_space(8.0 * scale);
                                    ui.label(li.job);
                                },
                            );
                        }
                    });
                }
                RenderItem::BlockQuote {
                    job,
                    margin,
                    width,
                    height,
                } => {
                    let box_x = aligned_x(content_rect, width, halign);
                    let box_rect = Rect::from_min_size(
                        egui::pos2(box_x, ui.cursor().top()),
                        Vec2::new(width.max(1.0), height.max(1.0)),
                    );
                    let resp = ui.scope_builder(egui::UiBuilder::new().max_rect(box_rect), |ui| {
                        let frame = egui::Frame::new().inner_margin(margin).fill(code_bg);
                        let inner_resp = frame.show(ui, |ui| {
                            ui.label(job);
                        });
                        let bar_rect = Rect::from_min_max(
                            inner_resp.response.rect.left_top(),
                            egui::pos2(
                                inner_resp.response.rect.left() + 4.0 * scale,
                                inner_resp.response.rect.bottom(),
                            ),
                        );
                        ui.painter().rect_filled(bar_rect, 0.0, accent);
                    });
                    let _ = resp;
                }
                RenderItem::CodeBlock {
                    lang,
                    code,
                    margin,
                    width,
                    height,
                } => {
                    let box_x = aligned_x(content_rect, width, halign);
                    let box_rect = Rect::from_min_size(
                        egui::pos2(box_x, ui.cursor().top()),
                        Vec2::new(width.max(1.0), height.max(1.0)),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(box_rect), |ui| {
                        let frame = egui::Frame::new()
                            .fill(code_bg)
                            .corner_radius(6.0 * scale)
                            .inner_margin(margin);
                        frame.show(ui, |ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(0.0, item_spacing);
                            if let Some(lang) = lang {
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
                    });
                }
            }
        }
    });
}
