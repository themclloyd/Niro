//! Render the color layers from the local Segoe UI Emoji font.
//!
//! egui's text pipeline can't render color glyphs, so emoji are drawn
//! once to a bitmap and stored on the board as PNG media items — they
//! then move, resize, export, and hit-test like any other media.

/// Preset emoji offered in the dock flyout.
pub const EMOJIS: &[&str] = &[
    "😀", "😂", "🤣", "😊", "😍", "🤔", "😎", "🥳", //
    "👍", "👎", "👏", "🙌", "🙏", "💪", "🤝", "👀", //
    "❤️", "🔥", "✨", "🎉", "🚀", "💡", "✅", "⭐", //
    "🌈", "🍕", "⚽", "🎂", "☕", "🎵", "📌", "💯",
];

/// On-canvas size (world units) of a dropped emoji.
pub const EMOJI_SIZE: f64 = 144.0;

use resvg::tiny_skia as sk;
use ttf_parser::{colr, Face, GlyphId, RgbaColor};

#[derive(Default)]
struct Outline(sk::PathBuilder);

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.quad_to(a, b, x, y);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.cubic_to(a, b, c, d, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

// Segoe UI Emoji uses COLR v0, a sequence of solid-color outlines.
struct Layers<'a> {
    face: &'a Face<'a>,
    path: Option<sk::Path>,
    layers: Vec<(sk::Path, RgbaColor)>,
}

impl<'a> colr::Painter<'a> for Layers<'a> {
    fn outline_glyph(&mut self, id: GlyphId) {
        let mut outline = Outline::default();
        self.face.outline_glyph(id, &mut outline);
        self.path = outline.0.finish();
    }
    fn paint(&mut self, paint: colr::Paint<'a>) {
        if let (Some(path), colr::Paint::Solid(color)) = (self.path.take(), paint) {
            self.layers.push((path, color));
        }
    }
    fn push_clip(&mut self) {}
    fn push_clip_box(&mut self, _: colr::ClipBox) {}
    fn pop_clip(&mut self) {}
    fn push_layer(&mut self, _: colr::CompositeMode) {}
    fn pop_layer(&mut self) {}
    fn push_transform(&mut self, _: ttf_parser::Transform) {}
    fn pop_transform(&mut self) {}
}

pub fn emoji_rgba(emoji: &str, px: u32) -> Option<(u32, u32, Vec<u8>)> {
    static FONT: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();
    let bytes = FONT
        .get_or_init(|| {
            let root = std::path::PathBuf::from(std::env::var_os("WINDIR")?);
            let mut data = std::fs::read(root.join("Fonts/seguiemj.ttf")).ok()?;
            // Newer Segoe fonts also contain v1 gradients. Select the embedded
            // v0 compatibility layers in our private buffer, leaving the installed font alone.
            let raw = ttf_parser::RawFace::parse(&data, 0).ok()?;
            let record = raw
                .table_records
                .into_iter()
                .find(|r| r.tag == ttf_parser::Tag::from_bytes(b"COLR"))?;
            let offset = record.offset as usize;
            let header = data.get_mut(offset..offset + 4)?;
            if header[..2] == [0, 1] && header[2..] != [0, 0] {
                header[1] = 0;
            }
            Some(data)
        })
        .as_ref()?;
    let face = Face::parse(bytes, 0).ok()?;
    let glyph = face.glyph_index(emoji.chars().next()?)?;
    let mut painter = Layers {
        face: &face,
        path: None,
        layers: Vec::new(),
    };
    face.paint_color_glyph(glyph, 0, RgbaColor::new(30, 29, 51, 255), &mut painter)?;
    let bounds = painter
        .layers
        .iter()
        .map(|(p, _)| p.bounds())
        .reduce(|a, b| {
            sk::Rect::from_ltrb(
                a.left().min(b.left()),
                a.top().min(b.top()),
                a.right().max(b.right()),
                a.bottom().max(b.bottom()),
            )
            .unwrap_or(a)
        })?;
    let side = px as f32;
    let scale = side * 0.94 / bounds.width().max(bounds.height());
    let tx = (side - (bounds.left() + bounds.right()) * scale) / 2.0;
    let ty = (side + (bounds.top() + bounds.bottom()) * scale) / 2.0;
    let transform = sk::Transform::from_row(scale, 0.0, 0.0, -scale, tx, ty);
    let mut bitmap = sk::Pixmap::new(px, px)?;
    for (path, c) in painter.layers {
        let mut paint = sk::Paint::default();
        paint.set_color_rgba8(c.red, c.green, c.blue, c.alpha);
        bitmap.fill_path(&path, &paint, sk::FillRule::Winding, transform, None);
    }
    let mut rgba = Vec::with_capacity(bitmap.data().len());
    for pixel in bitmap.pixels() {
        let c = pixel.demultiply();
        rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Some((px, px, rgba))
}

#[cfg(windows)]
#[test]
fn all_picker_icons_render() {
    let mut missing = Vec::new();
    for icon in EMOJIS {
        let Some((_, _, pixels)) = emoji_rgba(icon, 48) else {
            missing.push(icon);
            continue;
        };
        assert!(pixels.chunks_exact(4).any(|p| p[3] > 128), "{icon}");
    }
    assert!(missing.is_empty(), "{missing:?}");
}

/// PNG bytes for `emoji` rendered at 256px — sized for `EMOJI_SIZE` on
/// the canvas with ~2x headroom for zoomed-in views.
pub fn emoji_png(emoji: &str) -> Option<Vec<u8>> {
    let (w, h, rgba) = emoji_rgba(emoji, 256)?;
    let img = image::RgbaImage::from_raw(w, h, rgba)?;
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut buf, image::ImageFormat::Png)
        .ok()?;
    Some(buf.into_inner())
}
