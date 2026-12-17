use crate::model::{LrcMetadata, LyricLine, ParsedLrc, WordSpan};
use anyhow::{Context, Result};
use std::path::Path;

/// Parse a timestamp token `mm:ss`, `mm:ss.xx`, or `mm:ss.xxx` into seconds.
pub fn parse_timestamp(s: &str) -> Option<f64> {
    let s = s.trim();
    let (min_s, sec_s) = s.split_once(':')?;
    let mins: f64 = min_s.trim().parse().ok()?;
    let secs: f64 = sec_s.trim().parse().ok()?;
    if mins < 0.0 || secs < 0.0 {
        return None;
    }
    Some(mins * 60.0 + secs)
}

pub fn format_timestamp(sec: f64) -> String {
    let clamped = sec.max(0.0);
    let mins = (clamped / 60.0).floor() as u32;
    let rem = clamped - (mins as f64 * 60.0);
    format!("{:02}:{:05.2}", mins, rem)
}

/// Extract Enhanced LRC `<mm:ss.xx>` word/syllable tags from a lyric line.
/// Returns `(plain_text, word_spans)`.
fn parse_enhanced_tags(raw: &str, line_start: f64) -> (String, Vec<WordSpan>) {
    if !raw.contains('<') || !raw.contains('>') {
        return (raw.trim().to_string(), Vec::new());
    }
    let mut plain = String::new();
    let mut raw_marks: Vec<(f64, usize)> = Vec::new();
    let mut rest = raw;

    while let Some(lt) = rest.find('<') {
        let before = &rest[..lt];
        if !before.is_empty() {
            plain.push_str(before);
        }
        let after_lt = &rest[lt + 1..];
        if let Some(gt) = after_lt.find('>') {
            let tag = &after_lt[..gt];
            if let Some(ts) = parse_timestamp(tag) {
                raw_marks.push((ts, plain.chars().count()));
                rest = &after_lt[gt + 1..];
                continue;
            }
        }
        // Not a valid timestamp tag, keep '<' literally
        plain.push('<');
        rest = after_lt;
    }
    plain.push_str(rest);

    let trimmed = plain.trim().to_string();
    let total_chars = trimmed.chars().count();
    if raw_marks.is_empty() || total_chars == 0 {
        return (trimmed, Vec::new());
    }

    // Adjust char offsets for any leading whitespace trimmed
    let lead_trim = plain.len() - plain.trim_start().len();
    let lead_chars = plain[..lead_trim].chars().count();

    let mut spans = Vec::new();
    for i in 0..raw_marks.len() {
        let start_sec = raw_marks[i].0.max(line_start);
        let char_start = raw_marks[i].1.saturating_sub(lead_chars).min(total_chars);
        let char_end = if i + 1 < raw_marks.len() {
            raw_marks[i + 1].1.saturating_sub(lead_chars).min(total_chars)
        } else {
            total_chars
        };
        let end_sec = if i + 1 < raw_marks.len() {
            raw_marks[i + 1].0.max(start_sec + 0.02)
        } else {
            start_sec + 0.35
        };
        if char_end > char_start {
            spans.push(WordSpan {
                start_sec,
                end_sec,
                char_start,
                char_end,
            });
        }
    }
    (trimmed, spans)
}

/// Split an inline bilingual separator (` || ` or ` | `) if present.
fn split_inline_bilingual(s: &str) -> (String, String) {
    if let Some((a, b)) = s.split_once(" || ") {
        return (a.trim().to_string(), b.trim().to_string());
    }
    if let Some((a, b)) = s.split_once(" | ") {
        return (a.trim().to_string(), b.trim().to_string());
    }
    (s.trim().to_string(), String::new())
}

/// Parse an LRC string supporting:
/// - Metadata tags: `[ti:]`, `[ar:]`, `[al:]`, `[length:]`, `[offset:]`
/// - Multiple timestamps per line: `[00:10.00][01:20.00]Text`
/// - Dual-line same-timestamp bilingual LRC (top line + bottom translation)
/// - Inline bilingual separator (` || ` or ` | `)
/// - Enhanced LRC `<mm:ss.xx>` inline word/syllable timestamps
/// - Single-line standard LRC
pub fn parse_lrc_str(content: &str) -> ParsedLrc {
    let mut metadata = LrcMetadata::default();
    let mut raw_entries: Vec<(f64, usize, String)> = Vec::new();

    for (line_idx, raw_line) in content.lines().enumerate() {
        let line = raw_line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }

        // Collect all leading [..] tags
        let mut cursor = line;
        let mut timestamps: Vec<f64> = Vec::new();
        let mut is_meta = false;

        while cursor.starts_with('[') {
            if let Some(close) = cursor.find(']') {
                let inner = &cursor[1..close];
                if let Some(ts) = parse_timestamp(inner) {
                    timestamps.push(ts);
                    cursor = &cursor[close + 1..];
                    continue;
                } else if timestamps.is_empty() {
                    if let Some((k, v)) = inner.split_once(':') {
                        let key = k.trim().to_ascii_lowercase();
                        let val = v.trim();
                        match key.as_str() {
                            "ti" => metadata.title = val.to_string(),
                            "ar" => metadata.artist = val.to_string(),
                            "al" => metadata.album = val.to_string(),
                            "length" => metadata.length_sec = parse_timestamp(val),
                            "offset" => {
                                if let Ok(ms) = val.parse::<i32>() {
                                    metadata.offset_ms = ms;
                                }
                            }
                            _ => {}
                        }
                        is_meta = true;
                        cursor = &cursor[close + 1..];
                        break;
                    }
                }
            }
            break;
        }

        if is_meta || timestamps.is_empty() {
            continue;
        }

        let text = cursor.trim().to_string();
        if text.is_empty() {
            continue;
        }

        for ts in timestamps {
            raw_entries.push((ts, line_idx, text.clone()));
        }
    }

    // Stable sort by timestamp, preserving original file order for identical timestamps
    raw_entries.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.cmp(&b.1))
    });

    // Pair consecutive entries with identical/near-identical timestamps (<= 0.05s) as dual-line
    let mut lines: Vec<LyricLine> = Vec::new();
    let mut i = 0;
    while i < raw_entries.len() {
        let (ts, _, ref txt) = raw_entries[i];
        let (top_raw, mut bottom) = split_inline_bilingual(txt);
        let (top, word_spans) = parse_enhanced_tags(&top_raw, ts);

        if bottom.is_empty() && i + 1 < raw_entries.len() {
            let (next_ts, _, ref next_txt) = raw_entries[i + 1];
            if (next_ts - ts).abs() <= 0.05 {
                let (b_clean, _) = parse_enhanced_tags(next_txt, next_ts);
                bottom = b_clean;
                i += 1;
            }
        }

        lines.push(LyricLine {
            id: lines.len(),
            lrc_start: ts,
            sing_start: ts,
            sing_end: ts + 3.5,
            display_start: ts,
            display_end: ts + 4.0,
            top_text: top,
            bottom_text: bottom,
            word_spans,
            manual_sync: false,
            progress_lut: Vec::new(),
        });
        i += 1;
    }

    ParsedLrc { metadata, lines }
}

pub fn load_lrc_file(path: &Path) -> Result<ParsedLrc> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read LRC file: {}", path.display()))?;
    Ok(parse_lrc_str(&content))
}

/// Merge a separate translation LRC into an existing parsed primary LRC.
/// Matches by nearest timestamp within ±0.6s, falling back to index order if counts match.
pub fn merge_translation_lrc(primary: &mut ParsedLrc, trans: &ParsedLrc) {
    if trans.lines.is_empty() {
        return;
    }
    let mut used = vec![false; trans.lines.len()];
    let mut matched = 0usize;

    for line in &mut primary.lines {
        let mut best_idx = None;
        let mut best_diff = 0.65_f64;
        for (j, tl) in trans.lines.iter().enumerate() {
            if used[j] {
                continue;
            }
            let diff = (tl.lrc_start - line.lrc_start).abs();
            if diff < best_diff {
                best_diff = diff;
                best_idx = Some(j);
            }
        }
        if let Some(j) = best_idx {
            used[j] = true;
            line.bottom_text = trans.lines[j].top_text.clone();
            matched += 1;
        }
    }

    // Fallback: if almost nothing matched by timestamp and counts are equal, pair by index
    if matched == 0 && primary.lines.len() == trans.lines.len() {
        for (p, t) in primary.lines.iter_mut().zip(trans.lines.iter()) {
            p.bottom_text = t.top_text.clone();
        }
    }
}

/// Serialize metadata + lines back into clean dual-line LRC format.
pub fn serialize_lrc(metadata: &LrcMetadata, lines: &[LyricLine]) -> String {
    let mut out = String::new();
    if !metadata.title.is_empty() {
        out.push_str(&format!("[ti:{}]\n", metadata.title));
    }
    if !metadata.artist.is_empty() {
        out.push_str(&format!("[ar:{}]\n", metadata.artist));
    }
    if !metadata.album.is_empty() {
        out.push_str(&format!("[al:{}]\n", metadata.album));
    }
    if let Some(len) = metadata.length_sec {
        out.push_str(&format!("[length:{}]\n", format_timestamp(len)));
    }
    if metadata.offset_ms != 0 {
        out.push_str(&format!("[offset:{}]\n", metadata.offset_ms));
    }
    for line in lines {
        let ts = format_timestamp(line.lrc_start);
        if !line.word_spans.is_empty() {
            let chars: Vec<char> = line.top_text.chars().collect();
            let mut enhanced = String::new();
            let mut cursor = 0usize;
            for ws in &line.word_spans {
                let s = ws.char_start.min(chars.len());
                let e = ws.char_end.min(chars.len());
                if s > cursor {
                    enhanced.extend(&chars[cursor..s]);
                }
                if e > s {
                    enhanced.push_str(&format!("<{}>", format_timestamp(ws.start_sec)));
                    enhanced.extend(&chars[s..e]);
                    cursor = e;
                }
            }
            if cursor < chars.len() {
                enhanced.extend(&chars[cursor..]);
            }
            out.push_str(&format!("[{}]{}\n", ts, enhanced));
        } else {
            out.push_str(&format!("[{}]{}\n", ts, line.top_text));
        }
        if !line.bottom_text.trim().is_empty() {
            out.push_str(&format!("[{}]{}\n", ts, line.bottom_text));
        }
    }
    out
}

pub fn save_lrc_file(path: &Path, metadata: &LrcMetadata, lines: &[LyricLine]) -> Result<()> {
    let content = serialize_lrc(metadata, lines);
    std::fs::write(path, content)
        .with_context(|| format!("Failed to write LRC file: {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_dual_line_same_timestamp() {
        let src = "\
[ti:Yorozuya Blues]
[ar:Audio Highs]
[length:03:58]
[00:05.44]Sesuji nobashi ikite yuku
[00:05.44]Viver de cabeça erguida
[00:11.69]Kuchi de iu no wa kantan
[00:11.69]Da boca pra fora é fácil dizer
";
        let parsed = parse_lrc_str(src);
        assert_eq!(parsed.metadata.title, "Yorozuya Blues");
        assert_eq!(parsed.metadata.artist, "Audio Highs");
        assert_eq!(parsed.lines.len(), 2);
        assert_eq!(parsed.lines[0].top_text, "Sesuji nobashi ikite yuku");
        assert_eq!(parsed.lines[0].bottom_text, "Viver de cabeça erguida");
        assert!((parsed.lines[1].lrc_start - 11.69).abs() < 1e-3);
    }

    #[test]
    fn test_parse_inline_separator_and_roundtrip() {
        let src = "[00:10.50] Gin-iro no kami || Com os cabelos prateados\n[00:15.00] Solo line\n";
        let parsed = parse_lrc_str(src);
        assert_eq!(parsed.lines.len(), 2);
        assert_eq!(parsed.lines[0].top_text, "Gin-iro no kami");
        assert_eq!(parsed.lines[0].bottom_text, "Com os cabelos prateados");
        assert_eq!(parsed.lines[1].top_text, "Solo line");
        assert_eq!(parsed.lines[1].bottom_text, "");

        let serialized = serialize_lrc(&parsed.metadata, &parsed.lines);
        let reparsed = parse_lrc_str(&serialized);
        assert_eq!(reparsed.lines.len(), 2);
        assert_eq!(reparsed.lines[0].bottom_text, "Com os cabelos prateados");
    }

    #[test]
    fn test_parse_enhanced_lrc_word_spans() {
        let src = "[00:05.00]<00:05.00>Sesuji <00:06.00>nobashi <00:07.20>ikite yuku\n";
        let parsed = parse_lrc_str(src);
        assert_eq!(parsed.lines.len(), 1);
        assert_eq!(parsed.lines[0].top_text, "Sesuji nobashi ikite yuku");
        assert_eq!(parsed.lines[0].word_spans.len(), 3);
        assert!((parsed.lines[0].word_spans[1].start_sec - 6.0).abs() < 1e-3);
    }

    #[test]
    fn test_merge_separate_translation_lrc() {
        let mut p = parse_lrc_str("[00:05.44]Line one\n[00:11.69]Line two\n");
        let t = parse_lrc_str("[00:05.50]Linha um\n[00:11.60]Linha dois\n");
        merge_translation_lrc(&mut p, &t);
        assert_eq!(p.lines[0].bottom_text, "Linha um");
        assert_eq!(p.lines[1].bottom_text, "Linha dois");
    }

    #[test]
    fn test_serialize_and_parse_enhanced_word_spans_roundtrip() {
        let mut parsed = parse_lrc_str("[00:05.00]Sesuji nobashi\n[00:05.00]Viver erguido\n");
        parsed.lines[0].word_spans = vec![
            WordSpan { start_sec: 5.00, end_sec: 5.40, char_start: 0, char_end: 2 },
            WordSpan { start_sec: 5.40, end_sec: 5.80, char_start: 2, char_end: 4 },
            WordSpan { start_sec: 5.80, end_sec: 6.30, char_start: 4, char_end: 7 },
            WordSpan { start_sec: 6.30, end_sec: 7.20, char_start: 7, char_end: 14 },
        ];
        let saved = serialize_lrc(&parsed.metadata, &parsed.lines);
        assert!(saved.contains("<00:05.40>"));
        let reparsed = parse_lrc_str(&saved);
        assert_eq!(reparsed.lines.len(), 1);
        assert_eq!(reparsed.lines[0].top_text, "Sesuji nobashi");
        assert_eq!(reparsed.lines[0].bottom_text, "Viver erguido");
        assert_eq!(reparsed.lines[0].word_spans.len(), 4);
        assert!((reparsed.lines[0].word_spans[1].start_sec - 5.40).abs() < 0.02);
    }
}
