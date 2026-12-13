# Windows validation record

Host: Windows x64, Intel Core i5-1345U (10 cores / 12 logical processors), Rust 1.98, pnpm 9.15.9. Client date: 2026-12-13.

## Automated results

- Original v0.3.3: desktop frontend build and native desktop build passed; 571 shared tests passed before changes.
- Modified shared suite: 37 files / 571 tests passed; desktop UI: 62 files / 687 tests passed. TypeScript checks passed.
- ASR unit tests: 52 passed, including actual-engine regressions and the new native pause/timestamp policy.
- IPC fixtures regenerated and all 13 contract tests passed.
- All 786 core tests passed with test-threads=2. The first concurrent run had one existing history-search timing failure (240 ms against 50 ms) during heavy builds; isolated replay passed without changing bounds.
- Native TinyASR upstream unit tests: 19 passed.
- Windows real clipboard test passed: formats restored byte-for-byte; test uses a fake keystroke and preserves the original clipboard. This does not prove insertion in real target apps.
- cargo-deny license gate passed. Third-party notice generation completed for 652 Rust and 472 npm packages.
- Formatting and targeted Clippy for voltip-asr-local and voltip-core passed with warnings denied.

## Real models

Each of official Persian-English, Shenava v1.5 and v1.6 passed actual native CPU model loading and whole-file inference, plus import with SHA256 verification, partial updates, commit before recording finish, chronological final segment assembly, warm model reuse, dropped-session cancellation and empty finish. All six model tests passed with Cargo offline and unusable HTTP(S) proxies. No microphone data was used.

The executable also recognized public Persian-only, English-only and combined speech (with a two-second inter-language pause) on CPU with unusable proxies. The final portable release passed the same three language smoke tests; all three catalog models were verified installed in the normal app library. This is not a network packet audit.

## Observed timings, not a controlled comparison

The real adapter tests ran two tests concurrently and sometimes alongside builds. One 14.466-second public Persian clip, two streaming threads:

| Model | Batch cold load | Batch inference | Adapter cold open | Warm open |
|---|---:|---:|---:|---:|
| Official en-fa | 2259 ms | 2088 ms | 2552 ms | 1028 µs |
| Shenava v1.5 | 561 ms | 1691 ms | 553 ms | 730 µs |
| Shenava v1.6 | 482 ms | 1727 ms | 565 ms | 615 µs |

These are single observations, not accuracy scores, startup guarantees or proof one model is faster. No WER/CER evaluation was performed. GUI CPU/RAM, physical microphone onset, end-to-end insertion latency and a controlled long-session benchmark remain unmeasured. The separate headless release observations below do not measure GUI dictation.

## Regression discovered and fixed

The real adapter emitted partial words but no stable endpoint before EOF. Switching to low-CPU refresh alone did not fix it. Native Silero VAD measured a 1.248-second pause in the same clip. The adapter now flushes at 1.2 seconds of silence while capture remains open, then starts the next Session over the warm model and shifts timestamps onto the original timeline. The unchanged before-EOF assertion subsequently passed for all three models. No unstable words are directly replaced in the target.

## Public test inputs

- Persian: mah92/sherpa-onnx-nemo-ctc-fa-shenava-rizeh-v1.0-streaming-2026-06-26, test_wavs/0.wav, Hugging Face.
- English: csukuangfj/sherpa-onnx-zipformer-en-2023-06-26, test_wavs/0.wav, Hugging Face.

Audio stays outside the source tree and is not redistributed with the installer because its individual recording license was not established. The combined clip was generated locally from these public samples; no private audio is committed.

## Not performed

Physical microphone, global keyboard/mouse conflicts, clean Windows 10 installation, GUI target applications (ChatGPT/Codex/VS Code/Word/Telegram), interactive focus changes, direct partial replacement, a network-disconnected desktop session, full cross-platform CI, and the entire make verify coverage gate. Do not mark these as passed.

## Final portable release observations

The optimized executable containing the `4f8ae23` native pause fix was launched from the portable directory. Shenava v1.6, CPU, two threads, fresh headless process per recording; HTTP_PROXY and HTTPS_PROXY pointed at an unusable local port for transcription. All three model entries were also reported installed after native model-manager verification.

| Public sample | Audio | Reported transcription | Process wall time | Process CPU time | Sampled peak working set |
|---|---:|---:|---:|---:|---:|
| Persian | 14.466 s | 1501 ms | 1623 ms | 2.234 s | 133.9 MiB |
| English | 6.625 s | 826 ms | 1048 ms | 1.250 s | 133.1 MiB |
| Mixed | 23.091 s | 1614 ms | 1876 ms | 2.563 s | 135.3 MiB |

Reported transcription includes model load and recognition in a headless process. Inference-reported-time/audio-duration ratios were approximately 0.104, 0.125 and 0.070 respectively; these are not streaming insertion latencies. Process memory and CPU were sampled every 100 ms, so the peak can be underestimated. These are single local observations, not controlled accuracy or performance comparisons. Persian produced Persian script, English produced Latin script, and mixed produced both; this does not establish word accuracy.

The NSIS setup and portable archives were built with the matching source ZIP, license notices and three runtime DLLs. Archive entries and SHA256 checksums are checked during final packaging. Clean installation and physical microphone/target-app behavior remain unverified.
