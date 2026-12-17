use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RgbaColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl RgbaColor {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub fn from_hex(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('#');
        match s.len() {
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                Some(Self::rgb(r, g, b))
            }
            8 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                let a = u8::from_str_radix(&s[6..8], 16).ok()?;
                Some(Self::new(r, g, b, a))
            }
            _ => None,
        }
    }

    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
        }
    }

    pub fn to_u32_rgb(self) -> u32 {
        ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }

    pub fn to_f32_rgba(self) -> [f32; 4] {
        [
            self.r as f32 / 255.0,
            self.g as f32 / 255.0,
            self.b as f32 / 255.0,
            self.a as f32 / 255.0,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PalettePreset {
    GinIro,
    GoldAmber,
    CrimsonRose,
    EmeraldMint,
    VioletNeon,
    WarmSepia,
}

impl PalettePreset {
    pub const ALL: &'static [Self] = &[
        Self::GinIro,
        Self::GoldAmber,
        Self::CrimsonRose,
        Self::EmeraldMint,
        Self::VioletNeon,
        Self::WarmSepia,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::GinIro => "Gin-iro",
            Self::GoldAmber => "Gold Amber",
            Self::CrimsonRose => "Crimson",
            Self::EmeraldMint => "Emerald",
            Self::VioletNeon => "Violet",
            Self::WarmSepia => "Sepia",
        }
    }

    pub fn swatch_rgb(self) -> u32 {
        match self {
            Self::GinIro => 0x4DB8FF,
            Self::GoldAmber => 0xFFB84D,
            Self::CrimsonRose => 0xFF4D6D,
            Self::EmeraldMint => 0x38E5A3,
            Self::VioletNeon => 0xB37CFF,
            Self::WarmSepia => 0xE6C29F,
        }
    }

    pub fn apply_to(self, cfg: &mut StyleConfig) {
        cfg.preset = self;
        match self {
            Self::GinIro => {
                cfg.sung_top = RgbaColor::rgb(255, 255, 255);
                cfg.sung_mid = RgbaColor::rgb(189, 232, 255);
                cfg.sung_bottom = RgbaColor::rgb(77, 184, 255);
                cfg.unsung_top = RgbaColor::new(166, 184, 207, 220);
                cfg.unsung_bottom = RgbaColor::new(125, 143, 171, 214);
                cfg.trans_idle = RgbaColor::new(224, 235, 245, 242);
                cfg.trans_active = RgbaColor::rgb(245, 250, 255);
                cfg.outline_color = RgbaColor::new(7, 11, 20, 245);
                cfg.glow_color = RgbaColor::rgb(71, 176, 255);
                cfg.hairline_active = RgbaColor::rgb(158, 222, 255);
            }
            Self::GoldAmber => {
                cfg.sung_top = RgbaColor::rgb(255, 253, 240);
                cfg.sung_mid = RgbaColor::rgb(255, 224, 140);
                cfg.sung_bottom = RgbaColor::rgb(255, 166, 48);
                cfg.unsung_top = RgbaColor::new(196, 184, 162, 220);
                cfg.unsung_bottom = RgbaColor::new(152, 138, 116, 214);
                cfg.trans_idle = RgbaColor::new(242, 234, 220, 242);
                cfg.trans_active = RgbaColor::rgb(255, 250, 238);
                cfg.outline_color = RgbaColor::new(20, 12, 5, 245);
                cfg.glow_color = RgbaColor::rgb(255, 184, 64);
                cfg.hairline_active = RgbaColor::rgb(255, 214, 120);
            }
            Self::CrimsonRose => {
                cfg.sung_top = RgbaColor::rgb(255, 248, 250);
                cfg.sung_mid = RgbaColor::rgb(255, 176, 196);
                cfg.sung_bottom = RgbaColor::rgb(255, 74, 116);
                cfg.unsung_top = RgbaColor::new(194, 170, 180, 220);
                cfg.unsung_bottom = RgbaColor::new(148, 124, 136, 214);
                cfg.trans_idle = RgbaColor::new(244, 228, 234, 242);
                cfg.trans_active = RgbaColor::rgb(255, 245, 248);
                cfg.outline_color = RgbaColor::new(22, 6, 12, 245);
                cfg.glow_color = RgbaColor::rgb(255, 82, 124);
                cfg.hairline_active = RgbaColor::rgb(255, 152, 180);
            }
            Self::EmeraldMint => {
                cfg.sung_top = RgbaColor::rgb(248, 255, 252);
                cfg.sung_mid = RgbaColor::rgb(168, 255, 222);
                cfg.sung_bottom = RgbaColor::rgb(52, 224, 162);
                cfg.unsung_top = RgbaColor::new(164, 194, 184, 220);
                cfg.unsung_bottom = RgbaColor::new(122, 154, 144, 214);
                cfg.trans_idle = RgbaColor::new(224, 244, 236, 242);
                cfg.trans_active = RgbaColor::rgb(244, 255, 250);
                cfg.outline_color = RgbaColor::new(6, 18, 14, 245);
                cfg.glow_color = RgbaColor::rgb(56, 229, 163);
                cfg.hairline_active = RgbaColor::rgb(138, 248, 206);
            }
            Self::VioletNeon => {
                cfg.sung_top = RgbaColor::rgb(252, 248, 255);
                cfg.sung_mid = RgbaColor::rgb(218, 186, 255);
                cfg.sung_bottom = RgbaColor::rgb(166, 102, 255);
                cfg.unsung_top = RgbaColor::new(182, 170, 204, 220);
                cfg.unsung_bottom = RgbaColor::new(138, 126, 164, 214);
                cfg.trans_idle = RgbaColor::new(236, 228, 248, 242);
                cfg.trans_active = RgbaColor::rgb(250, 246, 255);
                cfg.outline_color = RgbaColor::new(14, 8, 24, 245);
                cfg.glow_color = RgbaColor::rgb(179, 124, 255);
                cfg.hairline_active = RgbaColor::rgb(206, 168, 255);
            }
            Self::WarmSepia => {
                cfg.sung_top = RgbaColor::rgb(255, 252, 245);
                cfg.sung_mid = RgbaColor::rgb(240, 222, 196);
                cfg.sung_bottom = RgbaColor::rgb(214, 174, 130);
                cfg.unsung_top = RgbaColor::new(186, 174, 160, 218);
                cfg.unsung_bottom = RgbaColor::new(142, 130, 118, 212);
                cfg.trans_idle = RgbaColor::new(238, 228, 216, 242);
                cfg.trans_active = RgbaColor::rgb(252, 246, 238);
                cfg.outline_color = RgbaColor::new(20, 14, 10, 245);
                cfg.glow_color = RgbaColor::rgb(230, 194, 159);
                cfg.hairline_active = RgbaColor::rgb(238, 208, 174);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HairlineStyle {
    Glint,
    Minimal,
    None,
}

impl HairlineStyle {
    pub const ALL: &'static [Self] = &[Self::Glint, Self::Minimal, Self::None];
    pub fn label(self) -> &'static str {
        match self {
            Self::Glint => "Glint",
            Self::Minimal => "Minimal",
            Self::None => "None",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SyncMode {
    Auto,
    VocalGuided,
    Linear,
    EnhancedLrc,
    ManualTap,
}

impl SyncMode {
    pub const ALL: &'static [Self] = &[
        Self::Auto,
        Self::VocalGuided,
        Self::Linear,
        Self::EnhancedLrc,
        Self::ManualTap,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::VocalGuided => "Vocal",
            Self::Linear => "Linear",
            Self::EnhancedLrc => "Sílabas",
            Self::ManualTap => "Manual-Tap",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExportFormat {
    WebmVp9,
    MovProRes4444,
}

impl ExportFormat {
    pub const ALL: &'static [Self] = &[Self::WebmVp9, Self::MovProRes4444];
    pub fn label(self) -> &'static str {
        match self {
            Self::WebmVp9 => "WebM VP9 Alpha",
            Self::MovProRes4444 => "MOV ProRes 4444",
        }
    }
    pub fn extension(self) -> &'static str {
        match self {
            Self::WebmVp9 => "webm",
            Self::MovProRes4444 => "mov",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CanvasPreset {
    #[default]
    Horizontal,
    Vertical,
    Custom,
}

impl CanvasPreset {
    pub const ALL: &'static [Self] = &[Self::Horizontal, Self::Vertical, Self::Custom];

    pub fn label(self) -> &'static str {
        match self {
            Self::Horizontal => "Horizontal",
            Self::Vertical => "Vertical (Mobile)",
            Self::Custom => "Custom",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Horizontal => "Horizontal",
            Self::Vertical => "Vertical",
            Self::Custom => "Custom",
        }
    }

    pub fn apply_to(self, cfg: &mut StyleConfig) {
        cfg.canvas_preset = self;
        match self {
            Self::Horizontal => {
                cfg.width = 850;
                cfg.height = 120;
                cfg.responsive_layout = true;
            }
            Self::Vertical => {
                cfg.width = 480;
                cfg.height = 850;
                cfg.responsive_layout = true;
            }
            Self::Custom => {}
        }
    }
}

/// Clamp a video dimension into `[min, max]` and snap to an even integer (required by yuva420p).
pub fn snap_even_dim(v: u32, min: u32, max: u32) -> u32 {
    let clamped = v.clamp(min, max);
    let even = clamped & !1;
    if even < min {
        (min + 1) & !1
    } else {
        even
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BackdropMode {
    DarkChecker,
    LightChecker,
    SolidBlack,
    SolidWhite,
    ChromaGreen,
}

impl BackdropMode {
    pub const ALL: &'static [Self] = &[
        Self::DarkChecker,
        Self::LightChecker,
        Self::SolidBlack,
        Self::SolidWhite,
        Self::ChromaGreen,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::DarkChecker => "Dark",
            Self::LightChecker => "Light",
            Self::SolidBlack => "Black",
            Self::SolidWhite => "White",
            Self::ChromaGreen => "Green",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StyleConfig {
    pub preset: PalettePreset,
    // Colors
    pub sung_top: RgbaColor,
    pub sung_mid: RgbaColor,
    pub sung_bottom: RgbaColor,
    pub unsung_top: RgbaColor,
    pub unsung_bottom: RgbaColor,
    pub trans_idle: RgbaColor,
    pub trans_active: RgbaColor,
    pub outline_color: RgbaColor,
    pub glow_color: RgbaColor,
    pub hairline_active: RgbaColor,
    // Effects
    pub glow_alpha: f32,
    pub glow_blur: f32,
    pub stroke_width: f32,
    pub trans_stroke_width: f32,
    pub shadow_alpha: f32,
    pub shadow_blur: f32,
    // Typography & Layout
    pub font_family: String,
    pub top_font_size: f32,
    pub bottom_font_size: f32,
    pub top_weight: u16,
    pub bottom_weight: u16,
    pub letter_spacing: f32,
    pub top_y: f32,
    pub divider_y: f32,
    pub bottom_y: f32,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub canvas_preset: CanvasPreset,
    #[serde(default = "default_true")]
    pub responsive_layout: bool,
    // Animation & Sync
    pub sweep_feather: f32,
    pub hairline_style: HairlineStyle,
    pub show_intro_card: bool,
    pub intro_title: String,
    pub intro_subtitle: String,
    pub show_lead_in_dots: bool,
    pub global_offset_ms: i32,
    pub sync_mode: SyncMode,
    pub vocal_weight: f32,
    // Export
    pub fps: u32,
    pub crf: u32,
    pub include_audio: bool,
    pub export_format: ExportFormat,
}

impl Default for StyleConfig {
    fn default() -> Self {
        let mut cfg = Self {
            preset: PalettePreset::GinIro,
            sung_top: RgbaColor::rgb(255, 255, 255),
            sung_mid: RgbaColor::rgb(189, 232, 255),
            sung_bottom: RgbaColor::rgb(77, 184, 255),
            unsung_top: RgbaColor::new(166, 184, 207, 220),
            unsung_bottom: RgbaColor::new(125, 143, 171, 214),
            trans_idle: RgbaColor::new(224, 235, 245, 242),
            trans_active: RgbaColor::rgb(245, 250, 255),
            outline_color: RgbaColor::new(7, 11, 20, 245),
            glow_color: RgbaColor::rgb(71, 176, 255),
            hairline_active: RgbaColor::rgb(158, 222, 255),
            glow_alpha: 0.56,
            glow_blur: 5.5,
            stroke_width: 3.3,
            trans_stroke_width: 2.5,
            shadow_alpha: 0.74,
            shadow_blur: 3.0,
            font_family: "Fira Sans".to_string(),
            top_font_size: 29.5,
            bottom_font_size: 19.5,
            top_weight: 600,
            bottom_weight: 500,
            letter_spacing: 0.2,
            top_y: 36.0,
            divider_y: 66.0,
            bottom_y: 91.5,
            width: 850,
            height: 120,
            canvas_preset: CanvasPreset::Horizontal,
            responsive_layout: true,
            sweep_feather: 18.0,
            hairline_style: HairlineStyle::Glint,
            show_intro_card: true,
            intro_title: String::new(),
            intro_subtitle: String::new(),
            show_lead_in_dots: true,
            global_offset_ms: 0,
            sync_mode: SyncMode::Auto,
            vocal_weight: 0.80,
            fps: 60,
            crf: 18,
            include_audio: true,
            export_format: ExportFormat::WebmVp9,
        };
        PalettePreset::GinIro.apply_to(&mut cfg);
        cfg
    }
}

impl StyleConfig {
    pub fn render_hash(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.sung_top.hash(&mut h);
        self.sung_mid.hash(&mut h);
        self.sung_bottom.hash(&mut h);
        self.unsung_top.hash(&mut h);
        self.unsung_bottom.hash(&mut h);
        self.trans_idle.hash(&mut h);
        self.trans_active.hash(&mut h);
        self.outline_color.hash(&mut h);
        self.glow_color.hash(&mut h);
        self.hairline_active.hash(&mut h);
        self.glow_alpha.to_bits().hash(&mut h);
        self.glow_blur.to_bits().hash(&mut h);
        self.stroke_width.to_bits().hash(&mut h);
        self.trans_stroke_width.to_bits().hash(&mut h);
        self.shadow_alpha.to_bits().hash(&mut h);
        self.shadow_blur.to_bits().hash(&mut h);
        self.font_family.hash(&mut h);
        self.top_font_size.to_bits().hash(&mut h);
        self.bottom_font_size.to_bits().hash(&mut h);
        self.top_weight.hash(&mut h);
        self.bottom_weight.hash(&mut h);
        self.letter_spacing.to_bits().hash(&mut h);
        self.top_y.to_bits().hash(&mut h);
        self.divider_y.to_bits().hash(&mut h);
        self.bottom_y.to_bits().hash(&mut h);
        self.width.hash(&mut h);
        self.height.hash(&mut h);
        self.canvas_preset.hash(&mut h);
        self.responsive_layout.hash(&mut h);
        self.intro_title.hash(&mut h);
        self.intro_subtitle.hash(&mut h);
        h.finish()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WordSpan {
    pub start_sec: f64,
    pub end_sec: f64,
    pub char_start: usize,
    pub char_end: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LyricLine {
    pub id: usize,
    pub lrc_start: f64,
    pub sing_start: f64,
    pub sing_end: f64,
    pub display_start: f64,
    pub display_end: f64,
    pub top_text: String,
    pub bottom_text: String,
    pub word_spans: Vec<WordSpan>,
    /// True when the user has manually edited this line's timing (protected from auto recompute)
    #[serde(default)]
    pub manual_sync: bool,
    /// Monotonic 0..1 karaoke sweep curve sampled evenly across [sing_start, sing_end]
    #[serde(skip)]
    pub progress_lut: Vec<f32>,
}

impl LyricLine {
    pub fn content_hash(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.top_text.hash(&mut h);
        self.bottom_text.hash(&mut h);
        h.finish()
    }

    /// Sample the line's sync curve (`progress_lut`) at normalized time `u` in [0, 1].
    pub fn progress_at_normalized(&self, u: f64) -> f32 {
        let u = u.clamp(0.0, 1.0);
        if self.progress_lut.len() >= 2 {
            let idx_f = u * (self.progress_lut.len() - 1) as f64;
            let i0 = idx_f as usize;
            let i1 = (i0 + 1).min(self.progress_lut.len() - 1);
            let frac = (idx_f - i0 as f64) as f32;
            self.progress_lut[i0] * (1.0 - frac) + self.progress_lut[i1] * frac
        } else {
            u as f32
        }
    }

    /// Evaluate karaoke progress p in [0, 1] at time `t` (already offset-adjusted).
    pub fn progress_at(&self, t: f64) -> f32 {
        if t <= self.sing_start {
            return 0.0;
        }
        if t >= self.sing_end || self.sing_end <= self.sing_start + 1e-5 {
            return 1.0;
        }
        let u = ((t - self.sing_start) / (self.sing_end - self.sing_start)).clamp(0.0, 1.0);
        self.progress_at_normalized(u)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LeadInCue {
    pub start_sec: f64,
    pub end_sec: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LrcMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub length_sec: Option<f64>,
    pub offset_ms: i32,
}

#[derive(Debug, Clone)]
pub struct ParsedLrc {
    pub metadata: LrcMetadata,
    pub lines: Vec<LyricLine>,
}
