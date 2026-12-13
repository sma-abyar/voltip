# TinyASR Windows integration status

Base: upstream v0.3.3 / `9f22348`. Branch: `feature/tinyasr-windows`.
Native implementation: `6d78d66`; pause-commit regression fix: `4f8ae23`.

## Completed

- Built the unchanged frontend and native Windows desktop as a baseline.
- Integrated native Rust TinyASR API v9, pinned to `70ba462fabf7683f1da0252f8223a94396aca4f6`, with its source and license vendored.
- Verified and registered official Persian-English, Shenava Rizeh v1.5 and v1.6. The existing model manager handles progress, cancellation, hashes, catalog-file import, deletion and selection persistence.
- Implemented CPU batch recognition and live streaming with warm model reuse, overlay partials, cancellation and final-segment events.
- Fixed a real-model failure where semantic endpoints deferred all insertion until recording stopped. Native Silero VAD now flushes at a 1.2-second trailing pause while capture stays open. Existing Live insertion consumes those finalized segments during capture.
- Preserved the existing recording, shortcuts, tray, settings, optional refinement and injection architecture.
- Added optional Persian character, existing ZWNJ spacing, punctuation and digit rules through the existing Rules UI.
- Added Windows source-including installer/portable packaging and documented reproducible builds.

## Architecture and decisions

The selected streaming model is shared through an Arc-backed warm cache. One worker owns each borrowed native Session without unsafe lifetime handling. Bounded request/reply channels prevent an unbounded audio queue. Native VAD state continues across sentence sessions; timestamps are offset onto the capture timeline. Partial text stays in the overlay; immutable commits feed the existing insertion pipeline. Global replacement events are rejected.

Inference runs locally on CPU without an LLM, Python, Docker, API key or recognition subprocess. Disable AI polish and remote fallback chains for offline dictation. Downloading models is a separate network operation. Tests with unusable proxies are evidence of local inference, not a packet audit.

The GPL TinyASR dependency has a narrowly scoped license exception. The vendored license, third-party notices and corresponding source accompany the packages. No KenLM or external application code was copied. Do not attribute patched-model benchmark scores to this build.

## Build and test evidence

See TESTING_BENCHMARKS.md for exact scope, timings and limitations.

- Shared: 571 tests; desktop UI: 687 tests; both TypeScript checks passed.
- Core: 786 tests with two test threads; ASR: 52 tests; IPC: 13 tests; native upstream TinyASR: 19 tests.
- Six real-model tests passed, covering all three models, actual batch/streaming inference, verified import, partials, commit before finish, timestamp ordering, warm reuse, cancellation and empty finish.
- Windows clipboard-format round trip passed with fake keystrokes and the original clipboard restored.
- Persian, English and mixed public recordings produced CPU transcripts in the actual executable with unusable proxies.
- Formatting, targeted Clippy with warnings denied, license audit and production builds passed. The first heavily concurrent core run had one existing timing failure; isolated replay and the complete reduced-concurrency suite passed without weakening assertions.

## Artifacts and local source

Final Windows outputs are under `dist/windows-x64/`: NSIS setup, portable ZIP, corresponding-source ZIP, third-party notices and SHA256SUMS. The portable directory contains the executable and three required runtime DLLs. Speech models are separate downloads, not bundled into the source archive.

The complete editable checkout and Git history remain in this repository. The Windows installer, portable ZIP, source ZIP and Git history bundle in `dist/windows-x64/` were preserved during fork publication; they were not rebuilt or uploaded as a release.

## GitHub fork publication (2026-12-13)

- Fresh Windows Computer Use access succeeded. GitHub Desktop was signed in as `sma-abyar`; no new CLI login or credential extraction was needed.
- Created and verified the personal fork: https://github.com/sma-abyar/voltip (forked from `sunerpy/voltip`).
- `origin` points to `https://github.com/sma-abyar/voltip.git`; `upstream` remains `https://github.com/sunerpy/voltip.git`. The default push destination and this branch's push remote are explicitly `origin`.
- Published `feature/tinyasr-windows` through GitHub Desktop, retaining commits `6d78d66`, `4f8ae23` and `0791fde` and their ancestor history. Verified the remote branch at full SHA `0791fde9f6edd0c1d9e039422ba250c06ba688ac` before this status-only follow-up commit.
- Branch: https://github.com/sma-abyar/voltip/tree/feature/tinyasr-windows
- No changes were pushed to upstream. No upstream pull request, tag or GitHub release was created.
- During Desktop fork-path inspection, upstream's push URL was temporarily blocked locally. Desktop's Publish action failed against that blocked URL; it did not write to upstream. The fork was then created in the already signed-in browser, and Desktop published to the configured personal `origin`. The temporary push URL override was removed afterward.
- No application code changed in this session. `make verify` was attempted but could not start because `make` is not installed/on PATH in this Windows shell. Prior targeted validation above remains the available evidence; the full gate and cross-platform CI remain unverified.

## Personal fork release and microphone report (2026-12-13)

- At the user's request, published a regular release (not draft or pre-release): https://github.com/sma-abyar/voltip/releases/tag/tinyasr-windows-1 . Title: `Voltip TinyASR — Windows x64`; tag points to `79a8121` on the TinyASR branch. This is a personal fork release; nothing was published to upstream.
- Uploaded the existing installer, portable ZIP, corresponding-source ZIP, complete Git history bundle, third-party notices and SHA256SUMS unchanged. Verified all six GitHub asset SHA-256 digests against the local files after publication. Models remain separate downloads.
- The user reports that testing with their own physical microphone worked well. This is user-reported manual evidence on their system; target-application focus/insertion across applications, clean Windows installation and the full verification gate remain pending.
- Release notes include installation steps, the microphone report and remaining limits. Preview wording and the pre-release label were removed following the user's clarification; no package version was manually changed.

## Modified areas

- `crates/voltip-asr-local`: catalog, model storage integration, native adapter and real-model tests.
- `crates/voltip-core`: selection of the dual-capability local streaming engine.
- `packages/shared` and desktop tests: engine schema, model labels, Persian hint and deterministic browser test platform.
- `vendor/tinyasr`: pinned native source, provenance and license.
- `config/persian`: opt-in text rules.
- `scripts/build-windows-native.ps1`, Tauri resource overlay and license configuration: Windows packaging and corresponding source.
- DEVELOPMENT.md, TINYASR_INTEGRATION.md, TESTING_BENCHMARKS.md, WINDOWS_QUICKSTART_FA.md and the matching bilingual local-recognition pages.

## Remaining work and limits

- The user reports a successful physical microphone test on their system. Actual target-application insertion/focus changes across applications, shortcut conflicts, GUI startup and clean Windows 10 installation are not comprehensively verified. The full definition of done requires those checks.
- Direct partial-word insertion/correction is not implemented. Only overlay partials and live finalized-segment insertion are supported.
- Catalog-file import is supported; registration of arbitrary custom TZF models and additional official language catalogs remains pending.
- No new shortcut defaults or system startup settings were silently installed. Configure them in the existing settings UI.
- No controlled WER/CER study, long-session benchmark, first-partial/insertion latency measurement, packet audit, full make verify coverage gate or cross-platform CI run was completed.
- The pause threshold is currently fixed, and Persian normalization avoids automatic morphology guesses.

This is a built and automatically tested Windows MVP with explicit remaining P1/P2 work, not a claim that every item in the original brief is complete.
