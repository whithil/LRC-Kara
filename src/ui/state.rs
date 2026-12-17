use crate::audio::{
    analyze_audio_file, apply_sync, reconcile_display_windows, split_syllables, AudioAnalysis,
    AudioPlayer,
};
use crate::exporter::{export_video, is_ffmpeg_available, ExportProgress};
use crate::llm::{
    delete_model, download_model, download_vulkan_runtime, find_llama_server, is_model_installed,
    process_lyrics_one_shot, AiTask, DownloadProgress, ModelPreset, TargetLang,
};
use crate::lrc::{load_lrc_file, merge_translation_lrc, parse_lrc_str, save_lrc_file};
use crate::model::{
    snap_even_dim, BackdropMode, CanvasPreset, LeadInCue, LrcMetadata, LyricLine, PalettePreset,
    RgbaColor, StyleConfig, WordSpan,
};
use crate::providers::{read_audio_tags, search_lrc, LrcProviderChoice, LrcSearchResult};
use crate::renderer::{composite_frame_at, composite_line_preview, KaraokeRenderer};
use gpui::{Context, FocusHandle, RenderImage, Window};
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct TapSession {
    pub line_idx: usize,
    pub syllables: Vec<(usize, usize, String)>,
    pub stamps: Vec<f64>,
    pub local_clock: Option<Instant>,
    pub local_base_sec: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    Lines,
    Palette,
    Typography,
    MotionSync,
    Export,
}

#[derive(Debug, Clone)]
pub struct CollapsibleState {
    pub left_panel: bool,
    pub files: bool,
    pub line_editor: bool,
    pub palette_presets: bool,
    pub palette_custom: bool,
    pub palette_effects: bool,
    pub typo_canvas: bool,
    pub typo_font: bool,
    pub typo_positions: bool,
    pub sync_core: bool,
    pub sync_extras: bool,
    pub export_settings: bool,
    pub export_presets: bool,
    pub top_right_lyrics: bool,
    pub bottom_right_ai: bool,
}

impl Default for CollapsibleState {
    fn default() -> Self {
        Self {
            // All side panels start collapsed to sleek 48px icon rails by default
            left_panel: false,
            files: true,
            line_editor: true,
            palette_presets: true,
            palette_custom: false,
            palette_effects: false,
            typo_canvas: true,
            typo_font: true,
            typo_positions: false,
            sync_core: true,
            sync_extras: false,
            export_settings: true,
            export_presets: false,
            top_right_lyrics: false,
            bottom_right_ai: false,
        }
    }
}

/// Parse a user-entered timestamp in seconds (`12.50`, `12,50`) or `mm:ss.xx` (`01:12.50`, `01:12,50`).
pub fn parse_time_input(raw: &str) -> Option<f64> {
    let cleaned = raw.trim().replace(',', ".");
    if cleaned.is_empty() {
        return None;
    }
    if let Some((m_str, s_str)) = cleaned.split_once(':') {
        let mins: f64 = m_str.trim().parse().ok()?;
        let secs: f64 = s_str.trim().parse().ok()?;
        if !mins.is_finite() || !secs.is_finite() || mins < 0.0 || secs < 0.0 {
            return None;
        }
        return Some(mins * 60.0 + secs);
    }
    let v: f64 = cleaned.parse().ok()?;
    if !v.is_finite() || v < 0.0 {
        return None;
    }
    Some(v)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSlot {
    SungTop,
    SungMid,
    SungBottom,
    UnsungTop,
    UnsungBottom,
    TransActive,
    Outline,
    Glow,
    Hairline,
}

impl ColorSlot {
    pub const ALL: &'static [Self] = &[
        Self::SungTop,
        Self::SungMid,
        Self::SungBottom,
        Self::UnsungTop,
        Self::UnsungBottom,
        Self::TransActive,
        Self::Outline,
        Self::Glow,
        Self::Hairline,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::SungTop => "Sung Top",
            Self::SungMid => "Sung Mid",
            Self::SungBottom => "Sung Bot",
            Self::UnsungTop => "Unsung Top",
            Self::UnsungBottom => "Unsung Bot",
            Self::TransActive => "Translation",
            Self::Outline => "Outline",
            Self::Glow => "Glow",
            Self::Hairline => "Hairline",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditField {
    LineTop,
    LineBottom,
    LineStart,
    LineSingStart,
    LineSingEnd,
    IntroTitle,
    IntroSubtitle,
    ColorHex,
    SearchQuery,
    CanvasWidth,
    CanvasHeight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeAxis {
    Right,
    Bottom,
    Corner,
}

#[derive(Debug, Clone, Copy)]
pub struct DragResizeState {
    pub axis: ResizeAxis,
    pub start_x: f32,
    pub start_y: f32,
    pub start_w: u32,
    pub start_h: u32,
    pub preview_scale: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewMode {
    LineScrub,
    Timeline,
}

pub struct ExportJob {
    pub progress: Arc<ExportProgress>,
    pub result: Arc<Mutex<Option<Result<String, String>>>>,
}

pub struct DownloadJob {
    pub label: String,
    pub progress: Arc<DownloadProgress>,
    pub result: Arc<Mutex<Option<Result<String, String>>>>,
}

pub struct AiJob {
    pub cancelled: Arc<AtomicBool>,
    pub result: Arc<Mutex<Option<Result<(Vec<(String, String)>, f64), String>>>>,
}

pub struct StudioApp {
    pub focus_handle: FocusHandle,
    pub renderer: KaraokeRenderer,
    pub system_fonts: Vec<String>,
    pub ffmpeg_ok: bool,

    // Project data
    pub lrc_path: Option<PathBuf>,
    pub trans_path: Option<PathBuf>,
    pub audio_path: Option<PathBuf>,
    pub metadata: LrcMetadata,
    pub lines: Vec<LyricLine>,
    pub lead_ins: Vec<LeadInCue>,
    pub analysis: Option<AudioAnalysis>,
    pub total_duration: f64,
    pub style: StyleConfig,

    // Preview & Playback state
    pub selected_line: usize,
    pub preview_mode: PreviewMode,
    pub line_progress: f32,
    pub current_time: f64,
    pub backdrop: BackdropMode,
    pub preview_image: Option<Arc<RenderImage>>,
    pub preview_dirty: bool,
    pub audio_player: AudioPlayer,

    // Inspector & Editing state
    pub active_tab: InspectorTab,
    pub selected_color_slot: ColorSlot,
    pub active_field: Option<EditField>,
    pub edit_buffer: String,
    pub edit_original: String,
    pub status_msg: String,

    // Collapsible sections & panels state
    pub panels: CollapsibleState,

    // Smooth yellow hover-help state for window status bar
    pub hover_hint: Option<String>,
    pub hover_display: Option<String>,
    pub hover_alpha: f32,

    // Export state
    pub export_job: Option<ExportJob>,

    // Online LRC Search state
    pub search_query: String,
    pub search_provider: LrcProviderChoice,
    pub search_results: Vec<LrcSearchResult>,
    pub search_job: Option<Arc<Mutex<Option<Vec<LrcSearchResult>>>>>,

    // On-demand Local GGUF AI state
    pub ai_model: ModelPreset,
    pub ai_task: AiTask,
    pub ai_lang: TargetLang,
    pub download_job: Option<DownloadJob>,
    pub ai_job: Option<AiJob>,

    // Interactive mouse canvas resize state
    pub drag_resize: Option<DragResizeState>,

    // Guard against opening multiple native file dialogs simultaneously
    pub dialog_open: bool,

    // Manual-Tap syllable timing popup session
    pub tap_session: Option<TapSession>,
}

impl StudioApp {
    pub fn new(
        lrc_init: Option<PathBuf>,
        trans_init: Option<PathBuf>,
        audio_init: Option<PathBuf>,
        preset_init: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Self {
        let renderer = KaraokeRenderer::new();
        let system_fonts = renderer.system_font_families();
        let ffmpeg_ok = is_ffmpeg_available();

        let mut style = StyleConfig::default();
        if let Some(p) = preset_init {
            if let Ok(s) = std::fs::read_to_string(&p) {
                if let Ok(loaded) = serde_json::from_str::<StyleConfig>(&s) {
                    style = loaded;
                }
            }
        }
        // Pick a guaranteed installed sans-serif fallback if Fira Sans isn't installed
        if !system_fonts.iter().any(|f| f == &style.font_family) {
            if let Some(fallback) = system_fonts
                .iter()
                .find(|f| {
                    f.contains("Segoe UI")
                        || f.contains("Noto Sans")
                        || f.contains("DejaVu Sans")
                        || f.contains("Liberation Sans")
                        || f.contains("Arial")
                })
                .or_else(|| system_fonts.first())
            {
                style.font_family = fallback.clone();
            }
        }

        let mut app = Self {
            focus_handle: cx.focus_handle(),
            renderer,
            system_fonts,
            ffmpeg_ok,
            lrc_path: None,
            trans_path: None,
            audio_path: None,
            metadata: LrcMetadata::default(),
            lines: Vec::new(),
            lead_ins: Vec::new(),
            analysis: None,
            total_duration: 30.0,
            style,
            selected_line: 0,
            preview_mode: PreviewMode::LineScrub,
            line_progress: 0.45,
            current_time: 0.0,
            backdrop: BackdropMode::DarkChecker,
            preview_image: None,
            preview_dirty: true,
            audio_player: AudioPlayer::new(),
            active_tab: InspectorTab::Lines,
            selected_color_slot: ColorSlot::SungBottom,
            active_field: None,
            edit_buffer: String::new(),
            edit_original: String::new(),
            status_msg: if ffmpeg_ok {
                "Pronto. Use a barra de ícones à esquerda (48px) para Arquivos, Paleta, Texto, Sync e Export — e os ícones raros à direita para Buscar Letras (topo) e IA (base).".to_string()
            } else {
                "Aviso: ffmpeg não encontrado no PATH — exportação de vídeo indisponível.".to_string()
            },
            panels: CollapsibleState::default(),
            hover_hint: None,
            hover_display: None,
            hover_alpha: 0.0,
            export_job: None,
            search_query: String::new(),
            search_provider: LrcProviderChoice::All,
            search_results: Vec::new(),
            search_job: None,
            ai_model: ModelPreset::Qwen35_4B,
            ai_task: AiTask::RomajiAndTranslate,
            ai_lang: TargetLang::PtBr,
            download_job: None,
            ai_job: None,
            drag_resize: None,
            dialog_open: false,
            tap_session: None,
        };

        if let Some(lrc_p) = lrc_init {
            app.load_lrc(lrc_p);
        } else {
            // Load a clean built-in sample line so the studio immediately shows live WYSIWYG preview
            app.metadata.title = "Yorozuya Blues".to_string();
            app.metadata.artist = "Audio Highs".to_string();
            app.style.intro_title = "Yorozuya Blues".to_string();
            app.style.intro_subtitle = "Gintama OST · Audio Highs".to_string();
            app.lines = vec![
                LyricLine {
                    id: 0,
                    lrc_start: 5.44,
                    sing_start: 5.44,
                    sing_end: 11.40,
                    display_start: 4.90,
                    display_end: 11.60,
                    top_text: "Sesuji nobashi ikite yuku".to_string(),
                    bottom_text: "Viver de cabeça erguida".to_string(),
                    word_spans: Vec::new(),
                    manual_sync: false,
                    progress_lut: Vec::new(),
                },
                LyricLine {
                    id: 1,
                    lrc_start: 11.69,
                    sing_start: 13.00,
                    sing_end: 15.30,
                    display_start: 11.69,
                    display_end: 15.55,
                    top_text: "Kuchi de iu no wa kantan".to_string(),
                    bottom_text: "Da boca pra fora é fácil dizer".to_string(),
                    word_spans: Vec::new(),
                    manual_sync: false,
                    progress_lut: Vec::new(),
                },
                LyricLine {
                    id: 2,
                    lrc_start: 15.59,
                    sing_start: 16.00,
                    sing_end: 18.60,
                    display_start: 15.59,
                    display_end: 19.20,
                    top_text: "Gin-iro no tamashii, mune ni himete".to_string(),
                    bottom_text: "Guardando uma alma prateada no peito".to_string(),
                    word_spans: Vec::new(),
                    manual_sync: false,
                    progress_lut: Vec::new(),
                },
            ];
            app.total_duration = 22.0;
        }

        if let Some(tp) = trans_init {
            app.load_trans_lrc(tp);
        }
        if let Some(ap) = audio_init {
            app.load_audio(ap);
        }

        app.rebuild_preview();

        // Start 30fps refresh loop for live playback animation & export progress
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                let ok = this.update(cx, |app, cx| {
                    let mut changed = false;

                    if app.audio_player.is_playing() {
                        let t = app.audio_player.current_time();
                        if t >= app.total_duration {
                            app.audio_player.pause();
                            app.current_time = app.total_duration;
                        } else {
                            app.current_time = t;
                            // Auto-highlight active line (never hijack while editing a line field or tapping syllables)
                            let editing_line = app.tap_session.is_some()
                                || matches!(
                                    app.active_field,
                                    Some(
                                        EditField::LineTop
                                            | EditField::LineBottom
                                            | EditField::LineStart
                                            | EditField::LineSingStart
                                            | EditField::LineSingEnd
                                    )
                                );
                            if !editing_line {
                                let eff_t = t - app.style.global_offset_ms as f64 / 1000.0;
                                if let Some(idx) = app
                                    .lines
                                    .iter()
                                    .position(|l| eff_t >= l.display_start && eff_t <= l.display_end)
                                {
                                    app.selected_line = idx;
                                    app.line_progress = app.lines[idx].progress_at(eff_t);
                                }
                            }
                        }
                        app.preview_mode = PreviewMode::Timeline;
                        app.preview_dirty = true;
                        changed = true;
                    }

                    if let Some(ref job) = app.export_job {
                        changed = true;
                        let done = job.result.lock().ok().and_then(|mut g| g.take());
                        if let Some(res) = done {
                            app.export_job = None;
                            match res {
                                Ok(msg) => app.status_msg = msg,
                                Err(err) => app.status_msg = format!("Erro na exportação: {}", err),
                            }
                        }
                    }

                    if let Some(ref sjob) = app.search_job {
                        let done = sjob.lock().ok().and_then(|mut g| g.take());
                        if let Some(results) = done {
                            app.search_job = None;
                            let count = results.len();
                            app.search_results = results;
                            app.status_msg = if count > 0 {
                                format!("Busca concluída: {} resultado(s) encontrado(s).", count)
                            } else {
                                "Nenhum resultado encontrado. Tente editar a busca ou mudar o provedor.".to_string()
                            };
                            changed = true;
                        }
                    }

                    if let Some(ref djob) = app.download_job {
                        changed = true;
                        let done = djob.result.lock().ok().and_then(|mut g| g.take());
                        if let Some(res) = done {
                            app.download_job = None;
                            match res {
                                Ok(msg) => app.status_msg = msg,
                                Err(err) => app.status_msg = format!("Erro no download: {}", err),
                            }
                        }
                    }

                    if let Some(ref ajob) = app.ai_job {
                        changed = true;
                        let done = ajob.result.lock().ok().and_then(|mut g| g.take());
                        if let Some(res) = done {
                            app.ai_job = None;
                            match res {
                                Ok((updated, elapsed)) => {
                                    for (i, (top, bot)) in updated.into_iter().enumerate() {
                                        if let Some(line) = app.lines.get_mut(i) {
                                            line.top_text = top;
                                            line.bottom_text = bot;
                                        }
                                    }
                                    app.renderer.clear_cache();
                                    app.preview_dirty = true;
                                    app.status_msg = format!(
                                        "IA concluída em {:.1}s — processo encerrado e VRAM/RAM liberadas!",
                                        elapsed
                                    );
                                }
                                Err(err) => app.status_msg = format!("Erro na IA local: {}", err),
                            }
                        }
                    }

                    // Smoothly bloom/fade yellow hover hint in bottom status bar
                    if app.hover_hint.is_some() {
                        if app.hover_alpha < 1.0 {
                            app.hover_alpha = (app.hover_alpha + 0.16).min(1.0);
                            changed = true;
                        }
                    } else if app.hover_alpha > 0.0 {
                        app.hover_alpha = (app.hover_alpha - 0.18).max(0.0);
                        if app.hover_alpha <= 0.01 {
                            app.hover_alpha = 0.0;
                            app.hover_display = None;
                        }
                        changed = true;
                    }

                    if app.preview_dirty {
                        app.rebuild_preview();
                        changed = true;
                    }

                    if changed {
                        cx.notify();
                    }
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();

        app
    }

    pub fn load_lrc(&mut self, path: PathBuf) {
        match load_lrc_file(&path) {
            Ok(parsed) => {
                self.metadata = parsed.metadata;
                self.lines = parsed.lines;
                self.lrc_path = Some(path.clone());
                self.selected_line = 0;
                if self.style.intro_title.is_empty() || !self.metadata.title.is_empty() {
                    self.style.intro_title = self.metadata.title.clone();
                }
                if !self.metadata.artist.is_empty() {
                    self.style.intro_subtitle = if !self.metadata.album.is_empty() {
                        format!("{} · {}", self.metadata.album, self.metadata.artist)
                    } else {
                        self.metadata.artist.clone()
                    };
                }
                if self.metadata.offset_ms != 0 {
                    self.style.global_offset_ms = self.metadata.offset_ms;
                }
                if self.analysis.is_none() {
                    self.total_duration = self
                        .metadata
                        .length_sec
                        .or_else(|| self.lines.last().map(|l| l.lrc_start + 8.0))
                        .unwrap_or(30.0);
                }
                self.recompute_sync();
                self.renderer.clear_cache();
                self.preview_dirty = true;
                self.status_msg = format!(
                    "LRC carregado: {} ({} linhas)",
                    path.file_name().unwrap_or_default().to_string_lossy(),
                    self.lines.len()
                );
            }
            Err(e) => {
                self.status_msg = format!("Erro ao abrir LRC: {}", e);
            }
        }
    }

    pub fn load_trans_lrc(&mut self, path: PathBuf) {
        match load_lrc_file(&path) {
            Ok(trans) => {
                let mut tmp = crate::model::ParsedLrc {
                    metadata: self.metadata.clone(),
                    lines: self.lines.clone(),
                };
                merge_translation_lrc(&mut tmp, &trans);
                self.lines = tmp.lines;
                self.trans_path = Some(path.clone());
                self.renderer.clear_cache();
                self.preview_dirty = true;
                self.status_msg = format!(
                    "Tradução mesclada: {}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                );
            }
            Err(e) => {
                self.status_msg = format!("Erro ao abrir tradução: {}", e);
            }
        }
    }

    fn apply_loaded_audio(
        &mut self,
        path: PathBuf,
        query: Option<String>,
        res: Result<AudioAnalysis, String>,
    ) {
        if let Some(q) = query {
            if !q.is_empty() {
                self.search_query = q;
            }
        }
        match res {
            Ok(an) => {
                self.total_duration = an.duration_sec;
                self.analysis = Some(an);
                self.audio_path = Some(path.clone());
                self.audio_player.set_audio_path(Some(path.clone()));
                self.recompute_sync();
                self.preview_dirty = true;
                self.status_msg = format!(
                    "Áudio carregado: {} ({:.1}s)",
                    path.file_name().unwrap_or_default().to_string_lossy(),
                    self.total_duration
                );
            }
            Err(e) => {
                self.status_msg = format!("Erro ao decodificar áudio: {}", e);
            }
        }
    }

    pub fn load_audio(&mut self, path: PathBuf) {
        let query = read_audio_tags(&path).map(|t| t.clean_search_query());
        let res = analyze_audio_file(&path).map_err(|e| e.to_string());
        self.apply_loaded_audio(path, query, res);
    }

    pub fn load_audio_async(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let fname = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        self.status_msg = format!("Analisando áudio: {}...", fname);
        cx.notify();

        let path_bg = path.clone();
        cx.spawn(async move |this, cx| {
            let (query, res) = cx
                .background_executor()
                .spawn(async move {
                    let query = read_audio_tags(&path_bg).map(|t| t.clean_search_query());
                    let res = analyze_audio_file(&path_bg).map_err(|e| e.to_string());
                    (query, res)
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.apply_loaded_audio(path, query, res);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_hover_hint(&mut self, hint: impl Into<String>) {
        let h = hint.into();
        if self.hover_hint.as_deref() != Some(h.as_str()) {
            self.hover_hint = Some(h.clone());
            self.hover_display = Some(h);
            if self.hover_alpha > 0.35 {
                self.hover_alpha = 0.35;
            }
        }
    }

    pub fn clear_hover_hint(&mut self, expected: &str) {
        if self.hover_hint.as_deref() == Some(expected) {
            self.hover_hint = None;
        }
    }

    pub fn set_sync_mode(&mut self, mode: crate::model::SyncMode) {
        self.style.sync_mode = mode;
        self.recompute_sync();
        self.rebuild_preview();
        let count = self.lines.len();
        self.status_msg = match mode {
            crate::model::SyncMode::Auto => {
                format!(
                    "Modo Auto aplicado imediatamente ({} linhas · efetivo: {}).",
                    count,
                    self.effective_sync_badge()
                )
            }
            crate::model::SyncMode::VocalGuided => {
                if self.analysis.is_some() {
                    format!(
                        "Modo Vocal aplicado imediatamente ({} linhas · peso {:.0}%).",
                        count,
                        self.style.vocal_weight * 100.0
                    )
                } else {
                    "Modo Vocal selecionado — abra um arquivo de áudio para ativar a curva vocal (usando linear por enquanto).".to_string()
                }
            }
            crate::model::SyncMode::Linear => {
                format!("Modo Linear aplicado imediatamente ({} linhas em velocidade constante).", count)
            }
            crate::model::SyncMode::EnhancedLrc => {
                let has_tags = self.lines.iter().any(|l| !l.word_spans.is_empty());
                if has_tags {
                    format!("Modo Sílabas/Enhanced aplicado imediatamente ({} linhas com tags <mm:ss.xx>).", count)
                } else {
                    format!("Modo Sílabas aplicado imediatamente ({} linhas com ritmo silábico automático).", count)
                }
            }
            crate::model::SyncMode::ManualTap => {
                "Modo Manual-Tap ativo — clique em 'Cravar Sílabas' para marcar cada sílaba com a barra de espaço.".to_string()
            }
        };
    }

    pub fn set_vocal_weight(&mut self, weight: f32) {
        self.style.vocal_weight = weight.clamp(0.0, 1.0);
        self.recompute_sync();
        self.rebuild_preview();
        self.status_msg = format!(
            "Peso vocal ajustado para {:.0}% (curva recalculada imediatamente).",
            self.style.vocal_weight * 100.0
        );
    }

    pub fn effective_sync_badge(&self) -> &'static str {
        let has_tags = self
            .lines
            .get(self.selected_line)
            .map(|l| !l.word_spans.is_empty())
            .unwrap_or(false);
        match self.style.sync_mode {
            crate::model::SyncMode::Auto => {
                if has_tags {
                    "Enhanced <tags>"
                } else if self.analysis.is_some() {
                    "Vocal (áudio)"
                } else {
                    "Linear"
                }
            }
            crate::model::SyncMode::VocalGuided => {
                if self.analysis.is_some() {
                    "Vocal (áudio)"
                } else {
                    "Linear (sem áudio)"
                }
            }
            crate::model::SyncMode::EnhancedLrc => {
                if has_tags {
                    "Enhanced <tags>"
                } else {
                    "Ritmo Silábico"
                }
            }
            crate::model::SyncMode::ManualTap => {
                if has_tags {
                    "Manual-Tap ✓"
                } else {
                    "Manual-Tap (sem cravação)"
                }
            }
            crate::model::SyncMode::Linear => "Linear",
        }
    }

    pub fn open_tap_popup(&mut self) {
        self.commit_edit();
        let Some(line) = self.lines.get(self.selected_line) else {
            return;
        };
        let syllables = split_syllables(&line.top_text);
        let base_sec = line.lrc_start.max(0.0);
        self.style.sync_mode = crate::model::SyncMode::ManualTap;
        self.tap_session = Some(TapSession {
            line_idx: self.selected_line,
            syllables,
            stamps: Vec::new(),
            local_clock: None,
            local_base_sec: base_sec,
        });
        self.status_msg = format!(
            "Popup Manual-Tap aberto para a linha #{} — pressione Espaço no ritmo de cada sílaba.",
            self.selected_line + 1
        );
    }

    pub fn close_tap_popup(&mut self) {
        if self.tap_session.take().is_some() {
            self.audio_player.pause();
            self.recompute_sync();
            self.rebuild_preview();
        }
    }

    pub fn tap_play_with_preroll(&mut self) {
        let Some(ref mut sess) = self.tap_session else {
            return;
        };
        let start_t = self
            .lines
            .get(sess.line_idx)
            .map(|l| (l.lrc_start - 1.5).max(0.0))
            .unwrap_or(0.0);
        self.current_time = start_t;
        self.preview_mode = PreviewMode::Timeline;
        if self.audio_path.is_some() {
            self.audio_player.play_from(start_t);
            sess.local_clock = None;
        } else {
            sess.local_base_sec = start_t;
            sess.local_clock = Some(Instant::now());
        }
        self.preview_dirty = true;
    }

    pub fn tap_current_eff_time(&self) -> f64 {
        let offset_sec = self.style.global_offset_ms as f64 / 1000.0;
        if self.audio_player.is_playing() {
            (self.audio_player.current_time() - offset_sec).max(0.0)
        } else if let Some(ref sess) = self.tap_session {
            if let Some(clk) = sess.local_clock {
                (sess.local_base_sec + clk.elapsed().as_secs_f64() - offset_sec).max(0.0)
            } else {
                (self.current_time - offset_sec).max(0.0)
            }
        } else {
            (self.current_time - offset_sec).max(0.0)
        }
    }

    pub fn tap_stamp_syllable(&mut self) {
        let Some(ref sess) = self.tap_session else {
            return;
        };
        let syl_count = sess.syllables.len();
        if syl_count == 0 || sess.stamps.len() > syl_count {
            return;
        }
        let line_idx = sess.line_idx;

        // If playback hasn't started yet on first tap, start playing/clock immediately!
        if !self.audio_player.is_playing() {
            if self.audio_path.is_some() {
                self.preview_mode = PreviewMode::Timeline;
                self.audio_player.play_from(self.current_time);
            } else if let Some(ref mut s) = self.tap_session {
                if s.local_clock.is_none() {
                    let base = self
                        .lines
                        .get(line_idx)
                        .map(|l| l.lrc_start.max(0.0))
                        .unwrap_or(0.0);
                    s.local_base_sec = base;
                    s.local_clock = Some(Instant::now());
                }
            }
        }

        let mut eff_now = self.tap_current_eff_time();
        if let Some(ref mut s) = self.tap_session {
            if let Some(&prev) = s.stamps.last() {
                if eff_now <= prev + 0.04 {
                    eff_now = prev + 0.05;
                }
            }
            s.stamps.push(eff_now);
        }

        self.apply_tap_stamps_to_line();
    }

    pub fn tap_undo_last(&mut self) {
        if let Some(ref mut s) = self.tap_session {
            if s.stamps.pop().is_some() {
                self.apply_tap_stamps_to_line();
            }
        }
    }

    pub fn tap_restart_line(&mut self) {
        if let Some(ref mut s) = self.tap_session {
            s.stamps.clear();
            s.local_clock = None;
        }
        self.tap_play_with_preroll();
    }

    pub fn tap_switch_line(&mut self, delta: isize) {
        if self.lines.is_empty() {
            return;
        }
        let cur = self
            .tap_session
            .as_ref()
            .map(|s| s.line_idx)
            .unwrap_or(self.selected_line);
        let next = (cur as isize + delta).clamp(0, (self.lines.len() - 1) as isize) as usize;
        if next != cur {
            self.selected_line = next;
            self.open_tap_popup();
            if self.audio_player.is_playing() {
                self.tap_play_with_preroll();
            }
        }
    }

    fn apply_tap_stamps_to_line(&mut self) {
        let Some(ref sess) = self.tap_session else {
            return;
        };
        let line_idx = sess.line_idx;
        if sess.stamps.is_empty() || line_idx >= self.lines.len() {
            return;
        }
        let syls = sess.syllables.clone();
        let stamps = sess.stamps.clone();
        let n_syl = syls.len();
        let n_st = stamps.len();

        let mut spans: Vec<WordSpan> = Vec::with_capacity(n_syl);
        let avg_dur = if n_st >= 2 {
            ((stamps[n_st - 1] - stamps[0]) / (n_st - 1) as f64).clamp(0.12, 0.85)
        } else {
            0.30
        };

        for idx in 0..n_syl {
            let (c0, c1, _) = syls[idx];
            let s_start = if idx < n_st {
                stamps[idx]
            } else {
                stamps[n_st - 1] + (idx - (n_st - 1)) as f64 * avg_dur
            };
            let s_end = if idx + 1 < n_st {
                stamps[idx + 1].max(s_start + 0.04)
            } else {
                s_start + avg_dur
            };
            spans.push(WordSpan {
                start_sec: s_start,
                end_sec: s_end,
                char_start: c0,
                char_end: c1,
            });
        }

        if let Some(line) = self.lines.get_mut(line_idx) {
            if let (Some(first), Some(last)) = (spans.first(), spans.last()) {
                line.lrc_start = first.start_sec;
                line.sing_start = first.start_sec;
                line.sing_end = last.end_sec.max(first.start_sec + 0.2);
            }
            line.word_spans = spans;
            line.manual_sync = true;
        }

        self.style.sync_mode = crate::model::SyncMode::ManualTap;
        self.recompute_sync();
        self.rebuild_preview();
        self.status_msg = if n_st > n_syl {
            format!(
                "✓ Linha #{} cravada completamente ({} sílabas salvas imediatamente)!",
                line_idx + 1,
                n_syl
            )
        } else {
            format!(
                "Manual-Tap Linha #{}: {}/{} sílabas cravadas (salvo imediatamente).",
                line_idx + 1,
                n_st.min(n_syl),
                n_syl
            )
        };
    }

    pub fn recompute_sync(&mut self) {
        self.commit_edit();
        self.lead_ins = apply_sync(
            &mut self.lines,
            self.analysis.as_ref(),
            self.total_duration,
            self.style.sync_mode,
            self.style.vocal_weight,
        );
        self.preview_dirty = true;
    }

    pub fn set_global_offset_ms(&mut self, offset_ms: i32) {
        let clamped = offset_ms.clamp(-5000, 5000);
        self.style.global_offset_ms = clamped;
        self.metadata.offset_ms = clamped;
        self.mark_dirty();
        self.status_msg = format!(
            "Offset global ajustado para {:+} ms (aplicado imediatamente).",
            clamped
        );
    }

    pub fn nudge_selected_sing_start(&mut self, delta_sec: f64) {
        self.commit_edit();
        if let Some(l) = self.lines.get_mut(self.selected_line) {
            let new_start = (l.sing_start + delta_sec).max(0.0);
            l.sing_start = new_start;
            l.lrc_start = new_start;
            if l.sing_end < l.sing_start + 0.15 {
                l.sing_end = l.sing_start + 0.15;
            }
            l.manual_sync = true;
            l.progress_lut.clear();
            let s0 = l.sing_start;
            let s1 = l.sing_end;
            reconcile_display_windows(&mut self.lines, self.total_duration);
            self.preview_dirty = true;
            self.status_msg = format!(
                "Início da linha #{} salvo: {:.2}s → {:.2}s.",
                self.selected_line + 1,
                s0,
                s1
            );
        }
    }

    pub fn nudge_selected_sing_end(&mut self, delta_sec: f64) {
        self.commit_edit();
        if let Some(l) = self.lines.get_mut(self.selected_line) {
            l.sing_end = (l.sing_end + delta_sec).max(l.sing_start + 0.15);
            l.manual_sync = true;
            l.progress_lut.clear();
            let s0 = l.sing_start;
            let s1 = l.sing_end;
            reconcile_display_windows(&mut self.lines, self.total_duration);
            self.preview_dirty = true;
            self.status_msg = format!(
                "Fim da linha #{} salvo: {:.2}s → {:.2}s.",
                self.selected_line + 1,
                s0,
                s1
            );
        }
    }

    pub fn snap_selected_start_to_now(&mut self) {
        self.commit_edit();
        let eff_now = (self.current_time - self.style.global_offset_ms as f64 / 1000.0).max(0.0);
        if let Some(l) = self.lines.get_mut(self.selected_line) {
            let dur = (l.sing_end - l.sing_start).max(1.0);
            l.lrc_start = eff_now;
            l.sing_start = eff_now;
            if l.sing_end <= eff_now + 0.15 {
                l.sing_end = eff_now + dur;
            }
            l.manual_sync = true;
            l.progress_lut.clear();
            let s0 = l.sing_start;
            let s1 = l.sing_end;
            reconcile_display_windows(&mut self.lines, self.total_duration);
            self.preview_dirty = true;
            self.status_msg = format!(
                "Início da linha #{} marcado em {:.2}s (fim {:.2}s).",
                self.selected_line + 1,
                s0,
                s1
            );
        }
    }

    pub fn snap_selected_end_to_now(&mut self) {
        self.commit_edit();
        let eff_now = (self.current_time - self.style.global_offset_ms as f64 / 1000.0).max(0.0);
        if let Some(l) = self.lines.get_mut(self.selected_line) {
            l.sing_end = eff_now.max(l.sing_start + 0.15);
            l.manual_sync = true;
            l.progress_lut.clear();
            let s0 = l.sing_start;
            let s1 = l.sing_end;
            reconcile_display_windows(&mut self.lines, self.total_duration);
            self.preview_dirty = true;
            self.status_msg = format!(
                "Fim da linha #{} marcado em {:.2}s (início {:.2}s).",
                self.selected_line + 1,
                s1,
                s0
            );
        }
    }

    pub fn unlock_selected_line_sync(&mut self) {
        self.commit_edit();
        if let Some(l) = self.lines.get_mut(self.selected_line) {
            l.manual_sync = false;
        }
        self.recompute_sync();
        self.status_msg = format!(
            "Linha #{} voltou para sincronismo automático.",
            self.selected_line + 1
        );
    }

    pub fn reset_all_manual_sync(&mut self) {
        self.commit_edit();
        for l in &mut self.lines {
            l.manual_sync = false;
        }
        self.recompute_sync();
        self.status_msg = "Sync manual limpo — todas as linhas recalculadas automaticamente.".to_string();
    }

    pub fn mark_dirty(&mut self) {
        self.preview_dirty = true;
    }

    pub fn rebuild_preview(&mut self) {
        self.preview_dirty = false;
        let w = self.style.width.max(64);
        let h = self.style.height.max(32);

        let pm = match self.preview_mode {
            PreviewMode::LineScrub => {
                if let Some(line) = self.lines.get(self.selected_line).cloned() {
                    let asset = self.renderer.prerender_line(&line, &self.style);
                    let sweep_p = line.progress_at_normalized(self.line_progress as f64);
                    composite_line_preview(&asset, sweep_p, &self.style)
                } else {
                    crate::renderer::PmImage::zeros(w as usize, h as usize)
                }
            }
            PreviewMode::Timeline => {
                let assets: Vec<_> = self
                    .lines
                    .iter()
                    .map(|l| self.renderer.prerender_line(l, &self.style))
                    .collect();
                let intro = self.renderer.prerender_intro(&self.style);
                composite_frame_at(
                    self.current_time,
                    &self.lines,
                    &assets,
                    intro.as_ref(),
                    &self.lead_ins,
                    &self.style,
                )
                .unwrap_or_else(|| crate::renderer::PmImage::zeros(w as usize, h as usize))
            }
        };

        let bgra = pm.to_gpui_bgra_preview(self.backdrop);
        if let Some(img) = RgbaImage::from_raw(w, h, bgra) {
            let render_img = RenderImage::new(smallvec![Frame::new(img)]);
            self.preview_image = Some(Arc::new(render_img));
        }
    }

    pub fn get_color(&self, slot: ColorSlot) -> RgbaColor {
        match slot {
            ColorSlot::SungTop => self.style.sung_top,
            ColorSlot::SungMid => self.style.sung_mid,
            ColorSlot::SungBottom => self.style.sung_bottom,
            ColorSlot::UnsungTop => self.style.unsung_top,
            ColorSlot::UnsungBottom => self.style.unsung_bottom,
            ColorSlot::TransActive => self.style.trans_active,
            ColorSlot::Outline => self.style.outline_color,
            ColorSlot::Glow => self.style.glow_color,
            ColorSlot::Hairline => self.style.hairline_active,
        }
    }

    pub fn set_color(&mut self, slot: ColorSlot, c: RgbaColor) {
        match slot {
            ColorSlot::SungTop => self.style.sung_top = c,
            ColorSlot::SungMid => self.style.sung_mid = c,
            ColorSlot::SungBottom => self.style.sung_bottom = c,
            ColorSlot::UnsungTop => self.style.unsung_top = c,
            ColorSlot::UnsungBottom => self.style.unsung_bottom = c,
            ColorSlot::TransActive => {
                self.style.trans_active = c;
                self.style.trans_idle = RgbaColor::new(
                    (c.r as f32 * 0.91) as u8,
                    (c.g as f32 * 0.93) as u8,
                    (c.b as f32 * 0.95) as u8,
                    242,
                );
            }
            ColorSlot::Outline => self.style.outline_color = c,
            ColorSlot::Glow => self.style.glow_color = c,
            ColorSlot::Hairline => self.style.hairline_active = c,
        }
        self.preview_dirty = true;
    }

    pub fn apply_preset(&mut self, preset: PalettePreset) {
        preset.apply_to(&mut self.style);
        self.preview_dirty = true;
    }

    pub fn begin_edit(&mut self, field: EditField) {
        if self.active_field == Some(field) {
            return;
        }
        // Always persist any previously active field before switching!
        self.commit_edit();
        self.active_field = Some(field);
        self.edit_buffer = match field {
            EditField::LineTop => self
                .lines
                .get(self.selected_line)
                .map(|l| l.top_text.clone())
                .unwrap_or_default(),
            EditField::LineBottom => self
                .lines
                .get(self.selected_line)
                .map(|l| l.bottom_text.clone())
                .unwrap_or_default(),
            EditField::LineStart => self
                .lines
                .get(self.selected_line)
                .map(|l| format!("{:.2}", l.lrc_start))
                .unwrap_or_default(),
            EditField::LineSingStart => self
                .lines
                .get(self.selected_line)
                .map(|l| format!("{:.2}", l.sing_start))
                .unwrap_or_default(),
            EditField::LineSingEnd => self
                .lines
                .get(self.selected_line)
                .map(|l| format!("{:.2}", l.sing_end))
                .unwrap_or_default(),
            EditField::IntroTitle => self.style.intro_title.clone(),
            EditField::IntroSubtitle => self.style.intro_subtitle.clone(),
            EditField::ColorHex => self.get_color(self.selected_color_slot).to_hex(),
            EditField::SearchQuery => self.search_query.clone(),
            EditField::CanvasWidth => self.style.width.to_string(),
            EditField::CanvasHeight => self.style.height.to_string(),
        };
        self.edit_original = self.edit_buffer.clone();
    }

    pub fn set_canvas_preset(&mut self, preset: CanvasPreset) {
        self.commit_edit();
        preset.apply_to(&mut self.style);
        self.renderer.clear_cache();
        self.preview_dirty = true;
    }

    pub fn set_canvas_size(&mut self, w: u32, h: u32) {
        let nw = snap_even_dim(w, 240, 1920);
        let nh = snap_even_dim(h, 80, 1920);
        if nw == self.style.width && nh == self.style.height {
            return;
        }
        self.style.width = nw;
        self.style.height = nh;
        self.style.canvas_preset = if nw == 850 && nh == 120 {
            CanvasPreset::Horizontal
        } else if nw == 480 && nh == 850 {
            CanvasPreset::Vertical
        } else {
            CanvasPreset::Custom
        };
        self.renderer.clear_cache();
        self.preview_dirty = true;
    }

    pub fn start_resize_drag(&mut self, axis: ResizeAxis, mx: f32, my: f32, preview_scale: f32) {
        self.commit_edit();
        self.drag_resize = Some(DragResizeState {
            axis,
            start_x: mx,
            start_y: my,
            start_w: self.style.width,
            start_h: self.style.height,
            preview_scale: preview_scale.max(0.1),
        });
    }

    pub fn handle_mouse_move(
        &mut self,
        event: &gpui::MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.drag_resize else {
            return;
        };
        let mx: f32 = event.position.x.into();
        let my: f32 = event.position.y.into();
        // Centered preview box: moving right/bottom handle by d expands total size by 2*d
        let dx = (mx - drag.start_x) / drag.preview_scale * 2.0;
        let dy = (my - drag.start_y) / drag.preview_scale * 2.0;

        let new_w = match drag.axis {
            ResizeAxis::Right | ResizeAxis::Corner => {
                (drag.start_w as f32 + dx).round().max(240.0) as u32
            }
            ResizeAxis::Bottom => drag.start_w,
        };
        let new_h = match drag.axis {
            ResizeAxis::Bottom | ResizeAxis::Corner => {
                (drag.start_h as f32 + dy).round().max(80.0) as u32
            }
            ResizeAxis::Right => drag.start_h,
        };

        let old_w = self.style.width;
        let old_h = self.style.height;
        self.set_canvas_size(new_w, new_h);
        if self.style.width != old_w || self.style.height != old_h {
            self.rebuild_preview();
            cx.notify();
        }
    }

    pub fn end_resize_drag(
        &mut self,
        _event: &gpui::MouseUpEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drag_resize.take().is_some() {
            self.preview_dirty = true;
            cx.notify();
        }
    }

    fn apply_edit_value(&mut self, field: EditField, raw: &str) {
        match field {
            EditField::LineTop => {
                if let Some(l) = self.lines.get_mut(self.selected_line) {
                    l.top_text = raw.to_string();
                }
            }
            EditField::LineBottom => {
                if let Some(l) = self.lines.get_mut(self.selected_line) {
                    l.bottom_text = raw.to_string();
                }
            }
            EditField::LineStart => {
                if let Some(v) = parse_time_input(raw) {
                    if let Some(l) = self.lines.get_mut(self.selected_line) {
                        let dur = (l.sing_end - l.sing_start).max(0.2);
                        let delta = v - l.lrc_start;
                        l.lrc_start = v;
                        l.sing_start = (l.sing_start + delta).max(0.0);
                        l.sing_end = (l.sing_start + dur).max(l.sing_start + 0.15);
                        l.manual_sync = true;
                        l.progress_lut.clear();
                    }
                    reconcile_display_windows(&mut self.lines, self.total_duration);
                }
            }
            EditField::LineSingStart => {
                if let Some(v) = parse_time_input(raw) {
                    if let Some(l) = self.lines.get_mut(self.selected_line) {
                        l.sing_start = v;
                        l.lrc_start = v;
                        if l.sing_end < l.sing_start + 0.15 {
                            l.sing_end = l.sing_start + 0.15;
                        }
                        l.manual_sync = true;
                        l.progress_lut.clear();
                    }
                    reconcile_display_windows(&mut self.lines, self.total_duration);
                }
            }
            EditField::LineSingEnd => {
                if let Some(v) = parse_time_input(raw) {
                    if let Some(l) = self.lines.get_mut(self.selected_line) {
                        l.sing_end = v.max(l.sing_start + 0.15);
                        l.manual_sync = true;
                        l.progress_lut.clear();
                    }
                    reconcile_display_windows(&mut self.lines, self.total_duration);
                }
            }
            EditField::IntroTitle => self.style.intro_title = raw.to_string(),
            EditField::IntroSubtitle => self.style.intro_subtitle = raw.to_string(),
            EditField::ColorHex => {
                if let Some(c) = RgbaColor::from_hex(raw) {
                    self.set_color(self.selected_color_slot, c);
                }
            }
            EditField::SearchQuery => {
                self.search_query = raw.to_string();
            }
            EditField::CanvasWidth => {
                if let Ok(v) = raw.trim().parse::<u32>() {
                    if v >= 240 {
                        let h = self.style.height;
                        self.set_canvas_size(v, h);
                    }
                }
            }
            EditField::CanvasHeight => {
                if let Ok(v) = raw.trim().parse::<u32>() {
                    if v >= 80 {
                        let w = self.style.width;
                        self.set_canvas_size(w, v);
                    }
                }
            }
        }
        self.preview_dirty = true;
    }

    pub fn commit_edit(&mut self) {
        let Some(field) = self.active_field.take() else {
            return;
        };
        let val = self.edit_buffer.clone();
        self.apply_edit_value(field, &val);
    }

    pub fn start_lrc_search(&mut self) {
        self.commit_edit();
        let q = self.search_query.trim().to_string();
        if q.is_empty() || self.search_job.is_some() {
            return;
        }
        let provider = self.search_provider;
        let target_dur = self.analysis.as_ref().map(|a| a.duration_sec);
        let slot = Arc::new(Mutex::new(None));
        let slot_c = Arc::clone(&slot);
        self.search_job = Some(slot);
        self.status_msg = format!("Buscando \"{}\" em {}...", q, provider.label());

        std::thread::spawn(move || {
            let res = search_lrc(&q, provider, target_dur);
            if let Ok(mut guard) = slot_c.lock() {
                *guard = Some(res);
            }
        });
    }

    pub fn apply_search_result(&mut self, idx: usize, use_romaji: bool) {
        let Some(item) = self.search_results.get(idx).cloned() else {
            return;
        };
        let raw_lrc = if use_romaji {
            item.romaji_lrc
                .clone()
                .or(item.synced_lrc.clone())
                .or(item.plain_lyrics.clone())
        } else {
            item.synced_lrc.clone().or(item.plain_lyrics.clone())
        };
        let Some(text) = raw_lrc else {
            return;
        };

        let mut parsed = parse_lrc_str(&text);
        // If only plain lyrics without timestamps, distribute evenly across track duration
        if parsed.lines.is_empty() {
            let raw_lines: Vec<String> = text
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            let dur = self
                .analysis
                .as_ref()
                .map(|a| a.duration_sec)
                .or(item.duration_sec)
                .unwrap_or(180.0);
            let step = (dur / (raw_lines.len().max(1) as f64 + 1.0)).max(2.0);
            for (i, line_txt) in raw_lines.into_iter().enumerate() {
                let ts = (i as f64 + 0.5) * step;
                parsed.lines.push(LyricLine {
                    id: i,
                    lrc_start: ts,
                    sing_start: ts,
                    sing_end: ts + step * 0.85,
                    display_start: (ts - 0.3).max(0.0),
                    display_end: ts + step * 0.95,
                    top_text: line_txt,
                    bottom_text: String::new(),
                    word_spans: Vec::new(),
                    manual_sync: false,
                    progress_lut: Vec::new(),
                });
            }
        }

        self.lines = parsed.lines;
        self.metadata.title = if !item.title.is_empty() {
            item.title.clone()
        } else {
            parsed.metadata.title
        };
        self.metadata.artist = if !item.artist.is_empty() {
            item.artist.clone()
        } else {
            parsed.metadata.artist
        };
        self.metadata.album = item.album.clone();
        self.style.intro_title = self.metadata.title.clone();
        self.style.intro_subtitle = self.metadata.artist.clone();
        if self.analysis.is_none() {
            if let Some(d) = item.duration_sec {
                self.total_duration = d;
            }
        }
        self.selected_line = 0;
        self.recompute_sync();
        self.renderer.clear_cache();
        self.preview_dirty = true;
        self.status_msg = format!(
            "Aplicado de {} ({} linhas): {} — {}",
            item.provider,
            self.lines.len(),
            self.metadata.title,
            self.metadata.artist
        );
    }

    pub fn start_model_download(&mut self) {
        if self.download_job.is_some() {
            return;
        }
        let preset = self.ai_model;
        let progress = DownloadProgress::new(preset.approx_bytes());
        let result = Arc::new(Mutex::new(None));
        let p_c = Arc::clone(&progress);
        let r_c = Arc::clone(&result);

        self.download_job = Some(DownloadJob {
            label: format!("Baixando {}", preset.short_label()),
            progress,
            result,
        });
        self.status_msg = format!("Baixando {}...", preset.detail_label());

        std::thread::spawn(move || {
            let res = download_model(preset, Some(p_c))
                .map(|p| format!("Modelo {} instalado em {}", preset.short_label(), p.display()))
                .map_err(|e| e.to_string());
            if let Ok(mut g) = r_c.lock() {
                *g = Some(res);
            }
        });
    }

    pub fn start_runtime_download(&mut self) {
        if self.download_job.is_some() {
            return;
        }
        let progress = DownloadProgress::new(30_000_000);
        let result = Arc::new(Mutex::new(None));
        let p_c = Arc::clone(&progress);
        let r_c = Arc::clone(&result);

        self.download_job = Some(DownloadJob {
            label: "Baixando llama-server Vulkan".to_string(),
            progress,
            result,
        });
        self.status_msg = "Baixando runtime llama.cpp Vulkan (~29 MB)...".to_string();

        std::thread::spawn(move || {
            let res = download_vulkan_runtime(Some(p_c))
                .map(|p| format!("Runtime Vulkan instalado: {}", p.display()))
                .map_err(|e| e.to_string());
            if let Ok(mut g) = r_c.lock() {
                *g = Some(res);
            }
        });
    }

    pub fn remove_selected_model(&mut self) {
        let preset = self.ai_model;
        match delete_model(preset) {
            Ok(_) => self.status_msg = format!("Modelo {} removido do disco.", preset.short_label()),
            Err(e) => self.status_msg = format!("Erro ao remover modelo: {}", e),
        }
    }

    pub fn start_ai_processing(&mut self) {
        self.commit_edit();
        if self.ai_job.is_some() || self.lines.is_empty() {
            return;
        }
        if !is_model_installed(self.ai_model) {
            self.status_msg = format!(
                "Baixe o modelo {} antes de processar.",
                self.ai_model.short_label()
            );
            return;
        }
        let pairs: Vec<(String, String)> = self
            .lines
            .iter()
            .map(|l| (l.top_text.clone(), l.bottom_text.clone()))
            .collect();
        let preset = self.ai_model;
        let task = self.ai_task;
        let lang = self.ai_lang;
        let cancelled = Arc::new(AtomicBool::new(false));
        let result = Arc::new(Mutex::new(None));
        let c_c = Arc::clone(&cancelled);
        let r_c = Arc::clone(&result);

        self.ai_job = Some(AiJob { cancelled, result });
        self.status_msg = format!(
            "Executando {} (one-shot, thinking off) em {} linhas...",
            preset.short_label(),
            pairs.len()
        );

        std::thread::spawn(move || {
            let res = process_lyrics_one_shot(&pairs, preset, task, lang, Some(c_c))
                .map_err(|e| e.to_string());
            if let Ok(mut g) = r_c.lock() {
                *g = Some(res);
            }
        });
    }

    pub fn runtime_installed(&self) -> bool {
        find_llama_server().is_some()
    }

    pub fn selected_model_installed(&self) -> bool {
        is_model_installed(self.ai_model)
    }

    pub fn cancel_ai_job(&mut self) {
        if let Some(ref job) = self.ai_job {
            job.cancelled.store(true, Ordering::Relaxed);
        }
    }

    pub fn toggle_playback(&mut self) {
        self.commit_edit();
        if self.audio_player.is_playing() {
            self.audio_player.pause();
        } else {
            self.preview_mode = PreviewMode::Timeline;
            if self.current_time >= self.total_duration - 0.2 {
                self.current_time = 0.0;
            }
            self.audio_player.play_from(self.current_time);
        }
        self.preview_dirty = true;
    }

    pub fn select_line(&mut self, idx: usize) {
        if idx < self.lines.len() {
            self.commit_edit();
            self.selected_line = idx;
            self.current_time = self.lines[idx].sing_start;
            if self.audio_player.is_playing() {
                self.audio_player.seek(self.current_time);
            } else {
                self.preview_mode = PreviewMode::LineScrub;
            }
            self.preview_dirty = true;
        }
    }

    pub fn start_export(&mut self, out_path: PathBuf) {
        self.commit_edit();
        if self.export_job.is_some() {
            return;
        }
        let fps = self.style.fps.clamp(15, 120);
        let total = (self.total_duration * fps as f64).ceil().max(1.0) as usize;
        let progress = ExportProgress::new(total);
        let result = Arc::new(Mutex::new(None));

        let p_clone = Arc::clone(&progress);
        let r_clone = Arc::clone(&result);
        let audio = self.audio_path.clone();
        let dur = self.total_duration;
        let lines = self.lines.clone();
        let lead_ins = self.lead_ins.clone();
        let cfg = self.style.clone();
        let out_display = out_path.display().to_string();

        self.status_msg = format!("Exportando {}...", out_display);
        self.export_job = Some(ExportJob { progress, result });

        std::thread::spawn(move || {
            let res = export_video(
                &out_path,
                audio.as_deref(),
                dur,
                &lines,
                &lead_ins,
                &cfg,
                Some(p_clone),
            )
            .map(|_| format!("Exportação concluída: {}", out_display))
            .map_err(|e| e.to_string());
            if let Ok(mut guard) = r_clone.lock() {
                *guard = Some(res);
            }
        });
    }

    pub fn open_lrc_dialog(&mut self, cx: &mut Context<Self>) {
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        cx.spawn(async move |this, cx| {
            let picked = rfd::AsyncFileDialog::new()
                .set_title("Abrir arquivo LRC")
                .add_filter("LRC Lyrics", &["lrc", "txt"])
                .pick_file()
                .await
                .map(|h| h.path().to_path_buf());
            let _ = this.update(cx, |app, cx| {
                app.dialog_open = false;
                if let Some(p) = picked {
                    app.load_lrc(p);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_trans_lrc_dialog(&mut self, cx: &mut Context<Self>) {
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        cx.spawn(async move |this, cx| {
            let picked = rfd::AsyncFileDialog::new()
                .set_title("Abrir LRC de Tradução")
                .add_filter("Translation LRC", &["lrc", "txt"])
                .pick_file()
                .await
                .map(|h| h.path().to_path_buf());
            let _ = this.update(cx, |app, cx| {
                app.dialog_open = false;
                if let Some(p) = picked {
                    app.load_trans_lrc(p);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_audio_dialog(&mut self, cx: &mut Context<Self>) {
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        cx.spawn(async move |this, cx| {
            let picked = rfd::AsyncFileDialog::new()
                .set_title("Abrir arquivo de Áudio")
                .add_filter("Audio", &["flac", "mp3", "wav", "ogg", "m4a"])
                .pick_file()
                .await
                .map(|h| h.path().to_path_buf());
            let _ = this.update(cx, |app, cx| {
                app.dialog_open = false;
                if let Some(p) = picked {
                    app.load_audio_async(p, cx);
                } else {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn save_lrc_dialog(&mut self, cx: &mut Context<Self>) {
        self.commit_edit();
        self.metadata.offset_ms = self.style.global_offset_ms;
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        cx.spawn(async move |this, cx| {
            let picked = rfd::AsyncFileDialog::new()
                .set_title("Salvar LRC")
                .add_filter("LRC Lyrics", &["lrc"])
                .set_file_name("lyrics_edited.lrc")
                .save_file()
                .await
                .map(|h| h.path().to_path_buf());
            let _ = this.update(cx, |app, cx| {
                app.dialog_open = false;
                if let Some(path) = picked {
                    match save_lrc_file(&path, &app.metadata, &app.lines) {
                        Ok(_) => app.status_msg = format!("LRC salvo em {}", path.display()),
                        Err(e) => app.status_msg = format!("Erro ao salvar LRC: {}", e),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn save_preset_dialog(&mut self, cx: &mut Context<Self>) {
        self.commit_edit();
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        let pdir = crate::llm::presets_dir();
        let _ = std::fs::create_dir_all(&pdir);
        cx.spawn(async move |this, cx| {
            let picked = rfd::AsyncFileDialog::new()
                .set_title("Salvar Preset JSON")
                .set_directory(&pdir)
                .add_filter("JSON Preset", &["json"])
                .set_file_name("karaoke_preset.json")
                .save_file()
                .await
                .map(|h| h.path().to_path_buf());
            let _ = this.update(cx, |app, cx| {
                app.dialog_open = false;
                if let Some(path) = picked {
                    match serde_json::to_string_pretty(&app.style)
                        .map_err(anyhow::Error::from)
                        .and_then(|s| std::fs::write(&path, s).map_err(anyhow::Error::from))
                    {
                        Ok(_) => app.status_msg = format!("Preset salvo em {}", path.display()),
                        Err(e) => app.status_msg = format!("Erro ao salvar preset: {}", e),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn load_preset_dialog(&mut self, cx: &mut Context<Self>) {
        self.commit_edit();
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        let pdir = crate::llm::presets_dir();
        let _ = std::fs::create_dir_all(&pdir);
        cx.spawn(async move |this, cx| {
            let picked = rfd::AsyncFileDialog::new()
                .set_title("Carregar Preset JSON")
                .set_directory(&pdir)
                .add_filter("JSON Preset", &["json"])
                .pick_file()
                .await
                .map(|h| h.path().to_path_buf());
            let _ = this.update(cx, |app, cx| {
                app.dialog_open = false;
                if let Some(path) = picked {
                    match std::fs::read_to_string(&path)
                        .map_err(anyhow::Error::from)
                        .and_then(|s| {
                            serde_json::from_str::<StyleConfig>(&s).map_err(anyhow::Error::from)
                        }) {
                        Ok(cfg) => {
                            app.style = cfg;
                            app.renderer.clear_cache();
                            app.recompute_sync();
                            app.preview_dirty = true;
                            app.status_msg = format!("Preset carregado: {}", path.display());
                        }
                        Err(e) => app.status_msg = format!("Erro ao carregar preset: {}", e),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn export_video_dialog(&mut self, cx: &mut Context<Self>) {
        self.commit_edit();
        if !self.ffmpeg_ok {
            self.status_msg = "Instale o ffmpeg no sistema para exportar o vídeo.".to_string();
            cx.notify();
            return;
        }
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        let ext = self.style.export_format.extension().to_string();
        let filter_label = self.style.export_format.label().to_string();
        let default_name = if !self.metadata.title.is_empty() {
            format!("{} - Karaoke.{}", self.metadata.title, ext)
        } else {
            format!("karaoke_overlay.{}", ext)
        };
        cx.spawn(async move |this, cx| {
            let picked = rfd::AsyncFileDialog::new()
                .set_title("Exportar Vídeo Karaoke")
                .add_filter(&filter_label, &[ext.as_str()])
                .set_file_name(&default_name)
                .save_file()
                .await
                .map(|h| h.path().to_path_buf());
            let _ = this.update(cx, |app, cx| {
                app.dialog_open = false;
                if let Some(out_path) = picked {
                    app.start_export(out_path);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn handle_key_down(&mut self, event: &gpui::KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(field) = self.active_field {
            let key = event.keystroke.key.as_str();
            if key == "enter" {
                let was_search = field == EditField::SearchQuery;
                self.commit_edit();
                if was_search {
                    self.start_lrc_search();
                }
                cx.notify();
                return;
            } else if key == "escape" {
                let orig = self.edit_original.clone();
                self.active_field = None;
                self.apply_edit_value(field, &orig);
                cx.notify();
                return;
            } else if key == "backspace" {
                self.edit_buffer.pop();
                let cur = self.edit_buffer.clone();
                self.apply_edit_value(field, &cur);
                cx.notify();
                return;
            } else if key == "v" && event.keystroke.modifiers.control {
                if let Some(item) = cx.read_from_clipboard() {
                    if let Some(text) = item.text() {
                        self.edit_buffer.push_str(text.trim());
                        let cur = self.edit_buffer.clone();
                        self.apply_edit_value(field, &cur);
                        cx.notify();
                    }
                }
                return;
            } else if let Some(ref ch) = event.keystroke.key_char {
                if !event.keystroke.modifiers.control && !event.keystroke.modifiers.alt {
                    self.edit_buffer.push_str(ch);
                    let cur = self.edit_buffer.clone();
                    self.apply_edit_value(field, &cur);
                    cx.notify();
                    return;
                }
            }
            return;
        }

        // Manual-Tap Spacebar modal captures keys when open
        if self.tap_session.is_some() {
            match event.keystroke.key.as_str() {
                "space" => {
                    self.tap_stamp_syllable();
                    cx.notify();
                }
                "enter" => {
                    self.tap_play_with_preroll();
                    cx.notify();
                }
                "backspace" => {
                    self.tap_undo_last();
                    cx.notify();
                }
                "r" => {
                    self.tap_restart_line();
                    cx.notify();
                }
                "right" | "n" => {
                    self.tap_switch_line(1);
                    cx.notify();
                }
                "left" | "p" => {
                    self.tap_switch_line(-1);
                    cx.notify();
                }
                "escape" => {
                    self.close_tap_popup();
                    cx.notify();
                }
                _ => {}
            }
            return;
        }

        // Global shortcuts when no text field is active
        match event.keystroke.key.as_str() {
            "space" => {
                self.toggle_playback();
                cx.notify();
            }
            "up" => {
                if self.selected_line > 0 {
                    self.select_line(self.selected_line - 1);
                    cx.notify();
                }
            }
            "down" => {
                if self.selected_line + 1 < self.lines.len() {
                    self.select_line(self.selected_line + 1);
                    cx.notify();
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_time_input;

    #[test]
    fn test_parse_time_input_formats() {
        assert!((parse_time_input("12.50").unwrap() - 12.50).abs() < 1e-6);
        assert!((parse_time_input("12,75").unwrap() - 12.75).abs() < 1e-6);
        assert!((parse_time_input("01:05.25").unwrap() - 65.25).abs() < 1e-6);
        assert!((parse_time_input("02:10,5").unwrap() - 130.5).abs() < 1e-6);
        assert!(parse_time_input("-1.0").is_none());
        assert!(parse_time_input("abc").is_none());
        assert!(parse_time_input("").is_none());
    }
}
