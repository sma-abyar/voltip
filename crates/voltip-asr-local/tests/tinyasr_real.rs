//! Real CPU model smoke/latency check (no microphone or GUI assertions).
//! VOLTIP_TINY_MODEL_DIR contains the exact catalogue files; optional
//! VOLTIP_TINY_MODEL_ID selects the entry (default tinyasr-en-fa).
//! VOLTIP_TINY_WAV is an optional public/licensed 16 kHz WAV. For the stream test,
//! use speech with a pause of at least 1.3 seconds before EOF.
//! cargo test -p voltip-asr-local --test tinyasr_real -- --ignored --nocapture
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::time::Instant;
use voltip_asr_local::{Abort, Compute, DefaultLoader, Model, RecognizerLoader, entry};

#[test]
#[ignore = "requires explicitly downloaded native TinyASR model"]
fn native_cpu_load_and_whole_recording() {
    let dir = PathBuf::from(std::env::var("VOLTIP_TINY_MODEL_DIR").expect("VOLTIP_TINY_MODEL_DIR"));
    let id = std::env::var("VOLTIP_TINY_MODEL_ID").unwrap_or_else(|_| "tinyasr-en-fa".into());
    let entry = entry(&id).expect("catalogue id");
    let started = Instant::now();
    let mut recognizer = DefaultLoader.load(&Model::from(entry), &dir, None, &Compute::default()).unwrap();
    println!("model={} cold_load_ms={} backend={}", id, started.elapsed().as_millis(), recognizer.backend());
    assert_eq!(recognizer.backend(), "CPU");
    let (audio, rate) = if let Ok(wav) = std::env::var("VOLTIP_TINY_WAV") {
        voltip_asr_local::decode_wav(&std::fs::read(wav).unwrap()).unwrap()
    } else {
        (vec![0.0; 32_000], 16_000)
    };
    let started = Instant::now();
    let result = recognizer.transcribe(rate, &audio, &Abort::new()).unwrap();
    println!("infer_ms={} audio_ms={} chars={}", started.elapsed().as_millis(), audio.len() * 1000 / rate as usize, result.chars().count());
    if std::env::var_os("VOLTIP_TINY_WAV").is_none() {
        assert!(result.trim().is_empty(), "silence: {result}");
    }
    let abort = Abort::new();
    abort.abort();
    assert!(recognizer.transcribe(rate, &audio, &abort).is_err());
}

#[tokio::test]
#[ignore = "requires VOLTIP_TINY_MODEL_DIR and a public/licensed VOLTIP_TINY_WAV"]
// Regression evidence: the real-model test under concurrent CPU compilation produced
// partials but no commit before finish in default and low-CPU modes; the native
// 1.2-second VAD pause policy must commit without stopping microphone capture.
async fn regression_native_stream_commits_before_finish_reuses_model_and_cancels() {
    use std::sync::Arc;
    use voltip_asr_local::{LocalTranscriber, ModelStore};
    use voltip_core::dictation::{StreamEvent, Transcriber};
    let source = PathBuf::from(std::env::var("VOLTIP_TINY_MODEL_DIR").expect("model directory"));
    let id = std::env::var("VOLTIP_TINY_MODEL_ID").unwrap_or_else(|_| "tinyasr-en-fa".into());
    let entry = entry(&id).expect("catalogue id");
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join(&id);
    std::fs::create_dir_all(&dir).unwrap();
    for file in entry.files() {
        std::fs::copy(source.join(file.name), dir.join(file.name)).unwrap();
    }
    // Uses the real store's size/hash verification instead of fabricating an installed manifest.
    ModelStore::new(root.path()).import(&id, Arc::new(|_| {})).await.unwrap();
    let t = LocalTranscriber::new(root.path()).select(&id).with_threads(2);
    let wav = std::fs::read(std::env::var("VOLTIP_TINY_WAV").expect("VOLTIP_TINY_WAV")).unwrap();
    let (audio, rate) = voltip_asr_local::decode_wav(&wav).unwrap();
    assert_eq!(rate, 16_000);
    let service = t.streaming(&[]).expect("native streaming service");
    let start = Instant::now();
    let mut session = service.open(None).unwrap();
    println!("adapter cold_open_ms={}", start.elapsed().as_millis());
    let mut partials = 0;
    let mut max_feed = std::time::Duration::ZERO;
    let mut endpoints = Vec::new();
    for chunk in audio.chunks(1600) {
        let started = Instant::now();
        session.feed(chunk);
        max_feed = max_feed.max(started.elapsed());
        loop {
            match session.poll() {
                StreamEvent::Partial { current } if !current.is_empty() => partials += 1,
                StreamEvent::Endpoint { text, .. } => endpoints.push(text),
                StreamEvent::Error(e) => panic!("stream error: {e}"),
                StreamEvent::Idle => break,
                _ => {}
            }
        }
    }
    println!("slowest feed {max_feed:?}");
    assert!(partials > 0, "speech must produce partial updates");
    assert!(!endpoints.is_empty(), "the recording must commit text before finish");
    let fin = session.finish().unwrap();
    assert!(fin.tail.is_empty());
    assert!(fin.committed.windows(2).all(|pair| pair[0].start_ms <= pair[1].start_ms));
    assert!(fin.committed.len() >= endpoints.len());
    for (seen, committed) in endpoints.iter().zip(&fin.committed) {
        assert_eq!(seen, &committed.text);
    }
    assert_eq!(t.loaded().as_deref(), Some(id.as_str()));
    let warm = Instant::now();
    let cancelled = service.open(None).unwrap();
    println!("adapter warm_open_us={}", warm.elapsed().as_micros());
    drop(cancelled);
    let empty = service.open(None).unwrap().finish().unwrap();
    assert!(empty.committed.is_empty() && empty.tail.is_empty());
    t.unload();
    assert!(t.loaded().is_none());
}
