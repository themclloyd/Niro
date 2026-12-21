//! Export board (or selection) to PNG or PDF. The board is serialized
//! to SVG
//! and rasterized with resvg — the same renderer already used for pasted
//! SVG media, so system fonts make text come out right.

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use image::ImageEncoder as _;
use niro_core::*;
use std::collections::HashSet;
use std::fmt::Write as _;

const INK: &str = "#1c1917";
const FONT: &str = "Segoe UI, Arial, sans-serif";

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Greedy char-based wrap preserving the original characters (export
/// fidelity beats perfect typesetting).
fn wrap_chars(text: &str, max_w: f64, fs: f64) -> Vec<String> {
    let per_line = ((max_w / (fs * 0.52)).max(1.0)) as usize;
    let mut out = Vec::new();
    for raw in text.split('\n') {
        let mut line = String::new();
        for ch in raw.chars() {
            if line.chars().count() >= per_line {
                out.push(std::mem::take(&mut line));
            }
            line.push(ch);
        }
        out.push(line);
    }
    out
}

/// Same list-marker detection as the canvas renderer.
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

fn f(v: f64) -> String {
    // compact number formatting for SVG attrs
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// `<text>` helper: x/y are baselines in world units.
fn text_el(p: &mut String, x: f64, y: f64, fs: f64, fill: &str, anchor: &str, s: &str) {
    if s.is_empty() {
        return;
    }
    let _ = writeln!(
        p,
        "<text x=\"{}\" y=\"{}\" font-family=\"{FONT}\" font-size=\"{}\" fill=\"{}\" text-anchor=\"{}\">{}</text>",
        f(x),
        f(y),
        f(fs),
        fill,
        anchor,
        esc(s)
    );
}

fn sticky_svg(p: &mut String, rect: Rect, fill: &str, line_spacing: f64, text: &str) {
    let _ = writeln!(
        p,
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"12\" fill=\"{}\"/>",
        f(rect.x),
        f(rect.y),
        f(rect.w),
        f(rect.h),
        fill
    );
    if text.trim().is_empty() {
        return;
    }
    let fs = sticky_font_size(rect.h);
    let pad = 14.0;
    let max_w = rect.w - 2.0 * pad;
    let indent = fs * 1.9;
    let step = fs * 1.32 * line_spacing.clamp(0.6, 2.5);
    // build visual lines: (marker, indent, content). Marked rows keep a
    // hanging indent on every wrapped line, marker on the first.
    let mut lines: Vec<(Option<String>, f64, String)> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.trim_end();
        match list_marker(line) {
            Some((m, c)) => {
                for (i, wline) in wrap_chars(c, max_w - indent, fs).into_iter().enumerate() {
                    lines.push((if i == 0 { Some(m.clone()) } else { None }, indent, wline));
                }
            }
            None => {
                for wline in wrap_chars(line.trim_start(), max_w, fs) {
                    lines.push((None, 0.0, wline));
                }
            }
        }
    }
    let total_h = lines.len() as f64 * step;
    let mut y = rect.y + (rect.h - total_h) / 2.0 + fs * 1.05;
    let x0 = rect.x + pad;
    for (marker, ind, line) in lines {
        if let Some(m) = &marker {
            text_el(p, x0, y, fs, INK, "start", m);
        }
        text_el(p, x0 + ind, y, fs, INK, "start", &line);
        y += step;
    }
}

fn shape_svg(
    p: &mut String,
    rect: Rect,
    kind: ShapeKind,
    fill: Option<&str>,
    stroke: &str,
    sw: f64,
    text: &str,
) {
    let fill_attr = fill.unwrap_or("none");
    let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
    let (cx, cy) = (rect.center().x, rect.center().y);
    match kind.base_kind() {
        ShapeKind::Rect => {
            let _ = writeln!(
                p,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"8\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{}\"/>",
                f(x), f(y), f(w), f(h), fill_attr, stroke, f(sw)
            );
        }
        ShapeKind::Ellipse => {
            let _ = writeln!(
                p,
                "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{}\"/>",
                f(cx), f(cy), f(w / 2.0), f(h / 2.0), fill_attr, stroke, f(sw)
            );
        }
        ShapeKind::Diamond => {
            let _ = writeln!(
                p,
                "<polygon points=\"{},{} {},{} {},{} {},{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{}\" stroke-linejoin=\"round\"/>",
                f(cx), f(y), f(x + w), f(cy), f(cx), f(y + h), f(x), f(cy),
                fill_attr, stroke, f(sw)
            );
        }
        ShapeKind::Triangle => {
            let _ = writeln!(
                p,
                "<polygon points=\"{},{} {},{} {},{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{}\" stroke-linejoin=\"round\"/>",
                f(cx), f(y), f(x + w), f(y + h), f(x), f(y + h),
                fill_attr, stroke, f(sw)
            );
        }
        _ => {}
    }
    // BPMN decorations
    match kind {
        ShapeKind::EndEvent => {
            let inset = (sw * 2.5 + 3.0).min(w.min(h) * 0.22);
            let _ = writeln!(
                p,
                "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"/>",
                f(cx), f(cy), f(w / 2.0 - inset), f(h / 2.0 - inset), stroke, f(sw)
            );
        }
        ShapeKind::ExclusiveGateway => {
            let rx = w * 0.18;
            let ry = h * 0.18;
            let _ = writeln!(
                p,
                "<path d=\"M {} {} L {} {} M {} {} L {} {}\" stroke=\"{}\" stroke-width=\"{}\" fill=\"none\"/>",
                f(cx - rx), f(cy - ry), f(cx + rx), f(cy + ry),
                f(cx - rx), f(cy + ry), f(cx + rx), f(cy - ry),
                stroke, f(sw)
            );
        }
        ShapeKind::ParallelGateway => {
            let l = w.min(h) * 0.16;
            let _ = writeln!(
                p,
                "<path d=\"M {} {} L {} {} M {} {} L {} {}\" stroke=\"{}\" stroke-width=\"{}\" fill=\"none\"/>",
                f(cx - l), f(cy), f(cx + l), f(cy),
                f(cx), f(cy - l), f(cx), f(cy + l),
                stroke, f(sw)
            );
        }
        ShapeKind::UserTask | ShapeKind::ServiceTask if text.trim().is_empty() => {
            // person/gear approximated with primitive shapes
            if kind == ShapeKind::UserTask {
                // head
                let hr = h * 0.09;
                let hy = cy - h * 0.16;
                let _ = writeln!(
                    p,
                    "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\"/>",
                    f(cx), f(hy), f(hr), stroke
                );
                // shoulders: half-disc approximated by an arc path
                let br = w * 0.3;
                let by = cy + h * 0.22;
                let _ = writeln!(
                    p,
                    "<path d=\"M {} {} A {} {} 0 0 0 {} {} Z\" fill=\"{}\"/>",
                    f(cx - br), f(by), f(br), f(br), f(cx + br), f(by), stroke
                );
            } else {
                // gear: ring + 6 spokes
                let gr = h * 0.14;
                let _ = writeln!(
                    p,
                    "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"/>",
                    f(cx), f(cy), f(gr), stroke, f(sw * 1.5)
                );
                for i in 0..6 {
                    let a = i as f64 * std::f64::consts::TAU / 6.0;
                    let _ = writeln!(
                        p,
                        "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\"/>",
                        f(cx + a.cos() * gr * 1.2), f(cy + a.sin() * gr * 1.2),
                        f(cx + a.cos() * gr * 1.9), f(cy + a.sin() * gr * 1.9),
                        stroke, f(sw * 1.5)
                    );
                }
            }
        }
        _ => {}
    }
    // centered label
    if !text.trim().is_empty() {
        let fs = 18.0_f64.min(h * 0.4).max(8.0);
        let lines = wrap_chars(text, w - 24.0, fs);
        let step = fs * 1.3;
        let mut y = cy - (lines.len() as f64 - 1.0) * step / 2.0 + fs * 0.9;
        for line in lines {
            text_el(p, cx, y, fs, stroke, "middle", &line);
            y += step;
        }
    }
}

fn text_item_svg(p: &mut String, rect: Rect, text: &str, font_size: f64, color: &str) {
    let fs = font_size;
    let lines = wrap_chars(text, rect.w - 8.0, fs);
    let mut y = rect.y + 4.0 + fs * 1.05;
    for line in lines {
        text_el(p, rect.x + 4.0, y, fs, color, "start", &line);
        y += fs * 1.32;
    }
}

fn comment_svg(p: &mut String, rect: Rect, author: &str, messages: &[CommentMessage], resolved: bool) {
    let (cx, cy) = (rect.center().x, rect.center().y);
    let r = rect.w.min(rect.h) / 2.0;
    let fill = if resolved { "#a1a1aa" } else { "#f59e0b" };
    let _ = writeln!(
        p,
        "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\" stroke=\"#ffffff\" stroke-width=\"2\"/>",
        f(cx), f(cy), f(r), fill
    );
    let initial = author
        .chars()
        .next()
        .map(|c| c.to_uppercase().next().unwrap_or(c))
        .unwrap_or('?')
        .to_string();
    text_el(p, cx, cy + r * 0.4, r * 1.15, "#ffffff", "middle", &initial);
    if messages.len() > 1 {
        let br = r * 0.38;
        let bx = cx + r * 0.72;
        let by = cy + r * 0.72;
        let _ = writeln!(
            p,
            "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"#ffffff\" stroke=\"#64748b\" stroke-width=\"1\"/>",
            f(bx), f(by), f(br)
        );
        text_el(p, bx, by + br * 0.4, br * 1.15, "#334155", "middle", &messages.len().to_string());
    }
}

fn item_svg(p: &mut String, board: &Board, item: &Item) {
    match item {
        Item::Frame {
            rect,
            name,
            color,
            ..
        } => {
            let _ = writeln!(p,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"10\" fill=\"white\" stroke=\"{}\" stroke-opacity=\"0.6\" stroke-width=\"1.5\"/>",
                f(rect.x), f(rect.y), f(rect.w), f(rect.h), color);
            let _ = writeln!(p,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"10\" fill=\"{}\" fill-opacity=\"0.028\"/>",
                f(rect.x), f(rect.y), f(rect.w), f(rect.h), color);
            let label = if name.trim().is_empty() { "Untitled" } else { name.as_str() };
            let width = (label.chars().count() as f64 * 8.0 + 44.0).clamp(112.0, 320.0).min(rect.w);
            if width >= 54.0 {
                let _ = writeln!(p,
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"28\" rx=\"8\" fill=\"white\" stroke=\"{}\" stroke-opacity=\"0.3\"/>",
                    f(rect.x), f(rect.y - 34.0), f(width), color);
                let _ = writeln!(p, "<circle cx=\"{}\" cy=\"{}\" r=\"4\" fill=\"{}\"/>", f(rect.x + 14.0), f(rect.y - 20.0), color);
                let max = ((width - 32.0) / 8.0) as usize;
                let mut title = label.chars().take(max).collect::<String>();
                if label.chars().count() > max { title.pop(); title.push('…'); }
                text_el(p, rect.x + 25.0, rect.y - 15.0, 14.0, INK, "start", &title);
            }
        }
        Item::Group {
            rect,
            name,
            collapsed,
            ..
        } => {
            if matches!(item, Item::Group { table: true, collapsed: false, .. }) { return; }
            if *collapsed {
                let count = board.group_members(item.id()).len();
                let label = if name.is_empty() {
                    format!("{count} items — collapsed")
                } else {
                    format!("{name} · {count} items")
                };
                let _ = writeln!(
                    p,
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"10\" fill=\"#ffffff\" stroke=\"#64748b\" stroke-width=\"1.5\"/>",
                    f(rect.x), f(rect.y), f(GROUP_CHIP_W), f(GROUP_CHIP_H)
                );
                text_el(
                    p,
                    rect.x + 12.0,
                    rect.y + GROUP_CHIP_H / 2.0 + 5.0,
                    14.0,
                    "#334155",
                    "start",
                    &label,
                );
            } else {
                let _ = writeln!(
                    p,
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#94a3b8\" stroke-width=\"1\"/>",
                    f(rect.x), f(rect.y), f(rect.w), f(rect.h)
                );
                if !name.is_empty() {
                    text_el(p, rect.x + 8.0, rect.y + 18.0, 13.0, "#64748b", "start", name);
                }
            }
        }
        Item::Sticky {
            rect,
            custom_color,
            line_spacing,
            text,
            ..
        } => {
            let fill = custom_color.clone().unwrap_or_else(|| {
                // palette fallback — mirror StickyColor::hex via the item
                item.sticky_fill().to_string()
            });
            sticky_svg(p, *rect, &fill, *line_spacing, text);
        }
        Item::Shape {
            rect,
            kind,
            fill,
            stroke,
            stroke_width,
            text,
            ..
        } => {
            if board.table_for(item.id()).is_some() {
                let _ = writeln!(p, r#"<svg x="{}" y="{}" width="{}" height="{}" overflow="hidden"><rect width="100%" height="100%" fill="{}" stroke="{}" stroke-width="{}"/>"#,
                    f(rect.x), f(rect.y), f(rect.w), f(rect.h), esc(fill.as_deref().unwrap_or("#ffffff")), esc(stroke), f(*stroke_width));
                text_el(p, 10.0, rect.h / 2.0 + 5.0, 15.0, "#1E293B", "start", text);
                p.push_str("</svg>");
            } else {
                shape_svg(p, *rect, *kind, fill.as_deref(), stroke, *stroke_width, text);
            }
        }
        Item::Text {
            rect,
            text,
            font_size,
            color,
            ..
        } => {
            text_item_svg(p, *rect, text, *font_size, color);
        }
        Item::PenStroke {
            points,
            color,
            width,
            opacity,
            ..
        } => {
            if points.len() == 1 {
                let _ = writeln!(
                    p,
                    "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\" fill-opacity=\"{}\"/>",
                    f(points[0].x),
                    f(points[0].y),
                    f(width / 2.0),
                    color,
                    f(*opacity)
                );
            } else if points.len() > 1 {
                let pts: Vec<String> = points
                    .iter()
                    .map(|pt| format!("{},{}", f(pt.x), f(pt.y)))
                    .collect();
                let _ = writeln!(
                    p,
                    "<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\" stroke-opacity=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                    pts.join(" "),
                    color,
                    f(*width),
                    f(*opacity)
                );
            }
        }
        Item::Connector {
            stroke,
            stroke_width,
            arrow_start,
            arrow_end,
            ..
        } => {
            let (a, b) = board.connector_endpoints(item);
            if let (Some(a), Some(b)) = (a, b) {
                let _ = writeln!(
                    p,
                    "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"round\"/>",
                    f(a.x), f(a.y), f(b.x), f(b.y), stroke, f(*stroke_width)
                );
                if *arrow_start || *arrow_end {
                    // same midpoint arrowhead as the canvas renderer
                    let back = connector_point_on_curve(a, b, 0.45);
                    let mid = connector_point_on_curve(a, b, 0.55);
                    let size = (10.0 + stroke_width).max(12.0);
                    let dx = mid.x - back.x;
                    let dy = mid.y - back.y;
                    let len = (dx * dx + dy * dy).sqrt();
                    if len > 1e-6 {
                        let (ux, uy) = (dx / len, dy / len);
                        let (px, py) = (-uy, ux);
                        let _ = writeln!(
                            p,
                            "<polygon points=\"{},{} {},{} {},{}\" fill=\"{}\"/>",
                            f(mid.x),
                            f(mid.y),
                            f(mid.x - ux * size + px * size * 0.45),
                            f(mid.y - uy * size + py * size * 0.45),
                            f(mid.x - ux * size - px * size * 0.45),
                            f(mid.y - uy * size - py * size * 0.45),
                            stroke
                        );
                    }
                }
            }
        }
        Item::Media {
            rect,
            mime,
            name,
            data,
            ..
        } => {
            let href = format!("data:{mime};base64,{}", B64.encode(data.as_ref()));
            let _ = writeln!(
                p,
                "<image href=\"{href}\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"xMidYMid slice\"/>",
                f(rect.x), f(rect.y), f(rect.w), f(rect.h)
            );
            let _ = name;
        }
        Item::Link {
            rect, url, label, ..
        } => {
            let _ = writeln!(
                p,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"#eff6ff\" stroke=\"#93c5fd\" stroke-width=\"1\"/>",
                f(rect.x), f(rect.y), f(rect.w), f(rect.h), f(rect.h / 2.0)
            );
            text_el(
                p,
                rect.x + 14.0,
                rect.center().y + 5.5,
                16.0,
                "#1e40af",
                "start",
                label,
            );
            text_el(
                p,
                rect.right() - 14.0,
                rect.center().y + 6.0,
                15.0,
                "#1e40af",
                "end",
                "↗",
            );
            let _ = url;
        }
        Item::Comment {
            rect,
            author,
            messages,
            resolved,
            ..
        } => {
            comment_svg(p, *rect, author, messages, *resolved);
        }
    }
}

/// Render `board` (or just `only` ids) to PNG bytes + RGBA pixels.
/// `scale` is pixels per world unit (2.0 ≈ retina).
pub fn render_png(
    board: &Board,
    only: Option<&[Id]>,
    scale: f64,
) -> Option<(Vec<u8>, u32, u32, Vec<u8>)> {
    let hidden = board.collapsed_hidden();
    let items: Vec<&Item> = match only {
        Some(ids) => ids
            .iter()
            .filter_map(|id| board.item(id))
            .filter(|i| !hidden.contains(i.id()))
            .collect(),
        None => board
            .items
            .iter()
            .filter(|i| !hidden.contains(i.id()))
            .collect(),
    };
    let mut bounds: Option<Rect> = None;
    for it in &items {
        let r = board.item_bounds(it);
        if r.w > 0.0 || r.h > 0.0 {
            bounds = Some(match bounds {
                Some(u) => u.union(&r),
                None => r,
            });
        }
    }
    let b = bounds.unwrap_or(Rect::new(-800.0, -500.0, 1600.0, 1000.0));
    let pad = 60.0;
    let (vx, vy) = (b.x - pad, b.y - pad);
    let (vw, vh) = (b.w + 2.0 * pad, b.h + 2.0 * pad);
    let w = ((vw * scale).round() as u32).max(1);
    let h = ((vh * scale).round() as u32).max(1);

    let mut svg = String::with_capacity(1 << 15);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\" width=\"{}\" height=\"{}\">",
        f(vx),
        f(vy),
        f(vw),
        f(vh),
        w,
        h
    );
    // opaque white canvas, same as the app
    let _ = writeln!(
        svg,
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#ffffff\"/>",
        f(vx),
        f(vy),
        f(vw),
        f(vh)
    );
    // z-order: frames first (they're already at the bottom of items)
    for it in &items {
        if matches!(it, Item::Frame { .. }) {
            item_svg(&mut svg, board, it);
        }
    }
    for it in &items {
        if !matches!(it, Item::Frame { .. }) {
            item_svg(&mut svg, board, it);
        }
    }
    svg.push_str("</svg>");

    let mut opt = resvg::usvg::Options::default();
    opt.fontdb_mut().load_system_fonts();
    let tree = resvg::usvg::Tree::from_data(svg.as_bytes(), &opt).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::default(),
        &mut pixmap.as_mut(),
    );
    let rgba = pixmap.data().to_vec();
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(&rgba, w, h, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some((png, w, h, rgba))
}

/// Render `board` (or just `only` ids) to a single-page PDF. The page
/// holds the same PNG raster used for image export, sized so the image
/// fills the page edge to edge.
pub fn render_pdf(board: &Board, only: Option<&[Id]>) -> Option<Vec<u8>> {
    let (png, w, h, _) = render_png(board, only, 2.0)?;
    let mut warnings = Vec::new();
    let image = printpdf::RawImage::decode_from_bytes(&png, &mut warnings).ok()?;
    let mut doc = printpdf::PdfDocument::new("Tuckbeam board");
    let image_id = doc.add_image(&image);
    // At 300 dpi one pixel is 0.24 pt (~0.0847 mm), so the image fills
    // the page.
    let page = printpdf::PdfPage::new(
        printpdf::Mm(w as f32 * 0.0846667),
        printpdf::Mm(h as f32 * 0.0846667),
        vec![printpdf::Op::UseXobject {
            id: image_id,
            transform: printpdf::XObjectTransform {
                dpi: Some(300.0),
                ..Default::default()
            },
        }],
    );
    let mut warnings = Vec::new();
    Some(doc.with_pages(vec![page]).save(&printpdf::PdfSaveOptions::default(), &mut warnings))
}

/// Ids that travel with a selection for export: the selection itself
/// plus connectors whose endpoints are both selected (same rule the
/// internal clipboard uses).
pub fn export_ids(ed: &crate::state::Editor) -> Vec<Id> {
    let mut ids = ed.selection.clone();
    let set: HashSet<Id> = ids.iter().cloned().collect();
    for item in &ed.doc.board.items {
        if let Item::Connector { id, from, to, .. } = item {
            if !set.contains(id) && set.contains(&from.item) && set.contains(&to.item) {
                ids.push(id.clone());
            }
        }
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_export_produces_pdf_bytes() {
        let board = Board::new("test");
        let pdf = render_pdf(&board, None).expect("pdf render");
        assert!(pdf.starts_with(b"%PDF"));
        assert!(pdf.windows(5).any(|w| w == b"%%EOF"));
    }
}
