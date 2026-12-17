use anyhow::{anyhow, Context, Result};
#[cfg(not(windows))]
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::TcpListener;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
#[cfg(not(windows))]
use tar::Archive;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
const LLAMA_BIN_NAME: &str = "llama-server.exe";
#[cfg(not(windows))]
const LLAMA_BIN_NAME: &str = "llama-server";

#[cfg(windows)]
const FALLBACK_LLAMA_VULKAN_URL: &str = "https://github.com/ggml-org/llama.cpp/releases/download/b13417/llama-b13417-bin-win-vulkan-x64.zip";
#[cfg(not(windows))]
const FALLBACK_LLAMA_VULKAN_URL: &str = "https://github.com/ggml-org/llama.cpp/releases/download/b13417/llama-b13417-bin-ubuntu-vulkan-x64.tar.gz";

#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelPreset {
    Qwen35_4B,
    Qwen35_2B,
    Gemma4_E2B,
}

impl ModelPreset {
    pub const ALL: &'static [Self] = &[Self::Qwen35_4B, Self::Qwen35_2B, Self::Gemma4_E2B];

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Qwen35_4B => "Qwen3.5-4B",
            Self::Qwen35_2B => "Qwen3.5-2B",
            Self::Gemma4_E2B => "Gemma-4-E2B",
        }
    }

    pub fn detail_label(self) -> &'static str {
        match self {
            Self::Qwen35_4B => "Qwen3.5-4B · Q4_K_M · 2.74 GB (Recomendado)",
            Self::Qwen35_2B => "Qwen3.5-2B · Q4_K_M · 1.28 GB (Leve / CPU)",
            Self::Gemma4_E2B => "Gemma-4-E2B · Q4_K_M · 3.11 GB (Multilíngue)",
        }
    }

    pub fn filename(self) -> &'static str {
        match self {
            Self::Qwen35_4B => "Qwen3.5-4B-Q4_K_M.gguf",
            Self::Qwen35_2B => "Qwen3.5-2B-Q4_K_M.gguf",
            Self::Gemma4_E2B => "gemma-4-E2B-it-Q4_K_M.gguf",
        }
    }

    pub fn download_url(self) -> &'static str {
        match self {
            Self::Qwen35_4B => {
                "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf"
            }
            Self::Qwen35_2B => {
                "https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/main/Qwen3.5-2B-Q4_K_M.gguf"
            }
            Self::Gemma4_E2B => {
                "https://huggingface.co/unsloth/gemma-4-E2B-it-GGUF/resolve/main/gemma-4-E2B-it-Q4_K_M.gguf"
            }
        }
    }

    pub fn approx_bytes(self) -> u64 {
        match self {
            Self::Qwen35_4B => 2_740_000_000,
            Self::Qwen35_2B => 1_280_000_000,
            Self::Gemma4_E2B => 3_110_000_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiTask {
    RomajiAndTranslate,
    TranslateOnly,
    RomajiOnly,
}

impl AiTask {
    pub const ALL: &'static [Self] = &[
        Self::RomajiAndTranslate,
        Self::TranslateOnly,
        Self::RomajiOnly,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::RomajiAndTranslate => "Romaji + Trad",
            Self::TranslateOnly => "Só Tradução",
            Self::RomajiOnly => "Só Romaji",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetLang {
    PtBr,
    En,
    Es,
}

impl TargetLang {
    pub const ALL: &'static [Self] = &[Self::PtBr, Self::En, Self::Es];

    pub fn label(self) -> &'static str {
        match self {
            Self::PtBr => "PT-BR",
            Self::En => "EN",
            Self::Es => "ES",
        }
    }

    pub fn full_name(self) -> &'static str {
        match self {
            Self::PtBr => "Brazilian Portuguese (PT-BR)",
            Self::En => "English",
            Self::Es => "Spanish",
        }
    }
}

pub struct DownloadProgress {
    pub bytes_done: AtomicU64,
    pub bytes_total: AtomicU64,
    pub cancelled: AtomicBool,
}

impl DownloadProgress {
    pub fn new(approx_total: u64) -> Arc<Self> {
        Arc::new(Self {
            bytes_done: AtomicU64::new(0),
            bytes_total: AtomicU64::new(approx_total),
            cancelled: AtomicBool::new(false),
        })
    }

    pub fn fraction(&self) -> f32 {
        let tot = self.bytes_total.load(Ordering::Relaxed);
        if tot == 0 {
            return 0.0;
        }
        (self.bytes_done.load(Ordering::Relaxed) as f64 / tot as f64).clamp(0.0, 1.0) as f32
    }

    pub fn summary(&self) -> String {
        let done = self.bytes_done.load(Ordering::Relaxed) as f64 / 1_048_576.0;
        let tot = self.bytes_total.load(Ordering::Relaxed) as f64 / 1_048_576.0;
        if tot > 0.0 {
            format!("{:.1} / {:.1} MB ({:.0}%)", done, tot, self.fraction() * 100.0)
        } else {
            format!("{:.1} MB", done)
        }
    }
}

/// Application data root:
/// - Windows: `%LOCALAPPDATA%\LRC-Kara`
/// - Linux:   `~/.local/share/lrc-kara`
pub fn data_dir() -> PathBuf {
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    #[cfg(windows)]
    {
        base.join("LRC-Kara")
    }
    #[cfg(not(windows))]
    {
        base.join("lrc-kara")
    }
}

pub fn models_dir() -> PathBuf {
    data_dir().join("models")
}

pub fn runtime_dir() -> PathBuf {
    data_dir().join("runtime")
}

pub fn presets_dir() -> PathBuf {
    data_dir().join("presets")
}

pub fn model_path(preset: ModelPreset) -> PathBuf {
    models_dir().join(preset.filename())
}

pub fn is_model_installed(preset: ModelPreset) -> bool {
    let p = model_path(preset);
    fs::metadata(&p)
        .map(|m| m.is_file() && m.len() > 10_000_000)
        .unwrap_or(false)
}

pub fn delete_model(preset: ModelPreset) -> Result<()> {
    let p = model_path(preset);
    if p.exists() {
        fs::remove_file(&p)?;
    }
    Ok(())
}

/// Locate `llama-server` / `llama-server.exe` either inside our managed `runtime/` folder or on the host `PATH`.
pub fn find_llama_server() -> Option<PathBuf> {
    let rdir = runtime_dir();
    if rdir.exists() {
        if let Some(found) = find_file_recursive(&rdir, LLAMA_BIN_NAME) {
            return Some(found);
        }
    }
    // Fallback: check system PATH
    #[cfg(windows)]
    {
        let mut cmd = Command::new("where");
        cmd.arg(LLAMA_BIN_NAME).creation_flags(CREATE_NO_WINDOW);
        cmd.output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| {
                let s = String::from_utf8_lossy(&o.stdout);
                s.lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .map(PathBuf::from)
            })
    }
    #[cfg(not(windows))]
    {
        Command::new("which")
            .arg(LLAMA_BIN_NAME)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| {
                let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if s.is_empty() {
                    None
                } else {
                    Some(PathBuf::from(s))
                }
            })
    }
}

fn find_file_recursive(dir: &Path, name: &str) -> Option<PathBuf> {
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(f) = find_file_recursive(&p, name) {
                return Some(f);
            }
        } else if p.file_name().and_then(|n| n.to_str()) == Some(name) {
            return Some(p);
        }
    }
    None
}

/// Stream-download a file to `<dest>.part` and atomically rename on completion.
pub fn download_file_streaming(
    url: &str,
    dest: &Path,
    progress: Option<Arc<DownloadProgress>>,
) -> Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let part_path = dest.with_extension("part");

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .build()
        .into();

    let mut resp = agent
        .get(url)
        .header("User-Agent", "LRC-Kara/0.3.0")
        .call()
        .with_context(|| format!("Falha ao conectar em {}", url))?;

    if let Some(len) = resp.body().content_length() {
        if let Some(ref p) = progress {
            p.bytes_total.store(len, Ordering::Relaxed);
        }
    }

    let mut reader = resp.body_mut().as_reader();
    let mut file = File::create(&part_path)
        .with_context(|| format!("Falha ao criar arquivo temporário {}", part_path.display()))?;

    let mut buf = vec![0u8; 256 * 1024];
    let mut total_read = 0u64;
    loop {
        if let Some(ref p) = progress {
            if p.cancelled.load(Ordering::Relaxed) {
                drop(file);
                let _ = fs::remove_file(&part_path);
                return Err(anyhow!("Download cancelado pelo usuário."));
            }
        }
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        total_read += n as u64;
        if let Some(ref p) = progress {
            p.bytes_done.store(total_read, Ordering::Relaxed);
        }
    }
    file.flush()?;
    drop(file);
    fs::rename(&part_path, dest)?;
    Ok(())
}

pub fn download_model(
    preset: ModelPreset,
    progress: Option<Arc<DownloadProgress>>,
) -> Result<PathBuf> {
    let dest = model_path(preset);
    download_file_streaming(preset.download_url(), &dest, progress)?;
    Ok(dest)
}

#[derive(Deserialize)]
struct GhRelease {
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: String,
}

fn resolve_llama_vulkan_url() -> String {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();

    #[cfg(windows)]
    let target_suffix = "-bin-win-vulkan-x64.zip";
    #[cfg(not(windows))]
    let target_suffix = "-bin-ubuntu-vulkan-x64.tar.gz";

    if let Ok(mut resp) = agent
        .get("https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=5")
        .header("User-Agent", "LRC-Kara/0.3.0")
        .call()
    {
        if let Ok(body) = resp.body_mut().read_to_string() {
            if let Ok(releases) = serde_json::from_str::<Vec<GhRelease>>(&body) {
                for rel in releases {
                    for asset in rel.assets {
                        if asset.name.ends_with(target_suffix) {
                            return asset.browser_download_url;
                        }
                    }
                }
            }
        }
    }
    FALLBACK_LLAMA_VULKAN_URL.to_string()
}

/// Download and extract official `llama.cpp` Vulkan x64 runtime (~29-31 MB) into AppData/local data.
pub fn download_vulkan_runtime(progress: Option<Arc<DownloadProgress>>) -> Result<PathBuf> {
    let rdir = runtime_dir();
    fs::create_dir_all(&rdir)?;
    let url = resolve_llama_vulkan_url();

    #[cfg(windows)]
    {
        let archive_path = rdir.join("llama-vulkan.zip");
        download_file_streaming(&url, &archive_path, progress)?;
        let zfile = File::open(&archive_path)?;
        let mut archive = zip::ZipArchive::new(zfile)?;
        archive.extract(&rdir)?;
        let _ = fs::remove_file(&archive_path);
    }

    #[cfg(not(windows))]
    {
        let archive_path = rdir.join("llama-vulkan.tar.gz");
        download_file_streaming(&url, &archive_path, progress)?;
        let tar_gz = File::open(&archive_path)?;
        let dec = GzDecoder::new(tar_gz);
        let mut archive = Archive::new(dec);
        archive.unpack(&rdir)?;
        let _ = fs::remove_file(&archive_path);
    }

    let bin = find_file_recursive(&rdir, LLAMA_BIN_NAME)
        .ok_or_else(|| anyhow!("Binário {} não encontrado no pacote extraído.", LLAMA_BIN_NAME))?;
    #[cfg(unix)]
    {
        let mut perms = fs::metadata(&bin)?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&bin, perms)?;
    }
    Ok(bin)
}

// ---------------------------------------------------------------------------
// Ephemeral One-Shot Inference (RAII guard frees 100% VRAM & RAM on drop!)
// ---------------------------------------------------------------------------
struct EphemeralServer {
    child: Child,
}

impl Drop for EphemeralServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn spawn_llama_server(bin: &Path, model: &Path, port: u16, gpu_layers: i32) -> Result<EphemeralServer> {
    let mut cmd = Command::new(bin);
    #[cfg(unix)]
    if let Some(parent) = bin.parent() {
        let existing = std::env::var("LD_LIBRARY_PATH").unwrap_or_default();
        let combined = if existing.is_empty() {
            parent.display().to_string()
        } else {
            format!("{}:{}", parent.display(), existing)
        };
        cmd.env("LD_LIBRARY_PATH", combined);
    }
    #[cfg(windows)]
    {
        if let Some(parent) = bin.parent() {
            cmd.current_dir(parent);
        }
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.args([
        "--model",
        &model.to_string_lossy(),
        "--host",
        "127.0.0.1",
        "--port",
        &port.to_string(),
        "-ngl",
        &gpu_layers.to_string(),
        "-fa",
        "on",
        "-ctk",
        "q8_0",
        "-ctv",
        "q8_0",
        "-c",
        "4096",
        "--no-webui",
    ])
    .stdout(Stdio::null())
    .stderr(Stdio::null());

    let child = cmd
        .spawn()
        .with_context(|| format!("Falha ao iniciar llama-server em {}", bin.display()))?;
    Ok(EphemeralServer { child })
}

fn wait_server_healthy(
    server: &mut EphemeralServer,
    port: u16,
    cancelled: Option<&AtomicBool>,
) -> Result<()> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(2)))
        .build()
        .into();
    let url = format!("http://127.0.0.1:{}/health", port);
    let start = Instant::now();

    while start.elapsed() < Duration::from_secs(60) {
        if cancelled.map(|c| c.load(Ordering::Relaxed)).unwrap_or(false) {
            return Err(anyhow!("Processamento cancelado pelo usuário."));
        }
        if let Some(status) = server.child.try_wait()? {
            return Err(anyhow!(
                "llama-server encerrou antes de ficar pronto (código {:?}).",
                status.code()
            ));
        }
        if let Ok(resp) = agent.get(&url).call() {
            if resp.status().as_u16() == 200 {
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Err(anyhow!("Timeout aguardando llama-server carregar o modelo."))
}

#[derive(Serialize)]
struct InputLineItem<'a> {
    i: usize,
    top: &'a str,
    bottom: &'a str,
}

#[derive(Deserialize)]
struct ChatResp {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatMessage,
}

#[derive(Deserialize)]
struct ChatMessage {
    #[serde(default)]
    content: String,
}

#[derive(Deserialize)]
struct LlmLinesEnvelope {
    lines: Vec<LlmLineOut>,
}

#[derive(Deserialize)]
struct LlmLineOut {
    i: usize,
    #[serde(default)]
    top: String,
    #[serde(default)]
    bottom: String,
}

/// Clean any accidental `<think>...</think>` blocks or markdown code fences and parse JSON lines.
pub fn parse_llm_lines_json(raw: &str) -> Result<Vec<(usize, String, String)>> {
    let mut s = raw.trim().to_string();
    if let Some(end_think) = s.find("</think>") {
        s = s[end_think + 8..].trim().to_string();
    }
    if s.starts_with("```") {
        if let Some(nl) = s.find('\n') {
            s = s[nl + 1..].to_string();
        }
        if let Some(end_fence) = s.rfind("```") {
            s = s[..end_fence].to_string();
        }
        s = s.trim().to_string();
    }
    if let (Some(a), Some(b)) = (s.find('{'), s.rfind('}')) {
        s = s[a..=b].to_string();
    }

    let env: LlmLinesEnvelope = serde_json::from_str(&s)
        .with_context(|| format!("Resposta JSON inválida do modelo: {}", &s[..s.len().min(200)]))?;
    Ok(env
        .lines
        .into_iter()
        .map(|l| (l.i, l.top.trim().to_string(), l.bottom.trim().to_string()))
        .collect())
}

/// Run ephemeral one-shot local LLM inference over `(top, bottom)` lyric pairs.
/// Spawns `llama-server` (Vulkan, with automatic CPU fallback), processes all lines in chunks,
/// and IMMEDIATELY kills `llama-server` on exit so 100% of VRAM and RAM are returned to Linux!
pub fn process_lyrics_one_shot(
    lines: &[(String, String)],
    preset: ModelPreset,
    task: AiTask,
    lang: TargetLang,
    cancelled: Option<Arc<AtomicBool>>,
) -> Result<(Vec<(String, String)>, f64)> {
    if lines.is_empty() {
        return Ok((Vec::new(), 0.0));
    }
    let model = model_path(preset);
    if !is_model_installed(preset) {
        return Err(anyhow!(
            "Modelo {} não está baixado. Clique em 'Baixar Modelo' primeiro.",
            preset.short_label()
        ));
    }

    let llama_bin = match find_llama_server() {
        Some(p) => p,
        None => download_vulkan_runtime(None)?,
    };

    let t0 = Instant::now();
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.local_addr()?.port()
    };

    // Try Vulkan GPU offload (-ngl 99) first; fallback cleanly to CPU (-ngl 0) if GPU init fails
    let mut server = spawn_llama_server(&llama_bin, &model, port, 99)?;
    if wait_server_healthy(&mut server, port, cancelled.as_deref()).is_err() {
        drop(server);
        if cancelled
            .as_ref()
            .map(|c| c.load(Ordering::Relaxed))
            .unwrap_or(false)
        {
            return Err(anyhow!("Processamento cancelado pelo usuário."));
        }
        server = spawn_llama_server(&llama_bin, &model, port, 0)?;
        wait_server_healthy(&mut server, port, cancelled.as_deref())?;
    }

    // Keep `_server` alive ONLY inside this function scope; Drop kills it & frees 100% VRAM/RAM!
    let _guard = server;

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(180)))
        .build()
        .into();
    let endpoint = format!("http://127.0.0.1:{}/v1/chat/completions", port);

    let task_instruction = match task {
        AiTask::RomajiAndTranslate => format!(
            "For each lyric line:\n\
            1) Set \"top\" to natural SINGABLE romaji (use sung particle pronunciations: は->wa, を->o, へ->e; clear word spacing; no kanji/kana/Chinese characters).\n\
            2) Set \"bottom\" to a natural, poetic, concise {} translation suitable for karaoke subtitles.",
            lang.full_name()
        ),
        AiTask::TranslateOnly => format!(
            "For each lyric line:\n\
            1) Keep \"top\" EXACTLY identical to the input \"top\".\n\
            2) Set \"bottom\" to a natural, poetic, concise {} translation suitable for karaoke subtitles.",
            lang.full_name()
        ),
        AiTask::RomajiOnly => "For each lyric line:\n\
            1) Set \"top\" to natural SINGABLE romaji (use sung particle pronunciations: は->wa, を->o, へ->e; clear word spacing; no kanji/kana/Chinese characters).\n\
            2) Keep \"bottom\" EXACTLY identical to the input \"bottom\"."
            .to_string(),
    };

    let system_prompt = format!(
        "You are an expert anime/music karaoke lyricist and translator.\n\
        {}\n\
        Return ONLY valid JSON matching: {{\"lines\": [{{\"i\": 0, \"top\": \"...\", \"bottom\": \"...\"}}]}}.\n\
        Preserve the exact index \"i\" and count of every input line.",
        task_instruction
    );

    let mut result = lines.to_vec();
    let chunk_size = 40;

    for chunk_start in (0..lines.len()).step_by(chunk_size) {
        if cancelled
            .as_ref()
            .map(|c| c.load(Ordering::Relaxed))
            .unwrap_or(false)
        {
            return Err(anyhow!("Processamento cancelado pelo usuário."));
        }
        let chunk_end = (chunk_start + chunk_size).min(lines.len());
        let input_items: Vec<InputLineItem> = (chunk_start..chunk_end)
            .map(|i| InputLineItem {
                i,
                top: &lines[i].0,
                bottom: &lines[i].1,
            })
            .collect();
        let user_json = serde_json::to_string(&serde_json::json!({ "lines": input_items }))?;

        let payload = serde_json::json!({
            "model": preset.short_label(),
            "temperature": 0.25,
            "chat_template_kwargs": { "enable_thinking": false },
            "response_format": { "type": "json_object" },
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_json }
            ]
        });

        let mut resp = agent
            .post(&endpoint)
            .send_json(&payload)
            .context("Erro na chamada local ao llama-server")?;
        let body = resp.body_mut().read_to_string()?;
        let chat: ChatResp = serde_json::from_str(&body)?;
        let content = chat
            .choices
            .first()
            .map(|c| c.message.content.as_str())
            .unwrap_or("");

        let parsed_lines = parse_llm_lines_json(content)?;
        for (idx, top, bottom) in parsed_lines {
            if idx >= chunk_start && idx < chunk_end {
                if !top.is_empty() {
                    result[idx].0 = top;
                }
                if task != AiTask::RomajiOnly {
                    result[idx].1 = bottom;
                }
            }
        }
    }

    // `_guard` drops right here -> llama-server is killed and 100% VRAM/RAM is released!
    Ok((result, t0.elapsed().as_secs_f64()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_llm_lines_json_clean_and_fenced() {
        let clean = r#"{"lines":[{"i":0,"top":"Sesuji nobashi","bottom":"De cabeça erguida"}]}"#;
        let out = parse_llm_lines_json(clean).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].1, "Sesuji nobashi");
        assert_eq!(out[0].2, "De cabeça erguida");

        let fenced = "<think>hmm</think>\n```json\n{\"lines\":[{\"i\":1,\"top\":\"A\",\"bottom\":\"B\"}]}\n```";
        let out2 = parse_llm_lines_json(fenced).unwrap();
        assert_eq!(out2.len(), 1);
        assert_eq!(out2[0].0, 1);
        assert_eq!(out2[0].2, "B");
    }
}
