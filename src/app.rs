use crate::api::{ApiCommand, ApiRequest, ApiResponse, AppStateDto, MetadataDto, SlideDto};
use crate::color::{color_to_hex, contrasting_text_color, muted_text_color};
use crate::deck::{
    default_deck, parse_deck, set_align_in_source, set_background_in_source, set_valign_in_source,
    Deck, HorizontalAlign, VerticalAlign,
};
use crate::markdown::render_slide;
use crate::vim::{VimMode, VimState};
use eframe::egui::{
    self, Align, Color32, Key, Layout, Rect, RichText, Sense, Stroke, TextEdit, Vec2,
    ViewportCommand,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

pub struct RepresentApp {
    source: String,
    deck: Deck,
    active_slide: usize,
    current_file: Option<PathBuf>,
    dirty: bool,
    presenting: bool,
    status_message: Option<(String, Instant)>,
    vim: VimState,
    api_rx: Option<mpsc::Receiver<ApiRequest>>,
    api_port: u16,
    api_online: Arc<AtomicBool>,
}

impl RepresentApp {
    pub fn new(initial_file: Option<PathBuf>) -> Self {
        Self::create(initial_file, None, 0, Arc::new(AtomicBool::new(false)))
    }

    pub fn with_api(
        initial_file: Option<PathBuf>,
        api_rx: mpsc::Receiver<ApiRequest>,
        api_port: u16,
        api_online: Arc<AtomicBool>,
    ) -> Self {
        Self::create(initial_file, Some(api_rx), api_port, api_online)
    }

    fn create(
        initial_file: Option<PathBuf>,
        api_rx: Option<mpsc::Receiver<ApiRequest>>,
        api_port: u16,
        api_online: Arc<AtomicBool>,
    ) -> Self {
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
            vim: VimState::default(),
            api_rx,
            api_port,
            api_online,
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
        self.process_api_requests(&ctx);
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

                let mut halign = self.deck.metadata.align;
                ui.label("Align:");
                let h_changed = ui
                    .selectable_value(&mut halign, HorizontalAlign::Left, "L")
                    .changed()
                    || ui
                        .selectable_value(&mut halign, HorizontalAlign::Center, "C")
                        .changed()
                    || ui
                        .selectable_value(&mut halign, HorizontalAlign::Right, "R")
                        .changed();
                if h_changed {
                    self.source = set_align_in_source(&self.source, halign);
                    self.dirty = true;
                    self.reparse();
                }

                let mut valign = self.deck.metadata.valign;
                ui.label("VAlign:");
                let v_changed = ui
                    .selectable_value(&mut valign, VerticalAlign::Top, "T")
                    .changed()
                    || ui
                        .selectable_value(&mut valign, VerticalAlign::Center, "C")
                        .changed()
                    || ui
                        .selectable_value(&mut valign, VerticalAlign::Bottom, "B")
                        .changed();
                if v_changed {
                    self.source = set_valign_in_source(&self.source, valign);
                    self.dirty = true;
                    self.reparse();
                }

                ui.separator();

                if ui.button("▶ Present (F5)").clicked() {
                    self.enter_present_mode(&ctx);
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mcp_label = if self.api_online.load(Ordering::Relaxed) {
                        format!("MCP API: http://127.0.0.1:{} (online)", self.api_port)
                    } else {
                        "MCP API: offline".to_string()
                    };
                    ui.label(RichText::new(mcp_label).small().weak());
                    ui.separator();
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
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Markdown").strong());
                        let mode_label = match self.vim.mode {
                            VimMode::Normal => "-- NORMAL --",
                            VimMode::Insert => "-- INSERT --",
                            VimMode::Visual => "-- VISUAL --",
                            VimMode::VisualLine => "-- VISUAL LINE --",
                            VimMode::VisualBlock => "-- VISUAL BLOCK --",
                        };
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(mode_label).monospace().weak());
                        });
                    });
                    ui.separator();

                    let editor_id = ui.make_persistent_id("md_editor");
                    if ui.ctx().memory(|m| m.focused().is_none()) {
                        ui.ctx().memory_mut(|m| m.request_focus(editor_id));
                    }
                    let editor_has_focus = ui.ctx().memory(|m| m.has_focus(editor_id));
                    let mut nav_dir: i32 = 0;

                    ui.ctx().input_mut(|i| {
                        let ctrl_k = i.events.iter().any(|e| {
                            matches!(
                                e,
                                egui::Event::Key {
                                    key: Key::K,
                                    pressed: true,
                                    modifiers,
                                    ..
                                } if modifiers.ctrl
                            )
                        });
                        let ctrl_j = i.events.iter().any(|e| {
                            matches!(
                                e,
                                egui::Event::Key {
                                    key: Key::J,
                                    pressed: true,
                                    modifiers,
                                    ..
                                } if modifiers.ctrl
                            )
                        });
                        if ctrl_k || ctrl_j {
                            i.events.retain(|e| {
                                !matches!(
                                    e,
                                    egui::Event::Key {
                                        key: Key::K | Key::J,
                                        modifiers,
                                        ..
                                    } if modifiers.ctrl
                                )
                            });
                            nav_dir = if ctrl_j { 1 } else { -1 };
                        }
                    });

                    if nav_dir != 0 {
                        self.vim.mode = VimMode::Normal;
                        if nav_dir > 0 {
                            self.next_slide();
                        } else {
                            self.prev_slide();
                        }
                        if let Some(slide) = self.deck.slides.get(self.active_slide) {
                            let target_line = slide.start_line;
                            let char_idx = self
                                .source
                                .split_inclusive('\n')
                                .take(target_line)
                                .map(|l| l.chars().count())
                                .sum::<usize>();
                            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), editor_id)
                            {
                                let ccursor = egui::text::CCursor::new(char_idx);
                                state.cursor.set_char_range(Some(
                                    egui::text::CCursorRange::one(ccursor),
                                ));
                                state.store(ui.ctx(), editor_id);
                            }
                        }
                    }

                    if editor_has_focus || self.vim.mode == VimMode::Insert {
                        let mut cur_cursor = egui::TextEdit::load_state(ui.ctx(), editor_id)
                            .and_then(|s| s.cursor.char_range())
                            .map(|r| r.primary.index.0)
                            .unwrap_or(0);

                        let mut new_cursor: Option<usize> = None;
                        let mut modified = false;

                        let mut clipboard_to_copy: Option<String> = None;

                        ui.ctx().input_mut(|i| {
                            let esc_pressed = i.events.iter().any(|e| {
                                matches!(
                                    e,
                                    egui::Event::Key {
                                        key: Key::Escape,
                                        pressed: true,
                                        ..
                                    }
                                )
                            });
                            if esc_pressed {
                                i.events.retain(|e| {
                                    !matches!(
                                        e,
                                        egui::Event::Key {
                                            key: Key::Escape,
                                            ..
                                        }
                                    )
                                });
                                self.vim.handle_escape();
                            }

                            if self.vim.mode == VimMode::Normal || self.vim.mode.is_visual() {
                                let mut ctrl_v_pressed = false;
                                let mut text_chars = Vec::new();
                                i.events.retain(|ev| match ev {
                                    egui::Event::Key {
                                        key: Key::V,
                                        pressed: true,
                                        modifiers,
                                        ..
                                    } if modifiers.ctrl && !modifiers.command && !modifiers.alt => {
                                        ctrl_v_pressed = true;
                                        false
                                    }
                                    egui::Event::Text(s) => {
                                        text_chars.extend(s.chars());
                                        false
                                    }
                                    egui::Event::Key {
                                        key,
                                        pressed: true,
                                        modifiers,
                                        ..
                                    } if !modifiers.command && !modifiers.ctrl && !modifiers.alt => {
                                        !matches!(
                                            key,
                                            Key::Backspace
                                                | Key::Delete
                                                | Key::Enter
                                                | Key::Tab
                                        )
                                    }
                                    _ => true,
                                });

                                if ctrl_v_pressed {
                                    let out = self.vim.handle_ctrl_v(cur_cursor);
                                    if let Some(nc) = out.new_cursor {
                                        cur_cursor = nc;
                                        new_cursor = Some(nc);
                                    }
                                }

                                for ch in text_chars {
                                    let out = self.vim.handle_normal_char(
                                        ch,
                                        &mut self.source,
                                        cur_cursor,
                                    );
                                    if out.modified {
                                        modified = true;
                                    }
                                    if let Some(clip) = out.clipboard_text {
                                        clipboard_to_copy = Some(clip);
                                    }
                                    if let Some(nc) = out.new_cursor {
                                        cur_cursor = nc;
                                        new_cursor = Some(nc);
                                    }
                                }
                            }
                        });

                        if let Some(clip) = clipboard_to_copy {
                            ui.ctx().copy_text(clip);
                        }

                        if modified {
                            self.dirty = true;
                            self.reparse();
                        }

                        if let Some(nc) = new_cursor {
                            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), editor_id)
                            {
                                let ccursor = egui::text::CCursor::new(nc);
                                state.cursor.set_char_range(Some(
                                    egui::text::CCursorRange::one(ccursor),
                                ));
                                state.store(ui.ctx(), editor_id);
                            }
                        }
                    }

                    egui::ScrollArea::vertical()
                        .id_salt("md_editor_scroll")
                        .show(ui, |ui| {
                            if self.vim.mode != VimMode::Insert {
                                ui.visuals_mut().text_cursor.stroke.width = 0.0;
                            }
                            let output = TextEdit::multiline(&mut self.source)
                                .id(editor_id)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY)
                                .min_size(ui.available_size())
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

                                if output.response.has_focus() && self.vim.mode.is_visual() {
                                    let sel_color = egui::Color32::from_rgba_unmultiplied(100, 160, 255, 70);
                                    let right_edge = output.galley_pos.x + output.galley.rect.width().max(ui.available_width());
                                    for (s, e) in self.vim.visual_ranges(&self.source, char_idx) {
                                        let mut line_start = s;
                                        for (i, ch) in self.source.chars().enumerate().skip(s).take(e.saturating_sub(s)) {
                                            if ch == '\n' {
                                                let r_start = output
                                                    .galley
                                                    .pos_from_cursor(egui::text::CCursor::new(line_start))
                                                    .translate(output.galley_pos.to_vec2());
                                                let sel_rect = egui::Rect::from_min_max(
                                                    r_start.min,
                                                    egui::pos2(right_edge, r_start.max.y),
                                                );
                                                ui.painter().rect_filled(sel_rect, 0.0, sel_color);
                                                line_start = i + 1;
                                            }
                                        }
                                        if line_start < e {
                                            let r_start = output
                                                .galley
                                                .pos_from_cursor(egui::text::CCursor::new(line_start))
                                                .translate(output.galley_pos.to_vec2());
                                            let r_end = output
                                                .galley
                                                .pos_from_cursor(egui::text::CCursor::new(e))
                                                .translate(output.galley_pos.to_vec2());
                                            let sel_rect = egui::Rect::from_min_max(
                                                r_start.min,
                                                egui::pos2(r_end.min.x.max(r_start.min.x + 8.0), r_end.max.y),
                                            );
                                            ui.painter().rect_filled(sel_rect, 0.0, sel_color);
                                        }
                                    }
                                }

                                if output.response.has_focus() && self.vim.mode != VimMode::Insert {
                                    let time = ui.ctx().input(|i| i.time);
                                    let visible = (time * 4.0) as i64 % 2 == 0;
                                    ui.ctx().request_repaint_after(Duration::from_millis(125));
                                    if visible {
                                        let mut rect = output
                                            .galley
                                            .pos_from_cursor(cursor_range.primary)
                                            .translate(output.galley_pos.to_vec2());
                                        let block_w = (rect.height() * 0.55).max(6.0);
                                        rect.max.x = rect.min.x + block_w;
                                        let color = ui.visuals().selection.stroke.color.linear_multiply(0.55);
                                        ui.painter().rect_filled(rect, 0.0, color);
                                    }
                                }
                            }
                        });
                });

                // Right column: 16:9 Live Preview
                cols[1].vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Live Preview").strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(format!(
                                "{} / {}",
                                self.active_slide + 1,
                                self.deck.slides.len().max(1)
                            ));
                        });
                    });
                    ui.separator();

                    let container = ui.available_rect_before_wrap();
                    let avail = Vec2::new((total_w * 0.48).max(100.0), (total_h - 48.0).max(100.0));
                    let fitted = fit_16_9(container, avail);
                    let slide_rect = Rect::from_min_size(
                        egui::pos2(fitted.min.x, container.min.y),
                        fitted.size(),
                    );
                    let bg = self.deck.metadata.background_color();
                    let halign = self.deck.metadata.align;
                    let valign = self.deck.metadata.valign;
                    let slide_md = self
                        .deck
                        .slides
                        .get(self.active_slide)
                        .map(|s| s.markdown.as_str())
                        .unwrap_or("");

                    render_slide(ui, slide_rect, slide_md, bg, halign, valign);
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
        self.process_api_requests(&ctx);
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
                let halign = self.deck.metadata.align;
                let valign = self.deck.metadata.valign;
                let slide_md = self
                    .deck
                    .slides
                    .get(self.active_slide)
                    .map(|s| s.markdown.as_str())
                    .unwrap_or("");

                render_slide(ui, slide_rect, slide_md, bg, halign, valign);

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

impl RepresentApp {
    fn process_api_requests(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.api_rx.take() else {
            return;
        };
        while let Ok(req) = rx.try_recv() {
            let resp = self.handle_api_command(req.command, ctx);
            let _ = req.reply.send(resp);
        }
        self.api_rx = Some(rx);
    }

    fn state_dto(&self) -> AppStateDto {
        let align = match self.deck.metadata.align {
            HorizontalAlign::Left => "left",
            HorizontalAlign::Center => "center",
            HorizontalAlign::Right => "right",
        };
        let valign = match self.deck.metadata.valign {
            VerticalAlign::Top => "top",
            VerticalAlign::Center => "center",
            VerticalAlign::Bottom => "bottom",
        };
        AppStateDto {
            source: self.source.clone(),
            slide_count: self.deck.slides.len(),
            active_slide: self.active_slide,
            presenting: self.presenting,
            dirty: self.dirty,
            current_file: self
                .current_file
                .as_ref()
                .map(|p| p.to_string_lossy().to_string()),
            metadata: MetadataDto {
                background: self.deck.metadata.background.clone(),
                align: align.to_string(),
                valign: valign.to_string(),
            },
        }
    }

    fn handle_api_command(&mut self, cmd: ApiCommand, ctx: &egui::Context) -> ApiResponse {
        match cmd {
            ApiCommand::GetState => {
                ApiResponse::ok(serde_json::to_value(self.state_dto()).unwrap_or_default())
            }
            ApiCommand::ListSlides => {
                let slides: Vec<SlideDto> = self
                    .deck
                    .slides
                    .iter()
                    .enumerate()
                    .map(|(index, s)| SlideDto {
                        index,
                        markdown: s.markdown.clone(),
                        start_line: s.start_line,
                        end_line: s.end_line,
                    })
                    .collect();
                ApiResponse::ok(serde_json::json!({ "slides": slides }))
            }
            ApiCommand::GetSlide { index } => match self.deck.slides.get(index) {
                Some(s) => ApiResponse::ok(
                    serde_json::to_value(SlideDto {
                        index,
                        markdown: s.markdown.clone(),
                        start_line: s.start_line,
                        end_line: s.end_line,
                    })
                    .unwrap_or_default(),
                ),
                None => ApiResponse::err(404, format!("Slide {index} out of range")),
            },
            ApiCommand::SetDeck { source } => {
                self.source = source;
                self.dirty = true;
                self.reparse();
                self.set_status("Deck updated via API");
                ApiResponse::ok(serde_json::to_value(self.state_dto()).unwrap_or_default())
            }
            ApiCommand::GoToSlide { index } => {
                if self.deck.slides.is_empty() {
                    return ApiResponse::err(400, "Deck has no slides");
                }
                if index >= self.deck.slides.len() {
                    return ApiResponse::err(
                        404,
                        format!(
                            "Slide {index} out of range (0..{})",
                            self.deck.slides.len()
                        ),
                    );
                }
                self.active_slide = index;
                ApiResponse::ok(serde_json::to_value(self.state_dto()).unwrap_or_default())
            }
            ApiCommand::SetPresenting { presenting } => {
                if presenting && !self.presenting {
                    self.enter_present_mode(ctx);
                } else if !presenting && self.presenting {
                    self.exit_present_mode(ctx);
                }
                ApiResponse::ok(serde_json::to_value(self.state_dto()).unwrap_or_default())
            }
            ApiCommand::SetMetadata {
                background,
                align,
                valign,
            } => {
                if let Some(bg) = background {
                    self.source = set_background_in_source(&self.source, &bg);
                }
                if let Some(a) = align {
                    let parsed = match a.to_lowercase().as_str() {
                        "left" => Some(HorizontalAlign::Left),
                        "center" => Some(HorizontalAlign::Center),
                        "right" => Some(HorizontalAlign::Right),
                        _ => None,
                    };
                    if let Some(h) = parsed {
                        self.source = set_align_in_source(&self.source, h);
                    } else {
                        return ApiResponse::err(400, format!("Invalid align: {a}"));
                    }
                }
                if let Some(v) = valign {
                    let parsed = match v.to_lowercase().as_str() {
                        "top" => Some(VerticalAlign::Top),
                        "center" => Some(VerticalAlign::Center),
                        "bottom" => Some(VerticalAlign::Bottom),
                        _ => None,
                    };
                    if let Some(va) = parsed {
                        self.source = set_valign_in_source(&self.source, va);
                    } else {
                        return ApiResponse::err(400, format!("Invalid valign: {v}"));
                    }
                }
                self.dirty = true;
                self.reparse();
                ApiResponse::ok(serde_json::to_value(self.state_dto()).unwrap_or_default())
            }
            ApiCommand::OpenFile { path } => {
                let pb = PathBuf::from(&path);
                match std::fs::read_to_string(&pb) {
                    Ok(contents) => {
                        self.source = contents;
                        self.current_file = Some(pb);
                        self.dirty = false;
                        self.active_slide = 0;
                        self.reparse();
                        self.set_status(format!("Opened {path}"));
                        ApiResponse::ok(serde_json::to_value(self.state_dto()).unwrap_or_default())
                    }
                    Err(err) => ApiResponse::err(400, format!("Failed to open {path}: {err}")),
                }
            }
            ApiCommand::SaveFile { path } => {
                let target = path.map(PathBuf::from).or_else(|| self.current_file.clone());
                let Some(target_path) = target else {
                    return ApiResponse::err(400, "No file path specified and no current file open");
                };
                match std::fs::write(&target_path, &self.source) {
                    Ok(()) => {
                        self.current_file = Some(target_path.clone());
                        self.dirty = false;
                        self.set_status(format!("Saved {}", target_path.display()));
                        ApiResponse::ok(serde_json::to_value(self.state_dto()).unwrap_or_default())
                    }
                    Err(err) => ApiResponse::err(
                        500,
                        format!("Failed to save {}: {err}", target_path.display()),
                    ),
                }
            }
        }
    }
}

impl eframe::App for RepresentApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.process_api_requests(&ctx);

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
