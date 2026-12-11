//! Vi plum settings and performance HUD, using the native panel model and RGB copy path.
#![allow(dead_code)]
use std::{collections::HashMap,ffi::c_void,mem::size_of};
use super::{Band,Panel,Picture,Tone};
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx};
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

    fn vi_icon(&mut self, x: f32, y: f32, size: f32) -> bool {
        let size = size.round().max(1.0) as i32;
        let Some(icon) = crate::host::load_vi_icon(size, size) else { return false };
        // SAFETY: GDI draws into this canvas's live DC using a shared icon.
        unsafe {
            DrawIconEx(
                HDC(self.dc), x.round() as i32, y.round() as i32, icon, size, size, 0, None, DI_NORMAL,
            ).is_ok()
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


pub(super) fn paint(panel:&Panel,w:u32,h:u32)->Option<Picture>{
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
    if !c.vi_icon(x(34.), y(18.), 64. * k) {
        c.text(x(34.), y(48.), "VI", font(TITLE_FACE, 60., 600), WHITE);
    }
    c.text(x(119.), y(50.), "SETTINGS", head, IVORY);
    if let Some(restart)=panel.rows.first()?.spans.get(1) {
        let focused=restart.tone==Tone::Value;
        c.rect(x(1570.),y(20.),x(1810.),y(76.),if focused{IVORY}else{INK},if focused{1.0}else{0.65},true);
        let label=c.fitted(restart.text.trim(),small,220.*k);
        c.text(x(1580.),y(48.),&label,small,if focused{INK}else{IVORY});
    }
    c.rect(x(1830.),y(20.),x(1888.),y(76.),INK,0.65,true);
    c.text(x(1849.),y(48.),"X",body,IVORY);
    let tabs=panel.rows.get(1)?;
    let Band::Tabs{column,..}=tabs.band else{return None};
    let count=tabs.spans.len();
    if count==0{return None}
    let tw=1854./count as f32;
    for (i,t) in tabs.spans.iter().enumerate(){
        let left=33.+tw*i as f32;
        let active=t.column==column;
        c.rect(x(left),y(96.),x(left+tw-6.),y(148.),if active{IVORY}else{INK},if active{1.}else{0.42},true);
        let text=c.fitted(t.text.trim(),body,(tw-25.)*k);
        let width=c.width(&text,body);
        c.text(x(left+tw/2.)-width/2.,y(121.),&text,body,if active{INK}else{WHITE});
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
        let active=matches!(row.band,Band::Selected);
        if active{
            c.gradient(x(43.),y(top),x(970.),y(top+49.),IVORY,LILAC);
            selected=row.spans.first().map(|s|s.text.as_str());
        }
        let color=if active{INK}else{WHITE};
        let label=c.fitted(&row.spans[0].text,body,502.*k);
        c.text(x(60.),y(top+25.),&label,body,color);
        if let Some(v)=row.spans.get(1){
            let t=c.fitted(&v.text,small,345.*k);
            c.text_right(x(950.),y(top+25.),&t,small,color);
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
    c.text(x(34.),y(1034.),"F1 / Esc  Close     F2  Frame generation     F3  Mouse     F10  FPS",body,IVORY);
    c.text_right(x(1888.),y(1034.),"Mouse / Keyboard / Controller",small,LILAC);
    Some(Picture{width:w,height:h,pixels:c.finish().into_iter().map(|p|[p[0],p[1],p[2]]).collect()})
}

/// The compact HUD uses the existing DPI-aware corner scale (0.75 at 96
/// DPI). Stacked metric rows keep it narrow without shortening the measured
/// present-rate label. The mode row carries no brand/title text, including
/// when the bitmap fallback is used. Digits have fixed right-hand anchors.
pub(super) fn paint_performance(panel: &Panel, scale: f32, output: (u32, u32)) -> Option<Picture> {
    if panel.columns != 14 || panel.rows.len() != 4 {
        return None;
    }
    let value = |row: usize| panel.rows.get(row)?.spans.get(1).map(|s| s.text.as_str());
    if !panel.rows.first()?.spans.first()?.text.is_empty()
        || panel.rows[1].spans.first()?.text != "Game FPS"
        || panel.rows[2].spans.first()?.text != "Present FPS"
        || panel.rows[3].spans.first()?.text != "Frame time"
    {
        return None;
    }
    let k = scale / 0.75;
    if !k.is_finite() || k <= 0.0 {
        return None;
    }
    let w = (144.0 * k).round() as u32;
    let h = (68.0 * k).round() as u32;
    if w > output.0 || h > output.1 {
        return None;
    }
    let mut c = Canvas::new(w, h, false)?;
    let px = |n: f32| n * k;
    let font = |face: &'static str, n: f32, weight: i32| (face, (n * k).round().max(7.0) as u32, weight);
    let background = (0x1C, 0x12, 0x25);
    c.gradient(0.0, 0.0, w as f32, h as f32, background, (0x2E, 0x1B, 0x36));
    c.outline(0.0, 0.0, w as f32, h as f32, k.max(1.0), (0x59, 0x37, 0x61), 1.0);
    c.rect(0.0, 0.0, w as f32, px(2.0), PINK, 1.0, true);
    c.text(px(10.0), px(18.0), "GAME FPS", font(BODY_FACE, 9.0, 400), DIM);
    c.text(px(10.0), px(39.0), "Present FPS", font(BODY_FACE, 10.0, 400), DIM);

    for (row, mid, height, colour) in [(1, 18.0, 24.0, WHITE), (2, 39.0, 18.0, LILAC)] {
        let text = value(row)?;
        let mut digits = font("Consolas", height, 600);
        while c.width(text, digits) > px(54.0) && digits.1 > (12.0 * k).round().max(7.0) as u32 {
            digits.1 -= 1;
        }
        c.text_right(px(134.0), px(mid), text, digits, colour);
    }

    c.rect(px(1.0), px(50.0), w as f32 - px(1.0), h as f32 - px(1.0), background, 0.70, true);
    c.line((px(10.0), px(50.0)), (px(134.0), px(50.0)), k.max(1.0), (0x58, 0x38, 0x60));
    c.text(px(10.0), px(59.0), value(3)?, font("Consolas", 10.0, 400), IVORY);

    let mode = value(0)?;
    let badge = font("Consolas", 9.0, 600);
    let badge_w = c.width(mode, badge) + px(10.0);
    let badge_right = px(134.0);
    c.capsule(badge_right - badge_w, px(52.0), badge_w, px(14.0), (0x45, 0x2A, 0x50));
    c.text_right(badge_right - px(5.0), px(59.0), mode, badge, if mode == "FG OFF" { DIM } else { LILAC });

    Some(Picture { width: w, height: h, pixels: c.finish().into_iter().map(|p| [p[0], p[1], p[2]]).collect() })
}
