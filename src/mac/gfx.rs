//! Drawing with Core Graphics and Core Text, into a picture that becomes the content of the window.

use nbacore::logo;
use objc2_core_foundation::*;
use objc2_core_graphics::*;
use objc2_core_text::*;
use std::path::Path;
use std::ptr::null_mut;

#[allow(non_snake_case)]
#[derive(Clone, Copy)]
pub struct RectF {
    pub X: f32,
    pub Y: f32,
    pub Width: f32,
    pub Height: f32,
}

pub fn rect(x: f32, y: f32, width: f32, height: f32) -> RectF {
    RectF { X: x, Y: y, Width: width, Height: height }
}

fn cg(r: &RectF) -> CGRect {
    CGRect::new(CGPoint::new(r.X as f64, r.Y as f64), CGSize::new(r.Width.max(0.0) as f64, r.Height.max(0.0) as f64))
}

fn cg_color(argb: u32) -> CFRetained<CGColor> {
    let part = |shift: u32| (argb >> shift & 0xFF) as f64 / 255.0;
    CGColor::new_srgb(part(16), part(8), part(0), part(24))
}

pub enum Font {
    Text(CFRetained<CTFont>),
    /// Drawn as lines, because the Mac does not have the icon font of Windows.
    Icon(f32),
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
    /// Slightly smaller than regular text.
    pub widget: Font,
    pub icon: Font,
    pub tiny_icon: Font,
}

impl Fonts {
    pub fn new(scale: f32) -> Fonts {
        // Inter, built in; see fonts/build.py.
        static TEXT: &[u8] = include_bytes!("../../fonts/Text.ttf");
        // The digits of the scores: Bebas Neue; see fonts/build_score.py.
        static SCORE: &[u8] = include_bytes!("../../fonts/Score.ttf");
        static STRONG: &[u8] = include_bytes!("../../fonts/Strong.ttf");
        let load = |bytes: &'static [u8]| unsafe {
            CTFontManagerCreateFontDescriptorFromData(&CFData::from_static_bytes(bytes)).expect("built-in font")
        };
        let (text, strong, digits) = (load(TEXT), load(STRONG), load(SCORE));
        let font = |descriptor: &CTFontDescriptor, size: f32| Font::Text(unsafe {
            CTFont::with_font_descriptor(descriptor, (size * scale) as f64, std::ptr::null())
        });
        Fonts {
            scale,
            regular: font(&text, 14.0),
            medium: font(&strong, 14.0),
            small: font(&text, 12.0),
            heading: font(&strong, 16.0),
            plain_heading: font(&text, 16.0),
            score: font(&digits, 19.0),
            display: font(&digits, 32.0),
            widget: font(&text, 13.0),
            icon: Font::Icon(16.0 * scale),
            tiny_icon: Font::Icon(12.0 * scale),
        }
    }

    pub fn width(&self, text: &str, font: &Font) -> f32 {
        match font {
            Font::Text(font) => (line_width(&line(text, font, 0)) as f32).ceil(),
            Font::Icon(size) => *size,
        }
    }
}

fn attributed(text: &str, font: &CTFont, argb: u32) -> CFRetained<CFAttributedString> {
    let color = cg_color(argb);
    // SAFETY: the two names belong to these types of values.
    unsafe {
        let names: [&CFString; 2] = [kCTFontAttributeName, kCTForegroundColorAttributeName];
        let values: [&CFType; 2] = [font.as_ref(), color.as_ref()];
        let attributes = CFDictionary::from_slices(&names, &values);
        CFAttributedString::new(None, Some(&CFString::from_str(text)), Some(attributes.as_opaque())).expect("text")
    }
}

fn line(text: &str, font: &CTFont, argb: u32) -> CFRetained<CTLine> {
    unsafe { CTLine::with_attributed_string(&attributed(text, font, argb)) }
}

fn line_width(line: &CTLine) -> f64 {
    unsafe { line.typographic_bounds(null_mut(), null_mut(), null_mut()) }
}

pub struct Image(CFRetained<CGImage>);

impl Image {
    /// Loads a logo without its empty margins, in the size it is shown, so the 500 px original does not stay in memory.
    pub fn load_logo(path: &Path, scale: f32) -> Option<Image> {
        let data = CFData::from_bytes(&std::fs::read(path).ok()?);
        let provider = CGDataProvider::with_cf_data(Some(&data))?;
        // SAFETY: a null decoding array means none.
        let source = unsafe {
            CGImage::with_png_data_provider(Some(&provider), std::ptr::null(), true, CGColorRenderingIntent::RenderingIntentDefault)
        }?;
        let (width, height) = (CGImage::width(Some(&source)), CGImage::height(Some(&source)));
        let whole = Canvas::new(width as i32, height as i32);
        whole.image(&source, &rect(0.0, 0.0, width as f32, height as f32));
        let (left, top, w, h) = whole.visible_part()?;
        let cropped = CGImage::with_image_in_rect(Some(&source), cg(&rect(left as f32, top as f32, w as f32, h as f32)))?;

        let (slot_width, slot_height) = (logo::WIDTH * scale, logo::HEIGHT * scale);
        let small = Canvas::new(slot_width.round() as i32, slot_height.round() as i32);
        let (w, h) = logo::fit(w as f32, h as f32);
        let (w, h) = (w * scale, h * scale);
        CGContext::set_interpolation_quality(Some(&small.context), CGInterpolationQuality::High);
        small.image(&cropped, &rect((slot_width - w) / 2.0, (slot_height - h) / 2.0, w, h));
        small.picture().map(Image)
    }
}

/// An off-screen picture with transparency. Like on Windows, y grows downwards.
pub struct Canvas {
    pub width: i32,
    pub height: i32,
    context: CFRetained<CGContext>,
}

impl Canvas {
    pub fn new(width: i32, height: i32) -> Canvas {
        // SAFETY: without a buffer of ours, the context makes and frees its own.
        let context = unsafe {
            let colors = CGColorSpace::with_name(Some(kCGColorSpaceSRGB));
            let format = CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0;
            CGBitmapContextCreate(null_mut(), width.max(1) as usize, height.max(1) as usize, 8, 0, colors.as_deref(), format)
        }.expect("cannot create a picture");
        let c = Some(&*context);
        CGContext::translate_ctm(c, 0.0, height as f64);
        CGContext::scale_ctm(c, 1.0, -1.0);
        // Gray antialiasing without the Mac's extra boldness.
        CGContext::set_allows_font_smoothing(c, false);
        CGContext::set_text_matrix(c, CGAffineTransform { a: 1.0, b: 0.0, c: 0.0, d: -1.0, tx: 0.0, ty: 0.0 });
        CGContext::save_g_state(c); // without a clip; see `clip`
        Canvas { width, height, context }
    }

    fn picture(&self) -> Option<CFRetained<CGImage>> {
        CGBitmapContextCreateImage(Some(&self.context))
    }

    /// For the window, which keeps its own copy.
    pub fn content(&self) -> Option<CFRetained<CGImage>> {
        self.picture()
    }

    fn visible_part(&self) -> Option<(usize, usize, usize, usize)> {
        let pixels = CGBitmapContextGetData(Some(&self.context)) as *const u8;
        let stride = CGBitmapContextGetBytesPerRow(Some(&self.context));
        if pixels.is_null() {
            return None;
        }
        // SAFETY: the scan asks only for pixels inside the picture; the rows start at the top.
        logo::visible_part(self.width as usize, self.height as usize, |x, y| unsafe { *pixels.add(y * stride + x * 4 + 3) })
    }

    pub fn clear(&self, argb: u32) {
        let all = rect(0.0, 0.0, self.width as f32, self.height as f32);
        CGContext::clear_rect(Some(&self.context), cg(&all));
        if argb != 0 {
            self.fill(all, argb);
        }
    }

    fn set_fill(&self, argb: u32) {
        CGContext::set_fill_color_with_color(Some(&self.context), Some(&cg_color(argb)));
    }

    fn set_stroke(&self, argb: u32, thickness: f32) {
        CGContext::set_stroke_color_with_color(Some(&self.context), Some(&cg_color(argb)));
        CGContext::set_line_width(Some(&self.context), thickness as f64);
    }

    /// `align`: 0 left, 1 center, 2 right. Text that does not fit ends with an ellipsis.
    pub fn text(&self, _: &Fonts, text: &str, font: &Font, argb: u32, area: RectF, align: i32) {
        let font = match font {
            Font::Text(font) => font,
            Font::Icon(size) => return self.icon(text, *size, argb, area.X + area.Width / 2.0, area.Y + area.Height / 2.0),
        };
        let whole = line(text, font, argb);
        let room = area.Width as f64;
        let line = if line_width(&whole) > room + 1.0 {
            unsafe { whole.truncated_line(room, CTLineTruncationType::End, Some(&line("…", font, argb))) }.unwrap_or(whole)
        } else {
            whole
        };
        self.line(&line, font, &area, align, area.Y + area.Height / 2.0);
    }

    /// `middle`: of the line, vertically.
    fn line(&self, line: &CTLine, font: &CTFont, area: &RectF, align: i32, middle: f32) {
        let free = area.Width as f64 - line_width(line);
        let x = area.X as f64 + free * align as f64 / 2.0;
        unsafe {
            let y = middle as f64 + (font.ascent() - font.descent()) / 2.0;
            CGContext::set_text_position(Some(&self.context), x, y);
            line.draw(&self.context);
        }
    }

    /// Up to as many lines as fit, from the left.
    pub fn wrapped_text(&self, _: &Fonts, text: &str, font: &Font, argb: u32, area: RectF) {
        let Font::Text(font) = font else { return };
        unsafe {
            let text = attributed(text, font, argb);
            let setter = CTTypesetter::with_attributed_string(&text);
            let height = ((font.ascent() + font.descent() + font.leading()) as f32).max(1.0);
            let most = ((area.Height / height) as usize).max(1);
            let (mut lines, mut start, end) = (vec![], 0, text.length());
            while start < end && lines.len() < most {
                let last = lines.len() + 1 == most;
                let count = if last { end - start } else { setter.suggest_line_break(start, area.Width as f64) };
                let line = setter.line(CFRange { location: start, length: count });
                let long = last && line_width(&line) > area.Width as f64;
                let short = if long {
                    line.truncated_line(area.Width as f64, CTLineTruncationType::End, Some(&self::line("…", font, argb)))
                } else {
                    None
                };
                lines.push(short.unwrap_or(line));
                start += count.max(1);
            }
            let top = area.Y + (area.Height - lines.len() as f32 * height) / 2.0;
            for (index, line) in lines.iter().enumerate() {
                self.line(line, font, &area, 0, top + (index as f32 + 0.5) * height);
            }
        }
    }

    /// The icons of the panel, named by their place in the icon font of Windows.
    fn icon(&self, name: &str, size: f32, argb: u32, x: f32, y: f32) {
        let c = Some(&*self.context);
        let at = |dx: f32, dy: f32| ((x + dx * size) as f64, (y + dy * size) as f64);
        let lines = |points: &[(f32, f32)]| {
            CGContext::begin_path(c);
            for (index, (dx, dy)) in points.iter().enumerate() {
                let (x, y) = at(*dx, *dy);
                if index == 0 { CGContext::move_to_point(c, x, y) } else { CGContext::add_line_to_point(c, x, y) }
            }
        };
        self.set_fill(argb);
        self.set_stroke(argb, size * 0.09);
        CGContext::set_line_cap(c, CGLineCap::Round);
        CGContext::set_line_join(c, CGLineJoin::Round);
        // Around a circle, starting at the top.
        let ring = |count: usize, radius: &dyn Fn(usize) -> f32| -> Vec<(f32, f32)> {
            (0..count).map(|i| {
                let (sin, cos) = (i as f32 / count as f32 * std::f32::consts::TAU).sin_cos();
                (sin * radius(i), -cos * radius(i))
            }).collect()
        };
        let chevron: Option<[(f32, f32); 3]> = match name {
            "\u{E76B}" => Some([(0.14, -0.3), (-0.16, 0.0), (0.14, 0.3)]),
            "\u{E76C}" => Some([(-0.14, -0.3), (0.16, 0.0), (-0.14, 0.3)]),
            "\u{E70D}" => Some([(-0.36, -0.17), (0.0, 0.19), (0.36, -0.17)]),
            "\u{E70E}" => Some([(-0.36, 0.17), (0.0, -0.19), (0.36, 0.17)]),
            _ => None,
        };
        if let Some(points) = chevron {
            lines(&points);
            CGContext::stroke_path(c);
        } else if name == "\u{E735}" {
            lines(&ring(10, &|i| if i % 2 == 0 { 0.5 } else { 0.22 }));
            CGContext::close_path(c);
            CGContext::fill_path(c);
        } else if name == "\u{E713}" {
            // Eight teeth: two points out, two points in.
            lines(&ring(32, &|i| if (i + 1) % 4 < 2 { 0.36 } else { 0.47 }));
            CGContext::close_path(c);
            CGContext::stroke_path(c);
            let r = 0.15 * size;
            CGContext::stroke_ellipse_in_rect(c, cg(&rect(x - r, y - r, 2.0 * r, 2.0 * r)));
        }
    }

    fn image(&self, image: &CGImage, area: &RectF) {
        let c = Some(&*self.context);
        CGContext::save_g_state(c);
        // Pictures would be upside down.
        CGContext::translate_ctm(c, area.X as f64, (area.Y + area.Height) as f64);
        CGContext::scale_ctm(c, 1.0, -1.0);
        CGContext::draw_image(c, cg(&rect(0.0, 0.0, area.Width, area.Height)), Some(image));
        CGContext::restore_g_state(c);
    }

    pub fn logo(&self, image: &Image, x: f32, y: f32, scale: f32) {
        // Whole pixels keep the prescaled logo sharp.
        let (width, height) = ((logo::WIDTH * scale).round(), (logo::HEIGHT * scale).round());
        self.image(&image.0, &rect(x.round(), y.round(), width, height));
    }

    pub fn fill(&self, area: RectF, argb: u32) {
        let c = Some(&*self.context);
        self.set_fill(argb);
        CGContext::set_should_antialias(c, false); // sharp edges
        CGContext::fill_rect(c, cg(&area));
        CGContext::set_should_antialias(c, true);
    }

    fn add_round_rect(&self, area: &RectF, radius: f32) {
        // Core Graphics ends the program if the curves do not fit.
        let radius = radius.min(area.Width / 2.0).min(area.Height / 2.0).max(0.0) as f64;
        // SAFETY: a null transform means none.
        let path = unsafe { CGPath::with_rounded_rect(cg(area), radius, radius, std::ptr::null()) };
        CGContext::begin_path(Some(&self.context));
        CGContext::add_path(Some(&self.context), Some(&path));
    }

    pub fn round_rect(&self, area: RectF, radius: f32, fill: u32, border: Option<u32>) {
        self.add_round_rect(&area, radius);
        self.set_fill(fill);
        CGContext::fill_path(Some(&self.context));
        if let Some(border) = border {
            self.outline(area, radius, 1.0, border);
        }
    }

    pub fn outline(&self, area: RectF, radius: f32, thickness: f32, argb: u32) {
        self.add_round_rect(&area, radius);
        self.set_stroke(argb, thickness);
        CGContext::stroke_path(Some(&self.context));
    }

    /// Tints a rounded area from its left (or right) edge, fading out over `reach`.
    pub fn glow_from_edge(&self, area: RectF, radius: f32, reach: f32, argb: u32, from_right: bool) {
        let (start, end) = if from_right { (area.X + area.Width, area.X + area.Width - reach) } else { (area.X, area.X + reach) };
        let part = |shift: u32| (argb >> shift & 0xFF) as f64 / 255.0;
        // Slower towards the end, so that no end is visible.
        let positions = [0.0, 0.25, 0.6, 0.85, 1.0];
        let colors: Vec<f64> = [1.0, 0.75, 0.35, 0.1, 0.0].iter()
            .flat_map(|strength| [part(16), part(8), part(0), part(24) * strength]).collect();
        // SAFETY: four numbers for each of the positions.
        let gradient = unsafe {
            let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB));
            CGGradient::with_color_components(space.as_deref(), colors.as_ptr(), positions.as_ptr(), positions.len())
        };
        let c = Some(&*self.context);
        CGContext::save_g_state(c);
        self.add_round_rect(&area, radius);
        CGContext::clip(c);
        CGContext::draw_linear_gradient(c, gradient.as_deref(), CGPoint::new(start as f64, 0.0), CGPoint::new(end as f64, 0.0),
            CGGradientDrawingOptions::empty());
        CGContext::restore_g_state(c);
    }

    pub fn clip(&self, area: Option<RectF>) {
        let c = Some(&*self.context);
        // A clip can only be narrowed, so this goes back to the state without one.
        CGContext::restore_g_state(c);
        CGContext::save_g_state(c);
        if let Some(area) = area {
            CGContext::clip_to_rect(c, cg(&area));
        }
    }
}

