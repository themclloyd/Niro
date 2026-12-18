mod clipboard;
mod export;
mod input;
mod paint;
mod state;
mod store;

static HANDWRITING_FONT: &[u8] = include_bytes!("../assets/PatrickHand.ttf");

use eframe::egui::{self, pos2, vec2, Color32, RichText, Sense, Stroke};
use niro_core::*;
use state::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

const ACCENT: Color32 = Color32::from_rgb(10, 132, 255);

fn chrome(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgba_unmultiplied(40, 40, 44, 235)
    } else {
        Color32::from_rgba_unmultiplied(248, 248, 250, 235)
    }
}
fn chrome_stroke(dark: bool) -> Color32 {
    if dark {
        Color32::from_white_alpha(14)
    } else {
        Color32::from_black_alpha(20)
    }
}
fn txt(dark: bool) -> Color32 {
    if dark {
        Color32::from_white_alpha(235)
    } else {
        Color32::from_rgba_unmultiplied(28, 28, 34, 235)
    }
}
fn txt_dim(dark: bool) -> Color32 {
    if dark {
        Color32::from_white_alpha(150)
    } else {
        // dark enough to stay readable on the light chrome at small sizes
        // (zoom readout, inspector labels)
        Color32::from_rgba_unmultiplied(88, 88, 102, 235)
    }
}
/// Translucent fill for hovered/active island buttons.
fn island_bg(dark: bool, active: bool, hot: bool) -> Color32 {
    if dark {
        if active {
            Color32::from_white_alpha(40)
        } else if hot {
            Color32::from_white_alpha(20)
        } else {
            Color32::TRANSPARENT
        }
    } else if active {
        Color32::from_black_alpha(30)
    } else if hot {
        Color32::from_black_alpha(14)
    } else {
        Color32::TRANSPARENT
    }
}

/// Which top-level screen is showing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Home,
    Canvas,
}

/// Simplified shape used for board-card thumbnails on the home screen.
#[derive(Clone)]
enum Prim {
    Filled { r: Rect, color: Color32 },
    Stroked { r: Rect, color: Color32, w: f64 },
    Path { pts: Vec<Point>, color: Color32, w: f64 },
}

impl Prim {
    fn bounds(&self) -> Rect {
        match self {
            Prim::Filled { r, .. } | Prim::Stroked { r, .. } => *r,
            Prim::Path { pts, w, .. } => {
                if pts.is_empty() {
                    return Rect::default();
                }
                let mut b = Rect::new(pts[0].x, pts[0].y, 0.0, 0.0);
                for p in pts {
                    b = b.union(&Rect::new(p.x, p.y, 0.0, 0.0));
                }
                let pad = w / 2.0;
                Rect::new(b.x - pad, b.y - pad, b.w + 2.0 * pad, b.h + 2.0 * pad)
            }
        }
    }
}

/// Cached thumbnail geometry for one board file, refreshed when the
/// file's mtime changes.
struct PreviewEntry {
    modified: SystemTime,
    prims: Vec<Prim>,
    count: usize,
}

struct NiroApp {
    ed: Editor,
    boards: Vec<store::BoardMeta>,
    screen: Screen,
    /// Home-screen search filter.
    search: String,
    /// Theme override from settings; `None` = follow the OS.
    theme_override: Option<egui::Theme>,
    autosave: bool,
    settings_open: bool,
    /// Board pending deletion confirmation.
    confirm_delete: Option<PathBuf>,
    /// Board thumbnails keyed by file path.
    previews: HashMap<PathBuf, PreviewEntry>,
    last_save: f64,
    /// Selection signature used to scope property-panel undo checkpoints.
    props_sig: String,
    props_dirty: bool,
    name_checkpointed: bool,
    /// Follows the OS light/dark setting; refreshed every frame.
    dark: bool,
    /// Last rendered status string + when it changed, for the toast.
    last_status: String,
    status_since: f64,
    /// Find & replace panel state.
    find_query: String,
    find_replace: String,
    find_index: usize,
    /// Draft text for adding a comment reply in the inspector.
    comment_draft: String,
    /// Display name used as the comment author (settings → profile).
    user_name: String,
    /// First-run prompt asking for the user's name.
    name_prompt: bool,
}

impl NiroApp {
    fn new() -> Self {
        let settings = store::load_settings();
        let theme_override = match settings.theme.as_deref() {
            Some("light") => Some(egui::Theme::Light),
            Some("dark") => Some(egui::Theme::Dark),
            _ => None,
        };
        let user_name = {
            let n = settings.user_name.trim().to_string();
            if n.is_empty() { "You".to_string() } else { n }
        };
        let name_prompt = settings.user_name.trim().is_empty();
        let mut ed = Editor::new();
        ed.user_name = user_name.clone();
        Self {
            ed,
            boards: store::list(),
            screen: Screen::Home,
            search: String::new(),
            theme_override,
            autosave: settings.autosave,
            settings_open: false,
            confirm_delete: None,
            previews: HashMap::new(),
            last_save: 0.0,
            props_sig: String::new(),
            props_dirty: false,
            name_checkpointed: false,
            dark: true,
            last_status: String::new(),
            status_since: 0.0,
            find_query: String::new(),
            find_replace: String::new(),
            find_index: 0,
            comment_draft: String::new(),
            user_name,
            name_prompt,
        }
    }

    fn save_current(&mut self) {
        let board = self.ed.doc.board.clone();
        match store::save(&board) {
            Ok(p) => {
                self.ed.board_path = Some(p);
                self.ed.dirty = false;
                self.ed.status = format!("Saved {}", board.name);
                self.boards = store::list();
            }
            Err(e) => self.ed.status = format!("Save failed: {}", e),
        }
    }

    fn new_board(&mut self) {
        // don't drop unsaved edits — the autosave interval may not have
        // elapsed yet
        if self.ed.dirty {
            self.save_current();
        }
        let name = "Untitled board".to_string();
        self.ed.doc = Doc::new(&name);
        self.ed.selection.clear();
        self.ed.edit = None;
        self.ed.drag = None;
        self.ed.menu_item = None;
        self.ed.active_group = None;
        self.ed.chat = None;
        self.ed.board_path = None;
        self.ed.dirty = true;
        self.name_checkpointed = false;
        self.screen = Screen::Canvas;
        self.ed.status = "New board".into();
    }

    /// Back to the home screen; saves first if the board has unsaved edits.
    fn go_home(&mut self) {
        if self.ed.dirty {
            self.save_current();
        }
        self.boards = store::list();
        self.screen = Screen::Home;
    }

    fn persist_settings(&self) {
        let theme = self.theme_override.map(|t| match t {
            egui::Theme::Light => "light".to_string(),
            egui::Theme::Dark => "dark".to_string(),
        });
        let _ = store::save_settings(&store::Settings {
            theme,
            autosave: self.autosave,
            user_name: self.user_name.clone(),
        });
    }

    fn load_board(&mut self, idx: usize) {
        let Some(path) = self.boards.get(idx).map(|m| m.path.clone()) else {
            return;
        };
        if self.ed.dirty {
            self.save_current();
        }
        match store::load(&path) {
            Ok(mut b) => {
                b.frames_on_bottom();
                let name = b.name.clone();
                self.ed.doc.board = b;
                self.ed.doc.history.clear();
                self.ed.board_path = Some(path.clone());
                self.ed.selection.clear();
                self.ed.edit = None;
                self.ed.drag = None;
                self.ed.menu_item = None;
                self.ed.active_group = None;
                self.ed.chat = None;
                self.ed.dirty = false;
                self.name_checkpointed = false;
                self.screen = Screen::Canvas;
                self.ed.status = format!("Loaded {}", name);
            }
            Err(e) => self.ed.status = format!("Load failed: {}", e),
        }
    }
}

impl eframe::App for NiroApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Theme: explicit override from settings, else follow the OS.
        let theme = self.theme_override.unwrap_or_else(|| {
            ctx.system_theme().unwrap_or(egui::Theme::Dark)
        });
        ctx.set_theme(theme);
        self.dark = theme == egui::Theme::Dark;
        // reset the props-panel undo flag whenever the selection changes
        let sig = self.ed.selection.join("|");
        if sig != self.props_sig {
            self.props_sig = sig;
            self.props_dirty = false;
            self.comment_draft.clear();
        }
        self.ed.floating_rects.clear();
        resize_edges(ctx);

        match self.screen {
            Screen::Home => {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(chrome(self.dark)))
                    .show(ctx, |ui| self.home_content(ui));
            }
            Screen::Canvas => {
                self.top_bar(ctx);
                self.dock(ctx);
                self.inspector(ctx);
                self.selection_toolbar(ctx);
                self.status_toast(ctx);

                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(Color32::WHITE))
                    .show(ctx, |ui| {
                        let rect = ui.max_rect();
                        // Handle drag and drop
                        self.handle_drag_drop(ctx, rect);
                        paint::paint(ui, &self.ed, rect, (&self.find_query, self.find_index));
                        input::canvas_input(ui, ctx, &mut self.ed, rect);
                        edit_overlay(ui, &mut self.ed);
                    });
                self.find_window(ctx);
            }
        }

        self.settings_window(ctx);
        self.name_prompt_window(ctx);
        self.confirm_delete_window(ctx);

        // autosave dirty boards every ~3s
        let now = ctx.input(|i| i.time);
        if self.screen == Screen::Canvas
            && self.autosave
            && self.ed.dirty
            && now - self.last_save > 3.0
        {
            self.last_save = now;
            self.save_current();
        }

        // keep repainting while dragging, editing, or a toast is fading
        if self.screen == Screen::Canvas
            && (self.ed.drag.is_some()
                || self.ed.edit.is_some()
                || self.ed.chat.is_some()
                || self.toast_visible(now))
        {
            ctx.request_repaint();
        }
    }
}

impl NiroApp {
    /// Whether the status toast should currently be on screen.
    fn toast_visible(&self, now: f64) -> bool {
        !self.ed.status.is_empty() && now - self.status_since < 3.5
    }

    /// Transient bottom-left notification for `ed.status` — Miro-style.
    /// Fades out over the last 0.5s of its 3.5s lifetime.
    fn status_toast(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if self.ed.status != self.last_status {
            self.last_status = self.ed.status.clone();
            self.status_since = now;
        }
        if !self.toast_visible(now) {
            return;
        }
        let age = now - self.status_since;
        let fade = ((3.5 - age) / 0.5).clamp(0.0, 1.0);
        let bg_a = (fade * 230.0) as u8;
        let fg_a = (fade * 255.0) as u8;
        let msg = self.ed.status.clone();
        let mut rect = None;
        egui::Area::new(egui::Id::new("status_toast"))
            .order(egui::Order::Middle)
            .anchor(egui::Align2::LEFT_BOTTOM, vec2(16.0, -16.0))
            .show(ctx, |ui| {
                let resp = egui::Frame::NONE
                    .fill(Color32::from_black_alpha(bg_a))
                    .corner_radius(egui::CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(14, 9))
                    .shadow(egui::Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_black_alpha((fade * 90.0) as u8),
                    })
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(&msg)
                                .color(Color32::from_white_alpha(fg_a))
                                .size(12.5),
                        );
                    });
                rect = Some(resp.response.rect);
            });
        // keep canvas clicks from landing on the toast
        if let Some(r) = rect {
            self.ed.add_floating_rect(r);
        }
    }

    fn handle_drag_drop(&mut self, ctx: &egui::Context, canvas_rect: egui::Rect) {
        use std::path::Path;

        // Check for drag and drop
        let hovered = ctx.input(|i| i.hover_files().cloned());
        let dropped = ctx.input(|i| i.dropped_files().cloned());

        // Update hover state
        if let Some(files) = hovered {
            self.ed.dragged_files = files;
            if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                self.ed.drag_hover_pos = pos;
            }
        } else if dropped.is_some() {
            // Clear hover on drop
            self.ed.dragged_files.clear();
            self.ed.drag_hover_pos = None;
        } else {
            self.ed.dragged_files.clear();
            self.ed.drag_hover_pos = None;
        }

        // Process dropped files
        if let Some(files) = dropped {
            if files.is_empty() {
                return;
            }

            self.ed.checkpoint();
            let drop_pos = ctx.input(|i| i.pointer.hover_pos())
                .unwrap_or(canvas_rect.center());
            let world_pos = self.ed.cam.to_world(drop_pos, canvas_rect.min);

            for (i, path) in files.iter().enumerate() {
                let offset_x = (i % 3) as f64 * 500.0;
                let offset_y = (i / 3) as f64 * 400.0;
                let center = Point::new(world_pos.x + offset_x, world_pos.y + offset_y);

                if let Some(items) = self.items_from_file(path, center) {
                    for item in items {
                        self.ed.doc.board.add(item);
                    }
                }
            }

            self.ed.dirty = true;
            self.ed.status = format!("Dropped {} file(s)", files.len());
        }
    }

    fn items_from_file(&self, path: &Path, center: Point) -> Option<Vec<Item>> {
        use crate::clipboard;
        use std::fs;

        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let extension_lower = extension.to_lowercase();

        // Image files
        if matches!(extension_lower.as_str(), "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg") {
            if let Ok(data) = fs::read(path) {
                let mime = match extension_lower.as_str() {
                    "svg" => "image/svg+xml",
                    "png" => "image/png",
                    "jpg" | "jpeg" => "image/jpeg",
                    "gif" => "image/gif",
                    "bmp" => "image/bmp",
                    "webp" => "image/webp",
                    _ => "image/png",
                };
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("image");

                // Get image dimensions
                let (width, height) = if extension_lower == "svg" {
                    clipboard::svg_dimensions(&data).unwrap_or((480, 360))
                } else {
                    let img = image::load_from_memory(&data).ok()?;
                    (img.width() as usize, img.height() as usize)
                };

                let (w, h) = clipboard::fit_size(width, height, 480.0);

                return Some(vec![Item::Media {
                    id: new_id(),
                    rect: Rect::new(center.x - w / 2.0, center.y - h / 2.0, w, h),
                    mime: mime.into(),
                    name: name.into(),
                    data: std::sync::Arc::from(data.as_slice()),
                }]);
            }
        }

        // Text files
        if matches!(extension_lower.as_str(), "txt" | "md" | "rtf") {
            if let Ok(text) = fs::read_to_string(path) {
                let lines = text.lines().count().max(1) as f64;
                let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(1) as f64;
                let width = (longest * 15.0 + 36.0).clamp(220.0, 680.0);
                let height = (lines * 38.0 + 22.0).max(64.0);
                return Some(vec![Item::Text {
                    id: new_id(),
                    rect: Rect::new(center.x - width / 2.0, center.y - height / 2.0, width, height),
                    text,
                    font_size: 28.0,
                    color: "#1c1917".into(),
                    font_family: "handwriting".into(),
                }]);
            }
        }

        // PDF files - create a link or placeholder
        if extension_lower == "pdf" {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("document");
            return Some(vec![Item::Link {
                id: new_id(),
                rect: Rect::new(center.x - 115.0, center.y - 24.0, 230.0, 48.0),
                url: path.to_string_lossy().into_owned(),
                label: name.into(),
            }]);
        }

        // Any other file - create a link
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
        Some(vec![Item::Link {
            id: new_id(),
            rect: Rect::new(center.x - 115.0, center.y - 24.0, 230.0, 48.0),
            url: path.to_string_lossy().into_owned(),
            label: name.into(),
        }])
    }
}

// ---------------------------------------------------------------------------
// Home screen
// ---------------------------------------------------------------------------

impl NiroApp {
    fn home_content(&mut self, ui: &mut egui::Ui) {
        self.refresh_previews();
        let ctx = ui.ctx().clone();

        // frameless window: the header row doubles as the titlebar —
        // drag it to move the window, double-click to maximize/restore.
        // Registered before the widgets below so they stay on top.
        let mut top = ui.max_rect();
        top.max.y = top.top() + 96.0;
        let drag = ui.interact(top, ui.id().with("home_drag"), Sense::click_and_drag());
        window_drag_response(&drag, &ctx);

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(28.0);
            ui.vertical(|ui| {
                ui.label(RichText::new("Niro").size(30.0).strong().color(txt(self.dark)));
                ui.label(
                    RichText::new("Pick a board to open, or start a new one.")
                        .color(txt_dim(self.dark)),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // caption buttons sit flush against the window's right edge
                window_caption(ui, &ctx, self.dark);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(egui_phosphor::regular::SLIDERS_HORIZONTAL)
                                .size(16.0)
                                .color(txt_dim(self.dark)),
                        )
                        .frame(false),
                    )
                    .on_hover_text("Settings")
                    .clicked()
                {
                    self.settings_open = true;
                }
                ui.add_space(4.0);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("New board").size(13.0).color(Color32::WHITE),
                        )
                        .fill(ACCENT)
                        .min_size(vec2(0.0, 30.0)),
                    )
                    .clicked()
                {
                    self.new_board();
                }
                ui.add_space(28.0);
            });
        });
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(28.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Search boards…")
                    .desired_width(300.0),
            );
        });
        ui.add_space(6.0);

        let query = self.search.trim().to_lowercase();
        let visible: Vec<(usize, store::BoardMeta)> = self
            .boards
            .iter()
            .enumerate()
            .filter(|(_, b)| query.is_empty() || b.name.to_lowercase().contains(&query))
            .map(|(i, b)| (i, b.clone()))
            .collect();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(8.0);
                if visible.is_empty() {
                    ui.add_space(90.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(if self.boards.is_empty() {
                                "No boards yet — create one to get started."
                            } else {
                                "No boards match your search."
                            })
                            .color(txt_dim(self.dark)),
                        );
                    });
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(16.0, 16.0);
                        for (i, meta) in &visible {
                            self.board_card(ui, *i, meta);
                        }
                    });
                }
            });
    }

    /// Load/refresh thumbnail geometry for every board on disk.
    fn refresh_previews(&mut self) {
        for m in &self.boards {
            let fresh = self
                .previews
                .get(&m.path)
                .map(|e| e.modified == m.modified)
                .unwrap_or(false);
            if fresh {
                continue;
            }
            match store::load(&m.path) {
                Ok(b) => {
                    let count = b.items.len();
                    let prims = prims_for_board(&b);
                    self.previews.insert(
                        m.path.clone(),
                        PreviewEntry {
                            modified: m.modified,
                            prims,
                            count,
                        },
                    );
                }
                Err(_) => {
                    self.previews.remove(&m.path);
                }
            }
        }
        let paths: Vec<PathBuf> = self.boards.iter().map(|b| b.path.clone()).collect();
        self.previews.retain(|p, _| paths.contains(p));
    }

    /// One board card: live thumbnail, name, item count, modified time.
    /// Click opens the board; the × in the corner asks to delete it.
    fn board_card(&mut self, ui: &mut egui::Ui, idx: usize, meta: &store::BoardMeta) {
        let count = self
            .previews
            .get(&meta.path)
            .map(|e| e.count)
            .unwrap_or(0);
        let (rect, resp) = ui.allocate_exact_size(vec2(236.0, 196.0), Sense::click());
        let p = ui.painter().with_clip_rect(rect);

        let hot = resp.hovered() || resp.is_pointer_button_down_on();
        let card_bg = if hot {
            if self.dark {
                Color32::from_white_alpha(24)
            } else {
                Color32::from_black_alpha(12)
            }
        } else if self.dark {
            Color32::from_white_alpha(10)
        } else {
            Color32::from_black_alpha(5)
        };
        p.rect_filled(rect, 12.0, card_bg);
        p.rect_stroke(
            rect,
            12.0,
            Stroke::new(1.0_f32, chrome_stroke(self.dark)),
            egui::StrokeKind::Inside,
        );

        // thumbnail area — the canvas is always white, so the preview is too
        let pv = egui::Rect::from_min_max(
            rect.min + vec2(10.0, 10.0),
            pos2(rect.max.x - 10.0, rect.max.y - 46.0),
        );
        p.rect_filled(pv, 8.0, Color32::WHITE);
        p.rect_stroke(
            pv,
            8.0,
            Stroke::new(1.0_f32, Color32::from_black_alpha(18)),
            egui::StrokeKind::Inside,
        );
        let dot = Color32::from_black_alpha(26);
        let mut dy = pv.top() + 9.0;
        while dy < pv.bottom() {
            let mut dx = pv.left() + 9.0;
            while dx < pv.right() {
                p.circle_filled(pos2(dx, dy), 1.0, dot);
                dx += 18.0;
            }
            dy += 18.0;
        }

        // draw the board's items scaled into the preview
        let mut bounds: Option<Rect> = None;
        if let Some(e) = self.previews.get(&meta.path) {
            for prim in &e.prims {
                let b = prim.bounds();
                if b.w > 0.0 || b.h > 0.0 {
                    bounds = Some(match bounds {
                        Some(u) => u.union(&b),
                        None => b,
                    });
                }
            }
        }
        match (self.previews.get(&meta.path), bounds) {
            (Some(e), Some(b)) if b.w > 0.5 && b.h > 0.5 => {
                let pad = 14.0;
                let aw = (pv.width() - 2.0 * pad).max(1.0);
                let ah = (pv.height() - 2.0 * pad).max(1.0);
                let s = ((aw as f64) / b.w).min((ah as f64) / b.h);
                let cx = b.x + b.w / 2.0;
                let cy = b.y + b.h / 2.0;
                let map = |pt: Point| -> egui::Pos2 {
                    pos2(
                        (pv.center().x as f64 + (pt.x - cx) * s) as f32,
                        (pv.center().y as f64 + (pt.y - cy) * s) as f32,
                    )
                };
                for prim in &e.prims {
                    match prim {
                        Prim::Filled { r, color } => {
                            let a = map(Point::new(r.x, r.y));
                            let bb = map(Point::new(r.right(), r.bottom()));
                            p.rect_filled(
                                egui::Rect::from_min_max(a, bb),
                                3.0,
                                *color,
                            );
                        }
                        Prim::Stroked { r, color, w } => {
                            let a = map(Point::new(r.x, r.y));
                            let bb = map(Point::new(r.right(), r.bottom()));
                            p.rect_stroke(
                                egui::Rect::from_min_max(a, bb),
                                3.0,
                                Stroke::new((*w * s).max(0.8) as f32, *color),
                                egui::StrokeKind::Inside,
                            );
                        }
                        Prim::Path { pts, color, w } => {
                            let sp: Vec<egui::Pos2> = pts.iter().map(|pt| map(*pt)).collect();
                            let lw = (*w * s).max(0.8) as f32;
                            if sp.len() >= 2 {
                                p.add(egui::Shape::line(
                                    sp,
                                    Stroke::new(lw, *color),
                                ));
                            } else if let Some(&q) = sp.first() {
                                p.circle_filled(q, (lw / 2.0).max(1.0), *color);
                            }
                        }
                    }
                }
            }
            _ => {
                glyph(
                    &p,
                    pv.shrink(34.0),
                    egui_phosphor::regular::NOTE,
                    26.0,
                    Color32::from_black_alpha(60),
                );
            }
        }

        // name + meta
        let mut name = meta.name.clone();
        if name.chars().count() > 30 {
            name = format!("{}…", name.chars().take(29).collect::<String>());
        }
        p.text(
            pos2(rect.left() + 12.0, rect.max.y - 36.0),
            egui::Align2::LEFT_CENTER,
            name,
            egui::FontId::proportional(13.0),
            txt(self.dark),
        );
        p.text(
            pos2(rect.left() + 12.0, rect.max.y - 17.0),
            egui::Align2::LEFT_CENTER,
            format!("{} items · {}", count, time_ago(meta.modified)),
            egui::FontId::proportional(11.0),
            txt_dim(self.dark),
        );

        // delete affordance, top-right, on hover
        let dz = egui::Rect::from_min_max(
            rect.max - vec2(36.0, 36.0),
            rect.max - vec2(9.0, 9.0),
        );
        if hot {
            p.rect_filled(
                dz,
                8.0,
                if self.dark {
                    Color32::from_white_alpha(30)
                } else {
                    Color32::from_black_alpha(18)
                },
            );
            glyph(&p, dz.shrink(7.0), egui_phosphor::regular::X, 11.0, txt_dim(self.dark));
        }

        if resp.clicked() {
            let on_delete = resp
                .interact_pointer_pos()
                .map(|pos| dz.contains(pos))
                .unwrap_or(false);
            if on_delete {
                self.confirm_delete = Some(meta.path.clone());
            } else {
                self.load_board(idx);
            }
        }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let mut open = true;
        egui::Window::new("Settings")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(RichText::new("Appearance").strong().color(txt(self.dark)));
                let mut mode = match self.theme_override {
                    None => 0,
                    Some(egui::Theme::Light) => 1,
                    Some(egui::Theme::Dark) => 2,
                };
                ui.horizontal(|ui| {
                    ui.radio_value(&mut mode, 0, "System");
                    ui.radio_value(&mut mode, 1, "Light");
                    ui.radio_value(&mut mode, 2, "Dark");
                });
                let new_theme = match mode {
                    1 => Some(egui::Theme::Light),
                    2 => Some(egui::Theme::Dark),
                    _ => None,
                };
                if new_theme != self.theme_override {
                    self.theme_override = new_theme;
                    self.persist_settings();
                }
                ui.add_space(6.0);
                if ui.checkbox(&mut self.autosave, "Autosave boards").changed() {
                    self.persist_settings();
                }
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(RichText::new("Profile").strong().color(txt(self.dark)));
                ui.label(
                    RichText::new("Name shown as the author on your comments")
                        .color(txt_dim(self.dark))
                        .small(),
                );
                let mut name = self.user_name.clone();
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut name)
                        .desired_width(200.0)
                        .hint_text("Your name"),
                );
                let committed = resp.lost_focus()
                    || ui.input(|i| i.key_pressed(egui::Key::Enter));
                if name.trim() != self.user_name.trim() {
                    // live-update so the next comment uses the new name;
                    // persist once the field is committed
                    self.user_name = name.trim().to_string();
                    self.ed.user_name = self.user_name.clone();
                    if committed {
                        self.persist_settings();
                    }
                } else if committed && self.user_name != "You" {
                    // unchanged text but ensure settings have it
                    self.persist_settings();
                }
            });
        self.settings_open = open;
    }

    /// First-run prompt: ask for the display name used on comments.
    fn name_prompt_window(&mut self, ctx: &egui::Context) {
        if !self.name_prompt {
            return;
        }
        let mut open = true;
        egui::Window::new("Welcome to Niro")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("What should we call you?")
                        .strong()
                        .color(txt(self.dark)),
                );
                ui.label(
                    RichText::new("This name appears as the author on comments you post.")
                        .color(txt_dim(self.dark))
                        .small(),
                );
                ui.add_space(6.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.user_name)
                        .desired_width(240.0)
                        .hint_text("Your name")
                        .id(egui::Id::new("name_prompt_field")),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Continue").clicked()
                        || (resp.has_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    {
                        let n = self.user_name.trim().to_string();
                        self.user_name = if n.is_empty() { "You".into() } else { n };
                        self.ed.user_name = self.user_name.clone();
                        self.persist_settings();
                        self.name_prompt = false;
                    }
                });
            });
        if !open {
            self.name_prompt = false;
        }
    }

    fn confirm_delete_window(&mut self, ctx: &egui::Context) {
        let Some(path) = self.confirm_delete.clone() else {
            return;
        };
        let name = self
            .boards
            .iter()
            .find(|b| b.path == path)
            .map(|b| b.name.clone())
            .unwrap_or_else(|| {
                path.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("board")
                    .to_string()
            });
        let mut open = true;
        let mut cancelled = false;
        let mut confirmed = false;
        egui::Window::new("Delete board")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(format!("Delete \"{name}\"? This can't be undone."));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Delete").clicked() {
                        confirmed = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancelled = true;
                    }
                });
            });
        if confirmed {
            if self.ed.board_path.as_ref() == Some(&path) {
                self.ed.board_path = None;
            }
            self.previews.remove(&path);
            let _ = store::delete_board(&path);
            self.boards = store::list();
        }
        self.confirm_delete = if open && !confirmed && !cancelled {
            Some(path)
        } else {
            None
        };
    }
}

// ---------------------------------------------------------------------------
// Chrome
// ---------------------------------------------------------------------------

/// Which native window caption button to draw.
#[derive(Clone, Copy)]
enum Cap {
    Min,
    Max,
    Close,
}

/// Custom-drawn caption button for the frameless titlebar. Close turns red
/// on hover, Windows-style.
fn caption_button(ui: &mut egui::Ui, cap: Cap, dark: bool, maximized: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(44.0, 32.0), Sense::click());
    let p = ui.painter();
    let hot = resp.hovered() || resp.is_pointer_button_down_on();
    if hot {
        let bg = match cap {
            Cap::Close => Color32::from_rgb(232, 17, 35),
            _ if dark => Color32::from_white_alpha(28),
            _ => Color32::from_black_alpha(14),
        };
        p.rect_filled(rect, 0.0, bg);
    }
    let glyph = if hot && matches!(cap, Cap::Close) {
        Color32::WHITE
    } else {
        txt_dim(dark)
    };
    let stroke = Stroke::new(1.1_f32, glyph);
    let c = rect.center();
    match cap {
        Cap::Min => {
            p.line_segment(
                [pos2(c.x - 6.0, c.y), pos2(c.x + 6.0, c.y)],
                stroke,
            );
        }
        Cap::Max => {
            if maximized {
                // restore glyph: a smaller square peeking out behind
                p.rect_stroke(
                    egui::Rect::from_min_size(pos2(c.x - 2.0, c.y - 6.0), vec2(9.0, 9.0)),
                    0.0,
                    stroke,
                    egui::StrokeKind::Inside,
                );
                p.rect_stroke(
                    egui::Rect::from_min_size(pos2(c.x - 6.0, c.y - 2.0), vec2(9.0, 9.0)),
                    0.0,
                    stroke,
                    egui::StrokeKind::Inside,
                );
            } else {
                p.rect_stroke(
                    egui::Rect::from_center_size(c, vec2(10.0, 10.0)),
                    0.0,
                    stroke,
                    egui::StrokeKind::Inside,
                );
            }
        }
        Cap::Close => {
            let d = 5.0;
            p.line_segment(
                [pos2(c.x - d, c.y - d), pos2(c.x + d, c.y + d)],
                stroke,
            );
            p.line_segment(
                [pos2(c.x - d, c.y + d), pos2(c.x + d, c.y - d)],
                stroke,
            );
        }
    }
    resp
}

/// Minimize / maximize / close for the frameless window. Call inside a
/// right-to-left layout so the buttons land at the far right, close
/// rightmost.
fn window_caption(ui: &mut egui::Ui, ctx: &egui::Context, dark: bool) {
    let maximized = ctx.input(|i| i.viewport().maximized).unwrap_or(false);
    if caption_button(ui, Cap::Close, dark, maximized).clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
    if caption_button(ui, Cap::Max, dark, maximized).clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }
    if caption_button(ui, Cap::Min, dark, maximized).clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    }
    ui.add_space(10.0);
}

/// Shared handling for the invisible "move window" drag regions: drag
/// starts a native move, double-click toggles maximize.
fn window_drag_response(resp: &egui::Response, ctx: &egui::Context) {
    if resp.drag_started() {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if resp.double_clicked() {
        let maximized = ctx.input(|i| i.viewport().maximized).unwrap_or(false);
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }
}

/// Thin invisible strips on the window edges that resize the undecorated
/// window — native drag-resize went away with the frame.
fn resize_edges(ctx: &egui::Context) {
    let s = ctx.screen_rect();
    let edge = 5.0_f32;
    let corner = 14.0_f32;
    let strips: [(egui::Rect, egui::ResizeDirection); 8] = [
        (
            egui::Rect::from_min_max(
                pos2(s.left() + corner, s.top()),
                pos2(s.right() - corner, s.top() + edge),
            ),
            egui::ResizeDirection::North,
        ),
        (
            egui::Rect::from_min_max(
                pos2(s.left() + corner, s.bottom() - edge),
                pos2(s.right() - corner, s.bottom()),
            ),
            egui::ResizeDirection::South,
        ),
        (
            egui::Rect::from_min_max(
                pos2(s.left(), s.top() + corner),
                pos2(s.left() + edge, s.bottom() - corner),
            ),
            egui::ResizeDirection::West,
        ),
        (
            egui::Rect::from_min_max(
                pos2(s.right() - edge, s.top() + corner),
                pos2(s.right(), s.bottom() - corner),
            ),
            egui::ResizeDirection::East,
        ),
        (
            egui::Rect::from_min_max(s.min, pos2(s.left() + corner, s.top() + corner)),
            egui::ResizeDirection::NorthWest,
        ),
        (
            egui::Rect::from_min_max(
                pos2(s.right() - corner, s.top()),
                pos2(s.right(), s.top() + corner),
            ),
            egui::ResizeDirection::NorthEast,
        ),
        (
            egui::Rect::from_min_max(
                pos2(s.left(), s.bottom() - corner),
                pos2(s.left() + corner, s.bottom()),
            ),
            egui::ResizeDirection::SouthWest,
        ),
        (
            egui::Rect::from_min_max(
                pos2(s.right() - corner, s.bottom() - corner),
                s.max,
            ),
            egui::ResizeDirection::SouthEast,
        ),
    ];
    for (i, (rect, dir)) in strips.into_iter().enumerate() {
        egui::Area::new(egui::Id::new(("niro_resize", i)))
            .order(egui::Order::Middle)
            .fixed_pos(rect.min)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(rect.size(), Sense::drag());
                if resp.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
                }
            });
    }
}

impl NiroApp {
    /// Slim top strip: wordmark, board name, document actions.
    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("chrome")
            .frame(
                egui::Frame::NONE
                    .fill(chrome(self.dark))
                    .inner_margin(egui::Margin::symmetric(12, 0)),
            )
            .show(ctx, |ui| {
                ui.set_min_height(42.0);
                // the whole strip is the titlebar: drag to move the window,
                // double-click to maximize/restore. Registered before the
                // content widgets so they stay on top and keep their clicks.
                let drag = ui.interact(
                    ui.max_rect(),
                    ui.id().with("chrome_drag"),
                    Sense::click_and_drag(),
                );
                window_drag_response(&drag, ctx);
                ui.horizontal_centered(|ui| {
                    ui.add_space(10.0);
                    if ui
                        .add(egui::Button::new(RichText::new("‹ Boards").color(txt(self.dark))))
                        .on_hover_text("Back to boards")
                        .clicked()
                    {
                        self.go_home();
                    }
                    ui.add_space(10.0);

                    // board name — one undo checkpoint per editing session
                    let mut name = self.ed.doc.board.name.clone();
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut name)
                            .desired_width(200.0)
                            .text_color(txt(self.dark))
                            .frame(false),
                    );
                    if resp.gained_focus() && !self.name_checkpointed {
                        self.ed.checkpoint();
                        self.name_checkpointed = true;
                    }
                    if resp.lost_focus() {
                        self.name_checkpointed = false;
                    }
                    if resp.changed() {
                        self.ed.doc.board.name = name;
                        self.ed.dirty = true;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        window_caption(ui, ctx, self.dark);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(egui_phosphor::regular::SLIDERS_HORIZONTAL)
                                        .size(15.0)
                                        .color(txt_dim(self.dark)),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Settings")
                            .clicked()
                        {
                            self.settings_open = true;
                        }
                        self.export_button(ui);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(egui_phosphor::regular::MAGNIFYING_GLASS)
                                        .size(15.0)
                                        .color(if self.ed.find_open {
                                            txt(self.dark)
                                        } else {
                                            txt_dim(self.dark)
                                        }),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Find & replace  (Ctrl+F)")
                            .clicked()
                        {
                            self.ed.find_open = !self.ed.find_open;
                        }
                        if ui.button(RichText::new("Save").color(txt(self.dark))).clicked() {
                            self.save_current();
                        }
                    });
                });
            });
    }

    /// Floating bottom dock: tools, undo/redo, zoom.
    fn dock(&mut self, ctx: &egui::Context) {
        let mut rect = None;
        egui::Area::new(egui::Id::new("dock"))
            // Middle, not Foreground: popups (color pickers, menus) live on
            // Foreground and must always paint above app chrome
            .order(egui::Order::Middle)
            .anchor(egui::Align2::CENTER_BOTTOM, vec2(0.0, -14.0))
            .show(ctx, |ui| {
                let resp = egui::Frame::NONE
                    .fill(chrome(self.dark))
                    .corner_radius(egui::CornerRadius::same(18))
                    .stroke(Stroke::new(1.0_f32, chrome_stroke(self.dark)))
                    .inner_margin(egui::Margin::symmetric(8, 6))
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 24,
                        spread: 0,
                        color: Color32::from_black_alpha(110),
                    })
                    .show(ui, |ui| self.dock_content(ui));
                rect = Some(resp.response.rect);
            });
        if let Some(r) = rect {
            self.ed.add_floating_rect(r);
        }
    }

    fn dock_content(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            self.tool_button(ui, Tool::Select);
            self.tool_button(ui, Tool::Hand);
            island_sep(ui, self.dark);
            self.tool_button(ui, Tool::Sticky);
            self.shapes_button(ui);
            self.tool_button(ui, Tool::Text);
            self.tool_button(ui, Tool::Connector);
            self.pen_button(ui);
            self.tool_button(ui, Tool::Frame);
            self.tool_button(ui, Tool::Comment);
            self.bpmn_button(ui);
            island_sep(ui, self.dark);
            self.history_button(ui, true);
            self.history_button(ui, false);
            island_sep(ui, self.dark);
            self.zoom_button(ui, "−", 1.0 / 1.2);
            self.zoom_label(ui);
            self.zoom_button(ui, "+", 1.2);
        });
    }

    /// Top-bar export menu: copy the board or selection to the clipboard
    /// as a PNG image, or save a PNG file (Miro "copy as image").
    fn export_button(&mut self, ui: &mut egui::Ui) {
        let resp = ui
            .add(
                egui::Button::new(RichText::new("Export").color(txt(self.dark)))
                    .min_size(vec2(0.0, 26.0)),
            )
            .on_hover_text("Export as PNG");
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_min_width(200.0);
            let has_sel = !self.ed.selection.is_empty();
            if ui
                .add_enabled(has_sel, egui::Button::new("Copy selection as PNG"))
                .clicked()
            {
                self.export_png(true, false);
                ui.close();
            }
            if ui.button("Copy board as PNG").clicked() {
                self.export_png(false, false);
                ui.close();
            }
            ui.separator();
            if ui.button("Save PNG…").clicked() {
                self.export_png(has_sel, true);
                ui.close();
            }
        });
    }

    /// Render the board (or current selection) to PNG, then either copy
    /// it to the system clipboard as an image or write it to the exports
    /// folder.
    fn export_png(&mut self, selection_only: bool, save: bool) {
        let ids = if selection_only {
            let ids = export::export_ids(&self.ed);
            if ids.is_empty() {
                self.ed.status = "Nothing selected to export".into();
                return;
            }
            Some(ids)
        } else {
            None
        };
        let board = self.ed.doc.board.clone();
        let Some((png, w, h, rgba)) = export::render_png(&board, ids.as_deref(), 2.0) else {
            self.ed.status = "Export failed".into();
            return;
        };
        if save {
            let dir = store::exports_dir();
            let stamp = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let safe: String = board
                .name
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let path = dir.join(format!("{}-{}.png", safe.trim(), stamp));
            match std::fs::write(&path, &png) {
                Ok(()) => {
                    self.ed.status = format!("Exported {} ({}×{})", path.display(), w, h);
                }
                Err(e) => self.ed.status = format!("Export failed: {e}"),
            }
            return;
        }
        // copy PNG pixels to the system clipboard as an image
        let ok = arboard::Clipboard::new()
            .and_then(|mut cb| {
                cb.set_image(arboard::ImageData {
                    width: w as usize,
                    height: h as usize,
                    bytes: std::borrow::Cow::Owned(rgba),
                })
            })
            .is_ok();
        self.ed.status = if ok {
            format!("Copied PNG to clipboard ({}×{})", w, h)
        } else {
            format!("Clipboard image copy failed — {}×{} PNG rendered", w, h)
        };
        let _ = png;
    }

    /// Find & replace bar (Ctrl+F), floating under the top strip.
    fn find_window(&mut self, ctx: &egui::Context) {
        if !self.ed.find_open {
            return;
        }
        let matches = self.ed.find_matches(&self.find_query);
        if self.find_index >= matches.len() && !matches.is_empty() {
            self.find_index = matches.len() - 1;
        }
        let mut close = false;
        let mut prev = false;
        let mut next = false;
        let mut replace = false;
        let mut replace_all = false;
        egui::Area::new(egui::Id::new("find_bar"))
            .order(egui::Order::Middle)
            .anchor(egui::Align2::CENTER_TOP, vec2(0.0, 50.0))
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(chrome(self.dark))
                    .corner_radius(egui::CornerRadius::same(12))
                    .stroke(Stroke::new(1.0_f32, chrome_stroke(self.dark)))
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 20,
                        spread: 0,
                        color: Color32::from_black_alpha(110),
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(egui_phosphor::regular::MAGNIFYING_GLASS)
                                    .size(14.0)
                                    .color(txt_dim(self.dark)),
                            );
                            let qresp = ui.add(
                                egui::TextEdit::singleline(&mut self.find_query)
                                    .id(egui::Id::new("find_q"))
                                    .desired_width(170.0)
                                    .hint_text("Find"),
                            );
                            let rresp = ui.add(
                                egui::TextEdit::singleline(&mut self.find_replace)
                                    .id(egui::Id::new("find_r"))
                                    .desired_width(140.0)
                                    .hint_text("Replace"),
                            );
                            let enter = qresp.has_focus()
                                || rresp.has_focus();
                            let _ = enter;
                            ui.label(
                                RichText::new(if matches.is_empty() {
                                    "0/0".to_string()
                                } else {
                                    format!("{}/{}", self.find_index + 1, matches.len())
                                })
                                .color(txt_dim(self.dark))
                                .small(),
                            );
                            if ui
                                .add_enabled(!matches.is_empty(), egui::Button::new("‹"))
                                .clicked()
                            {
                                prev = true;
                            }
                            if ui
                                .add_enabled(!matches.is_empty(), egui::Button::new("›"))
                                .clicked()
                            {
                                next = true;
                            }
                            if ui
                                .add_enabled(
                                    !matches.is_empty(),
                                    egui::Button::new("Replace"),
                                )
                                .clicked()
                            {
                                replace = true;
                            }
                            if ui
                                .add_enabled(
                                    !self.find_query.trim().is_empty(),
                                    egui::Button::new("All"),
                                )
                                .clicked()
                            {
                                replace_all = true;
                            }
                            if ui.button("✕").clicked() {
                                close = true;
                            }
                            let field_focused = qresp.has_focus() || rresp.has_focus();
                            if field_focused && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                                if ctx.input(|i| i.modifiers.shift) {
                                    prev = true;
                                } else {
                                    next = true;
                                }
                            }
                        });
                    });
            });
        if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.ed.find_open = false;
        }
        if prev || next {
            if !matches.is_empty() {
                let n = matches.len();
                self.find_index = if prev {
                    (self.find_index + n - 1) % n
                } else {
                    (self.find_index + 1) % n
                };
                let m = matches[self.find_index].clone();
                self.ed.reveal_item(&m.id);
            }
        }
        if replace {
            if let Some(m) = matches.get(self.find_index) {
                let m = m.clone();
                let rep = self.find_replace.clone();
                self.ed.replace_match(&m, &rep);
            }
        }
        if replace_all {
            let q = self.find_query.clone();
            let rep = self.find_replace.clone();
            let n = self.ed.replace_all(&q, &rep);
            self.ed.status = format!("Replaced {n} occurrence(s)");
        }
    }

    /// Floating inspector on the right when a selection exists.
    fn inspector(&mut self, ctx: &egui::Context) {
        if self.ed.selection.is_empty() {
            return;
        }
        let mut rect = None;
        egui::Area::new(egui::Id::new("inspector"))
            // Middle, not Foreground: the color pickers it hosts are
            // Foreground popups and would otherwise lose the z-order fight
            // to this area (egui moves clicked areas to the top of their
            // Order tier, hiding the picker behind the inspector)
            .order(egui::Order::Middle)
            .anchor(egui::Align2::RIGHT_CENTER, vec2(-16.0, 0.0))
            .show(ctx, |ui| {
                let resp = egui::Frame::NONE
                    .fill(chrome(self.dark))
                    .corner_radius(egui::CornerRadius::same(14))
                    .stroke(Stroke::new(1.0_f32, chrome_stroke(self.dark)))
                    .inner_margin(egui::Margin::symmetric(14, 12))
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 24,
                        spread: 0,
                        color: Color32::from_black_alpha(110),
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(250.0);
                        self.props_content(ui);
                    });
                rect = Some(resp.response.rect);
            });
        if let Some(r) = rect {
            self.ed.add_floating_rect(r);
        }
    }

    /// Miro-style bar that floats above the selection with actions for
    /// the selected items (group, collapse, duplicate, delete…).
    fn selection_toolbar(&mut self, ctx: &egui::Context) {
        if self.ed.selection.is_empty() || self.ed.edit.is_some() || self.ed.drag.is_some() {
            return;
        }
        let origin = self.ed.canvas_origin();
        let cam = self.ed.cam;
        // union of the selection's bounds in screen space
        let mut union: Option<egui::Rect> = None;
        for id in &self.ed.selection {
            let Some(item) = self.ed.doc.board.item(id) else {
                continue;
            };
            let r = match item {
                Item::Connector { .. } => {
                    let (a, b) = self.ed.doc.board.connector_endpoints(item);
                    match (a, b) {
                        (Some(a), Some(b)) => egui::Rect::from_min_max(
                            cam.to_screen(Point::new(a.x.min(b.x), a.y.min(b.y)), origin),
                            cam.to_screen(Point::new(a.x.max(b.x), a.y.max(b.y)), origin),
                        ),
                        _ => continue,
                    }
                }
                Item::PenStroke { points, .. } => {
                    if points.is_empty() {
                        continue;
                    }
                    let mut min = cam.to_screen(points[0], origin);
                    let mut max = min;
                    for p in &points[1..] {
                        let s = cam.to_screen(*p, origin);
                        min = pos2(min.x.min(s.x), min.y.min(s.y));
                        max = pos2(max.x.max(s.x), max.y.max(s.y));
                    }
                    egui::Rect::from_min_max(min, max)
                }
                _ => cam.to_screen_rect(item.display_rect(), origin),
            };
            union = Some(match union {
                Some(u) => u.union(r),
                None => r,
            });
        }
        let Some(u) = union else { return };

        // hover above the selection; flip below when there's no room
        let canvas_top = self.ed.canvas_rect().map(|r| r.top()).unwrap_or(0.0);
        let (pos, pivot) = if u.top() - 46.0 > canvas_top + 8.0 {
            (pos2(u.center().x, u.top() - 8.0), egui::Align2::CENTER_BOTTOM)
        } else {
            (pos2(u.center().x, u.bottom() + 8.0), egui::Align2::CENTER_TOP)
        };

        let groupable = self
            .ed
            .selection
            .iter()
            .filter(|id| {
                matches!(
                    self.ed.doc.board.item(id),
                    Some(i) if !matches!(i, Item::Connector { .. })
                )
            })
            .count()
            >= 2;
        let has_group = self
            .ed
            .selection
            .iter()
            .any(|id| matches!(self.ed.doc.board.item(id), Some(Item::Group { .. })));
        let all_collapsed = self.ed.selection.iter().all(|id| {
            matches!(
                self.ed.doc.board.item(id),
                Some(Item::Group {
                    collapsed: true,
                    ..
                })
            )
        });

        let mut rect = None;
        egui::Area::new(egui::Id::new("selection_toolbar"))
            .order(egui::Order::Middle)
            .pivot(pivot)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let resp = egui::Frame::NONE
                    .fill(chrome(self.dark))
                    .corner_radius(egui::CornerRadius::same(12))
                    .stroke(Stroke::new(1.0_f32, chrome_stroke(self.dark)))
                    .inner_margin(egui::Margin::symmetric(6, 5))
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 24,
                        spread: 0,
                        color: Color32::from_black_alpha(110),
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                            if groupable && self.sel_button(ui, "Group") {
                                self.ed.group_selection();
                            }
                            if has_group {
                                if self.sel_button(ui, "Ungroup") {
                                    self.ed.ungroup_selection();
                                }
                                if self.sel_button(
                                    ui,
                                    if all_collapsed { "Expand" } else { "Collapse" },
                                ) {
                                    self.ed.toggle_group_collapse();
                                }
                            }
                            island_sep(ui, self.dark);
                            if self.sel_button(ui, "Duplicate") {
                                self.ed.duplicate_selection();
                            }
                            if self.sel_button(ui, "Delete") {
                                self.ed.delete_selection();
                            }
                        });
                    });
                rect = Some(resp.response.rect);
            });
        if let Some(r) = rect {
            self.ed.add_floating_rect(r);
        }
    }

    /// Compact text button for the floating selection bar.
    fn sel_button(&mut self, ui: &mut egui::Ui, label: &str) -> bool {
        ui.add(
            egui::Button::new(
                RichText::new(label)
                    .size(12.5)
                    .color(txt_dim(self.dark)),
            )
            .min_size(vec2(0.0, 28.0)),
        )
        .clicked()
    }
}

// ---------------------------------------------------------------------------
// Dock widgets
// ---------------------------------------------------------------------------

fn island_button(ui: &mut egui::Ui, dark: bool, active: bool) -> (egui::Rect, egui::Response) {
    let (rect, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
    let p = ui.painter();
    let bg = island_bg(dark, active, resp.hovered() || resp.is_pointer_button_down_on());
    if bg != Color32::TRANSPARENT {
        p.rect_filled(rect, 9.0, bg);
    }
    (rect, resp)
}

fn island_sep(ui: &mut egui::Ui, dark: bool) {
    ui.add_space(3.0);
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, 20.0), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        Stroke::new(1.0_f32, chrome_stroke(dark)),
    );
    ui.add_space(3.0);
}

impl NiroApp {
    fn tool_button(&mut self, ui: &mut egui::Ui, tool: Tool) {
        let active = self.ed.tool == tool;
        let (rect, resp) = island_button(ui, self.dark, active);
        let color = if active {
            txt(self.dark)
        } else {
            txt_dim(self.dark)
        };
        tool_icon(ui.painter(), rect.shrink(7.0), tool, color);
        let clicked = resp.clicked();
        resp.on_hover_text(format!("{}  ({})", tool.label(), tool.key_char()));
        if clicked {
            self.ed.tool = tool;
        }
    }

    /// The four geometric shape tools collapsed into one dock button —
    /// Miro-style. Shows the active shape's icon (or a generic shapes
    /// glyph) and opens a flyout listing every shape on click.
    fn shapes_button(&mut self, ui: &mut egui::Ui) {
        use egui_phosphor::regular as ic;
        const SHAPES: [Tool; 4] = [Tool::Rect, Tool::Ellipse, Tool::Diamond, Tool::Triangle];
        let active = SHAPES.contains(&self.ed.tool);
        let (rect, resp) = ui.allocate_exact_size(vec2(48.0, 34.0), Sense::click());
        let p = ui.painter();
        let bg = island_bg(
            self.dark,
            active,
            resp.hovered() || resp.is_pointer_button_down_on(),
        );
        if bg != Color32::TRANSPARENT {
            p.rect_filled(rect, 9.0, bg);
        }
        let color = if active {
            txt(self.dark)
        } else {
            txt_dim(self.dark)
        };
        let icon_rect = egui::Rect::from_min_max(
            rect.min + vec2(8.0, 7.5),
            rect.min + vec2(28.0, 27.5),
        );
        if active {
            tool_icon(p, icon_rect, self.ed.tool, color);
        } else {
            glyph(p, icon_rect, ic::SHAPES, 19.0, color);
        }
        glyph(
            p,
            egui::Rect::from_min_max(rect.max - vec2(19.0, 27.0), rect.max - vec2(5.0, 7.0)),
            ic::CARET_DOWN,
            11.0,
            color,
        );
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_min_width(150.0);
            for t in SHAPES {
                if self.shape_menu_item(ui, t) {
                    self.ed.tool = t;
                    ui.close();
                }
            }
        });
        resp.on_hover_text("Shapes");
    }

    /// One row inside the shapes flyout: tool icon + label, accent bar
    /// on the currently active shape.
    fn shape_menu_item(&mut self, ui: &mut egui::Ui, tool: Tool) -> bool {
        let is_active = self.ed.tool == tool;
        let (rect, resp) = ui.allocate_exact_size(vec2(150.0, 28.0), Sense::click());
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(rect, 6.0, ui.visuals().widgets.hovered.bg_fill);
        }
        if is_active {
            p.rect_filled(
                egui::Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
                1.5,
                ACCENT,
            );
        }
        let color = if is_active {
            txt(self.dark)
        } else {
            txt_dim(self.dark)
        };
        tool_icon(
            p,
            egui::Rect::from_min_max(rect.min + vec2(9.0, 5.0), rect.min + vec2(24.0, 23.0)),
            tool,
            color,
        );
        p.text(
            rect.min + vec2(31.0, rect.height() / 2.0),
            egui::Align2::LEFT_CENTER,
            tool.label(),
            egui::FontId::proportional(12.5),
            color,
        );
        resp.clicked()
    }

    /// BPMN shapes collapsed into one dock button (Miro process-map
    /// symbols). The flyout picks which BPMN kind the tool draws; the
    /// chosen kind is remembered in `Editor::bpmn_kind`.
    fn bpmn_button(&mut self, ui: &mut egui::Ui) {
        use egui_phosphor::regular as ic;
        const BPMN: [ShapeKind; 7] = [
            ShapeKind::StartEvent,
            ShapeKind::EndEvent,
            ShapeKind::ExclusiveGateway,
            ShapeKind::ParallelGateway,
            ShapeKind::UserTask,
            ShapeKind::ServiceTask,
            ShapeKind::Circle,
        ];
        let active = self.ed.tool == Tool::Bpmn;
        let (rect, resp) = ui.allocate_exact_size(vec2(48.0, 34.0), Sense::click());
        let p = ui.painter();
        let bg = island_bg(
            self.dark,
            active,
            resp.hovered() || resp.is_pointer_button_down_on(),
        );
        if bg != Color32::TRANSPARENT {
            p.rect_filled(rect, 9.0, bg);
        }
        let color = if active {
            txt(self.dark)
        } else {
            txt_dim(self.dark)
        };
        glyph(
            p,
            egui::Rect::from_min_max(rect.min + vec2(8.0, 7.5), rect.min + vec2(28.0, 27.5)),
            ic::FLOW_ARROW,
            19.0,
            color,
        );
        glyph(
            p,
            egui::Rect::from_min_max(rect.max - vec2(19.0, 27.0), rect.max - vec2(5.0, 7.0)),
            ic::CARET_DOWN,
            11.0,
            color,
        );
        let current = self.ed.bpmn_kind;
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_min_width(170.0);
            for k in BPMN {
                let is_active = current == k;
                if ui
                    .selectable_label(is_active, k.label())
                    .on_hover_text(if is_active {
                        "Current BPMN shape"
                    } else {
                        ""
                    })
                    .clicked()
                {
                    self.ed.bpmn_kind = k;
                    self.ed.tool = Tool::Bpmn;
                    ui.close();
                }
            }
        });
        resp.on_hover_text(format!(
            "BPMN shapes  ({}) — {}",
            Tool::Bpmn.key_char(),
            current.label()
        ));
    }

    /// Pen tool: clicking the nib activates it; the caret opens a style
    /// flyout (Miro pen) with color swatches and thickness presets. The
    /// chosen style applies to every stroke until changed.
    fn pen_button(&mut self, ui: &mut egui::Ui) {
        let active = self.ed.tool == Tool::Pen;
        let color = if active {
            txt(self.dark)
        } else {
            txt_dim(self.dark)
        };
        let (brect, bresp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
        let (crect, cresp) = ui.allocate_exact_size(vec2(14.0, 34.0), Sense::click());
        let p = ui.painter();
        for (rect, resp) in [(brect, &bresp), (crect, &cresp)] {
            let bg = island_bg(
                self.dark,
                active,
                resp.hovered() || resp.is_pointer_button_down_on(),
            );
            if bg != Color32::TRANSPARENT {
                p.rect_filled(rect, 9.0, bg);
            }
        }
        tool_icon(
            p,
            egui::Rect::from_min_max(brect.min + vec2(7.5, 7.5), brect.min + vec2(26.5, 26.5)),
            Tool::Pen,
            color,
        );
        glyph(
            p,
            egui::Rect::from_min_max(crect.max - vec2(12.0, 26.0), crect.max - vec2(4.0, 8.0)),
            egui_phosphor::regular::CARET_DOWN,
            10.0,
            color,
        );
        let bresp = bresp.on_hover_text("Brush  (B)");
        let cresp = cresp.on_hover_text("Brush style");
        if bresp.clicked() {
            self.ed.tool = Tool::Pen;
        }
        egui::Popup::menu(&cresp).show(|ui| {
            ui.set_min_width(190.0);
            ui.label(RichText::new("Color").weak().small());
            let pen_color = self.ed.pen_color.clone();
            ui.horizontal_wrapped(|ui| {
                for c in PEN_COLORS {
                    let resp = ui.add(
                        egui::Button::new("")
                            .fill(hex_to_color32(c))
                            .stroke(Stroke::new(1.0_f32, chrome_stroke(self.dark)))
                            .min_size(vec2(20.0, 20.0)),
                    );
                    if pen_color == c {
                        ui.painter().rect_stroke(
                            resp.rect.expand(2.0),
                            egui::CornerRadius::same(6),
                            Stroke::new(2.0_f32, txt(self.dark)),
                            egui::StrokeKind::Outside,
                        );
                    }
                    if resp.clicked() {
                        self.ed.pen_color = c.into();
                    }
                }
            });
            let mut col = hex_to_color32(&self.ed.pen_color);
            if ui
                .color_edit_button_srgba(&mut col)
                .on_hover_text("Custom color")
                .changed()
            {
                self.ed.pen_color = color32_to_hex(col);
            }
            ui.add_space(4.0);
            ui.label(RichText::new("Size").weak().small());
            let pen_width = self.ed.pen_width;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                for w in PEN_WIDTHS {
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(52.0, 26.0), Sense::click());
                    let active_w = (pen_width - w).abs() < 0.01;
                    let bg = island_bg(
                        self.dark,
                        active_w,
                        resp.hovered() || resp.is_pointer_button_down_on(),
                    );
                    if bg != Color32::TRANSPARENT {
                        ui.painter().rect_filled(rect, 7.0, bg);
                    }
                    let lw = (w * 2.0).min(10.0) as f32;
                    ui.painter().line_segment(
                        [
                            pos2(rect.left() + 8.0, rect.center().y),
                            pos2(rect.right() - 8.0, rect.center().y),
                        ],
                        Stroke::new(lw, txt_dim(self.dark)),
                    );
                    if resp.clicked() {
                        self.ed.pen_width = w;
                    }
                }
            });
        });
    }

    fn history_button(&mut self, ui: &mut egui::Ui, undo: bool) {
        let can = if undo {
            self.ed.doc.history.can_undo()
        } else {
            self.ed.doc.history.can_redo()
        };
        let (rect, resp) = island_button(ui, self.dark, false);
        let color = if can {
            txt_dim(self.dark)
        } else if self.dark {
            Color32::from_white_alpha(60)
        } else {
            Color32::from_black_alpha(70)
        };
        history_icon(ui.painter(), rect.shrink(8.0), undo, color);
        let clicked = resp.clicked() && can;
        resp.on_hover_text(if undo {
            "Undo  (Ctrl+Z)"
        } else {
            "Redo  (Ctrl+Y)"
        });
        if clicked {
            if undo {
                self.ed.undo();
            } else {
                self.ed.redo();
            }
        }
    }

    fn zoom_button(&mut self, ui: &mut egui::Ui, label: &str, factor: f64) {
        let (rect, resp) = island_button(ui, self.dark, false);
        let icon = if label == "−" {
            egui_phosphor::regular::MAGNIFYING_GLASS_MINUS
        } else {
            egui_phosphor::regular::MAGNIFYING_GLASS_PLUS
        };
        glyph(ui.painter(), rect.shrink(8.0), icon, 17.0, txt_dim(self.dark));
        let clicked = resp.clicked();
        resp.on_hover_text("Zoom");
        if clicked {
            zoom_toolbar(&mut self.ed, factor);
        }
    }

    fn zoom_label(&mut self, ui: &mut egui::Ui) {
        let (rect, resp) = ui.allocate_exact_size(vec2(46.0, 34.0), Sense::click());
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            self.ed.zoom_pct(),
            egui::FontId::proportional(11.5),
            txt_dim(self.dark),
        );
        if resp.hovered() {
            let bg = if self.dark {
                Color32::from_white_alpha(20)
            } else {
                Color32::from_black_alpha(14)
            };
            ui.painter().rect_filled(rect, 8.0, bg);
        }
        let clicked = resp.clicked();
        resp.on_hover_text("Reset zoom to 100%");
        if clicked {
            let z = self.ed.cam.zoom;
            if z > 0.0 {
                zoom_toolbar(&mut self.ed, 1.0 / z);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Icons
// ---------------------------------------------------------------------------

/// Draw a Phosphor icon glyph centered in `r`.
fn glyph(p: &egui::Painter, r: egui::Rect, icon: &str, size: f32, c: Color32) {
    p.text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::proportional(size),
        c,
    );
}

fn tool_icon(p: &egui::Painter, r: egui::Rect, tool: Tool, c: Color32) {
    use egui_phosphor::regular as ic;
    let icon = match tool {
        Tool::Select => ic::CURSOR,
        Tool::Hand => ic::HAND,
        Tool::Sticky => ic::STICKER,
        Tool::Rect => ic::SQUARE,
        Tool::Ellipse => ic::CIRCLE,
        Tool::Diamond => ic::DIAMOND,
        Tool::Triangle => ic::TRIANGLE,
        Tool::Text => ic::TEXT_AA,
        Tool::Connector => ic::BEZIER_CURVE,
        Tool::Pen => ic::PAINT_BRUSH,
        Tool::Frame => ic::FRAME_CORNERS,
        Tool::Comment => ic::CHAT_CIRCLE,
        Tool::Bpmn => ic::FLOW_ARROW,
    };
    glyph(p, r, icon, 19.0, c);
}

fn history_icon(p: &egui::Painter, r: egui::Rect, undo: bool, c: Color32) {
    use egui_phosphor::regular as ic;
    glyph(
        p,
        r,
        if undo {
            ic::ARROW_U_UP_LEFT
        } else {
            ic::ARROW_U_UP_RIGHT
        },
        19.0,
        c,
    );
}

// ---------------------------------------------------------------------------
// Inspector content (selection properties)
// ---------------------------------------------------------------------------

impl NiroApp {
    fn props_content(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Properties").strong().color(txt(self.dark)));
        ui.separator();

        if self.ed.selection.len() > 1 {
            ui.label(
                RichText::new(format!("{} items selected", self.ed.selection.len()))
                    .color(txt_dim(self.dark)),
            );
            ui.add_space(6.0);
            ui.label(RichText::new("Align").color(txt_dim(self.dark)));
            ui.horizontal(|ui| {
                for (label, mode) in [
                    ("Left", Align::Left),
                    ("Center", Align::HCenter),
                    ("Right", Align::Right),
                ] {
                    if ui.button(label).clicked() {
                        self.ed.align_selection(mode);
                    }
                }
            });
            ui.horizontal(|ui| {
                for (label, mode) in [
                    ("Top", Align::Top),
                    ("Middle", Align::VCenter),
                    ("Bottom", Align::Bottom),
                ] {
                    if ui.button(label).clicked() {
                        self.ed.align_selection(mode);
                    }
                }
            });
            ui.add_space(6.0);
            let has_group = self
                .ed
                .selection
                .iter()
                .any(|id| matches!(self.ed.doc.board.item(id), Some(Item::Group { .. })));
            let all_collapsed = self.ed.selection.iter().all(|id| {
                matches!(
                    self.ed.doc.board.item(id),
                    Some(Item::Group {
                        collapsed: true,
                        ..
                    })
                )
            });
            ui.horizontal(|ui| {
                if ui.button("Group").clicked() {
                    self.ed.group_selection();
                }
                if has_group {
                    if ui.button("Ungroup").clicked() {
                        self.ed.ungroup_selection();
                    }
                    if ui
                        .button(if all_collapsed {
                            "Expand"
                        } else {
                            "Collapse"
                        })
                        .clicked()
                    {
                        self.ed.toggle_group_collapse();
                    }
                }
            });
        } else {
            let Some(id) = self.ed.selection.first().cloned() else {
                return;
            };
            let Some(item) = self.ed.doc.board.item(&id).cloned() else {
                self.ed.selection.clear();
                return;
            };
            match &item {
                Item::Sticky {
                    color,
                    custom_color,
                    line_spacing,
                    ..
                } => {
                    ui.label(RichText::new("Sticky color").color(txt_dim(self.dark)));
                    ui.horizontal(|ui| {
                        for c in StickyColor::ALL {
                            let resp = ui.add(
                                egui::Button::new("")
                                    .fill(hex_to_color32(c.hex()))
                                    .stroke(Stroke::new(1.5_f32, hex_to_color32(c.border_hex())))
                                    .min_size(vec2(26.0, 26.0)),
                            );
                            let is_custom = custom_color.is_some();
                            if !is_custom && *color == c {
                                ui.painter().rect_stroke(
                                    resp.rect.expand(2.0),
                                    egui::CornerRadius::same(6),
                                    Stroke::new(2.0_f32, txt(self.dark)),
                                    egui::StrokeKind::Outside,
                                );
                            }
                            if resp.clicked() {
                                prop_touch(&mut self.ed, &mut self.props_dirty);
                                if let Some(Item::Sticky {
                                    color: slot,
                                    custom_color: cc,
                                    ..
                                }) = self.ed.doc.board.item_mut(&id)
                                {
                                    *slot = c;
                                    *cc = None;
                                }
                            }
                        }
                        // custom hex color swatch (Miro sticky custom colors)
                        let mut cc = custom_color
                            .as_deref()
                            .map(hex_to_color32)
                            .unwrap_or_else(|| hex_to_color32("#64748b"));
                        let cresp = ui.color_edit_button_srgba(&mut cc);
                        if custom_color.is_some() {
                            ui.painter().rect_stroke(
                                cresp.rect.expand(2.0),
                                egui::CornerRadius::same(6),
                                Stroke::new(2.0_f32, txt(self.dark)),
                                egui::StrokeKind::Outside,
                            );
                        }
                        if cresp.changed() {
                            prop_touch(&mut self.ed, &mut self.props_dirty);
                            let hex = color32_to_hex(cc);
                            if let Some(Item::Sticky { custom_color: slot, .. }) =
                                self.ed.doc.board.item_mut(&id)
                            {
                                *slot = Some(hex);
                            }
                        }
                    });
                    if custom_color.is_some() && ui.button("Use preset color").clicked() {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        if let Some(Item::Sticky { custom_color: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = None;
                        }
                    }
                    let mut ls = *line_spacing;
                    if ui
                        .add(egui::Slider::new(&mut ls, 0.8..=2.0).text("Line spacing"))
                        .changed()
                    {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        if let Some(Item::Sticky {
                            line_spacing: slot, ..
                        }) = self.ed.doc.board.item_mut(&id)
                        {
                            *slot = ls;
                        }
                    }
                    if ui.button("Edit text…").clicked() {
                        self.ed.open_edit(id.clone(), EditKind::Sticky);
                    }
                }
                Item::Shape {
                    kind,
                    fill,
                    stroke,
                    stroke_width,
                    ..
                } => {
                    ui.label(RichText::new(format!("Shape: {:?}", kind)).color(txt_dim(self.dark)));
                    let mut has_fill = fill.is_some();
                    if ui.checkbox(&mut has_fill, "Filled").changed() {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        if let Some(Item::Shape { fill: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = if has_fill {
                                Some("#ffffff".into())
                            } else {
                                None
                            };
                        }
                    }
                    if has_fill {
                        let mut col = hex_to_color32(fill.as_deref().unwrap_or("#ffffff"));
                        if ui.color_edit_button_srgba(&mut col).changed() {
                            prop_touch(&mut self.ed, &mut self.props_dirty);
                            let hex = color32_to_hex(col);
                            if let Some(Item::Shape { fill: slot, .. }) =
                                self.ed.doc.board.item_mut(&id)
                            {
                                *slot = Some(hex);
                            }
                        }
                    }
                    let mut scol = hex_to_color32(stroke);
                    if ui
                        .horizontal(|ui| {
                            ui.label("Stroke");
                            ui.color_edit_button_srgba(&mut scol)
                        })
                        .inner
                        .changed()
                    {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        let hex = color32_to_hex(scol);
                        if let Some(Item::Shape { stroke: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = hex;
                        }
                    }
                    let mut sw = *stroke_width;
                    if ui
                        .add(egui::Slider::new(&mut sw, 0.5..=12.0).text("Width"))
                        .changed()
                    {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        if let Some(Item::Shape {
                            stroke_width: slot, ..
                        }) = self.ed.doc.board.item_mut(&id)
                        {
                            *slot = sw;
                        }
                    }
                    if ui.button("Edit text…").clicked() {
                        self.ed.open_edit(id.clone(), EditKind::ShapeText);
                    }
                }
                Item::Text {
                    font_size, color, font_family, ..
                } => {
                    let mut fs = *font_size;
                    if ui
                        .add(egui::Slider::new(&mut fs, 8.0..=200.0).text("Size"))
                        .changed()
                    {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        if let Some(Item::Text {
                            font_size: slot, ..
                        }) = self.ed.doc.board.item_mut(&id)
                        {
                            *slot = fs;
                        }
                        input::refit_text_height(ui, &mut self.ed, &id);
                    }
                    let mut col = hex_to_color32(color);
                    if ui
                        .horizontal(|ui| {
                            ui.label("Color");
                            ui.color_edit_button_srgba(&mut col)
                        })
                        .inner
                        .changed()
                    {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        let hex = color32_to_hex(col);
                        if let Some(Item::Text { color: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = hex;
                        }
                    }
                    let mut ff = font_family.clone();
                    let is_handwriting = ff == "handwriting";
                    let fonts = ["Handwriting", "Default"];
                    if egui::ComboBox::from_id_salt("font_family")
                        .width(140.0)
                        .selected_text(if is_handwriting { "Handwriting" } else { "Default" })
                        .show_ui(ui, |ui| {
                            for f in fonts {
                                let is_selected = if f == "Handwriting" {
                                    is_handwriting
                                } else {
                                    !is_handwriting
                                };
                                if ui.selectable_label(is_selected, f).clicked() {
                                    ff = if f == "Handwriting" {
                                        "handwriting".into()
                                    } else {
                                        String::new()
                                    };
                                }
                            }
                        })
                        .response
                        .changed()
                    {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        if let Some(Item::Text { font_family: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = ff;
                        }
                    }
                    if ui.button("Edit text…").clicked() {
                        self.ed.open_edit(id.clone(), EditKind::Text);
                    }
                }
                Item::Connector {
                    stroke,
                    stroke_width,
                    arrow_start,
                    arrow_end,
                    ..
                } => {
                    // direction is shown by the midpoint arrow; either legacy
                    // flag counts as "on"
                    let mut dir = *arrow_end || *arrow_start;
                    if ui.checkbox(&mut dir, "Direction arrow").changed() {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        if let Some(Item::Connector {
                            arrow_start: s,
                            arrow_end: e,
                            ..
                        }) = self.ed.doc.board.item_mut(&id)
                        {
                            *s = false;
                            *e = dir;
                        }
                    }
                    let mut scol = hex_to_color32(stroke);
                    if ui
                        .horizontal(|ui| {
                            ui.label("Stroke");
                            ui.color_edit_button_srgba(&mut scol)
                        })
                        .inner
                        .changed()
                    {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        let hex = color32_to_hex(scol);
                        if let Some(Item::Connector { stroke: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = hex;
                        }
                    }
                    let mut sw = *stroke_width;
                    if ui
                        .add(egui::Slider::new(&mut sw, 0.5..=12.0).text("Width"))
                        .changed()
                    {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        if let Some(Item::Connector {
                            stroke_width: slot, ..
                        }) = self.ed.doc.board.item_mut(&id)
                        {
                            *slot = sw;
                        }
                    }
                }
                Item::PenStroke { color, width, .. } => {
                    let mut col = hex_to_color32(color);
                    if ui
                        .horizontal(|ui| {
                            ui.label("Color");
                            ui.color_edit_button_srgba(&mut col)
                        })
                        .inner
                        .changed()
                    {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        let hex = color32_to_hex(col);
                        if let Some(Item::PenStroke { color: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = hex;
                        }
                    }
                    let mut w = *width;
                    if ui
                        .add(egui::Slider::new(&mut w, 0.5..=40.0).text("Width"))
                        .changed()
                    {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        if let Some(Item::PenStroke { width: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = w;
                        }
                    }
                }
                Item::Media { name, mime, .. } => {
                    ui.label(RichText::new("Media").color(txt_dim(self.dark)));
                    ui.label(RichText::new(name).weak().small());
                    ui.label(RichText::new(mime).weak().small());
                }
                Item::Link { url, label, .. } => {
                    ui.label(RichText::new("Link").color(txt_dim(self.dark)));
                    ui.label(RichText::new(label).weak().small());
                    ui.label(RichText::new(url).weak().small());
                    if ui.button("Open link").clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url.clone()));
                    }
                }
                Item::Comment {
                    author,
                    messages,
                    resolved,
                    ..
                } => {
                    ui.label(RichText::new("Comment").color(txt_dim(self.dark)));
                    ui.label(
                        RichText::new(format!("by {author}")).weak().small(),
                    );
                    // thread, oldest first — each message its own line
                    for m in messages.iter().rev().take(6) {
                        ui.label(
                            RichText::new(format!("{}: {}", m.author, m.text))
                                .small()
                                .color(txt(self.dark)),
                        );
                    }
                    if messages.len() > 6 {
                        ui.label(
                            RichText::new(format!("… {} older", messages.len() - 6))
                                .weak()
                                .small(),
                        );
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Reply").color(txt_dim(self.dark)));
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.comment_draft)
                                .desired_width(160.0)
                                .hint_text("Write a reply…"),
                        );
                        let submit = ui.button("Post").clicked()
                            || (resp.has_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                        if submit && !self.comment_draft.trim().is_empty() {
                            let text = self.comment_draft.trim().to_string();
                            self.comment_draft.clear();
                            prop_touch(&mut self.ed, &mut self.props_dirty);
                            if let Some(Item::Comment { messages: slot, .. }) =
                                self.ed.doc.board.item_mut(&id)
                            {
                                slot.push(CommentMessage {
                                    author: self.user_name.clone(),
                                    text,
                                    time: state::now_unix(),
                                });
                            }
                        }
                        if ui
                            .button(if *resolved { "Reopen" } else { "Resolve" })
                            .clicked()
                        {
                            prop_touch(&mut self.ed, &mut self.props_dirty);
                            if let Some(Item::Comment { resolved: slot, .. }) =
                                self.ed.doc.board.item_mut(&id)
                            {
                                *slot = !*resolved;
                            }
                        }
                    });
                    if *resolved {
                        ui.label(RichText::new("Resolved").weak().small());
                    }
                }
                Item::Group {
                    name,
                    collapsed,
                    ..
                } => {
                    ui.label(RichText::new("Group").color(txt_dim(self.dark)));
                    let mut n = name.clone();
                    if ui.text_edit_singleline(&mut n).changed() {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        if let Some(Item::Group { name: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = n.clone();
                        }
                    }
                    let count = self.ed.doc.board.group_members(&id).len();
                    ui.label(
                        RichText::new(format!("{count} items"))
                            .color(txt_dim(self.dark))
                            .small(),
                    );
                    ui.horizontal(|ui| {
                        if ui
                            .button(if *collapsed { "Expand" } else { "Collapse" })
                            .clicked()
                        {
                            self.ed.toggle_group_collapse();
                        }
                        if ui.button("Ungroup").clicked() {
                            self.ed.ungroup_selection();
                        }
                    });
                }
                Item::Frame {
                    name,
                    color,
                    ratio,
                    ..
                } => {
                    ui.label(RichText::new("Frame").color(txt_dim(self.dark)));
                    let mut n = name.clone();
                    if ui.text_edit_singleline(&mut n).changed() {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        if let Some(Item::Frame { name: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = n.clone();
                        }
                    }
                    ui.label(RichText::new("Color").color(txt_dim(self.dark)));
                    ui.horizontal_wrapped(|ui| {
                        for c in FRAME_COLORS {
                            let resp = ui.add(
                                egui::Button::new("")
                                    .fill(hex_to_color32(c))
                                    .stroke(Stroke::new(1.0_f32, chrome_stroke(self.dark)))
                                    .min_size(vec2(22.0, 22.0)),
                            );
                            if *color == c {
                                ui.painter().rect_stroke(
                                    resp.rect.expand(2.0),
                                    egui::CornerRadius::same(6),
                                    Stroke::new(2.0_f32, txt(self.dark)),
                                    egui::StrokeKind::Outside,
                                );
                            }
                            if resp.clicked() {
                                prop_touch(&mut self.ed, &mut self.props_dirty);
                                if let Some(Item::Frame { color: slot, .. }) =
                                    self.ed.doc.board.item_mut(&id)
                                {
                                    *slot = c.into();
                                }
                            }
                        }
                    });
                    let mut col = hex_to_color32(color);
                    if ui
                        .horizontal(|ui| {
                            ui.label("Custom");
                            ui.color_edit_button_srgba(&mut col)
                        })
                        .inner
                        .changed()
                    {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        let hex = color32_to_hex(col);
                        if let Some(Item::Frame { color: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = hex;
                        }
                    }
                    ui.label(RichText::new("Ratio").color(txt_dim(self.dark)));
                    ui.horizontal_wrapped(|ui| {
                        for (label, val) in [
                            ("Custom", None),
                            ("16:9", Some(16.0 / 9.0)),
                            ("4:3", Some(4.0 / 3.0)),
                            ("1:1", Some(1.0)),
                            ("9:16", Some(9.0 / 16.0)),
                            ("A4", Some(std::f64::consts::FRAC_1_SQRT_2)),
                        ] {
                            let active = match (*ratio, val) {
                                (Some(a), Some(b)) => (a - b).abs() < 0.001,
                                (None, None) => true,
                                _ => false,
                            };
                            if ui.selectable_label(active, label).clicked() {
                                prop_touch(&mut self.ed, &mut self.props_dirty);
                                if let Some(Item::Frame { rect: fr, ratio: slot, .. }) =
                                    self.ed.doc.board.item_mut(&id)
                                {
                                    *slot = val;
                                    // adopting a ratio re-fits the height
                                    // around the frame's center
                                    if let Some(rv) = val {
                                        let h = fr.w / rv;
                                        fr.y += (fr.h - h) / 2.0;
                                        fr.h = h;
                                    }
                                }
                            }
                        }
                    });
                    if ui.button("Select contents").clicked() {
                        self.ed.select_frame_contents();
                    }
                }
            }
        }

        ui.add_space(8.0);
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Duplicate").clicked() {
                self.ed.duplicate_selection();
            }
            if ui.button("Delete").clicked() {
                self.ed.delete_selection();
            }
        });
        ui.horizontal(|ui| {
            if ui.button("To Front").clicked() {
                self.ed.bring_to_front();
            }
            if ui.button("Fwd").clicked() {
                self.ed.z_step(true);
            }
            if ui.button("Back").clicked() {
                self.ed.z_step(false);
            }
            if ui.button("To Back").clicked() {
                self.ed.send_to_back();
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Overlay editor, helpers, main
// ---------------------------------------------------------------------------

/// "just now" / "5m ago" / "3h ago" / "2d ago" for board cards.
fn time_ago(t: SystemTime) -> String {
    let Ok(d) = SystemTime::now().duration_since(t) else {
        return "just now".into();
    };
    let s = d.as_secs();
    if s < 60 {
        "just now".into()
    } else if s < 3600 {
        format!("{}m ago", s / 60)
    } else if s < 86400 {
        format!("{}h ago", s / 3600)
    } else {
        format!("{}d ago", s / 86400)
    }
}

fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Reduce a board to simple draw primitives for the home-screen thumbnail.
fn prims_for_board(b: &Board) -> Vec<Prim> {
    let mut out = Vec::new();
    for it in &b.items {
        match it {
            Item::Sticky {
                rect,
                color,
                custom_color,
                ..
            } => out.push(Prim::Filled {
                r: *rect,
                color: custom_color
                    .as_deref()
                    .map(hex_to_color32)
                    .unwrap_or_else(|| hex_to_color32(color.hex())),
            }),
            Item::Shape {
                rect,
                fill,
                stroke,
                stroke_width,
                ..
            } => {
                if let Some(f) = fill {
                    out.push(Prim::Filled {
                        r: *rect,
                        color: hex_to_color32(f),
                    });
                } else {
                    out.push(Prim::Stroked {
                        r: *rect,
                        color: hex_to_color32(stroke),
                        w: *stroke_width,
                    });
                }
            }
            Item::Text { rect, color, .. } => out.push(Prim::Filled {
                r: *rect,
                color: alpha(hex_to_color32(color), 220),
            }),
            Item::Frame { rect, color, .. } => {
                let c = hex_to_color32(color);
                out.push(Prim::Filled {
                    r: *rect,
                    color: alpha(c, 40),
                });
                out.push(Prim::Stroked {
                    r: *rect,
                    color: alpha(c, 170),
                    w: 1.5,
                });
            }
            Item::Group {
                rect, collapsed, ..
            } => {
                if *collapsed {
                    out.push(Prim::Stroked {
                        r: *rect,
                        color: Color32::from_black_alpha(120),
                        w: 1.5,
                    });
                }
            }
            Item::Media { rect, .. } | Item::Link { rect, .. } => {
                out.push(Prim::Filled {
                    r: *rect,
                    color: Color32::from_black_alpha(30),
                });
                out.push(Prim::Stroked {
                    r: *rect,
                    color: Color32::from_black_alpha(140),
                    w: 1.0,
                });
            }
            Item::Comment { rect, .. } => {
                // pin dot + a soft halo so comments show on thumbnails
                out.push(Prim::Filled {
                    r: *rect,
                    color: Color32::from_rgb(37, 99, 235),
                });
            }
            Item::PenStroke {
                points, color, width, ..
            } => {
                if points.len() >= 2 {
                    out.push(Prim::Path {
                        pts: points.clone(),
                        color: hex_to_color32(color),
                        w: *width,
                    });
                }
            }
            Item::Connector {
                stroke,
                stroke_width,
                ..
            } => {
                let (a, c) = b.connector_endpoints(it);
                if let (Some(a), Some(c)) = (a, c) {
                    out.push(Prim::Path {
                        pts: vec![a, c],
                        color: hex_to_color32(stroke),
                        w: *stroke_width,
                    });
                }
            }
        }
    }
    out
}

fn hex_to_color32(hex: &str) -> Color32 {
    // Color32::from_hex requires the '#' prefix — stripping it made every
    // parse fail and silently return WHITE
    Color32::from_hex(hex).unwrap_or(Color32::WHITE)
}

fn color32_to_hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// Checkpoint once per property-editing session (scoped by selection change).
fn prop_touch(ed: &mut Editor, dirty_flag: &mut bool) {
    if !*dirty_flag {
        ed.checkpoint();
        *dirty_flag = true;
    }
    ed.dirty = true;
}

fn zoom_toolbar(ed: &mut Editor, factor: f64) {
    if let Some(r) = ed.canvas_rect() {
        let c = r.center();
        let o = r.min;
        ed.cam.zoom_at(c, o, factor);
    }
}

/// Inline text editor drawn over the item being edited.
/// Text items auto-size: the editor (and the item on commit) fits the content.
fn edit_overlay(ui: &mut egui::Ui, ed: &mut Editor) {
    let Some(t) = ed.edit.clone() else { return };
    let Some(item) = ed.doc.board.item(&t.id).cloned() else {
        ed.edit = None;
        return;
    };
    let canvas = ed.canvas_rect().unwrap_or(ui.max_rect());
    let world_rect = item.rect();

    let (base_fs, multiline, font_family) = match t.kind {
        EditKind::Sticky => (sticky_font_size(world_rect.h), true, None),
        EditKind::Text => {
            let (fs, ff) = match &item {
                Item::Text { font_size, font_family, .. } => (*font_size, Some(font_family.clone())),
                _ => (28.0, Some("handwriting".into())),
            };
            (fs, true, ff)
        }
        EditKind::FrameName => (18.0, false, None),
        EditKind::ShapeText => (18.0, true, None),
        EditKind::Comment => (14.0, false, None),
    };
    let font = if font_family.as_deref() == Some("handwriting") {
        egui::FontId::new((base_fs * ed.cam.zoom) as f32, egui::FontFamily::Name("handwriting".into()))
    } else {
        egui::FontId::proportional((base_fs * ed.cam.zoom) as f32)
    };

    // For text items, measure the content and size the editor to it. The
    // same rect is applied to the item when the edit commits.
    let mut fit_world: Option<niro_core::Rect> = None;
    let sr = match t.kind {
        EditKind::Text => {
            let galley =
                ui.painter()
                    .layout_no_wrap(ed.edit_text.clone(), font.clone(), Color32::WHITE);
            let z = ed.cam.zoom.max(0.01);
            let pad_x = base_fs * 0.30;
            let pad_y = base_fs * 0.14;
            let w = (galley.size().x as f64 / z).max(base_fs as f64 * 3.0) + pad_x as f64 * 2.0;
            let h = (galley.size().y as f64 / z).max(base_fs as f64 * 1.3) + pad_y as f64 * 2.0;
            let wr = niro_core::Rect::new(world_rect.x, world_rect.y, w, h);
            fit_world = Some(wr);
            ed.cam.to_screen_rect(wr, canvas.min).expand(2.0)
        }
        EditKind::Sticky => {
            // hug the wrapped text block, centered in the note like the
            // committed rendering
            let sticky_sr = ed.cam.to_screen_rect(world_rect, canvas.min);
            let pad = 14.0 * ed.cam.zoom as f32;
            let inner_w = (sticky_sr.width() - 2.0 * pad).max(1.0);
            let galley =
                ui.painter()
                    .layout(ed.edit_text.clone(), font.clone(), Color32::WHITE, inner_w);
            let gs = galley.size();
            let w = (gs.x + 12.0).min(inner_w).max(base_fs as f32 * 2.0);
            let h = (gs.y + 8.0).max(base_fs as f32 * 1.4);
            let x = (sticky_sr.center().x - w / 2.0).clamp(
                sticky_sr.left() + 8.0,
                (sticky_sr.right() - 8.0 - w).max(sticky_sr.left() + 8.0),
            );
            let y = (sticky_sr.center().y - h / 2.0).clamp(
                sticky_sr.top() + 8.0,
                (sticky_sr.bottom() - 8.0 - h).max(sticky_sr.top() + 8.0),
            );
            egui::Rect::from_min_size(pos2(x, y), vec2(w, h))
        }
        EditKind::FrameName => {
            // hug the title label at the frame's top-left, matching where
            // draw_frame paints it — not the whole frame rect
            let sr = ed.cam.to_screen_rect(world_rect, canvas.min);
            let galley =
                ui.painter()
                    .layout_no_wrap(ed.edit_text.clone(), font.clone(), Color32::WHITE);
            let w = (galley.size().x + 20.0).max(90.0);
            let h = (galley.size().y + 10.0).max(font.size * 1.5);
            egui::Rect::from_min_size(pos2(sr.left() + 8.0, sr.top() + 4.0), vec2(w, h))
        }
        EditKind::ShapeText => {
            ed.cam.to_screen_rect(world_rect, canvas.min).expand(4.0)
        }
        EditKind::Comment => {
            // the pin rect is tiny — give the editor a usable width to
            // the pin's right so it doesn't cover the dot
            let sr = ed.cam.to_screen_rect(world_rect, canvas.min);
            let w = 220.0_f32.max(sr.width() + 8.0);
            let h = 26.0_f32.max(sr.height() + 8.0);
            egui::Rect::from_min_size(
                pos2(sr.right() + 8.0, sr.center().y - h / 2.0),
                vec2(w, h),
            )
        }
    };

    let mut text = ed.edit_text.clone();
    let widget = if multiline {
        egui::TextEdit::multiline(&mut text)
    } else {
        egui::TextEdit::singleline(&mut text)
    };
    let resp = ui.put(
        sr,
        widget
            .font(font)
            // the canvas is always white — without an explicit color the
            // editor inherits the (possibly dark-theme) light text color
            // and becomes invisible while typing
            .text_color(Color32::from_rgb(41, 37, 36))
            .frame(false)
            .desired_width(sr.width().max(40.0)),
    );
    // ui.put doesn't auto-focus — grab keyboard focus once per edit session
    // so typing works immediately after creating/editing an item
    if !ed.edit_focused {
        resp.request_focus();
        ed.edit_focused = true;
    }
    if resp.changed() {
        ed.edit_text = text;
    }
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
    let ctrl_enter = enter && ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
    if escape {
        ed.cancel_edit();
    } else if resp.lost_focus() || (!multiline && enter) || (multiline && ctrl_enter) {
        ed.commit_edit();
        if let Some(wr) = fit_world {
            if let Some(Item::Text { rect, .. }) = ed.doc.board.item_mut(&t.id) {
                *rect = wr;
            }
            ed.dirty = true;
        }
    }
}

// ---------------------------------------------------------------------------
// Theme + fonts
// ---------------------------------------------------------------------------

fn install_font(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let ui_path = if cfg!(windows) {
        r"C:\Windows\Fonts\segoeui.ttf"
    } else if cfg!(target_os = "macos") {
        "/System/Library/Fonts/Helvetica.ttc"
    } else {
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
    };
    let mut loaded_ui = false;
    if let Ok(data) = std::fs::read(ui_path) {
        fonts.font_data.insert(
            "ui".into(),
            std::sync::Arc::new(egui::FontData::from_owned(data)),
        );
        loaded_ui = true;
    }
    if loaded_ui {
        if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            list.insert(0, "ui".into());
        }
    }
    // Embedded handwriting font (Patrick Hand - SIL Open Font License)
    fonts.font_data.insert(
        "handwriting".into(),
        std::sync::Arc::new(egui::FontData::from_static(HANDWRITING_FONT)),
    );
    // Register handwriting as a named font family
    fonts.families.entry(egui::FontFamily::Name("handwriting".into())).or_insert_with(Vec::new).push("handwriting".into());
    // Phosphor icons as a fallback font — glyphs only render where the
    // primary font has no coverage, so text is unaffected
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);
}

fn dark_visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::from_rgb(44, 44, 46);
    v.window_fill = Color32::from_rgb(44, 44, 46);
    v.extreme_bg_color = Color32::from_rgb(28, 28, 30);
    v.faint_bg_color = Color32::from_rgb(56, 56, 58);
    v.text_edit_bg_color = Some(Color32::from_rgb(52, 52, 54));
    v.code_bg_color = Color32::from_rgb(52, 52, 54);
    v.window_corner_radius = egui::CornerRadius::same(12);
    v.menu_corner_radius = egui::CornerRadius::same(10);
    v.window_stroke = Stroke::new(1.0_f32, Color32::from_white_alpha(12));
    v.popup_shadow = egui::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(140),
    };
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    v.hyperlink_color = Color32::from_rgb(64, 156, 255);
    for state in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        state.corner_radius = egui::CornerRadius::same(8);
    }
    v.widgets.inactive.bg_fill = Color32::from_white_alpha(14);
    v.widgets.hovered.bg_fill = Color32::from_white_alpha(24);
    v.widgets.active.bg_fill = Color32::from_white_alpha(34);
    v.widgets.open.bg_fill = Color32::from_white_alpha(28);
    v
}

fn light_visuals() -> egui::Visuals {
    let mut v = egui::Visuals::light();
    v.panel_fill = Color32::from_rgb(240, 240, 243);
    v.window_fill = Color32::from_rgb(250, 250, 252);
    v.extreme_bg_color = Color32::from_rgb(228, 228, 232);
    v.faint_bg_color = Color32::from_rgb(250, 250, 252);
    v.text_edit_bg_color = Some(Color32::WHITE);
    v.code_bg_color = Color32::WHITE;
    v.window_corner_radius = egui::CornerRadius::same(12);
    v.menu_corner_radius = egui::CornerRadius::same(10);
    v.window_stroke = Stroke::new(1.0_f32, Color32::from_black_alpha(14));
    v.popup_shadow = egui::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(60),
    };
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    v.hyperlink_color = Color32::from_rgb(0, 110, 220);
    for state in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        state.corner_radius = egui::CornerRadius::same(8);
    }
    v.widgets.inactive.bg_fill = Color32::from_black_alpha(8);
    v.widgets.hovered.bg_fill = Color32::from_black_alpha(14);
    v.widgets.active.bg_fill = Color32::from_black_alpha(20);
    v.widgets.open.bg_fill = Color32::from_black_alpha(16);
    v
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Niro")
            .with_decorations(false)
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([640.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Niro",
        options,
        Box::new(|cc| {
            install_font(&cc.egui_ctx);
            // Style both themes up front so runtime light/dark switches
            // (ctx.theme() follows the OS) pick up the right visuals.
            cc.egui_ctx.set_visuals_of(egui::Theme::Dark, dark_visuals());
            cc.egui_ctx.set_visuals_of(egui::Theme::Light, light_visuals());
            cc.egui_ctx.all_styles_mut(|s| {
                s.spacing.item_spacing = vec2(8.0, 6.0);
                s.spacing.button_padding = vec2(12.0, 5.0);
                s.spacing.interact_size = vec2(30.0, 26.0);
            });
            Ok(Box::new(NiroApp::new()))
        }),
    )
}
