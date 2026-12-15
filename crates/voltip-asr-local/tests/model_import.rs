#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Adding models from links and local paths: metadata-only preview, pinned revisions, staged
//! install with validation and checksums, duplicate detection, cancellation, disk-space refusal,
//! and moving a library that contains imported models. Uses fake validators and fixtures; no
//! internet or real model weights are needed.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use parking_lot::Mutex;
use sha2::{Digest as _, Sha256};
use voltip_asr_local::source::{RemoteHosts, content_key};
use voltip_asr_local::store::{DefaultValidator, FreeSpace, ModelValidator};
use voltip_asr_local::{CATALOGUE, IMPORT_METADATA_FILE, MANIFEST_FILE, ModelStore, StoreError};
use voltip_core::{CancelToken, ModelInstallState, ModelSourceInstall, ModelSourceKind, ProgressSink};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn sha(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn gz(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut encoder, data).unwrap();
    encoder.finish().unwrap()
}

struct FakeValidator {
    calls: AtomicUsize,
}

impl FakeValidator {
    fn new() -> Self {
        Self { calls: AtomicUsize::new(0) }
    }
}

impl ModelValidator for FakeValidator {
    fn validate(&self, model: &voltip_asr_local::Model, dir: &Path) -> Result<Option<Vec<String>>, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if model.name.to_ascii_lowercase().contains("bad") {
            return Err("test validator refused the model".into());
        }
        for file in model.files() {
            let bytes = std::fs::read(dir.join(&file.name)).map_err(|e| e.to_string())?;
            if bytes.windows(3).any(|w| w == b"bad") {
                return Err(format!("test validator refused {}", file.name));
            }
        }
        Ok((model.engine == voltip_asr_local::Engine::TinyAsr).then(|| vec!["fa".into(), "en".into()]))
    }
}

fn store(root: &Path, hosts: RemoteHosts) -> ModelStore {
    ModelStore::with_sources(root, CATALOGUE, Vec::new()).with_remote_hosts(hosts).with_import_validator(Arc::new(FakeValidator::new()))
}

fn sink() -> (ProgressSink, Arc<Mutex<Vec<ModelInstallState>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s = seen.clone();
    (Arc::new(move |state| s.lock().push(state)), seen)
}

/// Serve the official TinyASR VAD path with small fake bytes whose size/sha are configured on
/// the test hosts.
async fn serve_official_vad(server: &MockServer, bytes: Vec<u8>) -> RemoteHosts {
    Mock::given(method("GET"))
        .and(path("/dkaraush/tinyasr/70ba462fabf7683f1da0252f8223a94396aca4f6/models/silero_vad.onnx.gz"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(bytes.clone()))
        .mount(server)
        .await;
    let mut hosts = RemoteHosts::from_base(&server.uri()).unwrap();
    // The mock's web and API hosts share one base; keep generic URLs from matching GitHub web.
    hosts.github_web = reqwest::Url::parse("https://github.invalid").unwrap();
    hosts.github_api = reqwest::Url::parse("https://api.github.invalid").unwrap();
    hosts.huggingface = reqwest::Url::parse("https://hf.invalid").unwrap();
    hosts.official_vad = Some((bytes.len() as u64, sha(&bytes)));
    hosts
}

fn write_source(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(&path, bytes).unwrap();
    path
}

#[tokio::test]
async fn local_tinyasr_file_installs_with_official_vad_languages_and_dedup() {
    let server = MockServer::start().await;
    let hosts = serve_official_vad(&server, b"fake official vad".to_vec()).await;
    let root = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    let weight = gz(b"TZF model weights");
    let path = write_source(source.path(), "fa.tzf.gz", &weight);
    let st = store(root.path(), hosts);

    let preview = st.preview_source(&path.to_string_lossy(), CancelToken::new()).await.unwrap();
    assert_eq!(preview.kind, ModelSourceKind::LocalFile);
    assert_eq!(preview.candidates.len(), 1);
    let candidate = &preview.candidates[0];
    assert_eq!(candidate.engine, "tiny_asr");
    assert_eq!(candidate.dependencies.len(), 1);
    assert!(candidate.dependencies[0].source.contains("official TinyASR"));
    assert!(candidate.existing_id.is_none());

    let (progress, seen) = sink();
    let installed = st
        .install_source(
            ModelSourceInstall { source: path.to_string_lossy().into_owned(), candidate: candidate.key.clone(), engine: None, revision: None },
            progress,
            CancelToken::new(),
        )
        .await
        .unwrap();
    let ModelInstallState::Installed { path: installed_dir, installed_at } = &installed else { panic!("not installed: {installed:?}") };
    assert!(*installed_at > 1_700_000_000);
    assert_eq!(std::fs::read(&path).unwrap(), weight, "the user's source file is never changed");
    let states = seen.lock().clone();
    assert!(states.iter().any(|s| matches!(s, ModelInstallState::Downloading { file, .. } if file == "fa.tzf.gz")));
    assert!(states.iter().any(|s| matches!(s, ModelInstallState::Downloading { file, .. } if file == "silero_vad.onnx.gz")));
    assert!(states.iter().any(|s| matches!(s, ModelInstallState::Verifying)));

    let id = Path::new(installed_dir).file_name().unwrap().to_str().unwrap().to_owned();
    assert_eq!(id, "tinyasr-fa");
    assert!(root.path().join(&id).join(MANIFEST_FILE).is_file());
    assert!(root.path().join(&id).join(IMPORT_METADATA_FILE).is_file());
    let scan = st.scan();
    let model = scan.iter().find(|m| m.id == id).unwrap();
    assert_eq!(model.engine, "tiny_asr");
    assert_eq!(model.tier, "light");
    assert_eq!(model.languages, ["fa", "en"], "languages read by the engine validator");
    assert_eq!(model.state, installed);
    assert!(model.capabilities.contains(&"streaming".to_owned()));
    assert!(st.find_model(&id).is_ok());
    assert!(st.install_state(&id).unwrap().is_installed());

    // The same content under another local name is found in the preview and recognised as a
    // duplicate at install; no second card or folder appears.
    let copy = write_source(source.path(), "copy-of-fa.tzf.gz", &weight);
    let preview2 = st.preview_source(&copy.to_string_lossy(), CancelToken::new()).await.unwrap();
    assert_eq!(preview2.candidates[0].existing_id.as_deref(), Some(id.as_str()));
    let (progress, _) = sink();
    let again = st
        .install_source(
            ModelSourceInstall { source: copy.to_string_lossy().into_owned(), candidate: "copy-of-fa.tzf.gz".into(), engine: None, revision: None },
            progress,
            CancelToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(again, installed, "the existing installed model is returned");
    assert_eq!(st.imported_models().len(), 1);
    assert_eq!(std::fs::read(&copy).unwrap(), weight);

    // Replacing the file at the same local path with different content is not a duplicate: the
    // path is not treated as a stable identity, and the new content gets its own model.
    let changed = write_source(source.path(), "fa.tzf.gz", &gz(b"other TZF weights"));
    let changed_preview = st.preview_source(&path.to_string_lossy(), CancelToken::new()).await.unwrap();
    assert!(changed_preview.candidates[0].existing_id.is_none());
    let (progress, _) = sink();
    let second = st
        .install_source(
            ModelSourceInstall { source: changed.to_string_lossy().into_owned(), candidate: "fa.tzf.gz".into(), engine: None, revision: None },
            progress,
            CancelToken::new(),
        )
        .await
        .unwrap();
    let ModelInstallState::Installed { path: second_dir, .. } = second else { panic!() };
    assert_ne!(second_dir.as_str(), installed_dir.as_str(), "changed local content is a new imported model");
    assert_eq!(st.imported_models().len(), 2);
    assert_eq!(std::fs::read(&changed).unwrap(), gz(b"other TZF weights"));
}

#[tokio::test]
async fn persian_folder_with_spaces_two_same_names_and_move_keep_imported_models() {
    let server = MockServer::start().await;
    let hosts = serve_official_vad(&server, b"fake official vad".to_vec()).await;
    let root = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    let folder = source.path().join("مدل های فارسی");
    let a = gz(b"first tzf weights");
    let b = gz(b"second tzf weights");
    write_source(&folder.join("پوشه اول"), "model.tzf.gz", &a);
    write_source(&folder.join("پوشه دوم"), "model.tzf.gz", &b);
    let st = store(root.path(), hosts.clone());

    let preview = st.preview_source(&folder.to_string_lossy(), CancelToken::new()).await.unwrap();
    assert_eq!(preview.kind, ModelSourceKind::LocalFolder);
    assert_eq!(preview.candidates.len(), 2, "two folders with the same file name are two candidates");
    assert_ne!(preview.candidates[0].key, preview.candidates[1].key);
    let mut ids = Vec::new();
    for candidate in &preview.candidates {
        let (progress, _) = sink();
        let installed = st
            .install_source(
                ModelSourceInstall { source: folder.to_string_lossy().into_owned(), candidate: candidate.key.clone(), engine: None, revision: None },
                progress,
                CancelToken::new(),
            )
            .await
            .unwrap();
        let ModelInstallState::Installed { path, .. } = installed else { panic!() };
        ids.push(Path::new(&path).file_name().unwrap().to_str().unwrap().to_owned());
    }
    ids.sort();
    assert_eq!(ids, ["tinyasr-model", "tinyasr-model-2"]);
    assert_eq!(std::fs::read(folder.join("پوشه اول/model.tzf.gz")).unwrap(), a);
    assert_eq!(std::fs::read(folder.join("پوشه دوم/model.tzf.gz")).unwrap(), b);

    // Relocate the library: imported models move along and are found again with the same ids.
    let target = tempfile::tempdir().unwrap();
    let target_path = target.path().to_path_buf();
    let store = st.clone();
    let moved = tokio::task::spawn_blocking(move || store.move_to(&target_path, &|_, _| {}, &CancelToken::new(), &|_, _| Ok(()))).await.unwrap().unwrap();
    assert!(moved.is_empty());
    let moved_store = st;
    let ids2: Vec<String> = moved_store.imported_models().into_iter().map(|m| m.id).collect();
    assert_eq!(ids2, ["tinyasr-model", "tinyasr-model-2"]);
    assert!(moved_store.find_model("tinyasr-model").is_ok());
    assert!(target.path().join("tinyasr-model").join(IMPORT_METADATA_FILE).is_file());
    assert!(!root.path().join("tinyasr-model").exists());
}

#[tokio::test]
async fn invalid_model_fails_validation_and_leaves_library_and_staging_clean() {
    let server = MockServer::start().await;
    let hosts = serve_official_vad(&server, b"fake official vad".to_vec()).await;
    let root = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    let good = write_source(source.path(), "good.tzf.gz", &gz(b"good weights"));
    let st = store(root.path(), hosts.clone());
    let preview = st.preview_source(&good.to_string_lossy(), CancelToken::new()).await.unwrap();
    let (progress, _) = sink();
    st.install_source(
        ModelSourceInstall { source: good.to_string_lossy().into_owned(), candidate: preview.candidates[0].key.clone(), engine: None, revision: None },
        progress,
        CancelToken::new(),
    )
    .await
    .unwrap();
    let before = st.scan();

    let bad = write_source(source.path(), "bad.tzf.gz", &gz(b"bad weights"));
    let preview = st.preview_source(&bad.to_string_lossy(), CancelToken::new()).await.unwrap();
    let (progress, _) = sink();
    let error = st
        .install_source(
            ModelSourceInstall { source: bad.to_string_lossy().into_owned(), candidate: preview.candidates[0].key.clone(), engine: None, revision: None },
            progress,
            CancelToken::new(),
        )
        .await
        .unwrap_err();
    assert!(error.to_string().contains("模型验证失败"), "{error}");
    assert_eq!(st.scan(), before, "the previous library is untouched");
    assert_eq!(st.imported_models().len(), 1);
    let staging = root.path().join(".voltip-imports");
    if staging.exists() {
        assert_eq!(std::fs::read_dir(&staging).unwrap().count(), 0, "the staging folder is removed on failure");
    }
    assert_eq!(std::fs::read(&bad).unwrap(), gz(b"bad weights"));
}

#[tokio::test]
async fn space_cancel_and_corrupt_download_fail_without_publishing() {
    let server = MockServer::start().await;
    let root = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    let file = write_source(source.path(), "fa.tzf.gz", &gz(b"some weights"));
    let hosts = RemoteHosts::default();

    // Not enough free space: refused before any fetch.
    let small = ModelStore::with_sources(root.path(), CATALOGUE, Vec::new())
        .with_remote_hosts(hosts.clone())
        .with_import_validator(Arc::new(FakeValidator::new()))
        .with_free_space(FreeSpace::fixed(10));
    let preview = small.preview_source(&file.to_string_lossy(), CancelToken::new()).await.unwrap();
    let (progress, seen) = sink();
    let error = small
        .install_source(
            ModelSourceInstall { source: file.to_string_lossy().into_owned(), candidate: preview.candidates[0].key.clone(), engine: None, revision: None },
            progress,
            CancelToken::new(),
        )
        .await
        .unwrap_err();
    assert!(matches!(error, StoreError::NoSpace { .. }), "{error}");
    assert!(seen.lock().is_empty());
    assert!(small.imported_models().is_empty());

    // Cancelled before starting: nothing fetched or published.
    let st = store(root.path(), hosts.clone());
    let cancel = CancelToken::new();
    cancel.cancel();
    let error = st
        .install_source(
            ModelSourceInstall { source: file.to_string_lossy().into_owned(), candidate: "fa.tzf.gz".into(), engine: None, revision: None },
            Arc::new(|_| {}),
            cancel,
        )
        .await
        .unwrap_err();
    assert_eq!(error, StoreError::Cancelled);
    assert!(st.imported_models().is_empty());

    // A truncated remote download (server promises more bytes than it sends) fails cleanly.
    let body = gz(b"remote weights");
    Mock::given(method("GET"))
        .and(path("/models/fa.tzf.gz"))
        .respond_with(
            ResponseTemplate::new(206).insert_header("content-range", format!("bytes 0-{}/{}", body.len() + 10, body.len() + 11)).set_body_bytes(body.clone()),
        )
        .mount(&server)
        .await;
    let source_url = format!("{}/models/fa.tzf.gz", server.uri());
    let error = st
        .install_source(
            ModelSourceInstall { source: source_url, candidate: "fa.tzf.gz".into(), engine: None, revision: None },
            Arc::new(|_| {}),
            CancelToken::new(),
        )
        .await
        .unwrap_err();
    assert!(matches!(error, StoreError::Download(_)), "{error}");
    assert!(st.imported_models().is_empty());
}

#[tokio::test]
async fn remote_github_folder_pins_revision_downloads_and_raw_link_finds_installed() {
    let server = MockServer::start().await;
    let vad = b"official fake vad".to_vec();
    let weight = gz(b"github tzf weight");
    let commit = "0123456789abcdef0123456789abcdef01234567";
    Mock::given(method("GET"))
        .and(path("/repos/o/r/commits/main"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "sha": commit })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/repos/o/r/commits/{commit}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "sha": commit })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/repos/o/r/git/trees/{commit}")))
        .and(wiremock::matchers::query_param("recursive", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "truncated": false,
            "tree": [
                { "path": "models/fa.tzf.gz", "type": "blob", "size": weight.len(), "sha": "aaaa" },
                { "path": "models/silero_vad.onnx.gz", "type": "blob", "size": vad.len(), "sha": "bbbb" },
                { "path": "models/tinylid.bin.gz", "type": "blob", "size": 10, "sha": "cccc" }
            ]
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/o/r/{commit}/models/fa.tzf.gz")))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(weight.clone()))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/o/r/{commit}/models/silero_vad.onnx.gz")))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vad.clone()))
        .mount(&server)
        .await;
    let mut hosts = RemoteHosts::from_base(&server.uri()).unwrap();
    hosts.official_vad = Some((vad.len() as u64, sha(&vad)));
    let root = tempfile::tempdir().unwrap();
    let st = store(root.path(), hosts);

    let folder = format!("{}/o/r/tree/main/models", server.uri());
    let preview = st.preview_source(&folder, CancelToken::new()).await.unwrap();
    assert_eq!(preview.kind, ModelSourceKind::GithubFolder);
    assert_eq!(preview.revision.as_deref(), Some(commit));
    assert_eq!(preview.candidates.len(), 1, "language identification is not a speech model");
    let candidate = &preview.candidates[0];
    assert_eq!(candidate.name, "TinyASR fa");
    assert_eq!(candidate.dependencies[0].name, "silero_vad.onnx.gz");

    let (progress, _) = sink();
    let installed = st
        .install_source(
            ModelSourceInstall { source: folder.clone(), candidate: candidate.key.clone(), engine: None, revision: preview.revision.clone() },
            progress,
            CancelToken::new(),
        )
        .await
        .unwrap();
    let ModelInstallState::Installed { path: installed_path, .. } = installed.clone() else { panic!() };
    let id = Path::new(&installed_path).file_name().unwrap().to_str().unwrap().to_owned();

    // The raw link for the same file at the same commit resolves to the same candidate and finds
    // the installed model without another copy.
    let raw = format!("{}/o/r/{commit}/models/fa.tzf.gz", server.uri());
    let raw_preview = st.preview_source(&raw, CancelToken::new()).await.unwrap();
    assert_eq!(raw_preview.kind, ModelSourceKind::GithubRaw);
    assert_eq!(raw_preview.candidates[0].existing_id.as_deref(), Some(id.as_str()));
    assert_eq!(st.scan().iter().filter(|m| m.id == id).count(), 1);
}

#[tokio::test]
async fn onnx_and_zipformer_families_install_and_reject_incompatible_files() {
    let server = MockServer::start().await;
    let hosts = RemoteHosts::from_base(&server.uri()).unwrap();
    let root = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    let st = store(root.path(), hosts);

    // SenseVoice / Paraformer pair in an ambiguous folder name.
    let sense = source.path().join("onnx-model");
    std::fs::create_dir_all(&sense).unwrap();
    std::fs::write(sense.join("model.int8.onnx"), b"onnx bytes").unwrap();
    std::fs::write(sense.join("tokens.txt"), b"tokens").unwrap();
    let preview = st.preview_source(&sense.to_string_lossy(), CancelToken::new()).await.unwrap();
    let candidate = &preview.candidates[0];
    assert_eq!(candidate.engine, "sense_voice");
    assert_eq!(candidate.engine_options, ["sense_voice", "paraformer"]);
    assert_eq!(candidate.files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["model.int8.onnx", "tokens.txt"]);

    // Install choosing Paraformer explicitly.
    let (progress, _) = sink();
    let installed = st
        .install_source(
            ModelSourceInstall {
                source: sense.to_string_lossy().into_owned(),
                candidate: candidate.key.clone(),
                engine: Some("paraformer".into()),
                revision: None,
            },
            progress,
            CancelToken::new(),
        )
        .await
        .unwrap();
    let ModelInstallState::Installed { path, .. } = installed else { panic!() };
    let id = Path::new(&path).file_name().unwrap().to_str().unwrap().to_owned();
    let card = st.scan().into_iter().find(|m| m.id == id).unwrap();
    assert_eq!(card.engine, "paraformer");
    assert_eq!(card.languages, ["zh", "en"]);

    // Zipformer needs the complete set; an ONNX model without tokens is rejected.
    let zip = source.path().join("zipformer");
    std::fs::create_dir_all(&zip).unwrap();
    std::fs::write(zip.join("encoder.int8.onnx"), b"enc").unwrap();
    std::fs::write(zip.join("decoder.onnx"), b"dec").unwrap();
    std::fs::write(zip.join("joiner.int8.onnx"), b"joi").unwrap();
    std::fs::write(zip.join("tokens.txt"), b"tok").unwrap();
    std::fs::write(zip.join("bpe.model"), b"bpe").unwrap();
    let preview = st.preview_source(&zip.to_string_lossy(), CancelToken::new()).await.unwrap();
    let candidate = &preview.candidates[0];
    assert_eq!(candidate.engine, "zipformer_streaming");
    assert_eq!(candidate.capabilities, ["streaming"]);
    assert_eq!(candidate.files.len(), 5);
    let (progress, _) = sink();
    let installed = st
        .install_source(
            ModelSourceInstall { source: zip.to_string_lossy().into_owned(), candidate: candidate.key.clone(), engine: None, revision: None },
            progress,
            CancelToken::new(),
        )
        .await
        .unwrap();
    assert!(matches!(installed, ModelInstallState::Installed { .. }));

    let only_onnx = source.path().join("no-tokens");
    std::fs::create_dir_all(&only_onnx).unwrap();
    std::fs::write(only_onnx.join("model.onnx"), b"onnx").unwrap();
    let error = st.preview_source(&only_onnx.to_string_lossy(), CancelToken::new()).await.unwrap_err();
    assert!(error.contains("tokens.txt"), "{error}");
}

#[tokio::test]
async fn install_and_move_are_mutually_exclusive_and_move_wins_when_running() {
    let server = MockServer::start().await;
    let body = gz(b"slow model");
    Mock::given(method("GET"))
        .and(path("/m.tzf.gz"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(body.clone()).set_delay(Duration::from_millis(300)))
        .mount(&server)
        .await;
    let hosts = serve_official_vad(&server, b"vad".to_vec()).await;
    let root = tempfile::tempdir().unwrap();
    let st = store(root.path(), hosts);
    let target = tempfile::tempdir().unwrap();
    let url = format!("{}/m.tzf.gz", server.uri());
    let install_store = st.clone();
    let install = tokio::spawn(async move {
        install_store
            .install_source(
                ModelSourceInstall { source: url, candidate: "m.tzf.gz".into(), engine: None, revision: None },
                Arc::new(|_| {}),
                CancelToken::new(),
            )
            .await
    });
    // Wait until the install holds the library slot.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let store = st.clone();
        let to = target.path().to_path_buf();
        let blocked = tokio::task::spawn_blocking(move || store.move_to(&to, &|_, _| {}, &CancelToken::new(), &|_, _| Ok(()))).await.unwrap();
        if matches!(blocked, Err(StoreError::Busy(_))) {
            break;
        }
        if tokio::time::Instant::now() > deadline {
            panic!("install never held the library slot");
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    install.await.unwrap().unwrap();
    assert_eq!(st.imported_models().len(), 1);
}

#[test]
fn validator_trait_and_default_are_exported() {
    let _: fn() -> Arc<dyn ModelValidator> = || Arc::new(DefaultValidator);
    let hosts: RemoteHosts = RemoteHosts::default();
    assert!(hosts.official_vad.is_none());
    let _ = content_key(voltip_asr_local::Engine::TinyAsr, &[]);
}
