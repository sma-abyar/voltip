//! Owned model descriptions used by the library, the loaders and the transcriber.
//!
//! The built-in catalogue stays a static table ([`crate::catalogue::ModelEntry`]); models a user
//! imports are ordinary owned values ([`Model`]) described by versioned metadata next to their
//! files (`import.json`). Lookups go through one shared path so the UI, the CLI and the engine see
//! the same library.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::catalogue::{Capability, Engine, Markup, ModelEntry, ModelTerms, Tier};

/// Version of `import.json`; another version is read as an unknown model.
pub const IMPORT_VERSION: u32 = 1;
/// Metadata written into an imported model's directory once it was verified and validated.
pub const IMPORT_METADATA_FILE: &str = "import.json";

/// One file of an owned model description.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelFileInfo {
    /// File name inside the model directory.
    pub name: String,
    /// Exact size in bytes.
    pub size: u64,
    /// Lower-case hex sha256 of the file.
    pub sha256: String,
    /// Whether the file is a dependency rather than the model's own weights.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dependency: bool,
}

/// Where an imported model came from, recorded with its content key for duplicate detection.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportOrigin {
    /// The user-supplied source, with credentials and query strings removed.
    #[serde(default)]
    pub source: String,
    /// The pinned revision of a repository source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    /// Stable identities of the files (for example `github:owner/repo@sha:path`), used to find
    /// an installed model when the same link is introduced again.
    #[serde(default)]
    pub identities: Vec<String>,
}

/// The versioned metadata of a model imported from a link or a local path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportRecord {
    /// [`IMPORT_VERSION`].
    pub version: u32,
    /// Model id (its directory name).
    pub id: String,
    /// Display name.
    pub name: String,
    /// Recogniser family.
    pub engine: Engine,
    /// Product tier.
    pub tier: Tier,
    /// Capabilities.
    pub capabilities: Vec<Capability>,
    /// ISO language codes; read from the model when TinyASR loads it.
    pub languages: Vec<String>,
    /// One line for the card.
    pub description: String,
    /// Source label the About pane credits (`owner/name` or a local label).
    pub repo: String,
    /// The files with their verified hashes.
    pub files: Vec<ModelFileInfo>,
    /// Fingerprint of the effective weight content, independent of file names and source.
    pub content_key: String,
    /// Where it came from.
    pub origin: ImportOrigin,
    /// Unix time in seconds when imported.
    pub imported_at: u64,
    /// Whether the model writes non-word markup (MedASR).
    #[serde(default)]
    pub markup: Markup,
    /// Terms the model comes under (MedASR), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terms: Option<ModelTerms>,
}

impl ImportRecord {
    /// The model described by this record.
    pub fn model(&self) -> Model {
        let max_piece = match self.engine {
            Engine::ZipformerStreaming | Engine::SileroVad => Duration::ZERO,
            Engine::TinyAsr | Engine::TranscribeCpp | Engine::SenseVoice | Engine::Paraformer => Duration::from_secs(30),
        };
        Model {
            id: self.id.clone(),
            name: self.name.clone(),
            engine: self.engine,
            tier: self.tier,
            capabilities: self.capabilities.clone(),
            languages: self.languages.clone(),
            description: self.description.clone(),
            recommended: false,
            repo: self.repo.clone(),
            max_piece,
            terms: self.terms,
            markup: self.markup,
            files: self.files.clone(),
            imported: true,
        }
    }
}

/// An owned model description: a catalogue entry converted, or an imported model read from disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    /// Model id (directory name).
    pub id: String,
    /// Display name.
    pub name: String,
    /// Recogniser family.
    pub engine: Engine,
    /// Product tier.
    pub tier: Tier,
    /// Capabilities.
    pub capabilities: Vec<Capability>,
    /// ISO language codes.
    pub languages: Vec<String>,
    /// One line for the card.
    pub description: String,
    /// Catalogue default.
    pub recommended: bool,
    /// Repository/source label.
    pub repo: String,
    /// Longest audio one recognition is given.
    pub max_piece: Duration,
    /// Terms beyond the licence.
    pub terms: Option<ModelTerms>,
    /// Markup conversion.
    pub markup: Markup,
    /// Files, primary first.
    pub files: Vec<ModelFileInfo>,
    /// Imported from a user source rather than the bundled catalogue.
    pub imported: bool,
}

impl From<&ModelEntry> for Model {
    fn from(entry: &ModelEntry) -> Self {
        Self {
            id: entry.id.to_owned(),
            name: entry.name.to_owned(),
            engine: entry.engine,
            tier: entry.tier,
            capabilities: entry.capabilities.to_vec(),
            languages: entry.languages.iter().map(|l| (*l).to_owned()).collect(),
            description: entry.description.to_owned(),
            recommended: entry.recommended,
            repo: entry.repo.to_owned(),
            max_piece: entry.max_piece,
            terms: entry.terms,
            markup: entry.markup,
            files: entry
                .files()
                .iter()
                .map(|f| ModelFileInfo {
                    name: f.name.to_owned(),
                    size: f.size,
                    sha256: f.sha256.to_owned(),
                    dependency: entry.is_vad() || is_tinyasr_vad(f.name),
                })
                .collect(),
            imported: false,
        }
    }
}

/// Whether a file name is a Silero VAD companion file of a TinyASR model.
pub fn is_tinyasr_vad(name: &str) -> bool {
    name.eq_ignore_ascii_case("silero_vad.onnx") || name.eq_ignore_ascii_case("silero_vad.onnx.gz")
}

/// Whether a file name is a Silero VAD file of any version.
pub fn is_vad_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("silero_vad") && (lower.ends_with(".onnx") || lower.ends_with(".onnx.gz"))
}

impl Model {
    /// Every file, primary first.
    pub fn files(&self) -> &[ModelFileInfo] {
        &self.files
    }

    /// The file called `name`.
    pub fn file(&self, name: &str) -> Option<&ModelFileInfo> {
        self.files.iter().find(|f| f.name == name)
    }

    /// Bytes on disk once installed.
    pub fn size_bytes(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// Whether the model previews (`capabilities` names [`Capability::Streaming`]).
    pub fn is_streaming(&self) -> bool {
        self.capabilities.contains(&Capability::Streaming)
    }

    /// Whether the entry is the voice activity detector.
    pub fn is_vad(&self) -> bool {
        self.capabilities.contains(&Capability::Vad)
    }

    /// The file of the model's own primary weights for the engine, when present.
    pub fn primary_file(&self) -> Option<&ModelFileInfo> {
        match self.engine {
            Engine::TinyAsr => self.files.iter().find(|f| is_tz_model(&f.name)),
            Engine::TranscribeCpp => self.files.iter().find(|f| f.name.to_ascii_lowercase().ends_with(".gguf")),
            Engine::SenseVoice | Engine::Paraformer => self.files.iter().find(|f| is_onnx(&f.name) && !f.dependency),
            Engine::ZipformerStreaming => self.files.iter().find(|f| is_zipformer_part(&f.name, "encoder")),
            Engine::SileroVad => self.files.iter().find(|f| is_vad_file(&f.name)),
        }
    }

    /// Read an imported model's descriptor from `dir`. `Ok(None)` when `dir` has no import
    /// metadata or its version is unknown; a malformed record is an error.
    pub fn read_imported(dir: &Path) -> Result<Option<Model>, String> {
        let path = dir.join(IMPORT_METADATA_FILE);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let record: ImportRecord = serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        if record.version != IMPORT_VERSION {
            return Ok(None);
        }
        if record.id.is_empty() || record.id != dir.file_name().and_then(|n| n.to_str()).unwrap_or_default() {
            return Ok(None);
        }
        Ok(Some(record.model()))
    }

    /// The import record of a model read from disk.
    pub fn read_record(dir: &Path) -> Result<Option<ImportRecord>, String> {
        let path = dir.join(IMPORT_METADATA_FILE);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let record: ImportRecord = serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        if record.version != IMPORT_VERSION {
            return Ok(None);
        }
        Ok(Some(record))
    }
}

/// `.tzf` or `.tzf.gz`.
pub fn is_tz_model(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".tzf") || lower.ends_with(".tzf.gz")
}

/// Any `.onnx` file.
pub fn is_onnx(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".onnx")
}

/// One part of a Zipformer transducer by role.
pub fn is_zipformer_part(name: &str, role: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with(role) && lower.ends_with(".onnx")
}

impl std::fmt::Display for Model {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_entries_convert_to_owned_models() {
        for entry in crate::catalogue::CATALOGUE {
            let model = Model::from(entry);
            assert_eq!(model.id, entry.id);
            assert_eq!(model.engine, entry.engine);
            assert_eq!(model.tier, entry.tier);
            assert_eq!(model.files.len(), entry.files().len());
            assert_eq!(model.size_bytes(), entry.size_bytes());
            assert!(!model.imported);
            assert_eq!(model.is_streaming(), entry.is_streaming());
            assert_eq!(model.is_vad(), entry.is_vad());
            assert!(model.primary_file().is_some(), "{}", entry.id);
        }
    }

    #[test]
    fn file_name_classifiers() {
        assert!(is_tz_model("fa.tzf") && is_tz_model("fa.TZF.GZ"));
        assert!(!is_tz_model("fa.tzf.part"));
        assert!(is_onnx("model.int8.onnx") && !is_onnx("tokens.txt"));
        assert!(is_zipformer_part("encoder.int8.onnx", "encoder"));
        assert!(!is_zipformer_part("decoder.onnx", "encoder"));
        assert!(is_tinyasr_vad("silero_vad.onnx.gz") && is_vad_file("silero_vad.onnx"));
    }
}
