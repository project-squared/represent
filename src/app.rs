use crate::color::{color_to_hex, contrasting_text_color, muted_text_color};
use crate::deck::{default_deck, parse_deck, set_background_in_source, Deck};
use crate::markdown::render_slide;
use eframe::egui::{
    self, Align, Color32, Key, Layout, Rect, RichText, Sense, Stroke, TextEdit, Vec2,
    ViewportCommand,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub struct RepresentApp {
    source: String,
    deck: Deck,
    active_slide: usize,
    current_file: Option<PathBuf>,
    dirty: bool,
    presenting: bool,
    status_message: Option<(String, Instant)>,
}

impl RepresentApp {
    pub fn new(initial_file: Option<PathBuf>) -> Self {
        let mut source = default_deck();
        let mut current_file = None;
        let mut status_message = None;

        if let Some(path) = initial_file {
            match std::fs::read_to_string(&path) {
                Ok(contents) => {
                    source = contents;
                    current_file = Some(path);
                }
                Err(err) => {
                    status_message = Some((format!("Failed to open file: {err}"), Instant::now()));
                }
            }
        }

        let deck = parse_deck(&source);
        Self {
            source,
            deck,
            active_slide: 0,
            current_file,
            dirty: false,
            presenting: false,
            status_message,
        }
    }

    fn set_status(&mut self, msg: impl Into<String>) {
        self.status_message = Some((msg.into(), Instant::now()));
    }

    fn reparse(&mut self) {
        self.deck = parse_deck(&self.source);
        if self.active_slide >= self.deck.slides.len() {
            self.active_slide = self.deck.slides.len().saturating_sub(1);
        }
    }

    fn new_deck(&mut self) {
        self.source = default_deck();
        self.current_file = None;
        self.dirty = false;
        self.active_slide = 0;
        self.reparse();
        self.set_status("Created new deck");
    }

    fn open_deck(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Markdown", &["md", "markdown"])
            .pick_file()
        {
            match std::fs::read_to_string(&path) {
                Ok(contents) => {
                    self.source = contents;
                    self.current_file = Some(path);
                    self.dirty = false;
                    self.active_slide = 0;
                    self.reparse();
                    self.set_status("Imported Markdown deck");
                }
                Err(err) => self.set_status(format!("Open failed: {err}")),
            }
        }
    }

    fn save_deck(&mut self) {
        if let Some(path) = &self.current_file {
            match std::fs::write(path, &self.source) {
                Ok(()) => {
                    self.dirty = false;
                    self.set_status("Saved");
                }
                Err(err) => self.set_status(format!("Save failed: {err}")),
            }
        } else {
            self.save_deck_as();
        }
    }

    fn save_deck_as(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Markdown", &["md", "markdown"])
            .set_file_name("deck.md")
            .save_file()
        {
            match std::fs::write(&path, &self.source) {
                Ok(()) => {
                    self.current_file = Some(path);
                    self.dirty = false;
                    self.set_status("Exported Markdown deck");
                }
                Err(err) => self.set_status(format!("Export failed: {err}")),
            }
        }
    }

    fn enter_present_mode(&mut self, ctx: &egui::Context) {
        self.presenting = true;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
    }

    fn exit_present_mode(&mut self, ctx: &egui::Context) {
        self.presenting = false;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
    }

    fn next_slide(&mut self) {
        if self.active_slide + 1 < self.deck.slides.len() {
            self.active_slide += 1;
        }
    }

    fn prev_slide(&mut self) {
        if self.active_slide > 0 {
            self.active_slide -= 1;
        }
    }

    fn render_toolbar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("New").clicked() {
                    self.new_deck();
                }
                if ui.button("Open...").clicked() {
                    self.open_deck();
                }
                if ui.button("Save").clicked() {
                    self.save_deck();
                }
                if ui.button("Save As...").clicked() {
                    self.save_deck_as();
                }

                ui.separator();

                let mut bg = self.deck.metadata.background_color();
                ui.label("Background:");
                if ui.color_edit_button_srgba(&mut bg).changed() {
                    let hex = color_to_hex(bg);
                    self.source = set_background_in_source(&self.source, &hex);
                    self.dirty = true;
                    self.reparse();
                }
                ui.monospace(color_to_hex(bg));

                ui.separator();

                if ui.button("▶ Present (F5)").clicked() {
                    self.enter_present_mode(&ctx);
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some((msg, when)) = &self.status_message {
                        if when.elapsed() < Duration::from_secs(4) {
                            ui.label(RichText::new(msg).weak());
                        }
                    }
                    let file_label = self
                        .current_file
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "Untitled.md".to_string());
                    let dirty_mark = if self.dirty { "*" } else { "" };
                    ui.label(RichText::new(format!("{file_label}{dirty_mark}")).weak());
                });
            });
        });
    }

    fn render_sidebar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("slide_sidebar")
            .default_size(210.0)
            .resizable(true)
            .show(ui, |ui| {
                ui.heading("Slides");
                ui.separator();
                let bg = self.deck.metadata.background_color();
                let fg = contrasting_text_color(bg);

                egui::ScrollArea::vertical().show(ui, |ui| {
                    for slide in &self.deck.slides {
                        let selected = slide.index == self.active_slide;
                        let frame = egui::Frame::new()
                            .inner_margin(6.0)
                            .corner_radius(4.0)
                            .fill(if selected {
                                ui.visuals().selection.bg_fill
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(if selected {
                                ui.visuals().selection.stroke
                            } else {
                                Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color)
                            });

                        let resp = frame
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    // Mini 16:9 color swatch
                                    let (swatch_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(32.0, 18.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().rect_filled(swatch_rect, 2.0, bg);
                                    ui.painter().text(
                                        swatch_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        format!("{}", slide.index + 1),
                                        egui::FontId::proportional(11.0),
                                        fg,
                                    );
                                    ui.label(slide.title_snippet());
                                });
                            })
                            .response;

                        if resp.interact(Sense::click()).clicked() {
                            self.active_slide = slide.index;
                        }
                        ui.add_space(4.0);
                    }
                });
            });
    }

    fn render_editor_and_preview(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            let total_w = ui.available_width();
            let total_h = ui.available_height();

            ui.columns(2, |cols| {
                // Left column: Markdown editor
                cols[0].vertical(|ui| {
                    ui.label(RichText::new("Markdown").strong());
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt("md_editor_scroll")
                        .show(ui, |ui| {
                            let output = TextEdit::multiline(&mut self.source)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY)
                                .desired_rows(30)
                                .lock_focus(true)
                                .show(ui);

                            if output.response.changed() {
                                self.dirty = true;
                                self.reparse();
                            }

                            if let Some(cursor_range) = output.cursor_range {
                                let char_idx = cursor_range.primary.index.0;
                                let line = self
                                    .source
                                    .chars()
                                    .take(char_idx)
                                    .filter(|&c| c == '\n')
                                    .count();
                                self.active_slide = self.deck.slide_index_for_line(line);
                            }
                        });
                });

                // Right column: 16:9 Live Preview
                cols[1].vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Live Preview").strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Next >").clicked() {
                                self.next_slide();
                            }
                            ui.label(format!(
                                "{} / {}",
                                self.active_slide + 1,
                                self.deck.slides.len().max(1)
                            ));
                            if ui.button("< Prev").clicked() {
                                self.prev_slide();
                            }
                        });
                    });
                    ui.separator();

                    let avail = Vec2::new((total_w * 0.48).max(100.0), (total_h - 48.0).max(100.0));
                    let slide_rect = fit_16_9(ui.available_rect_before_wrap(), avail);
                    let bg = self.deck.metadata.background_color();
                    let slide_md = self
                        .deck
                        .slides
                        .get(self.active_slide)
                        .map(|s| s.markdown.as_str())
                        .unwrap_or("");

                    render_slide(ui, slide_rect, slide_md, bg);
                    ui.painter().rect_stroke(
                        slide_rect,
                        0.0,
                        Stroke::new(1.0, Color32::from_gray(120)),
                        egui::StrokeKind::Outside,
                    );
                });
            });
        });
    }

    fn render_present_mode(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let (exit, next, prev) = ctx.input(|i| {
            let exit = i.key_pressed(Key::Escape);
            let next = i.key_pressed(Key::ArrowRight)
                || i.key_pressed(Key::Space)
                || i.key_pressed(Key::ArrowDown)
                || i.key_pressed(Key::PageDown);
            let prev = i.key_pressed(Key::ArrowLeft)
                || i.key_pressed(Key::Backspace)
                || i.key_pressed(Key::ArrowUp)
                || i.key_pressed(Key::PageUp);
            (exit, next, prev)
        });

        if exit {
            self.exit_present_mode(&ctx);
        } else if next {
            self.next_slide();
        } else if prev {
            self.prev_slide();
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::BLACK))
            .show(ui, |ui| {
                let avail_rect = ui.max_rect();
                let slide_rect = fit_16_9(avail_rect, avail_rect.size());
                let bg = self.deck.metadata.background_color();
                let slide_md = self
                    .deck
                    .slides
                    .get(self.active_slide)
                    .map(|s| s.markdown.as_str())
                    .unwrap_or("");

                render_slide(ui, slide_rect, slide_md, bg);

                // Click anywhere on slide to advance
                if ui
                    .interact(slide_rect, ui.scope_id().with("present_click"), Sense::click())
                    .clicked()
                {
                    self.next_slide();
                }

                // Subtle HUD in bottom-right corner
                let hud_text = format!(
                    "{} / {}  •  Esc to exit",
                    self.active_slide + 1,
                    self.deck.slides.len().max(1)
                );
                let muted = muted_text_color(bg);
                ui.painter().text(
                    egui::pos2(slide_rect.right() - 20.0, slide_rect.bottom() - 16.0),
                    egui::Align2::RIGHT_BOTTOM,
                    hud_text,
                    egui::FontId::proportional(14.0),
                    muted,
                );
            });
    }
}

impl eframe::App for RepresentApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if !self.presenting && ctx.input(|i| i.key_pressed(Key::F5)) {
            self.enter_present_mode(&ctx);
        }

        if self.presenting {
            self.render_present_mode(ui);
        } else {
            self.render_toolbar(ui);
            self.render_sidebar(ui);
            self.render_editor_and_preview(ui);
        }
    }
}

/// Computes the largest 16:9 `Rect` centered inside `container` within `max_size`.
fn fit_16_9(container: Rect, max_size: Vec2) -> Rect {
    let w_limit = container.width().min(max_size.x).max(16.0);
    let h_limit = container.height().min(max_size.y).max(9.0);
    let target_aspect = 16.0 / 9.0;

    let (w, h) = if w_limit / h_limit > target_aspect {
        (h_limit * target_aspect, h_limit)
    } else {
        (w_limit, w_limit / target_aspect)
    };

    Rect::from_center_size(container.center(), Vec2::new(w, h))
}
