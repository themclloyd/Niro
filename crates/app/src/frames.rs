use crate::{alpha, glyph, icons, txt, txt_dim, ACCENT};
use egui::{pos2, vec2, Color32, FontId, Rect, Sense, Stroke, StrokeKind};
use bolod_core::Point;

const PRESETS: [(&str, Option<f64>); 6] = [
    ("Free", None),
    ("16:9", Some(16.0 / 9.0)),
    ("4:3", Some(4.0 / 3.0)),
    ("1:1", Some(1.0)),
    ("9:16", Some(9.0 / 16.0)),
    ("A4", Some(210.0 / 297.0)),
];

pub fn presets(ui: &mut egui::Ui, ratio: &mut Option<f64>) -> bool {
    let before = *ratio;
    let width = (ui.available_width() - 12.0) / 3.0;
    for row in PRESETS.chunks(3) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for &(label, value) in row {
                let (r, response) = ui.allocate_exact_size(vec2(width, 54.0), Sense::click());
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                if response.clicked() {
                    *ratio = value;
                }
                let selected = match (*ratio, value) {
                    (Some(a), Some(b)) => (a - b).abs() < 0.001,
                    (None, None) => true,
                    _ => false,
                };
                let p = ui.painter();
                let ink = if selected { ACCENT } else { txt_dim(false) };
                let fill = if selected {
                    alpha(ACCENT, 23)
                } else if response.hovered() {
                    alpha(ACCENT, 13)
                } else {
                    Color32::from_rgb(247, 248, 253)
                };
                p.rect_filled(r, 9.0, fill);
                if selected {
                    p.rect_stroke(r, 9.0, Stroke::new(1.4_f32, ink), StrokeKind::Inside);
                }
                let center = r.center_top() + vec2(0.0, 17.0);
                if let Some(v) = value {
                    let v = v as f32;
                    let h = (30.0 / v).min(21.0);
                    let icon = Rect::from_center_size(center, vec2(h * v, h));
                    p.rect_filled(icon, 3.0, alpha(ink, 18));
                    p.rect_stroke(icon, 3.0, Stroke::new(1.5_f32, ink), StrokeKind::Inside);
                } else {
                    glyph(
                        p,
                        Rect::from_center_size(center, vec2(20.0, 20.0)),
                        icons::SCAN,
                        19.0,
                        ink,
                    );
                }
                p.text(
                    r.center_bottom() - vec2(0.0, 13.0),
                    egui::Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(12.0),
                    if selected { ink } else { txt(false) },
                );
            }
        });
    }
    before != *ratio
}

pub fn default_size(ratio: Option<f64>) -> (f64, f64) {
    let ratio = ratio.unwrap_or(16.0 / 9.0);
    let height = 480.0 / ratio.max(1.0);
    (height * ratio, height)
}

// Keep the starting corner fixed in every drag direction.
pub fn constrain(start: Point, end: Point, ratio: Option<f64>) -> Point {
    let Some(ratio) = ratio else { return end };
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let h = dy.abs().max(dx.abs() / ratio);
    Point::new(start.x + (h * ratio).copysign(dx), start.y + h.copysign(dy))
}

// Screen-space title geometry is shared by painting, hit testing, and editing.
pub fn title_rect(frame: Rect, name: &str) -> Rect {
    let width = (name.chars().count() as f32 * 8.0 + 44.0)
        .clamp(112.0, 320.0)
        .min(frame.width().max(0.0));
    Rect::from_min_size(frame.left_top() - vec2(0.0, 34.0), vec2(width, 28.0))
}

pub fn surface(p: &egui::Painter, frame: Rect, color: Color32, selected: bool) {
    let radius = (frame.width().min(frame.height()) * 0.08).clamp(0.0, 10.0);
    p.rect_filled(
        frame.translate(vec2(0.0, 3.0)),
        radius,
        Color32::from_black_alpha(10),
    );
    p.rect_filled(frame, radius, Color32::WHITE);
    p.rect_filled(frame, radius, alpha(color, 7));
    p.rect_stroke(
        frame,
        radius,
        Stroke::new(1.5_f32, if selected { ACCENT } else { alpha(color, 142) }),
        StrokeKind::Inside,
    );
}

pub fn label(p: &egui::Painter, frame: Rect, name: &str, color: Color32, editing: bool) {
    let tab = title_rect(frame, name);
    if tab.width() < 54.0 && !editing {
        return;
    }
    let c = tab.left_center() + vec2(14.0, 0.0);
    p.rect_filled(tab, 8.0, Color32::WHITE);
    p.rect_stroke(
        tab,
        8.0,
        Stroke::new(1.0_f32, alpha(color, 75)),
        StrokeKind::Inside,
    );
    glyph(
        p,
        Rect::from_center_size(c, vec2(16.0, 16.0)),
        icons::FRAME,
        15.0,
        color,
    );
    if !editing {
        let mut job = egui::text::LayoutJob::simple_singleline(
            if name.trim().is_empty() {
                "Untitled".into()
            } else {
                name.into()
            },
            FontId::proportional(14.0),
            txt(false),
        );
        job.wrap.max_width = tab.width() - 36.0;
        job.wrap.max_rows = 1;
        let galley = p.layout_job(job);
        p.galley(
            pos2(tab.left() + 27.0, c.y - galley.size().y * 0.5),
            galley,
            txt(false),
        );
    }
}

pub fn dimensions(p: &egui::Painter, r: Rect, w: f64, h: f64) {
    let label = format!("{w:.0} × {h:.0}");
    let text = p.layout_no_wrap(label, FontId::proportional(12.0), Color32::WHITE);
    let badge = Rect::from_center_size(
        r.center_bottom() + vec2(0.0, 22.0),
        text.size() + vec2(18.0, 8.0),
    );
    p.rect_filled(badge, 7.0, ACCENT);
    p.galley(badge.min + vec2(9.0, 4.0), text, Color32::WHITE);
}

#[test]
fn presets_keep_ratio_in_each_quadrant() {
    for (_, ratio) in PRESETS {
        let Some(r) = ratio else { continue };
        let (w, h) = default_size(ratio);
        assert!((w / h - r).abs() < 1e-8);
        for x in [-80.0, 80.0] {
            for y in [-65.0, 65.0] {
                let end = constrain(Point::new(0.0, 0.0), Point::new(x, y), ratio);
                assert!(((end.x / end.y).abs() - r).abs() < 1e-8);
                assert!(end.x * x > 0.0 && end.y * y > 0.0);
            }
        }
    }
}
