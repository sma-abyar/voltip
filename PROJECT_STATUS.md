# TinyASR Windows integration status

Base: upstream v0.3.3 / 9f22348 (main equals latest stable), branch feature/tinyasr-windows.

## Completed
- Cloned official source to Documents/GitHub/voltip, configured upstream, read AGENTS and contribution rules.
- Installed Rust 1.98, GitHub CLI; installed frozen frontend dependencies with pnpm 9.15.9.
- Unchanged frontend production build passed. Unchanged desktop build passed after installing CMake (7m15s); shared baseline: 37 files / 571 tests passed.
- Verified TinyASR public API v9 at 70ba462fabf7683f1da0252f8223a94396aca4f6.
- Verified Shenava v1.5/v1.6 TZF3 artifacts and publisher SHA256 metadata; v1.6 latest compatible Rizeh found.
- Native Rust streaming and batch adapters written; preserve existing engines and insertion pipeline.

## Architecture
TinyASR Models shared as Arc, one warm selected streaming model; worker owns borrowed Session without unsafe code. Bounded request/reply channels; native CPU inference only. Commit maps to endpoint; partial maps to overlay; finish flushes once. Existing LiveInject inserts finalized segments while recording. No partial replacement is enabled. No new audio network path.

## Known problems / remaining
- Modified build and tests pending. No executable/installer yet.
- Microphone, actual target applications, focus/clipboard, mixed-language quality and offline integration untested.
- Arbitrary custom model registration and optional partial injection pending.
- Persian normalization, measurements, resource controls and remaining model languages pending.
- GitHub Desktop UI access rejected twice by tool. CLI not authenticated. Fork/push deferred per user. Full local source and Git history retained.

## Decisions
- Fork is optional for local implementation; never push upstream.
- No KenLM patch: plain official native engine; don't claim LM benchmark scores.
- Narrow GPL exception for tinyasr only; combined distribution retains AGPL source obligations, cannot assume permissive/commercial relicensing.
- Other reference projects reviewed, no code copied.

## Modified files
See git diff --stat. This file is updated at each verified milestone.

## Verified milestone
- Modified Rust check and desktop debug build passed.
- ASR unit suite: 51/51. Shared: 571/571. Desktop UI: 687/687 after pinning the browser test UA (four upstream tests assume Linux).
- cargo-deny licenses passed, including the narrowly scoped TinyASR exception.
- All three Persian models loaded and flushed on CPU; public Persian WAV produced partials and commits before EOF in the standalone native harness.
- Core/IPC and real adapter tests and release packaging still in progress.
- Optional Persian normalization and digit presets reuse the existing configurable offline rules pipeline.

## Native streaming milestone
- All three real model pairs passed batch and live adapter tests after the reproduced pause-commit defect was fixed with native Silero VAD; the before-finish assertion was retained.
- Core: 786/786 passed with reduced concurrency, no assertion/budget changes. ASR: 52/52. Windows clipboard-format round trip: passed (fake keystroke, original clipboard restored).
- Persian, English and mixed public audio passed actual executable CPU transcription with unusable proxies.
- First release and NSIS build succeeded. Final source-including package is being rebuilt with the VAD fix.
- See TESTING_BENCHMARKS.md for observed timings, exact scope and unperformed manual tests.
