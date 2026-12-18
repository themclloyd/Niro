use crate::state::Editor;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use niro_core::{new_id, Item, Point, Rect};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

#[derive(Clone)]
pub struct ImageData {
    mime: String,
    name: String,
    data: Arc<[u8]>,
    width: usize,
    height: usize,
    key: String,
}

#[derive(Default)]
struct RawClipboard {
    files: Vec<PathBuf>,
    image: Option<ImageData>,
    html: Option<String>,
    text: Option<String>,
}

enum Payload {
    Media(ImageData),
    Link { url: String, label: String },
    Text(String),
    Files(Vec<PathBuf>),
}

fn with_clipboard<R>(f: impl FnOnce(&mut arboard::Clipboard) -> R) -> Option<R> {
    let mut guard = CLIPBOARD.lock().ok()?;
    if guard.is_none() {
        *guard = arboard::Clipboard::new().ok();
    }
    guard.as_mut().map(f)
}

fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn key_for_text(text: &str) -> String {
    format!("text:{:016x}", hash_bytes(text.as_bytes()))
}

fn key_for_image(width: usize, height: usize, rgba: &[u8]) -> String {
    let mut bytes = Vec::with_capacity(rgba.len() + 16);
    bytes.extend_from_slice(&(width as u64).to_le_bytes());
    bytes.extend_from_slice(&(height as u64).to_le_bytes());
    bytes.extend_from_slice(rgba);
    format!("image:{:016x}", hash_bytes(&bytes))
}

fn key_for_raw(raw: &RawClipboard) -> String {
    if !raw.files.is_empty() {
        let joined = raw
            .files
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("\u{1f}");
        return format!("files:{:016x}", hash_bytes(joined.as_bytes()));
    }
    if let Some(image) = &raw.image {
        return image.key.clone();
    }
    if let Some(html) = &raw.html {
        return format!("html:{:016x}", hash_bytes(html.as_bytes()));
    }
    if let Some(text) = &raw.text {
        return key_for_text(text);
    }
    "empty".to_string()
}

fn encode_png(rgba: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out)
        .write_image(
            rgba,
            width as u32,
            height as u32,
            image::ExtendedColorType::Rgba8,
        )
        .ok()?;
    Some(out)
}

use image::ImageEncoder as _;

fn image_raw_from_pixels(
    width: usize,
    height: usize,
    rgba: Vec<u8>,
    name: &str,
) -> Option<ImageData> {
    if width == 0 || height == 0 || rgba.len() != width * height * 4 {
        return None;
    }
    let data = encode_png(&rgba, width, height)?;
    Some(ImageData {
        mime: "image/png".into(),
        name: name.into(),
        data: Arc::from(data),
        width,
        height,
        key: key_for_image(width, height, &rgba),
    })
}

fn read_system_clipboard() -> Option<(String, RawClipboard)> {
    let files = with_clipboard(|cb| cb.get().file_list().ok())
        .flatten()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.exists())
        .collect::<Vec<_>>();
    let image = with_clipboard(|cb| cb.get().image().ok())
        .flatten()
        .and_then(|img| {
            image_raw_from_pixels(
                img.width,
                img.height,
                img.bytes.into_owned(),
                "Clipboard image.png",
            )
        });
    let html = with_clipboard(|cb| cb.get().html().ok())
        .flatten()
        .filter(|s| !s.trim().is_empty());
    let text = with_clipboard(|cb| cb.get().text().ok())
        .flatten()
        .map(|s| s.replace("\r\n", "\n"))
        .filter(|s| !s.trim().is_empty());

    let raw = RawClipboard {
        files,
        image,
        html,
        text,
    };
    Some((key_for_raw(&raw), raw))
}

fn payload_from_raw(raw: &RawClipboard) -> Option<Payload> {
    if !raw.files.is_empty() {
        return Some(Payload::Files(raw.files.clone()));
    }
    if let Some(image) = raw.image.clone() {
        return Some(Payload::Media(image));
    }
    if let Some(html) = &raw.html {
        if let Some(payload) = payload_from_html(html) {
            return Some(payload);
        }
    }
    if let Some(text) = &raw.text {
        return payload_from_text(text);
    }
    None
}

fn decode_data_uri(uri: &str) -> Option<(String, Vec<u8>)> {
    let rest = uri.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    let mime = meta.split(';').next().unwrap_or("").to_string();
    if meta
        .split(';')
        .any(|part| part.eq_ignore_ascii_case("base64"))
    {
        BASE64
            .decode(data.as_bytes())
            .ok()
            .map(|bytes| (mime, bytes))
    } else {
        Some((mime, percent_decode(data)))
    }
}

fn percent_decode(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(v) = u8::from_str_radix(hex, 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    out
}

fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{name}=");
    let pos = lower
        .match_indices(&needle)
        .map(|(i, _)| i)
        .find(|&i| i == 0 || lower.as_bytes()[i - 1].is_ascii_whitespace())?;
    let rest = &tag[pos + needle.len()..];
    let mut rest = rest.trim_start();
    if let Some(quote) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') {
        let inner = &rest[quote.len_utf8()..];
        let end = inner.find(quote).unwrap_or(inner.len());
        return Some(inner[..end].to_string());
    }
    rest = rest.trim_end_matches('/');
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    Some(rest[..end].to_string())
}

fn normalize_url(url: &str) -> Option<String> {
    let url = url.trim();
    if url.is_empty() || url.starts_with('#') || url.chars().any(char::is_whitespace) {
        return None;
    }
    if url.starts_with("www.") {
        return Some(format!("https://{url}"));
    }
    if url.contains("://") || url.starts_with("file:") || url.starts_with("mailto:") {
        return Some(url.to_string());
    }
    None
}

fn link_label(url: &str) -> String {
    let mut label = url
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .to_string();
    if label.is_empty() {
        label = url.to_string();
    }
    label.chars().take(80).collect()
}

fn decode_entities(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    decode_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn html_fragment(html: &str) -> &str {
    if let (Some(start), Some(end)) = (
        html.find("<!--StartFragment-->"),
        html.find("<!--EndFragment-->"),
    ) {
        let start = start + "<!--StartFragment-->".len();
        if start < end {
            return &html[start..end];
        }
    }
    html
}

fn payload_from_html(html: &str) -> Option<Payload> {
    let fragment = html_fragment(html);
    let img_pos = fragment.to_ascii_lowercase().find("<img");
    let link_pos = fragment.to_ascii_lowercase().find("<a ");

    match (img_pos, link_pos) {
        (Some(i), Some(l)) if i < l => payload_from_img_tag(fragment, i),
        (_, Some(l)) => payload_from_link_tag(fragment, l),
        (Some(i), None) => payload_from_img_tag(fragment, i),
        (None, None) => {
            let lower = fragment.to_ascii_lowercase();
            if lower.contains("<svg") {
                let start = lower.find("<svg").unwrap_or(0);
                let end = lower
                    .rfind("</svg>")
                    .map(|p| p + 6)
                    .unwrap_or(fragment.len());
                return media_payload(
                    "image/svg+xml",
                    "Pasted SVG.svg",
                    &fragment.as_bytes()[start..end],
                );
            }
            let text = strip_tags(fragment);
            (!text.is_empty()).then_some(Payload::Text(text))
        }
    }
}

fn tag_at(fragment: &str, pos: usize) -> Option<&str> {
    let start = fragment[..=pos].rfind('<')?;
    let end = fragment[pos..].find('>').map(|p| pos + p + 1)?;
    Some(&fragment[start..end])
}

fn payload_from_img_tag(fragment: &str, pos: usize) -> Option<Payload> {
    let tag = tag_at(fragment, pos)?;
    let src = extract_attr(tag, "src")?;
    if let Some((mime, bytes)) = decode_data_uri(&src) {
        return media_payload(&mime, "Pasted image", &bytes);
    }
    normalize_url(&src).map(|url| Payload::Link {
        url: url.clone(),
        label: link_label(&url),
    })
}

fn payload_from_link_tag(fragment: &str, pos: usize) -> Option<Payload> {
    let tag = tag_at(fragment, pos)?;
    let href = extract_attr(tag, "href")?;
    let url = normalize_url(&href)?;
    let after_tag = &fragment[pos..];
    let inner_end = after_tag.find("</a>").unwrap_or(after_tag.len());
    let label = strip_tags(&after_tag[..inner_end]);
    Some(Payload::Link {
        url,
        label: if label.is_empty() {
            link_label(&href)
        } else {
            label
        },
    })
}

pub(crate) fn is_svg_markup(text: &str) -> bool {
    let t = text.trim_start();
    t.starts_with("<svg")
        || (t.starts_with("<?xml") && t.contains("<svg"))
        || (t.starts_with("<!--") && t.contains("<svg"))
}

fn payload_from_text(text: &str) -> Option<Payload> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if is_svg_markup(text) {
        return media_payload("image/svg+xml", "Pasted SVG.svg", text.as_bytes());
    }
    if let Some(url) = normalize_url(text) {
        return Some(Payload::Link {
            label: link_label(&url),
            url,
        });
    }
    Some(Payload::Text(text.to_string()))
}

fn media_payload(mime: &str, name: &str, data: &[u8]) -> Option<Payload> {
    let mime = if mime.is_empty() {
        if data.starts_with(b"<svg") || data.starts_with(b"<?xml") {
            "image/svg+xml".to_string()
        } else {
            "application/octet-stream".to_string()
        }
    } else {
        mime.to_string()
    };
    if mime.starts_with("image/svg") || is_svg_markup(std::str::from_utf8(data).unwrap_or("")) {
        let (width, height) = svg_dimensions(data).unwrap_or((480.0, 360.0));
        return Some(Payload::Media(ImageData {
            mime: "image/svg+xml".into(),
            name: name.into(),
            data: Arc::from(data),
            width: width.round().max(1.0) as usize,
            height: height.round().max(1.0) as usize,
            key: format!("media:{}", hash_bytes(data)),
        }));
    }
    let img = image::load_from_memory(data).ok()?;
    let (width, height) = (img.width() as usize, img.height() as usize);
    Some(Payload::Media(ImageData {
        mime,
        name: name.into(),
        data: Arc::from(data),
        width,
        height,
        key: format!("media:{}", hash_bytes(data)),
    }))
}

pub fn svg_dimensions(data: &[u8]) -> Option<(usize, usize)> {
    let mut options = resvg::usvg::Options::default();
    options.fontdb_mut().load_system_fonts();
    let tree = resvg::usvg::Tree::from_data(data, &options).ok()?;
    let size = tree.size();
    Some((size.width() as usize, size.height() as usize))
}

fn mime_for_path(path: &Path) -> Option<String> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some("image/png".into()),
        "jpg" | "jpeg" => Some("image/jpeg".into()),
        "gif" => Some("image/gif".into()),
        "webp" => Some("image/webp".into()),
        "bmp" => Some("image/bmp".into()),
        "ico" => Some("image/x-icon".into()),
        "tif" | "tiff" => Some("image/tiff".into()),
        "qoi" => Some("image/qoi".into()),
        "svg" => Some("image/svg+xml".into()),
        _ => None,
    }
}

fn file_url(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    let encoded = s
        .bytes()
        .flat_map(|b| {
            if b.is_ascii_alphanumeric() || b"/._-~!$&'()*+,;=:@".contains(&b) {
                vec![b as char]
            } else {
                format!("%{b:02X}").chars().collect::<Vec<_>>()
            }
        })
        .collect::<String>();
    if cfg!(windows) {
        format!("file:///{encoded}")
    } else if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}

fn raster_dimensions(data: &[u8]) -> Option<(usize, usize)> {
    let img = image::load_from_memory(data).ok()?;
    Some((img.width() as usize, img.height() as usize))
}

fn file_payload(path: &Path) -> Option<Payload> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    if path.extension().and_then(|e| e.to_str()) == Some("url") {
        let text = std::fs::read_to_string(path).ok()?;
        let url = text
            .lines()
            .find_map(|l| l.strip_prefix("URL="))
            .and_then(normalize_url)?;
        return Some(Payload::Link { label: name, url });
    }
    let mime = mime_for_path(path)?;
    let data = std::fs::read(path).ok()?;
    let (width, height) = if mime == "image/svg+xml" {
        svg_dimensions(&data).unwrap_or((480.0, 360.0))
    } else {
        raster_dimensions(&data)
            .map(|(w, h)| (w as f64, h as f64))
            .unwrap_or((480.0, 360.0))
    };
    let key = format!("file:{}", hash_bytes(&data));
    Some(Payload::Media(ImageData {
        mime,
        name,
        data: Arc::from(data),
        width: width.round().max(1.0) as usize,
        height: height.round().max(1.0) as usize,
        key,
    }))
}

pub fn fit_size(width: usize, height: usize, max: f64) -> (f64, f64) {
    let w = width.max(1) as f64;
    let h = height.max(1) as f64;
    let scale = (max / w.max(h)).min(1.0);
    ((w * scale).max(40.0), (h * scale).max(40.0))
}

fn centered_rect(center: Point, width: f64, height: f64) -> Rect {
    Rect::new(
        center.x - width / 2.0,
        center.y - height / 2.0,
        width,
        height,
    )
}

fn media_item(image: ImageData, center: Point) -> Item {
    let (w, h) = fit_size(image.width, image.height, 480.0);
    Item::Media {
        id: new_id(),
        rect: centered_rect(center, w, h),
        mime: image.mime,
        name: image.name,
        data: image.data,
    }
}

fn link_item(url: String, label: String, center: Point) -> Item {
    let width = (label.chars().count() as f64 * 8.0 + 52.0).clamp(120.0, 520.0);
    Item::Link {
        id: new_id(),
        rect: centered_rect(center, width, 44.0),
        url,
        label,
    }
}

fn text_item(text: String, center: Point) -> Item {
    let lines = text.lines().count().max(1) as f64;
    let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(1) as f64;
    let width = (longest * 15.0 + 36.0).clamp(220.0, 680.0);
    let height = (lines * 38.0 + 22.0).max(64.0);
    Item::Text {
        id: new_id(),
        rect: centered_rect(center, width, height),
        text,
        font_size: 28.0,
        color: "#1c1917".into(),
        font_family: "handwriting".into(),
    }
}

fn layout_centered(items: &mut [Item], center: Point) {
    if items.is_empty() {
        return;
    }
    let mut union = items[0].rect();
    for item in &items[1..] {
        union = union.union(&item.rect());
    }
    let c = union.center();
    for item in items {
        item.translate(center.x - c.x, center.y - c.y);
    }
}

fn items_from_payload(payload: Payload, center: Point) -> Vec<Item> {
    match payload {
        Payload::Media(image) => vec![media_item(image, center)],
        Payload::Link { url, label } => vec![link_item(url, label, center)],
        Payload::Text(text) => vec![text_item(text, center)],
        Payload::Files(paths) => {
            let mut items = Vec::new();
            for (i, path) in paths.iter().take(12).enumerate() {
                let col = i % 3;
                let row = i / 3;
                let center = Point::new(col as f64 * 580.0, row as f64 * 460.0);
                if let Some(payload) = file_payload(path) {
                    match payload {
                        Payload::Media(image) => items.push(media_item(image, center)),
                        Payload::Link { url, label } => items.push(link_item(url, label, center)),
                        Payload::Text(text) => items.push(text_item(text, center)),
                        Payload::Files(_) => {}
                    }
                } else {
                    let url = file_url(path);
                    let label = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.to_string_lossy().into_owned());
                    items.push(link_item(url, label, center));
                }
            }
            layout_centered(&mut items, center);
            items
        }
    }
}

fn paste_center(ed: &Editor) -> Point {
    let Some(rect) = ed.canvas_rect else {
        return Point::new(0.0, 0.0);
    };
    ed.cam.to_world(rect.center(), rect.min)
}

pub fn paste(ed: &mut Editor) {
    let Some((key, raw)) = read_system_clipboard() else {
        ed.paste();
        return;
    };
    let Some(payload) = payload_from_raw(&raw) else {
        ed.status = "Clipboard is empty".into();
        return;
    };
    if ed.clipboard_key.as_deref() == Some(key.as_str()) && !ed.clipboard.is_empty() {
        ed.paste();
        return;
    }
    let center = paste_center(ed);
    let items = items_from_payload(payload, center);
    if items.is_empty() {
        ed.paste();
        return;
    }
    ed.checkpoint();
    ed.clipboard = items;
    ed.clipboard_key = Some(key);
    ed.paste_offset(0.0, 0.0);
}

fn item_text(item: &Item) -> Option<String> {
    match item {
        Item::Sticky { text, .. } | Item::Text { text, .. } | Item::Shape { text, .. } => {
            (!text.trim().is_empty()).then(|| text.clone())
        }
        Item::Link { url, .. } => Some(url.clone()),
        Item::Comment { messages, .. } => messages
            .last()
            .map(|m| m.text.clone())
            .filter(|t| !t.trim().is_empty()),
        _ => None,
    }
}

fn media_to_rgba(item: &Item) -> Option<(usize, usize, Vec<u8>)> {
    let Item::Media { mime, data, .. } = item else {
        return None;
    };
    if mime == "image/svg+xml" || is_svg_markup(std::str::from_utf8(data).unwrap_or("")) {
        let mut options = resvg::usvg::Options::default();
        options.fontdb_mut().load_system_fonts();
        let image = egui_extras::image::load_svg_bytes_with_size(
            data,
            egui::load::SizeHint::Width(1600),
            &options,
        )
        .ok()?;
        let rgba = image
            .pixels
            .iter()
            .flat_map(|p| p.to_srgba_unmultiplied())
            .collect();
        return Some((image.size[0], image.size[1], rgba));
    }
    let img = image::load_from_memory(data).ok()?.to_rgba8();
    Some((img.width() as usize, img.height() as usize, img.into_raw()))
}

fn write_text(ctx: &egui::Context, ed: &mut Editor, text: String) {
    let key = key_for_text(&text);
    if with_clipboard(|cb| cb.set_text(text.clone()).is_ok()).unwrap_or(false) {
        ed.clipboard_key = Some(key);
        ed.status = "Copied".into();
    } else {
        ctx.copy_text(text);
        ed.clipboard_key = Some(key);
        ed.status = "Copied".into();
    }
}

fn write_image(ctx: &egui::Context, ed: &mut Editor, item: &Item) {
    let Some((width, height, rgba)) = media_to_rgba(item) else {
        return;
    };
    let key = key_for_image(width, height, &rgba);
    let ok = with_clipboard(|cb| {
        cb.set_image(arboard::ImageData {
            width,
            height,
            bytes: std::borrow::Cow::Borrowed(rgba.as_slice()),
        })
        .is_ok()
    })
    .unwrap_or(false);
    if ok {
        ed.clipboard_key = Some(key);
        ed.status = "Copied image".into();
    } else {
        ctx.copy_image(egui::ColorImage::from_rgba_unmultiplied(
            [width, height],
            &rgba,
        ));
        ed.clipboard_key = Some(key);
        ed.status = "Copied image".into();
    }
}

fn write_selection(ctx: &egui::Context, ed: &mut Editor) {
    let items = ed.clipboard.clone();
    let texts = items.iter().filter_map(item_text).collect::<Vec<_>>();
    let media = items
        .iter()
        .filter(|i| matches!(i, Item::Media { .. }))
        .collect::<Vec<_>>();

    if media.len() == 1 && texts.is_empty() {
        write_image(ctx, ed, media[0]);
        return;
    }
    if !texts.is_empty() {
        write_text(ctx, ed, texts.join("\n\n"));
        return;
    }
    if let Some(item) = media.first() {
        write_image(ctx, ed, item);
        return;
    }
    write_text(ctx, ed, format!("{} Niro board item(s)", items.len()));
}

pub fn copy(ctx: &egui::Context, ed: &mut Editor, cut: bool) {
    if cut {
        ed.cut_selection();
    } else {
        ed.copy_selection();
    }
    if ed.clipboard.is_empty() {
        ed.status = "Nothing to copy".into();
        return;
    }
    write_selection(ctx, ed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_url_becomes_link() {
        let Some(Payload::Link { url, label }) = payload_from_text("https://example.com") else {
            panic!("expected link");
        };
        assert_eq!(url, "https://example.com");
        assert_eq!(label, "example.com");
    }

    #[test]
    fn svg_text_becomes_media() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="20"></svg>"#;
        let Some(Payload::Media(image)) = payload_from_text(svg) else {
            panic!("expected media");
        };
        assert_eq!(image.mime, "image/svg+xml");
        assert_eq!((image.width, image.height), (10, 20));
    }

    #[test]
    fn html_link_uses_anchor_text() {
        let html =
            r#"<p>before</p><a href="https://example.com/path">Example site</a><p>after</p>"#;
        let Some(Payload::Link { url, label }) = payload_from_html(html) else {
            panic!("expected link");
        };
        assert_eq!(url, "https://example.com/path");
        assert_eq!(label, "Example site");
    }

    #[test]
    fn html_img_data_uri_becomes_media() {
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        let html = format!(r#"<img src="data:image/png;base64,{png}">"#);
        let Some(Payload::Media(image)) = payload_from_html(&html) else {
            panic!("expected media");
        };
        assert_eq!(image.mime, "image/png");
        assert_eq!((image.width, image.height), (1, 1));
    }
}
