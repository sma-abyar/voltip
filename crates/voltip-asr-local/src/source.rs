//! Reading a user-supplied model source (a GitHub or Hugging Face link, a raw file link, a local
//! path) into speech-model candidates. Metadata (repository listings, file sizes and a GGUF
//! header) is read first; model bytes are only fetched when a candidate is installed.
//!
//! Extraction is kept separate from engine compatibility: the source layer only lists files and
//! groups companion files, while [`crate::engine::compatibility`] decides what a set of files is.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use reqwest::Url;
use serde::Deserialize;

use voltip_core::CancelToken;
use voltip_core::models::{ModelSourceKind, ModelSourcePreview, PreviewDependency, PreviewFile, SourceCandidate};

use crate::catalogue::{Capability, Engine, Markup, ModelTerms, Tier};
use crate::model::{ModelFileInfo, is_onnx, is_tinyasr_vad, is_tz_model, is_vad_file, is_zipformer_part};

/// Official TinyASR VAD dependency, pinned to the same revision as the catalogue entry.
pub const OFFICIAL_VAD_PATH: &str = "/dkaraush/tinyasr/70ba462fabf7683f1da0252f8223a94396aca4f6/models/silero_vad.onnx.gz";
/// Size of the official TinyASR VAD `.gz`.
pub const OFFICIAL_VAD_SIZE: u64 = 1_936_861;
/// sha256 of the official TinyASR VAD `.gz`.
pub const OFFICIAL_VAD_SHA256: &str = "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13";
/// Languages the Qwen3-ASR GGUF tiers understand, for cards of imported Qwen3 models.
pub const QWEN_LANGUAGES: &[&str] = &["zh", "en", "ja", "ko", "yue", "de", "fr", "es", "ru", "ar"];

/// Where the remote APIs live. Tests point every host at one local mock server.
#[derive(Clone, Debug)]
pub struct RemoteHosts {
    /// GitHub web pages (`https://github.com`).
    pub github_web: Url,
    /// GitHub REST API (`https://api.github.com`).
    pub github_api: Url,
    /// Raw GitHub files (`https://raw.githubusercontent.com`).
    pub github_raw: Url,
    /// Hugging Face (`https://huggingface.co`).
    pub huggingface: Url,
    /// Overrides the official VAD dependency's `(size, sha256)` in tests so a local server can
    /// serve a small fake file; production leaves it `None` and uses the pinned constants.
    #[doc(hidden)]
    pub official_vad: Option<(u64, String)>,
}

fn constant_url(value: &str) -> Url {
    Url::parse(value).unwrap_or_else(|_| unreachable!("constant URL"))
}

impl Default for RemoteHosts {
    fn default() -> Self {
        Self {
            github_web: constant_url("https://github.com"),
            github_api: constant_url("https://api.github.com"),
            github_raw: constant_url("https://raw.githubusercontent.com"),
            huggingface: constant_url("https://huggingface.co"),
            official_vad: None,
        }
    }
}

impl RemoteHosts {
    /// Every host at `base` (a mock server in tests; paths keep the public services' layout).
    pub fn from_base(base: &str) -> Result<Self, String> {
        let url = Url::parse(base).map_err(|e| format!("invalid base URL {base}: {e}"))?;
        Ok(Self { github_web: url.clone(), github_api: url.clone(), github_raw: url.clone(), huggingface: url, official_vad: None })
    }
}

/// One file a candidate needs, still at its source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileOrigin {
    /// A file on this computer (copied, never changed).
    Local(PathBuf),
    /// An HTTP(S) link.
    Http(String),
}

/// One resolved file of a candidate.
#[derive(Clone, Debug)]
pub struct ResolvedFile {
    /// Name inside the installed model directory.
    pub name: String,
    /// Size in bytes.
    pub size: u64,
    /// Dependency rather than the model's own weights.
    pub dependency: bool,
    /// Where to get the bytes.
    pub origin: FileOrigin,
    /// A known sha256 (LFS objects and the official VAD pin it; other remote files compute it on
    /// download, local files on copy).
    pub expected_sha256: Option<String>,
    /// How the preview names the source.
    pub source_display: String,
}

/// One candidate with everything the installer needs.
#[derive(Clone, Debug)]
pub struct ResolvedCandidate {
    /// The public preview row.
    pub public: SourceCandidate,
    /// Files to copy/fetch.
    pub files: Vec<ResolvedFile>,
    /// Families the user may pick; the first one is `public.engine`.
    pub engines: Vec<Engine>,
    /// Terms kind (MedASR).
    pub terms: Option<ModelTerms>,
    /// Markup conversion (MedASR).
    pub markup: Markup,
    /// Stable source identities for duplicate detection before any download.
    pub identities: Vec<String>,
    /// Canonical content key when it could be computed from metadata (local single file).
    pub content_key: Option<String>,
    /// Whether the model's own primary file was hashed to get `content_key`.
    pub hashed: bool,
}

/// The outcome of resolving a source.
#[derive(Clone, Debug)]
pub struct ResolvedSource {
    /// The public preview.
    pub preview: ModelSourcePreview,
    /// The candidates behind it, in the same order.
    pub candidates: Vec<ResolvedCandidate>,
}

/// Input file discovered from a source.
#[derive(Clone, Debug)]
struct InputFile {
    /// Path relative to the listed root (`models/fa.tzf.gz` or `fa.tzf.gz`).
    rel: String,
    /// Basename.
    name: String,
    size: u64,
    origin: FileOrigin,
    expected_sha256: Option<String>,
    source_display: String,
    identity: String,
}

fn same_base(url: &Url, base: &Url) -> bool {
    url.scheme() == base.scheme() && url.host_str() == base.host_str() && url.port_or_known_default() == base.port_or_known_default()
}

fn join(base: &Url, segments: &[&str]) -> String {
    let mut url = base.clone();
    url.set_query(None);
    url.set_fragment(None);
    {
        if let Ok(mut path) = url.path_segments_mut() {
            path.pop_if_empty();
            for segment in segments {
                for part in segment.split('/').filter(|p| !p.is_empty()) {
                    path.push(part);
                }
            }
        }
    }
    url.to_string()
}

fn with_query(base: &str, query: &str) -> String {
    format!("{}?{}", base.trim_end_matches('/'), query)
}

fn unsafe_url(url: &Url) -> bool {
    !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some()
}

/// Strip query strings and credentials for logs and stored labels.
pub fn redact(source: &str) -> String {
    if let Ok(url) = Url::parse(source) {
        let mut u = url;
        u.set_query(None);
        u.set_fragment(None);
        u.set_username("").ok();
        u.set_password(None).ok();
        return u.to_string();
    }
    source.to_owned()
}

fn path_has_traversal(name: &str) -> bool {
    name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\\') || name.contains('\0')
}

fn file_name_from_path(rel: &str) -> Option<&str> {
    rel.rsplit('/').next().filter(|n| !n.is_empty())
}

fn parent_dir(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(dir, _)| dir)
}

#[derive(Debug, Deserialize)]
struct GhCommit {
    sha: String,
}

#[derive(Debug, Deserialize)]
struct GhRepo {
    default_branch: String,
}

#[derive(Debug, Deserialize)]
struct GhEntry {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    sha: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhTree {
    tree: Vec<GhEntry>,
    #[serde(default)]
    truncated: bool,
}

#[derive(Debug, Deserialize)]
struct HfModel {
    sha: String,
}

#[derive(Debug, Deserialize)]
struct HfLfs {
    oid: String,
}

#[derive(Debug, Deserialize)]
struct HfEntry {
    #[serde(rename = "type")]
    kind: String,
    path: String,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    lfs: Option<HfLfs>,
}

enum Parsed {
    Local(PathBuf),
    Github { owner: String, repo: String, reference: Option<String>, path: String, folder: bool, raw: bool },
    HuggingFace { owner: String, repo: String, reference: Option<String>, path: String, folder: bool },
    Url(Url),
}

fn parse_source(source: &str, hosts: &RemoteHosts) -> Result<Parsed, String> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Err("Enter a model link or a local file/folder path".into());
    }
    if !trimmed.contains("://") {
        let path = PathBuf::from(trimmed);
        if path.exists() {
            return Ok(Parsed::Local(path));
        }
        return Err(format!("Local path not found: {trimmed}"));
    }
    let url = Url::parse(trimmed).map_err(|e| format!("Invalid link: {e}"))?;
    if unsafe_url(&url) {
        return Err("Only public http(s) links are supported (links with credentials are refused)".into());
    }
    if same_base(&url, &hosts.github_raw) && {
        let segments: Vec<_> = url.path_segments().into_iter().flatten().filter(|s| !s.is_empty()).collect();
        segments.len() >= 4 && (!same_base(&url, &hosts.github_web) || !matches!(segments[2], "tree" | "blob" | "raw"))
    } {
        let segments: Vec<String> = url.path_segments().into_iter().flatten().filter(|s| !s.is_empty()).map(str::to_owned).collect();
        Ok(Parsed::Github {
            owner: segments[0].clone(),
            repo: segments[1].clone(),
            reference: Some(segments[2].clone()),
            path: segments[3..].join("/"),
            folder: false,
            raw: true,
        })
    } else if same_base(&url, &hosts.github_web) {
        let segments: Vec<String> = url.path_segments().into_iter().flatten().filter(|s| !s.is_empty()).map(str::to_owned).collect();
        if segments.len() < 2 {
            return Err("A GitHub link needs an owner/repository path".into());
        }
        let (owner, repo) = (segments[0].clone(), segments[1].clone());
        if segments.len() == 2 {
            return Ok(Parsed::Github { owner, repo, reference: None, path: String::new(), folder: true, raw: false });
        }
        match segments[2].as_str() {
            "tree" => {
                if segments.len() < 4 {
                    return Err("A GitHub folder link needs a branch or commit".into());
                }
                Ok(Parsed::Github { owner, repo, reference: Some(segments[3].clone()), path: segments[4..].join("/"), folder: true, raw: false })
            }
            "blob" | "raw" => {
                if segments.len() < 5 {
                    return Err("A GitHub file link needs a branch or commit and a file path".into());
                }
                Ok(Parsed::Github {
                    owner,
                    repo,
                    reference: Some(segments[3].clone()),
                    path: segments[4..].join("/"),
                    folder: false,
                    raw: segments[2] == "raw",
                })
            }
            _ => Err("Unsupported GitHub link (use a repository, folder or file page)".into()),
        }
    } else if same_base(&url, &hosts.github_api) {
        Err("Use the GitHub web page or raw file link, not the API link".into())
    } else if same_base(&url, &hosts.huggingface) {
        let segments: Vec<String> = url.path_segments().into_iter().flatten().filter(|s| !s.is_empty()).map(str::to_owned).collect();
        if segments.len() < 2 {
            return Err("A Hugging Face link needs an owner/repository path".into());
        }
        let (owner, repo) = (segments[0].clone(), segments[1].clone());
        if segments.len() == 2 {
            return Ok(Parsed::HuggingFace { owner, repo, reference: None, path: String::new(), folder: true });
        }
        match segments[2].as_str() {
            "tree" => {
                if segments.len() < 4 {
                    return Err("A Hugging Face folder link needs a revision".into());
                }
                Ok(Parsed::HuggingFace { owner, repo, reference: Some(segments[3].clone()), path: segments[4..].join("/"), folder: true })
            }
            "blob" | "resolve" => {
                if segments.len() < 5 {
                    return Err("A Hugging Face file link needs a revision and a file path".into());
                }
                Ok(Parsed::HuggingFace { owner, repo, reference: Some(segments[3].clone()), path: segments[4..].join("/"), folder: false })
            }
            _ => Err("Unsupported Hugging Face link (use a repository, folder or file page)".into()),
        }
    } else {
        Ok(Parsed::Url(url))
    }
}

fn client_error(e: reqwest::Error) -> String {
    if e.is_timeout() {
        "The server did not answer in time".into()
    } else if e.is_connect() {
        "Could not connect to the server".into()
    } else {
        // Never put the request URL in an error or log: signed links can carry credentials.
        format!("Network error: {}", e.without_url())
    }
}

async fn send_cancellable(_client: &reqwest::Client, request: reqwest::RequestBuilder, cancel: &CancelToken) -> Result<reqwest::Response, String> {
    tokio::select! {
        r = request.send() => r.map_err(client_error),
        () = cancel.cancelled() => Err("Cancelled".into()),
    }
}

async fn get_json<T: for<'de> Deserialize<'de>>(client: &reqwest::Client, url: &str, cancel: &CancelToken) -> Result<T, String> {
    let request = client.get(url).header(reqwest::header::ACCEPT, "application/json");
    let response = send_cancellable(client, request, cancel).await?;
    let status = response.status();
    if !status.is_success() {
        let reason = match status.as_u16() {
            401 | 403 => "access refused (private or rate-limited)",
            404 => "not found",
            _ => "the server refused the request",
        };
        return Err(format!("{}: {reason} (HTTP {})", redact(url), status.as_u16()));
    }
    let bytes = tokio::select! {
        b = response.bytes() => b.map_err(client_error)?,
        () = cancel.cancelled() => return Err("Cancelled".into()),
    };
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: unexpected answer: {e}", redact(url)))
}

/// Header-only metadata: the size of an HTTP file. Range first so no body is downloaded.
async fn probe_http_size(client: &reqwest::Client, url: &str, cancel: &CancelToken) -> Result<u64, String> {
    let request = client.get(url).header(reqwest::header::RANGE, "bytes=0-0");
    let response = send_cancellable(client, request, cancel).await?;
    let status = response.status();
    if !status.is_success() && status != reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
        return Err(format!("{}: cannot read file size (HTTP {})", redact(url), status.as_u16()));
    }
    let headers = response.headers().clone();
    drop(response);
    if let Some(range) = headers.get(reqwest::header::CONTENT_RANGE).and_then(|v| v.to_str().ok())
        && let Some(total) = range.rsplit('/').next().and_then(|s| s.trim().parse::<u64>().ok())
    {
        return Ok(total);
    }
    if status == reqwest::StatusCode::OK
        && let Some(len) = headers.get(reqwest::header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|s| s.parse::<u64>().ok())
    {
        return Ok(len);
    }
    // No length in headers: a GET is the only way the server says it.
    let request = client.get(url);
    let response = send_cancellable(client, request, cancel).await?;
    if !response.status().is_success() {
        return Err(format!("{}: cannot read file size (HTTP {})", redact(url), response.status().as_u16()));
    }
    response.content_length().ok_or_else(|| format!("{}: the server gave no file size", redact(url)))
}

async fn read_prefix(client: &reqwest::Client, url: &str, cancel: &CancelToken) -> Result<(Vec<u8>, Option<u64>), String> {
    // Metadata lives at the start of a GGUF; ask for a bounded range and grow it if the metadata is
    // longer than this.
    let mut have: Vec<u8> = Vec::new();
    let mut total: Option<u64> = None;
    for want in [65_536usize, 512 * 1024, 4 * 1024 * 1024] {
        let request = client.get(url).header(reqwest::header::RANGE, format!("bytes=0-{}", want - 1));
        let response = send_cancellable(client, request, cancel).await?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("{}: cannot read the file header (HTTP {})", redact(url), status.as_u16()));
        }
        if let Some(range) = response.headers().get(reqwest::header::CONTENT_RANGE).and_then(|v| v.to_str().ok())
            && let Some(t) = range.rsplit('/').next().and_then(|s| s.trim().parse::<u64>().ok())
        {
            total = Some(t);
        } else if status == reqwest::StatusCode::OK {
            total = response.content_length();
        }
        let mut response = response;
        let mut chunk = Vec::new();
        loop {
            let next = tokio::select! {
                c = response.chunk() => c.map_err(client_error)?,
                () = cancel.cancelled() => return Err("Cancelled".into()),
            };
            let Some(next) = next else { break };
            chunk.extend_from_slice(&next);
            if chunk.len() >= want {
                break;
            }
        }
        have = chunk;
        if probe_gguf_metadata(&have).is_ok_and(|info| info.is_some()) || total.is_some_and(|t| have.len() as u64 >= t) {
            break;
        }
    }
    Ok((have, total))
}

async fn probe_http_gguf(client: &reqwest::Client, url: &str, cancel: &CancelToken) -> Result<GgufInfo, String> {
    let (bytes, _) = read_prefix(client, url, cancel).await?;
    match probe_gguf_metadata(&bytes)? {
        Some(info) => Ok(info),
        None => Err("The file is not a readable speech GGUF (header metadata is missing)".into()),
    }
}

fn read_gguf_metadata_file(path: &Path) -> Result<GgufInfo, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    use std::io::Read as _;
    file.take(4 * 1024 * 1024).read_to_end(&mut bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    probe_gguf_metadata(&bytes)?.ok_or_else(|| "The file is not a readable speech GGUF (header metadata is missing)".into())
}

/// What a GGUF header says about a speech model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GgufInfo {
    /// `general.architecture`.
    pub architecture: String,
    /// `general.name`, when present.
    pub name: Option<String>,
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        if end > self.data.len() {
            return None;
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Some(slice)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn u64(&mut self) -> Option<u64> {
        self.take(8).map(|b| u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }
    fn string(&mut self) -> Option<String> {
        let len = self.u64()?;
        let len = usize::try_from(len).ok()?;
        if len > 64 * 1024 * 1024 {
            return None;
        }
        Some(String::from_utf8_lossy(self.take(len)?).into_owned())
    }
    fn skip_value(&mut self, kind: u32) -> Option<()> {
        match kind {
            0 | 1 | 7 => {
                self.u8()?;
            }
            2 | 3 => {
                self.u16()?;
            }
            4..=6 => {
                self.u32()?;
            }
            10..=12 => {
                self.u64()?;
            }
            8 => {
                self.string()?;
            }
            9 => {
                let inner = self.u32()?;
                let count = self.u64()?;
                if count > 10_000_000 {
                    return None;
                }
                for _ in 0..count {
                    self.skip_value(inner)?;
                }
            }
            _ => return None,
        }
        Some(())
    }
}

/// Parse GGUF header metadata from the start of a file. `Ok(None)` means the bytes stop before
/// the architecture key (the caller may fetch more).
pub fn probe_gguf_metadata(bytes: &[u8]) -> Result<Option<GgufInfo>, String> {
    let mut cursor = Cursor { data: bytes, pos: 0 };
    let Some(magic) = cursor.take(4) else { return Ok(None) };
    if magic != b"GGUF" {
        if b"ggml".eq(magic) {
            return Err("Legacy GGML files are not supported; use a GGUF speech model".into());
        }
        return Err("The file is not a GGUF model".into());
    }
    let Some(version) = cursor.u32() else { return Ok(None) };
    if !(2..=3).contains(&version) {
        return Err(format!("Unsupported GGUF version {version}"));
    }
    let Some(_tensor_count) = cursor.u64() else { return Ok(None) };
    let Some(kv_count) = cursor.u64() else { return Ok(None) };
    let mut architecture: Option<String> = None;
    let mut name: Option<String> = None;
    for _ in 0..kv_count.min(4096) {
        let Some(key) = cursor.string() else { return Ok(architecture.map(|a| GgufInfo { architecture: a, name })) };
        let Some(kind) = cursor.u32() else { return Ok(architecture.map(|a| GgufInfo { architecture: a, name })) };
        if kind == 8 && (key == "general.architecture" || key == "general.name") {
            let Some(value) = cursor.string() else { return Ok(architecture.map(|a| GgufInfo { architecture: a, name })) };
            if key == "general.architecture" {
                architecture = Some(value);
            } else {
                name = Some(value);
            }
        } else if cursor.skip_value(kind).is_none() {
            return Ok(architecture.map(|a| GgufInfo { architecture: a, name }));
        }
        if architecture.is_some() && name.is_some() {
            break;
        }
    }
    match architecture {
        Some(architecture) => Ok(Some(GgufInfo { architecture, name })),
        None => Ok(None),
    }
}

/// Speech architectures the bundled transcribe.cpp loader accepts. Non-speech architectures
/// (VAD, speaker, diarization) and unrelated GGUF models are refused here and by the loader.
pub fn gguf_speech_architecture(architecture: &str) -> bool {
    matches!(
        architecture,
        "qwen3_asr"
            | "medasr"
            | "whisper"
            | "moonshine"
            | "moonshine_streaming"
            | "parakeet"
            | "canary"
            | "canary_qwen"
            | "cohere_asr"
            | "sensevoice"
            | "funasr_nano"
            | "gigaam"
            | "granite_speech"
            | "granite_speech_nar"
            | "granite_speech5_ctc"
            | "voxtral"
            | "voxtral_realtime"
            | "moss"
    )
}

async fn github_commit(
    client: &reqwest::Client,
    hosts: &RemoteHosts,
    owner: &str,
    repo: &str,
    reference: Option<&str>,
    cancel: &CancelToken,
) -> Result<String, String> {
    let reference = match reference {
        Some(r) => r.to_owned(),
        None => {
            let info: GhRepo = get_json(client, &join(&hosts.github_api, &["repos", owner, repo]), cancel).await?;
            info.default_branch
        }
    };
    let commit: GhCommit = get_json(client, &join(&hosts.github_api, &["repos", owner, repo, "commits", &reference]), cancel).await?;
    if commit.sha.len() < 7 || !commit.sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("GitHub returned no commit revision".into());
    }
    Ok(commit.sha)
}

async fn github_files(
    client: &reqwest::Client,
    hosts: &RemoteHosts,
    owner: &str,
    repo: &str,
    sha: &str,
    cancel: &CancelToken,
) -> Result<Vec<InputFile>, String> {
    let url = with_query(&join(&hosts.github_api, &["repos", owner, repo, "git", "trees", sha]), "recursive=1");
    let tree: GhTree = get_json(client, &url, cancel).await?;
    if tree.truncated {
        return Err("The repository tree is too large to list; link the model's folder instead".into());
    }
    let mut out = Vec::new();
    for entry in tree.tree {
        if entry.kind != "blob" {
            continue;
        }
        let rel = entry.path.clone();
        let Some(name) = file_name_from_path(&rel).map(str::to_owned) else { continue };
        let size = entry.size.unwrap_or(0);
        let raw = join(&hosts.github_raw, &[owner, repo, sha, &rel]);
        let identity = match entry.sha {
            Some(blob) => format!("github:{owner}/{repo}@{sha}:{rel}:{blob}"),
            None => format!("github:{owner}/{repo}@{sha}:{rel}"),
        };
        out.push(InputFile {
            rel: rel.clone(),
            name,
            size,
            origin: FileOrigin::Http(raw.clone()),
            expected_sha256: None,
            source_display: format!("{owner}/{repo}/{rel}"),
            identity,
        });
    }
    Ok(out)
}

async fn hf_commit(
    client: &reqwest::Client,
    hosts: &RemoteHosts,
    owner: &str,
    repo: &str,
    reference: Option<&str>,
    cancel: &CancelToken,
) -> Result<String, String> {
    let base = join(&hosts.huggingface, &["api", "models", owner, repo]);
    let url = match reference {
        None => base,
        Some(r) => join(&hosts.huggingface, &["api", "models", owner, repo, "revision", r]),
    };
    let model: HfModel = get_json(client, &url, cancel).await?;
    if model.sha.len() < 7 || !model.sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Hugging Face returned no commit revision".into());
    }
    Ok(model.sha)
}

async fn hf_files(client: &reqwest::Client, hosts: &RemoteHosts, owner: &str, repo: &str, sha: &str, cancel: &CancelToken) -> Result<Vec<InputFile>, String> {
    let url = with_query(&join(&hosts.huggingface, &["api", "models", owner, repo, "tree", sha]), "recursive=true");
    let entries: Vec<HfEntry> = get_json(client, &url, cancel).await?;
    let mut out = Vec::new();
    for entry in entries {
        if entry.kind != "file" {
            continue;
        }
        let rel = entry.path.clone();
        let Some(name) = file_name_from_path(&rel).map(str::to_owned) else { continue };
        let expected_sha256 =
            entry.lfs.as_ref().map(|lfs| lfs.oid.to_ascii_lowercase()).filter(|oid| oid.len() == 64 && oid.chars().all(|c| c.is_ascii_hexdigit()));
        let size = entry.size.or(entry.lfs.as_ref().map(|_| 0)).unwrap_or(0);
        let raw = join(&hosts.huggingface, &[owner, repo, "resolve", sha, &rel]);
        let identity = match &expected_sha256 {
            Some(oid) => format!("hf:{owner}/{repo}@{sha}:{rel}:{oid}"),
            None => format!("hf:{owner}/{repo}@{sha}:{rel}"),
        };
        out.push(InputFile {
            rel: rel.clone(),
            name,
            size,
            origin: FileOrigin::Http(raw),
            expected_sha256,
            source_display: format!("{owner}/{repo}/{rel}"),
            identity,
        });
    }
    Ok(out)
}

fn collect_local_dir(root: &Path) -> Result<Vec<InputFile>, String> {
    let root_real = std::fs::canonicalize(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let mut out = Vec::new();
    let mut stack = vec![(root_real.clone(), String::new())];
    let mut visited = 0usize;
    while let Some((dir, prefix)) = stack.pop() {
        let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in entries {
            visited += 1;
            if visited > 20_000 {
                return Err("The folder has too many files to list".into());
            }
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let meta = std::fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                let child = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
                stack.push((path, child));
            } else if meta.is_file() {
                let rel = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
                let identity = format!("local:{}", path.to_string_lossy());
                out.push(InputFile {
                    rel,
                    name,
                    size: meta.len(),
                    origin: FileOrigin::Local(path),
                    expected_sha256: None,
                    source_display: String::new(),
                    identity,
                });
            }
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(out)
}

fn local_siblings(path: &Path) -> Result<Vec<InputFile>, String> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let mut out = Vec::new();
    for entry in std::fs::read_dir(parent).map_err(|e| format!("{}: {e}", parent.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let p = entry.path();
        let meta = std::fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
        if !meta.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        out.push(InputFile {
            rel: name.clone(),
            name,
            size: meta.len(),
            origin: FileOrigin::Local(p),
            expected_sha256: None,
            source_display: String::new(),
            identity: String::new(),
        });
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(out)
}

/// Candidate built for one directory before public views and VAD dependencies are attached.
struct CandidateDraft {
    key: String,
    name: String,
    engines: Vec<Engine>,
    tier: Tier,
    capabilities: Vec<Capability>,
    languages: Vec<String>,
    description: String,
    terms: Option<ModelTerms>,
    markup: Markup,
    files: Vec<InputFile>,
    primary_rel: String,
}

fn engine_str(engine: Engine) -> String {
    engine.as_str().to_owned()
}

fn stem_of(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    for suffix in [".tzf.gz", ".tzf", ".gguf", ".onnx", ".onnx.gz", ".gz"] {
        if lower.ends_with(suffix) {
            return name[..name.len() - suffix.len()].to_owned();
        }
    }
    name.to_owned()
}

fn human_name(stem: &str) -> String {
    let stem = stem.trim();
    if stem.is_empty() { "Imported model".to_owned() } else { stem.to_owned() }
}

fn tinyasr_languages_hint(stem: &str) -> Vec<String> {
    // A hint only (codes in the file name like en-fa); real languages are read from the model
    // when it is installed.
    stem.split(['-', '_', '.']).filter(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_lowercase())).map(str::to_owned).collect()
}

fn offline_engine_from_names(dir: &str, name: &str) -> Vec<Engine> {
    let hay = format!("{dir}/{name}").to_ascii_lowercase();
    let sense = hay.contains("sensevoice") || hay.contains("sense_voice") || hay.contains("sense-voice") || hay.contains("sense");
    let para = hay.contains("paraformer");
    match (sense, para) {
        (true, false) => vec![Engine::SenseVoice],
        (false, true) => vec![Engine::Paraformer],
        _ => vec![Engine::SenseVoice, Engine::Paraformer],
    }
}

fn gguf_candidate(file: &InputFile, info: &GgufInfo) -> CandidateDraft {
    let arch = info.architecture.as_str();
    let stem = stem_of(&file.name);
    let display = info.name.clone().unwrap_or_else(|| human_name(&stem));
    let lower = format!("{}/{}", file.rel.to_ascii_lowercase(), info.name.clone().unwrap_or_default().to_ascii_lowercase());
    let is_med = arch == "medasr" || lower.contains("medasr");
    let (tier, languages, terms, markup, description) = if is_med {
        (
            Tier::Medical,
            vec!["en".to_owned()],
            Some(ModelTerms::HaiDef),
            Markup::MedAsr,
            "Google MedASR: English medical dictation; output needs review and must not be used for diagnosis; provided under Google HAI-DEF terms".to_owned(),
        )
    } else if arch == "qwen3_asr" {
        (
            Tier::Balanced,
            QWEN_LANGUAGES.iter().map(|s| (*s).to_owned()).collect(),
            None,
            Markup::None,
            "Qwen3-ASR GGUF speech model recognized by transcribe.cpp".to_owned(),
        )
    } else {
        (Tier::Light, Vec::new(), None, Markup::None, format!("Speech GGUF ({arch}) recognized by transcribe.cpp"))
    };
    CandidateDraft {
        key: file.rel.clone(),
        name: display,
        engines: vec![Engine::TranscribeCpp],
        tier,
        capabilities: vec![Capability::Offline],
        languages,
        description,
        terms,
        markup,
        files: vec![file.clone()],
        primary_rel: file.rel.clone(),
    }
}

/// Build candidates from files of one directory. `rejections` collects human-readable reasons for
/// files that looked like models but were not compatible.
async fn build_dir_candidates(
    dir: &str,
    files: &[InputFile],
    client: Option<&reqwest::Client>,
    cancel: &CancelToken,
    rejections: &mut Vec<String>,
) -> Vec<CandidateDraft> {
    let mut out = Vec::new();
    let mut consumed: Vec<String> = Vec::new();
    let by_name: BTreeMap<String, &InputFile> = files.iter().map(|f| (f.name.to_ascii_lowercase(), f)).collect();

    // TinyASR `.tzf`/`.tzf.gz`, one candidate per weight file.
    for file in files {
        if is_tz_model(&file.name) && !file.name.to_ascii_lowercase().starts_with("tinylid") && !file.name.to_ascii_lowercase().starts_with("tinypar") {
            let stem = stem_of(&file.name);
            out.push(CandidateDraft {
                key: file.rel.clone(),
                name: format!("TinyASR {}", human_name(&stem)),
                engines: vec![Engine::TinyAsr],
                tier: Tier::Light,
                capabilities: vec![Capability::Offline, Capability::Streaming],
                languages: tinyasr_languages_hint(&stem),
                description: "TinyASR offline speech model; language codes are read from the model after install".to_owned(),
                terms: None,
                markup: Markup::None,
                files: vec![file.clone()],
                primary_rel: file.rel.clone(),
            });
        }
    }

    // Zipformer streaming transducers: the complete set in one directory.
    let mut encoders: Vec<&InputFile> = files.iter().filter(|f| is_zipformer_part(&f.name, "encoder")).collect();
    encoders.sort_by_key(|f| (!f.name.to_ascii_lowercase().contains("int8"), f.name.clone()));
    let decoders: Vec<&InputFile> = files.iter().filter(|f| is_zipformer_part(&f.name, "decoder")).collect();
    let joiners: Vec<&InputFile> = files.iter().filter(|f| is_zipformer_part(&f.name, "joiner")).collect();
    let tokens = by_name.get("tokens.txt").copied();
    if !encoders.is_empty() || !decoders.is_empty() || !joiners.is_empty() {
        if let (Some(enc), Some(dec), Some(join), Some(tok)) = (encoders.first(), decoders.first(), joiners.first(), tokens) {
            let mut set = vec![(*enc).clone(), (*dec).clone(), (*join).clone(), tok.clone()];
            if let Some(bpe) = by_name.get("bpe.model") {
                set.push((*bpe).clone());
            }
            consumed.extend(set.iter().map(|f| f.name.to_ascii_lowercase()));
            let fallback_stem = stem_of(&enc.name);
            let base = dir.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or(&fallback_stem);
            out.push(CandidateDraft {
                key: enc.rel.clone(),
                name: format!("Zipformer {}", human_name(base)),
                engines: vec![Engine::ZipformerStreaming],
                tier: Tier::Streaming,
                capabilities: vec![Capability::Streaming],
                languages: vec!["zh".to_owned(), "en".to_owned()],
                description: "Streaming Zipformer preview model (sherpa-onnx OnlineRecognizer); selected independently from the dictation model".to_owned(),
                terms: None,
                markup: Markup::None,
                files: set,
                primary_rel: enc.rel.clone(),
            });
        } else {
            rejections.push(format!("{}: a Zipformer needs encoder, decoder, joiner and tokens.txt together", dir));
        }
    }

    // Offline ONNX recognition models with their matching tokens.txt.
    let mut onnx: Vec<&InputFile> =
        files.iter().filter(|f| is_onnx(&f.name) && !is_vad_file(&f.name) && !consumed.contains(&f.name.to_ascii_lowercase())).collect();
    onnx.sort_by(|a, b| a.name.cmp(&b.name));
    if !onnx.is_empty() {
        // Prefer the int8 export when several exports of the same model sit in one folder.
        if let Some(int8) = onnx.iter().find(|f| f.name.eq_ignore_ascii_case("model.int8.onnx")) {
            onnx = vec![*int8];
        } else if let Some(model) = onnx.iter().find(|f| f.name.eq_ignore_ascii_case("model.onnx")) {
            onnx = vec![*model];
        }
        if let Some(tok) = tokens {
            for model in onnx {
                let engines = offline_engine_from_names(dir, &model.name);
                let stem = stem_of(&model.name);
                let base_name = if stem.eq_ignore_ascii_case("model") {
                    dir.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or("ONNX model").to_owned()
                } else {
                    stem.clone()
                };
                let label = match engines.as_slice() {
                    [Engine::SenseVoice] => "SenseVoice",
                    [Engine::Paraformer] => "Paraformer",
                    _ => "SenseVoice / Paraformer (choose the family; the loader checks it on install)",
                };
                let languages = if engines.as_slice() == [Engine::SenseVoice] {
                    vec!["zh".into(), "en".into(), "ja".into(), "ko".into(), "yue".into()]
                } else {
                    vec!["zh".into(), "en".into()]
                };
                out.push(CandidateDraft {
                    key: model.rel.clone(),
                    name: format!("{label} {}", human_name(&base_name)),
                    engines,
                    tier: Tier::Light,
                    capabilities: vec![Capability::Offline],
                    languages,
                    description: format!("{label} ONNX model with tokens.txt; family checked with sherpa-onnx on install"),
                    terms: None,
                    markup: Markup::None,
                    files: vec![model.clone(), tok.clone()],
                    primary_rel: model.rel.clone(),
                });
            }
        } else {
            rejections.push(format!("{}: an ONNX model needs its tokens.txt in the same folder", dir));
        }
    }

    // GGUF speech models: inspect the header, never trust the extension alone.
    for file in files {
        if file.name.to_ascii_lowercase().ends_with(".gguf") {
            let info = match &file.origin {
                FileOrigin::Local(path) => {
                    let path = path.clone();
                    tokio::task::spawn_blocking(move || read_gguf_metadata_file(&path)).await.unwrap_or_else(|e| Err(e.to_string()))
                }
                FileOrigin::Http(url) => match client {
                    Some(client) => probe_http_gguf(client, url, cancel).await,
                    None => Err("no HTTP client for a remote GGUF".into()),
                },
            };
            match info {
                Ok(info) if gguf_speech_architecture(&info.architecture) => out.push(gguf_candidate(file, &info)),
                Ok(info) => {
                    rejections.push(format!("{}: GGUF architecture '{}' is not a speech model supported by transcribe.cpp", file.rel, info.architecture))
                }
                Err(e) => rejections.push(format!("{}: {e}", file.rel)),
            }
        }
    }
    out
}

fn valid_vad_local(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else { return false };
    let mut bytes = Vec::new();
    use std::io::Read as _;
    let reader: Box<dyn std::io::Read> =
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gz")) { Box::new(flate2::read::GzDecoder::new(file)) } else { Box::new(file) };
    if reader.take(16 * 1024 * 1024).read_to_end(&mut bytes).is_err() {
        return false;
    }
    tinyasr::Vad::from_onnx(&bytes).is_ok()
}

fn official_vad(hosts: &RemoteHosts) -> ResolvedFile {
    let (size, sha) = hosts.official_vad.clone().unwrap_or_else(|| (OFFICIAL_VAD_SIZE, OFFICIAL_VAD_SHA256.to_owned()));
    ResolvedFile {
        name: "silero_vad.onnx.gz".into(),
        size,
        dependency: true,
        origin: FileOrigin::Http(join(&hosts.github_raw, &[OFFICIAL_VAD_PATH.trim_start_matches('/')])),
        expected_sha256: Some(sha),
        source_display: "official TinyASR Silero VAD (github.com/dkaraush/tinyasr)".into(),
    }
}

fn attach_vad(draft: &mut CandidateDraft, all_inputs: &[InputFile], dir: &str, hosts: &RemoteHosts) -> ResolvedFile {
    // A valid Silero VAD in the same folder is used; otherwise the official pinned one is fetched.
    let mut candidate_vads: Vec<&InputFile> = all_inputs
        .iter()
        .filter(|f| parent_dir(&f.rel) == dir && (f.name.eq_ignore_ascii_case("silero_vad.onnx") || f.name.eq_ignore_ascii_case("silero_vad.onnx.gz")))
        .collect();
    candidate_vads.sort_by_key(|f| (!f.name.to_ascii_lowercase().ends_with(".onnx"), f.name.clone()));
    for vad in candidate_vads {
        match &vad.origin {
            FileOrigin::Local(path) => {
                if !valid_vad_local(path) {
                    continue;
                }
            }
            FileOrigin::Http(_) => {}
        }
        draft.files.push(vad.clone());
        return ResolvedFile {
            name: vad.name.clone(),
            size: vad.size,
            dependency: true,
            origin: vad.origin.clone(),
            expected_sha256: vad.expected_sha256.clone(),
            source_display: vad.source_display.clone(),
        };
    }
    // Official fallback: its filename is fixed and matches the TinyASR loader's lookup.
    if draft.files.iter().any(|f| is_tinyasr_vad(&f.name)) {
        // The folder had only an invalid local VAD; it was skipped and the official one is used.
    }
    official_vad(hosts)
}

fn finish_candidate(mut draft: CandidateDraft, all_inputs: &[InputFile], dir: &str, hosts: &RemoteHosts) -> ResolvedCandidate {
    let mut resolved_files: Vec<ResolvedFile> = draft
        .files
        .iter()
        .map(|f| ResolvedFile {
            name: f.name.clone(),
            size: f.size,
            dependency: false,
            origin: f.origin.clone(),
            expected_sha256: f.expected_sha256.clone(),
            source_display: if f.source_display.is_empty() { f.name.clone() } else { f.source_display.clone() },
        })
        .collect();
    let mut dependencies = Vec::new();
    if draft.engines == [Engine::TinyAsr] {
        let vad = attach_vad(&mut draft, all_inputs, dir, hosts);
        dependencies.push(PreviewDependency {
            name: vad.name.clone(),
            size_bytes: vad.size,
            source: vad.source_display.clone(),
            note: "Silero VAD v5/v6 needed by TinyASR".into(),
        });
        resolved_files.push(vad);
    }
    let total_bytes = resolved_files.iter().map(|f| f.size).sum();
    let public = SourceCandidate {
        key: draft.key,
        name: draft.name,
        engine: engine_str(draft.engines[0]),
        engine_options: if draft.engines.len() > 1 { draft.engines.iter().map(|e| engine_str(*e)).collect() } else { Vec::new() },
        tier: draft.tier.as_str().to_owned(),
        capabilities: draft.capabilities.iter().map(|c| c.as_str().to_owned()).collect(),
        languages: draft.languages,
        description: draft.description,
        files: draft
            .files
            .iter()
            .map(|f| PreviewFile {
                name: f.name.clone(),
                size_bytes: f.size,
                source: if f.source_display.is_empty() { f.name.clone() } else { f.source_display.clone() },
            })
            .collect(),
        dependencies,
        total_bytes,
        existing_id: None,
        terms: draft.terms.map(|kind| voltip_core::model_terms::ModelTermsView { kind, accepted: false }),
    };
    // Source identities dedup before any bytes are fetched, and cover only the candidate's
    // effective weight files (`is_effective`, as the content key): a dependency attached to
    // every candidate of a folder (a TinyASR folder's Silero VAD, pushed into `draft.files` by
    // `attach_vad` above) must not become part of each one's identity, or every sibling
    // matches every installed model through that one shared file. A local path is not stable
    // content: the person may replace the file at the same path, so local models are matched
    // by the content key computed after reading/copying their files instead.
    let identities = draft
        .files
        .iter()
        .filter(|f| !f.identity.is_empty() && !f.identity.starts_with("local:") && is_effective(draft.engines[0], &f.name))
        .map(|f| f.identity.clone())
        .collect();
    ResolvedCandidate {
        public,
        files: resolved_files,
        engines: draft.engines,
        terms: draft.terms,
        markup: draft.markup,
        identities,
        content_key: None,
        hashed: false,
    }
}

fn group_by_dir(files: &[InputFile]) -> BTreeMap<String, Vec<InputFile>> {
    let mut groups: BTreeMap<String, Vec<InputFile>> = BTreeMap::new();
    for file in files {
        groups.entry(parent_dir(&file.rel).to_owned()).or_default().push(file.clone());
    }
    groups
}

fn filter_prefix(files: Vec<InputFile>, prefix: &str) -> Vec<InputFile> {
    let prefix = prefix.trim_matches('/');
    if prefix.is_empty() {
        return files;
    }
    let lead = format!("{prefix}/");
    files
        .into_iter()
        .filter_map(|mut f| {
            let rel = f.rel.strip_prefix(&lead)?.to_owned();
            f.rel = rel;
            Some(f)
        })
        .collect()
}

fn local_file_from_path(path: &Path) -> Result<InputFile, String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a regular file", path.display()));
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or_else(|| "a local file needs a name".to_owned())?;
    if path_has_traversal(&name) {
        return Err("The file name is not valid".into());
    }
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let identity = format!("local:{}", canonical.to_string_lossy());
    Ok(InputFile {
        rel: name.clone(),
        name,
        size: meta.len(),
        origin: FileOrigin::Local(path.to_path_buf()),
        expected_sha256: None,
        source_display: String::new(),
        identity,
    })
}

/// Resolve a source into its preview and install candidates. `revision` pins a repository
/// source to the revision shown in the preview.
pub async fn resolve(
    client: &reqwest::Client,
    hosts: &RemoteHosts,
    source: &str,
    revision: Option<&str>,
    cancel: &CancelToken,
) -> Result<ResolvedSource, String> {
    if cancel.is_cancelled() {
        return Err("Cancelled".into());
    }
    let parsed = parse_source(source, hosts)?;
    let (kind, label, revision_out, inputs, filter, mut rejections) = match parsed {
        Parsed::Local(path) => {
            if path.is_dir() {
                let files = tokio::task::spawn_blocking({
                    let path = path.clone();
                    move || collect_local_dir(&path)
                })
                .await
                .map_err(|e| e.to_string())??;
                let mut files = files;
                for f in &mut files {
                    f.source_display = if f.source_display.is_empty() { f.rel.clone() } else { f.source_display.clone() };
                }
                let label = path.to_string_lossy().into_owned();
                (ModelSourceKind::LocalFolder, label, None, files, None, Vec::new())
            } else if path.is_file() {
                let siblings = tokio::task::spawn_blocking({
                    let path = path.clone();
                    move || local_siblings(&path)
                })
                .await
                .map_err(|e| e.to_string())??;
                let target = local_file_from_path(&path)?;
                let mut inputs = siblings;
                // Replace the sibling entry with the canonical target entry (same basename).
                if let Some(slot) = inputs.iter_mut().find(|f| f.name == target.name) {
                    *slot = target.clone();
                } else {
                    inputs.push(target.clone());
                }
                for f in &mut inputs {
                    f.source_display = f.rel.clone();
                }
                let label = path.to_string_lossy().into_owned();
                let filter = target.name.clone();
                (ModelSourceKind::LocalFile, label, None, inputs, Some(filter), Vec::new())
            } else {
                return Err(format!("Local path not found: {}", path.display()));
            }
        }
        Parsed::Github { owner, repo, reference, path, folder, raw } => {
            let pinned = match revision {
                Some(r) => r.to_owned(),
                None => github_commit(client, hosts, &owner, &repo, reference.as_deref(), cancel).await?,
            };
            let mut all = github_files(client, hosts, &owner, &repo, &pinned, cancel).await?;
            let folder_prefix = if folder { path.clone() } else { parent_dir(&path).to_owned() };
            let scoped = filter_prefix(all.clone(), &folder_prefix);
            let (kind, filter) = if folder {
                (ModelSourceKind::GithubFolder, None)
            } else {
                let Some(name) = file_name_from_path(&path).map(str::to_owned) else { return Err("The GitHub link names no file".into()) };
                let _ = &mut all;
                (if raw { ModelSourceKind::GithubRaw } else { ModelSourceKind::GithubFile }, Some(name))
            };
            let label = if folder {
                let suffix = if path.is_empty() || path == "/" { String::new() } else { format!("/{path}") };
                format!("{}/{}@{}{}", owner, repo, &pinned[..7.min(pinned.len())], suffix)
            } else {
                format!("{}/{}@{}/{}", owner, repo, &pinned[..7.min(pinned.len())], path)
            };
            (kind, label, Some(pinned), scoped, filter, Vec::new())
        }
        Parsed::HuggingFace { owner, repo, reference, path, folder } => {
            let pinned = match revision {
                Some(r) => r.to_owned(),
                None => hf_commit(client, hosts, &owner, &repo, reference.as_deref(), cancel).await?,
            };
            let all = hf_files(client, hosts, &owner, &repo, &pinned, cancel).await?;
            let folder_prefix = if folder { path.clone() } else { parent_dir(&path).to_owned() };
            let scoped = filter_prefix(all, &folder_prefix);
            let (kind, filter) = if folder {
                (ModelSourceKind::HuggingFaceFolder, None)
            } else {
                let Some(name) = file_name_from_path(&path).map(str::to_owned) else { return Err("The Hugging Face link names no file".into()) };
                (ModelSourceKind::HuggingFaceFile, Some(name))
            };
            let label = if folder {
                let suffix = if path.is_empty() || path == "/" { String::new() } else { format!("/{path}") };
                format!("{}/{}@{}{}", owner, repo, &pinned[..7.min(pinned.len())], suffix)
            } else {
                format!("{}/{}@{}/{}", owner, repo, &pinned[..7.min(pinned.len())], path)
            };
            (kind, label, Some(pinned), scoped, filter, Vec::new())
        }
        Parsed::Url(url) => {
            let raw = url.to_string();
            if raw.contains('#') {
                return Err("A file link must not have a fragment".into());
            }
            let name =
                url.path_segments().and_then(|mut s| s.rfind(|p| !p.is_empty())).map(str::to_owned).ok_or_else(|| "The link names no file".to_owned())?;
            if path_has_traversal(&name) {
                return Err("The link's file name is not valid".into());
            }
            let size = probe_http_size(client, &raw, cancel).await?;
            let input = InputFile {
                rel: name.clone(),
                name,
                size,
                origin: FileOrigin::Http(raw.clone()),
                expected_sha256: None,
                source_display: redact(&raw),
                // A plain URL is not pinned to immutable content: duplicates are matched by the
                // content key computed after the bytes are copied into staging.
                identity: String::new(),
            };
            let label = redact(&raw);
            let filter = input.name.clone();
            (ModelSourceKind::Url, label, None, vec![input], Some(filter), Vec::new())
        }
    };

    let groups = group_by_dir(&inputs);
    let mut drafts: Vec<CandidateDraft> = Vec::new();
    let mut drafts_all: Vec<(String, CandidateDraft)> = Vec::new();
    for (dir, files) in &groups {
        let built = build_dir_candidates(dir, files, Some(client), cancel, &mut rejections).await;
        for draft in built {
            drafts_all.push((dir.clone(), draft));
        }
    }
    if let Some(target) = &filter {
        let selected: Vec<(String, CandidateDraft)> = drafts_all
            .into_iter()
            .filter(|(_, d)| {
                (d.primary_rel == *target && d.files.iter().any(|f| f.name == *target))
                    || (is_onnx(target) && d.files.iter().any(|f| f.name == *target && is_onnx(&f.name)))
            })
            .collect();
        for (dir, draft) in selected {
            drafts.push(draft);
            let _ = dir;
        }
    } else {
        drafts = drafts_all.into_iter().map(|(_, d)| d).collect();
    }
    // Keep only candidates whose files are all valid simple names.
    drafts.retain(|d| d.files.iter().all(|f| !path_has_traversal(&f.name)));

    // Recompute groups by directory for VAD companion lookup: all inputs are available.
    let groups2 = group_by_dir(&inputs);
    let mut candidates = Vec::new();
    let mut used_public_keys = std::collections::BTreeSet::new();
    for draft in drafts {
        let dir = parent_dir(&draft.key).to_owned();
        let all_in_dir = groups2.get(&dir).map(Vec::as_slice).unwrap_or(&inputs);
        let mut cand = finish_candidate(draft, all_in_dir, &dir, hosts);
        // Disambiguate two candidates in different folders with the same relative name: keys
        // already carry their directory relative path, so they are unique.
        if !used_public_keys.insert(cand.public.key.clone()) {
            cand.public.key = format!("{}#{}", cand.public.key, candidates.len());
        }
        candidates.push(cand);
    }

    if candidates.is_empty() {
        let details = if rejections.is_empty() {
            "No compatible speech model was found at this source".to_owned()
        } else {
            format!("No compatible speech model was found at this source: {}", rejections.join("; "))
        };
        return Err(details);
    }
    if cancel.is_cancelled() {
        return Err("Cancelled".into());
    }
    let preview = ModelSourcePreview {
        source: source.to_owned(),
        kind,
        revision: revision_out,
        label,
        candidates: candidates.iter().map(|c| c.public.clone()).collect(),
    };
    Ok(ResolvedSource { preview, candidates })
}

/// Key of the local single file for a quick duplicate check: hashes its effective model file(s).
/// Returns `None` for multi-file models whose weights are not all known before copying.
pub fn local_candidate_hash(candidate: &ResolvedCandidate) -> Option<String> {
    if candidate.hashed {
        return candidate.content_key.clone();
    }
    None
}

/// Hash a local file's canonical content, used for duplicate detection of a local single-file
/// import. Blocking.
pub fn canonical_file_digest(path: &Path, engine: Engine) -> Result<String, String> {
    use sha2::{Digest as _, Sha256};
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let lower = path.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if engine == Engine::TinyAsr && lower.ends_with(".tzf.gz") {
        let mut reader = flate2::read::GzDecoder::new(file);
        let mut buf = [0u8; 65536];
        loop {
            let n = std::io::Read::read(&mut reader, &mut buf).map_err(|e| format!("{}: {e}", path.display()))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
    } else {
        let mut reader = std::io::BufReader::new(file);
        let mut buf = [0u8; 65536];
        loop {
            let n = std::io::Read::read(&mut reader, &mut buf).map_err(|e| format!("{}: {e}", path.display()))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Build a canonical content key from the effective weight files once they are on disk. Compressed
/// TinyASR weights are digested uncompressed so the same weight in `.tzf` and `.tzf.gz` matches;
/// companion files, VAD and tokens keep their raw digest.
pub fn content_key(engine: Engine, files: &[(String, String, PathBuf)]) -> String {
    use sha2::{Digest as _, Sha256};
    let mut parts: Vec<String> = Vec::new();
    for (name, digest, path) in files {
        if !is_effective(engine, name) {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        let digest = if engine == Engine::TinyAsr && lower.ends_with(".tzf.gz") {
            canonical_file_digest(path, engine).unwrap_or_else(|_| digest.clone())
        } else {
            digest.clone()
        };
        parts.push(digest);
    }
    parts.sort();
    let mut hasher = Sha256::new();
    hasher.update(engine.as_str().as_bytes());
    for part in parts {
        hasher.update(b"\n");
        hasher.update(part.as_bytes());
    }
    hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether a file is part of the effective model content used to recognise duplicates.
pub fn is_effective(engine: Engine, name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    match engine {
        Engine::TinyAsr => is_tz_model(&lower) && !lower.starts_with("tinylid") && !lower.starts_with("tinypar"),
        Engine::TranscribeCpp => lower.ends_with(".gguf"),
        Engine::SenseVoice | Engine::Paraformer => (lower.ends_with(".onnx") || lower == "tokens.txt") && !is_vad_file(&lower),
        Engine::ZipformerStreaming => {
            (is_zipformer_part(&lower, "encoder")
                || is_zipformer_part(&lower, "decoder")
                || is_zipformer_part(&lower, "joiner")
                || lower == "tokens.txt"
                || lower == "bpe.model")
                && !is_vad_file(&lower)
        }
        Engine::SileroVad => is_vad_file(&lower),
    }
}

/// Effective content key of an installed catalogue model from its known hashes (no file reads for
/// uncompressed files; compressed TinyASR files are digested from disk when present).
pub fn catalogue_content_key(model: &crate::model::Model, dir: &Path) -> String {
    use sha2::{Digest as _, Sha256};
    let mut parts: Vec<String> = Vec::new();
    for file in model.files() {
        if !is_effective(model.engine, &file.name) {
            continue;
        }
        let digest = if model.engine == Engine::TinyAsr && file.name.to_ascii_lowercase().ends_with(".tzf.gz") {
            let path = dir.join(&file.name);
            canonical_file_digest(&path, model.engine).unwrap_or_else(|_| file.sha256.clone())
        } else {
            file.sha256.clone()
        };
        parts.push(digest);
    }
    parts.sort();
    let mut hasher = Sha256::new();
    hasher.update(model.engine.as_str().as_bytes());
    for part in parts {
        hasher.update(b"\n");
        hasher.update(part.as_bytes());
    }
    hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Build a unique model id from a display name, avoiding catalogue and existing ids.
pub fn suggest_id(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut base: String =
        name.chars().flat_map(char::to_lowercase).map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>().trim_matches('-').to_owned();
    while base.contains("--") {
        base = base.replace("--", "-");
    }
    if base.len() > 48 {
        base.truncate(48);
        base = base.trim_end_matches('-').to_owned();
    }
    if base.is_empty() {
        base = "imported-model".into();
    }
    let mut id = base.clone();
    let mut n = 2u32;
    while taken(&id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// Build a [`ModelFileInfo`] list for a candidate with hashes (filled by the installer).
pub fn model_file_info(files: &[ResolvedFile], hashes: &[String]) -> Vec<ModelFileInfo> {
    files.iter().zip(hashes).map(|(f, sha)| ModelFileInfo { name: f.name.clone(), size: f.size, sha256: sha.clone(), dependency: f.dependency }).collect()
}

/// Public display summary of a source without secrets.
pub fn safe_source(source: &str) -> String {
    let trimmed = source.trim();
    if trimmed.contains("://") { redact(trimmed) } else { trimmed.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt as _;

    fn gguf_bytes(arch: &str, name: &str) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"GGUF");
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&0u64.to_le_bytes());
        b.extend_from_slice(&2u64.to_le_bytes());
        for (k, v) in [("general.architecture", arch), ("general.name", name)] {
            b.extend_from_slice(&(k.len() as u64).to_le_bytes());
            b.extend_from_slice(k.as_bytes());
            b.extend_from_slice(&8u32.to_le_bytes());
            b.extend_from_slice(&(v.len() as u64).to_le_bytes());
            b.extend_from_slice(v.as_bytes());
        }
        b
    }

    #[test]
    fn parses_urls_into_sources() {
        let hosts = RemoteHosts::default();
        assert!(matches!(parse_source("https://github.com/o/r", &hosts).unwrap(), Parsed::Github { folder: true, raw: false, .. }));
        assert!(
            matches!(parse_source("https://github.com/o/r/tree/main/models", &hosts).unwrap(), Parsed::Github { folder: true, path, .. } if path == "models")
        );
        assert!(
            matches!(parse_source("https://github.com/o/r/blob/abc/models/m.tzf.gz", &hosts).unwrap(), Parsed::Github { folder: false, path, .. } if path == "models/m.tzf.gz")
        );
        assert!(matches!(
            parse_source("https://raw.githubusercontent.com/o/r/main/models/m.tzf.gz", &hosts).unwrap(),
            Parsed::Github { folder: false, raw: true, .. }
        ));
        assert!(
            matches!(parse_source("https://huggingface.co/o/r/tree/main/sub", &hosts).unwrap(), Parsed::HuggingFace { folder: true, path, .. } if path == "sub")
        );
        assert!(matches!(parse_source("https://huggingface.co/o/r/blob/main/model.gguf", &hosts).unwrap(), Parsed::HuggingFace { folder: false, .. }));
        assert!(matches!(parse_source("https://example.test/model.gguf", &hosts).unwrap(), Parsed::Url(_)));
        assert!(parse_source("C:/no/such/path", &hosts).is_err());
        assert!(parse_source("https://user:pw@example.test/x.gguf", &hosts).is_err());
        assert_eq!(redact("https://h.test/a?token=secret#frag"), "https://h.test/a");
    }

    #[test]
    fn gguf_header_metadata_is_probed() {
        let bytes = gguf_bytes("qwen3_asr", "Qwen3-ASR test");
        assert_eq!(probe_gguf_metadata(&bytes).unwrap(), Some(GgufInfo { architecture: "qwen3_asr".into(), name: Some("Qwen3-ASR test".into()) }));
        assert!(probe_gguf_metadata(b"not gguf").is_err());
        assert_eq!(probe_gguf_metadata(b"").unwrap(), None);
        assert!(probe_gguf_metadata(&bytes[..12]).unwrap().is_none());
        assert!(gguf_speech_architecture("qwen3_asr") && gguf_speech_architecture("medasr"));
        assert!(!gguf_speech_architecture("llama") && !gguf_speech_architecture("silero_vad"));
    }

    #[test]
    fn ids_and_names_are_safe_and_unique() {
        let mut taken: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        assert_eq!(suggest_id("fa", |id| taken.contains(id)), "fa");
        taken.insert("fa".into());
        assert_eq!(suggest_id("fa", |id| taken.contains(id)), "fa-2");
        assert_eq!(suggest_id("مدل فارسی", |_| false), "imported-model");
        assert_eq!(suggest_id("Model With  Spaces!", |_| false), "model-with-spaces");
        assert_eq!(suggest_id("a/b\\c", |_| false), "a-b-c");
    }

    #[test]
    fn content_key_is_canonical_for_compressed_tinyasr() {
        let dir = tempfile::tempdir().unwrap();
        let raw = b"weights-data-12345";
        let tzf = dir.path().join("fa.tzf");
        std::fs::write(&tzf, raw).unwrap();
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut gz, raw).unwrap();
        let gz_bytes = gz.finish().unwrap();
        let gz_path = dir.path().join("fa.tzf.gz");
        std::fs::write(&gz_path, &gz_bytes).unwrap();
        let sha = |b: &[u8]| {
            use sha2::{Digest as _, Sha256};
            let d = Sha256::digest(b);
            d.iter().map(|x| format!("{x:02x}")).collect::<String>()
        };
        let k1 = content_key(Engine::TinyAsr, &[("fa.tzf".into(), sha(raw), tzf.clone())]);
        let k2 = content_key(Engine::TinyAsr, &[("fa.tzf.gz".into(), sha(&gz_bytes), gz_path.clone())]);
        assert_eq!(k1, k2);
        let k_with_vad = content_key(Engine::TinyAsr, &[("fa.tzf".into(), sha(raw), tzf), ("silero_vad.onnx".into(), sha(b"vad"), gz_path)]);
        assert_eq!(k1, k_with_vad);
    }

    #[tokio::test]
    async fn local_folder_groups_models_and_hides_auxiliary_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("fa.tzf"), b"tzf").unwrap();
        std::fs::write(dir.path().join("en-fa.tzf.gz"), [0x1f, 0x8b, 0x08, 0x00]).unwrap();
        std::fs::write(dir.path().join("silero_vad.onnx"), b"not a real vad").unwrap();
        std::fs::write(dir.path().join("tinylid.bin.gz"), b"lid").unwrap();
        std::fs::write(dir.path().join("tinypar.tpar.gz"), b"par").unwrap();
        std::fs::write(dir.path().join("README.md"), b"readme").unwrap();
        std::fs::write(dir.path().join("model.gguf"), gguf_bytes("qwen3_asr", "Qwen tiny")).unwrap();
        std::fs::write(dir.path().join("bad.gguf"), gguf_bytes("llama", "Chat")).unwrap();
        let client = reqwest::Client::new();
        let hosts = RemoteHosts::default();
        let resolved = resolve(&client, &hosts, &dir.path().to_string_lossy(), None, &CancelToken::new()).await.unwrap();
        let names: Vec<&str> = resolved.preview.candidates.iter().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"TinyASR fa"), "{names:?}");
        assert!(names.contains(&"TinyASR en-fa"), "{names:?}");
        assert!(names.iter().any(|n| n.contains("Qwen tiny")), "{names:?}");
        assert_eq!(names.len(), 3, "VAD, language ID, tinypar, README and the llama GGUF are not speech models: {names:?}");
        assert_eq!(resolved.preview.kind, ModelSourceKind::LocalFolder);
        // The invalid local VAD is skipped and the official VAD is the dependency.
        let fa = resolved.preview.candidates.iter().find(|c| c.name == "TinyASR fa").unwrap();
        assert_eq!(fa.dependencies.len(), 1);
        assert!(fa.dependencies[0].source.contains("official TinyASR"));
        assert_eq!(fa.total_bytes, 3 + OFFICIAL_VAD_SIZE);
    }

    #[tokio::test]
    async fn local_onnx_and_zipformer_group_companion_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("onnx-model")).unwrap();
        std::fs::write(dir.path().join("onnx-model/model.int8.onnx"), b"onnx").unwrap();
        std::fs::write(dir.path().join("onnx-model/model.onnx"), b"onnx-f32").unwrap();
        std::fs::write(dir.path().join("onnx-model/tokens.txt"), b"tok").unwrap();
        std::fs::write(dir.path().join("onnx-model/silero_vad.onnx"), b"vad").unwrap();
        std::fs::create_dir_all(dir.path().join("zip")).unwrap();
        std::fs::write(dir.path().join("zip/encoder.int8.onnx"), b"e").unwrap();
        std::fs::write(dir.path().join("zip/decoder.onnx"), b"d").unwrap();
        std::fs::write(dir.path().join("zip/joiner.int8.onnx"), b"j").unwrap();
        std::fs::write(dir.path().join("zip/tokens.txt"), b"tok").unwrap();
        std::fs::write(dir.path().join("zip/bpe.model"), b"bpe").unwrap();
        let client = reqwest::Client::new();
        let hosts = RemoteHosts::default();
        let resolved = resolve(&client, &hosts, &dir.path().to_string_lossy(), None, &CancelToken::new()).await.unwrap();
        assert_eq!(resolved.preview.candidates.len(), 2);
        let sense = resolved.preview.candidates.iter().find(|c| c.engine == "sense_voice").unwrap();
        assert_eq!(sense.files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["model.int8.onnx", "tokens.txt"]);
        assert_eq!(sense.engine_options, ["sense_voice", "paraformer"], "an unnamed ONNX family is offered as a choice");
        let zip = resolved.preview.candidates.iter().find(|c| c.engine == "zipformer_streaming").unwrap();
        assert_eq!(zip.files.len(), 5);
        assert_eq!(zip.capabilities, ["streaming"]);
    }

    #[tokio::test]
    async fn file_link_selects_only_its_candidate_and_finds_siblings() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("fa.tzf"), b"tzf").unwrap();
        std::fs::write(dir.path().join("other.tzf"), b"other").unwrap();
        // A real Silero VAD fixture is not in the repository tests; the official dependency is used.
        let client = reqwest::Client::new();
        let hosts = RemoteHosts::default();
        let path = dir.path().join("fa.tzf");
        let resolved = resolve(&client, &hosts, &path.to_string_lossy(), None, &CancelToken::new()).await.unwrap();
        assert_eq!(resolved.preview.candidates.len(), 1);
        assert_eq!(resolved.preview.candidates[0].name, "TinyASR fa");
        assert_eq!(resolved.preview.kind, ModelSourceKind::LocalFile);
    }

    #[tokio::test]
    async fn remote_github_folder_pins_revision_and_fetches_metadata() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        let sha = "0123456789abcdef0123456789abcdef01234567";
        Mock::given(method("GET"))
            .and(path("/repos/o/r/commits/main"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"sha": sha})))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(format!("/repos/o/r/git/trees/{sha}")))
            .and(wiremock::matchers::query_param("recursive", "1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "truncated": false,
                "tree": [
                    {"path": "models/fa.tzf.gz", "type": "blob", "size": 1234, "sha": "aaaa"},
                    {"path": "models/silero_vad.onnx.gz", "type": "blob", "size": 999, "sha": "bbbb"},
                    {"path": "README.md", "type": "blob", "size": 10, "sha": "cccc"}
                ]
            })))
            .mount(&server)
            .await;
        let base = server.uri();
        let hosts = RemoteHosts::from_base(&base).unwrap();
        let source = format!("{base}/o/r/tree/main/models");
        let client = reqwest::Client::new();
        let resolved = resolve(&client, &hosts, &source, None, &CancelToken::new()).await.unwrap();
        assert_eq!(resolved.preview.kind, ModelSourceKind::GithubFolder);
        assert_eq!(resolved.preview.revision.as_deref(), Some(sha));
        assert_eq!(resolved.preview.candidates.len(), 1);
        let c = &resolved.preview.candidates[0];
        assert_eq!(c.name, "TinyASR fa");
        assert_eq!(c.total_bytes, 1234 + 999);
        // The folder's VAD is used when present (not the official fallback).
        assert_eq!(c.dependencies[0].size_bytes, 999);
        let cand = &resolved.candidates[0];
        assert!(cand.files.iter().any(|f| matches!(&f.origin, FileOrigin::Http(u) if u.contains(sha) && u.ends_with("/models/fa.tzf.gz"))));
    }

    /// Regression (2026-12-28, real-user log 10:13–10:21): after installing `fa.tzf.gz` from a
    /// GitHub models folder, every other candidate in the same folder was marked already
    /// installed and installing it returned the first model instead. Evidence on disk: the
    /// installed record's identities were the fa weight's **and** the folder's shared
    /// `silero_vad.onnx.gz` (attached to every TinyASR candidate as a dependency), so the
    /// any-overlap dedup matched every sibling on the VAD identity alone. Source identities
    /// must cover only the candidate's effective weight files — never a dependency.
    #[tokio::test]
    async fn regression_sibling_tinyasr_candidates_sharing_a_vad_have_disjoint_identities() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        let sha = "0123456789abcdef0123456789abcdef01234567";
        Mock::given(method("GET"))
            .and(path("/repos/o/r/commits/main"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"sha": sha})))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(format!("/repos/o/r/git/trees/{sha}")))
            .and(wiremock::matchers::query_param("recursive", "1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "truncated": false,
                "tree": [
                    {"path": "models/fa.tzf.gz", "type": "blob", "size": 1234, "sha": "aaaa"},
                    {"path": "models/en-fa.tzf.gz", "type": "blob", "size": 2345, "sha": "dddd"},
                    {"path": "models/silero_vad.onnx.gz", "type": "blob", "size": 999, "sha": "bbbb"}
                ]
            })))
            .mount(&server)
            .await;
        let base = server.uri();
        let hosts = RemoteHosts::from_base(&base).unwrap();
        let source = format!("{base}/o/r/tree/main/models");
        let client = reqwest::Client::new();
        let resolved = resolve(&client, &hosts, &source, None, &CancelToken::new()).await.unwrap();
        assert_eq!(resolved.candidates.len(), 2);
        let fa = resolved.candidates.iter().find(|c| c.public.name == "TinyASR fa").unwrap();
        let en_fa = resolved.candidates.iter().find(|c| c.public.name == "TinyASR en-fa").unwrap();
        // The shared VAD is still each candidate's dependency…
        assert_eq!(fa.public.dependencies.len(), 1);
        assert_eq!(en_fa.public.dependencies.len(), 1);
        // …but it is not part of either candidate's source identity, so the siblings cannot
        // dedup against each other (or against a model installed from this folder) through it.
        assert_eq!(fa.identities.len(), 1, "{:?}", fa.identities);
        assert_eq!(en_fa.identities.len(), 1, "{:?}", en_fa.identities);
        assert!(fa.identities[0].contains("fa.tzf.gz") && !fa.identities[0].contains("en-fa"), "{:?}", fa.identities);
        assert!(en_fa.identities[0].contains("en-fa.tzf.gz"), "{:?}", en_fa.identities);
        assert!(fa.identities.iter().all(|id| !id.contains("silero")), "{:?}", fa.identities);
        assert!(en_fa.identities.iter().all(|id| !id.contains("silero")), "{:?}", en_fa.identities);
    }

    #[tokio::test]
    async fn remote_http_file_size_and_gguf_probe_use_metadata_only() {
        use wiremock::matchers::{header, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        let body = gguf_bytes("qwen3_asr", "Remote Qwen");
        Mock::given(method("GET"))
            .and(path("/model.gguf"))
            .and(header("range", "bytes=0-0"))
            .respond_with(ResponseTemplate::new(206).insert_header("content-range", format!("bytes 0-0/{}", body.len())).set_body_bytes(&body[..1]))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/model.gguf"))
            .and(header("range", "bytes=0-65535"))
            .respond_with(
                ResponseTemplate::new(206).insert_header("content-range", format!("bytes 0-{}/{}", body.len() - 1, body.len())).set_body_bytes(body.clone()),
            )
            .mount(&server)
            .await;
        let base = server.uri();
        let hosts = RemoteHosts::default();
        let client = reqwest::Client::new();
        let resolved = resolve(&client, &hosts, &format!("{base}/model.gguf"), None, &CancelToken::new()).await.unwrap();
        assert_eq!(resolved.preview.candidates.len(), 1);
        assert_eq!(resolved.preview.candidates[0].name, "Remote Qwen");
        assert_eq!(resolved.preview.candidates[0].total_bytes, body.len() as u64);
    }

    #[test]
    fn helper_content_key_matches_catalogue_helper() {
        let model = crate::model::Model::from(crate::entry("tinyasr-en-fa").unwrap());
        let dir = tempfile::tempdir().unwrap();
        let key = catalogue_content_key(&model, dir.path());
        assert_eq!(key.len(), 64);
        assert!(!is_effective(Engine::TinyAsr, "silero_vad.onnx.gz"));
        assert!(is_effective(Engine::TinyAsr, "fa.tzf.gz"));
    }

    #[allow(dead_code)]
    async fn write_file(path: &Path, bytes: &[u8]) {
        let mut f = tokio::fs::File::create(path).await.unwrap();
        f.write_all(bytes).await.unwrap();
    }
}
