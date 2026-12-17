use base64::Engine as _;
use lofty::prelude::*;
use serde::Deserialize;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LrcProviderChoice {
    All,
    LrcLib,
    NetEase,
    KuGou,
}

impl LrcProviderChoice {
    pub const ALL: &'static [Self] = &[Self::All, Self::LrcLib, Self::NetEase, Self::KuGou];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Todos",
            Self::LrcLib => "LRCLIB",
            Self::NetEase => "NetEase",
            Self::KuGou => "KuGou",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LrcKind {
    Plain = 0,
    Synced = 1,
    Enhanced = 2,
}

impl LrcKind {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Enhanced => "Enhanced",
            Self::Synced => "Synced",
            Self::Plain => "Plain",
        }
    }
}

#[derive(Debug, Clone)]
pub struct LrcSearchResult {
    pub provider: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    #[allow(dead_code)]
    pub duration_sec: Option<f64>,
    pub kind: LrcKind,
    pub synced_lrc: Option<String>,
    pub plain_lyrics: Option<String>,
    pub romaji_lrc: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct AudioTags {
    pub title: String,
    pub artist: String,
    pub album: String,
    #[allow(dead_code)]
    pub duration_sec: Option<f64>,
}

impl AudioTags {
    /// Produce a clean pre-filled search string stripping common noise tags.
    pub fn clean_search_query(&self) -> String {
        let mut parts = Vec::new();
        let t = clean_noise(&self.title);
        let a = clean_noise(&self.artist);
        if !t.is_empty() {
            parts.push(t);
        }
        if !a.is_empty() {
            parts.push(a);
        }
        parts.join(" ")
    }
}

pub fn clean_noise(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for pat in [
        "[FLAC]",
        "[MP3]",
        "[320k]",
        "[Hi-Res]",
        "(Official Audio)",
        "(Official Video)",
        "(Official Music Video)",
        "(TV Size)",
        "(Full)",
        "(Remastered)",
        "(Audio)",
    ] {
        // Case-insensitive removal
        let lower = s.to_ascii_lowercase();
        let pat_l = pat.to_ascii_lowercase();
        if let Some(pos) = lower.find(&pat_l) {
            s.replace_range(pos..pos + pat.len(), "");
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Read metadata tags from an audio file (FLAC/MP3/OGG/M4A/WAV) via `lofty`.
pub fn read_audio_tags(path: &Path) -> Option<AudioTags> {
    let tagged = lofty::read_from_path(path).ok()?;
    let dur = tagged.properties().duration().as_secs_f64();
    let mut tags = AudioTags {
        duration_sec: if dur > 0.0 { Some(dur) } else { None },
        ..Default::default()
    };
    if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
        if let Some(t) = tag.title() {
            tags.title = t.to_string();
        }
        if let Some(a) = tag.artist() {
            tags.artist = a.to_string();
        }
        if let Some(al) = tag.album() {
            tags.album = al.to_string();
        }
    }
    if tags.title.is_empty() {
        if let Some(stem) = path.file_stem() {
            tags.title = stem.to_string_lossy().to_string();
        }
    }
    Some(tags)
}

fn detect_kind(synced: Option<&str>) -> LrcKind {
    match synced {
        Some(s) if !s.trim().is_empty() => {
            if s.contains('<') && s.contains('>') && s.contains(':') {
                LrcKind::Enhanced
            } else if s.contains('[') && s.contains(':') && s.contains(']') {
                LrcKind::Synced
            } else {
                LrcKind::Plain
            }
        }
        _ => LrcKind::Plain,
    }
}

fn make_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .into()
}

// ---------------------------------------------------------------------------
// Provider 1: LRCLIB (https://lrclib.net/api/search)
// ---------------------------------------------------------------------------
#[derive(Deserialize)]
struct LrcLibItem {
    #[serde(rename = "trackName", default)]
    track_name: String,
    #[serde(rename = "artistName", default)]
    artist_name: String,
    #[serde(rename = "albumName", default)]
    album_name: String,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(rename = "syncedLyrics", default)]
    synced_lyrics: Option<String>,
    #[serde(rename = "plainLyrics", default)]
    plain_lyrics: Option<String>,
}

fn parse_lrclib_json(body: &str) -> Vec<LrcSearchResult> {
    let items: Vec<LrcLibItem> = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    items
        .into_iter()
        .filter(|it| {
            it.synced_lyrics.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false)
                || it.plain_lyrics.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false)
        })
        .take(10)
        .map(|it| {
            let kind = detect_kind(it.synced_lyrics.as_deref());
            LrcSearchResult {
                provider: "LRCLIB".to_string(),
                title: it.track_name,
                artist: it.artist_name,
                album: it.album_name,
                duration_sec: it.duration,
                kind,
                synced_lrc: it.synced_lyrics.filter(|s| !s.trim().is_empty()),
                plain_lyrics: it.plain_lyrics.filter(|s| !s.trim().is_empty()),
                romaji_lrc: None,
            }
        })
        .collect()
}

fn search_lrclib(query: &str) -> Vec<LrcSearchResult> {
    let agent = make_agent();
    let Ok(mut resp) = agent
        .get("https://lrclib.net/api/search")
        .header("User-Agent", "LRC-Kara/0.3.0 (https://github.com/whithil/LRC-Kara)")
        .query("q", query)
        .call()
    else {
        return Vec::new();
    };
    let Ok(body) = resp.body_mut().read_to_string() else {
        return Vec::new();
    };
    parse_lrclib_json(&body)
}

// ---------------------------------------------------------------------------
// Provider 2: NetEase Cloud Music (music.163.com)
// ---------------------------------------------------------------------------
#[derive(Deserialize)]
struct NetEaseSearchResp {
    result: Option<NetEaseSearchResult>,
}

#[derive(Deserialize)]
struct NetEaseSearchResult {
    #[serde(default)]
    songs: Vec<NetEaseSong>,
}

#[derive(Deserialize)]
struct NetEaseSong {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    duration: u64,
    #[serde(default)]
    artists: Vec<NetEaseArtist>,
    album: Option<NetEaseAlbum>,
}

#[derive(Deserialize)]
struct NetEaseArtist {
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
struct NetEaseAlbum {
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
struct NetEaseLyricResp {
    lrc: Option<NetEaseLyricBlock>,
    romalrc: Option<NetEaseLyricBlock>,
}

#[derive(Deserialize)]
struct NetEaseLyricBlock {
    #[serde(default)]
    lyric: String,
}

fn search_netease(query: &str) -> Vec<LrcSearchResult> {
    let agent = make_agent();
    let Ok(mut resp) = agent
        .post("https://music.163.com/api/search/get")
        .header("User-Agent", "Mozilla/5.0")
        .header("Referer", "https://music.163.com/")
        .header("Cookie", "appver=1.5.0.75771")
        .send_form([("s", query), ("type", "1"), ("limit", "6")])
    else {
        return Vec::new();
    };
    let Ok(body) = resp.body_mut().read_to_string() else {
        return Vec::new();
    };
    let Ok(parsed) = serde_json::from_str::<NetEaseSearchResp>(&body) else {
        return Vec::new();
    };
    let songs = parsed.result.map(|r| r.songs).unwrap_or_default();

    let mut results = Vec::new();
    for song in songs.into_iter().take(5) {
        let lrc_url = format!(
            "https://music.163.com/api/song/lyric?id={}&lv=1&kv=1&tv=-1&rv=1",
            song.id
        );
        let Ok(mut lresp) = agent
            .get(&lrc_url)
            .header("User-Agent", "Mozilla/5.0")
            .header("Referer", "https://music.163.com/")
            .call()
        else {
            continue;
        };
        let Ok(lbody) = lresp.body_mut().read_to_string() else {
            continue;
        };
        let Ok(lp) = serde_json::from_str::<NetEaseLyricResp>(&lbody) else {
            continue;
        };
        let main_lrc = lp
            .lrc
            .map(|b| b.lyric)
            .filter(|s| !s.trim().is_empty());
        let roma_lrc = lp
            .romalrc
            .map(|b| b.lyric)
            .filter(|s| !s.trim().is_empty());

        if main_lrc.is_none() && roma_lrc.is_none() {
            continue;
        }

        let kind = detect_kind(main_lrc.as_deref());
        let artist = song
            .artists
            .into_iter()
            .map(|a| a.name)
            .collect::<Vec<_>>()
            .join(", ");
        let album = song.album.map(|a| a.name).unwrap_or_default();
        let dur = if song.duration > 0 {
            Some(song.duration as f64 / 1000.0)
        } else {
            None
        };

        results.push(LrcSearchResult {
            provider: "NetEase".to_string(),
            title: song.name,
            artist,
            album,
            duration_sec: dur,
            kind,
            synced_lrc: if kind >= LrcKind::Synced {
                main_lrc.clone()
            } else {
                None
            },
            plain_lyrics: if kind == LrcKind::Plain {
                main_lrc
            } else {
                None
            },
            romaji_lrc: roma_lrc,
        });
    }
    results
}

// ---------------------------------------------------------------------------
// Provider 3: KuGou (lyrics.kugou.com)
// ---------------------------------------------------------------------------
#[derive(Deserialize)]
struct KuGouSearchResp {
    #[serde(default)]
    candidates: Vec<KuGouCand>,
}

#[derive(Deserialize)]
struct KuGouCand {
    #[serde(default)]
    id: String,
    #[serde(default)]
    accesskey: String,
    #[serde(default)]
    song: String,
    #[serde(default)]
    singer: String,
    #[serde(default)]
    duration: u64,
}

#[derive(Deserialize)]
struct KuGouDownloadResp {
    #[serde(default)]
    content: String,
}

fn search_kugou(query: &str) -> Vec<LrcSearchResult> {
    let agent = make_agent();
    let Ok(mut resp) = agent
        .get("https://lyrics.kugou.com/search")
        .header("User-Agent", "Mozilla/5.0")
        .query("ver", "1")
        .query("man", "yes")
        .query("client", "pc")
        .query("keyword", query)
        .call()
    else {
        return Vec::new();
    };
    let Ok(body) = resp.body_mut().read_to_string() else {
        return Vec::new();
    };
    let Ok(parsed) = serde_json::from_str::<KuGouSearchResp>(&body) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for cand in parsed.candidates.into_iter().take(3) {
        if cand.id.is_empty() || cand.accesskey.is_empty() {
            continue;
        }
        let Ok(mut dresp) = agent
            .get("https://lyrics.kugou.com/download")
            .header("User-Agent", "Mozilla/5.0")
            .query("ver", "1")
            .query("client", "pc")
            .query("id", &cand.id)
            .query("accesskey", &cand.accesskey)
            .query("fmt", "lrc")
            .call()
        else {
            continue;
        };
        let Ok(dbody) = dresp.body_mut().read_to_string() else {
            continue;
        };
        let Ok(dp) = serde_json::from_str::<KuGouDownloadResp>(&dbody) else {
            continue;
        };
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(dp.content.trim()) else {
            continue;
        };
        let lrc_text = String::from_utf8_lossy(&bytes).to_string();
        if lrc_text.trim().is_empty() {
            continue;
        }
        let kind = detect_kind(Some(&lrc_text));
        out.push(LrcSearchResult {
            provider: "KuGou".to_string(),
            title: cand.song,
            artist: cand.singer,
            album: String::new(),
            duration_sec: if cand.duration > 0 {
                Some(cand.duration as f64 / 1000.0)
            } else {
                None
            },
            kind,
            synced_lrc: if kind >= LrcKind::Synced {
                Some(lrc_text.clone())
            } else {
                None
            },
            plain_lyrics: if kind == LrcKind::Plain {
                Some(lrc_text)
            } else {
                None
            },
            romaji_lrc: None,
        });
    }
    out
}

/// Search across one or all LRC providers in parallel and sort by sync quality + duration match.
pub fn search_lrc(
    query: &str,
    provider: LrcProviderChoice,
    target_duration: Option<f64>,
) -> Vec<LrcSearchResult> {
    let q = query.trim();
    if q.is_empty() {
        return Vec::new();
    }

    let mut all = match provider {
        LrcProviderChoice::LrcLib => search_lrclib(q),
        LrcProviderChoice::NetEase => search_netease(q),
        LrcProviderChoice::KuGou => search_kugou(q),
        LrcProviderChoice::All => std::thread::scope(|s| {
            let h1 = s.spawn(|| search_lrclib(q));
            let h2 = s.spawn(|| search_netease(q));
            let h3 = s.spawn(|| search_kugou(q));
            let mut merged = Vec::new();
            if let Ok(v) = h1.join() {
                merged.extend(v);
            }
            if let Ok(v) = h2.join() {
                merged.extend(v);
            }
            if let Ok(v) = h3.join() {
                merged.extend(v);
            }
            merged
        }),
    };

    all.sort_by(|a, b| {
        // Enhanced > Synced > Plain
        b.kind.cmp(&a.kind).then_with(|| {
            if let Some(target) = target_duration {
                let da = a
                    .duration_sec
                    .map(|d| (d - target).abs())
                    .unwrap_or(9999.0);
                let db = b
                    .duration_sec
                    .map(|d| (d - target).abs())
                    .unwrap_or(9999.0);
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            } else {
                std::cmp::Ordering::Equal
            }
        })
    });

    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clean_noise_tags() {
        assert_eq!(
            clean_noise("Yorozuya Blues (TV Size) [FLAC]"),
            "Yorozuya Blues"
        );
        let tags = AudioTags {
            title: "Yorozuya Blues (Official Audio)".into(),
            artist: "Audio Highs".into(),
            album: String::new(),
            duration_sec: Some(238.7),
        };
        assert_eq!(tags.clean_search_query(), "Yorozuya Blues Audio Highs");
    }

    #[test]
    fn test_parse_lrclib_json_and_kind() {
        let json = r#"[
            {"trackName":"Test","artistName":"Art","albumName":"Alb","duration":200.0,"syncedLyrics":"[00:05.00]Hello","plainLyrics":"Hello"},
            {"trackName":"Plain","artistName":"Art","albumName":"","duration":180.0,"syncedLyrics":null,"plainLyrics":"Only plain"}
        ]"#;
        let res = parse_lrclib_json(json);
        assert_eq!(res.len(), 2);
        assert_eq!(res[0].kind, LrcKind::Synced);
        assert_eq!(res[1].kind, LrcKind::Plain);
    }
}
