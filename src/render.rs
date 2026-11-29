//! Bitmaps for hardware devices (feature `render`): what a key, or a dial's display section, shows.
//!
//! KnobDeck resolves what every tile shows (title, icon, kind, state); a device plugin turns that
//! into pixels at its own size with this module, so every device looks like the same family and the
//! plugin has no drawing code of its own. Nothing here knows a device: sizes come from the caller,
//! the font too (a plugin ships its own; the SDK ships none).
//!
//! ```ignore
//! let look = Look::dark();
//! let img = render_key(&KeyArt { title: "Mute", icon: Some(&icon), ..Default::default() }, 120, &look, Some(&font));
//! let jpeg = encode_jpeg(&img, 90)?;
//! ```

use ab_glyph::{Font, PxScale, ScaleFont};
use image::{imageops, ImageBuffer, Rgba};

/// Re-exported so a plugin needs no `image` / `ab_glyph` dependency of its own.
pub use ab_glyph::FontRef;
pub use image::{self, RgbaImage};

/// The colours of a device's screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// A key with nothing on it.
    pub empty: [u8; 4],
    /// A key with an action.
    pub key: [u8; 4],
    /// The text.
    pub text: [u8; 4],
    /// A bar's filled part, a selection, the layout's mark.
    pub accent: [u8; 4],
    /// A tile with an error.
    pub error: [u8; 4],
    /// A bar's empty part.
    pub track: [u8; 4],
}

impl Look {
    pub const fn dark() -> Look {
        Look {
            empty: [14, 15, 18, 255],
            key: [38, 41, 48, 255],
            text: [236, 238, 242, 255],
            accent: [64, 156, 255, 255],
            error: [168, 48, 48, 255],
            track: [66, 70, 80, 255],
        }
    }
}

/// What one key shows.
#[derive(Default, Clone)]
pub struct KeyArt<'a> {
    /// Empty = no title.
    pub title: &'a str,
    pub icon: Option<&'a RgbaImage>,
    /// There is nothing on this key.
    pub empty: bool,
    pub error: bool,
    /// A pressed or held look.
    pub active: bool,
}

/// What one dial's display section shows (its action's state).
#[derive(Default, Clone)]
pub struct DialArt<'a> {
    pub title: &'a str,
    pub icon: Option<&'a RgbaImage>,
    /// A value 0..=1 shown as a bar (a volume), when the action has one.
    pub value: Option<f32>,
    /// The layout's position: `(index, count)`, shown as dots when there are several items.
    pub position: Option<(usize, usize)>,
    pub error: bool,
}

fn px(c: [u8; 4]) -> Rgba<u8> {
    Rgba(c)
}

fn fill(img: &mut RgbaImage, x: i64, y: i64, w: u32, h: u32, c: [u8; 4]) {
    for yy in y.max(0)..(y + i64::from(h)).min(i64::from(img.height())) {
        for xx in x.max(0)..(x + i64::from(w)).min(i64::from(img.width())) {
            img.put_pixel(xx as u32, yy as u32, px(c));
        }
    }
}

/// Blend `src` over `dst` (straight alpha).
fn over(dst: Rgba<u8>, src: Rgba<u8>, coverage: f32) -> Rgba<u8> {
    let a = f32::from(src[3]) / 255.0 * coverage.clamp(0.0, 1.0);
    let mix = |d: u8, s: u8| (f32::from(d) * (1.0 - a) + f32::from(s) * a).round() as u8;
    Rgba([mix(dst[0], src[0]), mix(dst[1], src[1]), mix(dst[2], src[2]), 255])
}

/// A rounded rectangle, anti-aliased by distance at the corners.
fn round_rect(img: &mut RgbaImage, x: i64, y: i64, w: u32, h: u32, r: f32, c: [u8; 4]) {
    for yy in y.max(0)..(y + i64::from(h)).min(i64::from(img.height())) {
        for xx in x.max(0)..(x + i64::from(w)).min(i64::from(img.width())) {
            let (lx, ly) = ((xx - x) as f32 + 0.5, (yy - y) as f32 + 0.5);
            let (cx, cy) = (lx.clamp(r, w as f32 - r), ly.clamp(r, h as f32 - r));
            let d = ((lx - cx).powi(2) + (ly - cy).powi(2)).sqrt();
            let cover = (r - d + 0.5).clamp(0.0, 1.0);
            if cover > 0.0 {
                let p = *img.get_pixel(xx as u32, yy as u32);
                img.put_pixel(xx as u32, yy as u32, over(p, px(c), cover));
            }
        }
    }
}

/// Draw `icon` scaled to fit the `w × h` box at (`x`, `y`), centred, keeping its proportions.
fn draw_icon(img: &mut RgbaImage, icon: &RgbaImage, x: i64, y: i64, w: u32, h: u32) {
    if icon.width() == 0 || icon.height() == 0 || w == 0 || h == 0 {
        return;
    }
    let scale = (w as f32 / icon.width() as f32).min(h as f32 / icon.height() as f32);
    let (tw, th) = (((icon.width() as f32 * scale).round() as u32).max(1), ((icon.height() as f32 * scale).round() as u32).max(1));
    let small = imageops::resize(icon, tw, th, imageops::FilterType::Triangle);
    let (ox, oy) = (x + i64::from(w - tw.min(w)) / 2, y + i64::from(h - th.min(h)) / 2);
    for (sx, sy, p) in small.enumerate_pixels() {
        let (dx, dy) = (ox + i64::from(sx), oy + i64::from(sy));
        if dx < 0 || dy < 0 || dx >= i64::from(img.width()) || dy >= i64::from(img.height()) {
            continue;
        }
        let d = *img.get_pixel(dx as u32, dy as u32);
        img.put_pixel(dx as u32, dy as u32, over(d, *p, 1.0));
    }
}

/// The width of `text` at `size` px.
pub fn text_width(font: &FontRef<'_>, size: f32, text: &str) -> f32 {
    let f = font.as_scaled(PxScale::from(size));
    text.chars().map(|c| f.h_advance(f.glyph_id(c))).sum()
}

/// `text` cut with an ellipsis to fit `max` px at `size`.
fn fit_text(font: &FontRef<'_>, size: f32, text: &str, max: f32) -> String {
    if text_width(font, size, text) <= max {
        return text.to_owned();
    }
    let mut out: String = text.to_owned();
    while !out.is_empty() && text_width(font, size, &format!("{out}…")) > max {
        out.pop();
    }
    format!("{}…", out.trim_end())
}

/// Draw one line of `text` with its baseline-centred box at (`x`, `y`) = the top-left of the line box.
fn draw_text(img: &mut RgbaImage, font: &FontRef<'_>, size: f32, text: &str, x: f32, y: f32, c: [u8; 4]) {
    let scaled = font.as_scaled(PxScale::from(size));
    let mut caret = x;
    let baseline = y + scaled.ascent();
    for ch in text.chars() {
        let id = scaled.glyph_id(ch);
        let glyph = id.with_scale_and_position(PxScale::from(size), ab_glyph::point(caret, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let b = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let (xx, yy) = (b.min.x as i64 + i64::from(gx), b.min.y as i64 + i64::from(gy));
                if xx >= 0 && yy >= 0 && xx < i64::from(img.width()) && yy < i64::from(img.height()) {
                    let p = *img.get_pixel(xx as u32, yy as u32);
                    img.put_pixel(xx as u32, yy as u32, over(p, px(c), cov));
                }
            });
        }
        caret += scaled.h_advance(id);
    }
}

fn centred_text(img: &mut RgbaImage, font: &FontRef<'_>, size: f32, text: &str, cx: f32, y: f32, max: f32, c: [u8; 4]) {
    let t = fit_text(font, size, text, max);
    let w = text_width(font, size, &t);
    draw_text(img, font, size, &t, cx - w / 2.0, y, c);
}

/// One key, `size × size` px.
pub fn render_key(art: &KeyArt<'_>, size: u32, look: &Look, font: Option<&FontRef<'_>>) -> RgbaImage {
    let mut img = ImageBuffer::from_pixel(size, size, px(look.empty));
    if art.empty {
        return img;
    }
    let s = size as f32;
    let margin = (s * 0.04).round() as i64;
    let body = if art.error { look.error } else if art.active { look.accent } else { look.key };
    round_rect(&mut img, margin, margin, size - 2 * margin as u32, size - 2 * margin as u32, s * 0.14, body);
    let has_title = font.is_some() && !art.title.is_empty();
    let pad = (s * 0.14).round() as i64;
    let title_h = if has_title { (s * 0.2).round() as i64 } else { 0 };
    if let Some(icon) = art.icon {
        let box_h = size as i64 - 2 * pad - title_h;
        draw_icon(&mut img, icon, pad, pad, (size as i64 - 2 * pad).max(1) as u32, box_h.max(1) as u32);
    }
    if let (true, Some(font)) = (has_title, font) {
        let fs = s * 0.15;
        centred_text(&mut img, font, fs, art.title, s / 2.0, s - pad as f32 - fs * 1.1, s - 2.0 * pad as f32, look.text);
    }
    img
}

/// One dial's display section, `w × h` px: the icon on the left, the title and a value bar beside
/// it, and the layout's position dots along the bottom.
pub fn render_dial(art: &DialArt<'_>, w: u32, h: u32, look: &Look, font: Option<&FontRef<'_>>) -> RgbaImage {
    let mut img = ImageBuffer::from_pixel(w, h, px(look.empty));
    let pad = (h as f32 * 0.1).round() as i64;
    round_rect(&mut img, 2, 2, w.saturating_sub(4), h.saturating_sub(4), h as f32 * 0.12, if art.error { look.error } else { look.key });
    let icon_box = (h as i64 - 2 * pad - h as i64 / 5).max(1) as u32;
    if let Some(icon) = art.icon {
        draw_icon(&mut img, icon, pad, pad, icon_box, icon_box);
    }
    let text_x = pad + i64::from(icon_box) + pad;
    let text_w = (w as i64 - text_x - pad).max(1) as f32;
    if let (Some(font), false) = (font, art.title.is_empty()) {
        let fs = h as f32 * 0.2;
        draw_text(&mut img, font, fs, &fit_text(font, fs, art.title, text_w), text_x as f32, pad as f32, look.text);
    }
    if let Some(v) = art.value {
        let (bx, by, bw, bh) = (text_x, h as i64 / 2 + pad / 2, text_w as i64, (h as i64 / 10).max(3));
        round_rect(&mut img, bx, by, bw as u32, bh as u32, bh as f32 / 2.0, look.track);
        let filled = ((bw as f32) * v.clamp(0.0, 1.0)).round() as u32;
        if filled > 0 {
            round_rect(&mut img, bx, by, filled.max(bh as u32), bh as u32, bh as f32 / 2.0, look.accent);
        }
    }
    if let Some((i, n)) = art.position.filter(|(_, n)| *n > 1) {
        let d = (h as i64 / 14).max(3);
        let total = n as i64 * d * 2 - d;
        let x0 = (w as i64 - total) / 2;
        for k in 0..n as i64 {
            fill(&mut img, x0 + k * d * 2, h as i64 - pad - d, d as u32, d as u32, if k as usize == i { look.accent } else { look.track });
        }
    }
    img
}

/// JPEG bytes of `img` (alpha dropped), `quality` 1..=100.
pub fn encode_jpeg(img: &RgbaImage, quality: u8) -> Result<Vec<u8>, String> {
    let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.clamp(1, 100)).encode_image(&rgb).map_err(|e| e.to_string())?;
    Ok(out)
}

/// PNG bytes of `img`.
pub fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// An image from PNG bytes (an icon the host sent).
pub fn decode_png(bytes: &[u8]) -> Result<RgbaImage, String> {
    image::load_from_memory_with_format(bytes, image::ImageFormat::Png).map(|i| i.to_rgba8()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(img: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
        img.get_pixel(x, y).0
    }

    fn square(c: [u8; 4]) -> RgbaImage {
        ImageBuffer::from_pixel(16, 16, Rgba(c))
    }

    #[test]
    fn an_empty_key_is_the_empty_colour_and_a_key_has_a_rounded_body() {
        let look = Look::dark();
        let empty = render_key(&KeyArt { empty: true, ..Default::default() }, 120, &look, None);
        assert_eq!(at(&empty, 60, 60), look.empty);
        let key = render_key(&KeyArt::default(), 120, &look, None);
        assert_eq!(at(&key, 60, 60), look.key);
        assert_eq!(at(&key, 0, 0), look.empty, "outside the body");
        assert_eq!(at(&key, 5, 5), look.empty, "a rounded corner");
        assert_eq!((key.width(), key.height()), (120, 120));
    }

    #[test]
    fn an_error_or_active_key_changes_colour_and_an_icon_is_centred() {
        let look = Look::dark();
        assert_eq!(at(&render_key(&KeyArt { error: true, ..Default::default() }, 120, &look, None), 60, 90), look.error);
        let red = square([255, 0, 0, 255]);
        let img = render_key(&KeyArt { icon: Some(&red), active: true, ..Default::default() }, 120, &look, None);
        assert_eq!(at(&img, 60, 60), [255, 0, 0, 255], "the icon is in the middle");
        assert_eq!(at(&img, 12, 60), look.accent, "an active key is the accent colour around it");
    }

    #[test]
    fn a_transparent_icon_shows_the_key_through() {
        let look = Look::dark();
        let clear = square([255, 0, 0, 0]);
        let img = render_key(&KeyArt { icon: Some(&clear), ..Default::default() }, 120, &look, None);
        assert_eq!(at(&img, 60, 60), look.key);
    }

    #[test]
    fn a_dial_section_shows_a_value_bar_and_position_dots() {
        let look = Look::dark();
        let art = DialArt { value: Some(0.5), position: Some((1, 3)), ..Default::default() };
        let img = render_dial(&art, 200, 100, &look, None);
        assert_eq!((img.width(), img.height()), (200, 100));
        // The bar sits in the text column (x 80..190 here), rows 55..65: half filled.
        assert_eq!(at(&img, 90, 60), look.accent);
        assert_eq!(at(&img, 180, 60), look.track);
        let none = render_dial(&DialArt::default(), 200, 100, &look, None);
        assert_ne!(img.as_raw(), none.as_raw());
    }

    #[test]
    fn text_is_drawn_when_a_font_is_given_and_cut_to_fit() {
        let Some(font_bytes) = ["/usr/share/fonts/TTF/DejaVuSans.ttf", "/usr/share/fonts/noto/NotoSans-Regular.ttf", "/Library/Fonts/Arial.ttf", "C:\\Windows\\Fonts\\arial.ttf"]
            .iter()
            .find_map(|p| std::fs::read(p).ok())
        else {
            return; // no system font here: the drawing itself is covered above
        };
        let font = FontRef::try_from_slice(&font_bytes).unwrap();
        let look = Look::dark();
        let plain = render_key(&KeyArt::default(), 120, &look, Some(&font));
        let titled = render_key(&KeyArt { title: "Mute microphone for everyone", ..Default::default() }, 120, &look, Some(&font));
        assert_ne!(plain.as_raw(), titled.as_raw(), "the title is drawn");
        assert!(fit_text(&font, 18.0, "Mute microphone for everyone", 100.0).ends_with('…'));
        assert_eq!(fit_text(&font, 18.0, "Mute", 100.0), "Mute");
    }

    #[test]
    fn jpeg_and_png_round_trip_the_size() {
        let img = render_key(&KeyArt::default(), 120, &Look::dark(), None);
        let jpeg = encode_jpeg(&img, 90).unwrap();
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
        assert_eq!(image::load_from_memory(&jpeg).unwrap().width(), 120);
        let png = encode_png(&img).unwrap();
        assert_eq!(decode_png(&png).unwrap().dimensions(), (120, 120));
    }
}
