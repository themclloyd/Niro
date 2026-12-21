mod clipboard;
mod emoji;
mod export;
mod input;
mod icons;
mod frames;
mod paint;
mod state;
mod store;

static HANDWRITING_FONT: &[u8] = include_bytes!("../assets/PatrickHand.ttf");

use eframe::egui::{self, pos2, vec2, Color32, RichText, Sense, Stroke};
use niro_core::*;
use state::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const ACCENT: Color32 = Color32::from_rgb(59, 71, 232);
const PEACH: Color32 = Color32::from_rgb(255, 151, 113);

fn sunburst(p: &egui::Painter, center: egui::Pos2, radius: f32, color: Color32) {
    for i in 0..12 {
        let ray = egui::Vec2::angled(i as f32 * std::f32::consts::TAU / 12.0);
        p.line_segment([center + ray * radius * 0.38, center + ray * radius],
            Stroke::new(radius * 0.22, color));
    }
}

fn brand(ui: &mut egui::Ui, size: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, size * 0.29, Color32::from_rgb(36, 31, 78));
    sunburst(p, r.center(), size * 0.38, PEACH);
    resp
}

fn app_icon() -> egui::IconData {
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64 {
        for x in 0..64 {
            let d = vec2(x as f32 - 31.5, y as f32 - 31.5);
            let r = d.length();
            let a = (d.angle() * 6.0).sin().abs();
            let color = if (12.0..=25.0).contains(&r) && a < 0.72 {
                PEACH
            } else if (d.abs() - vec2(18.0, 18.0)).max(egui::Vec2::ZERO).length() <= 14.0 {
                Color32::from_rgb(36, 31, 78)
            } else {
                Color32::TRANSPARENT
            };
            rgba.extend_from_slice(&color.to_array());
        }
    }
    egui::IconData { rgba, width: 64, height: 64 }
}

fn floating_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(Color32::WHITE)
        .corner_radius(14)
        .inner_margin(6)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(227, 227, 240)))
        .shadow(egui::Shadow {
            offset: [0, 4], blur: 18, spread: 0,
            color: Color32::from_rgba_unmultiplied(28, 24, 85, 28),
        })
}

fn chrome(dark: bool) -> Color32 {
    if dark { Color32::from_rgb(37, 36, 55) } else { Color32::WHITE }
}
fn chrome_stroke(dark: bool) -> Color32 {
    if dark {
        Color32::from_white_alpha(14)
    } else {
        Color32::from_black_alpha(20)
    }
}
/// Solid card fill for modal dialogs (chrome() is translucent; dialogs
/// need an opaque surface over the backdrop).
fn dialog_bg(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(37, 36, 55)
    } else {
        Color32::from_rgb(255, 255, 255)
    }
}
fn dialog_stroke(dark: bool) -> Color32 {
    if dark {
        Color32::from_white_alpha(16)
    } else {
        Color32::from_black_alpha(18)
    }
}
/// Shared chrome for the settings / prompt / confirm dialogs: rounded
/// card, hairline border, and a soft drop shadow.
fn dialog_frame(dark: bool) -> egui::Frame {
    egui::Frame::NONE
        .fill(dialog_bg(dark))
        .corner_radius(egui::CornerRadius::same(16))
        .stroke(Stroke::new(1.0_f32, dialog_stroke(dark)))
        .inner_margin(egui::Margin::symmetric(22, 20))
        .shadow(egui::Shadow {
            offset: [0, 14],
            blur: 30,
            spread: 0,
            color: Color32::from_black_alpha(64),
        })
}
/// Icon tile + title (+ optional subtitle) header used at the top of
/// every dialog.
fn dialog_header(
    ui: &mut egui::Ui,
    dark: bool,
    icon: &str,
    tint: Color32,
    title: &str,
    subtitle: &str,
) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::hover());
        ui.painter().rect_filled(r, 12.0, alpha(tint, if dark { 100 } else { 25 }));
        glyph(ui.painter(), r, icon, 22.0, if dark { Color32::WHITE } else { tint });
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.add_space(1.0);
            ui.label(RichText::new(title).size(18.0).strong().color(txt(dark)));
            if !subtitle.is_empty() {
                ui.label(
                    RichText::new(subtitle)
                        .size(11.5)
                        .color(txt_dim(dark)),
                );
            }
        });
    });
    ui.add_space(12.0);
}
/// Fill for borderless input fields on the home screen.
fn field_bg(dark: bool) -> Color32 {
    if dark {
        Color32::from_white_alpha(10)
    } else {
        Color32::from_black_alpha(6)
    }
}
fn txt(dark: bool) -> Color32 {
    if dark {
        Color32::from_white_alpha(235)
    } else {
        Color32::from_rgba_unmultiplied(30, 29, 51, 250)
    }
}
fn txt_dim(dark: bool) -> Color32 {
    if dark {
        Color32::from_white_alpha(150)
    } else {
        // dark enough to stay readable on the light chrome at small sizes
        // (zoom readout, inspector labels)
        Color32::from_rgba_unmultiplied(82, 82, 108, 245)
    }
}
fn island_bg(dark: bool, active: bool, hot: bool) -> Color32 {
    match (active, hot, dark) {
        (true, _, true) => PEACH,
        (true, _, false) => Color32::from_rgb(222, 227, 255),
        (_, true, true) => Color32::from_white_alpha(24),
        (_, true, false) => Color32::from_rgb(239, 240, 254),
        _ => Color32::TRANSPARENT,
    }
}

fn tool_accent(tool: Tool) -> Option<Color32> {
    let c = match tool {
        Tool::Sticky => Color32::from_rgb(245, 158, 11),    // amber
        Tool::Rect => ACCENT,                             // indigo
        Tool::Ellipse => Color32::from_rgb(34, 197, 94),   // green
        Tool::Diamond => Color32::from_rgb(217, 70, 239),  // fuchsia
        Tool::Triangle => Color32::from_rgb(249, 115, 22), // orange
        Tool::Text => Color32::from_rgb(236, 72, 153),     // pink
        Tool::Connector => Color32::from_rgb(20, 184, 166),// teal
        Tool::Pen => Color32::from_rgb(59, 130, 246),      // blue
        Tool::Frame => Color32::from_rgb(139, 92, 246),    // violet
        Tool::Comment => Color32::from_rgb(244, 63, 94),   // rose
        _ => return None,
    };
    Some(c)
}

fn tool_icon_color(_tool: Tool, active: bool, dark: bool) -> Color32 {
    if active { Color32::from_rgb(38, 49, 203) } else { txt(dark) }
}

/// Which top-level screen is showing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Home,
    Canvas,
}

/// A color picked in the selection toolbar's quick-style row.
#[derive(Clone)]
enum QuickPick {
    /// Sticky palette color (also clears any custom fill).
    Sticky(StickyColor),
    /// Shape fill — `None` means "no fill".
    ShapeFill(Option<String>),
    /// Ink color for text, pen strokes, and connectors.
    Ink(String),
    /// Frame color.
    Frame(String),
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

struct TuckbeamApp {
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
    /// Rasterized emoji icons for the picker flyout, keyed by emoji.
    emoji_icons: HashMap<String, egui::TextureHandle>,
    last_save: f64,
    /// Selection signature used to scope property-panel undo checkpoints.
    props_sig: String,
    props_dirty: bool,
    inspector_hidden: bool,
    last_shape: Tool,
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
    /// Whether the DWM rounded-corner attribute has been applied.
    corners_done: bool,
}

impl TuckbeamApp {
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
            emoji_icons: HashMap::new(),
            last_save: 0.0,
            props_sig: String::new(),
            props_dirty: false,
            inspector_hidden: false,
            last_shape: Tool::Rect,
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
            corners_done: false,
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
        self.ed.commit_edit();
        self.ed.tool = Tool::Select;
        self.ed.find_open = false;
        self.find_query.clear();
        self.find_replace.clear();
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

impl eframe::App for TuckbeamApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Theme: explicit override from settings, else follow the OS.
        let theme = self.theme_override.unwrap_or_else(|| {
            ctx.system_theme().unwrap_or(egui::Theme::Dark)
        });
        // The canvas screen is always light (Miro-style): the top bar,
        // dock, inspector, and board share one white surface instead of
        // a dark chrome strip floating over a light canvas.
        let on_canvas = self.screen == Screen::Canvas;
        ctx.set_theme(if on_canvas {
            egui::Theme::Light
        } else {
            theme
        });
        self.dark = !on_canvas && theme == egui::Theme::Dark;
        // reset the props-panel undo flag whenever the selection changes
        let sig = self.ed.selection.join("|");
        if sig != self.props_sig {
            self.props_sig = sig;
            self.inspector_hidden = false;
            self.props_dirty = false;
            self.comment_draft.clear();
        }
        self.ed.floating_rects.clear();
        resize_edges(ctx);

        if !self.corners_done {
            self.corners_done = true;
            round_window_corners();
        }

        match self.screen {
            Screen::Home => {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(ctx.style().visuals.panel_fill))
                    .show(ctx, |ui| self.home_content(ui));
            }
            Screen::Canvas => {
                let save = !self.settings_open && ctx.input_mut(|i|
                    i.consume_key(egui::Modifiers::COMMAND, egui::Key::S));
                self.top_bar(ctx);
                self.dock(ctx);
                self.inspector(ctx);
                self.selection_toolbar(ctx);
                self.zoom_hud(ctx);
                self.status_toast(ctx);
                self.find_window(ctx);

                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(paint::canvas_bg(self.dark)))
                    .show(ctx, |ui| {
                        let rect = ui.max_rect();
                        // Handle drag and drop
                        self.handle_drag_drop(ctx, rect);
                        paint::paint(
                            ui,
                            &self.ed,
                            rect,
                            (&self.find_query, self.find_index),
                            self.dark,
                        );
                        if !self.settings_open && !self.name_prompt && self.confirm_delete.is_none() {
                            input::canvas_input(ui, ctx, &mut self.ed, rect);
                        }
                        edit_overlay(ui, &mut self.ed, self.dark, save);
                        if save { self.save_current(); }
                    });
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

impl TuckbeamApp {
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
            .anchor(egui::Align2::LEFT_BOTTOM, vec2(16.0, -80.0))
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
        // Check for drag and drop
        let hovered: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .hovered_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        let dropped: Vec<egui::DroppedFile> = ctx.input(|i| i.raw.dropped_files.clone());

        // Update hover state
        if !hovered.is_empty() {
            self.ed.dragged_files = hovered;
            if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                self.ed.drag_hover_pos = Some(pos);
            }
        } else if !dropped.is_empty() {
            // Clear hover on drop
            self.ed.dragged_files.clear();
            self.ed.drag_hover_pos = None;
        } else {
            self.ed.dragged_files.clear();
            self.ed.drag_hover_pos = None;
        }

        // Process dropped files
        if !dropped.is_empty() {
            self.ed.checkpoint();
            let drop_pos = ctx.input(|i| i.pointer.hover_pos())
                .unwrap_or(canvas_rect.center());
            let world_pos = self.ed.cam.to_world(drop_pos, canvas_rect.min);

            let mut count = 0usize;
            for (i, file) in dropped.iter().enumerate() {
                let Some(path) = file.path.as_deref() else {
                    continue;
                };
                let offset_x = (i % 3) as f64 * 500.0;
                let offset_y = (i / 3) as f64 * 400.0;
                let center = Point::new(world_pos.x + offset_x, world_pos.y + offset_y);

                if let Some(items) = self.items_from_file(path, center) {
                    for item in items {
                        self.ed.doc.board.add(item);
                    }
                    count += 1;
                }
            }

            self.ed.dirty = true;
            self.ed.status = format!("Dropped {} file(s)", count);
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

impl TuckbeamApp {
    fn home_content(&mut self, ui: &mut egui::Ui) {
        self.refresh_previews();
        let ctx = ui.ctx().clone();
        let gutter = (ui.available_width() * 0.05).clamp(24.0, 76.0);
        let mut top = ui.max_rect();
        top.max.y = top.top() + 64.0;
        // The library and the editor share the same edge-to-edge paper.
        let p = ui.painter();
        let mut x = 12.0;
        while x < top.right() {
            for y in (12..215).step_by(25) {
                p.circle_filled(pos2(x, y as f32), 1.0, chrome_stroke(self.dark));
            }
            x += 25.0;
        }
        let drag = ui.interact(top, ui.id().with("home_drag"), Sense::click_and_drag());
        window_drag_response(&drag, &ctx);
        ui.horizontal(|ui| {
            ui.set_height(64.0);
            ui.add_space(gutter);
            let _ = brand(ui, 36.0);
            ui.label(RichText::new("Tuckbeam").size(23.0).strong().color(txt(self.dark)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                window_caption(ui, &ctx, self.dark);
                if ui.button(format!("{}   Settings", egui_phosphor::regular::GEAR)).clicked() {
                    self.settings_open = true;
                }
            });
        });
        ui.add_space(12.0);
        if ui.max_rect().height() > 580.0 {
        ui.horizontal(|ui| {
            ui.add_space(gutter);
            let (banner, _) = ui.allocate_exact_size(vec2(ui.available_width() - gutter, 118.0), Sense::hover());
            let p = ui.painter().with_clip_rect(banner);
            p.rect_filled(banner, 20.0, Color32::from_rgb(37, 33, 85));
            let center = banner.center();
            let origin = pos2(banner.left() + 26.0, center.y);
            p.text(origin - vec2(0.0, 13.0), egui::Align2::LEFT_CENTER, "My boards",
                egui::FontId::proportional(30.0), Color32::WHITE);
            p.text(origin + vec2(0.0, 21.0), egui::Align2::LEFT_CENTER, "Local workspace",
                egui::FontId::proportional(14.0), Color32::from_rgb(205, 201, 249));
            let mark = pos2(banner.right() - 102.0, center.y);
            p.circle_filled(mark + vec2(28.0, 20.0), 64.0, ACCENT);
            sunburst(&p, mark - vec2(26.0, 4.0), 46.0, PEACH);
            if banner.width() > 760.0 {
                for i in 0..3 {
                    let points = (0..95).map(|n| {
                        let t = n as f32 / 94.0;
                        mark + vec2(-375.0 + 276.0 * t, 20.0 * (t * 9.0).sin() + i as f32 * 9.0 - 9.0)
                    }).collect();
                    p.add(egui::Shape::line(points, Stroke::new(4.0_f32, Color32::from_rgb(171, 167, 255))));
                }
            }
        });
        }
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.add_space(gutter);
            // search field — painted frame with a borderless TextEdit inside
            let (srect, _) = ui.allocate_exact_size(vec2(320.0, 38.0), Sense::hover());
            let sp = ui.painter();
            sp.rect_filled(srect, 12.0, field_bg(self.dark));
            sp.rect_stroke(
                srect,
                12.0,
                Stroke::new(1.0_f32, chrome_stroke(self.dark)),
                egui::StrokeKind::Inside,
            );
            let ir = egui::Rect::from_center_size(
                pos2(srect.left() + 19.0, srect.center().y),
                vec2(16.0, 16.0),
            );
            glyph(
                &sp,
                ir,
                icons::SEARCH,
                14.0,
                txt_dim(self.dark),
            );
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(srect.shrink2(vec2(38.0, 0.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text("Search boards…")
                            .desired_width(240.0)
                            .frame(false),
                    );
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(gutter);
                let create = egui::Button::new(RichText::new(format!("{}  New board", egui_phosphor::regular::PLUS))
                    .size(14.0).color(Color32::WHITE)).fill(ACCENT).min_size(vec2(128.0, 38.0));
                if ui.add(create).clicked() {
                    self.new_board();
                }
            });
        });

        let query = self.search.trim().to_lowercase();
        let visible: Vec<(usize, store::BoardMeta)> = self
            .boards
            .iter()
            .enumerate()
            .filter(|(_, b)| query.is_empty() || b.name.to_lowercase().contains(&query))
            .map(|(i, b)| (i, b.clone()))
            .collect();

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_space(gutter);
            let label = if query.is_empty() { "Recently edited" } else { "Search results" };
            ui.label(RichText::new(format!("{label}   ·   {}", visible.len())).size(14.0).color(txt_dim(self.dark)));
        });
        ui.add_space(8.0);

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(2.0);
                if visible.is_empty() && !query.is_empty() {
                    ui.add_space(90.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("No boards match your search.")
                                .color(txt_dim(self.dark)),
                        );
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.add_space(gutter);
                        ui.vertical(|ui| {
                            let width = ui.available_width() - gutter;
                            let columns = ((width + 18.0) / 260.0).floor().max(1.0);
                            let tile_width = ((width + 18.0) / columns).floor() - 18.0;
                            ui.set_width(width);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(18.0, 18.0);
                                if query.is_empty() {
                                    self.new_board_tile(ui, tile_width);
                                }
                                for (i, meta) in &visible {
                                    self.board_card(ui, *i, meta, tile_width);
                                }
                            });
                        });
                    });
                }
                ui.add_space(24.0);
            });

    }

    fn new_board_tile(&mut self, ui: &mut egui::Ui, tile_width: f32) {
        let (rect, resp) = ui.allocate_exact_size(vec2(tile_width, 204.0), Sense::click());
        let p = ui.painter().with_clip_rect(rect);
        let hot = resp.hovered() || resp.is_pointer_button_down_on();

        let bg = if hot { Color32::from_rgb(43, 48, 192) } else { ACCENT };
        p.rect_filled(rect, 14.0, bg);
        let edge = if hot {
            alpha(ACCENT, if self.dark { 190 } else { 230 })
        } else {
            chrome_stroke(self.dark)
        };
        p.rect_stroke(
            rect,
            14.0,
            Stroke::new(if hot { 1.5_f32 } else { 1.0_f32 }, edge),
            egui::StrokeKind::Inside,
        );

        let center = rect.center() - vec2(0.0, 24.0);
        for i in -6..=6 {
            for j in -3..=3 {
                p.circle_filled(center + vec2(i as f32, j as f32) * 17.0, 1.2, Color32::from_white_alpha(55));
            }
        }
        for (offset, color) in [
            (vec2(-17.0, -7.0), Color32::from_rgb(255, 211, 112)),
            (vec2(15.0, 6.0), PEACH),
            (vec2(0.0, 0.0), Color32::WHITE),
        ] {
            let note = egui::Rect::from_center_size(center + offset, vec2(56.0, 56.0));
            p.rect_filled(note, 7.0, color);
        }
        for axis in [vec2(10.0, 0.0), vec2(0.0, 10.0)] {
            p.line_segment([center - axis, center + axis], Stroke::new(2.5_f32, ACCENT));
        }
        p.text(rect.center_bottom() - vec2(0.0, 37.0), egui::Align2::CENTER_CENTER,
            "Create a blank board", egui::FontId::proportional(15.0), Color32::WHITE);

        if resp.on_hover_text("Create a new board").clicked() {
            self.new_board();
        }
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
    fn board_card(&mut self, ui: &mut egui::Ui, idx: usize, meta: &store::BoardMeta, tile_width: f32) {
        let count = self
            .previews
            .get(&meta.path)
            .map(|e| e.count)
            .unwrap_or(0);
        let (rect, resp) = ui.allocate_exact_size(vec2(tile_width, 204.0), Sense::click());
        let p = ui.painter().with_clip_rect(rect);

        let hot = resp.hovered() || resp.is_pointer_button_down_on();
        let card_bg = chrome(self.dark);
        p.rect_filled(rect, 14.0, card_bg);
        let edge = if hot {
            alpha(ACCENT, if self.dark { 170 } else { 220 })
        } else {
            chrome_stroke(self.dark)
        };
        p.rect_stroke(
            rect,
            14.0,
            Stroke::new(if hot { 1.5_f32 } else { 1.0_f32 }, edge),
            egui::StrokeKind::Inside,
        );

        // thumbnail area — matches the themed canvas background
        let pv = egui::Rect::from_min_max(
            rect.min + vec2(10.0, 10.0),
            pos2(rect.max.x - 10.0, rect.max.y - 52.0),
        );
        p.rect_filled(pv, 9.0, paint::canvas_bg(self.dark));
        p.rect_stroke(
            pv,
            9.0,
            Stroke::new(1.0_f32, chrome_stroke(self.dark)),
            egui::StrokeKind::Inside,
        );
        let dot = if self.dark {
            Color32::from_white_alpha(30)
        } else {
            Color32::from_black_alpha(26)
        };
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
                    icons::STICKY_NOTE,
                    26.0,
                    if self.dark {
                        Color32::from_white_alpha(60)
                    } else {
                        Color32::from_black_alpha(60)
                    },
                );
            }
        }

        // name + meta
        let mut name = meta.name.clone();
        if name.chars().count() > 30 {
            name = format!("{}…", name.chars().take(29).collect::<String>());
        }
        p.text(
            pos2(rect.left() + 12.0, rect.max.y - 38.0),
            egui::Align2::LEFT_CENTER,
            name,
            egui::FontId::proportional(13.0),
            txt(self.dark),
        );
        p.text(
            pos2(rect.left() + 12.0, rect.max.y - 18.0),
            egui::Align2::LEFT_CENTER,
            format!("{count} {} · {}", if count == 1 { "item" } else { "items" }, time_ago(meta.modified)),
            egui::FontId::proportional(11.0),
            txt_dim(self.dark),
        );

        // delete affordance, top-right over the thumbnail, on hover
        let dz = egui::Rect::from_min_max(
            pos2(rect.right() - 37.0, rect.top() + 8.0),
            pos2(rect.right() - 10.0, rect.top() + 35.0),
        );
        if hot {
            // sits over the themed thumbnail
            let (chip, ink) = if self.dark {
                (Color32::from_white_alpha(36), txt(self.dark))
            } else {
                (Color32::from_black_alpha(150), Color32::WHITE)
            };
            p.rect_filled(dz, 8.0, chip);
            glyph(&p, dz.shrink(7.0), icons::X, 11.0, ink);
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
        let resp = egui::Modal::new(egui::Id::new("tuckbeam_settings"))
            .backdrop_color(Color32::from_rgba_unmultiplied(19, 16, 52, 100))
            .frame(dialog_frame(self.dark))
            .show(ctx, |ui| {
                ui.set_min_width(300.0);
                ui.set_max_width(340.0);
                dialog_header(
                    ui,
                    self.dark,
                    icons::SETTINGS_2,
                    ACCENT,
                    "Settings",
                    "Tuckbeam on this device",
                );
                ui.label(RichText::new("Library theme").strong().color(txt(self.dark)));
                let mut mode = match self.theme_override {
                    None => 0,
                    Some(egui::Theme::Light) => 1,
                    Some(egui::Theme::Dark) => 2,
                };
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut mode, 0, "System");
                    ui.selectable_value(&mut mode, 1, "Light");
                    ui.selectable_value(&mut mode, 2, "Dark");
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
                ui.add_space(8.0);
                ui.label(RichText::new("Profile").strong().color(txt(self.dark)));
                ui.label(
                    RichText::new("Name shown as the author on your comments")
                        .color(txt_dim(self.dark))
                        .small(),
                );
                ui.add_space(2.0);
                ui.add(egui::TextEdit::singleline(&mut self.user_name)
                    .desired_width(f32::INFINITY)
                    .hint_text("Your name"));
                ui.add_space(12.0);
                if ui
                    .add(
                        egui::Button::new(RichText::new("Done").color(Color32::WHITE))
                            .fill(ACCENT)
                            .corner_radius(egui::CornerRadius::same(8))
                            .min_size(vec2(0.0, 30.0)),
                    )
                    .clicked()
                {
                    open = false;
                }
            });
        if resp.should_close() {
            open = false;
        }
        if !open {
            let name = self.user_name.trim();
            self.user_name = if name.is_empty() { "You".into() } else { name.to_owned() };
            self.ed.user_name = self.user_name.clone();
            self.persist_settings();
        }
        self.settings_open = open;
    }

    /// First-run prompt: ask for the display name used on comments.
    fn name_prompt_window(&mut self, ctx: &egui::Context) {
        if !self.name_prompt {
            return;
        }
        let resp = egui::Modal::new(egui::Id::new("tuckbeam_name_prompt"))
            .backdrop_color(Color32::from_rgba_unmultiplied(19, 16, 52, 100))
            .frame(dialog_frame(self.dark))
            .show(ctx, |ui| {
                ui.set_min_width(300.0);
                ui.set_max_width(340.0);
                dialog_header(
                    ui,
                    self.dark,
                    icons::USER,
                    ACCENT,
                    "Welcome to Tuckbeam",
                    "What should we call you?",
                );
                ui.label(
                    RichText::new("This name appears as the author on comments you post.")
                        .color(txt_dim(self.dark))
                        .small(),
                );
                ui.add_space(6.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.user_name)
                        .desired_width(f32::INFINITY)
                        .hint_text("Your name")
                        .id(egui::Id::new("name_prompt_field")),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Continue").color(Color32::WHITE))
                                .fill(ACCENT)
                                .corner_radius(egui::CornerRadius::same(8))
                                .min_size(vec2(0.0, 30.0)),
                        )
                        .clicked()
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
        // backdrop click / Escape dismisses with the default name
        if resp.should_close() {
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
        let mut cancelled = false;
        let mut confirmed = false;
        let resp = egui::Modal::new(egui::Id::new("tuckbeam_confirm_delete"))
            .backdrop_color(Color32::from_rgba_unmultiplied(19, 16, 52, 100))
            .frame(dialog_frame(self.dark))
            .show(ctx, |ui| {
                ui.set_min_width(280.0);
                ui.set_max_width(340.0);
                dialog_header(
                    ui,
                    self.dark,
                    icons::TRASH_2,
                    Color32::from_rgb(214, 69, 65),
                    &format!("Delete \"{name}\"?"),
                    "This can't be undone.",
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Delete").color(Color32::WHITE))
                                .fill(Color32::from_rgb(214, 69, 65))
                                .corner_radius(egui::CornerRadius::same(8))
                                .min_size(vec2(0.0, 30.0)),
                        )
                        .clicked()
                    {
                        confirmed = true;
                    }
                    ui.add_space(6.0);
                    if ui.button("Cancel").clicked() {
                        cancelled = true;
                    }
                });
            });
        if resp.should_close() {
            cancelled = true;
        }
        if confirmed {
            if self.ed.board_path.as_ref() == Some(&path) {
                self.ed.board_path = None;
            }
            self.previews.remove(&path);
            let _ = store::delete_board(&path);
            self.boards = store::list();
        }
        self.confirm_delete = if !confirmed && !cancelled {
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
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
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
        egui::Area::new(egui::Id::new(("tuckbeam_resize", i)))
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

impl TuckbeamApp {
    /// Slim top strip: wordmark, board name, document actions.
    fn top_bar(&mut self, ctx: &egui::Context) {
        use crate::icons as ic;
        let width = ctx.screen_rect().width();
        let compact = width < 820.0;
        let left = egui::Area::new("document".into())
            .anchor(egui::Align2::LEFT_TOP, vec2(14.0, 14.0))
            .show(ctx, |ui| {
                floating_frame().show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.horizontal(|ui| {
                    if brand(ui, 34.0).on_hover_text("Tuckbeam • All boards").clicked() {
                        self.go_home();
                    }
                    if !compact {
                        ui.add_space(7.0);
                    }
                    if !compact && ui.add(egui::Button::new("Boards").frame(false)).clicked() {
                        self.go_home();
                    }
                    island_sep(ui, false);
                    // One undo checkpoint per board name editing session.
                    let mut name = self.ed.doc.board.name.clone();
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut name)
                            .desired_width((width * 0.22 - 44.0).clamp(88.0, 216.0))
                            .font(egui::FontId::proportional(15.0))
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
                    island_sep(ui, self.dark);
                    self.history_button(ui, true);
                    self.history_button(ui, false);
                    });
                });
            }).response.rect;
        self.ed.add_floating_rect(left);

        let right = egui::Area::new("actions".into())
            .anchor(egui::Align2::RIGHT_TOP, vec2(-14.0, 14.0))
            .show(ctx, |ui| {
                floating_frame().show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.horizontal(|ui| {
                        if hud_icon(ui, false, ic::SEARCH, "Find and replace  (Ctrl+F)").clicked() {
                            self.ed.find_open = !self.ed.find_open;
                        }
                        if hud_icon(ui, false, ic::SAVE, "Save board  (Ctrl+S)").clicked() {
                            self.save_current();
                        }
                        if hud_icon(ui, false, ic::SETTINGS, "Settings").clicked() {
                            self.settings_open = true;
                        }
                        self.export_button(ui);
                        island_sep(ui, false);
                        ui.allocate_ui_with_layout(vec2(112.0, 34.0),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| window_caption(ui, ctx, false));
                    });
                });
            }).response.rect;
        self.ed.add_floating_rect(right);

        // Leave the canvas visible through the window's drag region.
        let gap = right.left() - left.right() - 8.0;
        if gap > 0.0 {
            let drag = egui::Area::new("window_grip".into())
                .fixed_pos(pos2(left.right() + 4.0, 6.0))
                .movable(false)
                .show(ctx, |ui| {
                    let (_, resp) = ui.allocate_exact_size(vec2(gap, 32.0), Sense::click_and_drag());
                    window_drag_response(&resp, ctx);
                });
            self.ed.add_floating_rect(drag.response.rect);
        }
    }

    fn dock(&mut self, ctx: &egui::Context) {
        let dock = egui::Area::new("dock".into())
            .anchor(egui::Align2::CENTER_BOTTOM, vec2(0.0, -14.0))
            .show(ctx, |ui| {
                floating_frame().show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(2.0, 4.0);
                    ui.horizontal(|ui| {
                        for i in 0..12 {
                            if i == 2 || i == 10 {
                                island_sep(ui, false);
                            }
                            self.dock_item(ui, i);
                        }
                    });
                });
            });
        self.ed.add_floating_rect(dock.response.rect);
    }

    fn dock_item(&mut self, ui: &mut egui::Ui, index: usize) {
        match index {
            0 => self.tool_button(ui, Tool::Select),
            1 => self.tool_button(ui, Tool::Hand),
            2 => self.sticky_button(ui),
            3 => self.shapes_button(ui),
            4 => self.text_button(ui),
            5 => self.connector_button(ui),
            6 => self.pen_button(ui),
            7 => {
                let (body, arrow) = self.split_tool_button(ui, Tool::Eraser);
                if body.on_hover_text("Erase ink  (E)").clicked() {
                    self.ed.tool = Tool::Eraser;
                }
                tool_popup(&arrow.on_hover_text("Eraser size"), "Eraser", |ui| {
                    ui.label("Erase parts of pen and highlighter strokes.");
                    section_label(ui, false, "Radius");
                    ui.add(egui::Slider::new(&mut self.ed.eraser_radius, 4.0..=40.0).suffix(" px"));
                    let (r, _) = ui.allocate_exact_size(vec2(232.0, 92.0), Sense::hover());
                    ui.painter().rect_filled(r, 8.0, field_bg(false));
                    ui.painter().circle(r.center(), self.ed.eraser_radius as f32, Color32::WHITE,
                        Stroke::new(1.5_f32, ACCENT));
                });
            }
            8 => self.frame_button(ui),
            9 => self.table_button(ui),
            10 => self.tool_button(ui, Tool::Comment),
            _ => self.emoji_button(ui),
        }
    }

    fn table_button(&mut self, ui: &mut egui::Ui) {
        let (rect, resp) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::click());
        let p = ui.painter();
        p.rect_filled(rect, 9.0, island_bg(false, false, resp.hovered()));
        let grid = rect.shrink(10.0);
        let stroke = Stroke::new(1.6_f32, txt(false));
        p.rect_stroke(grid, 2.0, stroke, egui::StrokeKind::Inside);
        p.vline(grid.center().x, grid.y_range(), stroke);
        for y in [grid.top() + 6.0, grid.bottom() - 6.0] {
            p.hline(grid.x_range(), y, stroke);
        }
        tool_popup(&resp.on_hover_text("Insert table"), "Table", |ui| {
            let mut size = None;
            let (area, response) = ui.allocate_exact_size(vec2(232.0, 174.0), Sense::click());
            if let Some(pos) = response.hover_pos() {
                let offset = pos - area.min;
                size = Some((((offset.x / 29.0) as usize).min(7), ((offset.y / 29.0) as usize).min(5)));
            }
            for row in 0..6 {
                for col in 0..8 {
                    let min = area.min + vec2(col as f32, row as f32) * 29.0;
                    let cell = egui::Rect::from_min_size(min, vec2(29.0, 29.0)).shrink(2.0);
                    let selected = size.is_some_and(|(x, y)| col <= x && row <= y);
                    ui.painter().rect_filled(cell, 4.0, if selected { alpha(ACCENT, 35) } else { field_bg(false) });
                    let border = if selected { ACCENT } else { chrome_stroke(false) };
                    ui.painter().rect_stroke(cell, 4.0, Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
                }
            }
            if let Some((x, y)) = size {
                ui.label(format!("{} columns × {} rows", x + 1, y + 1));
                if response.clicked() {
                    let canvas = self.ed.canvas_rect().unwrap_or(ui.ctx().screen_rect());
                    let center = self.ed.cam.to_world(canvas.center(), canvas.min);
                    self.ed.insert_table(center, y + 1, x + 1);
                    ui.close();
                }
            } else {
                ui.label("Choose columns and rows");
            }
        });
    }

    /// Top-bar export menu: copy the board or selection to the clipboard
    /// as a PNG image, or save a PNG file (Miro "copy as image").
    fn export_button(&mut self, ui: &mut egui::Ui) {
        let resp = ui
            .add(
                egui::Button::new(RichText::new("Export").color(Color32::WHITE)).fill(ACCENT)
                    .min_size(vec2(0.0, 32.0)),
            )
            .on_hover_text("Copy or export a PNG or PDF");
        egui::Popup::menu(&resp).frame(floating_frame().inner_margin(10)).gap(10.0).show(|ui| {
            ui.set_width(214.0);
            ui.spacing_mut().interact_size.y = 32.0;
            for selection_only in [false, true] {
                if selection_only && self.ed.selection.is_empty() { continue; }
                if selection_only { ui.separator(); }
                section_label(ui, false, if selection_only { "Selected items" } else { "Entire board" });
                if ui.button("Copy image to clipboard").clicked() {
                    self.export_png(selection_only);
                    ui.close();
                }
                for (label, pdf) in [("Save as PNG…", false), ("Save as PDF…", true)] {
                    if ui.button(label).clicked() {
                        self.export_file(selection_only, pdf);
                        ui.close();
                    }
                }
            }
        });
    }

    fn export_png(&mut self, selection_only: bool) {
        let Some((board, ids)) = self.export_source(selection_only) else {
            return;
        };
        let Some((png, w, h, rgba)) = export::render_png(&board, ids.as_deref(), 2.0) else {
            self.ed.status = "Export failed".into();
            return;
        };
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

    /// Resolve what an export covers: the selection (with its fully
    /// internal connectors) or the whole board.
    fn export_source(&mut self, selection_only: bool) -> Option<(Board, Option<Vec<Id>>)> {
        let ids = if selection_only {
            let ids = export::export_ids(&self.ed);
            if ids.is_empty() {
                self.ed.status = "Nothing selected to export".into();
                return None;
            }
            Some(ids)
        } else {
            None
        };
        Some((self.ed.doc.board.clone(), ids))
    }

    /// Render the board (or current selection) and save it to a file the
    /// user picks — PNG or a single-page PDF.
    fn export_file(&mut self, selection_only: bool, pdf: bool) {
        let Some((board, ids)) = self.export_source(selection_only) else {
            return;
        };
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
        let base = format!("{}-{}", safe.trim(), stamp);
        let (ext, filter) = if pdf { ("pdf", "PDF") } else { ("png", "PNG") };
        let bytes = if pdf {
            export::render_pdf(&board, ids.as_deref())
        } else {
            export::render_png(&board, ids.as_deref(), 2.0).map(|(png, _, _, _)| png)
        };
        let Some(bytes) = bytes else {
            self.ed.status = "Export failed".into();
            return;
        };
        let Some(path) = rfd::FileDialog::new()
            .set_directory(store::exports_dir())
            .set_file_name(format!("{base}.{ext}"))
            .add_filter(filter, &[ext])
            .save_file()
        else {
            return;
        };
        match std::fs::write(&path, &bytes) {
            Ok(()) => self.ed.status = format!("Exported {}", path.display()),
            Err(e) => self.ed.status = format!("Export failed: {e}"),
        }
    }

    /// Find & replace bar (Ctrl+F), floating under the top strip.
    fn find_window(&mut self, ctx: &egui::Context) {
        if !self.ed.find_open {
            ctx.data_mut(|d| d.remove::<bool>("search_visible".into()));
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
        let bar = egui::Area::new(egui::Id::new("find_bar"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, vec2(0.0, 72.0))
            .show(ctx, |ui| {
                floating_frame().inner_margin(10).show(ui, |ui| {
                    use crate::icons as ic;
                    ui.spacing_mut().button_padding = vec2(8.0, 5.0);
                    ui.set_width(396.0);
                    ui.horizontal(|ui| {
                        let q = ui.add_sized([210.0, 30.0], egui::TextEdit::singleline(&mut self.find_query)
                            .id(egui::Id::new("find_q")).hint_text("Find on this board"));
                        if !ui.ctx().data(|d| d.get_temp::<bool>("search_visible".into()).unwrap_or(false)) {
                            q.request_focus();
                        }
                        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("search_visible"), true));
                        if q.changed() { self.find_index = 0; }
                        if q.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                            prev = ctx.input(|i| i.modifiers.shift);
                            next = !prev;
                            q.request_focus();
                        }
                        let n = matches.len();
                        ui.label(format!("{}/{}", if n == 0 { 0 } else { self.find_index + 1 }, n));
                        prev |= hud_icon(ui, false, ic::CHEVRON_UP, "Previous match").clicked();
                        next |= hud_icon(ui, false, ic::CHEVRON_DOWN, "Next match").clicked();
                        close = hud_icon(ui, false, ic::X, "Close search").clicked();
                    });
                    ui.horizontal(|ui| {
                        let r = ui.add_sized([210.0, 30.0], egui::TextEdit::singleline(&mut self.find_replace)
                            .hint_text("Replace with"));
                        ui.add_enabled_ui(!matches.is_empty(), |ui| {
                            replace = ui.button("Replace").clicked();
                            replace_all = ui.button("Replace all").clicked();
                        });
                        if r.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                            replace = true;
                            r.request_focus();
                        }
                    });
                });
            });
        self.ed.add_floating_rect(bar.response.rect);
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
        if self.ed.selection.is_empty() || self.inspector_hidden || self.ed.drag.is_some() || self.ed.tool != Tool::Select {
            return;
        }
        let mut rect = None;
        egui::Area::new(egui::Id::new("inspector"))
            .default_height(ctx.available_rect().height())
            // Middle, not Foreground: the color pickers it hosts are
            // Foreground popups and would otherwise lose the z-order fight
            // to this area (egui moves clicked areas to the top of their
            // Order tier, hiding the picker behind the inspector)
            .order(egui::Order::Middle)
            .anchor(egui::Align2::RIGHT_CENTER, vec2(-16.0, if self.ed.find_open { 54.0 } else { 0.0 }))
            .show(ctx, |ui| {
                let resp = floating_frame().inner_margin(14)
                    .show(ui, |ui| {
                        ui.set_width(250.0);
                        ui.spacing_mut().button_padding = vec2(8.0, 6.0);
                        let clearance = if ctx.available_rect().width() < 1100.0 { 288.0 } else { 184.0 }
                            + if self.ed.find_open { 108.0 } else { 0.0 };
                        let available = (ctx.available_rect().height() - clearance).max(120.0);
                        ui.set_max_height(available);
                        egui::ScrollArea::vertical().max_height(available)
                            .show(ui, |ui| self.props_content(ui));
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
        if self.ed.selection.is_empty() || self.ed.edit.is_some() || self.ed.drag.is_some() || self.ed.tool != Tool::Select {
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

        let screen = ctx.screen_rect();
        if !screen.intersects(u) {
            return;
        }
        let top = if self.ed.find_open { 185.0 } else { 72.0 };
        let bottom = screen.bottom() - 144.0;
        let rail = 8.0;
        let right = screen.right() - if self.inspector_hidden { 8.0 } else { 310.0 };
        let compact = right - rail < 460.0;
        let half = if compact { 125.0 } else { 225.0 };
        let x = u.center().x.clamp(rail + half, (right - half).max(rail + half));
        let has_frame = self.ed.selection.iter().any(|id| matches!(self.ed.doc.board.item(id), Some(Item::Frame { .. })));
        let above = if has_frame { 96.0 } else { 60.0 };
        let y = if u.top() > top + above {
            u.top() - above
        } else if has_frame {
            u.bottom() + 42.0
        } else {
            u.bottom() + 12.0
        };
        let pos = pos2(x, y.clamp(top, (bottom - 50.0).max(top)));
        let pivot = egui::Align2::CENTER_TOP;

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
                let resp = floating_frame()
                    .show(ui, |ui| {
                        use crate::icons as ic;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                            if !compact && self.quick_style_swatches(ui) {
                                island_sep(ui, false);
                            }
                            if sel_icon(ui, false, ic::SETTINGS_2, "Toggle properties") {
                                self.inspector_hidden = !self.inspector_hidden;
                            }
                            if groupable && sel_icon(ui, self.dark, ic::GROUP, "Group  (Ctrl+G)") {
                                self.ed.group_selection();
                            }
                            if has_group {
                                if sel_icon(
                                    ui,
                                    self.dark,
                                    ic::UNGROUP,
                                    "Ungroup  (Ctrl+Shift+G)",
                                ) {
                                    self.ed.ungroup_selection();
                                }
                                if sel_icon(
                                    ui,
                                    self.dark,
                                    if all_collapsed {
                                        ic::EXPAND
                                    } else {
                                        ic::SHRINK
                                    },
                                    if all_collapsed {
                                        "Expand group"
                                    } else {
                                        "Collapse group"
                                    },
                                ) {
                                    self.ed.toggle_group_collapse();
                                }
                            }
                            island_sep(ui, self.dark);
                            if sel_icon(ui, self.dark, ic::COPY, "Duplicate  (Ctrl+D)") {
                                self.ed.duplicate_selection();
                            }
                            if sel_icon(ui, self.dark, ic::TRASH_2, "Delete  (Del)") {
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

    /// Miro-style quick style row inside the selection toolbar: preset
    /// color swatches that recolor the selection and sync the tool
    /// defaults so the next created item matches. Returns true when a
    /// palette was shown (the caller adds a separator).
    fn quick_style_swatches(&mut self, ui: &mut egui::Ui) -> bool {
        let dark = self.dark;
        let Some(first) = self.ed.selection.first().cloned() else {
            return false;
        };
        let Some(item) = self.ed.doc.board.item(&first).cloned() else {
            return false;
        };
        let mut pick: Option<QuickPick> = None;
        match &item {
            Item::Sticky {
                custom_color,
                color,
                ..
            } => {
                let custom = custom_color.is_some();
                ui.horizontal(|ui| {
                    ui.set_height(34.0);
                    ui.spacing_mut().item_spacing = vec2(5.0, 0.0);
                    for c in StickyColor::ALL {
                        let sel = !custom && *color == c;
                        if swatch(ui, dark, c.hex(), sel, 20.0).clicked() {
                            pick = Some(QuickPick::Sticky(c));
                        }
                    }
                });
            }
            Item::Shape { fill, .. } => {
                let cur = fill.clone();
                ui.horizontal(|ui| {
                    ui.set_height(34.0);
                    ui.spacing_mut().item_spacing = vec2(5.0, 0.0);
                    if no_fill_swatch(ui, dark, cur.is_none(), 20.0).clicked() {
                        pick = Some(QuickPick::ShapeFill(None));
                    }
                    for c in SHAPE_FILLS {
                        if swatch(ui, dark, c, cur.as_deref() == Some(c), 20.0).clicked() {
                            pick = Some(QuickPick::ShapeFill(Some((*c).to_string())));
                        }
                    }
                });
            }
            Item::Frame { color, .. } => {
                let cur = color.clone();
                ui.horizontal(|ui| {
                    ui.set_height(34.0);
                    ui.spacing_mut().item_spacing = vec2(5.0, 0.0);
                    for c in FRAME_COLORS {
                        if swatch(ui, dark, c, cur == c, 20.0).clicked() {
                            pick = Some(QuickPick::Frame(c.to_string()));
                        }
                    }
                });
            }
            Item::Text { color, .. } => {
                pick = self.ink_swatches(ui, color);
            }
            Item::PenStroke { color, .. } => {
                pick = self.ink_swatches(ui, color);
            }
            Item::Connector { stroke, .. } => {
                pick = self.ink_swatches(ui, stroke);
            }
            _ => return false,
        }
        if let Some(p) = pick {
            self.apply_quick_pick(&p);
        }
        true
    }

    /// Ink-color swatch row shared by text / pen / connector selections.
    fn ink_swatches(&mut self, ui: &mut egui::Ui, current: &str) -> Option<QuickPick> {
        let dark = self.dark;
        let mut pick = None;
        ui.horizontal(|ui| {
            ui.set_height(34.0);
            ui.spacing_mut().item_spacing = vec2(5.0, 0.0);
            for c in PEN_COLORS {
                if swatch(ui, dark, c, current == c, 20.0).clicked() {
                    pick = Some(QuickPick::Ink(c.to_string()));
                }
            }
        });
        pick
    }

    /// Apply a quick-pick: one undo checkpoint, recolor every selected
    /// item the palette applies to, and sync the matching tool default
    /// (Miro "the style sticks"). Skips the checkpoint entirely when the
    /// pick changes nothing.
    fn apply_quick_pick(&mut self, pick: &QuickPick) {
        let ids = self.ed.selection.clone();
        let will_change = ids.iter().any(|id| {
            let Some(item) = self.ed.doc.board.item(id) else {
                return false;
            };
            match (pick, item) {
                (
                    QuickPick::Sticky(c),
                    Item::Sticky {
                        color,
                        custom_color,
                        ..
                    },
                ) => *color != *c || custom_color.is_some(),
                (QuickPick::ShapeFill(f), Item::Shape { fill, .. }) => fill != f,
                (QuickPick::Ink(h), Item::Text { color, .. })
                | (QuickPick::Ink(h), Item::PenStroke { color, .. }) => color != h,
                (QuickPick::Ink(h), Item::Connector { stroke, .. }) => stroke != h,
                (QuickPick::Frame(h), Item::Frame { color, .. }) => color != h,
                _ => false,
            }
        });
        // tool defaults sync even on a no-op pick — the style still
        // "sticks" for the next item you draw
        match pick {
            QuickPick::Sticky(c) => {
                self.ed.sticky_color = *c;
                self.ed.sticky_custom = None;
            }
            QuickPick::ShapeFill(f) => self.ed.shape_fill = f.clone(),
            QuickPick::Ink(h) => {
                self.ed.pen_color = h.clone();
                self.ed.text_color = h.clone();
                self.ed.conn_color = h.clone();
            }
            QuickPick::Frame(h) => self.ed.frame_color = h.clone(),
        }
        if !will_change {
            return;
        }
        self.ed.checkpoint();
        for id in &ids {
            match (pick, self.ed.doc.board.item_mut(id)) {
                (
                    QuickPick::Sticky(c),
                    Some(Item::Sticky {
                        color,
                        custom_color,
                        ..
                    }),
                ) => {
                    *color = *c;
                    *custom_color = None;
                }
                (QuickPick::ShapeFill(f), Some(Item::Shape { fill, .. })) => {
                    *fill = f.clone()
                }
                (QuickPick::Ink(h), Some(Item::Text { color, .. }))
                | (QuickPick::Ink(h), Some(Item::PenStroke { color, .. })) => {
                    *color = h.clone()
                }
                (QuickPick::Ink(h), Some(Item::Connector { stroke, .. })) => {
                    *stroke = h.clone()
                }
                (QuickPick::Frame(h), Some(Item::Frame { color, .. })) => *color = h.clone(),
                _ => {}
            }
        }
        self.ed.dirty = true;
    }
}

// ---------------------------------------------------------------------------
// Dock widgets
// ---------------------------------------------------------------------------

fn tool_popup(response: &egui::Response, title: &str, contents: impl FnOnce(&mut egui::Ui)) {
    egui::Popup::from_toggle_button_response(response)
        .align(egui::RectAlign::TOP)
        .gap(14.0)
        .width(260.0)
        .frame(floating_frame().inner_margin(14))
        .layout(egui::Layout::top_down(egui::Align::Min))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(232.0);
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).size(16.0).color(txt(false)).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if hud_icon(ui, false, icons::X, "Close").clicked() {
                        ui.close();
                    }
                });
            });
            ui.separator();
            contents(ui);
        });
}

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

/// Accent ring drawn around the selected swatch.
fn swatch_ring(p: &egui::Painter, rect: egui::Rect, rad: f32, _dark: bool) {
    p.rect_stroke(
        rect.expand(1.5),
        egui::CornerRadius::same((rad + 2.0) as u8),
        Stroke::new(2.0_f32, ACCENT),
        egui::StrokeKind::Outside,
    );
}

/// Small color swatch used in tool flyouts, the inspector, and the
/// selection toolbar. `selected` draws an accent ring.
fn swatch(ui: &mut egui::Ui, dark: bool, hex: &str, selected: bool, size: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let p = ui.painter();
    let rad = size * 0.5;
    p.rect_filled(rect, rad, hex_to_color32(hex));
    p.rect_stroke(
        rect,
        rad,
        Stroke::new(1.0_f32, chrome_stroke(dark)),
        egui::StrokeKind::Inside,
    );
    if selected {
        swatch_ring(p, rect, rad, dark);
        let ink = hex_to_color32(hex);
        let check = if ink.intensity() > 0.56 { Color32::BLACK } else { Color32::WHITE };
        glyph(p, rect, icons::CHECK, size * 0.62, check);
    } else if resp.hovered() {
        p.circle_stroke(rect.center(), rad + 1.0, Stroke::new(1.0_f32, ACCENT));
    }
    resp.on_hover_text(hex)
}

/// "No fill" swatch — white chip with a red slash, Miro's empty-fill cell.
fn no_fill_swatch(ui: &mut egui::Ui, dark: bool, selected: bool, size: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let p = ui.painter();
    let rad = size * 0.5;
    let r = rect.shrink(1.0);
    p.rect_filled(r, rad, Color32::WHITE);
    p.rect_stroke(
        r,
        rad,
        Stroke::new(1.0_f32, chrome_stroke(dark)),
        egui::StrokeKind::Inside,
    );
    let d = size * 0.22;
    p.line_segment(
        [r.left_top() + vec2(d, d), r.right_bottom() - vec2(d, d)],
        Stroke::new(1.4_f32, Color32::from_rgb(220, 38, 38)),
    );
    if selected || resp.hovered() {
        swatch_ring(p, rect, rad, dark);
    }
    resp.on_hover_text("No fill")
}

/// One row of preset color swatches plus a custom-color picker — the
/// Miro style-picker pattern shared by tool flyouts and the inspector.
/// Returns `Some(Some(hex))` for a color pick, `Some(None)` when the
/// "no fill" cell was clicked (only offered with `allow_none`), `None`
/// when nothing changed.
fn color_picker_row(
    ui: &mut egui::Ui,
    dark: bool,
    presets: &[&str],
    current: Option<&str>,
    allow_none: bool,
    size: f32,
) -> Option<Option<String>> {
    let mut pick = None;
    ui.horizontal_wrapped(|ui| {
        let count = presets.len() + usize::from(allow_none);
        let size = size.min(((ui.available_width() - 26.0) / count as f32 - 5.0).floor().max(16.0));
        ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
        ui.spacing_mut().interact_size = vec2(23.0, 23.0);
        if allow_none && no_fill_swatch(ui, dark, current.is_none(), size).clicked() {
            pick = Some(None);
        }
        for c in presets {
            if swatch(ui, dark, c, current == Some(*c), size).clicked() {
                pick = Some(Some((*c).to_string()));
            }
        }
        // custom color — doubles as the "current color" chip, same
        // pattern as the pen flyout
        let mut col = current
            .map(hex_to_color32)
            .unwrap_or(Color32::from_rgb(100, 116, 139));
        let custom = egui::color_picker::color_edit_button_srgba(ui, &mut col, egui::color_picker::Alpha::Opaque);
        let contrast = if col.intensity() > 0.56 { Color32::BLACK } else { Color32::WHITE };
        glyph(ui.painter(), custom.rect, icons::PIPETTE, 14.0, contrast);
        if custom.on_hover_text("Custom color").changed() {
            pick = Some(Some(color32_to_hex(col)));
        }
    });
    pick
}

/// Row of stroke-width preset buttons (mini line previews). Returns the
/// picked width, if any.
fn width_row(ui: &mut egui::Ui, dark: bool, current: f64, widths: &[f64]) -> Option<f64> {
    let mut pick = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
        for w in widths {
            let (rect, resp) = ui.allocate_exact_size(vec2(41.0, 30.0), Sense::click());
            let active = (current - w).abs() < 0.01;
            let bg = island_bg(
                dark,
                active,
                resp.hovered() || resp.is_pointer_button_down_on(),
            );
            if bg != Color32::TRANSPARENT {
                ui.painter().rect_filled(rect, 6.0, bg);
            }
            let lw = (*w * 1.5).clamp(1.0, 17.0) as f32;
            ui.painter().line_segment(
                [
                    pos2(rect.left() + 7.0, rect.center().y),
                    pos2(rect.right() - 7.0, rect.center().y),
                ],
                Stroke::new(lw, txt_dim(dark)),
            );
            if resp.on_hover_text(format!("{w} px")).clicked() {
                pick = Some(*w);
            }
        }
    });
    pick
}

/// Labels for the `TEXT_SIZES` presets (S/M/L/XL/XXL).
const TEXT_SIZE_LABELS: [&str; 5] = ["S", "M", "L", "XL", "XXL"];

/// Small uppercase section header used inside flyouts and the inspector.
fn section_label(ui: &mut egui::Ui, dark: bool, text: &str) {
    ui.add_space(4.0);
    ui.label(
        RichText::new(text)
            .size(12.5)
            .strong()
            .color(txt_dim(dark)),
    );
}

/// Compact icon button for the floating selection toolbar.
fn sel_icon(ui: &mut egui::Ui, dark: bool, icon: &str, tip: &str) -> bool {
    let (rect, resp) = island_button(ui, dark, false);
    glyph(ui.painter(), rect.shrink(7.0), icon, 18.0, txt_dim(dark));
    resp.on_hover_text(tip).clicked()
}

/// Slim icon button for the bottom-right zoom HUD.
fn hud_icon(ui: &mut egui::Ui, dark: bool, icon: &str, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let p = ui.painter();
    let bg = island_bg(
        dark,
        false,
        resp.hovered() || resp.is_pointer_button_down_on(),
    );
    if bg != Color32::TRANSPARENT {
        p.rect_filled(rect, 8.0, bg);
    }
    glyph(p, rect, icon, 17.0, txt(dark));
    resp.on_hover_text(tip)
}

impl TuckbeamApp {
    fn tool_button(&mut self, ui: &mut egui::Ui, tool: Tool) {
        let active = self.ed.tool == tool;
        let (rect, resp) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::click());
        ui.painter().rect_filled(rect, 9.0, island_bg(false, active, resp.hovered()));
        let rect = rect.shrink(1.0);
        tool_icon(
            ui.painter(),
            rect.shrink(7.0),
            tool,
            tool_icon_color(tool, active, false),
        );
        let clicked = resp.clicked();
        resp.on_hover_text(format!("{}  ({})", tool.label(), tool.key_char()));
        if clicked {
            self.ed.tool = tool;
        }
    }

    /// Split tool button (Miro): the body activates the tool, the caret
    /// opens its style flyout. Returns (body, caret) responses.
    fn split_tool_button(
        &mut self,
        ui: &mut egui::Ui,
        tool: Tool,
    ) -> (egui::Response, egui::Response) {
        let active = self.ed.tool == tool;
        let color = tool_icon_color(tool, active, false);
        let (brect, bresp) = ui.allocate_exact_size(vec2(30.0, 38.0), Sense::click());
        let (crect, cresp) = ui.allocate_exact_size(vec2(14.0, 38.0), Sense::click());
        let p = ui.painter();
        let all = brect.union(crect);
        let hot = bresp.hovered() || cresp.hovered();
        p.rect_filled(all, 9.0, island_bg(false, active, hot));
        if cresp.hovered() {
            p.rect_filled(crect, 5.0, alpha(ACCENT, 32));
        }
        tool_icon(p, brect.translate(vec2(2.0, 0.0)), tool, color);
        let arrow = icons::CHEVRON_UP;
        glyph(p, crect, arrow, 11.0, if active { ACCENT } else { Color32::from_rgb(127, 131, 158) });
        let ink = match tool {
            Tool::Sticky => Some(self.ed.sticky_custom.as_deref().unwrap_or(self.ed.sticky_color.hex())),
            Tool::Text if active => Some(self.ed.text_color.as_str()),
            Tool::Connector if active => Some(self.ed.conn_color.as_str()),
            Tool::Frame => Some(self.ed.frame_color.as_str()),
            Tool::Pen if active => Some(self.ed.pen_color.as_str()),
            _ => None,
        };
        if let Some(hex) = ink {
            let center = brect.center_bottom() + vec2(2.0, -4.0);
            let bar = egui::Rect::from_center_size(center, vec2(13.0, 3.0));
            p.rect_filled(bar, 2.0, hex_to_color32(hex));

        }
        // The arrow selects the tool too, so the next canvas gesture uses the new style.
        if cresp.clicked() {
            self.ed.tool = tool;
        }
        if active && bresp.clicked() {
            egui::Popup::toggle_id(ui.ctx(), egui::Popup::default_response_id(&cresp));
        }
        (bresp, cresp)
    }

    /// Sticky tool: nib activates it; the caret opens a color flyout.
    /// The pick becomes the style for every new sticky note.
    fn sticky_button(&mut self, ui: &mut egui::Ui) {
        let (bresp, cresp) = self.split_tool_button(ui, Tool::Sticky);
        let bresp = bresp.on_hover_text(format!("Sticky  ({})", Tool::Sticky.key_char()));
        let cresp = cresp.on_hover_text("Sticky color");
        if bresp.clicked() {
            self.ed.tool = Tool::Sticky;
        }
        tool_popup(&cresp, self.ed.tool.label(), |ui| {
            section_label(ui, self.dark, "Color");
            let cur = self
                .ed
                .sticky_custom
                .clone()
                .unwrap_or_else(|| self.ed.sticky_color.hex().to_string());
            if let Some(Some(hex)) = color_picker_row(
                ui,
                self.dark,
                &StickyColor::ALL.map(|c| c.hex()),
                Some(&cur),
                false,
                24.0,
            ) {
                if let Some(c) = StickyColor::ALL.iter().find(|c| c.hex() == hex) {
                    self.ed.sticky_color = *c;
                    self.ed.sticky_custom = None;
                } else {
                    self.ed.sticky_custom = Some(hex);
                }
            }
        });
    }

    /// Text tool: flyout picks the style for new text boxes — font,
    /// size preset, and color (Miro keeps the last-used text style).
    fn text_button(&mut self, ui: &mut egui::Ui) {
        let (bresp, cresp) = self.split_tool_button(ui, Tool::Text);
        let bresp = bresp.on_hover_text(format!("Text  ({})", Tool::Text.key_char()));
        let cresp = cresp.on_hover_text("Text style");
        if bresp.clicked() {
            self.ed.tool = Tool::Text;
        }
        tool_popup(&cresp, self.ed.tool.label(), |ui| {
            ui.set_min_width(190.0);
            section_label(ui, self.dark, "Font");
            ui.horizontal(|ui| {
                for (label, val) in [("Handwriting", "handwriting"), ("Sans", "")] {
                    let active = self.ed.text_font == val;
                    if ui
                        .selectable_label(active, label)
                        .on_hover_text(if val.is_empty() {
                            "Default font"
                        } else {
                            "Handwritten font"
                        })
                        .clicked()
                    {
                        self.ed.text_font = val.into();
                    }
                }
            });
            section_label(ui, self.dark, "Size");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                for (i, s) in TEXT_SIZES.iter().enumerate() {
                    let active = (self.ed.text_size - s).abs() < 0.5;
                    let (rect, resp) = ui.allocate_exact_size(vec2(34.0, 24.0), Sense::click());
                    let bg = island_bg(
                        self.dark,
                        active,
                        resp.hovered() || resp.is_pointer_button_down_on(),
                    );
                    if bg != Color32::TRANSPARENT {
                        ui.painter().rect_filled(rect, 6.0, bg);
                    }
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        TEXT_SIZE_LABELS[i],
                        egui::FontId::proportional(11.5),
                        if active {
                            txt(self.dark)
                        } else {
                            txt_dim(self.dark)
                        },
                    );
                    if resp.clicked() {
                        self.ed.text_size = *s;
                    }
                }
            });
            section_label(ui, self.dark, "Color");
            let cur = self.ed.text_color.clone();
            if let Some(Some(hex)) =
                color_picker_row(ui, self.dark, &TEXT_COLORS, Some(&cur), false, 22.0)
            {
                self.ed.text_color = hex;
            }
        });
    }

    /// Connector tool: flyout picks arrowheads, stroke color, and width
    /// for new connection lines.
    fn connector_button(&mut self, ui: &mut egui::Ui) {
        let (bresp, cresp) = self.split_tool_button(ui, Tool::Connector);
        let bresp = bresp.on_hover_text(format!("Connector  ({})", Tool::Connector.key_char()));
        let cresp = cresp.on_hover_text("Connector style");
        if bresp.clicked() {
            self.ed.tool = Tool::Connector;
        }
        tool_popup(&cresp, self.ed.tool.label(), |ui| {
            section_label(ui, self.dark, "Arrows");
            ui.horizontal(|ui| {
                for (label, start, end) in [("Line", false, false), ("←", true, false), ("→", false, true), ("↔", true, true)] {
                    let selected = (self.ed.conn_arrow_start, self.ed.conn_arrow_end) == (start, end);
                    if ui.selectable_label(selected, label).clicked() {
                        self.ed.conn_arrow_start = start;
                        self.ed.conn_arrow_end = end;
                    }
                }
            });
            section_label(ui, self.dark, "Color");
            let cur = self.ed.conn_color.clone();
            if let Some(Some(hex)) =
                color_picker_row(ui, self.dark, &PEN_COLORS, Some(&cur), false, 22.0)
            {
                self.ed.conn_color = hex;
            }
            section_label(ui, self.dark, "Width");
            if let Some(w) = width_row(ui, self.dark, self.ed.conn_width, &LINE_WIDTHS) {
                self.ed.conn_width = w;
            }
        });
    }

    fn frame_button(&mut self, ui: &mut egui::Ui) {
        let (body, arrow) = self.split_tool_button(ui, Tool::Frame);
        if body.on_hover_text("Frame  (F) • Click to place or drag to size").clicked() {
            self.ed.tool = Tool::Frame;
        }
        let arrow = arrow.on_hover_text("Frame layout and color");
        tool_popup(&arrow, "New frame", |ui| {
            frames::presets(ui, &mut self.ed.frame_ratio);
            section_label(ui, false, "Accent color");
            let cur = self.ed.frame_color.clone();
            if let Some(Some(hex)) =
                color_picker_row(ui, self.dark, &FRAME_COLORS, Some(&cur), false, 22.0)
            {
                self.ed.frame_color = hex;
            }
        });
    }

    fn shapes_button(&mut self, ui: &mut egui::Ui) {
        const SHAPES: [Tool; 4] = [Tool::Rect, Tool::Ellipse, Tool::Diamond, Tool::Triangle];
        if SHAPES.contains(&self.ed.tool) {
            self.last_shape = self.ed.tool;
        }
        let (body, arrow) = self.split_tool_button(ui, self.last_shape);
        if body.on_hover_text(format!("{} • Click or drag to draw", self.last_shape.label())).clicked() {
            self.ed.tool = self.last_shape;
        }
        let arrow = arrow.on_hover_text("Choose shape and style");
        tool_popup(&arrow, "Shapes", |ui| {
            for row in SHAPES.chunks(2) {
                ui.horizontal(|ui| {
                    for &t in row {
                        if self.shape_menu_item(ui, t) {
                            self.ed.tool = t;
                            self.last_shape = t;
                        }
                    }
                });
            }
            ui.separator();
            section_label(ui, self.dark, "Fill");
            let cur_fill = self.ed.shape_fill.clone();
            if let Some(pick) = color_picker_row(
                ui,
                self.dark,
                &SHAPE_FILLS,
                cur_fill.as_deref(),
                true,
                20.0,
            ) {
                self.ed.shape_fill = pick;
            }
            section_label(ui, self.dark, "Outline");
            let cur_stroke = self.ed.shape_stroke.clone();
            if let Some(Some(hex)) = color_picker_row(
                ui,
                self.dark,
                &PEN_COLORS,
                Some(&cur_stroke),
                false,
                20.0,
            ) {
                self.ed.shape_stroke = hex;
            }
            if let Some(w) = width_row(ui, self.dark, self.ed.shape_width, &LINE_WIDTHS) {
                self.ed.shape_width = w;
            }
        });

    }

    /// One row inside the shapes flyout: tool icon + label, accent bar
    /// on the currently active shape.
    fn shape_menu_item(&mut self, ui: &mut egui::Ui, tool: Tool) -> bool {
        let is_active = self.ed.tool == tool;
        let (rect, resp) = ui.allocate_exact_size(vec2(113.0, 34.0), Sense::click());
        let p = ui.painter();
        p.rect_filled(rect, 8.0, if is_active || resp.hovered() {
            island_bg(false, is_active, resp.hovered())
        } else { field_bg(false) });
        let color = if is_active {
            txt(self.dark)
        } else {
            txt_dim(self.dark)
        };
        let resp = resp.on_hover_text(format!("{}  {}", tool.label(), tool.key_char()));
        let icon_color = tool_accent(tool).unwrap_or(color);
        tool_icon(
            p,
            egui::Rect::from_min_max(rect.min + vec2(9.0, 8.0), rect.min + vec2(24.0, 26.0)),
            tool,
            icon_color,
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

    /// Emoji tool: nib activates it; the caret opens a picker flyout.
    /// Clicking the canvas drops the chosen emoji as a PNG media item.
    /// The flyout renders each preset once and caches the
    /// resulting textures (egui can't draw color emoji glyphs itself).
    fn emoji_button(&mut self, ui: &mut egui::Ui) {
        let (bresp, cresp) = self.split_tool_button(ui, Tool::Emoji);
        let bresp = bresp.on_hover_text(format!("Emoji  ({})", Tool::Emoji.key_char()));
        let cresp = cresp.on_hover_text("Choose emoji");
        if bresp.clicked() {
            self.ed.tool = Tool::Emoji;
        }
        tool_popup(&cresp, self.ed.tool.label(), |ui| {
            egui::Grid::new("emoji_grid")
                .num_columns(6)
                .spacing(vec2(2.0, 2.0))
                .show(ui, |ui| {
                    for (index, e) in emoji::EMOJIS.iter().enumerate() {
                        if index > 0 && index % 6 == 0 { ui.end_row(); }
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                        let bg = island_bg(false, self.ed.emoji == *e, resp.hovered());
                        ui.painter().rect_filled(rect, 8.0, bg);
                        if let Some(tex) = self.emoji_icon(ui.ctx(), e) {
                            ui.painter().image(
                                tex.id(),
                                rect.shrink(3.0),
                                egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        }

                        if resp.clicked() {
                            self.ed.emoji = e.to_string();
                            self.ed.tool = Tool::Emoji;
                            ui.close();
                        }
                    }
                });
        });
    }

    /// Rasterized emoji icon for the picker flyout, cached per emoji.
    fn emoji_icon(
        &mut self,
        ctx: &egui::Context,
        emoji_str: &str,
    ) -> Option<egui::TextureHandle> {
        if let Some(t) = self.emoji_icons.get(emoji_str) {
            return Some(t.clone());
        }
        let (w, h, rgba) = emoji::emoji_rgba(emoji_str, 96)?;
        let img = egui::ColorImage::from_rgba_unmultiplied(
            [w as usize, h as usize],
            &rgba,
        );
        let tex = ctx.load_texture(
            format!("emoji:{emoji_str}"),
            img,
            egui::TextureOptions::LINEAR,
        );
        self.emoji_icons.insert(emoji_str.to_string(), tex.clone());
        Some(tex)
    }

    /// Pen tool: clicking the nib activates it; the caret opens a style
    /// flyout (Miro pen) with color swatches and thickness presets. The
    /// chosen style applies to every stroke until changed.
    fn pen_button(&mut self, ui: &mut egui::Ui) {
        let (bresp, cresp) = self.split_tool_button(ui, Tool::Pen);
        let bresp = bresp.on_hover_text(format!("Pen  ({})", Tool::Pen.key_char()));
        let cresp = cresp.on_hover_text("Pen style");
        if bresp.clicked() {
            self.ed.tool = Tool::Pen;
        }
        tool_popup(&cresp, self.ed.tool.label(), |ui| {
            ui.set_min_width(190.0);
            let mut hi = self.ed.pen_opacity < 0.99;
            ui.horizontal(|ui| {
                ui.selectable_value(&mut hi, false, "Pen");
                ui.selectable_value(&mut hi, true, "Highlighter");
            });
            if hi != (self.ed.pen_opacity < 0.99) {
                self.ed.pen_opacity = if hi { 0.35 } else { 1.0 };
            }
            section_label(ui, false, "Ink");
            if let Some(Some(hex)) = color_picker_row(ui, false, &PEN_COLORS, Some(&self.ed.pen_color), false, 22.0) {
                self.ed.pen_color = hex;
            }
            section_label(ui, false, "Thickness");
            if let Some(w) = width_row(ui, false, self.ed.pen_width, &[1.0, 2.0, 4.0, 8.0, 16.0]) {
                self.ed.pen_width = w;
            }
            let (r, _) = ui.allocate_exact_size(vec2(232.0, 40.0), Sense::hover());
            ui.painter().rect_filled(r, 8.0, field_bg(false));
            let points = (0..56).map(|i| {
                let t = i as f32 / 55.0;
                r.left_center() + vec2(16.0 + t * 200.0, (t * 10.0).sin() * 6.0)
            }).collect();
            let ink = alpha(hex_to_color32(&self.ed.pen_color), (self.ed.pen_opacity * 255.0) as u8);
            ui.painter().add(egui::Shape::line(points, Stroke::new(self.ed.pen_width as f32, ink)));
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

    /// Miro-style zoom cluster floating at the bottom-right: zoom out,
    /// percentage (click = 100%), zoom in, and fit-to-content.
    fn zoom_hud(&mut self, ctx: &egui::Context) {
        let mut rect = None;
        egui::Area::new(egui::Id::new("zoom_hud"))
            .order(egui::Order::Middle)
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-16.0, if ctx.available_rect().width() < 1100.0 { -80.0 } else { -16.0 }))
            .show(ctx, |ui| {
                let resp = floating_frame().inner_margin(5)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                            if hud_icon(
                                ui,
                                self.dark,
                                icons::MINUS,
                                "Zoom out  (Ctrl+-)",
                            )
                            .clicked()
                            {
                                zoom_toolbar(&mut self.ed, 1.0 / 1.2);
                            }
                            // percentage readout — click resets to 100%
                            let (r, resp) =
                                ui.allocate_exact_size(vec2(46.0, 30.0), Sense::click());
                            let hot = resp.hovered() || resp.is_pointer_button_down_on();
                            if hot {
                                let bg = if self.dark {
                                    Color32::from_white_alpha(20)
                                } else {
                                    Color32::from_black_alpha(14)
                                };
                                ui.painter().rect_filled(r, 8.0, bg);
                            }
                            ui.painter().text(
                                r.center(),
                                egui::Align2::CENTER_CENTER,
                                self.ed.zoom_pct(),
                                egui::FontId::proportional(11.5),
                                txt_dim(self.dark),
                            );
                            if resp
                                .on_hover_text("Reset zoom to 100%")
                                .clicked()
                            {
                                let z = self.ed.cam.zoom;
                                if z > 0.0 {
                                    zoom_toolbar(&mut self.ed, 1.0 / z);
                                }
                            }
                            if hud_icon(
                                ui,
                                self.dark,
                                icons::PLUS,
                                "Zoom in  (Ctrl+=)",
                            )
                            .clicked()
                            {
                                zoom_toolbar(&mut self.ed, 1.2);
                            }
                            ui.add_space(2.0);
                            let (sep, _) =
                                ui.allocate_exact_size(vec2(1.0, 18.0), Sense::hover());
                            ui.painter().vline(
                                sep.center().x,
                                sep.y_range(),
                                Stroke::new(1.0_f32, chrome_stroke(self.dark)),
                            );
                            ui.add_space(2.0);
                            if hud_icon(
                                ui,
                                self.dark,
                                icons::SCAN,
                                "Zoom to fit  (Ctrl+0)",
                            )
                            .clicked()
                            {
                                self.ed.zoom_to_fit();
                            }
                        });
                    });
                rect = Some(resp.response.rect);
            });
        if let Some(r) = rect {
            self.ed.add_floating_rect(r);
        }
    }
}

// ---------------------------------------------------------------------------
// Icons
// ---------------------------------------------------------------------------

/// Isolate Lucide's private-use characters from text and fallback fonts.
fn glyph(p: &egui::Painter, r: egui::Rect, icon: &str, size: f32, c: Color32) {
    let font = egui::FontId::new(size, egui::FontFamily::Name("lucide".into()));
    p.text(r.center(), egui::Align2::CENTER_CENTER, icon, font, c);
}

fn tool_icon(p: &egui::Painter, r: egui::Rect, tool: Tool, c: Color32) {
    use crate::icons as ic;
    let icon = match tool {
        Tool::Select => ic::MOUSE_POINTER_2,
        Tool::Hand => ic::HAND,
        Tool::Sticky => ic::STICKY_NOTE,
        Tool::Rect => ic::SQUARE,
        Tool::Ellipse => ic::CIRCLE,
        Tool::Diamond => ic::DIAMOND,
        Tool::Triangle => ic::TRIANGLE,
        Tool::Text => ic::TYPE,
        Tool::Connector => ic::MOVE_UP_RIGHT,
        Tool::Pen => ic::PENCIL,
        Tool::Eraser => ic::ERASER,
        Tool::Frame => ic::FRAME,
        Tool::Comment => ic::MESSAGE_SQUARE,
        Tool::Emoji => ic::SMILE,
    };
    glyph(p, r, icon, 20.0, c);
}

fn history_icon(p: &egui::Painter, r: egui::Rect, undo: bool, c: Color32) {
    use crate::icons as ic;
    glyph(
        p,
        r,
        if undo {
            ic::UNDO_2
        } else {
            ic::REDO_2
        },
        19.0,
        c,
    );
}

// ---------------------------------------------------------------------------
// Inspector content (selection properties)
// ---------------------------------------------------------------------------

impl TuckbeamApp {
    fn props_content(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
            glyph(ui.painter(), r, icons::SETTINGS_2, 18.0, ACCENT);
            let title = match self.ed.selection.as_slice() {
                [id] => match self.ed.doc.board.item(id) {
                    Some(Item::Sticky { .. }) => "Sticky note",
                    Some(Item::Text { .. }) => "Text",
                    Some(Item::Shape { .. }) => "Shape",
                    Some(Item::Connector { .. }) => "Connector",
                    Some(Item::PenStroke { .. }) => "Drawing",
                    Some(Item::Frame { .. }) => "Frame",
                    Some(Item::Group { .. }) => "Group",
                    Some(Item::Media { .. }) => "Media",
                    Some(Item::Comment { .. }) => "Discussion",
                    Some(Item::Link { .. }) => "Link",
                    _ => "Properties",
                },
                _ => "Selection",
            };
            ui.label(RichText::new(title).size(16.0).strong().color(txt(self.dark)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if hud_icon(ui, false, icons::X, "Hide properties").clicked() {
                    self.inspector_hidden = true;
                }
            });
        });
        ui.add_space(4.0);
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
                    section_label(ui, self.dark, "Color");
                    let cur = custom_color
                        .clone()
                        .unwrap_or_else(|| color.hex().to_string());
                    if let Some(Some(hex)) = color_picker_row(
                        ui,
                        self.dark,
                        &StickyColor::ALL.map(|c| c.hex()),
                        Some(&cur),
                        false,
                        24.0,
                    ) {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        // a preset hex normalizes back to the enum;
                        // anything else becomes the custom fill
                        match StickyColor::ALL.iter().find(|c| c.hex() == hex) {
                            Some(c) => {
                                self.ed.sticky_color = *c;
                                self.ed.sticky_custom = None;
                                if let Some(Item::Sticky {
                                    color: slot,
                                    custom_color: cc,
                                    ..
                                }) = self.ed.doc.board.item_mut(&id)
                                {
                                    *slot = *c;
                                    *cc = None;
                                }
                            }
                            None => {
                                self.ed.sticky_custom = Some(hex.clone());
                                if let Some(Item::Sticky {
                                    custom_color: slot, ..
                                }) = self.ed.doc.board.item_mut(&id)
                                {
                                    *slot = Some(hex);
                                }
                            }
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
                    ui.label(
                        RichText::new(format!("Shape · {}", kind.label()))
                            .weak()
                            .small(),
                    );
                    section_label(ui, self.dark, "Fill");
                    let cur_fill = fill.clone();
                    if let Some(pick) = color_picker_row(
                        ui,
                        self.dark,
                        &SHAPE_FILLS,
                        cur_fill.as_deref(),
                        true,
                        22.0,
                    ) {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        self.ed.shape_fill = pick.clone();
                        if let Some(Item::Shape { fill: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = pick;
                        }
                    }
                    section_label(ui, self.dark, "Stroke");
                    let cur_stroke = stroke.clone();
                    if let Some(Some(hex)) = color_picker_row(
                        ui,
                        self.dark,
                        &PEN_COLORS,
                        Some(&cur_stroke),
                        false,
                        22.0,
                    ) {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        self.ed.shape_stroke = hex.clone();
                        if let Some(Item::Shape { stroke: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = hex;
                        }
                    }
                    section_label(ui, self.dark, "Width");
                    if let Some(w) = width_row(ui, self.dark, *stroke_width, &LINE_WIDTHS) {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        self.ed.shape_width = w;
                        if let Some(Item::Shape {
                            stroke_width: slot, ..
                        }) = self.ed.doc.board.item_mut(&id)
                        {
                            *slot = w;
                        }
                    }
                    let mut sw = *stroke_width;
                    if ui.add(egui::Slider::new(&mut sw, 0.5..=12.0)).changed() {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        self.ed.shape_width = sw;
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
                    font_size,
                    color,
                    font_family,
                    ..
                } => {
                    section_label(ui, self.dark, "Font");
                    let mut ff = font_family.clone();
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ff, "handwriting".into(), "Handwriting");
                        ui.selectable_value(&mut ff, String::new(), "Sans");
                    });
                    if &ff != font_family {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        self.ed.text_font = ff.clone();
                        if let Some(Item::Text {
                            font_family: slot, ..
                        }) = self.ed.doc.board.item_mut(&id)
                        {
                            *slot = ff;
                        }
                        input::refit_text_height(ui, &mut self.ed, &id);
                    }
                    section_label(ui, self.dark, "Size");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                        for (i, s) in TEXT_SIZES.iter().enumerate() {
                            let active = (*font_size - s).abs() < 0.5;
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(34.0, 24.0), Sense::click());
                            let bg = island_bg(
                                self.dark,
                                active,
                                resp.hovered() || resp.is_pointer_button_down_on(),
                            );
                            if bg != Color32::TRANSPARENT {
                                ui.painter().rect_filled(rect, 6.0, bg);
                            }
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                TEXT_SIZE_LABELS[i],
                                egui::FontId::proportional(11.5),
                                if active {
                                    txt(self.dark)
                                } else {
                                    txt_dim(self.dark)
                                },
                            );
                            if resp.clicked() {
                                prop_touch(&mut self.ed, &mut self.props_dirty);
                                self.ed.text_size = *s;
                                if let Some(Item::Text {
                                    font_size: slot, ..
                                }) = self.ed.doc.board.item_mut(&id)
                                {
                                    *slot = *s;
                                }
                                input::refit_text_height(ui, &mut self.ed, &id);
                            }
                        }
                    });
                    let mut fs = *font_size;
                    if ui.add(egui::Slider::new(&mut fs, 8.0..=200.0)).changed() {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        self.ed.text_size = fs;
                        if let Some(Item::Text {
                            font_size: slot, ..
                        }) = self.ed.doc.board.item_mut(&id)
                        {
                            *slot = fs;
                        }
                        input::refit_text_height(ui, &mut self.ed, &id);
                    }
                    section_label(ui, self.dark, "Color");
                    let cur = color.clone();
                    if let Some(Some(hex)) = color_picker_row(
                        ui,
                        self.dark,
                        &TEXT_COLORS,
                        Some(&cur),
                        false,
                        22.0,
                    ) {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        self.ed.text_color = hex.clone();
                        if let Some(Item::Text { color: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = hex;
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
                    section_label(ui, self.dark, "Arrows");
                    ui.horizontal(|ui| {
                        let mut s = *arrow_start;
                        if ui.checkbox(&mut s, "Start").changed() {
                            prop_touch(&mut self.ed, &mut self.props_dirty);
                            self.ed.conn_arrow_start = s;
                            if let Some(Item::Connector {
                                arrow_start: slot, ..
                            }) = self.ed.doc.board.item_mut(&id)
                            {
                                *slot = s;
                            }
                        }
                        let mut e = *arrow_end;
                        if ui.checkbox(&mut e, "End").changed() {
                            prop_touch(&mut self.ed, &mut self.props_dirty);
                            self.ed.conn_arrow_end = e;
                            if let Some(Item::Connector {
                                arrow_end: slot, ..
                            }) = self.ed.doc.board.item_mut(&id)
                            {
                                *slot = e;
                            }
                        }
                    });
                    section_label(ui, self.dark, "Stroke");
                    let cur = stroke.clone();
                    if let Some(Some(hex)) = color_picker_row(
                        ui,
                        self.dark,
                        &PEN_COLORS,
                        Some(&cur),
                        false,
                        22.0,
                    ) {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        self.ed.conn_color = hex.clone();
                        if let Some(Item::Connector { stroke: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = hex;
                        }
                    }
                    section_label(ui, self.dark, "Width");
                    if let Some(w) = width_row(ui, self.dark, *stroke_width, &LINE_WIDTHS) {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        self.ed.conn_width = w;
                        if let Some(Item::Connector {
                            stroke_width: slot, ..
                        }) = self.ed.doc.board.item_mut(&id)
                        {
                            *slot = w;
                        }
                    }
                    let mut sw = *stroke_width;
                    if ui.add(egui::Slider::new(&mut sw, 0.5..=12.0)).changed() {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        self.ed.conn_width = sw;
                        if let Some(Item::Connector {
                            stroke_width: slot, ..
                        }) = self.ed.doc.board.item_mut(&id)
                        {
                            *slot = sw;
                        }
                    }
                }
                Item::PenStroke {
                    color,
                    width,
                    opacity,
                    ..
                } => {
                    section_label(ui, self.dark, "Color");
                    let cur = color.clone();
                    if let Some(Some(hex)) = color_picker_row(
                        ui,
                        self.dark,
                        &PEN_COLORS,
                        Some(&cur),
                        false,
                        22.0,
                    ) {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        self.ed.pen_color = hex.clone();
                        if let Some(Item::PenStroke { color: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = hex;
                        }
                    }
                    section_label(ui, self.dark, "Width");
                    if let Some(w) = width_row(ui, self.dark, *width, &PEN_WIDTHS) {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        self.ed.pen_width = w;
                        if let Some(Item::PenStroke { width: slot, widths, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            let ratio = w / slot.max(0.01);
                            for sample in widths { *sample *= ratio; }
                            *slot = w;
                        }
                    }
                    let mut w = *width;
                    if ui.add(egui::Slider::new(&mut w, 0.5..=40.0)).changed() {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        self.ed.pen_width = w;
                        if let Some(Item::PenStroke { width: slot, widths, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            let ratio = w / slot.max(0.01);
                            for sample in widths { *sample *= ratio; }
                            *slot = w;
                        }
                    }
                    section_label(ui, self.dark, "Opacity");
                    let mut o = *opacity;
                    ui.horizontal(|ui| {
                        ui.add(egui::Slider::new(&mut o, 0.05..=1.0).show_value(false));
                        ui.label(RichText::new(format!("{}%", (o * 100.0).round() as i32)).weak());
                    });
                    if o != *opacity {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        self.ed.pen_opacity = o;
                        if let Some(Item::PenStroke { opacity: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = o;
                        }
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Pen").clicked() {
                            prop_touch(&mut self.ed, &mut self.props_dirty);
                            self.ed.pen_opacity = 1.0;
                            if let Some(Item::PenStroke { opacity: slot, .. }) =
                                self.ed.doc.board.item_mut(&id)
                            {
                                *slot = 1.0;
                            }
                        }
                        if ui.button("Highlighter").clicked() {
                            prop_touch(&mut self.ed, &mut self.props_dirty);
                            self.ed.pen_opacity = 0.35;
                            if let Some(Item::PenStroke { opacity: slot, .. }) =
                                self.ed.doc.board.item_mut(&id)
                            {
                                *slot = 0.35;
                            }
                        }
                    });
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
                Item::Frame { name, color, ratio, rect, .. } => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{:.0} × {:.0} px", rect.w, rect.h)).color(txt_dim(false)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if hud_icon(ui, false, icons::FOCUS, "Fit frame in view").clicked() {
                                self.ed.zoom_to_world_rect(*rect, rect.w.max(rect.h) * 0.18);
                                self.inspector_hidden = true;
                            }
                        });
                    });
                    section_label(ui, false, "Frame name");
                    let mut n = name.clone();
                    let field = ui.add_sized([250.0, 32.0], egui::TextEdit::singleline(&mut n).hint_text("Untitled"));
                    if field.gained_focus() { self.props_dirty = false; }
                    if field.changed() {
                        prop_touch(&mut self.ed, &mut self.props_dirty);
                        if let Some(Item::Frame { name: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = n.clone();
                        }
                    }
                    section_label(ui, self.dark, "Color");
                    let cur = color.clone();
                    if let Some(Some(hex)) = color_picker_row(
                        ui,
                        self.dark,
                        &FRAME_COLORS,
                        Some(&cur),
                        false,
                        22.0,
                    ) {
                        self.ed.checkpoint();
                        self.ed.dirty = true;
                        self.props_dirty = false;
                        self.ed.frame_color = hex.clone();
                        if let Some(Item::Frame { color: slot, .. }) =
                            self.ed.doc.board.item_mut(&id)
                        {
                            *slot = hex;
                        }
                    }
                    section_label(ui, false, "Aspect ratio");
                    let mut next = *ratio;
                    if frames::presets(ui, &mut next) {
                        self.ed.checkpoint();
                        self.ed.dirty = true;
                        self.props_dirty = false;
                        if let Some(Item::Frame { rect: fr, ratio: slot, .. }) = self.ed.doc.board.item_mut(&id) {
                            *slot = next;
                            if let Some(rv) = next {
                                let h = fr.w / rv;
                                fr.y += (fr.h - h) * 0.5;
                                fr.h = h;
                            }
                        }
                    }
                    ui.add_space(4.0);
                    if ui.add_sized([250.0, 32.0], egui::Button::new("Select contents")).clicked() {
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
            if ui.button(RichText::new("Delete").color(Color32::from_rgb(198, 47, 73))).clicked() {
                self.ed.delete_selection();
            }
        });
        section_label(ui, false, "Layer order");
        egui::Grid::new("layer_order").num_columns(2).spacing(vec2(6.0, 5.0)).show(ui, |ui| {
            for (i, label) in ["Bring to front", "Send to back", "Move forward", "Move backward"].iter().enumerate() {
                if ui.add_sized([118.0, 30.0], egui::Button::new(*label)).clicked() {
                    match i {
                        0 => self.ed.bring_to_front(),
                        1 => self.ed.send_to_back(),
                        _ => self.ed.z_step(i == 2),
                    }
                }
                if i == 1 { ui.end_row(); }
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
                points,
                color,
                width,
                opacity,
                ..
            } => {
                if points.len() >= 2 {
                    let c = hex_to_color32(color);
                    out.push(Prim::Path {
                        pts: points.clone(),
                        color: Color32::from_rgba_unmultiplied(
                            c.r(),
                            c.g(),
                            c.b(),
                            (c.a() as f64 * opacity.clamp(0.0, 1.0)) as u8,
                        ),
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
fn edit_overlay(ui: &mut egui::Ui, ed: &mut Editor, dark: bool, save: bool) {
    let Some(t) = ed.edit.clone() else { return };
    let Some(item) = ed.doc.board.item(&t.id).cloned() else {
        ed.edit = None;
        return;
    };
    let canvas = ed.canvas_rect().unwrap_or(ui.max_rect());
    let world_rect = item.rect();
    let table = ed.doc.board.table_for(&t.id);
    let cell = table.is_some();
    if let Some((group, members)) = table {
        let (tab, enter, back) = ui.input(|i| (
            i.key_pressed(egui::Key::Tab), i.key_pressed(egui::Key::Enter), i.modifiers.shift,
        ));
        if tab || enter {
            let board = &ed.doc.board;
            let step = if tab { 1 } else {
                members.iter().filter(|id| board.item(id).is_some_and(|it| {
                    (it.rect().y - world_rect.y).abs() < 0.01
                })).count()
            };
            let next = members.iter().position(|id| id == &t.id)
                .and_then(|i| if back { i.checked_sub(step) } else { Some(i + step) })
                .and_then(|i| members.get(i)).cloned();
            let group = group.clone();
            ed.commit_edit();
            if let Some(next) = next {
                ed.edit_cell(group, next);
            }
            ui.ctx().request_repaint();
            return;
        }
    }

    let (base_fs, multiline, font_family) = match t.kind {
        EditKind::Sticky => (
            sticky_font_size(world_rect.h),
            true,
            Some("handwriting".into()),
        ),
        EditKind::Text => {
            let (fs, ff) = match &item {
                Item::Text { font_size, font_family, .. } => (*font_size, Some(font_family.clone())),
                _ => (28.0, Some("handwriting".into())),
            };
            (fs, true, ff)
        }
        EditKind::FrameName => (14.0, false, None),
        EditKind::ShapeText if cell => (15.0, false, None),
        EditKind::ShapeText => (18.0, true, Some("handwriting".into())),
        EditKind::Comment => (14.0, false, None),
    };
    let font = if matches!(t.kind, EditKind::FrameName) {
        egui::FontId::proportional(14.0)
    } else if font_family.as_deref() == Some("handwriting") {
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
            let frame = ed.cam.to_screen_rect(world_rect, canvas.min);
            let tab = frames::title_rect(frame, &ed.edit_text);
            let w = (tab.width() - 32.0).max(148.0);
            let x = (tab.left() + 25.0).clamp(canvas.left() + 5.0, canvas.right() - w - 5.0);
            let y = (tab.top() + 2.0).clamp(canvas.top() + 70.0, canvas.bottom() - 30.0);
            let field = egui::Rect::from_min_size(pos2(x, y), vec2(w, 24.0));
            ui.painter().rect_filled(field.expand(2.0), 6.0, Color32::WHITE);
            ui.painter().rect_stroke(field.expand(2.0), 6.0, Stroke::new(1.5_f32, ACCENT), egui::StrokeKind::Inside);
            field
        }
        EditKind::ShapeText if cell => {
            let r = ed.cam.to_screen_rect(world_rect, canvas.min);
            ui.painter().rect_filled(r, 0.0, Color32::WHITE);
            ui.painter().rect_stroke(r, 0.0, Stroke::new(2.0_f32, ACCENT), egui::StrokeKind::Inside);
            let z = ed.cam.zoom as f32;
            egui::Rect::from_center_size(r.center(), vec2((r.width() - 16.0 * z).max(1.0), 24.0 * z))
        }
        EditKind::ShapeText => ed.cam.to_screen_rect(world_rect, canvas.min).expand(4.0),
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
    // Match the committed rendering's ink: sticky notes keep their dark
    // text on the colored note, text/shape items use their own color,
    // and canvas chrome (frame names, comments) follows the theme.
    let edit_ink = match t.kind {
        EditKind::Sticky => Color32::from_rgb(41, 37, 36),
        EditKind::Text => match &item {
            Item::Text { color, .. } => {
                Color32::from_hex(color).unwrap_or_else(|_| paint::canvas_ink(dark))
            }
            _ => paint::canvas_ink(dark),
        },
        EditKind::ShapeText if cell => Color32::from_rgb(30, 41, 59),
        EditKind::ShapeText => match &item {
            Item::Shape { stroke, .. } => {
                Color32::from_hex(stroke).unwrap_or_else(|_| paint::canvas_ink(dark))
            }
            _ => paint::canvas_ink(dark),
        },
        EditKind::FrameName | EditKind::Comment => paint::canvas_ink(dark),
    };
    let widget = if cell { widget.id_source(("table_cell", &t.id)).clip_text(true) } else { widget };
    let resp = ui.put(
        sr,
        widget
            .font(font)
            .text_color(edit_ink)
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
    } else if save || resp.lost_focus() || (!multiline && enter) || (multiline && ctrl_enter) {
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
    fonts.font_data.insert("lucide".into(), std::sync::Arc::new(
        egui::FontData::from_static(include_bytes!("../assets/lucide/lucide.ttf"))
    ));
    fonts.families.insert(egui::FontFamily::Name("lucide".into()), vec!["lucide".into()]);
    // Phosphor icons as a fallback font — glyphs only render where the
    // primary font has no coverage, so text is unaffected
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);
}

fn visuals(dark: bool) -> egui::Visuals {
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = if dark { Color32::from_rgb(23, 22, 39) } else { Color32::from_rgb(247, 247, 254) };
    v.window_fill = chrome(dark);
    v.extreme_bg_color = if dark { Color32::from_rgb(19, 18, 36) } else { Color32::from_rgb(233, 233, 248) };
    v.faint_bg_color = field_bg(dark);
    v.text_edit_bg_color = Some(v.panel_fill);
    v.code_bg_color = v.panel_fill;
    v.window_corner_radius = egui::CornerRadius::same(14);
    v.menu_corner_radius = egui::CornerRadius::same(12);
    v.window_stroke = Stroke::new(1.0_f32, chrome_stroke(dark));
    v.popup_shadow = egui::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 140 } else { 42 }),
    };
    v.hyperlink_color = if dark { PEACH } else { ACCENT };
    v.selection.bg_fill = alpha(v.hyperlink_color, 56);
    v.selection.stroke = Stroke::new(1.0_f32, v.hyperlink_color);
    for state in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        state.corner_radius = egui::CornerRadius::same(8);
        state.fg_stroke.color = txt(dark);
        state.bg_stroke = Stroke::new(1.0_f32, chrome_stroke(dark));
    }
    let idle = if dark { Color32::from_rgb(49, 47, 74) } else { Color32::from_rgb(237, 237, 251) };
    let hover = if dark { Color32::from_rgb(66, 63, 97) } else { Color32::from_rgb(218, 222, 255) };
    for (state, fill) in [
        (&mut v.widgets.inactive, idle),
        (&mut v.widgets.hovered, hover),
        (&mut v.widgets.active, hover),
        (&mut v.widgets.open, hover),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
    }
    v
}
/// Round the frameless window's corners via DWM (Windows 11+; a no-op on
/// older Windows and other platforms). Finds our own top-level HWND by
/// process id since eframe doesn't expose the winit window.
#[cfg(windows)]
fn round_window_corners() {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
    };

    unsafe extern "system" fn find_main(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == GetCurrentProcessId() && IsWindowVisible(hwnd) != 0 {
                *(lparam as *mut HWND) = hwnd;
                return 0;
            }
            1
        }
    }

    unsafe {
        let mut hwnd: HWND = std::ptr::null_mut();
        EnumWindows(Some(find_main), &mut hwnd as *mut HWND as LPARAM);
        if hwnd.is_null() {
            return;
        }
        let pref = DWMWCP_ROUND as u32;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &pref as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

#[cfg(not(windows))]
fn round_window_corners() {}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Tuckbeam")
            .with_icon(app_icon())
            .with_decorations(false)
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([640.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Tuckbeam",
        options,
        Box::new(|cc| {
            install_font(&cc.egui_ctx);
            // Style both themes up front so runtime light/dark switches
            // (ctx.theme() follows the OS) pick up the right visuals.
            cc.egui_ctx.set_visuals_of(egui::Theme::Dark, visuals(true));
            cc.egui_ctx.set_visuals_of(egui::Theme::Light, visuals(false));
            cc.egui_ctx.all_styles_mut(|s| {
                s.spacing.item_spacing = vec2(8.0, 6.0);
                s.spacing.button_padding = vec2(12.0, 5.0);
                s.spacing.interact_size = vec2(30.0, 26.0);
            });
            Ok(Box::new(TuckbeamApp::new()))
        }),
    )
}

#[test]
fn type_into_table_and_navigate() {
    use egui::{Event, Key, Modifiers, PointerButton};
    let ctx = egui::Context::default();
    let mut ed = Editor::new();
    ed.insert_table(Point::new(250.0, 200.0), 2, 2);
    let pos = ed.cam.to_screen(ed.doc.board.items[0].rect().center(), egui::Pos2::ZERO);
    let mut frame = |events: Vec<Event>| {
        let _ = ctx.run(egui::RawInput { events, ..Default::default() }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                input::canvas_input(ui, ctx, &mut ed, ctx.screen_rect());
                edit_overlay(ui, &mut ed, false, false);
            });
        });
    };
    frame(vec![]);
    for pressed in [true, false] {
        frame(vec![Event::PointerMoved(pos), Event::PointerButton {
            pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE,
        }]);
    }
    for (value, key) in [("Name", Key::Tab), ("Role", Key::Enter)] {
        frame(vec![]);
        frame(vec![Event::Text(value.into())]);
        frame(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    }
    let items = &ed.doc.board.items;
    assert!(matches!(&items[0], Item::Shape { text, .. } if text == "Name"));
    assert!(matches!(&items[1], Item::Shape { text, .. } if text == "Role"));
    assert_eq!(ed.edit.unwrap().id, *items[3].id());
}

#[test]
fn table_insertion_is_one_undo_step() {
    let mut ed = Editor::new();
    ed.insert_table(Point::new(0.0, 0.0), 2, 3);
    assert_eq!(ed.doc.board.items.len(), 7);
    assert!(matches!(ed.doc.board.items.last(), Some(Item::Group { members, id, .. })
        if members.len() == 6 && ed.selection == [id.clone()]));
    ed.undo();
    assert!(ed.doc.board.items.is_empty());
    ed.redo();
    assert_eq!(ed.doc.board.items.len(), 7);
}

#[test]
fn canvas_controls_fit_window() {
    for size in [vec2(640.0, 420.0), vec2(820.0, 580.0), vec2(960.0, 600.0), vec2(1000.0, 500.0), vec2(1440.0, 900.0)] {
        let ctx = egui::Context::default();
        ctx.style_mut(|s| s.spacing.button_padding = vec2(12.0, 5.0));
        install_font(&ctx);
        ctx.set_visuals(visuals(false));
        let mut app = TuckbeamApp::new();
        app.dark = false;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                app.ed.floating_rects.clear();
                app.top_bar(ctx);
                assert_eq!(ctx.available_rect(), screen);
                app.dock(ctx);
                app.zoom_hud(ctx);
            });
        }
        let controls = &app.ed.floating_rects;
        assert_eq!(controls.len(), 5, "{size:?} {controls:?}");
        let dock = controls[3];
        assert!(dock.width() > dock.height() && dock.bottom() > screen.bottom() - 20.0);
        for (i, rect) in controls.iter().enumerate() {
            assert!(screen.contains_rect(*rect), "{size:?} {controls:?}");
            for other in &controls[..i] {
                assert!(!rect.intersects(*other), "{size:?} {controls:?}");
            }
        }
    }
}
