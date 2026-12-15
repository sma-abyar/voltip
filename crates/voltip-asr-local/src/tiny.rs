//! Native TinyASR adapter. Sessions stay on an owning worker because TinyASR's
//! borrowed Session contains a non-Send clock callback. No self-references or unsafe code.

use std::collections::VecDeque;
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, mpsc};

use tinyasr::{Event, Files, Models as AsrModels, Options, Session, Transcription, Vad, VadState, Word};
use voltip_core::dictation::{DictationError, Segment, StreamEvent, StreamFinal, StreamingSession};
use voltip_core::providers::ProviderId;

use crate::compute::Compute;
use crate::model::{Model, is_tinyasr_vad, is_tz_model};
use crate::transcriber::{Abort, RecognizeError, Recognizer, RecognizerLoader, default_threads};

// Limit decompression before handing untrusted imported bytes to the model parser.
const MAX_MODEL_BYTES: u64 = 512 * 1024 * 1024;
const VAD_FRAME: usize = 512;
// Same trailing-pause policy as the existing local streaming adapter: 1.2 s.
const PAUSE_SAMPLES: usize = 16_000 * 6 / 5;

struct Models {
    asr: AsrModels,
    vad: Vad,
}

fn bytes(path: &Path) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let reader: Box<dyn Read> = if path.extension().is_some_and(|s| s == "gz") { Box::new(flate2::read::GzDecoder::new(file)) } else { Box::new(file) };
    let mut out = Vec::new();
    reader.take(MAX_MODEL_BYTES + 1).read_to_end(&mut out).map_err(|e| e.to_string())?;
    if out.len() as u64 > MAX_MODEL_BYTES {
        return Err("TinyASR model exceeds 512 MiB".into());
    }
    Ok(out)
}

fn load(entry: &Model, dir: &Path, threads: usize) -> Result<Arc<Models>, String> {
    let asr = entry.files().iter().find(|f| is_tz_model(&f.name)).ok_or_else(|| format!("{}: missing TZF model", entry.id))?;
    let vad = entry.files().iter().find(|f| is_tinyasr_vad(&f.name)).ok_or_else(|| format!("{}: missing TinyASR VAD v5/v6", entry.id))?;
    let (asr, vad) = (bytes(&dir.join(&asr.name))?, bytes(&dir.join(&vad.name))?);
    let mut models = AsrModels::load(Files { asr: &asr, vad: &vad }).map_err(|e| format!("{}: {e}", entry.id))?;
    models.set_threads(threads.max(1));
    // The decoder's internal VAD is private. This state tracks pauses across session resets.
    let detector = Vad::from_onnx(&vad).map_err(|e| format!("{}: {e}", entry.id))?;
    Ok(Arc::new(Models { asr: models, vad: detector }))
}

/// Languages named by a TinyASR model file: read by opening the model with the real loader.
pub(crate) fn model_languages(entry: &Model, dir: &Path) -> Result<Vec<String>, String> {
    let models = load(entry, dir, 1)?;
    Ok(models.asr.langs().into_iter().map(str::to_owned).collect())
}

fn text(words: &[Word]) -> String {
    let mut out = String::new();
    for word in words {
        if word.text.is_empty() {
            continue;
        }
        if !out.is_empty() && !word.join {
            out.push(' ');
        }
        out.push_str(&word.text);
    }
    out
}

/// Whole-recording loader; Voltip's existing pool owns the loaded model.
#[derive(Debug)]
pub(crate) struct TinyLoader;

struct TinyRecognizer {
    models: Arc<Models>,
    name: String,
}

impl RecognizerLoader for TinyLoader {
    fn load(&self, entry: &Model, dir: &Path, _language: Option<&str>, compute: &Compute) -> Result<Box<dyn Recognizer>, String> {
        Ok(Box::new(TinyRecognizer { models: load(entry, dir, compute.threads_or(default_threads()))?, name: entry.name.clone() }))
    }
}

impl Recognizer for TinyRecognizer {
    fn open_stream(&self) -> Result<Box<dyn StreamingSession>, DictationError> {
        let models = self.models.clone();
        let (send, requests) = mpsc::sync_channel(1);
        let (replies, receive) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("voltip-tinyasr".into())
            .spawn(move || {
                // Created and dropped on this worker; the model outlives its borrowed Session.
                // No paragraph model: Event::Replace must never rewrite already inserted text.
                let options = || Options { low_cpu: true, ..Options::default() };
                let mut session = Session::new(&models.asr, &[], options());
                let mut vad_state = VadState::new();
                let mut pause = Pause::default();
                let mut pending = Vec::new();
                let mut processed = 0u64;
                let mut offset = 0.0f32;
                while let Ok(request) = requests.recv() {
                    let mut events = Vec::new();
                    let finished = match request {
                        Request::Feed(audio) => {
                            pending.extend(audio);
                            let ready = pending.len() / VAD_FRAME * VAD_FRAME;
                            for frame in pending.as_chunks::<VAD_FRAME>().0 {
                                events.extend(shift(session.push(frame), offset));
                                processed += VAD_FRAME as u64;
                                if pause.observe(models.vad.chunk(&mut vad_state, frame)) {
                                    // The semantic end-of-turn head may defer a sentence indefinitely.
                                    // A real 1.2 s VAD pause still commits it while capture remains open.
                                    // finish emits only words not already committed by this Session.
                                    events.extend(shift(session.finish(), offset));
                                    offset = processed as f32 / tinyasr::SAMPLE_RATE as f32;
                                    session = Session::new(&models.asr, &[], options());
                                }
                            }
                            pending.drain(..ready);
                            false
                        }
                        Request::Finish => {
                            if !pending.is_empty() {
                                events.extend(shift(session.push(&pending), offset));
                            }
                            events.extend(shift(session.finish(), offset));
                            true
                        }
                    };
                    if replies.send(events).is_err() || finished {
                        break;
                    }
                }
            })
            .map_err(|e| DictationError::Asr(format!("TinyASR worker: {e}")))?;
        Ok(Box::new(Live { send: Some(send), receive, output: Output::default(), model: self.name.clone(), failed: None }))
    }

    fn transcribe(&mut self, rate: u32, samples: &[f32], abort: &Abort) -> Result<String, RecognizeError> {
        if abort.is_aborted() {
            return Err(RecognizeError::cancelled("cancelled"));
        }
        let audio = crate::gguf::resample_to_model_rate(samples, rate).map_err(RecognizeError::other)?;
        let mut words = Vec::new();
        for piece in Transcription::new(&self.models.asr, &audio, &[], tinyasr::DEFAULT_BEAM) {
            if abort.is_aborted() {
                return Err(RecognizeError::cancelled("cancelled"));
            }
            words.extend(piece);
        }
        Ok(text(&words))
    }
}

// Keep VAD state continuous across utterances, but arm each endpoint only after speech.
#[derive(Default)]
struct Pause {
    voiced: bool,
    heard: bool,
    quiet: usize,
}

impl Pause {
    fn observe(&mut self, probability: f32) -> bool {
        self.voiced = probability > 0.5 || (self.voiced && probability > 0.35);
        if self.voiced {
            self.heard = true;
            self.quiet = 0;
        } else if self.heard {
            self.quiet += VAD_FRAME;
            if self.quiet >= PAUSE_SAMPLES {
                self.heard = false;
                self.quiet = 0;
                return true;
            }
        }
        false
    }
}

fn shift(mut events: Vec<Event>, offset: f32) -> Vec<Event> {
    for event in &mut events {
        if let Event::Commit(words) = event {
            for word in words {
                word.start += offset;
                word.end += offset;
            }
        }
    }
    events
}

enum Request {
    Feed(Vec<f32>),
    Finish,
}

#[derive(Default)]
struct Output {
    pending: VecDeque<StreamEvent>,
    committed: Vec<Segment>,
    partial: String,
}

impl Output {
    fn accept(&mut self, events: Vec<Event>) -> Result<(), String> {
        for event in events {
            match event {
                Event::Commit(words) if !words.is_empty() => {
                    let value = text(&words);
                    if value.is_empty() {
                        continue;
                    }
                    let start_ms = (words[0].start.max(0.0) * 1000.0) as u64;
                    let end_ms = words.last().map_or(start_ms, |w| (w.end.max(0.0) * 1000.0) as u64).max(start_ms);
                    self.committed.push(Segment { text: value.clone(), refined: None, start_ms, end_ms });
                    self.pending.push_back(StreamEvent::Endpoint { text: value, start_ms, end_ms });
                    self.partial.clear();
                }
                Event::Partial { mut open, tail } => {
                    open.extend(tail);
                    let value = text(&open);
                    if value != self.partial {
                        self.partial = value.clone();
                        self.pending.push_back(StreamEvent::Partial { current: value });
                    }
                }
                Event::Replace(_) => return Err("TinyASR attempted to replace committed text".into()),
                Event::Commit(_) | Event::Language(_) | Event::Eou { .. } => {}
            }
        }
        Ok(())
    }
}

struct Live {
    send: Option<mpsc::SyncSender<Request>>,
    receive: mpsc::Receiver<Vec<Event>>,
    output: Output,
    model: String,
    failed: Option<String>,
}

impl Live {
    fn request(&mut self, request: Request) -> Result<(), String> {
        self.send.as_ref().ok_or("TinyASR session closed")?.send(request).map_err(|_| "TinyASR worker stopped".to_owned())?;
        let events = self.receive.recv().map_err(|_| "TinyASR worker failed".to_owned())?;
        self.output.accept(events)
    }
}

impl StreamingSession for Live {
    fn feed(&mut self, pcm16k: &[f32]) {
        if self.failed.is_none() && !pcm16k.is_empty() {
            if pcm16k.iter().any(|s| !s.is_finite()) {
                self.failed = Some("TinyASR received non-finite audio".into());
            } else if let Err(e) = self.request(Request::Feed(pcm16k.to_vec())) {
                self.failed = Some(e);
            }
        }
    }
    fn poll(&mut self) -> StreamEvent {
        if let Some(error) = self.failed.take() {
            self.send.take();
            return StreamEvent::Error(error);
        }
        self.output.pending.pop_front().unwrap_or(StreamEvent::Idle)
    }
    fn finish(mut self: Box<Self>) -> Result<StreamFinal, DictationError> {
        if let Some(error) = self.failed.take() {
            return Err(DictationError::Asr(error));
        }
        self.request(Request::Finish).map_err(DictationError::Asr)?;
        self.send.take();
        Ok(StreamFinal {
            committed: std::mem::take(&mut self.output.committed),
            tail: String::new(),
            model: Some(self.model.clone()),
            provider: Some(ProviderId::Local),
            glossary_sent: Some(false),
            ..StreamFinal::default()
        })
    }
    fn model(&self) -> Option<String> {
        Some(self.model.clone())
    }
    fn served(&self) -> (Option<ProviderId>, Option<voltip_core::dictation::SwitchReason>) {
        (Some(ProviderId::Local), None)
    }
    fn glossary_sent(&self) -> Option<bool> {
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    #[test]
    fn missing_and_invalid_models_fail_to_load() {
        let dir = tempfile::tempdir().unwrap();
        let entry = Model::from(crate::entry("tinyasr-en-fa").unwrap());
        use voltip_core::dictation::Transcriber;
        let t = crate::LocalTranscriber::new(dir.path());
        assert!(t.streaming(&[]).is_none());
        assert!(t.select(&entry.id).streaming(&[]).unwrap().open(None).is_err());
        assert!(load(&entry, dir.path(), 1).is_err());
        for file in entry.files() {
            std::fs::write(dir.path().join(&file.name), b"invalid").unwrap();
        }
        assert!(load(&entry, dir.path(), 1).is_err());
    }

    #[test]
    fn invalid_audio_and_worker_shutdown_surface_as_errors() {
        for sample in [f32::NAN, 0.0] {
            let (send, _) = mpsc::sync_channel(1);
            let (_, receive) = mpsc::sync_channel(1);
            let mut session = Box::new(Live { send: Some(send), receive, output: Output::default(), model: "test".into(), failed: None });
            session.feed(&[sample]);
            assert!(matches!(session.poll(), StreamEvent::Error(_)));
            assert!(session.finish().is_err());
        }
    }

    #[test]
    fn regression_a_pause_commits_once_without_ending_capture() {
        // Real-model regression: partials were produced but the 14.466 s public sample
        // reached finish without any endpoint. Its native VAD contains a 1.248 s pause.
        let mut pause = Pause::default();
        for _ in 0..100 {
            assert!(!pause.observe(0.0));
        }
        assert!(!pause.observe(0.9));
        for _ in 0..37 {
            assert!(!pause.observe(0.0));
        }
        assert!(pause.observe(0.0));
        for _ in 0..100 {
            assert!(!pause.observe(0.0));
        }
        assert!(!pause.observe(0.9));
        for _ in 0..37 {
            assert!(!pause.observe(0.0));
        }
        assert!(pause.observe(0.0));
        let shifted = shift(vec![Event::Commit(vec![word("بعدی", false)])], 10.0);
        let Event::Commit(words) = &shifted[0] else {
            panic!("commit");
        };
        assert_eq!(words[0].start, 10.1);
        assert_eq!(words[0].end, 10.6);
    }

    fn word(value: &str, join: bool) -> Word {
        Word { text: value.into(), start: 0.1, end: 0.6, join }
    }
    #[test]
    fn preserves_persian_zwnj_and_mixed_script_join_rules() {
        assert_eq!(text(&[word("می‌خواهم", false), word("Rust", false), word("!", true)]), "می‌خواهم Rust!");
    }
    #[test]
    fn partials_replace_only_current_text_and_commits_emit_once() {
        let mut out = Output::default();
        out.accept(vec![Event::Partial { open: vec![word("سلام", false)], tail: vec![] }]).unwrap();
        out.accept(vec![Event::Partial { open: vec![word("سلام", false)], tail: vec![] }]).unwrap();
        assert_eq!(out.pending.len(), 1);
        out.accept(vec![Event::Commit(vec![word("سلام Rust", false)]), Event::Partial { open: vec![], tail: vec![word("بعدی", false)] }]).unwrap();
        assert_eq!(out.committed.len(), 1);
        assert_eq!(out.partial, "بعدی");
        assert!(matches!(out.pending[1], StreamEvent::Endpoint { start_ms: 100, end_ms: 600, .. }));
    }
    #[test]
    fn refuses_global_replacement_and_empty_commits() {
        let mut out = Output::default();
        assert!(out.accept(vec![Event::Commit(vec![]), Event::Replace(vec![word("replacement", false)])]).is_err());
        assert!(out.committed.is_empty());
    }
}
