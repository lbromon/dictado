//! Drawing in software (GDI+) into a picture in memory: no graphics driver, no web view. Sizes are at 96 dpi.
use crate::wide;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;

const PARGB: i32 = 0xE200B;
pub type Rgb = [f32; 3];
pub const RED: Rgb = [255.0, 90.0, 95.0];
pub const BLUE: Rgb = [42.0, 171.0, 238.0];
pub const AMBER: Rgb = [255.0, 196.0, 90.0];
pub const WHITE: Rgb = [240.0, 240.0, 245.0];
pub const DARK: Rgb = [24.0, 24.0, 29.0];

pub fn startup() {
    unsafe {
        let mut token = 0;
        let input = GdiplusStartupInput { GdiplusVersion: 1, DebugEventCallback: 0, SuppressBackgroundThread: 0, SuppressExternalCodecs: 0 };
        GdiplusStartup(&mut token, &input, null_mut());
    }
}

/// Moves towards `to`, most of the way in `tau` seconds, whatever the frame rate.
pub fn ease(v: &mut f32, to: f32, dt: f32, tau: f32) {
    *v += (to - *v) * (1.0 - (-dt / tau).exp());
}

pub fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

pub struct Font(*mut GpFontFamily, *mut GpFont);

impl Font {
    pub fn new(family: &str, size: f32, bold: bool) -> Font {
        let (mut fam, mut f) = (null_mut(), null_mut());
        unsafe {
            GdipCreateFontFamilyFromName(wide(family).as_ptr(), null_mut(), &mut fam);
            GdipCreateFont(fam, size, if bold { FontStyleBold } else { FontStyleRegular }, UnitWorld, &mut f);
        }
        Font(fam, f)
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteFont(self.1);
            GdipDeleteFontFamily(self.0);
        }
    }
}

pub struct Canvas {
    pub dc: HDC,
    pub size: SIZE,
    bmp: HBITMAP,
    old: HGDIOBJ,
    img: *mut GpBitmap,
    g: *mut GpGraphics,
    brush: *mut GpSolidFill,
    /// One line, and wrapped with "..." where it is cut.
    line: *mut GpStringFormat,
    wrap: *mut GpStringFormat,
}

impl Canvas {
    /// `k`: pixels per unit.
    pub fn new(size: SIZE, k: f32) -> Option<Canvas> {
        unsafe {
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            (bi.bmiHeader.biWidth, bi.bmiHeader.biHeight) = (size.cx, -size.cy);
            (bi.bmiHeader.biPlanes, bi.bmiHeader.biBitCount) = (1, 32);
            let mut bits = null_mut();
            let dc = CreateCompatibleDC(null_mut());
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp);
            let (mut img, mut g, mut brush, mut shared, mut line, mut wrap) = (null_mut(), null_mut(), null_mut(), null_mut(), null_mut(), null_mut());
            GdipCreateBitmapFromScan0(size.cx, size.cy, size.cx * 4, PARGB, bits as _, &mut img);
            GdipGetImageGraphicsContext(img as _, &mut g);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetTextRenderingHint(g, TextRenderingHintAntiAlias);
            GdipScaleWorldTransform(g, k, k, MatrixOrderPrepend);
            GdipCreateSolidFill(0, &mut brush);
            GdipStringFormatGetGenericTypographic(&mut shared);
            GdipCloneStringFormat(shared, &mut line);
            GdipSetStringFormatFlags(line, StringFormatFlagsNoWrap | StringFormatFlagsNoClip);
            GdipCloneStringFormat(shared, &mut wrap);
            GdipSetStringFormatFlags(wrap, StringFormatFlagsLineLimit);
            GdipSetStringFormatTrimming(wrap, StringTrimmingEllipsisWord);
            Some(Canvas { dc, size, bmp, old, img, g, brush, line, wrap })
        }
    }

    pub fn clear(&self, argb: u32) {
        unsafe { GdipGraphicsClear(self.g, argb) };
    }

    fn paint(&self, alpha: f32, c: Rgb) -> *mut GpBrush {
        let argb = ((alpha.clamp(0.0, 1.0) * 255.0) as u32) << 24 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
        unsafe { GdipSetSolidFillColor(self.brush, argb) };
        self.brush as _
    }

    #[allow(clippy::too_many_arguments)]
    pub fn pill(&self, x: f32, y: f32, w: f32, h: f32, r: f32, alpha: f32, c: Rgb) {
        let (mut p, d) = (null_mut(), 2.0 * r.min(w / 2.0).min(h / 2.0));
        unsafe {
            GdipCreatePath(FillModeAlternate, &mut p);
            for (cx, cy, a) in [(x, y, 180.0), (x + w - d, y, 270.0), (x + w - d, y + h - d, 0.0), (x, y + h - d, 90.0)] {
                GdipAddPathArc(p, cx, cy, d, d, a, 90.0);
            }
            GdipClosePathFigure(p);
            GdipFillPath(self.g, self.paint(alpha, c), p);
            GdipDeletePath(p);
        }
    }

    pub fn write(&self, s: &[u16], f: &Font, x: f32, y: f32, alpha: f32, c: Rgb) {
        let r = RectF { X: x, Y: y, Width: 2000.0, Height: 60.0 };
        unsafe { GdipDrawString(self.g, s.as_ptr(), s.len() as i32, f.1, &r, self.line, self.paint(alpha, c)) };
    }

    /// For the next `write_in`.
    pub fn right_to_left(&self, on: bool) {
        let f = StringFormatFlagsLineLimit | if on { StringFormatFlagsDirectionRightToLeft } else { 0 };
        unsafe { GdipSetStringFormatFlags(self.wrap, f) };
    }

    /// Wrapped at `w`, cut at `h`.
    #[allow(clippy::too_many_arguments)]
    pub fn write_in(&self, s: &[u16], f: &Font, x: f32, y: f32, w: f32, h: f32, alpha: f32, c: Rgb) {
        let r = RectF { X: x, Y: y, Width: w, Height: h };
        unsafe { GdipDrawString(self.g, s.as_ptr(), s.len() as i32, f.1, &r, self.wrap, self.paint(alpha, c)) };
    }

    pub fn width(&self, s: &[u16], f: &Font) -> f32 {
        self.measure(s, f, 4000.0, 100.0, self.line).Width
    }

    pub fn height_in(&self, s: &[u16], f: &Font, w: f32) -> f32 {
        self.measure(s, f, w, 1e6, self.wrap).Height
    }

    fn measure(&self, s: &[u16], f: &Font, w: f32, h: f32, how: *mut GpStringFormat) -> RectF {
        let (all, mut r) = (RectF { X: 0.0, Y: 0.0, Width: w, Height: h }, RectF { X: 0.0, Y: 0.0, Width: 0.0, Height: 0.0 });
        unsafe { GdipMeasureString(self.g, s.as_ptr(), s.len() as i32, f.1, &all, how, &mut r, null_mut(), null_mut()) };
        r
    }

    pub fn clip(&self, x: f32, y: f32, w: f32, h: f32) {
        unsafe { GdipSetClipRect(self.g, x, y, w, h.max(0.0), CombineModeReplace) };
    }

    pub fn unclip(&self) {
        unsafe { GdipResetClip(self.g) };
    }

    /// Before Windows reads the picture.
    pub fn flush(&self) {
        unsafe { GdipFlush(self.g, FlushIntentionSync) };
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteStringFormat(self.line);
            GdipDeleteStringFormat(self.wrap);
            GdipDeleteBrush(self.brush as _);
            GdipDeleteGraphics(self.g);
            GdipDisposeImage(self.img as _);
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
