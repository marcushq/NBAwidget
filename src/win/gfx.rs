//! Drawing with GDI+, which every Windows has and which costs far less memory than Direct2D.

use super::util::wide;
use nbacore::logo;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
pub use windows_sys::Win32::Graphics::GdiPlus::RectF;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, HICON, ULW_ALPHA};

const PREMULTIPLIED_ARGB: i32 = 0x000E_200B;
const PIXELS: Unit = 2;
const NO_WRAP: i32 = 0x1000 | 0x4000; // and no clipping

pub fn start() {
    unsafe {
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: 0,
            SuppressExternalCodecs: 1,
        };
        let mut token = 0;
        GdiplusStartup(&mut token, &input, null_mut());
    }
}

pub fn rect(x: f32, y: f32, width: f32, height: f32) -> RectF {
    RectF { X: x, Y: y, Width: width, Height: height }
}

pub struct Font(*mut GpFont);

impl Drop for Font {
    fn drop(&mut self) {
        unsafe { GdipDeleteFont(self.0) };
    }
}

/// The fonts for one display scale.
pub struct Fonts {
    pub scale: f32,
    pub regular: Font,
    pub medium: Font,
    pub small: Font,
    pub heading: Font,
    pub plain_heading: Font,
    pub score: Font,
    /// The score of a large game.
    pub display: Font,
    /// On the taskbar.
    pub widget: Font,
    pub strong_widget: Font,
    pub widget_score: Font,
    pub icon: Font,
    pub tiny_icon: Font,
    /// Holds the built-in fonts.
    own: *mut GpFontCollection,
    format: *mut GpStringFormat,
    measuring: Canvas,
}

impl Fonts {
    pub fn new(scale: f32) -> Fonts {
        unsafe {
            // The first of these that is installed; the last ones come with every supported Windows.
            let family = |names: &[&str]| {
                let mut family = null_mut();
                if !names.iter().any(|name| GdipCreateFontFamilyFromName(wide(name).as_ptr(), null_mut(), &mut family) == 0) {
                    GdipGetGenericFontFamilySansSerif(&mut family);
                }
                family
            };
            let font = |family: *mut GpFontFamily, size: f32| {
                let mut font = null_mut();
                GdipCreateFont(family, size * scale, 0, PIXELS, &mut font);
                Font(font)
            };
            // Inter, built in; see fonts/build.py.
            static TEXT: &[u8] = include_bytes!("../../fonts/Text.ttf");
            // The digits of the scores: Bebas Neue; see fonts/build_score.py.
            static SCORE: &[u8] = include_bytes!("../../fonts/Score.ttf");
            static STRONG: &[u8] = include_bytes!("../../fonts/Strong.ttf");
            let mut own = null_mut();
            GdipNewPrivateFontCollection(&mut own);
            for data in [TEXT, STRONG, SCORE] {
                GdipPrivateAddMemoryFont(own, data.as_ptr().cast(), data.len() as i32);
            }
            let own_family = |name: &str, fallback: &[&str]| {
                let mut result = null_mut();
                let status = GdipCreateFontFamilyFromName(wide(name).as_ptr(), own, &mut result);
                debug_assert_eq!(status, 0, "built-in font {name} is missing"); // the tests also run a debug build
                if status != 0 {
                    result = family(fallback);
                }
                result
            };
            let text = own_family("NBA Widget Text", &["Segoe UI"]);
            let strong = own_family("NBA Widget Strong", &["Segoe UI"]);
            let digits = own_family("NBA Widget Score", &["Bahnschrift Condensed", "Segoe UI"]);
            let icons = family(&["Segoe Fluent Icons", "Segoe MDL2 Assets"]);
            let (regular, small, medium) = (font(text, 14.0), font(text, 12.0), font(strong, 14.0));
            let (heading, plain_heading) = (font(strong, 16.0), font(text, 16.0));
            let (score, widget_score, display) = (font(digits, 19.0), font(digits, 18.0), font(digits, 32.0));
            let (widget, strong_widget) = (font(text, 13.0), font(strong, 13.0));
            let (icon, tiny_icon) = (font(icons, 16.0), font(icons, 12.0));
            for family in [text, strong, digits, icons] {
                GdipDeleteFontFamily(family);
            }

            let (mut typographic, mut format) = (null_mut(), null_mut());
            GdipStringFormatGetGenericTypographic(&mut typographic);
            GdipCloneStringFormat(typographic, &mut format);
            GdipSetStringFormatFlags(format, NO_WRAP);
            GdipSetStringFormatLineAlign(format, 1); // centered vertically
            Fonts {
                scale, regular, medium, small, heading, plain_heading, score, display, widget, strong_widget, widget_score, icon, tiny_icon,
                own, format, measuring: Canvas::new(1, 1),
            }
        }
    }

    pub fn width(&self, text: &str, font: &Font) -> f32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut bounds = rect(0.0, 0.0, 0.0, 0.0);
        unsafe {
            GdipMeasureString(self.measuring.graphics, text.as_ptr(), text.len() as i32, font.0,
                &rect(0.0, 0.0, 10_000.0, 1_000.0), self.format, &mut bounds, null_mut(), null_mut());
        }
        bounds.Width.ceil()
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteStringFormat(self.format);
            GdipDeletePrivateFontCollection(&mut self.own);
        }
    }
}

pub struct Image(*mut GpBitmap);

impl Drop for Image {
    fn drop(&mut self) {
        unsafe { GdipDisposeImage(self.0.cast()) };
    }
}

impl Image {
    /// Loads a logo without its empty margins, in the size it is shown, so the 500 px original does not stay in memory.
    pub fn load_logo(path: &Path, scale: f32) -> Option<Image> {
        unsafe {
            let mut raw = null_mut();
            if GdipCreateBitmapFromFile(wide(&path.to_string_lossy()).as_ptr(), &mut raw) != 0 {
                return None;
            }
            let source = Image(raw);
            let (left, top, width, height) = source.visible_part()?;

            let (slot_width, slot_height) = (logo::WIDTH * scale, logo::HEIGHT * scale);
            let mut raw = null_mut();
            let (w, h) = (slot_width.round() as i32, slot_height.round() as i32);
            if GdipCreateBitmapFromScan0(w, h, 0, PREMULTIPLIED_ARGB, null(), &mut raw) != 0 {
                return None;
            }
            let image = Image(raw);
            let (w, h) = logo::fit(width as f32, height as f32);
            let (w, h) = (w * scale, h * scale);
            let mut graphics = null_mut();
            GdipGetImageGraphicsContext(image.0.cast(), &mut graphics);
            GdipSetInterpolationMode(graphics, 7); // high-quality bicubic
            GdipSetPixelOffsetMode(graphics, 2);
            let status = GdipDrawImageRectRect(graphics, source.0.cast(), (slot_width - w) / 2.0, (slot_height - h) / 2.0, w, h,
                left as f32, top as f32, width as f32, height as f32, PIXELS, null(), 0, null_mut());
            GdipDeleteGraphics(graphics);
            (status == 0).then_some(image)
        }
    }

    fn visible_part(&self) -> Option<(usize, usize, usize, usize)> {
        const ARGB: i32 = 0x0026_200A;
        unsafe {
            let (mut width, mut height) = (0, 0);
            GdipGetImageWidth(self.0.cast(), &mut width);
            GdipGetImageHeight(self.0.cast(), &mut height);
            let all = Rect { X: 0, Y: 0, Width: width as i32, Height: height as i32 };
            let mut data: BitmapData = std::mem::zeroed();
            if GdipBitmapLockBits(self.0, &all, 1, ARGB, &mut data) != 0 {
                return None;
            }
            let (pixels, stride) = (data.Scan0 as *const u8, data.Stride as isize);
            // SAFETY: the bits stay locked during the scan, which asks only for pixels inside the picture.
            let part = logo::visible_part(width as usize, height as usize, |x, y| {
                *pixels.offset(y as isize * stride + x as isize * 4 + 3)
            });
            GdipBitmapUnlockBits(self.0, &mut data);
            part
        }
    }
}

unsafe fn round_path(area: RectF, radius: f32) -> *mut GpPath {
    let (x, y, d) = (area.X, area.Y, radius * 2.0);
    let (right, bottom) = (x + area.Width - d, y + area.Height - d);
    let mut path = null_mut();
    unsafe {
        GdipCreatePath(0, &mut path);
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, right, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, right, bottom, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, bottom, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
    }
    path
}

/// An off-screen picture with transparency.
pub struct Canvas {
    pub width: i32,
    pub height: i32,
    dc: HDC,
    dib: HBITMAP,
    previous: HGDIOBJ,
    bitmap: *mut GpBitmap,
    graphics: *mut GpGraphics,
}

impl Canvas {
    pub fn new(width: i32, height: i32) -> Canvas {
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width;
            info.bmiHeader.biHeight = -height; // top-down, as GDI+ expects
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bits = null_mut();
            let dc = CreateCompatibleDC(null_mut());
            let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let previous = SelectObject(dc, dib);
            let (mut bitmap, mut graphics) = (null_mut(), null_mut());
            if !bits.is_null() {
                GdipCreateBitmapFromScan0(width, height, width * 4, PREMULTIPLIED_ARGB, bits.cast(), &mut bitmap);
                GdipGetImageGraphicsContext(bitmap.cast(), &mut graphics);
                GdipSetSmoothingMode(graphics, 4);
                // Gray antialiasing, as ClearType needs an opaque background, and without squeezing letters into
                // the pixel grid, which would make their spacing uneven.
                GdipSetTextRenderingHint(graphics, 4);
            }
            Canvas { width, height, dc, dib, previous, bitmap, graphics }
        }
    }

    pub fn clear(&self, argb: u32) {
        unsafe { GdipGraphicsClear(self.graphics, argb) };
    }

    /// `align`: 0 left, 1 center, 2 right. Text that does not fit ends with an ellipsis.
    pub fn text(&self, fonts: &Fonts, text: &str, font: &Font, argb: u32, area: RectF, align: i32) {
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let mut brush = null_mut();
            GdipCreateSolidFill(argb, &mut brush);
            GdipSetStringFormatAlign(fonts.format, align);
            GdipSetStringFormatTrimming(fonts.format, 3);
            GdipDrawString(self.graphics, text.as_ptr(), text.len() as i32, font.0, &area, fonts.format, brush.cast());
            GdipDeleteBrush(brush.cast());
        }
    }

    /// Up to as many lines as fit, from the left.
    pub fn wrapped_text(&self, fonts: &Fonts, text: &str, font: &Font, argb: u32, area: RectF) {
        unsafe { GdipSetStringFormatFlags(fonts.format, 0x2000) }; // only whole lines
        self.text(fonts, text, font, argb, area, 0);
        unsafe { GdipSetStringFormatFlags(fonts.format, NO_WRAP) };
    }

    pub fn logo(&self, image: &Image, x: f32, y: f32, scale: f32) {
        // Whole pixels keep the prescaled logo sharp.
        let (width, height) = ((logo::WIDTH * scale).round(), (logo::HEIGHT * scale).round());
        unsafe { GdipDrawImageRect(self.graphics, image.0.cast(), x.round(), y.round(), width, height) };
    }

    pub fn fill(&self, area: RectF, argb: u32) {
        unsafe {
            let mut brush = null_mut();
            GdipCreateSolidFill(argb, &mut brush);
            GdipSetSmoothingMode(self.graphics, 3); // sharp edges
            GdipFillRectangle(self.graphics, brush.cast(), area.X, area.Y, area.Width, area.Height);
            GdipSetSmoothingMode(self.graphics, 4);
            GdipDeleteBrush(brush.cast());
        }
    }

    pub fn round_rect(&self, area: RectF, radius: f32, fill: u32, border: Option<u32>) {
        unsafe {
            let path = round_path(area, radius);
            let mut brush = null_mut();
            GdipCreateSolidFill(fill, &mut brush);
            GdipFillPath(self.graphics, brush.cast(), path);
            GdipDeleteBrush(brush.cast());
            GdipDeletePath(path);
        }
        if let Some(border) = border {
            self.outline(area, radius, 1.0, border);
        }
    }

    /// Tints a rounded area from its left (or right) edge, fading out over `reach`.
    pub fn glow_from_edge(&self, area: RectF, radius: f32, reach: f32, argb: u32, from_right: bool) {
        let (start, end) = if from_right { (area.X + area.Width, area.X + area.Width - reach) } else { (area.X, area.X + reach) };
        unsafe {
            let mut state = 0;
            GdipSaveGraphics(self.graphics, &mut state);
            // The brush would start over beyond its end.
            GdipSetClipRect(self.graphics, start.min(end), area.Y, reach, area.Height, 1);
            // One pixel longer on both sides, so that rounding does not show the start of the next turn.
            let step = if from_right { -1.0 } else { 1.0 };
            let (from, to) = (PointF { X: start - step, Y: 0.0 }, PointF { X: end + step, Y: 0.0 });
            let mut brush = null_mut();
            GdipCreateLineBrush(&from, &to, argb, argb & 0x00FF_FFFF, 0, &mut brush);
            // Slower towards the end, so that no end is visible.
            let fade = |percent: u32| argb & 0x00FF_FFFF | (argb >> 24) * percent / 100 << 24;
            let (colors, positions) = ([argb, fade(75), fade(35), fade(10), fade(0)], [0.0, 0.25, 0.6, 0.85, 1.0]);
            GdipSetLinePresetBlend(brush, colors.as_ptr(), positions.as_ptr(), colors.len() as i32);
            let path = round_path(area, radius);
            GdipFillPath(self.graphics, brush.cast(), path);
            GdipDeletePath(path);
            GdipDeleteBrush(brush.cast());
            GdipRestoreGraphics(self.graphics, state);
        }
    }

    pub fn outline(&self, area: RectF, radius: f32, thickness: f32, argb: u32) {
        unsafe {
            let path = round_path(area, radius);
            let mut pen = null_mut();
            GdipCreatePen1(argb, thickness, PIXELS, &mut pen);
            GdipDrawPath(self.graphics, pen, path);
            GdipDeletePen(pen);
            GdipDeletePath(path);
        }
    }

    pub fn clip(&self, area: Option<RectF>) {
        unsafe {
            match area {
                Some(a) => GdipSetClipRect(self.graphics, a.X, a.Y, a.Width, a.Height, 0),
                None => GdipResetClip(self.graphics),
            };
        }
    }

    /// Makes this picture the content of a layered window. Windows keeps its own copy.
    pub fn present(&self, window: HWND, x: i32, y: i32, opacity: u8) {
        unsafe {
            GdipFlush(self.graphics, 1);
            let position = POINT { x, y };
            let size = SIZE { cx: self.width, cy: self.height };
            let origin = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: opacity, AlphaFormat: 1 };
            UpdateLayeredWindow(window, null_mut(), &position, &size, self.dc, &origin, 0, &blend, ULW_ALPHA);
        }
    }

    /// The orange ball for the tray, drawn here so the program needs no image files.
    pub fn ball_icon(size: i32) -> HICON {
        let canvas = Canvas::new(size, size);
        canvas.clear(0);
        let s = size as f32 / 32.0;
        unsafe {
            let (mut brush, mut pen, mut icon) = (null_mut(), null_mut(), null_mut());
            GdipCreateSolidFill(0xFFFF_8C00, &mut brush);
            GdipCreatePen1(0xFF3C_1E0A, 2.0 * s, PIXELS, &mut pen);
            let g = canvas.graphics;
            GdipFillEllipse(g, brush.cast(), s, s, 30.0 * s, 30.0 * s);
            GdipDrawEllipse(g, pen, s, s, 30.0 * s, 30.0 * s);
            GdipDrawLine(g, pen, 16.0 * s, s, 16.0 * s, 31.0 * s);
            GdipDrawLine(g, pen, s, 16.0 * s, 31.0 * s, 16.0 * s);
            GdipDrawArc(g, pen, -14.0 * s, 4.0 * s, 24.0 * s, 24.0 * s, -70.0, 140.0);
            GdipDrawArc(g, pen, 22.0 * s, 4.0 * s, 24.0 * s, 24.0 * s, 110.0, 140.0);
            GdipDeletePen(pen);
            GdipDeleteBrush(brush.cast());
            GdipFlush(g, 1);
            GdipCreateHICONFromBitmap(canvas.bitmap, &mut icon);
            icon
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteGraphics(self.graphics);
            GdipDisposeImage(self.bitmap.cast());
            SelectObject(self.dc, self.previous);
            DeleteObject(self.dib);
            DeleteDC(self.dc);
        }
    }
}
