#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod audio;
mod exporter;
mod llm;
mod lrc;
mod model;
mod providers;
mod renderer;
mod ui;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use llm::{AiTask, ModelPreset, TargetLang};
use model::{snap_even_dim, CanvasPreset, ExportFormat, PalettePreset, StyleConfig, SyncMode};
use providers::LrcProviderChoice;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "lrc-kara",
    version,
    about = "GPUI desktop studio & headless CLI for transparent karaoke overlay videos from LRC files"
)]
struct Cli {
    /// Preload an LRC file when launching the GUI
    #[arg(long)]
    lrc: Option<PathBuf>,

    /// Preload a separate translation LRC file when launching the GUI
    #[arg(long)]
    trans: Option<PathBuf>,

    /// Preload an audio file (FLAC/MP3/WAV/OGG/M4A) when launching the GUI
    #[arg(long)]
    audio: Option<PathBuf>,

    /// Preload a JSON style preset when launching the GUI
    #[arg(long)]
    preset: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Render a transparent karaoke video (or preview PNG) headlessly from CLI
    Render {
        /// Primary LRC file (supports single-line, dual-line, `||`/`|`, and Enhanced LRC)
        #[arg(long)]
        lrc: PathBuf,

        /// Optional separate translation LRC file
        #[arg(long)]
        trans: Option<PathBuf>,

        /// Optional audio file (FLAC/MP3/WAV/OGG/M4A) for vocal-guided sync and audio embedding
        #[arg(long)]
        audio: Option<PathBuf>,

        /// Output video path (.webm or .mov)
        #[arg(short, long)]
        out: Option<PathBuf>,

        /// Optional single-frame preview PNG output at `--preview-time` seconds (skips full video encode)
        #[arg(long)]
        preview_png: Option<PathBuf>,

        /// Timestamp in seconds for `--preview-png`
        #[arg(long, default_value_t = 6.2)]
        preview_time: f64,

        /// Style preset JSON file path
        #[arg(long)]
        preset_json: Option<PathBuf>,

        /// Built-in palette preset name
        #[arg(long, value_enum)]
        palette: Option<CliPalette>,

        /// Canvas orientation preset (horizontal=850x120, vertical=480x850, custom)
        #[arg(long, value_enum)]
        orientation: Option<CliOrientation>,

        /// Video width in pixels (snapped to even)
        #[arg(long)]
        width: Option<u32>,

        /// Video height in pixels (snapped to even)
        #[arg(long)]
        height: Option<u32>,

        /// Frame rate (FPS)
        #[arg(long)]
        fps: Option<u32>,

        /// Quality CRF (lower = higher quality)
        #[arg(long)]
        crf: Option<u32>,

        /// Omit audio track from output video
        #[arg(long)]
        no_audio: bool,

        /// Output container/codec format
        #[arg(long, value_enum)]
        format: Option<CliFormat>,

        /// Synchronization mode
        #[arg(long, value_enum)]
        sync: Option<CliSync>,
    },

    /// Search synchronized LRC lyrics online across providers
    Search {
        /// Search query (song title, artist, Japanese title, etc.)
        query: String,

        /// Provider to query
        #[arg(long, value_enum, default_value_t = CliProvider::All)]
        provider: CliProvider,
    },

    /// Process an LRC file using on-demand local GGUF AI (one-shot, frees VRAM immediately)
    AiProcess {
        /// Input LRC file
        #[arg(long)]
        lrc: PathBuf,

        /// Output LRC file path
        #[arg(short, long)]
        out: Option<PathBuf>,

        /// Local GGUF model preset
        #[arg(long, value_enum, default_value_t = CliModel::Qwen35_4b)]
        model: CliModel,

        /// Processing task
        #[arg(long, value_enum, default_value_t = CliAiTask::RomajiAndTranslate)]
        task: CliAiTask,

        /// Target translation language
        #[arg(long, value_enum, default_value_t = CliLang::PtBr)]
        lang: CliLang,
    },
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum CliProvider {
    All,
    Lrclib,
    Netease,
    Kugou,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum CliModel {
    Qwen35_4b,
    Qwen35_2b,
    Gemma4E2b,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum CliAiTask {
    RomajiAndTranslate,
    Translate,
    Romaji,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum CliLang {
    PtBr,
    En,
    Es,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum CliOrientation {
    Horizontal,
    Vertical,
    Custom,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum CliPalette {
    GinIro,
    GoldAmber,
    CrimsonRose,
    EmeraldMint,
    VioletNeon,
    WarmSepia,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum CliFormat {
    Webm,
    Mov,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum CliSync {
    Auto,
    Vocal,
    Linear,
    Enhanced,
    ManualTap,
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let log_dir = llm::data_dir();
        let _ = std::fs::create_dir_all(&log_dir);
        let log_path = log_dir.join("crash.log");

        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "<non-string panic payload>".to_string()
        };
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "<unknown location>".to_string());
        let bt = std::backtrace::Backtrace::force_capture();
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let entry = format!(
            "=== lrc-kara v{} panic (unix={}) ===\nLocation: {}\nMessage: {}\nBacktrace:\n{}\n\n",
            env!("CARGO_PKG_VERSION"),
            secs,
            location,
            payload,
            bt
        );
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
        {
            use std::io::Write;
            let _ = f.write_all(entry.as_bytes());
        }
        default_hook(info);
    }));
}

fn main() -> Result<()> {
    install_panic_hook();
    let cli = Cli::parse();

    match cli.command {
        None => {
            ui::run_gui(cli.lrc, cli.trans, cli.audio, cli.preset);
            Ok(())
        }
        Some(Commands::Render {
            lrc: lrc_path,
            trans,
            audio: audio_path,
            out,
            preview_png,
            preview_time,
            preset_json,
            palette,
            orientation,
            width,
            height,
            fps,
            crf,
            no_audio,
            format,
            sync,
        }) => {
            let mut cfg = if let Some(p) = preset_json {
                let s = std::fs::read_to_string(&p)
                    .with_context(|| format!("Failed to read preset {}", p.display()))?;
                serde_json::from_str::<StyleConfig>(&s)?
            } else {
                StyleConfig::default()
            };

            if let Some(pal) = palette {
                let p = match pal {
                    CliPalette::GinIro => PalettePreset::GinIro,
                    CliPalette::GoldAmber => PalettePreset::GoldAmber,
                    CliPalette::CrimsonRose => PalettePreset::CrimsonRose,
                    CliPalette::EmeraldMint => PalettePreset::EmeraldMint,
                    CliPalette::VioletNeon => PalettePreset::VioletNeon,
                    CliPalette::WarmSepia => PalettePreset::WarmSepia,
                };
                p.apply_to(&mut cfg);
            }
            if let Some(ori) = orientation {
                match ori {
                    CliOrientation::Horizontal => CanvasPreset::Horizontal.apply_to(&mut cfg),
                    CliOrientation::Vertical => CanvasPreset::Vertical.apply_to(&mut cfg),
                    CliOrientation::Custom => cfg.canvas_preset = CanvasPreset::Custom,
                }
            }
            if let Some(w) = width {
                cfg.width = snap_even_dim(w, 240, 1920);
                cfg.canvas_preset = CanvasPreset::Custom;
            }
            if let Some(h) = height {
                cfg.height = snap_even_dim(h, 80, 1920);
                cfg.canvas_preset = CanvasPreset::Custom;
            }
            if let Some(f) = fps {
                cfg.fps = f;
            }
            if let Some(c) = crf {
                cfg.crf = c;
            }
            if no_audio {
                cfg.include_audio = false;
            }
            if let Some(fmt) = format {
                cfg.export_format = match fmt {
                    CliFormat::Webm => ExportFormat::WebmVp9,
                    CliFormat::Mov => ExportFormat::MovProRes4444,
                };
            }
            if let Some(sm) = sync {
                cfg.sync_mode = match sm {
                    CliSync::Auto => SyncMode::Auto,
                    CliSync::Vocal => SyncMode::VocalGuided,
                    CliSync::Linear => SyncMode::Linear,
                    CliSync::Enhanced => SyncMode::EnhancedLrc,
                    CliSync::ManualTap => SyncMode::ManualTap,
                };
            }

            let mut parsed = lrc::load_lrc_file(&lrc_path)?;
            if let Some(tp) = trans {
                let tr = lrc::load_lrc_file(&tp)?;
                lrc::merge_translation_lrc(&mut parsed, &tr);
            }
            if cfg.intro_title.is_empty() && !parsed.metadata.title.is_empty() {
                cfg.intro_title = parsed.metadata.title.clone();
            }
            if cfg.intro_subtitle.is_empty() && !parsed.metadata.artist.is_empty() {
                cfg.intro_subtitle = parsed.metadata.artist.clone();
            }
            if parsed.metadata.offset_ms != 0 && cfg.global_offset_ms == 0 {
                cfg.global_offset_ms = parsed.metadata.offset_ms;
            }

            let analysis = if let Some(ref ap) = audio_path {
                eprintln!("Analyzing audio: {}", ap.display());
                Some(audio::analyze_audio_file(ap)?)
            } else {
                None
            };

            let duration = analysis
                .as_ref()
                .map(|a| a.duration_sec)
                .or(parsed.metadata.length_sec)
                .or_else(|| parsed.lines.last().map(|l| l.lrc_start + 8.0))
                .unwrap_or(30.0);

            let lead_ins = audio::apply_sync(
                &mut parsed.lines,
                analysis.as_ref(),
                duration,
                cfg.sync_mode,
                cfg.vocal_weight,
            );

            if let Some(png_path) = preview_png {
                let mut r = renderer::KaraokeRenderer::new();
                let assets: Vec<_> = parsed
                    .lines
                    .iter()
                    .map(|l| r.prerender_line(l, &cfg))
                    .collect();
                let intro = r.prerender_intro(&cfg);
                let frame = renderer::composite_frame_at(
                    preview_time,
                    &parsed.lines,
                    &assets,
                    intro.as_ref(),
                    &lead_ins,
                    &cfg,
                )
                .unwrap_or_else(|| {
                    renderer::PmImage::zeros(cfg.width as usize, cfg.height as usize)
                });
                let rgba = frame.to_straight_rgba_u8();
                let img = image::RgbaImage::from_raw(cfg.width, cfg.height, rgba)
                    .context("Failed to create PNG buffer")?;
                img.save(&png_path)?;
                eprintln!("Saved transparent preview PNG -> {}", png_path.display());
                return Ok(());
            }

            let out_path = out.unwrap_or_else(|| {
                let stem = lrc_path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy();
                PathBuf::from(format!(
                    "{} - Karaoke.{}",
                    stem,
                    cfg.export_format.extension()
                ))
            });

            eprintln!(
                "Exporting {}x{} @ {}fps ({:.2}s) -> {}",
                cfg.width,
                cfg.height,
                cfg.fps,
                duration,
                out_path.display()
            );
            exporter::export_video(
                &out_path,
                audio_path.as_deref(),
                duration,
                &parsed.lines,
                &lead_ins,
                &cfg,
                None,
            )?;
            eprintln!("Done: {}", out_path.display());
            Ok(())
        }
        Some(Commands::Search { query, provider }) => {
            let prov = match provider {
                CliProvider::All => LrcProviderChoice::All,
                CliProvider::Lrclib => LrcProviderChoice::LrcLib,
                CliProvider::Netease => LrcProviderChoice::NetEase,
                CliProvider::Kugou => LrcProviderChoice::KuGou,
            };
            let results = providers::search_lrc(&query, prov, None);
            if results.is_empty() {
                println!("Nenhum resultado encontrado para \"{}\".", query);
            } else {
                for (i, r) in results.iter().enumerate() {
                    let dur = r
                        .duration_sec
                        .map(lrc::format_timestamp)
                        .unwrap_or_else(|| "--:--".into());
                    let roma = if r.romaji_lrc.is_some() { " +romalrc" } else { "" };
                    println!(
                        "{:02}. [{} | {}{}] {} — {} ({})",
                        i + 1,
                        r.provider,
                        r.kind.badge(),
                        roma,
                        r.title,
                        r.artist,
                        dur
                    );
                }
            }
            Ok(())
        }
        Some(Commands::AiProcess {
            lrc: lrc_path,
            out,
            model,
            task,
            lang,
        }) => {
            let preset = match model {
                CliModel::Qwen35_4b => ModelPreset::Qwen35_4B,
                CliModel::Qwen35_2b => ModelPreset::Qwen35_2B,
                CliModel::Gemma4E2b => ModelPreset::Gemma4_E2B,
            };
            let ai_task = match task {
                CliAiTask::RomajiAndTranslate => AiTask::RomajiAndTranslate,
                CliAiTask::Translate => AiTask::TranslateOnly,
                CliAiTask::Romaji => AiTask::RomajiOnly,
            };
            let target_lang = match lang {
                CliLang::PtBr => TargetLang::PtBr,
                CliLang::En => TargetLang::En,
                CliLang::Es => TargetLang::Es,
            };

            if !llm::is_model_installed(preset) {
                eprintln!("Baixando {}...", preset.detail_label());
                llm::download_model(preset, None)?;
            }
            let mut parsed = lrc::load_lrc_file(&lrc_path)?;
            let pairs: Vec<(String, String)> = parsed
                .lines
                .iter()
                .map(|l| (l.top_text.clone(), l.bottom_text.clone()))
                .collect();
            let (updated, secs) =
                llm::process_lyrics_one_shot(&pairs, preset, ai_task, target_lang, None)?;
            for (i, (top, bot)) in updated.into_iter().enumerate() {
                if let Some(l) = parsed.lines.get_mut(i) {
                    l.top_text = top;
                    l.bottom_text = bot;
                }
            }
            let out_path = out.unwrap_or_else(|| {
                let stem = lrc_path.file_stem().unwrap_or_default().to_string_lossy();
                lrc_path.with_file_name(format!("{}_ai.lrc", stem))
            });
            lrc::save_lrc_file(&out_path, &parsed.metadata, &parsed.lines)?;
            eprintln!(
                "Concluído em {:.1}s (VRAM/RAM liberadas) -> {}",
                secs,
                out_path.display()
            );
            Ok(())
        }
    }
}
