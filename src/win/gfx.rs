//! Drawing with GDI+, which every Windows has and which costs far less memory than Direct2D.

use super::util::wide;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, HICON, ULW_ALPHA};

const PREMULTIPLIED_ARGB: i32 = 0x000E_200B;
const PIXELS: Unit = 2;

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
    pub bold: Font,
    pub small: Font,
    format: *mut GpStringFormat,
    measuring: Canvas,
}

impl Fonts {
    pub fn new(scale: f32) -> Fonts {
        unsafe {
            let mut family = null_mut();
            if GdipCreateFontFamilyFromName(wide("Segoe UI").as_ptr(), null_mut(), &mut family) != 0 {
                GdipGetGenericFontFamilySansSerif(&mut family);
            }
            let font = |size: f32, style: i32| {
                let mut font = null_mut();
                GdipCreateFont(family, size * scale, style, PIXELS, &mut font);
                Font(font)
            };
            let (regular, bold, small) = (font(13.0, 0), font(13.0, 1), font(12.0, 0));
            GdipDeleteFontFamily(family);

            let (mut typographic, mut format) = (null_mut(), null_mut());
            GdipStringFormatGetGenericTypographic(&mut typographic);
            GdipCloneStringFormat(typographic, &mut format);
            GdipSetStringFormatFlags(format, 0x1000 | 0x4000); // no wrap, no clip
            GdipSetStringFormatLineAlign(format, 1); // centered vertically
            Fonts { scale, regular, bold, small, format, measuring: Canvas::new(1, 1) }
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
        unsafe { GdipDeleteStringFormat(self.format) };
    }
}

pub struct Image(*mut GpBitmap);

impl Drop for Image {
    fn drop(&mut self) {
        unsafe { GdipDisposeImage(self.0.cast()) };
    }
}

impl Image {
    /// Loads a picture scaled to fit a square, so the 500 px original does not stay in memory.
    pub fn load(path: &Path, size: i32) -> Option<Image> {
        unsafe {
            let mut source = null_mut();
            if GdipLoadImageFromFile(wide(&path.to_string_lossy()).as_ptr(), &mut source) != 0 {
                return None;
            }
            let (mut width, mut height) = (0, 0);
            GdipGetImageWidth(source, &mut width);
            GdipGetImageHeight(source, &mut height);
            let mut bitmap = null_mut();
            let mut done = false;
            if width > 0 && height > 0
                && GdipCreateBitmapFromScan0(size, size, 0, PREMULTIPLIED_ARGB, null(), &mut bitmap) == 0
            {
                let mut graphics = null_mut();
                GdipGetImageGraphicsContext(bitmap.cast(), &mut graphics);
                GdipSetInterpolationMode(graphics, 7); // high-quality bicubic
                GdipSetPixelOffsetMode(graphics, 2);
                let fit = size as f32 / width.max(height) as f32;
                let (w, h) = (width as f32 * fit, height as f32 * fit);
                done = GdipDrawImageRect(graphics, source, (size as f32 - w) / 2.0, (size as f32 - h) / 2.0, w, h) == 0;
                GdipDeleteGraphics(graphics);
            }
            GdipDisposeImage(source);
            let image = (!bitmap.is_null()).then(|| Image(bitmap))?;
            done.then_some(image)
        }
    }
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
                GdipSetTextRenderingHint(graphics, 3); // gray antialiasing: ClearType needs an opaque background
            }
            Canvas { width, height, dc, dib, previous, bitmap, graphics }
        }
    }

    pub fn clear(&self, argb: u32) {
        unsafe { GdipGraphicsClear(self.graphics, argb) };
    }

    /// `align`: 0 left, 2 right. Text that does not fit ends with an ellipsis.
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

    pub fn image(&self, image: &Image, x: f32, y: f32, size: f32) {
        // Whole pixels keep the prescaled logo sharp.
        unsafe { GdipDrawImageRect(self.graphics, image.0.cast(), x.round(), y.round(), size, size) };
    }

    pub fn round_rect(&self, area: RectF, radius: f32, fill: u32, border: Option<u32>) {
        let (x, y, d) = (area.X, area.Y, radius * 2.0);
        let (right, bottom) = (x + area.Width - d, y + area.Height - d);
        unsafe {
            let mut path = null_mut();
            GdipCreatePath(0, &mut path);
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, right, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, right, bottom, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, bottom, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
            let mut brush = null_mut();
            GdipCreateSolidFill(fill, &mut brush);
            GdipFillPath(self.graphics, brush.cast(), path);
            GdipDeleteBrush(brush.cast());
            if let Some(border) = border {
                let mut pen = null_mut();
                GdipCreatePen1(border, 1.0, PIXELS, &mut pen);
                GdipDrawPath(self.graphics, pen, path);
                GdipDeletePen(pen);
            }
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
