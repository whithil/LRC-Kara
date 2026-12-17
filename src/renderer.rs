use crate::model::{
    BackdropMode, HairlineStyle, LeadInCue, LyricLine, RgbaColor, StyleConfig,
};
use cosmic_text::{
    Align, Attrs, Buffer, Command, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap,
};
use std::collections::{BTreeSet, HashMap};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path, PathBuilder,
    Pixmap, Point, SpreadMode, Stroke, Transform,
};

const SS: u32 = 2; // 2x supersampling

/// Premultiplied float32 RGBA image buffer (`[R, G, B, A]` in `0.0..=1.0`).
#[derive(Clone)]
pub struct PmImage {
    pub w: usize,
    pub h: usize,
    pub data: Vec<f32>,
}

impl PmImage {
    pub fn zeros(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            data: vec![0.0; w * h * 4],
        }
    }

    pub fn from_pixmap(pm: &Pixmap) -> Self {
        let w = pm.width() as usize;
        let h = pm.height() as usize;
        let src = pm.data();
        let mut data = Vec::with_capacity(src.len());
        for &b in src {
            data.push(b as f32 / 255.0);
        }
        Self { w, h, data }
    }

    /// Porter-Duff `src over self` in premultiplied RGBA space.
    pub fn over_inplace(&mut self, src: &PmImage, alpha_scale: f32) {
        if alpha_scale <= 1e-4 {
            return;
        }
        debug_assert_eq!(self.w, src.w);
        debug_assert_eq!(self.h, src.h);
        for (d, s) in self
            .data
            .chunks_exact_mut(4)
            .zip(src.data.chunks_exact(4))
        {
            let sa = s[3] * alpha_scale;
            if sa <= 1e-5 {
                continue;
            }
            let inv = 1.0 - sa;
            d[0] = s[0] * alpha_scale + d[0] * inv;
            d[1] = s[1] * alpha_scale + d[1] * inv;
            d[2] = s[2] * alpha_scale + d[2] * inv;
            d[3] = sa + d[3] * inv;
        }
    }

    /// Convert premultiplied float32 RGBA to straight unpremultiplied uint8 RGBA (for ffmpeg `-pix_fmt rgba`).
    pub fn to_straight_rgba_u8(&self) -> Vec<u8> {
        let mut out = vec![0u8; self.w * self.h * 4];
        for (dst, src) in out.chunks_exact_mut(4).zip(self.data.chunks_exact(4)) {
            let a = src[3].clamp(0.0, 1.0);
            if a > 1e-5 {
                dst[0] = ((src[0] / a).clamp(0.0, 1.0) * 255.0).round() as u8;
                dst[1] = ((src[1] / a).clamp(0.0, 1.0) * 255.0).round() as u8;
                dst[2] = ((src[2] / a).clamp(0.0, 1.0) * 255.0).round() as u8;
                dst[3] = (a * 255.0).round() as u8;
            }
        }
        out
    }

    /// Composite over a preview backdrop and convert to opaque BGRA u8 (for GPUI `RenderImage`).
    pub fn to_gpui_bgra_preview(&self, backdrop: BackdropMode) -> Vec<u8> {
        let mut out = vec![0u8; self.w * self.h * 4];
        for y in 0..self.h {
            for x in 0..self.w {
                let (br, bg, bb) = match backdrop {
                    BackdropMode::DarkChecker => {
                        if ((x / 12) + (y / 12)) % 2 == 0 {
                            (24.0 / 255.0, 28.0 / 255.0, 36.0 / 255.0)
                        } else {
                            (34.0 / 255.0, 40.0 / 255.0, 52.0 / 255.0)
                        }
                    }
                    BackdropMode::LightChecker => {
                        if ((x / 12) + (y / 12)) % 2 == 0 {
                            (226.0 / 255.0, 232.0 / 255.0, 240.0 / 255.0)
                        } else {
                            (242.0 / 255.0, 246.0 / 255.0, 250.0 / 255.0)
                        }
                    }
                    BackdropMode::SolidBlack => (0.04, 0.04, 0.05),
                    BackdropMode::SolidWhite => (0.97, 0.97, 0.98),
                    BackdropMode::ChromaGreen => (0.0, 0.69, 0.25),
                };
                let idx = (y * self.w + x) * 4;
                let a = self.data[idx + 3].clamp(0.0, 1.0);
                let inv = 1.0 - a;
                let r = (self.data[idx] + br * inv).clamp(0.0, 1.0);
                let g = (self.data[idx + 1] + bg * inv).clamp(0.0, 1.0);
                let b = (self.data[idx + 2] + bb * inv).clamp(0.0, 1.0);
                // GPUI RenderImage expects BGRA!
                out[idx] = (b * 255.0).round() as u8;
                out[idx + 1] = (g * 255.0).round() as u8;
                out[idx + 2] = (r * 255.0).round() as u8;
                out[idx + 3] = 255;
            }
        }
        out
    }
}

/// Fast separable Gaussian blur in premultiplied float32 RGBA space.
fn gaussian_blur_pm(img: &PmImage, radius: f32) -> PmImage {
    if radius <= 0.15 {
        return img.clone();
    }
    let sigma = (radius * 0.5).max(0.5);
    let r = (sigma * 3.0).ceil() as isize;
    let mut kern = Vec::with_capacity((2 * r + 1) as usize);
    let mut sum = 0.0_f32;
    for i in -r..=r {
        let w = (-0.5 * (i as f32 / sigma).powi(2)).exp();
        kern.push(w);
        sum += w;
    }
    for w in &mut kern {
        *w /= sum;
    }

    let (w, h) = (img.w, img.h);
    let mut tmp = PmImage::zeros(w, h);

    // Horizontal pass
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let mut acc = [0.0_f32; 4];
            for k in -r..=r {
                let sx = (x as isize + k).clamp(0, (w - 1) as isize) as usize;
                let kw = kern[(k + r) as usize];
                let si = (row + sx) * 4;
                acc[0] += img.data[si] * kw;
                acc[1] += img.data[si + 1] * kw;
                acc[2] += img.data[si + 2] * kw;
                acc[3] += img.data[si + 3] * kw;
            }
            let di = (row + x) * 4;
            tmp.data[di..di + 4].copy_from_slice(&acc);
        }
    }

    // Vertical pass
    let mut out = PmImage::zeros(w, h);
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0_f32; 4];
            for k in -r..=r {
                let sy = (y as isize + k).clamp(0, (h - 1) as isize) as usize;
                let kw = kern[(k + r) as usize];
                let si = (sy * w + x) * 4;
                acc[0] += tmp.data[si] * kw;
                acc[1] += tmp.data[si + 1] * kw;
                acc[2] += tmp.data[si + 2] * kw;
                acc[3] += tmp.data[si + 3] * kw;
            }
            let di = (y * w + x) * 4;
            out.data[di..di + 4].copy_from_slice(&acc);
        }
    }
    out
}

/// Crisp 2x box/area downsample in premultiplied RGBA space (2x -> 1x).
fn downsample_2x(src: &PmImage) -> PmImage {
    let w = src.w / 2;
    let h = src.h / 2;
    let mut out = PmImage::zeros(w, h);
    for y in 0..h {
        let sy0 = y * 2;
        let sy1 = sy0 + 1;
        for x in 0..w {
            let sx0 = x * 2;
            let sx1 = sx0 + 1;
            let i00 = (sy0 * src.w + sx0) * 4;
            let i01 = (sy0 * src.w + sx1) * 4;
            let i10 = (sy1 * src.w + sx0) * 4;
            let i11 = (sy1 * src.w + sx1) * 4;
            let di = (y * w + x) * 4;
            for c in 0..4 {
                out.data[di + c] = 0.25
                    * (src.data[i00 + c]
                        + src.data[i01 + c]
                        + src.data[i10 + c]
                        + src.data[i11 + c]);
            }
        }
    }
    out
}

fn shift_y_pm(src: &PmImage, dy: f32) -> PmImage {
    if dy.abs() < 1e-3 {
        return src.clone();
    }
    let mut out = PmImage::zeros(src.w, src.h);
    let iy = dy.floor() as isize;
    let frac = dy - iy as f32;

    let mut add = |shift: isize, weight: f32| {
        if weight <= 1e-5 {
            return;
        }
        for y in 0..src.h as isize {
            let sy = y - shift;
            if sy < 0 || sy >= src.h as isize {
                continue;
            }
            let d_row = (y as usize) * src.w * 4;
            let s_row = (sy as usize) * src.w * 4;
            for i in 0..(src.w * 4) {
                out.data[d_row + i] += src.data[s_row + i] * weight;
            }
        }
    };
    add(iy, 1.0 - frac);
    add(iy + 1, frac);
    out
}

fn ease_out_cubic(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

fn ease_in_cubic(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x.powi(3)
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Visual bounding box of one wrapped row of text in 1x canvas coordinates.
#[derive(Clone, Copy, Debug)]
pub struct LineRunBox {
    pub x0: f32,
    pub x1: f32,
    pub y0: f32,
    pub y1: f32,
}

#[derive(Clone)]
pub struct PreRenderedLine {
    pub content_hash: u64,
    pub style_hash: u64,
    pub unsung: PmImage,
    pub sung: PmImage,
    pub trans_idle: Option<PmImage>,
    pub trans_active: Option<PmImage>,
    pub runs: Vec<LineRunBox>,
    pub divider_y: f32,
    pub line_w: f32,
}

#[derive(Clone)]
pub struct PreRenderedIntro {
    pub style_hash: u64,
    pub top: PmImage,
    pub sub: Option<PmImage>,
    pub divider_y: f32,
    pub line_w: f32,
}

enum FillStyle {
    Solid(RgbaColor),
    Grad2(RgbaColor, RgbaColor),
    Grad3(RgbaColor, RgbaColor, RgbaColor),
}

fn to_skia_color(c: RgbaColor) -> Color {
    Color::from_rgba8(c.r, c.g, c.b, c.a)
}

struct ShapedBlock2x {
    path: Path,
    runs_2x: Vec<LineRunBox>,
    min_y_2x: f32,
    max_y_2x: f32,
    width_1x: f32,
    height_1x: f32,
}

/// Shape `text` at 2x supersampling with optional multi-line word wrapping.
/// Each wrapped visual row is individually horizontally centered at `w_1x * SS * 0.5`.
/// Vertical placement is left unshifted so the caller can position the whole block cleanly.
fn shape_text_block_2x(
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    text: &str,
    family: &str,
    weight: u16,
    base_size_1x: f32,
    max_w_1x: f32,
    letter_spacing_1x: f32,
    w_1x: u32,
    allow_wrap: bool,
) -> Option<ShapedBlock2x> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }

    let shape_at = |fs: &mut FontSystem, sc: &mut SwashCache, size_1x: f32| -> Option<ShapedBlock2x> {
        let size_2x = (size_1x * SS as f32).max(8.0);
        let line_h_2x = size_2x * 1.32;
        let mut buffer = Buffer::new(fs, Metrics::new(size_2x, line_h_2x));
        if allow_wrap {
            buffer.set_wrap(Wrap::WordOrGlyph);
            buffer.set_size(Some((max_w_1x * SS as f32).max(40.0)), Some(20_000.0));
        } else {
            buffer.set_wrap(Wrap::None);
            buffer.set_size(Some(20_000.0), Some(size_2x * 3.0));
        }

        let attrs = Attrs::new()
            .family(if family.is_empty() {
                Family::SansSerif
            } else {
                Family::Name(family)
            })
            .weight(Weight(weight));
        buffer.set_text(text, &attrs, Shaping::Advanced, Some(Align::Center));
        buffer.shape_until_scroll(fs, false);

        let w2 = (w_1x * SS) as f32;
        let spacing_2x = letter_spacing_1x * SS as f32;

        // First collect glyph outlines per visual LayoutRun so each wrapped row can be
        // centered with subpixel precision regardless of letter spacing.
        let mut pb = PathBuilder::new();
        let mut runs_2x = Vec::new();
        let mut all_min_x = f32::INFINITY;
        let mut all_max_x = f32::NEG_INFINITY;
        let mut all_min_y = f32::INFINITY;
        let mut all_max_y = f32::NEG_INFINITY;

        for run in buffer.layout_runs() {
            let line_y = run.line_y;
            let mut run_cmds: Vec<(f32, f32, Vec<Command>)> = Vec::new();
            let mut r_min_x = f32::INFINITY;
            let mut r_max_x = f32::NEG_INFINITY;
            let mut r_min_y = f32::INFINITY;
            let mut r_max_y = f32::NEG_INFINITY;

            for (g_idx, glyph) in run.glyphs.iter().enumerate() {
                let phys = glyph.physical((0.0, 0.0), 1.0);
                let gx = glyph.x + (g_idx as f32) * spacing_2x;
                let gy = line_y - glyph.y;

                if let Some(cmds) = sc.get_outline_commands(fs, phys.cache_key) {
                    let owned: Vec<Command> = cmds.to_vec();
                    for &cmd in &owned {
                        match cmd {
                            Command::MoveTo(p) | Command::LineTo(p) => {
                                let (px, py) = (gx + p.x, gy - p.y);
                                r_min_x = r_min_x.min(px);
                                r_max_x = r_max_x.max(px);
                                r_min_y = r_min_y.min(py);
                                r_max_y = r_max_y.max(py);
                            }
                            Command::QuadTo(c, p) => {
                                let (cx, cy) = (gx + c.x, gy - c.y);
                                let (px, py) = (gx + p.x, gy - p.y);
                                r_min_x = r_min_x.min(px).min(cx);
                                r_max_x = r_max_x.max(px).max(cx);
                                r_min_y = r_min_y.min(py).min(cy);
                                r_max_y = r_max_y.max(py).max(cy);
                            }
                            Command::CurveTo(c1, c2, p) => {
                                let (c1x, c1y) = (gx + c1.x, gy - c1.y);
                                let (c2x, c2y) = (gx + c2.x, gy - c2.y);
                                let (px, py) = (gx + p.x, gy - p.y);
                                r_min_x = r_min_x.min(px).min(c1x).min(c2x);
                                r_max_x = r_max_x.max(px).max(c1x).max(c2x);
                                r_min_y = r_min_y.min(py).min(c1y).min(c2y);
                                r_max_y = r_max_y.max(py).max(c1y).max(c2y);
                            }
                            Command::Close => {}
                        }
                    }
                    run_cmds.push((gx, gy, owned));
                }
            }

            if !r_min_x.is_finite() {
                continue;
            }

            let rw = (r_max_x - r_min_x).max(1.0);
            let tx = (w2 - rw) * 0.5 - r_min_x;

            for (gx, gy, cmds) in run_cmds {
                let gx_c = gx + tx;
                for cmd in cmds {
                    match cmd {
                        Command::MoveTo(p) => pb.move_to(gx_c + p.x, gy - p.y),
                        Command::LineTo(p) => pb.line_to(gx_c + p.x, gy - p.y),
                        Command::QuadTo(c, p) => {
                            pb.quad_to(gx_c + c.x, gy - c.y, gx_c + p.x, gy - p.y)
                        }
                        Command::CurveTo(c1, c2, p) => pb.cubic_to(
                            gx_c + c1.x,
                            gy - c1.y,
                            gx_c + c2.x,
                            gy - c2.y,
                            gx_c + p.x,
                            gy - p.y,
                        ),
                        Command::Close => pb.close(),
                    }
                }
            }

            let x0 = r_min_x + tx;
            let x1 = r_max_x + tx;
            runs_2x.push(LineRunBox {
                x0,
                x1,
                y0: r_min_y,
                y1: r_max_y,
            });
            all_min_x = all_min_x.min(x0);
            all_max_x = all_max_x.max(x1);
            all_min_y = all_min_y.min(r_min_y);
            all_max_y = all_max_y.max(r_max_y);
        }

        if runs_2x.is_empty() {
            return None;
        }
        let path = pb.finish()?;
        Some(ShapedBlock2x {
            path,
            runs_2x,
            min_y_2x: all_min_y,
            max_y_2x: all_max_y,
            width_1x: (all_max_x - all_min_x).max(1.0) / SS as f32,
            height_1x: (all_max_y - all_min_y).max(1.0) / SS as f32,
        })
    };

    let mut block = shape_at(font_system, swash_cache, base_size_1x)?;
    if block.width_1x > max_w_1x && block.width_1x > 1.0 {
        let fitted = (base_size_1x * (max_w_1x / block.width_1x) * 0.985).max(10.0);
        if let Some(b2) = shape_at(font_system, swash_cache, fitted) {
            block = b2;
        }
    }
    Some(block)
}

fn translate_block_to_y(block: &ShapedBlock2x, center_y_1x: f32) -> (Path, Vec<LineRunBox>, f32, f32) {
    let bh = (block.max_y_2x - block.min_y_2x).max(1.0);
    let ty = center_y_1x * SS as f32 - (block.min_y_2x + bh * 0.5);
    let path = block
        .path
        .clone()
        .transform(Transform::from_translate(0.0, ty))
        .unwrap_or_else(|| block.path.clone());
    let runs_1x: Vec<LineRunBox> = block
        .runs_2x
        .iter()
        .map(|r| LineRunBox {
            x0: r.x0 / SS as f32,
            x1: r.x1 / SS as f32,
            y0: (r.y0 + ty) / SS as f32,
            y1: (r.y1 + ty) / SS as f32,
        })
        .collect();
    (path, runs_1x, block.min_y_2x + ty, block.max_y_2x + ty)
}

fn render_styled_path(
    path: &Path,
    min_y_2x: f32,
    max_y_2x: f32,
    w_1x: u32,
    h_1x: u32,
    fill: FillStyle,
    outline_color: RgbaColor,
    stroke_w_1x: f32,
    shadow_alpha: f32,
    shadow_dy_1x: f32,
    shadow_blur_1x: f32,
    glow: Option<(RgbaColor, f32, f32)>,
) -> PmImage {
    let w2 = w_1x * SS;
    let h2 = h_1x * SS;
    let mut comp = PmImage::zeros(w_1x as usize, h_1x as usize);

    // 1. Drop shadow
    if shadow_alpha > 0.01 {
        if let Some(mut pm) = Pixmap::new(w2, h2) {
            let mut paint = Paint::default();
            paint.anti_alias = true;
            paint.set_color(
                Color::from_rgba(0.015, 0.03, 0.065, shadow_alpha.clamp(0.0, 1.0)).unwrap(),
            );
            let tf = Transform::from_translate(0.0, shadow_dy_1x * SS as f32);
            let mut st = Stroke::default();
            st.width = (stroke_w_1x + 1.2) * SS as f32;
            st.line_join = LineJoin::Round;
            st.line_cap = LineCap::Round;
            pm.stroke_path(path, &paint, &st, tf, None);
            pm.fill_path(path, &paint, FillRule::Winding, tf, None);
            let blurred = gaussian_blur_pm(&PmImage::from_pixmap(&pm), shadow_blur_1x * SS as f32);
            comp.over_inplace(&downsample_2x(&blurred), 1.0);
        }
    }

    // 2. Luminous glow (sung / title)
    if let Some((gc, ga, gblur)) = glow {
        if ga > 0.01 {
            if let Some(mut pm) = Pixmap::new(w2, h2) {
                let mut paint = Paint::default();
                paint.anti_alias = true;
                let gf = gc.to_f32_rgba();
                paint.set_color(Color::from_rgba(gf[0], gf[1], gf[2], ga.clamp(0.0, 1.0)).unwrap());
                let mut st = Stroke::default();
                st.width = 2.2 * SS as f32;
                st.line_join = LineJoin::Round;
                st.line_cap = LineCap::Round;
                pm.stroke_path(path, &paint, &st, Transform::identity(), None);
                pm.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
                let blurred = gaussian_blur_pm(&PmImage::from_pixmap(&pm), gblur * SS as f32);
                comp.over_inplace(&downsample_2x(&blurred), 1.0);
            }
        }
    }

    // 3. Crisp outline + gradient/solid fill
    if let Some(mut pm) = Pixmap::new(w2, h2) {
        if stroke_w_1x > 0.05 {
            let mut spaint = Paint::default();
            spaint.anti_alias = true;
            spaint.set_color(to_skia_color(outline_color));
            let mut st = Stroke::default();
            st.width = stroke_w_1x * SS as f32;
            st.line_join = LineJoin::Round;
            st.line_cap = LineCap::Round;
            pm.stroke_path(path, &spaint, &st, Transform::identity(), None);
        }

        let mut fpaint = Paint::default();
        fpaint.anti_alias = true;
        let y0 = min_y_2x;
        let y1 = max_y_2x.max(min_y_2x + 1.0);
        match fill {
            FillStyle::Solid(c) => fpaint.set_color(to_skia_color(c)),
            FillStyle::Grad2(c0, c1) => {
                if let Some(sh) = LinearGradient::new(
                    Point::from_xy(0.0, y0),
                    Point::from_xy(0.0, y1),
                    vec![
                        GradientStop::new(0.0, to_skia_color(c0)),
                        GradientStop::new(1.0, to_skia_color(c1)),
                    ],
                    SpreadMode::Pad,
                    Transform::identity(),
                ) {
                    fpaint.shader = sh;
                } else {
                    fpaint.set_color(to_skia_color(c0));
                }
            }
            FillStyle::Grad3(c0, c1, c2) => {
                if let Some(sh) = LinearGradient::new(
                    Point::from_xy(0.0, y0),
                    Point::from_xy(0.0, y1),
                    vec![
                        GradientStop::new(0.0, to_skia_color(c0)),
                        GradientStop::new(0.5, to_skia_color(c1)),
                        GradientStop::new(1.0, to_skia_color(c2)),
                    ],
                    SpreadMode::Pad,
                    Transform::identity(),
                ) {
                    fpaint.shader = sh;
                } else {
                    fpaint.set_color(to_skia_color(c0));
                }
            }
        }
        pm.fill_path(path, &fpaint, FillRule::Winding, Transform::identity(), None);
        comp.over_inplace(&downsample_2x(&PmImage::from_pixmap(&pm)), 1.0);
    }

    comp
}

/// Core pure-Rust karaoke renderer with per-line pre-render cache and responsive layout.
pub struct KaraokeRenderer {
    pub font_system: FontSystem,
    swash_cache: SwashCache,
    line_cache: HashMap<usize, PreRenderedLine>,
    intro_cache: Option<PreRenderedIntro>,
}

impl KaraokeRenderer {
    pub fn new() -> Self {
        Self {
            font_system: FontSystem::new(),
            swash_cache: SwashCache::new(),
            line_cache: HashMap::new(),
            intro_cache: None,
        }
    }

    pub fn system_font_families(&self) -> Vec<String> {
        let mut set = BTreeSet::new();
        for face in self.font_system.db().faces() {
            for (name, _) in &face.families {
                if !name.is_empty() {
                    set.insert(name.clone());
                }
            }
        }
        set.into_iter().collect()
    }

    pub fn clear_cache(&mut self) {
        self.line_cache.clear();
        self.intro_cache = None;
    }

    pub fn prerender_line(&mut self, line: &LyricLine, cfg: &StyleConfig) -> PreRenderedLine {
        let ch = line.content_hash();
        let sh = cfg.render_hash();
        if let Some(existing) = self.line_cache.get(&line.id) {
            if existing.content_hash == ch && existing.style_hash == sh {
                return existing.clone();
            }
        }

        let wf = cfg.width as f32;
        let hf = cfg.height as f32;
        let has_bottom = !line.bottom_text.trim().is_empty();
        let is_compact_strip = cfg.height <= 180 && wf >= hf * 2.0;

        let pad_x = (wf * 0.055).clamp(16.0, 64.0);
        let usable_w = (wf - 2.0 * pad_x).max(80.0);
        let pad_y = (hf * 0.075).clamp(8.0, 56.0);
        let usable_h = (hf - 2.0 * pad_y).max(48.0);

        // Compute responsive typography scale and wrapping mode
        let (allow_wrap, mut top_sz, mut bot_sz, fx_scale) = if is_compact_strip {
            let s = if cfg.responsive_layout {
                (hf / 120.0).clamp(0.72, 1.35)
            } else {
                1.0
            };
            (false, cfg.top_font_size * s, cfg.bottom_font_size * s, s)
        } else if cfg.responsive_layout {
            let s = (wf.min(hf) / 420.0).clamp(0.58, 2.2);
            (
                true,
                (cfg.top_font_size * s * 1.08).clamp(14.0, 74.0),
                (cfg.bottom_font_size * s * 1.12).clamp(11.0, 54.0),
                s.clamp(0.75, 1.8),
            )
        } else {
            (true, cfg.top_font_size, cfg.bottom_font_size, 1.0)
        };

        let mut top_block = shape_text_block_2x(
            &mut self.font_system,
            &mut self.swash_cache,
            &line.top_text,
            &cfg.font_family,
            cfg.top_weight,
            top_sz,
            usable_w,
            cfg.letter_spacing,
            cfg.width,
            allow_wrap,
        );
        let mut bot_block = if has_bottom {
            shape_text_block_2x(
                &mut self.font_system,
                &mut self.swash_cache,
                &line.bottom_text,
                &cfg.font_family,
                cfg.bottom_weight,
                bot_sz,
                usable_w,
                cfg.letter_spacing + 0.15,
                cfg.width,
                allow_wrap,
            )
        } else {
            None
        };

        // For tall/vertical/custom canvases with responsive layout, guarantee combined wrapped
        // height fits cleanly inside usable_h without vertical clipping.
        let mut gap = (top_sz * 0.65).clamp(14.0, 44.0);
        if !is_compact_strip && cfg.responsive_layout {
            for _ in 0..3 {
                let th = top_block.as_ref().map(|b| b.height_1x).unwrap_or(0.0);
                let bh = bot_block.as_ref().map(|b| b.height_1x).unwrap_or(0.0);
                let total_h = th + if bh > 0.0 { gap + bh } else { 0.0 };
                if total_h <= usable_h || total_h <= 1.0 {
                    break;
                }
                let shrink = (usable_h / total_h) * 0.94;
                top_sz = (top_sz * shrink).max(11.0);
                bot_sz = (bot_sz * shrink).max(9.0);
                gap = (top_sz * 0.62).clamp(10.0, 40.0);
                top_block = shape_text_block_2x(
                    &mut self.font_system,
                    &mut self.swash_cache,
                    &line.top_text,
                    &cfg.font_family,
                    cfg.top_weight,
                    top_sz,
                    usable_w,
                    cfg.letter_spacing,
                    cfg.width,
                    true,
                );
                bot_block = if has_bottom {
                    shape_text_block_2x(
                        &mut self.font_system,
                        &mut self.swash_cache,
                        &line.bottom_text,
                        &cfg.font_family,
                        cfg.bottom_weight,
                        bot_sz,
                        usable_w,
                        cfg.letter_spacing + 0.15,
                        cfg.width,
                        true,
                    )
                } else {
                    None
                };
            }
        }

        // Compute vertical placement (top_y, divider_y, bottom_y)
        let (top_y, divider_y, bottom_y) = if !cfg.responsive_layout {
            let ty = if has_bottom { cfg.top_y } else { hf * 0.5 };
            (ty, cfg.divider_y, cfg.bottom_y)
        } else if is_compact_strip {
            if has_bottom {
                (
                    hf * (36.0 / 120.0),
                    hf * (66.0 / 120.0),
                    hf * (91.5 / 120.0),
                )
            } else {
                (hf * 0.5, hf * 0.55, hf * 0.76)
            }
        } else {
            let th = top_block.as_ref().map(|b| b.height_1x).unwrap_or(0.0);
            let bh = bot_block.as_ref().map(|b| b.height_1x).unwrap_or(0.0);
            let total_h = th + if bh > 0.0 { gap + bh } else { 0.0 };
            let block_top = (hf - total_h) * 0.5;
            let ty = block_top + th * 0.5;
            let dy = block_top + th + gap * 0.5;
            let by = block_top + th + gap + bh * 0.5;
            (ty, dy, by)
        };

        let eff_stroke = cfg.stroke_width * fx_scale;
        let eff_t_stroke = cfg.trans_stroke_width * fx_scale;
        let eff_sblur = cfg.shadow_blur * fx_scale;
        let eff_gblur = cfg.glow_blur * fx_scale;

        let mut rw = 0.0_f32;
        let (unsung, sung, runs) = if let Some(ref tb) = top_block {
            rw = tb.width_1x;
            let (p, runs_1x, miny, maxy) = translate_block_to_y(tb, top_y);
            let u = render_styled_path(
                &p,
                miny,
                maxy,
                cfg.width,
                cfg.height,
                FillStyle::Grad2(cfg.unsung_top, cfg.unsung_bottom),
                cfg.outline_color,
                eff_stroke,
                cfg.shadow_alpha,
                2.0 * fx_scale,
                eff_sblur,
                None,
            );
            let s = render_styled_path(
                &p,
                miny,
                maxy,
                cfg.width,
                cfg.height,
                FillStyle::Grad3(cfg.sung_top, cfg.sung_mid, cfg.sung_bottom),
                cfg.outline_color,
                eff_stroke,
                cfg.shadow_alpha,
                2.0 * fx_scale,
                eff_sblur,
                Some((cfg.glow_color, cfg.glow_alpha, eff_gblur)),
            );
            (u, s, runs_1x)
        } else {
            (
                PmImage::zeros(cfg.width as usize, cfg.height as usize),
                PmImage::zeros(cfg.width as usize, cfg.height as usize),
                Vec::new(),
            )
        };

        let mut pw = 0.0_f32;
        let (trans_idle, trans_active) = if let Some(ref bb) = bot_block {
            pw = bb.width_1x;
            let (p, _, miny, maxy) = translate_block_to_y(bb, bottom_y);
            let ti = render_styled_path(
                &p,
                miny,
                maxy,
                cfg.width,
                cfg.height,
                FillStyle::Solid(cfg.trans_idle),
                cfg.outline_color,
                eff_t_stroke,
                cfg.shadow_alpha,
                1.6 * fx_scale,
                eff_sblur * 0.85,
                None,
            );
            let ta = render_styled_path(
                &p,
                miny,
                maxy,
                cfg.width,
                cfg.height,
                FillStyle::Solid(cfg.trans_active),
                cfg.outline_color,
                eff_t_stroke,
                cfg.shadow_alpha,
                1.6 * fx_scale,
                eff_sblur * 0.85,
                None,
            );
            (Some(ti), Some(ta))
        } else {
            (None, None)
        };

        let line_w = (rw.max(pw) + 48.0).min(usable_w).max(100.0);
        let asset = PreRenderedLine {
            content_hash: ch,
            style_hash: sh,
            unsung,
            sung,
            trans_idle,
            trans_active,
            runs,
            divider_y,
            line_w,
        };
        self.line_cache.insert(line.id, asset.clone());
        asset
    }

    pub fn prerender_intro(&mut self, cfg: &StyleConfig) -> Option<PreRenderedIntro> {
        if !cfg.show_intro_card || cfg.intro_title.trim().is_empty() {
            return None;
        }
        let sh = cfg.render_hash();
        if let Some(ref existing) = self.intro_cache {
            if existing.style_hash == sh {
                return Some(existing.clone());
            }
        }

        let wf = cfg.width as f32;
        let hf = cfg.height as f32;
        let is_compact_strip = cfg.height <= 180 && wf >= hf * 2.0;
        let pad_x = (wf * 0.08).clamp(20.0, 80.0);
        let max_w = (wf - 2.0 * pad_x).max(100.0);
        let has_sub = !cfg.intro_subtitle.trim().is_empty();

        let scale = if is_compact_strip {
            (hf / 120.0).clamp(0.75, 1.35)
        } else {
            (wf.min(hf) / 420.0).clamp(0.65, 2.0)
        };

        let top_block = shape_text_block_2x(
            &mut self.font_system,
            &mut self.swash_cache,
            &cfg.intro_title.to_uppercase(),
            &cfg.font_family,
            cfg.top_weight,
            (cfg.top_font_size * 0.82 * scale).clamp(14.0, 64.0),
            max_w,
            if is_compact_strip { 4.2 } else { 2.5 },
            cfg.width,
            !is_compact_strip,
        );

        let sub_block = if has_sub {
            shape_text_block_2x(
                &mut self.font_system,
                &mut self.swash_cache,
                &cfg.intro_subtitle,
                &cfg.font_family,
                400,
                (cfg.bottom_font_size * 0.82 * scale).clamp(11.0, 42.0),
                max_w,
                1.0,
                cfg.width,
                !is_compact_strip,
            )
        } else {
            None
        };

        let th = top_block.as_ref().map(|b| b.height_1x).unwrap_or(0.0);
        let sh_b = sub_block.as_ref().map(|b| b.height_1x).unwrap_or(0.0);
        let gap = (22.0 * scale).clamp(14.0, 40.0);
        let total_h = th + if sh_b > 0.0 { gap + sh_b } else { 0.0 };
        let btop = (hf - total_h) * 0.5;
        let top_y = btop + th * 0.5;
        let divider_y = btop + th + gap * 0.5;
        let sub_y = btop + th + gap + sh_b * 0.5;

        let mut tw = 0.0_f32;
        let top = if let Some(ref tb) = top_block {
            tw = tb.width_1x;
            let (p, _, miny, maxy) = translate_block_to_y(tb, top_y);
            render_styled_path(
                &p,
                miny,
                maxy,
                cfg.width,
                cfg.height,
                FillStyle::Grad2(cfg.sung_top, cfg.sung_mid),
                cfg.outline_color,
                cfg.stroke_width * 0.9 * scale.clamp(0.8, 1.6),
                cfg.shadow_alpha,
                2.0,
                cfg.shadow_blur,
                Some((cfg.glow_color, cfg.glow_alpha * 0.65, cfg.glow_blur)),
            )
        } else {
            PmImage::zeros(cfg.width as usize, cfg.height as usize)
        };

        let mut sw = 0.0_f32;
        let sub = sub_block.as_ref().map(|sb| {
            sw = sb.width_1x;
            let (p, _, miny, maxy) = translate_block_to_y(sb, sub_y);
            render_styled_path(
                &p,
                miny,
                maxy,
                cfg.width,
                cfg.height,
                FillStyle::Solid(cfg.trans_idle),
                cfg.outline_color,
                cfg.trans_stroke_width * 0.88 * scale.clamp(0.8, 1.6),
                cfg.shadow_alpha * 0.92,
                1.5,
                cfg.shadow_blur * 0.75,
                None,
            )
        });

        let intro = PreRenderedIntro {
            style_hash: sh,
            top,
            sub,
            divider_y,
            line_w: (tw.max(sw) + 56.0).min(wf * 0.72),
        };
        self.intro_cache = Some(intro.clone());
        Some(intro)
    }
}

/// Blend `unsung` and `sung` layers using sequential per-wrapped-row karaoke sweep!
/// Returns `(blended_image, hairline_sweep_x)`.
fn blend_karaoke_runs(
    unsung: &PmImage,
    sung: &PmImage,
    runs: &[LineRunBox],
    p: f32,
    feather: f32,
    line_w: f32,
) -> (PmImage, Option<f32>) {
    let w = unsung.w;
    let h = unsung.h;
    let cx = w as f32 * 0.5;
    let hx0 = cx - line_w * 0.5;
    let hx1 = cx + line_w * 0.5;

    if p <= 1e-4 {
        return (unsung.clone(), None);
    }
    if p >= 0.9999 {
        return (sung.clone(), Some(hx1));
    }

    let half_f = (feather * 0.5).max(1.0);

    // Single visual row (standard horizontal strip)
    if runs.len() <= 1 {
        let (x_start, x_end) = runs
            .first()
            .map(|r| (r.x0 - 4.0, r.x1 + 4.0))
            .unwrap_or((hx0, hx1));
        let sweep_x = x_start + p * (x_end - x_start);
        let mut out = PmImage::zeros(w, h);
        for x in 0..w {
            let m = 1.0 - smoothstep(sweep_x - half_f, sweep_x + half_f, x as f32);
            let inv = 1.0 - m;
            for y in 0..h {
                let i = (y * w + x) * 4;
                out.data[i] = sung.data[i] * m + unsung.data[i] * inv;
                out.data[i + 1] = sung.data[i + 1] * m + unsung.data[i + 1] * inv;
                out.data[i + 2] = sung.data[i + 2] * m + unsung.data[i + 2] * inv;
                out.data[i + 3] = sung.data[i + 3] * m + unsung.data[i + 3] * inv;
            }
        }
        return (out, Some(sweep_x));
    }

    // Multi-line wrapped karaoke: sweep sequentially row 0 -> row 1 -> ... -> row N-1
    let lengths: Vec<f32> = runs.iter().map(|r| (r.x1 - r.x0).max(8.0)).collect();
    let total_len: f32 = lengths.iter().sum::<f32>().max(1.0);
    let target_d = p * total_len;

    let mut acc = 0.0_f32;
    let mut active_k = runs.len() - 1;
    let mut local_p = 1.0_f32;
    for (k, &len) in lengths.iter().enumerate() {
        if target_d <= acc + len || k + 1 == runs.len() {
            active_k = k;
            local_p = ((target_d - acc) / len).clamp(0.0, 1.0);
            break;
        }
        acc += len;
    }

    let r_act = runs[active_k];
    let sweep_x = (r_act.x0 - 4.0) + local_p * ((r_act.x1 + 4.0) - (r_act.x0 - 4.0));

    // Midpoint vertical band boundaries so strokes & glows never clip across adjacent wrapped rows
    let band_top = if active_k == 0 {
        0.0
    } else {
        0.5 * (runs[active_k - 1].y1 + r_act.y0)
    };
    let band_bot = if active_k + 1 >= runs.len() {
        h as f32
    } else {
        0.5 * (r_act.y1 + runs[active_k + 1].y0)
    };

    let mut out = PmImage::zeros(w, h);
    let mut row_masks = vec![0.0_f32; w];
    for x in 0..w {
        row_masks[x] = 1.0 - smoothstep(sweep_x - half_f, sweep_x + half_f, x as f32);
    }

    for y in 0..h {
        let yf = y as f32;
        if yf < band_top {
            // Fully sung upper wrapped rows
            let off = y * w * 4;
            out.data[off..off + w * 4].copy_from_slice(&sung.data[off..off + w * 4]);
        } else if yf >= band_bot {
            // Fully unsung lower wrapped rows
            let off = y * w * 4;
            out.data[off..off + w * 4].copy_from_slice(&unsung.data[off..off + w * 4]);
        } else {
            // Active wrapped row: smooth horizontal feather wipe
            let row_off = y * w;
            for x in 0..w {
                let m = row_masks[x];
                let inv = 1.0 - m;
                let i = (row_off + x) * 4;
                out.data[i] = sung.data[i] * m + unsung.data[i] * inv;
                out.data[i + 1] = sung.data[i + 1] * m + unsung.data[i + 1] * inv;
                out.data[i + 2] = sung.data[i + 2] * m + unsung.data[i + 2] * inv;
                out.data[i + 3] = sung.data[i + 3] * m + unsung.data[i + 3] * inv;
            }
        }
    }

    // Map overall progress p cleanly along the centered divider hairline
    let hairline_x = hx0 + p * (hx1 - hx0);
    (out, Some(hairline_x))
}

/// Draw tapered horizontal hairline + active sweep glow + soft cursor glint.
fn draw_hairline_and_glint(
    frame: &mut PmImage,
    cfg: &StyleConfig,
    divider_y: f32,
    line_w: f32,
    sweep_x: Option<f32>,
    alpha_scale: f32,
    glint_strength: f32,
) {
    if cfg.hairline_style == HairlineStyle::None || alpha_scale <= 1e-4 || line_w <= 2.0 {
        return;
    }
    let w = frame.w;
    let h = frame.h;
    let cx = w as f32 * 0.5;
    let half_w = line_w * 0.5;
    let x0 = cx - half_w;
    let x1 = cx + half_w;
    let yc = divider_y;

    let y_lo = ((yc - 12.0).floor() as isize).clamp(0, h as isize) as usize;
    let y_hi = ((yc + 13.0).ceil() as isize).clamp(0, h as isize) as usize;

    let hc = cfg.hairline_active.to_f32_rgba();

    for y in y_lo..y_hi {
        let yf = y as f32;
        let v_line = (1.0 - (yf - yc).abs() / 1.1).clamp(0.0, 1.0);
        let v_sh = (1.0 - (yf - (yc + 1.3)).abs() / 1.2).clamp(0.0, 1.0);

        for x in 0..w {
            let xf = x as f32;
            let dist = (xf - cx).abs();
            if dist > half_w + 16.0 {
                continue;
            }
            let taper = (1.0 - (dist / half_w.max(1.0)).powf(2.2)).clamp(0.0, 1.0);

            let mut lr = 0.0_f32;
            let mut lg = 0.0_f32;
            let mut lb = 0.0_f32;
            let mut la = 0.0_f32;

            // Shadow backing
            let sh_a = v_sh * taper * 0.48 * alpha_scale;
            if sh_a > 1e-5 {
                lr = 0.015 * sh_a;
                lg = 0.03 * sh_a;
                lb = 0.06 * sh_a;
                la = sh_a;
            }

            // Base hairline
            let base_a = v_line * taper * 0.34 * alpha_scale;
            if base_a > 1e-5 {
                let inv = 1.0 - base_a;
                lr = 0.68 * base_a + lr * inv;
                lg = 0.78 * base_a + lg * inv;
                lb = 0.92 * base_a + lb * inv;
                la = base_a + la * inv;
            }

            // Active sweep + glint
            if let Some(sx) = sweep_x {
                if sx > x0 - 4.0 {
                    let sm = 1.0 - smoothstep(sx - 10.0, sx + 4.0, xf);
                    let act_a = v_line * taper * sm * 0.86 * alpha_scale;
                    if act_a > 1e-5 {
                        let inv = 1.0 - act_a;
                        lr = hc[0] * act_a + lr * inv;
                        lg = hc[1] * act_a + lg * inv;
                        lb = hc[2] * act_a + lb * inv;
                        la = act_a + la * inv;
                    }

                    if cfg.hairline_style == HairlineStyle::Glint
                        && glint_strength > 0.01
                        && sx >= x0
                        && sx <= x1
                    {
                        let dx = (xf - sx) / 9.0;
                        let dy = (yf - yc) / 4.5;
                        let g = (-(dx * dx + dy * dy) * 1.4).exp()
                            * 0.72
                            * glint_strength
                            * alpha_scale;
                        if g > 1e-5 {
                            let inv = 1.0 - g;
                            lr = (0.85 + 0.15 * hc[0]) * g + lr * inv;
                            lg = (0.94 + 0.06 * hc[1]) * g + lg * inv;
                            lb = 1.0 * g + lb * inv;
                            la = g + la * inv;
                        }
                    }
                }
            }

            if la > 1e-5 {
                let idx = (y * w + x) * 4;
                let inv = 1.0 - la;
                frame.data[idx] = lr + frame.data[idx] * inv;
                frame.data[idx + 1] = lg + frame.data[idx + 1] * inv;
                frame.data[idx + 2] = lb + frame.data[idx + 2] * inv;
                frame.data[idx + 3] = la + frame.data[idx + 3] * inv;
            }
        }
    }
}

/// Draw 3 delicate glowing countdown dots (3 -> 2 -> 1) before a verse starts.
fn draw_lead_in_dots(frame: &mut PmImage, cfg: &StyleConfig, yc: f32, t: f64, cue: LeadInCue) {
    if !cfg.show_lead_in_dots || t < cue.start_sec || t > cue.end_sec {
        return;
    }
    let dur = (cue.end_sec - cue.start_sec).max(0.1);
    let u = ((t - cue.start_sec) / dur) as f32;
    let env = ease_out_cubic(((t - cue.start_sec) / 0.20) as f32)
        * (1.0 - ease_in_cubic(((t - (cue.end_sec - 0.25)) / 0.25).max(0.0) as f32));
    if env <= 1e-4 {
        return;
    }

    let w = frame.w;
    let h = frame.h;
    let y_lo = ((yc - 16.0).floor() as isize).clamp(0, h as isize) as usize;
    let y_hi = ((yc + 17.0).ceil() as isize).clamp(0, h as isize) as usize;
    let hc = cfg.hairline_active.to_f32_rgba();

    let dot_xs = [w as f32 * 0.5 - 24.0, w as f32 * 0.5, w as f32 * 0.5 + 24.0];

    for (idx, &dx_c) in dot_xs.iter().enumerate() {
        let seg_start = idx as f32 / 3.0;
        let seg_end = (idx + 1) as f32 / 3.0;
        let (dot_a, pulse) = if u >= seg_end {
            ((1.0 - (u - seg_end) / 0.10).max(0.0) * 0.22, 0.0)
        } else if u >= seg_start {
            let local = (u - seg_start) / (1.0 / 3.0);
            (0.95, (-((local - 0.15) / 0.35).powi(2)).exp())
        } else {
            (0.42, 0.0)
        };
        let a_tot = dot_a * env;
        if a_tot <= 1e-4 {
            continue;
        }

        let x_lo = ((dx_c - 18.0).floor() as isize).clamp(0, w as isize) as usize;
        let x_hi = ((dx_c + 19.0).ceil() as isize).clamp(0, w as isize) as usize;
        let glow_r = 5.5 + 2.5 * pulse;
        let core_r = 3.0 + 0.7 * pulse;

        for y in y_lo..y_hi {
            let dy = y as f32 - yc;
            for x in x_lo..x_hi {
                let dx = x as f32 - dx_c;
                let r = (dx * dx + dy * dy).sqrt();

                let sh = (1.0 - (r - 3.8) / 2.2).clamp(0.0, 1.0) * 0.55 * a_tot;
                let gl = (-(r / glow_r).powi(2)).exp() * (0.40 + 0.45 * pulse) * a_tot;
                let core = ((core_r - r) / 1.0).clamp(0.0, 1.0) * a_tot;

                let mut lr = 0.015 * sh;
                let mut lg = 0.03 * sh;
                let mut lb = 0.06 * sh;
                let mut la = sh;

                if gl > 1e-5 {
                    let inv = 1.0 - gl;
                    lr = hc[0] * gl + lr * inv;
                    lg = hc[1] * gl + lg * inv;
                    lb = hc[2] * gl + lb * inv;
                    la = gl + la * inv;
                }
                if core > 1e-5 {
                    let inv = 1.0 - core;
                    lr = (0.85 + 0.15 * pulse) * core + lr * inv;
                    lg = (0.94 + 0.06 * pulse) * core + lg * inv;
                    lb = 1.0 * core + lb * inv;
                    la = core + la * inv;
                }
                if la > 1e-5 {
                    let pi = (y * w + x) * 4;
                    let inv = 1.0 - la;
                    frame.data[pi] = lr + frame.data[pi] * inv;
                    frame.data[pi + 1] = lg + frame.data[pi + 1] * inv;
                    frame.data[pi + 2] = lb + frame.data[pi + 2] * inv;
                    frame.data[pi + 3] = la + frame.data[pi + 3] * inv;
                }
            }
        }
    }
}

/// Composite a single frame at timeline timestamp `t` using pre-rendered line/intro assets.
/// Pure function (thread-safe for Rayon parallel export!).
/// Returns `None` when the frame is 100% transparent.
pub fn composite_frame_at(
    t_raw: f64,
    lines: &[LyricLine],
    line_assets: &[PreRenderedLine],
    intro: Option<&PreRenderedIntro>,
    lead_ins: &[LeadInCue],
    cfg: &StyleConfig,
) -> Option<PmImage> {
    let offset_sec = cfg.global_offset_ms as f64 / 1000.0;
    let t = t_raw - offset_sec;
    let w = cfg.width as usize;
    let h = cfg.height as usize;

    // 1. Intro card (only if first line starts >= 3.8s)
    let first_start = lines.first().map(|l| l.display_start).unwrap_or(5.0);
    if let Some(intro_asset) = intro {
        let intro_end = (first_start - 1.1).min(3.55);
        if intro_end > 1.5 && t >= 0.55 && t <= intro_end {
            let fin = ease_out_cubic(((t - 0.55) / 0.45) as f32);
            let fout = if t > intro_end - 0.55 {
                1.0 - ease_in_cubic(((t - (intro_end - 0.55)) / 0.55) as f32)
            } else {
                1.0
            };
            let a = fin * fout;
            if a <= 1e-4 {
                return None;
            }
            let dy_top = (1.0 - fin) * 5.0 - (1.0 - fout) * 3.0;
            let mut frame = PmImage::zeros(w, h);
            frame.over_inplace(&shift_y_pm(&intro_asset.top, dy_top), a);
            if let Some(ref sub) = intro_asset.sub {
                let fin_s = ease_out_cubic(((t - 0.67) / 0.45) as f32);
                let dy_s = (1.0 - fin_s) * 4.0 - (1.0 - fout) * 3.0;
                frame.over_inplace(&shift_y_pm(sub, dy_s), fin_s * fout);
            }
            let cur_w = intro_asset.line_w * ease_out_cubic(((t - 0.60) / 0.55) as f32);
            draw_hairline_and_glint(
                &mut frame,
                cfg,
                intro_asset.divider_y,
                cur_w,
                None,
                a * 0.9,
                0.0,
            );
            return Some(frame);
        }
    }

    // 2. Find active lyric line and active lead-in cues
    let active_idx = lines
        .iter()
        .position(|l| t >= l.display_start && t <= l.display_end);
    let any_cue = cfg.show_lead_in_dots
        && lead_ins
            .iter()
            .any(|c| t >= c.start_sec && t <= c.end_sec);

    if active_idx.is_none() && !any_cue {
        return None;
    }

    let mut frame = PmImage::zeros(w, h);
    let mut dots_y = if cfg.height <= 180 {
        cfg.height as f32 * (66.0 / 120.0)
    } else {
        cfg.height as f32 * 0.5
    };

    if let Some(idx) = active_idx {
        let line = &lines[idx];
        let asset = &line_assets[idx];
        dots_y = asset.divider_y;
        let d0 = line.display_start;
        let d1 = line.display_end;
        let s0 = line.sing_start;
        let s1 = line.sing_end;

        let fin_r = ease_out_cubic(((t - d0) / 0.28) as f32);
        let fin_p = ease_out_cubic(((t - (d0 + 0.05)) / 0.28) as f32);
        let fout = if t > d1 - 0.22 {
            1.0 - ease_in_cubic(((t - (d1 - 0.22)) / 0.22) as f32)
        } else {
            1.0
        };

        let a_r = fin_r * fout;
        let a_p = fin_p * fout;
        let dy_r = (1.0 - fin_r) * 5.0 - (1.0 - fout) * 3.0;
        let dy_p = (1.0 - fin_p) * 4.0 - (1.0 - fout) * 3.0;

        let p = line.progress_at(t);
        let is_singing = t > s0 && t < s1;

        let (romaji, sweep_vis) = blend_karaoke_runs(
            &asset.unsung,
            &asset.sung,
            &asset.runs,
            p,
            cfg.sweep_feather,
            asset.line_w,
        );

        if a_r > 1e-4 {
            frame.over_inplace(&shift_y_pm(&romaji, dy_r), a_r);
        }

        if a_p > 1e-4 {
            if let (Some(ref ti), Some(ref ta)) = (&asset.trans_idle, &asset.trans_active) {
                let bright = if t < s0 {
                    0.0
                } else if t < s0 + 0.35 {
                    ease_out_cubic(((t - s0) / 0.35) as f32)
                } else {
                    1.0
                };
                let mut pt = PmImage::zeros(w, h);
                let inv = 1.0 - bright;
                for i in 0..pt.data.len() {
                    pt.data[i] = ti.data[i] * inv + ta.data[i] * bright;
                }
                frame.over_inplace(&shift_y_pm(&pt, dy_p), a_p);
            }
        }

        if asset.trans_idle.is_some() {
            let glint_s = if is_singing {
                1.0
            } else if t > s1 {
                (1.0 - ((t - s1) / 0.35) as f32).max(0.0)
            } else {
                0.0
            };
            draw_hairline_and_glint(
                &mut frame,
                cfg,
                asset.divider_y,
                asset.line_w,
                sweep_vis,
                a_r,
                glint_s,
            );
        }
    }

    for &cue in lead_ins {
        draw_lead_in_dots(&mut frame, cfg, dots_y, t, cue);
    }

    Some(frame)
}

/// Render a direct single-line static preview at explicit sweep progress `p in [0..1]` (used by UI scrubber).
pub fn composite_line_preview(
    asset: &PreRenderedLine,
    progress: f32,
    cfg: &StyleConfig,
) -> PmImage {
    let w = cfg.width as usize;
    let h = cfg.height as usize;
    let p = progress.clamp(0.0, 1.0);
    let mut frame = PmImage::zeros(w, h);

    let (romaji, sweep_vis) = blend_karaoke_runs(
        &asset.unsung,
        &asset.sung,
        &asset.runs,
        p,
        cfg.sweep_feather,
        asset.line_w,
    );
    frame.over_inplace(&romaji, 1.0);

    if let (Some(ref ti), Some(ref ta)) = (&asset.trans_idle, &asset.trans_active) {
        let bright = if p > 0.01 { 1.0 } else { 0.0 };
        frame.over_inplace(if bright > 0.5 { ta } else { ti }, 1.0);
        let glint = if p > 0.01 && p < 0.99 { 1.0 } else { 0.0 };
        draw_hairline_and_glint(
            &mut frame,
            cfg,
            asset.divider_y,
            asset.line_w,
            sweep_vis,
            1.0,
            glint,
        );
    }

    frame
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{snap_even_dim, CanvasPreset};

    fn sample_line() -> LyricLine {
        LyricLine {
            id: 0,
            lrc_start: 5.0,
            sing_start: 5.0,
            sing_end: 10.0,
            display_start: 4.5,
            display_end: 10.5,
            top_text: "Hizamazuki, tanoshiku mo nai no ni emi o ukabete".to_string(),
            bottom_text: "Ajoelhado, forçando um sorriso sem alegria alguma".to_string(),
            word_spans: Vec::new(),
            manual_sync: false,
            progress_lut: Vec::new(),
        }
    }

    #[test]
    fn test_prerender_and_alpha_hygiene() {
        let mut renderer = KaraokeRenderer::new();
        let cfg = StyleConfig::default();
        let line = sample_line();
        let asset = renderer.prerender_line(&line, &cfg);
        assert_eq!(asset.runs.len(), 1);
        assert!(asset.runs[0].x1 > asset.runs[0].x0);
        assert!(asset.runs[0].x1 < cfg.width as f32);

        let frame = composite_line_preview(&asset, 0.5, &cfg);
        let rgba = frame.to_straight_rgba_u8();
        assert_eq!(rgba.len(), (cfg.width * cfg.height * 4) as usize);
        let max_a = rgba.chunks_exact(4).map(|p| p[3]).max().unwrap_or(0);
        let min_a = rgba.chunks_exact(4).map(|p| p[3]).min().unwrap_or(255);
        assert_eq!(min_a, 0, "corners should be transparent");
        assert!(max_a > 240, "text should be opaque");
    }

    #[test]
    fn test_vertical_mobile_multiline_wrap_and_even_snap() {
        assert_eq!(snap_even_dim(851, 240, 1920), 850);
        assert_eq!(snap_even_dim(100, 240, 1920), 240);

        let mut renderer = KaraokeRenderer::new();
        let mut cfg = StyleConfig::default();
        CanvasPreset::Vertical.apply_to(&mut cfg);
        assert_eq!((cfg.width, cfg.height), (480, 850));

        let line = sample_line();
        let asset = renderer.prerender_line(&line, &cfg);
        assert!(
            asset.runs.len() >= 2,
            "Long line on 480x850 vertical canvas should wrap onto >=2 visual rows, got {}",
            asset.runs.len()
        );
        for r in &asset.runs {
            assert!(r.x0 >= 0.0 && r.x1 <= cfg.width as f32);
            assert!(r.y0 >= 0.0 && r.y1 <= cfg.height as f32);
        }

        let frame = composite_line_preview(&asset, 0.55, &cfg);
        let rgba = frame.to_straight_rgba_u8();
        assert_eq!(rgba.len(), (480 * 850 * 4) as usize);
        assert!(rgba.chunks_exact(4).map(|p| p[3]).max().unwrap_or(0) > 240);
    }

    #[test]
    fn test_compact_custom_box_fits_without_clipping() {
        let mut renderer = KaraokeRenderer::new();
        let mut cfg = StyleConfig::default();
        cfg.width = 360;
        cfg.height = 160;
        cfg.canvas_preset = CanvasPreset::Custom;
        let line = sample_line();
        let asset = renderer.prerender_line(&line, &cfg);
        assert!(!asset.runs.is_empty());
        for r in &asset.runs {
            assert!(r.y0 >= 0.0 && r.y1 <= cfg.height as f32);
        }
    }
}
