//! Vi plum settings and performance HUD, using the native panel model and RGB copy path.
#![allow(dead_code)]
use std::{collections::HashMap,ffi::c_void,mem::size_of};
use super::{Band,Panel,Picture,Tone};
type Rgb = (u8, u8, u8);

const PLUM_TL: Rgb = (0x5A, 0x2E, 0x63);
const PLUM_BL: Rgb = (0x45, 0x24, 0x56);
const PLUM_TR: Rgb = (0x92, 0x4D, 0x8A);
const PLUM_BR: Rgb = (0x5B, 0x25, 0x65);
const WHITE: Rgb = (0xFF, 0xFF, 0xFF);
const IVORY: Rgb = (0xFB, 0xF3, 0xED);
const LILAC: Rgb = (0xD5, 0xA2, 0xD4);
const INK: Rgb = (0x24, 0x00, 0x38);
const PINK: Rgb = (0xFD, 0x74, 0xAF);
const DIM: Rgb = (0xB8, 0x9C, 0xC0);

const TITLE_FACE: &str = "Bahnschrift SemiBold Condensed";
const HEAD_FACE: &str = "Bahnschrift SemiBold Condensed";
const BODY_FACE: &str = "Verdana";
const CHINESE_FACE: &str = "Microsoft YaHei UI";

#[repr(C)]
struct BitmapInfoHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_pels_per_meter: i32,
    y_pels_per_meter: i32,
    clr_used: u32,
    clr_important: u32,
}

#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 1],
}

#[repr(C)]
struct GdiSize {
    cx: i32,
    cy: i32,
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
    fn DeleteDC(hdc: *mut c_void) -> i32;
    fn CreateDIBSection(
        hdc: *mut c_void,
        info: *const BitmapInfo,
        usage: u32,
        bits: *mut *mut c_void,
        section: *mut c_void,
        offset: u32,
    ) -> *mut c_void;
    fn SelectObject(hdc: *mut c_void, object: *mut c_void) -> *mut c_void;
    fn DeleteObject(object: *mut c_void) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strikeout: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> *mut c_void;
    fn SetBkMode(hdc: *mut c_void, mode: i32) -> i32;
    fn SetTextColor(hdc: *mut c_void, color: u32) -> u32;
    fn TextOutW(hdc: *mut c_void, x: i32, y: i32, text: *const u16, count: i32) -> i32;
    fn GetTextExtentPoint32W(hdc: *mut c_void, text: *const u16, count: i32, size: *mut GdiSize) -> i32;
    fn GdiFlush() -> i32;
}

const TRANSPARENT: i32 = 1;
const ANTIALIASED_QUALITY: u32 = 4;
const DEFAULT_CHARSET: u32 = 1;

type Font = (&'static str, u32, i32);

/// A DIB section to paint on: shapes into its pixels, text with GDI as it
/// comes (GDI leaves the alpha byte of the pixels it touched at 0, which
/// [`Canvas::finish`] makes solid).
struct Canvas {
    dc: *mut c_void,
    bitmap: *mut c_void,
    old: *mut c_void,
    bits: *mut u8,
    w: i32,
    h: i32,
    fonts: HashMap<Font, *mut c_void>,
    chinese: bool,
}

impl Canvas {
    fn new(w: u32, h: u32, chinese: bool) -> Option<Canvas> {
        let info = BitmapInfo {
            header: BitmapInfoHeader {
                size: size_of::<BitmapInfoHeader>() as u32,
                width: w as i32,
                height: -(h as i32),
                planes: 1,
                bit_count: 32,
                compression: 0,
                size_image: 0,
                x_pels_per_meter: 0,
                y_pels_per_meter: 0,
                clr_used: 0,
                clr_important: 0,
            },
            colors: [0],
        };
        // SAFETY: a DC and a DIB section of our own, released in `drop`.
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, 0, &mut bits, std::ptr::null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            SetBkMode(dc, TRANSPARENT);
            Some(Canvas { dc, bitmap, old, bits: bits.cast(), w: w as i32, h: h as i32, fonts: HashMap::new(), chinese })
        }
    }

    fn px(&mut self) -> &mut [u8] {
        // SAFETY: the DIB section's pixels, 4 bytes each, ours while the canvas lives; GDI's
        // drawing so far is finished first.
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize)
        }
    }

    fn font(&mut self, (face, px, weight): Font) -> *mut c_void {
        let face = if self.chinese { CHINESE_FACE } else { face };
        *self.fonts.entry((face, px, weight)).or_insert_with(|| {
            let name: Vec<u16> = face.encode_utf16().chain([0]).collect();
            // SAFETY: a font of our own, deleted in `drop`.
            unsafe { CreateFontW(-(px as i32), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, 0, 0, ANTIALIASED_QUALITY, 0, name.as_ptr()) }
        })
    }

    fn width(&mut self, text: &str, font: Font) -> f32 {
        let f = self.font(font);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = GdiSize { cx: 0, cy: 0 };
        // SAFETY: our DC and font; the text and size are ours.
        unsafe {
            SelectObject(self.dc, f);
            GetTextExtentPoint32W(self.dc, wide.as_ptr(), wide.len() as i32, &mut size);
        }
        size.cx as f32
    }

    /// Text at `x` with its middle at `mid`.
    fn text(&mut self, x: f32, mid: f32, text: &str, font: Font, (r, g, b): Rgb) {
        let f = self.font(font);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let top = mid - font.1 as f32 * if font.0 == BODY_FACE { 0.70 } else { 0.62 };
        // SAFETY: our DC and font; the text is ours.
        unsafe {
            SelectObject(self.dc, f);
            SetTextColor(self.dc, u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16);
            TextOutW(self.dc, x.round() as i32, top.round() as i32, wide.as_ptr(), wide.len() as i32);
        }
    }

    fn text_right(&mut self, right: f32, mid: f32, text: &str, font: Font, rgb: Rgb) {
        let w = self.width(text, font);
        self.text(right - w, mid, text, font, rgb);
    }

    /// `text` cut with "…" to fit `room`.
    fn fitted(&mut self, text: &str, font: Font, room: f32) -> String {
        if self.width(text, font) <= room {
            return text.to_owned();
        }
        let chars: Vec<char> = text.chars().collect();
        for n in (0..chars.len()).rev() {
            let cut = chars[..n].iter().collect::<String>().trim_end().to_owned() + "…";
            if self.width(&cut, font) <= room {
                return cut;
            }
        }
        String::new()
    }

    /// `text` broken into lines no wider than `room`.
    fn wrap(&mut self, text: &str, font: Font, room: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        let cjk = text.chars().any(|c| !c.is_ascii());
        let pieces: Vec<String> =
            if cjk { text.chars().map(String::from).collect() } else { text.split_whitespace().map(|w| format!("{w} ")).collect() };
        for p in pieces {
            let next = format!("{line}{p}");
            if !line.is_empty() && self.width(next.trim_end(), font) > room {
                lines.push(line.trim_end().to_owned());
                line = p;
            } else {
                line = next;
            }
        }
        if !line.trim().is_empty() {
            lines.push(line.trim_end().to_owned());
        }
        lines
    }

    /// `rgb` over pixel `(x, y)` by `a`; `solid`: the pixel becomes as solid as that much of it.
    fn put(px: &mut [u8], w: i32, h: i32, x: i32, y: i32, (r, g, b): Rgb, a: f32, solid: bool) {
        if x < 0 || y < 0 || x >= w || y >= h || a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        let i = (y * w + x) as usize * 4;
        let p = &mut px[i..i + 4];
        p[0] = mix(p[0], b, a);
        p[1] = mix(p[1], g, a);
        p[2] = mix(p[2], r, a);
        if solid {
            let old = if p[3] == 0 { 255.0 } else { f32::from(p[3]) };
            p[3] = (old + (255.0 - old) * a).round().clamp(1.0, 255.0) as u8;
        }
    }

    fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, rgb: Rgb, a: f32, solid: bool) {
        let (w, h) = (self.w, self.h);
        let px = self.px();
        for y in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(h) {
            let cy = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).clamp(0.0, 1.0);
            for x in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(w) {
                let cx = (x1.min(x as f32 + 1.0) - x0.max(x as f32)).clamp(0.0, 1.0);
                Self::put(px, w, h, x, y, rgb, a * cx * cy, solid);
            }
        }
    }

    fn gradient(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, left: Rgb, right: Rgb) {
        let (w, h) = (self.w, self.h);
        let px = self.px();
        let span = (x1 - x0).max(1.0);
        for x in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(w) {
            let t = ((x as f32 + 0.5 - x0) / span).clamp(0.0, 1.0);
            let cx = (x1.min(x as f32 + 1.0) - x0.max(x as f32)).clamp(0.0, 1.0);
            let c = mix_rgb(left, right, t);
            for y in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(h) {
                let cy = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).clamp(0.0, 1.0);
                Self::put(px, w, h, x, y, c, cx * cy, true);
            }
        }
    }

    fn outline(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, t: f32, rgb: Rgb, a: f32) {
        self.rect(x0, y0, x1, y0 + t, rgb, a, true);
        self.rect(x0, y1 - t, x1, y1, rgb, a, true);
        self.rect(x0, y0 + t, x0 + t, y1 - t, rgb, a, true);
        self.rect(x1 - t, y0 + t, x1, y1 - t, rgb, a, true);
    }

    /// A shape by its signed distance (negative inside) over its box, smoothed at the edge.
    fn shape(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), rgb: Rgb, a: f32, solid: bool, d: impl Fn(f32, f32) -> f32) {
        let (w, h) = (self.w, self.h);
        let px = self.px();
        for y in (y0.floor() as i32 - 1).max(0)..(y1.ceil() as i32 + 1).min(h) {
            for x in (x0.floor() as i32 - 1).max(0)..(x1.ceil() as i32 + 1).min(w) {
                let cover = (0.5 - d(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0);
                if cover > 0.0 {
                    Self::put(px, w, h, x, y, rgb, a * cover, solid);
                }
            }
        }
    }

    fn capsule(&mut self, x: f32, y: f32, w: f32, h: f32, rgb: Rgb) {
        let r = h / 2.0;
        let (ax, bx, cy) = (x + r, x + w - r, y + r);
        self.shape((x, y, x + w, y + h), rgb, 1.0, true, |px, py| {
            let qx = px.clamp(ax, bx);
            ((px - qx).powi(2) + (py - cy).powi(2)).sqrt() - r
        });
    }

    fn disc(&mut self, cx: f32, cy: f32, r: f32, rgb: Rgb) {
        self.shape((cx - r, cy - r, cx + r, cy + r), rgb, 1.0, true, |px, py| ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r);
    }

    fn ring(&mut self, cx: f32, cy: f32, r: f32, t: f32, rgb: Rgb) {
        self.shape((cx - r - t, cy - r - t, cx + r + t, cy + r + t), rgb, 1.0, true, |px, py| {
            (((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r).abs() - t / 2.0
        });
    }

    fn line(&mut self, (ax, ay): (f32, f32), (bx, by): (f32, f32), t: f32, rgb: Rgb) {
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        let r = t / 2.0;
        let b = (ax.min(bx) - r, ay.min(by) - r, ax.max(bx) + r, ay.max(by) + r);
        self.shape(b, rgb, 1.0, true, |px, py| {
            let s = (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0);
            ((px - ax - s * dx).powi(2) + (py - ay - s * dy).powi(2)).sqrt() - r
        });
    }

    /// A chevron pointing left or right, its middle at `(x, y)`, `h` high.
    fn chevron(&mut self, x: f32, y: f32, h: f32, right: bool, rgb: Rgb) {
        let w = h * 0.45 * if right { 1.0 } else { -1.0 };
        let t = (h * 0.13).max(1.4);
        self.line((x - w / 2.0, y - h / 2.0), (x + w / 2.0, y), t, rgb);
        self.line((x + w / 2.0, y), (x - w / 2.0, y + h / 2.0), t, rgb);
    }

    /// The picture as RGBA: GDI's letters (alpha left at 0) made solid.
    fn finish(mut self) -> Vec<[u8; 4]> {
        self.px().chunks_exact(4).map(|p| [p[2], p[1], p[0], if p[3] == 0 { 255 } else { p[3] }]).collect()
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: objects created by `new` and `font`, deselected before deletion.
        unsafe {
            SelectObject(self.dc, self.old);
            // Deleting the DC releases its selected font before the cached
            // fonts are deleted. GDI rejects deletion of a selected font.
            DeleteDC(self.dc);
            for &f in self.fonts.values() {
                DeleteObject(f);
            }
            DeleteObject(self.bitmap);
        }
    }
}

fn mix(a: u8, b: u8, t: f32) -> u8 {
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round().clamp(0.0, 255.0) as u8
}

fn mix_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    (mix(a.0, b.0, t), mix(a.1, b.1, t), mix(a.2, b.2, t))
}


/// True for the live Tequila settings panel, not notices or achievements.
pub(super) fn is_vi_settings_menu(panel: &Panel) -> bool {
    panel.columns >= 70
        && panel.rows.first().is_some_and(|row| {
            row.band == Band::Title
                && row.spans.len() >= 2
                && row.spans[0].text.trim().eq_ignore_ascii_case("Settings")
        })
        && panel.rows.iter().filter(|row| row.band == Band::Rule).count() >= 2
}

fn menu_local(output: (u32, u32), cursor: [f32; 2]) -> Option<(f32, f32)> {
    let (width, height) = output;
    if width == 0 || height == 0 || !cursor[0].is_finite() || !cursor[1].is_finite() {
        return None;
    }
    let k = (width as f32 / 1920.0).min(height as f32 / 1080.0);
    if !k.is_finite() || k <= 0.0 { return None; }
    let x = (cursor[0] * width as f32 - (width as f32 - 1920.0 * k) * 0.5) / k;
    let y = (cursor[1] * height as f32 - (height as f32 - 1080.0 * k) * 0.5) / k;
    Some((x, y))
}

/// Hit testing for the VI menu's 1920x1080 design surface.
pub(super) fn menu_hit(
    panel: &Panel,
    output: (u32, u32),
    cursor: [f32; 2],
) -> Option<super::MenuHit> {
    if !is_vi_settings_menu(panel) { return None; }
    let (x, y) = menu_local(output, cursor)?;
    let tabs = panel.rows.first()?.spans.len().saturating_sub(1);
    if (20.0..76.0).contains(&y) && (1830.0..1888.0).contains(&x) {
        return Some(super::MenuHit::Close);
    }
    if tabs > 0 && (96.0..148.0).contains(&y) && (33.0..1887.0).contains(&x) {
        return Some(super::MenuHit::Tab((((x - 33.0) / 1854.0 * tabs as f32) as usize).min(tabs - 1)));
    }
    if (875.0..940.0).contains(&y) {
        if (1042.0..1292.0).contains(&x) { return Some(super::MenuHit::Previous); }
        if (1320.0..1570.0).contains(&x) { return Some(super::MenuHit::Apply); }
        if (1598.0..1848.0).contains(&x) { return Some(super::MenuHit::Next); }
    }
    if (43.0..970.0).contains(&x) && (220.0..962.0).contains(&y) {
        return Some(super::MenuHit::Row(((y - 220.0) / 53.0) as usize));
    }
    None
}

/// Converts the pointer to the panel's original slider columns.
pub(super) fn slider_column(
    panel: &Panel,
    output: (u32, u32),
    cursor: [f32; 2],
    dragging: bool,
) -> Option<f32> {
    if !is_vi_settings_menu(panel) { return None; }
    let (x, y) = menu_local(output, cursor)?;
    let (slot, start, end, reset_len) = panel.rows.iter().skip(4).take(14).enumerate()
        .find_map(|(slot, row)| match row.band {
            Band::Slider { start, end, .. } => {
                let reset_len = row.spans.get(2).map_or(7.0, |span| span.text.trim().len() as f32);
                Some((slot, start, end, reset_len))
            }
            _ => None,
        })?;
    let top = 220.0 + 53.0 * slot as f32;
    if !dragging && !(top..top + 49.0).contains(&y) { return None; }

    // The FOV handler consumes native panel columns (not normalized values).
    // The VI slider is drawn from 34..57, with its reset chip at column 60.
    let reset_left = 865.0;
    let reset_right = 960.0;
    if (reset_left..reset_right).contains(&x) && (top + 25.0..top + 49.0).contains(&y) {
        return Some(f32::from(end) + 3.0
            + (x - reset_left) / (reset_right - reset_left) * reset_len);
    }
    let track_left = 610.0;
    let track_right = 850.0;
    if !dragging && !(track_left..=track_right).contains(&x) {
        return None;
    }
    let fraction = ((x - track_left) / (track_right - track_left)).clamp(0.0, 1.0);
    Some(f32::from(start) + (f32::from(end) - f32::from(start)) * fraction)
}

pub(super) fn paint_vi_settings(panel: &Panel, w: u32, h: u32) -> Option<Picture> {
    if w<640||h<360||w>7680||h>4320{return None}
    let k=(w as f32/1920.0).min(h as f32/1080.0);
    let x=|v:f32|v*k+(w as f32-1920.0*k)*0.5;
    let y=|v:f32|v*k+(h as f32-1080.0*k)*0.5;
    let font=|face:&'static str,n:f32,b:i32|(face,(n*k).round().max(8.0) as u32,b);
    let mut c=Canvas::new(w,h,false)?;
    for iy in 0..h{
        let t=iy as f32/(h-1).max(1) as f32;
        c.gradient(0.,iy as f32,w as f32,iy as f32+1.,mix_rgb(PLUM_TL,PLUM_BL,t),mix_rgb(PLUM_TR,PLUM_BR,t));
    }
    let body=font(BODY_FACE,25.,400);
    let small=font(BODY_FACE,21.,400);
    let head=font(HEAD_FACE,34.,600);
    let title = panel.rows.first()?;
    if title.band != Band::Title || title.spans.len() < 2 { return None; }
    c.text(x(34.), y(48.), "VI", font(TITLE_FACE, 60., 600), WHITE);
    c.text(x(119.), y(50.), "SETTINGS", head, IVORY);

    // Keep the VODKA/Tequila limiter data, but place it in the VI header.
    if let Some(limiter) = panel.rows.get(1).and_then(|row| row.spans.get(1)) {
        let label = format!("LIMITER  {}", limiter.text.trim());
        let colour = if limiter.tone == Tone::Later { PINK } else { LILAC };
        let label = c.fitted(&label, small, 980. * k);
        c.text(x(430.), y(50.), &label, small, colour);
    }

    c.rect(x(1830.),y(20.),x(1888.),y(76.),INK,0.65,true);
    c.text(x(1849.),y(48.),"X",body,IVORY);
    let tabs: Vec<_> = title.spans.iter().skip(1).collect();
    let count = tabs.len();
    if count == 0 { return None; }
    let tw = 1854. / count as f32;
    for (i, t) in tabs.iter().enumerate() {
        let left = 33. + tw * i as f32;
        let active = t.tone == Tone::Value || t.text.trim().starts_with('[');
        c.rect(x(left), y(96.), x(left + tw - 6.), y(148.),
            if active { IVORY } else { INK }, if active { 1. } else { 0.42 }, true);
        let label = t.text.trim().trim_start_matches('[').trim_end_matches(']');
        let text = c.fitted(label, body, (tw - 25.) * k);
        let width = c.width(&text, body);
        c.text(x(left + tw / 2.) - width / 2., y(121.), &text, body,
            if active { INK } else { WHITE });
    }
    c.rect(x(33.),y(171.),x(980.),y(985.),INK,0.30,true);
    c.rect(x(1010.),y(171.),x(1888.),y(985.),INK,0.22,true);
    if let Some(row)=panel.rows.get(2){
        if let Some(span)=row.spans.first(){let t=c.fitted(&span.text,small,875.*k);c.text(x(54.),y(192.),&t,small,LILAC);}
    }
    let mut selected=None;
    for (i,row) in panel.rows.iter().skip(4).take(14).enumerate(){
        if row.spans.is_empty(){continue}
        let top=220.+53.*i as f32;
        let active=matches!(row.band,Band::Selected | Band::Slider { selected: true, .. });
        if active{
            c.gradient(x(43.),y(top),x(970.),y(top+49.),IVORY,LILAC);
            selected=row.spans.first().map(|s|s.text.as_str());
        }
        let color=if active{INK}else{WHITE};
        let label=c.fitted(&row.spans[0].text,body,502.*k);
        c.text(x(60.),y(top+17.),&label,body,color);
        if let Some(v)=row.spans.get(1){
            let t=c.fitted(&v.text,small,345.*k);
            c.text_right(x(950.),y(top+17.),&t,small,color);
        }
        if let Band::Slider { start, end, mark, .. } = row.band {
            let track_left=610.;
            let track_right=850.;
            let fraction=f32::from(mark)/f32::from(u16::MAX);
            let knob=(track_left+(track_right-track_left)*fraction).clamp(track_left,track_right);
            c.capsule(x(track_left),y(top+32.),(track_right-track_left)*k,8.*k,
                if active { PLUM_BL } else { (0x78,0x5D,0x85) });
            c.capsule(x(track_left),y(top+32.),(knob-track_left).max(4.)*k,8.*k,
                if active { INK } else { LILAC });
            c.disc(x(knob),y(top+36.),8.*k,if active { INK } else { IVORY });
            let reset=row.spans.get(2).map_or("[Reset]",|v|v.text.as_str());
            c.rect(x(865.),y(top+25.),x(960.),y(top+49.),INK,0.50,true);
            let reset=c.fitted(reset,small,88.*k);
            let reset_width=c.width(&reset,small);
            c.text(x(912.5)-reset_width/2.,y(top+37.),&reset,small,
                if active { IVORY } else { WHITE });
            let _native_columns=(start,end);
        }
    }
    c.text(x(1042.),y(213.),"OPTION DETAILS",head,IVORY);
    if let Some(label)=selected{
        let text=c.fitted(label,head,800.*k);
        c.text(x(1042.),y(285.),&text,head,WHITE);
    }
    let mut yy=340.;
    for row in panel.rows.iter().skip(19).take(panel.rows.len().saturating_sub(21)){
        for span in &row.spans{
            for line in c.wrap(span.text.trim(),body,790.*k){
                if yy>812.{break}
                c.text(x(1042.),y(yy),&line,body,WHITE);yy+=37.;
            }
        }
        yy+=6.;
    }
    for (left,label) in [(1042.,"< Previous"),(1320.,"Apply"),(1598.,"Next >")]{
        c.rect(x(left),y(875.),x(left+250.),y(940.),INK,0.58,true);
        let ww=c.width(label,body);c.text(x(left+125.)-ww/2.,y(907.),label,body,IVORY);
    }
    let hints = c.fitted("F1 / Esc Close   F2 FG   F3 VI Trainer   F6 First Person   F10 FPS", body, 1510. * k);
    c.text(x(34.), y(1034.), &hints, body, IVORY);
    c.text_right(x(1888.),y(1034.),"Keyboard / DualSense / Controller",small,LILAC);
    Some(Picture{width:w,height:h,pixels:c.finish().into_iter().map(|p|[p[0],p[1],p[2]]).collect()})
}


/// Keep the same one-line layout in the GDI and bitmap renderers.
pub(super) fn is_strip(panel: &Panel) -> bool {
    panel.columns == 40 && matches!(&panel.rows[..], [row] if row.spans.len() == 6
        && row.spans[0].text == "GAME" && row.spans[2].text == "OUT")
}

fn vi_fg_label(snapshot: &super::tequila_perf::PerfSnapshot) -> String {
    let active = snapshot.fg_backend.is_some()
        || snapshot.fg_shown_fps.is_some()
        || snapshot.fg_multiplier.is_some_and(|v| v.is_finite() && v >= 1.2);
    if !active {
        return "VI FG OFF".to_owned();
    }
    snapshot.fg_multiplier
        .filter(|v| v.is_finite() && *v >= 1.2)
        .map_or_else(
            || "VI FG ON".to_owned(),
            |ratio| format!("VI FG X{}", ratio.round().clamp(2.0, 4.0) as u32),
        )
}

pub(super) fn paint_tequila_performance(
    snapshot: &super::tequila_perf::PerfSnapshot,
    scale: f32,
    output: (u32, u32),
) -> Option<Picture> {
    let game = snapshot.fps.map(|v| format!("{v:.0}")).unwrap_or_else(|| "--".into());
    let out = snapshot.fg_shown_fps
        .or_else(|| snapshot.fps.zip(snapshot.fg_multiplier).map(|(base, mult)| base * mult))
        .or(snapshot.fps)
        .map(|v| format!("{v:.0}")).unwrap_or_else(|| "--".into());
    let frame = snapshot.frame_ms.map(|v| format!("{v:.1}ms")).unwrap_or_else(|| "--.-ms".into());
    let mode = vi_fg_label(snapshot);
    let panel = Panel {
        columns: 40,
        rows: vec![super::Row {
            band: Band::Plain,
            spans: vec![
                super::Span { column: 0, text: "GAME".into(), tone: Tone::Text },
                super::Span { column: 5, text: game, tone: Tone::Value },
                super::Span { column: 10, text: "OUT".into(), tone: Tone::Text },
                super::Span { column: 14, text: out, tone: Tone::Value },
                super::Span { column: 20, text: frame, tone: Tone::Fixed },
                super::Span { column: 30, text: mode.into(), tone: Tone::Fixed },
            ],
        }],
    };
    paint_performance(&panel, scale, output)
}
pub(super) fn paint_performance(panel: &Panel, scale: f32, output: (u32, u32)) -> Option<Picture> {
    if !is_strip(panel) || !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let k = (scale / 0.75).min(output.0 as f32 / 624.0).min(output.1 as f32 / 480.0);
    if k < 0.5 {
        return None;
    }
    let w = (312.0 * k).round() as u32;
    let h = (24.0 * k).round() as u32;
    let spans = &panel.rows[0].spans;
    let mode = spans[5].text.as_str();
    let mut c = Canvas::new(w, h, false)?;
    let px = |n: f32| n * k;
    let mid = (h as f32 - 1.0) / 2.0;
    let edge = (0x63, 0x45, 0x67);
    c.gradient(0., 0., w as f32, h as f32, (0x19, 0x12, 0x22), (0x32, 0x1D, 0x36));
    c.gradient(0., h as f32 - 1., w as f32, h as f32, PINK, (0x9E, 0x70, 0xDB));
    for left in [87., 163., 243.] {
        let x = px(left).round();
        c.rect(x, px(5.), x + k.max(1.).round(), px(18.), edge, 1., true);
    }
    // Fit each field separately, even when the OS substitutes another font.
    let mut field = |text: &str, x: f32, end: f32, size: f32, rgb: Rgb, align: i8| {
        let mut font = (if align < 0 { BODY_FACE } else { "Consolas" }, px(size).round() as u32, 600);
        let room = px(end - x);
        while c.width(text, font) > room && font.1 > 5 {
            font.1 -= 1;
        }
        let width = c.width(text, font);
        let at = match align {
            -1 => px(x),
            1 => px(end) - width,
            _ => px(x) + (room - width) / 2.,
        };
        c.text(at, mid, text, font, rgb);
    };
    field("GAME", 9., 43., 10., (0xDA, 0xC6, 0xE2), -1);
    field(&spans[1].text, 45., 78., 16., WHITE, 1);
    field("OUT", 96., 122., 10., (0xDA, 0xC6, 0xE2), -1);
    field(&spans[3].text, 123., 155., 16., (0xFF, 0x99, 0xC7), 1);
    field(&spans[4].text, 168., 238., 13., IVORY, 0);
    let status = if mode == "VI FG OFF" { DIM } else { (0xB0, 0xF5, 0xDB) };
    field(mode, 247., 308., 13., status, 0);
    Some(Picture { width: w, height: h, pixels: c.finish().into_iter().map(|p| [p[0], p[1], p[2]]).collect() })
}


#[cfg(test)]
mod vi_fg_label_tests {
    use super::*;
    use super::super::tequila_perf::{HudMode, PerfSnapshot};

    fn snapshot(multiplier: Option<f32>, backend: Option<&str>, shown: Option<f32>) -> PerfSnapshot {
        PerfSnapshot {
            mode: HudMode::Simple,
            fg_multiplier: multiplier,
            fg_backend: backend.map(str::to_owned),
            fg_shown_fps: shown,
            ..PerfSnapshot::default()
        }
    }

    #[test]
    fn compact_counter_labels_x2_x3_and_off_consistently() {
        assert_eq!(vi_fg_label(&snapshot(Some(2.0), Some("DLSS"), Some(120.0))), "VI FG X2");
        assert_eq!(vi_fg_label(&snapshot(Some(3.0), Some("DLSS"), Some(180.0))), "VI FG X3");
        assert_eq!(vi_fg_label(&snapshot(None, None, None)), "VI FG OFF");
    }

    #[test]
    fn active_frame_generation_without_a_known_multiplier_is_not_reported_off() {
        assert_eq!(vi_fg_label(&snapshot(None, Some("DLSS"), None)), "VI FG ON");
    }
}

#[cfg(test)]
mod vi_settings_tests {
    use super::*;
    use super::super::{MenuHit, Row, Span};

    fn panel() -> Panel {
        let span = |column, text: &str, tone| Span {
            column,
            text: text.to_owned(),
            tone,
        };
        let row = |band, spans| Row { band, spans };
        let mut rows = vec![
            row(Band::Title, vec![
                span(1, "Settings", Tone::Heading),
                span(40, "[Picture]", Tone::Value),
                span(52, "HDR & FX", Tone::Dim),
                span(64, "Controls", Tone::Dim),
            ]),
            row(Band::Plain, vec![
                span(1, "Limiter:", Tone::Dim),
                span(10, "No limit", Tone::Now),
            ]),
            row(Band::Plain, vec![span(1, "Picture settings", Tone::Text)]),
            row(Band::Rule, Vec::new()),
        ];
        rows.push(row(
            Band::Slider { selected: true, start: 34, end: 57, mark: 32768 },
            vec![
                span(2, "Panel opacity", Tone::Heading),
                span(34, "80%", Tone::Value),
                span(60, "now", Tone::Now),
            ],
        ));
        for i in 1..14 {
            rows.push(row(
                if i == 2 { Band::Selected } else { Band::Plain },
                vec![
                    span(2, &format!("Setting {i}"), Tone::Text),
                    span(34, "On", Tone::Value),
                    span(60, "now", Tone::Now),
                ],
            ));
        }
        rows.push(row(Band::Rule, Vec::new()));
        rows.push(row(Band::Plain, vec![span(1, "Description line", Tone::Text)]));
        rows.push(row(Band::Plain, vec![span(1, "Effect line", Tone::Now)]));
        rows.push(row(Band::Plain, vec![span(1, "Keyboard / controller hints", Tone::Dim)]));
        Panel { columns: 76, rows }
    }

    fn cursor(x: f32, y: f32) -> [f32; 2] {
        [x / 1920.0, y / 1080.0]
    }

    #[test]
    fn recognizes_only_the_settings_panel() {
        let panel = panel();
        assert!(is_vi_settings_menu(&panel));
        let notice = Panel {
            columns: 76,
            rows: vec![Row {
                band: Band::Title,
                spans: vec![Span { column: 1, text: "Notice".into(), tone: Tone::Heading }],
            }],
        };
        assert!(!is_vi_settings_menu(&notice));
    }

    #[test]
    fn hit_tests_close_tabs_rows_and_footer_actions() {
        let panel = panel();
        assert_eq!(menu_hit(&panel, (1920, 1080), cursor(1850.0, 48.0)), Some(MenuHit::Close));
        assert_eq!(menu_hit(&panel, (1920, 1080), cursor(960.0, 120.0)), Some(MenuHit::Tab(1)));
        assert_eq!(menu_hit(&panel, (1920, 1080), cursor(100.0, 245.0)), Some(MenuHit::Row(0)));
        assert_eq!(menu_hit(&panel, (1920, 1080), cursor(1100.0, 900.0)), Some(MenuHit::Previous));
        assert_eq!(menu_hit(&panel, (1920, 1080), cursor(1400.0, 900.0)), Some(MenuHit::Apply));
        assert_eq!(menu_hit(&panel, (1920, 1080), cursor(1700.0, 900.0)), Some(MenuHit::Next));
        assert_eq!(menu_hit(&panel, (1920, 1080), cursor(10.0, 10.0)), None);
    }

    #[test]
    fn slider_maps_the_pointer_to_the_native_setting_range() {
        let panel = panel();
        let column = slider_column(&panel, (1920, 1080), cursor(730.0, 245.0), false).unwrap();
        assert!((column - 45.5).abs() < 0.01, "unexpected native slider column: {column}");
        let reset = slider_column(&panel, (1920, 1080), cursor(900.0, 245.0), false).unwrap();
        assert!((60.0..67.0).contains(&reset), "reset chip did not map to [Reset]: {reset}");
        assert!(slider_column(&panel, (1920, 1080), cursor(500.0, 400.0), false).is_none());
        assert!(slider_column(&panel, (0, 1080), cursor(730.0, 245.0), false).is_none());
    }

    #[test]
    fn renders_the_vi_menu_at_the_requested_output_size() {
        let picture = paint_vi_settings(&panel(), 1280, 720).unwrap();
        assert_eq!((picture.width, picture.height), (1280, 720));
        assert_eq!(picture.pixels.len(), 1280 * 720);
        assert!(picture.pixels.iter().any(|pixel| *pixel != [0, 0, 0]));
    }
}
