use crate::model::{ExportFormat, LeadInCue, LyricLine, StyleConfig};
use crate::renderer::{composite_frame_at, KaraokeRenderer, PreRenderedIntro, PreRenderedLine};
use anyhow::{anyhow, Context, Result};
use rayon::prelude::*;
use std::io::Write;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Check whether `ffmpeg` is available on the host PATH.
pub fn is_ffmpeg_available() -> bool {
    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

pub struct ExportProgress {
    pub frames_done: AtomicUsize,
    pub total_frames: AtomicUsize,
    pub cancelled: AtomicBool,
}

impl ExportProgress {
    pub fn new(total_frames: usize) -> Arc<Self> {
        Arc::new(Self {
            frames_done: AtomicUsize::new(0),
            total_frames: AtomicUsize::new(total_frames),
            cancelled: AtomicBool::new(false),
        })
    }

    pub fn fraction(&self) -> f32 {
        let tot = self.total_frames.load(Ordering::Relaxed);
        if tot == 0 {
            return 0.0;
        }
        (self.frames_done.load(Ordering::Relaxed) as f32 / tot as f32).clamp(0.0, 1.0)
    }
}

/// Export full transparent karaoke video via system `ffmpeg` using multithreaded Rayon frame rendering.
pub fn export_video(
    out_path: &Path,
    audio_path: Option<&Path>,
    duration_sec: f64,
    lines: &[LyricLine],
    lead_ins: &[LeadInCue],
    cfg: &StyleConfig,
    progress: Option<Arc<ExportProgress>>,
) -> Result<()> {
    if !is_ffmpeg_available() {
        return Err(anyhow!(
            "ffmpeg não encontrado no PATH do sistema. Instale o ffmpeg para exportar vídeos."
        ));
    }

    let fps = cfg.fps.clamp(15, 120);
    let total_frames = (duration_sec * fps as f64).ceil().max(1.0) as usize;
    if let Some(ref p) = progress {
        p.total_frames.store(total_frames, Ordering::Relaxed);
        p.frames_done.store(0, Ordering::Relaxed);
    }

    // Pre-render all lyric lines + optional intro card once
    let mut renderer = KaraokeRenderer::new();
    let line_assets: Vec<PreRenderedLine> = lines
        .iter()
        .map(|l| renderer.prerender_line(l, cfg))
        .collect();
    let intro_asset: Option<PreRenderedIntro> = renderer.prerender_intro(cfg);

    let size_arg = format!("{}x{}", cfg.width, cfg.height);
    let fps_arg = fps.to_string();

    let mut cmd = Command::new("ffmpeg");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.args([
        "-y",
        "-v",
        "warning",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "-s",
        &size_arg,
        "-r",
        &fps_arg,
        "-i",
        "pipe:0",
    ]);

    let attach_audio = cfg.include_audio && audio_path.is_some();
    if let Some(ap) = audio_path.filter(|_| attach_audio) {
        cmd.arg("-i").arg(ap);
        // Explicitly map video 0:v:0 and audio 1:a:0 to avoid embedded album art MJPEG streams
        cmd.args(["-map", "0:v:0", "-map", "1:a:0"]);
    } else {
        cmd.args(["-map", "0:v:0"]);
    }

    match cfg.export_format {
        ExportFormat::WebmVp9 => {
            let crf = cfg.crf.clamp(8, 45).to_string();
            cmd.args([
                "-c:v",
                "libvpx-vp9",
                "-pix_fmt",
                "yuva420p",
                "-auto-alt-ref",
                "0",
                "-crf",
                &crf,
                "-b:v",
                "0",
                "-deadline",
                "good",
                "-cpu-used",
                "2",
                "-row-mt",
                "1",
            ]);
            if attach_audio {
                cmd.args(["-c:a", "libopus", "-b:a", "192k", "-shortest"]);
            }
        }
        ExportFormat::MovProRes4444 => {
            let q = ((cfg.crf as f32 / 3.0).round() as u32).clamp(2, 18).to_string();
            cmd.args([
                "-c:v",
                "prores_ks",
                "-profile:v",
                "4",
                "-pix_fmt",
                "yuva444p10le",
                "-qscale:v",
                &q,
            ]);
            if attach_audio {
                cmd.args(["-c:a", "pcm_s16le", "-shortest"]);
            }
        }
    }

    cmd.arg(out_path);
    cmd.stdin(Stdio::piped());

    let mut child = cmd
        .spawn()
        .with_context(|| "Falha ao iniciar o processo ffmpeg")?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| anyhow!("Falha ao abrir stdin do ffmpeg"))?;

    let empty_frame = vec![0u8; (cfg.width * cfg.height * 4) as usize];
    let batch_size = (fps as usize).clamp(30, 120);

    let mut frame_idx = 0usize;
    while frame_idx < total_frames {
        if let Some(ref p) = progress {
            if p.cancelled.load(Ordering::Relaxed) {
                drop(stdin);
                let _ = child.kill();
                let _ = child.wait();
                return Err(anyhow!("Exportação cancelada pelo usuário."));
            }
        }

        let end_idx = (frame_idx + batch_size).min(total_frames);
        let rendered_batch: Vec<Option<Vec<u8>>> = (frame_idx..end_idx)
            .into_par_iter()
            .map(|f| {
                let t = f as f64 / fps as f64;
                composite_frame_at(t, lines, &line_assets, intro_asset.as_ref(), lead_ins, cfg)
                    .map(|pm| pm.to_straight_rgba_u8())
            })
            .collect();

        for maybe_buf in rendered_batch {
            match maybe_buf {
                Some(buf) => stdin.write_all(&buf)?,
                None => stdin.write_all(&empty_frame)?,
            }
        }

        frame_idx = end_idx;
        if let Some(ref p) = progress {
            p.frames_done.store(frame_idx, Ordering::Relaxed);
        }
    }

    drop(stdin);
    let status = child.wait()?;
    if !status.success() {
        return Err(anyhow!("ffmpeg terminou com erro (código {:?})", status.code()));
    }

    Ok(())
}
