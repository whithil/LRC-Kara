use crate::model::{LeadInCue, LyricLine, SyncMode};
use anyhow::{Context, Result};
use rodio::Source;
use rustfft::{num_complex::Complex, FftPlanner};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Pre-computed mid-side vocal-band energy profile at 50ms resolution.
#[derive(Debug, Clone)]
pub struct AudioAnalysis {
    pub duration_sec: f64,
    pub step_sec: f64,
    /// Smoothed mid-minus-side vocal-band (400-2800Hz) energy per 50ms frame
    pub vocal_energy: Vec<f64>,
}

/// Decode any audio file supported by rodio/symphonia (FLAC/MP3/WAV/OGG/M4A)
/// and compute a 50ms mid-side vocal-band energy profile in pure Rust.
pub fn analyze_audio_file(path: &Path) -> Result<AudioAnalysis> {
    let file = File::open(path)
        .with_context(|| format!("Failed to open audio file: {}", path.display()))?;
    let decoder = rodio::Decoder::try_from(BufReader::new(file))
        .with_context(|| format!("Failed to decode audio file: {}", path.display()))?;

    let src_sr = decoder.sample_rate().get() as f64;
    let channels = decoder.channels().get() as usize;

    // Downsample on the fly to ~16 kHz mid/side
    let target_sr = 16_000.0;
    let decimate = (src_sr / target_sr).max(1.0);
    let eff_sr = src_sr / decimate;

    let mut mid = Vec::new();
    let mut side = Vec::new();
    let mut sample_iter = decoder.into_iter();
    let mut frame_idx: u64 = 0;
    let mut next_pick = 0.0_f64;

    loop {
        let Some(s0) = sample_iter.next() else {
            break;
        };
        let l = s0;
        let r = if channels >= 2 {
            let r_val = sample_iter.next().unwrap_or(s0);
            for _ in 2..channels {
                let _ = sample_iter.next();
            }
            r_val
        } else {
            s0
        };

        if (frame_idx as f64) >= next_pick {
            mid.push(0.5 * (l + r));
            side.push(0.5 * (l - r));
            next_pick += decimate;
        }
        frame_idx += 1;
    }

    let duration_sec = frame_idx as f64 / src_sr;
    let step_sec = 0.05;
    let win_len = ((0.10 * eff_sr).round() as usize).clamp(256, 4096);
    let hop_len = ((step_sec * eff_sr).round() as usize).max(1);

    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(win_len);
    let hann: Vec<f32> = (0..win_len)
        .map(|i| 0.5 * (1.0 - (2.0 * std::f32::consts::PI * i as f32 / win_len as f32).cos()))
        .collect();

    let bin_lo = ((400.0 * win_len as f64 / eff_sr).floor() as usize).max(1);
    let bin_hi = ((2800.0 * win_len as f64 / eff_sr).ceil() as usize).min(win_len / 2);
    let bin_count = (bin_hi - bin_lo + 1).max(1) as f64;

    let mut raw_diff = Vec::new();
    let mut buf_m = vec![Complex::new(0.0_f32, 0.0); win_len];
    let mut buf_s = vec![Complex::new(0.0_f32, 0.0); win_len];

    let mut pos = 0usize;
    while pos + win_len <= mid.len() {
        for i in 0..win_len {
            buf_m[i] = Complex::new(mid[pos + i] * hann[i], 0.0);
            buf_s[i] = Complex::new(side[pos + i] * hann[i], 0.0);
        }
        fft.process(&mut buf_m);
        fft.process(&mut buf_s);

        let mut sum_m = 0.0_f64;
        let mut sum_s = 0.0_f64;
        for b in bin_lo..=bin_hi {
            sum_m += (buf_m[b].norm_sqr()) as f64;
            sum_s += (buf_s[b].norm_sqr()) as f64;
        }
        let mv = (sum_m / bin_count).sqrt();
        let sv = (sum_s / bin_count).sqrt();
        raw_diff.push((mv - sv).max(0.0));
        pos += hop_len;
    }

    // 5-tap smoothing filter
    let n = raw_diff.len();
    let mut vocal_energy = vec![0.0_f64; n];
    for i in 0..n {
        let a = i.saturating_sub(2);
        let b = (i + 2).min(n.saturating_sub(1));
        let sum: f64 = raw_diff[a..=b].iter().sum();
        vocal_energy[i] = sum / ((b - a + 1) as f64);
    }

    Ok(AudioAnalysis {
        duration_sec,
        step_sec,
        vocal_energy,
    })
}

fn percentile(vals: &[f64], pct: f64) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    let mut sorted = vals.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = ((pct / 100.0) * (sorted.len() - 1) as f64).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn sample_energy(analysis: &AudioAnalysis, t: f64) -> f64 {
    if analysis.vocal_energy.is_empty() || t <= 0.0 {
        return 0.0;
    }
    let idx_f = t / analysis.step_sec;
    let i0 = idx_f as usize;
    if i0 >= analysis.vocal_energy.len() - 1 {
        return *analysis.vocal_energy.last().unwrap_or(&0.0);
    }
    let frac = idx_f - i0 as f64;
    analysis.vocal_energy[i0] * (1.0 - frac) + analysis.vocal_energy[i0 + 1] * frac
}

fn is_vowel(c: char) -> bool {
    matches!(
        c.to_ascii_lowercase(),
        'a' | 'e' | 'i' | 'o' | 'u' | 'á' | 'à' | 'â' | 'ã' | 'é' | 'ê' | 'í' | 'ó' | 'ô' | 'õ' | 'ú'
    )
}

fn is_cjk_or_kana(c: char) -> bool {
    ('\u{3040}'..='\u{30FF}').contains(&c)
        || ('\u{4E00}'..='\u{9FFF}').contains(&c)
        || ('\u{AC00}'..='\u{D7AF}').contains(&c)
}

fn is_small_kana_or_prolong(c: char) -> bool {
    matches!(
        c,
        'ゃ' | 'ゅ' | 'ょ' | 'っ' | 'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ'
            | 'ャ' | 'ュ' | 'ョ' | 'ッ' | 'ァ' | 'ィ' | 'ゥ' | 'ェ' | 'ォ' | 'ー'
    )
}

/// Split a lyric line into natural sung syllables `(char_start, char_end, label)` covering
/// the entire string `0..chars.len()` so Spacebar Manual-Tap maps cleanly to `WordSpan`s.
pub fn split_syllables(text: &str) -> Vec<(usize, usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return Vec::new();
    }

    let mut out: Vec<(usize, usize, String)> = Vec::new();
    let mut i = 0usize;

    // Skip leading whitespace onto first syllable
    let mut pending_start = 0usize;
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }

    while i < chars.len() {
        let start = if out.is_empty() { pending_start } else { i };
        let c = chars[i];

        if is_cjk_or_kana(c) {
            i += 1;
            while i < chars.len() && is_small_kana_or_prolong(chars[i]) {
                i += 1;
            }
        } else {
            // Latin / Romaji / PT-BR / EN syllable up to end of vowel nucleus
            while i < chars.len() {
                let ch = chars[i];
                if ch.is_whitespace() || is_cjk_or_kana(ch) {
                    break;
                }
                if is_vowel(ch) {
                    i += 1;
                    while i < chars.len() && is_vowel(chars[i]) {
                        i += 1;
                    }
                    // Attach a single trailing coda consonant if followed by whitespace/punctuation/end
                    if i < chars.len()
                        && !chars[i].is_whitespace()
                        && !is_vowel(chars[i])
                        && !is_cjk_or_kana(chars[i])
                        && (i + 1 == chars.len()
                            || chars[i + 1].is_whitespace()
                            || matches!(chars[i + 1], ',' | '.' | '!' | '?' | ';' | ':' | '、' | '。'))
                    {
                        i += 1;
                    }
                    break;
                } else {
                    i += 1;
                }
            }
            if i == start {
                i += 1;
            }
        }

        // Attach trailing punctuation and whitespace so spans tile 0..chars.len()
        while i < chars.len()
            && (chars[i].is_whitespace()
                || matches!(chars[i], ',' | '.' | '!' | '?' | ';' | ':' | '、' | '。' | '…' | '-' | '—' | '"' | '\''))
        {
            i += 1;
        }

        let raw_slice: String = chars[start..i].iter().collect();
        let label = raw_slice.trim().to_string();
        let display = if label.is_empty() { raw_slice } else { label };
        out.push((start, i, display));
        pending_start = i;
    }

    out
}

/// Build a 200-sample syllable/word-stepped karaoke LUT with natural micro-pauses
/// on spaces and punctuation, optionally modulated by vocal audio energy.
fn build_syllable_lut(
    text: &str,
    analysis: Option<&AudioAnalysis>,
    s0: f64,
    s1: f64,
    vw: f64,
) -> Vec<f32> {
    let chars: Vec<char> = text.chars().collect();
    let total_chars = chars.len().max(1);
    let lut_n = 200usize;

    // Segment into (char_start, char_end, time_weight, is_pause)
    let mut segs: Vec<(usize, usize, f64, bool)> = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            let start = i;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            segs.push((start, i, 0.35, true));
        } else if matches!(c, ',' | '、' | ';' | ':' | '.' | '。' | '!' | '?' | '…' | '—' | '-') {
            let start = i;
            i += 1;
            let pause_w = if matches!(c, ',' | '、' | ';' | '.' | '。' | '!' | '?') {
                0.75
            } else {
                0.35
            };
            segs.push((start, i, pause_w, true));
        } else if is_cjk_or_kana(c) {
            // Each CJK / Kana character is a distinct sung syllable pulse
            segs.push((i, i + 1, 1.0, false));
            i += 1;
        } else {
            // Group Latin/Romaji into syllable chunks (up to end of vowel cluster)
            let start = i;
            let mut seen_vowel = false;
            while i < chars.len() {
                let ch = chars[i];
                if ch.is_whitespace()
                    || is_cjk_or_kana(ch)
                    || matches!(ch, ',' | '、' | ';' | ':' | '.' | '。' | '!' | '?' | '…' | '—' | '-')
                {
                    break;
                }
                if is_vowel(ch) {
                    seen_vowel = true;
                    i += 1;
                    // Include trailing consecutive vowel (diphthong) or single coda 'n'
                    while i < chars.len() && is_vowel(chars[i]) {
                        i += 1;
                    }
                    break;
                } else {
                    i += 1;
                }
            }
            if i == start {
                i += 1;
            }
            let len = (i - start) as f64;
            let weight = if seen_vowel {
                (0.85 + 0.15 * len).clamp(0.85, 1.6)
            } else {
                0.55
            };
            segs.push((start, i, weight, false));
        }
    }

    if segs.is_empty() {
        return (0..lut_n).map(|k| k as f32 / (lut_n - 1) as f32).collect();
    }

    let total_w: f64 = segs.iter().map(|s| s.2).sum::<f64>().max(1e-6);
    let mut cum_t = Vec::with_capacity(segs.len() + 1);
    cum_t.push(0.0_f64);
    let mut acc = 0.0_f64;
    for seg in &segs {
        acc += seg.2 / total_w;
        cum_t.push(acc);
    }
    if let Some(last) = cum_t.last_mut() {
        *last = 1.0;
    }

    let mut lut = Vec::with_capacity(lut_n);
    for k in 0..lut_n {
        let u = k as f64 / (lut_n - 1) as f64;
        // Find active segment
        let mut p = 1.0_f64;
        for (idx, &(c0, c1, _, is_pause)) in segs.iter().enumerate() {
            let t_a = cum_t[idx];
            let t_b = cum_t[idx + 1];
            if u <= t_b || idx + 1 == segs.len() {
                let local_u = ((u - t_a) / (t_b - t_a).max(1e-6)).clamp(0.0, 1.0);
                let p0 = c0 as f64 / total_chars as f64;
                let p1 = c1 as f64 / total_chars as f64;
                if is_pause {
                    // Hold near start during pause, then gently step across space/punctuation
                    let eased = local_u * local_u * local_u;
                    p = p0 + eased * (p1 - p0);
                } else {
                    // Crisp karaoke syllable burst (fast attack, slight hold at syllable tail)
                    let eased = 1.0 - (1.0 - local_u).powi(2);
                    p = p0 + eased * (p1 - p0);
                }
                break;
            }
        }
        lut.push(p.clamp(0.0, 1.0) as f32);
    }

    // Optionally modulate gently with vocal energy if audio is loaded
    if let Some(an) = analysis {
        if vw > 0.01 && s1 > s0 + 0.1 {
            let vocal_lut = build_vocal_lut(an, s0, s1, 1.0);
            let blend = (0.35 * vw).clamp(0.0, 0.35) as f32;
            for k in 0..lut_n {
                lut[k] = lut[k] * (1.0 - blend) + vocal_lut[k] * blend;
            }
        }
    }

    for k in 1..lut_n {
        if lut[k] < lut[k - 1] {
            lut[k] = lut[k - 1];
        }
    }
    lut[0] = 0.0;
    lut[lut_n - 1] = 1.0;
    lut
}

/// Build an expressive 200-sample vocal-energy-guided progress LUT across `[s0, s1]`.
fn build_vocal_lut(an: &AudioAnalysis, s0: f64, s1: f64, vw: f64) -> Vec<f32> {
    let lut_n = 200usize;
    let mut raw_e = Vec::with_capacity(lut_n);
    for k in 0..lut_n {
        let u = k as f64 / (lut_n - 1) as f64;
        let t = s0 + u * (s1 - s0);
        raw_e.push(sample_energy(an, t).max(0.0));
    }
    let p90 = percentile(&raw_e, 90.0);
    let p20 = percentile(&raw_e, 20.0);
    let dyn_range = p90 - p20;

    let mut cum = Vec::with_capacity(lut_n);
    let mut acc = 0.0_f64;
    for &val in &raw_e {
        let e_norm = if dyn_range > 1e-5 {
            ((val - p20) / dyn_range).clamp(0.0, 1.5)
        } else {
            0.5
        };
        // Expressive contrast: breaths/silences hold (~0.04), sung bursts surge (up to ~1.77)
        let e = e_norm.powf(1.35) + 0.04;
        acc += e;
        cum.push(acc);
    }
    let c0 = cum[0];
    let c_span = (cum[lut_n - 1] - c0).max(1e-6);
    let blended: Vec<f64> = (0..lut_n)
        .map(|k| {
            let u = k as f64 / (lut_n - 1) as f64;
            let ce = (cum[k] - c0) / c_span;
            vw * ce + (1.0 - vw) * u
        })
        .collect();

    // Light Gaussian smooth (sigma = 2.5 samples) to keep syllable bursts crisp
    let sigma = 2.5_f64;
    let rad = 8isize;
    let mut kern = Vec::with_capacity((2 * rad + 1) as usize);
    let mut ksum = 0.0;
    for d in -rad..=rad {
        let w = (-0.5 * (d as f64 / sigma).powi(2)).exp();
        kern.push(w);
        ksum += w;
    }
    for w in &mut kern {
        *w /= ksum;
    }

    let mut smooth = vec![0.0_f64; lut_n];
    for k in 0..lut_n {
        let mut v = 0.0;
        for d in -rad..=rad {
            let idx = (k as isize + d).clamp(0, (lut_n - 1) as isize) as usize;
            v += blended[idx] * kern[(d + rad) as usize];
        }
        smooth[k] = v;
    }
    for k in 1..lut_n {
        if smooth[k] < smooth[k - 1] {
            smooth[k] = smooth[k - 1];
        }
    }
    let s_min = smooth[0];
    let s_span = (smooth[lut_n - 1] - s_min).max(1e-6);
    let mut lut: Vec<f32> = smooth
        .iter()
        .map(|&v| ((v - s_min) / s_span).clamp(0.0, 1.0) as f32)
        .collect();
    lut[0] = 0.0;
    lut[lut_n - 1] = 1.0;
    lut
}

/// Apply layered synchronization (Enhanced/Syllable LRC / Vocal-Guided / Linear) to `lines`
/// and return automatically detected instrumental `LeadInCue`s.
pub fn apply_sync(
    lines: &mut [LyricLine],
    analysis: Option<&AudioAnalysis>,
    total_duration: f64,
    mode: SyncMode,
    vocal_weight: f32,
) -> Vec<LeadInCue> {
    if lines.is_empty() {
        return Vec::new();
    }

    let vw = vocal_weight.clamp(0.0, 1.0) as f64;
    let mut lead_ins = Vec::new();

    // Detect if first line has an intro gap >= 3.2s
    if lines[0].lrc_start >= 3.2 {
        let end_cue = (lines[0].lrc_start - 0.35).max(1.5);
        let start_cue = (end_cue - 1.50).max(0.2);
        lead_ins.push(LeadInCue {
            start_sec: start_cue,
            end_sec: end_cue,
        });
    }

    let len = lines.len();
    for i in 0..len {
        let t0 = lines[i].lrc_start;
        let raw_next = if i + 1 < len {
            lines[i + 1].lrc_start
        } else {
            (t0 + 6.5).min(total_duration.max(t0 + 2.0))
        };
        let gap = raw_next - t0;
        let is_before_long_break = gap >= 11.0;

        // Schedule lead-in cue after a long instrumental break
        if i + 1 < len && gap >= 11.0 {
            let next_t = lines[i + 1].lrc_start;
            lead_ins.push(LeadInCue {
                start_sec: (next_t - 2.0).max(t0 + 6.0),
                end_sec: (next_t - 0.35).max(t0 + 6.5),
            });
        }

        let t_cap = if is_before_long_break {
            (t0 + 6.2).min(raw_next - 3.0)
        } else if i + 1 == len {
            (t0 + 6.2).min(total_duration - 0.3).max(t0 + 2.0)
        } else {
            raw_next
        };

        let effective_mode = match mode {
            SyncMode::Auto => {
                if !lines[i].word_spans.is_empty() {
                    SyncMode::EnhancedLrc
                } else if analysis.is_some() {
                    SyncMode::VocalGuided
                } else {
                    SyncMode::Linear
                }
            }
            SyncMode::VocalGuided if analysis.is_none() => SyncMode::Linear,
            SyncMode::EnhancedLrc | SyncMode::ManualTap => SyncMode::EnhancedLrc,
            other => other,
        };

        let is_manual = lines[i].manual_sync;

        match effective_mode {
            SyncMode::EnhancedLrc | SyncMode::ManualTap => {
                let (s0, s1) = if is_manual {
                    (lines[i].sing_start, lines[i].sing_end.max(lines[i].sing_start + 0.15))
                } else if !lines[i].word_spans.is_empty() {
                    let s0 = lines[i]
                        .word_spans
                        .first()
                        .map(|w| w.start_sec)
                        .unwrap_or(t0);
                    let s1 = lines[i]
                        .word_spans
                        .last()
                        .map(|w| w.end_sec)
                        .unwrap_or(t_cap)
                        .min(t_cap)
                        .max(s0 + 0.4);
                    lines[i].sing_start = s0;
                    lines[i].sing_end = s1;
                    (s0, s1)
                } else {
                    let s0 = t0;
                    let s1 = (t_cap - 0.18).max(t0 + 0.8);
                    lines[i].sing_start = s0;
                    lines[i].sing_end = s1;
                    (s0, s1)
                };

                if !lines[i].word_spans.is_empty() {
                    let total_chars = lines[i].top_text.chars().count().max(1) as f64;
                    let lut_n = 200;
                    let mut lut = Vec::with_capacity(lut_n);
                    for k in 0..lut_n {
                        let u = k as f64 / (lut_n - 1) as f64;
                        let t = s0 + u * (s1 - s0);
                        let mut p = u;
                        for w in &lines[i].word_spans {
                            if t >= w.start_sec && t <= w.end_sec {
                                let wu = ((t - w.start_sec) / (w.end_sec - w.start_sec).max(0.01))
                                    .clamp(0.0, 1.0);
                                let c = w.char_start as f64 + wu * (w.char_end - w.char_start) as f64;
                                p = (c / total_chars).clamp(0.0, 1.0);
                                break;
                            } else if t > w.end_sec {
                                p = (w.char_end as f64 / total_chars).clamp(0.0, 1.0);
                            }
                        }
                        lut.push(p as f32);
                    }
                    for k in 1..lut.len() {
                        if lut[k] < lut[k - 1] {
                            lut[k] = lut[k - 1];
                        }
                    }
                    lines[i].progress_lut = lut;
                } else {
                    // Automatic syllable-weighted karaoke cadence (distinct from flat linear!)
                    lines[i].progress_lut =
                        build_syllable_lut(&lines[i].top_text, analysis, s0, s1, vw);
                }
            }
            SyncMode::VocalGuided => {
                let an = analysis.unwrap();
                let (s0, s1) = if is_manual {
                    (lines[i].sing_start, lines[i].sing_end.max(lines[i].sing_start + 0.15))
                } else {
                    let lo = if i == 0 || (i > 0 && t0 - lines[i - 1].lrc_start >= 11.0) {
                        (t0 - 0.35).max(0.0)
                    } else {
                        (t0 - 0.15).max(0.0)
                    };
                    let hi = (t_cap - 0.15).max(lo + 0.8);

                    let idx_lo = ((lo / an.step_sec).floor() as usize).min(an.vocal_energy.len());
                    let idx_hi = ((hi / an.step_sec).ceil() as usize).min(an.vocal_energy.len());
                    let seg = if idx_hi > idx_lo {
                        &an.vocal_energy[idx_lo..idx_hi]
                    } else {
                        &[]
                    };

                    let p90 = percentile(seg, 90.0);
                    let p20 = percentile(seg, 20.0);
                    let dyn_range = p90 - p20;

                    let (mut s0, mut s1) = if dyn_range > 1e-4 {
                        let thr = p20 + dyn_range * 0.28;
                        let first_act = seg.iter().position(|&v| v >= thr);
                        let last_act = seg.iter().rposition(|&v| v >= thr);
                        match (first_act, last_act) {
                            (Some(a), Some(b)) => (
                                (lo + a as f64 * an.step_sec - 0.10).max(lo),
                                (lo + b as f64 * an.step_sec + 0.16).min(hi),
                            ),
                            _ => (t0, hi),
                        }
                    } else {
                        (t0, hi)
                    };
                    if s1 - s0 < 0.8 {
                        s0 = t0;
                        s1 = hi.max(t0 + 0.8);
                    }
                    lines[i].sing_start = s0;
                    lines[i].sing_end = s1;
                    (s0, s1)
                };

                lines[i].progress_lut = build_vocal_lut(an, s0, s1, vw);
            }
            SyncMode::Linear | SyncMode::Auto => {
                if !is_manual {
                    lines[i].sing_start = t0;
                    lines[i].sing_end = (t_cap - 0.18).max(t0 + 0.8);
                }
                lines[i].progress_lut.clear();
            }
        }
    }

    reconcile_display_windows(lines, total_duration);

    lead_ins
}

/// Recompute clean, non-overlapping `display_start` and `display_end` windows
/// around each line's `sing_start` / `sing_end` without modifying manual sing bounds.
pub fn reconcile_display_windows(lines: &mut [LyricLine], total_duration: f64) {
    let len = lines.len();
    if len == 0 {
        return;
    }

    for i in 0..len {
        let d0 = if i == 0 {
            (lines[i].sing_start - 0.45).max(0.0)
        } else {
            lines[i].lrc_start.min(lines[i].sing_start - 0.35).max(0.0)
        };
        lines[i].display_start = d0;
    }

    for i in 0..len {
        let d1 = if i + 1 < len {
            let next_d0 = lines[i + 1].display_start;
            (next_d0 - 0.04).min(lines[i].sing_end + 0.55)
        } else {
            (lines[i].sing_end + 0.90).min(total_duration.max(lines[i].sing_end + 0.5))
        };
        lines[i].display_end = d1.max(lines[i].sing_end + 0.15);
    }

    for i in 1..len {
        if lines[i].display_start < lines[i - 1].display_end + 0.03 {
            let mid = 0.5 * (lines[i].display_start + lines[i - 1].display_end);
            lines[i - 1].display_end = (mid - 0.015).max(lines[i - 1].display_start + 0.2);
            lines[i].display_start = mid + 0.015;
        }
    }
}

/// Interactive audio playback controller backed by rodio 0.23.
pub struct AudioPlayer {
    sink_handle: Option<rodio::MixerDeviceSink>,
    player: Option<rodio::Player>,
    audio_path: Option<PathBuf>,
    playing: bool,
    base_sec: f64,
    started_at: Option<Instant>,
}

impl AudioPlayer {
    pub fn new() -> Self {
        let sink_handle = rodio::DeviceSinkBuilder::open_default_sink().ok();
        Self {
            sink_handle,
            player: None,
            audio_path: None,
            playing: false,
            base_sec: 0.0,
            started_at: None,
        }
    }

    pub fn set_audio_path(&mut self, path: Option<PathBuf>) {
        self.stop();
        self.audio_path = path;
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn current_time(&self) -> f64 {
        if self.playing {
            if let Some(st) = self.started_at {
                return self.base_sec + st.elapsed().as_secs_f64();
            }
        }
        self.base_sec
    }

    pub fn play_from(&mut self, sec: f64) {
        self.stop();
        self.base_sec = sec.max(0.0);
        self.playing = true;
        self.started_at = Some(Instant::now());

        let (Some(ref sink), Some(ref path)) = (&self.sink_handle, &self.audio_path) else {
            return;
        };

        let Ok(file) = File::open(path) else {
            return;
        };
        let Ok(decoder) = rodio::Decoder::try_from(BufReader::new(file)) else {
            return;
        };

        let player = rodio::Player::connect_new(sink.mixer());
        player.append(decoder);
        if sec > 0.05 {
            let _ = player.try_seek(Duration::from_secs_f64(sec));
        }
        player.play();
        self.player = Some(player);
    }

    pub fn pause(&mut self) {
        if self.playing {
            self.base_sec = self.current_time();
            self.playing = false;
            self.started_at = None;
            if let Some(ref p) = self.player {
                p.pause();
            }
        }
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.started_at = None;
        if let Some(p) = self.player.take() {
            p.stop();
        }
    }

    pub fn seek(&mut self, sec: f64) {
        let was_playing = self.playing;
        if was_playing {
            self.play_from(sec);
        } else {
            self.base_sec = sec.max(0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lrc::parse_lrc_str;

    #[test]
    fn test_apply_sync_linear_and_lead_in() {
        let mut parsed = parse_lrc_str(
            "[00:05.00]First line\n[00:10.00]Second line\n[00:25.00]After solo\n",
        );
        let cues = apply_sync(&mut parsed.lines, None, 32.0, SyncMode::Linear, 0.6);
        assert_eq!(cues.len(), 2); // intro + post-solo
        assert!(parsed.lines[0].display_end < parsed.lines[1].display_start);
        assert!(parsed.lines[1].sing_end < 18.0); // capped before long break
    }

    #[test]
    fn test_apply_sync_preserves_manual_sync_lines() {
        let mut parsed = parse_lrc_str(
            "[00:05.00]First line\n[00:10.00]Second line\n[00:16.00]Third line\n",
        );
        parsed.lines[1].lrc_start = 9.25;
        parsed.lines[1].sing_start = 9.40;
        parsed.lines[1].sing_end = 13.75;
        parsed.lines[1].manual_sync = true;

        let _ = apply_sync(&mut parsed.lines, None, 30.0, SyncMode::Linear, 0.6);

        assert!((parsed.lines[1].sing_start - 9.40).abs() < 1e-6);
        assert!((parsed.lines[1].sing_end - 13.75).abs() < 1e-6);
        assert!(parsed.lines[1].manual_sync);
        assert!(parsed.lines[0].display_end < parsed.lines[1].display_start);
        assert!(parsed.lines[1].display_end < parsed.lines[2].display_start);
    }

    #[test]
    fn test_vocal_mode_diverges_from_linear_on_dynamic_audio() {
        let mut parsed = parse_lrc_str("[00:02.00]Sesuji nobashi ikite yuku\n[00:08.00]Next\n");
        // 10s @ 50ms = 200 frames; quiet during 2..5s, strong vocals during 5..7.5s
        let mut energy = vec![0.02_f64; 200];
        for f in 100..150 {
            energy[f] = 1.2; // intentionally < 2.0 to verify adaptive threshold!
        }
        let an = AudioAnalysis {
            duration_sec: 10.0,
            step_sec: 0.05,
            vocal_energy: energy,
        };
        let _ = apply_sync(&mut parsed.lines, Some(&an), 10.0, SyncMode::VocalGuided, 0.85);
        assert!(parsed.lines[0].sing_start > 4.0);
        assert_eq!(parsed.lines[0].progress_lut.len(), 200);

        // Now test mid-line silence vs burst on a manual-bounded line
        parsed.lines[0].sing_start = 2.0;
        parsed.lines[0].sing_end = 7.5;
        parsed.lines[0].manual_sync = true;
        let _ = apply_sync(&mut parsed.lines, Some(&an), 10.0, SyncMode::VocalGuided, 0.90);
        let mid_p = parsed.lines[0].progress_at_normalized(0.5);
        assert!(
            (mid_p - 0.5).abs() > 0.15,
            "Expected vocal curve to diverge from linear 0.5, got {}",
            mid_p
        );
    }

    #[test]
    fn test_syllable_enhanced_fallback_creates_stepped_curve() {
        let mut parsed = parse_lrc_str("[00:02.00]Gin-iro no tamashii, mune ni himete\n");
        let _ = apply_sync(&mut parsed.lines, None, 10.0, SyncMode::EnhancedLrc, 0.8);
        let lut = &parsed.lines[0].progress_lut;
        assert_eq!(lut.len(), 200);
        assert_eq!(lut[0], 0.0);
        assert_eq!(lut[199], 1.0);
        // Verify non-linear syllable/pause modulation
        let max_dev = lut
            .iter()
            .enumerate()
            .map(|(k, &v)| (v - k as f32 / 199.0).abs())
            .fold(0.0_f32, f32::max);
        assert!(max_dev > 0.02, "Expected distinct syllable curve, max_dev={}", max_dev);
    }

    #[test]
    fn test_manual_sync_keeps_bounds_while_updating_curve() {
        let mut parsed = parse_lrc_str("[00:02.00]Sesuji nobashi, ikite yuku\n");
        parsed.lines[0].sing_start = 2.5;
        parsed.lines[0].sing_end = 6.2;
        parsed.lines[0].manual_sync = true;

        let _ = apply_sync(&mut parsed.lines, None, 12.0, SyncMode::EnhancedLrc, 0.8);
        assert!((parsed.lines[0].sing_start - 2.5).abs() < 1e-6);
        assert!((parsed.lines[0].sing_end - 6.2).abs() < 1e-6);
        assert_eq!(parsed.lines[0].progress_lut.len(), 200);

        let _ = apply_sync(&mut parsed.lines, None, 12.0, SyncMode::Linear, 0.8);
        assert!((parsed.lines[0].sing_start - 2.5).abs() < 1e-6);
        assert!((parsed.lines[0].sing_end - 6.2).abs() < 1e-6);
        assert!(parsed.lines[0].progress_lut.is_empty());
    }

    #[test]
    fn test_split_syllables_romaji_and_kana() {
        let s = "Sesuji nobashi";
        let syls = split_syllables(s);
        assert!(syls.len() >= 6, "Expected >= 6 syllables, got {:?}", syls);
        assert_eq!(syls.first().unwrap().0, 0);
        assert_eq!(syls.last().unwrap().1, s.chars().count());

        let jp = "銀色の魂";
        let jp_syls = split_syllables(jp);
        assert_eq!(jp_syls.len(), 4);
    }
}
