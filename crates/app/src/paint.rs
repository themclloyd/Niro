use eframe::egui::{self, pos2, Color32, FontId, Pos2, Rect, Stroke};
use bolod_core::*;

use crate::state::*;

// bolod cobalt for selection outlines, handles, and drag previews —
// matches the app accent (main.rs ACCENT)
const SEL_COLOR: Color32 = crate::ACCENT;
const DOT_COLOR: Color32 = Color32::from_rgb(204, 205, 227);
const INK: Color32 = Color32::from_rgb(28, 25, 23);
const HANDLE_HALF: f32 = 6.0;

/// Canvas surface — follows the app theme so the chrome and the board
/// don't clash (dark chrome over a white canvas looked broken).
pub fn canvas_bg(dark: bool) -> Color32 {
    if dark {
        // deep indigo-charcoal — a hint of the brand accent in the dark theme
        Color32::from_rgb(23, 23, 31)
    } else {
        Color32::from_rgb(249, 249, 254)
    }
}

/// Dot-grid color: light gray dots on white, faint white dots on dark.
fn dot_color(dark: bool) -> Color32 {
    if dark {
        Color32::from_white_alpha(34)
    } else {
        DOT_COLOR
    }
}

/// Ink for canvas chrome text (frame names, group labels) that sits
/// directly on the canvas background.
pub fn canvas_ink(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(245, 245, 247)
    } else {
        INK
    }
}

pub const HANDLE_COUNT: usize = 8;

pub fn handle_points(rect: Rect) -> [Pos2; HANDLE_COUNT] {
    let c = rect.center();
    [
        rect.left_top(),
        pos2(c.x, rect.top()),
        rect.right_top(),
        pos2(rect.right(), c.y),
        rect.right_bottom(),
        pos2(c.x, rect.bottom()),
        rect.left_bottom(),
        pos2(rect.left(), c.y),
    ]
}

pub fn hit_handle(rect: Rect, p: Pos2) -> Option<usize> {
    for (i, h) in handle_points(rect).iter().enumerate() {
        if (p.x - h.x).abs() <= HANDLE_HALF + 2.0 && (p.y - h.y).abs() <= HANDLE_HALF + 2.0 {
            return Some(i);
        }
    }
    None
}

/// The embedded Patrick Hand font — same family canvas `Item::Text` uses
/// when `font_family == "handwriting"`.
fn hand(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("handwriting".into()))
}

fn hex_color(hex: &str, fallback: Color32) -> Color32 {
    // Color32::from_hex requires the '#' prefix — stripping it made every
    // parse fail, so all item colors rendered as their fallbacks
    Color32::from_hex(hex).unwrap_or(fallback)
}

/// Scale a color's alpha — used for highlighter pen strokes.
fn fade_alpha(c: Color32, opacity: f64) -> Color32 {
    let o = opacity.clamp(0.0, 1.0) as f32;
    if (o - 1.0).abs() < 0.001 {
        return c;
    }
    Color32::from_rgba_unmultiplied(
        c.r(),
        c.g(),
        c.b(),
        (c.a() as f32 * o).round().clamp(0.0, 255.0) as u8,
    )
}

fn sticky_bg(c: &StickyColor) -> Color32 {
    hex_color(c.hex(), Color32::from_rgb(254, 240, 138))
}

/// Detect a list marker at the start of a line: "- "/"* "/"• " becomes a
/// bullet, "N. "/"N) " becomes that number (Miro sticky lists).
fn list_marker(line: &str) -> Option<(String, &str)> {
    let line = line.trim_start();
    if let Some(rest) = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .or_else(|| line.strip_prefix("• "))
    {
        return Some(("•".to_string(), rest));
    }
    let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
    if (1..=3).contains(&digits) {
        let (num, rest) = line.split_at(digits);
        if let Some(rest) = rest
            .strip_prefix(". ")
            .or_else(|| rest.strip_prefix(") "))
        {
            if let Ok(n) = num.parse::<usize>() {
                return Some((format!("{n}."), rest));
            }
        }
    }
    None
}

/// One laid-out row of sticky text: an optional list marker plus the
/// wrapped content galley (already indented for the marker).
struct StickyRow {
    marker: Option<String>,
    galley: std::sync::Arc<egui::Galley>,
    indent: f32,
}

/// Split sticky text into logical lines, detect list markers, and lay
/// each line out with wrapping. `line_spacing` scales the gap between
/// logical lines (1.0 ≈ the old fixed spacing).
fn layout_sticky_text(
    painter: &egui::Painter,
    text: &str,
    font: &FontId,
    ink: Color32,
    max_w: f32,
) -> Vec<StickyRow> {
    let mut rows = Vec::new();
    for raw in text.split('\n') {
        let line = raw.trim_end();
        let (marker, content) = match list_marker(line) {
            Some((m, c)) => (Some(m), c),
            None => (None, line.trim_start()),
        };
        let indent = if marker.is_some() { font.size * 1.9 } else { 0.0 };
        let galley = painter.layout(
            content.to_string(),
            font.clone(),
            ink,
            (max_w - indent).max(1.0),
        );
        rows.push(StickyRow {
            marker,
            galley,
            indent,
        });
    }
    rows
}

/// Paint the whole canvas into `rect` (canvas-local coords).
/// `find` is `(query, current_index)` for find & replace highlights.
pub fn paint(ui: &egui::Ui, ed: &Editor, rect: Rect, find: (&str, usize), dark: bool) {
    let painter = ui.painter().with_clip_rect(rect);
    let origin = rect.min;
    let cam = ed.cam;
    let zoom = cam.zoom as f32;

    painter.rect_filled(rect, 0.0, canvas_bg(dark));

    let live_ids: std::collections::HashSet<Id> =
        ed.doc.board.items.iter().map(|i| i.id().clone()).collect();
    ed.media_textures
        .borrow_mut()
        .retain(|id, _| live_ids.contains(id));

    // dot grid — Miro's canvas shows a fine, fairly dense dot field
    let steps = [
        5.0f64, 10.0, 25.0, 50.0, 100.0, 250.0, 500.0, 1000.0, 2500.0, 5000.0,
    ];
    let step = steps
        .iter()
        .copied()
        .find(|s| s * cam.zoom >= 24.0)
        .unwrap_or(5000.0);
    let tl = cam.to_world(rect.min, origin);
    let br = cam.to_world(rect.max, origin);
    let mut gx = (tl.x / step).floor() * step;
    while gx <= br.x {
        let mut gy = (tl.y / step).floor() * step;
        while gy <= br.y {
            let s = cam.to_screen(Point::new(gx, gy), origin);
            painter.circle_filled(s, 0.95, dot_color(dark));
            gy += step;
        }
        gx += step;
    }

    let hidden = ed.doc.board.collapsed_hidden();
    for item in &ed.doc.board.items {
        if hidden.contains(item.id()) { continue; }
        if let Item::Frame {
            id,
            rect: r,
            name,
            color,
            ..
        } = item
        {
            draw_frame(&painter, &cam, origin, ed, r, id, name, color);
        }
    }
    let cells: std::collections::HashSet<&Id> = ed.doc.board.items.iter()
        .filter_map(|i| match i {
            Item::Group { table: true, members, .. } => Some(members),
            _ => None,
        }).flatten().collect();
    // Members of collapsed groups are hidden.
    for item in &ed.doc.board.items {
        if hidden.contains(item.id()) {
            continue;
        }
        draw_item(&painter, ed, origin, item, dark, cells.contains(item.id()));
    }

    // connector drag preview
    if let Some(Drag::Connector { from, current }) = &ed.drag {
        if let Some(a) = ed.doc.board.endpoint_point(from) {
            painter.add(cubic_shape(&cam, origin, a, *current, 2.0, SEL_COLOR));
            painter.circle_filled(cam.to_screen(a, origin), 4.0, SEL_COLOR);
        }
    }
    // in-progress brush stroke — rendered with the current style and
    // the same smoothing/taper committed strokes get
    if let Some(Drag::Pen {
        points, widths, ..
    }) = &ed.drag
    {
        draw_pen_stroke(
            &painter,
            &cam,
            origin,
            points,
            widths,
            &ed.pen_color,
            ed.pen_width,
            ed.pen_opacity,
        );
    }
    if ed.tool == Tool::Eraser && !ui.ctx().is_pointer_over_area() {
        if let Some(pos) = ui.input(|i| i.pointer.hover_pos()).filter(|p| rect.contains(*p) && !ed.blocked_at(*p)) {
            painter.circle(pos, ed.eraser_radius as f32, Color32::from_white_alpha(150),
                Stroke::new(1.5_f32, SEL_COLOR));
        }
    }

    draw_pending(&painter, ed, origin, zoom);
    draw_find_marks(&painter, ed, origin, find);
    if ed.tool == Tool::Select {
        draw_selection(&painter, ed, origin);
        draw_connector_edit(&painter, ed, origin);
    }
    draw_marquee(&painter, ed, origin);
    draw_snap_lines(&painter, ed, origin, rect);
    draw_chat(&painter, ed, origin, rect, dark);
    draw_drag_preview(&painter, ed, rect);
}

/// Translucent accent washes over every find & replace match; the
/// current match gets a stronger fill (Miro highlights search hits).
fn draw_find_marks(painter: &egui::Painter, ed: &Editor, origin: Pos2, find: (&str, usize)) {
    let (query, current) = find;
    if query.trim().is_empty() || !ed.find_open {
        return;
    }
    let matches = ed.find_matches(query);
    for (i, m) in matches.iter().enumerate() {
        let Some(item) = ed.doc.board.item(&m.id) else {
            continue;
        };
        let sr = ed.cam.to_screen_rect(item.rect(), origin).expand(2.0);
        let c = if i == current {
            Color32::from_rgba_unmultiplied(10, 132, 255, 120)
        } else {
            Color32::from_rgba_unmultiplied(10, 132, 255, 45)
        };
        painter.rect_filled(sr, 4.0, c);
    }
}

/// Pink alignment guides shown while dragging items (Miro snap lines).
fn draw_snap_lines(painter: &egui::Painter, ed: &Editor, origin: Pos2, canvas: Rect) {
    if ed.snap_lines.is_empty() {
        return;
    }
    const GUIDE: Color32 = Color32::from_rgb(244, 63, 94);
    for line in &ed.snap_lines {
        match line {
            SnapLine::V(x) => {
                let sx = ed.cam.to_screen(Point::new(*x, 0.0), origin).x;
                painter.vline(sx, canvas.y_range(), Stroke::new(1.0_f32, GUIDE));
            }
            SnapLine::H(y) => {
                let sy = ed.cam.to_screen(Point::new(0.0, *y), origin).y;
                painter.hline(canvas.x_range(), sy, Stroke::new(1.0_f32, GUIDE));
            }
        }
    }
}

/// The ephemeral chat bubble that appears when typing on empty canvas.
fn draw_chat(painter: &egui::Painter, ed: &Editor, origin: Pos2, canvas: Rect, dark: bool) {
    let Some(chat) = &ed.chat else {
        return;
    };
    let sp = ed.cam.to_screen(chat.pos, origin);
    let font = hand(15.0);
    // bubble inverts with the canvas theme so it stays readable
    let (bg, fg) = if dark {
        (Color32::from_rgb(235, 235, 240), INK)
    } else {
        (Color32::from_rgb(28, 25, 23), Color32::WHITE)
    };
    let galley = painter.layout(chat.text.clone(), font, fg, 280.0);
    let pad = egui::vec2(12.0, 9.0);
    let size = galley.size() + pad * 2.0;
    let mut pos = sp + egui::vec2(16.0, -size.y - 14.0);
    pos.x = pos.x.clamp(canvas.min.x + 8.0, (canvas.max.x - size.x - 8.0).max(canvas.min.x + 8.0));
    pos.y = pos.y.max(canvas.min.y + 8.0);
    let r = Rect::from_min_size(pos, size);
    painter.rect_filled(r, 12.0, bg);
    painter.galley(r.min + pad, galley, fg);
    // little tail: apex at the spot where typing started, base on the
    // bubble's bottom edge
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(sp.x, sp.y),
            pos2(r.left() + 14.0, r.bottom()),
            pos2(r.left() + 28.0, r.bottom()),
        ],
        bg,
        Stroke::NONE,
    ));
}

/// Connector curve through world points a→b, rendered via the camera.
/// Uses the same world-space cubic as `bolod_core::connector_curve_points`
/// so hit-testing and connector-to-connector endpoints agree with the art.
fn cubic_shape(
    cam: &Camera,
    origin: Pos2,
    a: Point,
    b: Point,
    width: f32,
    color: Color32,
) -> egui::Shape {
    let cps = connector_curve_points(a, b).map(|p| cam.to_screen(p, origin));
    let cb = egui::epaint::CubicBezierShape::from_points_stroke(
        cps,
        false,
        Color32::TRANSPARENT,
        Stroke::new(width, color),
    );
    egui::Shape::CubicBezier(cb)
}

/// Paint a freehand stroke. When per-point `widths` are present (brush
/// strokes) the path is built from per-segment quads plus joint circles
/// so thickness tapers along the stroke; otherwise it's a uniform
/// smoothed line (old boards and the width fallback).
fn draw_pen_stroke(
    painter: &egui::Painter,
    cam: &Camera,
    origin: Pos2,
    points: &[Point],
    widths: &[f64],
    color: &str,
    width: f64,
    opacity: f64,
) {
    let col = fade_alpha(hex_color(color, INK), opacity);
    let zoom = cam.zoom;
    if points.len() == 1 {
        // a tap leaves a dot
        painter.circle_filled(
            cam.to_screen(points[0], origin),
            ((width * zoom) / 2.0).max(0.5) as f32,
            col,
        );
        return;
    }
    if points.len() < 2 {
        return;
    }
    if widths.len() != points.len() {
        // uniform stroke (pre-brush boards): smoothed centerline
        let pts: Vec<Pos2> = smooth_stroke_points(points)
            .iter()
            .map(|p| cam.to_screen(*p, origin))
            .collect();
        let w = (width * zoom).max(1.0) as f32;
        painter.add(egui::Shape::line(pts, Stroke::new(w, col)));
        for p in points {
            painter.circle_filled(cam.to_screen(*p, origin), w / 2.0, col);
        }
        return;
    }
    // brush: Catmull-Rom smooth the path and carry each point's width
    // through the same subdivision, then emit a quad per sample segment
    let samples: Vec<(Pos2, f32)> = smooth_stroke_weighted(points, widths)
        .iter()
        .map(|(p, w)| {
            (
                cam.to_screen(*p, origin),
                ((*w * zoom) / 2.0).max(0.4) as f32,
            )
        })
        .collect();
    for pair in samples.windows(2) {
        let (a, ha) = pair[0];
        let (b, hb) = pair[1];
        let d = b - a;
        if d.length_sq() < 0.0001 {
            continue;
        }
        let n = egui::vec2(-d.y, d.x).normalized();
        painter.add(egui::Shape::convex_polygon(
            vec![a + n * ha, b + n * hb, b - n * hb, a - n * ha],
            col,
            Stroke::NONE,
        ));
    }
    // round joins and end caps at the raw stroke points (the smoothed
    // curve passes through them)
    for (p, w) in points.iter().zip(widths.iter()) {
        painter.circle_filled(
            cam.to_screen(*p, origin),
            ((*w * zoom) / 2.0).max(0.4) as f32,
            col,
        );
    }
}

fn draw_connector(
    painter: &egui::Painter,
    cam: &Camera,
    origin: Pos2,
    a: Point,
    b: Point,
    stroke: &str,
    width: f64,
    arrow_start: bool,
    arrow_end: bool,
) {
    let cps = connector_curve_points(a, b).map(|p| cam.to_screen(p, origin));
    let w = (width * cam.zoom) as f32;
    let col = hex_color(stroke, INK);
    let cb = egui::epaint::CubicBezierShape::from_points_stroke(
        cps,
        false,
        Color32::TRANSPARENT,
        Stroke::new(w, col),
    );
    painter.add(egui::Shape::CubicBezier(cb));

    // dots where the ends attach to their elements
    let dot_r = ((3.0 + width) * cam.zoom).max(2.5) as f32;
    painter.circle_filled(cps[0], dot_r, col);
    painter.circle_filled(cps[3], dot_r, col);

    // direction arrow at the midpoint of the curve
    if arrow_start || arrow_end {
        let back = connector_point_on_curve(a, b, 0.45);
        let mid = connector_point_on_curve(a, b, 0.55);
        let size = ((10.0 + width).max(12.0) * cam.zoom) as f32;
        arrow_at(
            painter,
            cam.to_screen(mid, origin),
            cam.to_screen(back, origin),
            size,
            col,
        );
    }
}

/// Arrowhead at `tip`, pointing along `tip - ctrl`.
fn arrow_at(painter: &egui::Painter, tip: Pos2, ctrl: Pos2, size: f32, color: Color32) {
    let d = tip - ctrl;
    if d.length_sq() < 0.001 {
        return;
    }
    let u = d.normalized();
    let p = egui::vec2(-u.y, u.x);
    let pts = vec![
        tip,
        tip - u * size + p * size * 0.45,
        tip - u * size - p * size * 0.45,
    ];
    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

fn draw_frame(
    painter: &egui::Painter,
    cam: &Camera,
    origin: Pos2,
    ed: &Editor,
    r: &bolod_core::Rect,
    id: &Id,
    name: &str,
    color: &str,
) {
    let sr = cam.to_screen_rect(*r, origin);
    let col = hex_color(color, Color32::from_rgb(139, 92, 246));
    let editing = ed.edit.as_ref().is_some_and(|t| t.id == *id);
    let selected = ed.tool == Tool::Select && ed.selection.contains(id);
    crate::frames::surface(painter, sr, col, selected);
    crate::frames::label(painter, sr, name, col, editing);
    if selected && ed.selection.len() == 1 && !editing {
        crate::frames::dimensions(painter, sr, r.w, r.h);
    }
}

fn wrap_layout(
    painter: &egui::Painter,
    pos: Pos2,
    max_w: f32,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let galley = painter.layout(text.to_string(), font, color, max_w);
    painter.galley(pos, galley, color);
}

fn media_texture(
    ed: &Editor,
    ctx: &egui::Context,
    id: &Id,
    mime: &str,
    name: &str,
    data: &[u8],
) -> Option<egui::TextureHandle> {
    if let Some(tex) = ed.media_textures.borrow().get(id) {
        return Some(tex.clone());
    }
    let img = if mime.starts_with("image/svg")
        || std::str::from_utf8(data).is_ok_and(crate::clipboard::is_svg_markup)
    {
        let mut options = resvg::usvg::Options::default();
        options.fontdb_mut().load_system_fonts();
        egui_extras::image::load_svg_bytes_with_size(
            data,
            egui::load::SizeHint::Width(1600),
            &options,
        )
        .ok()?
    } else {
        egui_extras::image::load_image_bytes(data).ok()?
    };
    let tex = ctx.load_texture(name, img, egui::TextureOptions::LINEAR);
    ed.media_textures
        .borrow_mut()
        .insert(id.clone(), tex.clone());
    Some(tex)
}

fn draw_media(painter: &egui::Painter, ed: &Editor, origin: Pos2, item: &Item) {
    let Item::Media {
        id,
        rect,
        mime,
        name,
        data,
        ..
    } = item
    else {
        return;
    };
    let sr = ed.cam.to_screen_rect(*rect, origin);
    let radius = 10.0_f32;
    let border = Stroke::new(1.0_f32, Color32::from_white_alpha(30));
    if let Some(tex) = media_texture(ed, painter.ctx(), id, mime, name, data) {
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.add(egui::Shape::Rect(
            egui::epaint::RectShape::filled(sr, radius, Color32::WHITE).with_texture(tex.id(), uv),
        ));
    } else {
        painter.add(egui::Shape::Rect(egui::epaint::RectShape::filled(
            sr,
            radius,
            Color32::WHITE,
        )));
    }
    painter.add(egui::Shape::Rect(egui::epaint::RectShape::stroke(
        sr,
        radius,
        border,
        egui::StrokeKind::Inside,
    )));
}

fn draw_link(
    painter: &egui::Painter,
    ed: &Editor,
    origin: Pos2,
    rect: &bolod_core::Rect,
    label: &str,
) {
    let sr = ed.cam.to_screen_rect(*rect, origin);
    let zoom = ed.cam.zoom as f32;
    let bg = Color32::from_rgb(239, 246, 255);
    let border = Color32::from_rgb(147, 197, 253);
    painter.rect_filled(sr, sr.height() / 2.0, bg);
    painter.rect_stroke(
        sr,
        sr.height() / 2.0,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    let font = hand(16.0 * zoom);
    let ink = Color32::from_rgb(30, 64, 175);
    let pad = 14.0 * zoom;
    let galley = painter.layout_no_wrap(label.to_string(), font.clone(), ink);
    let text_w = galley.size().x + 24.0 * zoom;
    let max_w = (sr.width() - 2.0 * pad - text_w).max(8.0 * zoom);
    let galley = painter.layout(label.to_string(), font, ink, max_w);
    let gy = sr.center().y - galley.size().y / 2.0;
    painter.galley(pos2(sr.left() + pad, gy), galley, ink);
    let arrow = painter.layout_no_wrap("↗".to_string(), FontId::proportional(18.0 * zoom), ink);
    painter.galley(
        pos2(
            sr.right() - pad - arrow.size().x,
            sr.center().y - arrow.size().y / 2.0,
        ),
        arrow,
        ink,
    );
}

fn draw_item(painter: &egui::Painter, ed: &Editor, origin: Pos2, item: &Item, dark: bool, cell: bool) {
    let cam = ed.cam;
    match item {
        Item::Sticky {
            id,
            rect,
            color,
            custom_color,
            line_spacing,
            text,
            ..
        } => {
            let sr = cam.to_screen_rect(*rect, origin);
            let radius = (12.0 * cam.zoom) as f32;
            // Miro stickies are flat color — no border stroke. A custom
            // hex (2026 feature) overrides the palette color.
            let fill_hex = custom_color.as_deref().unwrap_or_else(|| color.hex());
            painter.rect_filled(sr, radius, hex_color(fill_hex, sticky_bg(color)));
            // hide the committed text while its editor is open
            if ed.edit.as_ref().is_some_and(|t| t.id == *id) {
                return;
            }
            // font scales with note height; the block is centered (Miro
            // default). "- "/"1. " line prefixes render as lists and
            // `line_spacing` scales the gap between lines.
            let pad = (14.0 * cam.zoom) as f32;
            let font = hand((sticky_font_size(rect.h) * cam.zoom) as f32);
            let ink = Color32::from_rgb(41, 37, 36);
            let max_w = (sr.width() - 2.0 * pad).max(1.0);
            let rows = layout_sticky_text(&painter, text, &font, ink, max_w);
            let gap = (font.size * 0.35 * (*line_spacing as f32 - 1.0))
                .clamp(-font.size * 0.2, font.size * 1.5);
            let n = rows.len();
            let total_h = rows.iter().map(|r| r.galley.size().y).sum::<f32>()
                + gap * n.saturating_sub(1) as f32;
            let mut y = (sr.center().y - total_h / 2.0).clamp(
                sr.top() + pad,
                (sr.bottom() - pad - total_h).max(sr.top() + pad),
            );
            let x0 = sr.left() + pad;
            for row in rows {
                if let Some(m) = &row.marker {
                    painter.text(
                        pos2(x0, y + font.size * 0.55),
                        egui::Align2::LEFT_CENTER,
                        m,
                        font.clone(),
                        ink,
                    );
                }
                let gh = row.galley.size().y;
                painter.galley(pos2(x0 + row.indent, y), row.galley, ink);
                y += gh + gap;
            }
        }
        Item::Shape {
            id,
            rect,
            kind,
            fill,
            stroke,
            stroke_width,
            text,
            ..
        } => {
            let sr = cam.to_screen_rect(*rect, origin);
            let fill_c = fill.as_deref().map(|f| hex_color(f, Color32::WHITE));
            let stroke_c = hex_color(stroke, INK);
            let w = (*stroke_width * cam.zoom) as f32;
            if cell {
                let z = cam.zoom as f32;
                painter.rect_filled(sr, 0.0, fill_c.unwrap_or(Color32::WHITE));
                painter.rect_stroke(sr, 0.0, Stroke::new(w.max(0.6), stroke_c), egui::StrokeKind::Middle);
                if !text.is_empty() && !ed.edit.as_ref().is_some_and(|t| t.id == *id) {
                    painter.with_clip_rect(sr.shrink(2.0 * z)).text(
                        sr.left_center() + egui::vec2(10.0 * z, 0.0),
                        egui::Align2::LEFT_CENTER, text, FontId::proportional(15.0 * z),
                        Color32::from_rgb(30, 41, 59),
                    );
                }
                return;
            }
            let radius = (8.0 * cam.zoom) as f32;
            draw_geometry(painter, sr, kind, fill_c, stroke_c, w, radius);
            // BPMN decorations
            let c = sr.center();
            match kind {
                ShapeKind::EndEvent => {
                    // double ring: inner ellipse stroke inset from the edge
                    let inset = (w * 2.5 + 3.0).min(sr.width().min(sr.height()) * 0.22);
                    let rad = (sr.size() / 2.0) - egui::vec2(inset, inset);
                    if rad.x > 0.0 && rad.y > 0.0 {
                        painter.add(egui::Shape::ellipse_stroke(
                            c,
                            rad,
                            Stroke::new(w, stroke_c),
                        ));
                    }
                }
                ShapeKind::ExclusiveGateway => {
                    // X inside the diamond
                    let rx = sr.width() * 0.18;
                    let ry = sr.height() * 0.18;
                    painter.line_segment(
                        [pos2(c.x - rx, c.y - ry), pos2(c.x + rx, c.y + ry)],
                        Stroke::new(w, stroke_c),
                    );
                    painter.line_segment(
                        [pos2(c.x - rx, c.y + ry), pos2(c.x + rx, c.y - ry)],
                        Stroke::new(w, stroke_c),
                    );
                }
                ShapeKind::ParallelGateway => {
                    // + inside the diamond
                    let l = sr.width().min(sr.height()) * 0.16;
                    painter.line_segment(
                        [pos2(c.x - l, c.y), pos2(c.x + l, c.y)],
                        Stroke::new(w, stroke_c),
                    );
                    painter.line_segment(
                        [pos2(c.x, c.y - l), pos2(c.x, c.y + l)],
                        Stroke::new(w, stroke_c),
                    );
                }
                ShapeKind::UserTask | ShapeKind::ServiceTask if text.is_empty() => {
                    // task glyph centered in the box (text wins if present)
                    let icon = if *kind == ShapeKind::UserTask {
                        egui_phosphor::regular::USER
                    } else {
                        egui_phosphor::regular::GEAR
                    };
                    let size = (sr.width().min(sr.height()) * 0.5).max(10.0);
                    painter.text(
                        c,
                        egui::Align2::CENTER_CENTER,
                        icon,
                        FontId::proportional(size),
                        stroke_c,
                    );
                }
                _ => {}
            }
            // centered label inside the shape (hidden while its editor is open)
            if !text.is_empty() && !ed.edit.as_ref().is_some_and(|t| t.id == *id) {
                let font = hand((18.0 * cam.zoom) as f32);
                let ink = hex_color(stroke, INK);
                let pad = (12.0 * cam.zoom) as f32;
                let galley =
                    painter.layout(text.clone(), font, ink, (sr.width() - 2.0 * pad).max(1.0));
                let gs = galley.size();
                painter.galley(
                    pos2(sr.center().x - gs.x / 2.0, sr.center().y - gs.y / 2.0),
                    galley,
                    ink,
                );
            }
        }
        Item::Text {
            id,
            rect,
            text,
            font_size,
            color,
            font_family,
            ..
        } => {
            if ed.edit.as_ref().is_some_and(|t| t.id == *id) {
                return;
            }
            let sr = cam.to_screen_rect(*rect, origin);
            let font = if font_family == "handwriting" {
                FontId::new((*font_size * cam.zoom) as f32, egui::FontFamily::Name("handwriting".into()))
            } else {
                FontId::proportional((*font_size * cam.zoom) as f32)
            };
            wrap_layout(
                painter,
                pos2(sr.left() + 4.0, sr.top() + 4.0),
                (sr.width() - 8.0).max(1.0),
                text,
                font,
                hex_color(color, INK),
            );
        }
        Item::PenStroke {
            points,
            widths,
            color,
            width,
            opacity,
            ..
        } => {
            draw_pen_stroke(
                painter, &cam, origin, points, widths, color, *width, *opacity,
            );
        }
        Item::Connector {
            from: _,
            to: _,
            stroke,
            stroke_width,
            arrow_start,
            arrow_end,
            ..
        } => {
            let (a, b) = ed.doc.board.connector_endpoints(item);
            if let (Some(a), Some(b)) = (a, b) {
                draw_connector(
                    painter,
                    &cam,
                    origin,
                    a,
                    b,
                    stroke,
                    *stroke_width,
                    *arrow_start,
                    *arrow_end,
                );
            }
        }
        Item::Media { .. } => {
            draw_media(painter, ed, origin, item);
        }
        Item::Link { rect, label, .. } => {
            draw_link(painter, ed, origin, rect, label);
        }
        Item::Comment {
            rect,
            author,
            messages,
            resolved,
            ..
        } => {
            let sr = cam.to_screen_rect(*rect, origin);
            let c = sr.center();
            let r = (sr.width().min(sr.height()) / 2.0).max(7.0);
            let fill = if *resolved {
                Color32::from_rgb(161, 161, 170)
            } else {
                Color32::from_rgb(245, 158, 11)
            };
            painter.circle_filled(c, r, fill);
            painter.circle_stroke(c, r, Stroke::new(2.0_f32, Color32::WHITE));
            // author initial
            let initial = author
                .chars()
                .next()
                .map(|ch| ch.to_uppercase().next().unwrap_or(ch))
                .unwrap_or('?');
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                initial.to_string(),
                hand(r * 1.15),
                Color32::WHITE,
            );
            // reply-count badge
            if messages.len() > 1 {
                let br = r * 0.36;
                let bc = pos2(c.x + r * 0.7, c.y + r * 0.7);
                painter.circle_filled(bc, br, Color32::WHITE);
                painter.circle_stroke(bc, br, Stroke::new(1.0_f32, Color32::from_rgb(100, 116, 139)));
                painter.text(
                    bc,
                    egui::Align2::CENTER_CENTER,
                    messages.len().to_string(),
                    hand(br * 1.15),
                    Color32::from_rgb(51, 65, 85),
                );
            }
        }
        Item::Frame { .. } => {}
        Item::Group {
            id,
            name,
            collapsed,
            ..
        } => {
            if *collapsed {
                // compact chip — the "save space" view. Members keep their
                // world positions and reappear on expand.
                let sr = cam.to_screen_rect(item.display_rect(), origin);
                let radius = (10.0 * cam.zoom) as f32;
                let border = Color32::from_rgb(100, 116, 139);
                let chip_bg = if dark {
                    Color32::from_rgb(42, 42, 48)
                } else {
                    Color32::WHITE
                };
                let chip_ink = if dark {
                    Color32::from_rgb(203, 213, 225)
                } else {
                    Color32::from_rgb(51, 65, 85)
                };
                painter.rect_filled(sr, radius, chip_bg);
                painter.rect_stroke(
                    sr,
                    radius,
                    Stroke::new(1.5_f32, border),
                    egui::StrokeKind::Inside,
                );
                let count = ed.doc.board.group_members(id).len();
                let label = if name.is_empty() {
                    format!("{count} items — collapsed")
                } else {
                    format!("{name} · {count} items")
                };
                painter.text(
                    pos2(sr.left() + 12.0, sr.center().y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    hand(14.0 * cam.zoom as f32),
                    chip_ink,
                );
            } else {
                if matches!(item, Item::Group { table: true, .. }) { return; }
                // expanded: a thin slate outline hugging the members plus
                // a small label — quieter than a frame on purpose
                let sr = cam.to_screen_rect(item.rect(), origin);
                let col = Color32::from_rgb(148, 163, 184);
                painter.rect_stroke(
                    sr,
                    0.0,
                    Stroke::new(1.0_f32, col),
                    egui::StrokeKind::Inside,
                );
                if !name.is_empty() {
                    painter.text(
                        pos2(sr.left() + 8.0, sr.top() + 6.0),
                        egui::Align2::LEFT_TOP,
                        name,
                        hand(13.0 * cam.zoom as f32),
                        if dark {
                            Color32::from_rgb(148, 163, 184)
                        } else {
                            Color32::from_rgb(100, 116, 139)
                        },
                    );
                }
            }
        }
    }
}

fn draw_selection(painter: &egui::Painter, ed: &Editor, origin: Pos2) {
    if ed.selection.is_empty() {
        return;
    }
    let cam = ed.cam;
    let hidden = ed.doc.board.collapsed_hidden();
    let mut union: Option<Rect> = None;
    for id in &ed.selection {
        if hidden.contains(id) {
            continue;
        }
        let Some(item) = ed.doc.board.item(id) else {
            continue;
        };
        let r = match item {
            Item::Connector { from: _, to: _, .. } => {
                let (a, b) = ed.doc.board.connector_endpoints(item);
                match (a, b) {
                    (Some(a), Some(b)) => Rect::from_min_max(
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
                Rect::from_min_max(min, max)
            }
            // collapsed groups outline their chip, not the hidden members
            _ => cam.to_screen_rect(item.display_rect(), origin),
        };
        // Miro selection: solid blue outline hugging the item (rounded for
        // stickies/shapes/media), drawn just outside the bounds
        let radius = match item {
            Item::Sticky { .. } => 12.0 * cam.zoom as f32,
            Item::Shape { kind: ShapeKind::Rect, .. }
            | Item::Shape {
                kind: ShapeKind::UserTask | ShapeKind::ServiceTask,
                ..
            } => 8.0 * cam.zoom as f32,
            Item::Frame { .. } => (r.width().min(r.height()) * 0.08).min(10.0),
            Item::Media { .. } => 10.0,
            Item::Link { .. } => r.height() / 2.0,
            Item::Comment { .. } => r.height() / 2.0,
            Item::Group { collapsed, .. } => {
                if *collapsed {
                    10.0 * cam.zoom as f32
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };
        painter.rect_stroke(
            r,
            radius,
            Stroke::new(1.5_f32, SEL_COLOR),
            egui::StrokeKind::Outside,
        );
        union = Some(match union {
            Some(u) => u.union(r),
            None => r,
        });
    }
    // Keep the visible grip slightly inside the pointer hit target.
    if ed.selection.len() == 1 {
        if let Some(item) = ed.doc.board.item(&ed.selection[0]) {
            // groups and comments size themselves — no handles
            if !matches!(
                item,
                Item::Connector { .. }
                    | Item::PenStroke { .. }
                    | Item::Group { .. }
                    | Item::Comment { .. }
            ) {
                if let Some(u) = union {
                    for h in handle_points(u) {
                        painter.circle(h, HANDLE_HALF - 1.0, Color32::WHITE, Stroke::new(1.75_f32, SEL_COLOR));
                    }
                }
            }
        }
    }
}

/// Endpoint handles for a selected connector, plus a live preview while
/// one of its ends is being dragged to a new item.
fn draw_connector_edit(painter: &egui::Painter, ed: &Editor, origin: Pos2) {
    let cam = ed.cam;
    if let Some(Drag::ConnectorEnd { id, end, current }) = &ed.drag {
        if let Some(item) = ed.doc.board.item(id) {
            let (a, b) = ed.doc.board.connector_endpoints(item);
            let fixed = if *end == 0 { b } else { a };
            if let Some(f) = fixed {
                painter.add(cubic_shape(&cam, origin, f, *current, 2.0, SEL_COLOR));
                painter.circle_filled(cam.to_screen(*current, origin), 5.0, SEL_COLOR);
            }
        }
        return;
    }
    if ed.selection.len() != 1 {
        return;
    }
    let Some(item) = ed.doc.board.item(&ed.selection[0]) else {
        return;
    };
    if !matches!(item, Item::Connector { .. }) {
        return;
    }
    let (a, b) = ed.doc.board.connector_endpoints(item);
    for p in [a, b].into_iter().flatten() {
        let s = cam.to_screen(p, origin);
        painter.circle_filled(s, 6.0, Color32::WHITE);
        painter.circle_stroke(s, 6.0, Stroke::new(2.0_f32, SEL_COLOR));
    }
}

fn draw_marquee(painter: &egui::Painter, ed: &Editor, origin: Pos2) {
    if let Some(Drag::Marquee { start, current, .. }) = &ed.drag {
        let a = ed.cam.to_screen(*start, origin);
        let b = ed.cam.to_screen(*current, origin);
        let r = Rect::from_min_max(a, b);
        painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(77, 163, 255, 20));
        painter.rect_stroke(
            r,
            0.0,
            Stroke::new(1.0_f32, SEL_COLOR),
            egui::StrokeKind::Inside,
        );
    }
}

fn draw_pending(painter: &egui::Painter, ed: &Editor, origin: Pos2, zoom: f32) {
    let cam = ed.cam;
    let Some(d) = &ed.drag else { return };
    let r = match d {
        Drag::PendingShape { start, current, .. }
        | Drag::PendingSticky { start, current, .. }
        | Drag::PendingFrame { start, current, .. } => Some(Rect::from_min_max(
            cam.to_screen(*start, origin),
            cam.to_screen(*current, origin),
        )),
        _ => None,
    };
    if let Some(r) = r {
        match d {
            Drag::PendingFrame { .. } => {
                let col = hex_color(&ed.frame_color, SEL_COLOR);
                crate::frames::surface(painter, r, col, false);
                crate::frames::dimensions(painter, r, r.width() as f64 / cam.zoom, r.height() as f64 / cam.zoom);
            }
            Drag::PendingShape { kind, .. } => {
                let fill = ed.shape_fill.as_deref().map(|f| hex_color(f, Color32::WHITE));
                draw_geometry(painter, r, kind, fill, hex_color(&ed.shape_stroke, INK),
                    ed.shape_width as f32 * zoom, 8.0 * zoom);
            }
            Drag::PendingSticky { .. } => {
                // preview in the sticky's picked color
                let fill = ed
                    .sticky_custom
                    .as_deref()
                    .unwrap_or_else(|| ed.sticky_color.hex());
                painter.rect_filled(
                    r,
                    (12.0 * cam.zoom) as f32,
                    hex_color(fill, sticky_bg(&ed.sticky_color)),
                );
            }
            _ => {
                painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(77, 163, 255, 15));
                painter.rect_stroke(
                    r,
                    0.0,
                    Stroke::new(1.5_f32, SEL_COLOR),
                    egui::StrokeKind::Outside,
                );
            }
        }
    }
    let _ = zoom;
}

/// Visual preview when files are being dragged over the canvas.
fn draw_drag_preview(painter: &egui::Painter, ed: &Editor, canvas: Rect) {
    if ed.dragged_files.is_empty() {
        return;
    }

    let Some(pos) = ed.drag_hover_pos else {
        return;
    };

    // Check if position is within canvas
    if !canvas.contains(pos) {
        return;
    }

    let count = ed.dragged_files.len();
    let padding = 16.0;

    // Show a preview card at the cursor position
    let preview_rect = Rect::from_min_size(
        pos2(pos.x + padding, pos.y + padding),
        egui::vec2(200.0, 80.0),
    );

    // Background
    painter.rect_filled(
        preview_rect,
        8.0,
        Color32::from_rgba_unmultiplied(28, 25, 23, 240),
    );
    painter.rect_stroke(
        preview_rect,
        8.0,
        Stroke::new(2.0_f32, SEL_COLOR),
        egui::StrokeKind::Inside,
    );

    // Icon and text
    let icon_pos = pos2(preview_rect.left() + 16.0, preview_rect.center().y);
    painter.text(
        icon_pos,
        egui::Align2::LEFT_CENTER,
        "📁",
        FontId::proportional(32.0),
        Color32::WHITE,
    );

    let text_pos = pos2(preview_rect.left() + 56.0, preview_rect.center().y - 8.0);
    painter.text(
        text_pos,
        egui::Align2::LEFT_TOP,
        format!("{} file{}", count, if count == 1 { "" } else { "s" }),
        FontId::proportional(14.0),
        Color32::WHITE,
    );

    let hint_pos = pos2(preview_rect.left() + 56.0, preview_rect.center().y + 10.0);
    painter.text(
        hint_pos,
        egui::Align2::LEFT_TOP,
        "Drop to add to canvas",
        FontId::proportional(11.0),
        Color32::from_white_alpha(180),
    );
}

fn draw_geometry(painter: &egui::Painter, sr: Rect, kind: &ShapeKind, fill_c: Option<Color32>,
    stroke_c: Color32, w: f32, radius: f32) {
    // BPMN kinds draw through their base geometry; decorations
    // (gateway marks, task glyphs, end-event ring) go on after
    match kind.base_kind() {
        ShapeKind::Rect => {
            if let Some(f) = fill_c {
                painter.rect_filled(sr, radius, f);
            }
            painter.rect_stroke(
                sr,
                radius,
                Stroke::new(w, stroke_c),
                egui::StrokeKind::Inside,
            );
        }
        ShapeKind::Ellipse => {
            let c = sr.center();
            let rad = sr.size() / 2.0;
            if let Some(f) = fill_c {
                painter.add(egui::Shape::ellipse_filled(c, rad, f));
            }
            painter.add(egui::Shape::ellipse_stroke(
                c,
                rad,
                Stroke::new(w, stroke_c),
            ));
        }
        ShapeKind::Diamond | ShapeKind::Triangle => {
            let c = sr.center();
            let pts: Vec<Pos2> = match kind.base_kind() {
                ShapeKind::Diamond => vec![
                    pos2(c.x, sr.top()),
                    pos2(sr.right(), c.y),
                    pos2(c.x, sr.bottom()),
                    pos2(sr.left(), c.y),
                ],
                _ => vec![
                    pos2(c.x, sr.top()),
                    pos2(sr.right(), sr.bottom()),
                    pos2(sr.left(), sr.bottom()),
                ],
            };
            if let Some(f) = fill_c {
                painter.add(egui::Shape::convex_polygon(pts.clone(), f, Stroke::NONE));
            }
            painter.add(egui::Shape::line(pts.clone(), Stroke::new(w, stroke_c)));
            painter.add(egui::Shape::line(
                vec![pts[pts.len() - 1], pts[0]],
                Stroke::new(w, stroke_c),
            ));
        }
        _ => {}
    }
}
