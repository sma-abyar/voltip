# Native TinyASR integration

## Verified sources and base

Base: [Voltip v0.3.3](https://github.com/sunerpy/voltip/releases/tag/v0.3.3),
commit `9f22348`, also main at inspection. This preserves the current streaming,
focus, clipboard and injection fixes. GitHub branches and forks were enumerated;
upstream issue/PR search for TinyASR returned no matches. This is not an audit of
every fork's source.

[TinyASR](https://github.com/dkaraush/tinyasr) revision
`70ba462fabf7683f1da0252f8223a94396aca4f6` exposes API version 9.
Its actual APIs are `Models::load(Files)`, `Models::set_threads`,
`Session::new`, `Session::push`, `Session::finish`, and `Transcription::new`.
Input is 16 kHz mono f32. `Event::Commit` is immutable text;
`Partial { open, tail }` replaces the current uncommitted text.

## Adapter

`voltip-asr-local/src/tiny.rs` uses native Rust, with no Python, server, subprocess
recognizer, API key or GPU. The recorder's existing 16 kHz live PCM tap feeds it.
Whole recordings use the existing WAV decoder and resampler.

The selected model is cached as `Arc<Models>`. Streaming sessions own a worker
thread: the upstream `Session` borrows its model and contains a non-Send clock
callback, so creating it on the owning worker avoids unsafe lifetime tricks.
Bounded synchronous request/reply channels prevent audio queues from growing.
Dropping the session disconnects the worker; finish flushes exactly once.

Commit events map to Voltip endpoint events with timestamps. Partial events map
to the existing overlay. Existing **Live insertion** (`live_inject`) inserts final
segments during capture; **Streaming final** inserts at stop. The overlay's
partial words are not described as live typing. Direct partial replacement is
not enabled, because safe target-range tracking has not been implemented.

No paragraph model is loaded. Its global Replace event must never rewrite already
inserted text. Persian Unicode and ZWNJ pass through unchanged. Existing dictionary
and correction rules can apply to final segments; no LLM is required.

## Model compatibility

| Model | Artifact | Runtime compatibility |
|---|---|---|
| Official Persian-English | `models/en-fa.tzf.gz` | Official native TZF, decompressed in memory |
| [Shenava v1.5](https://huggingface.co/Reza2kn/Shenava-Rizeh-v1.5) | `shenava-rizeh-v1.5.tzf` | Publisher specifies TZF3 drop-in replacement |
| [Shenava v1.6](https://huggingface.co/Reza2kn/Shenava-Rizeh-v1.6) | `shenava-rizeh-v1.6.tzf` | Publisher specifies TZF3 drop-in replacement |
| Rizeh 0.9 / v1.0 | NeMo / ONNX / CoreML | Not loadable as TZF; not included |
| v1.5/v1.6 ONNX/CoreML/tract variants | Other formats | Not the selected TZF artifacts |

Hugging Face author search found no newer Rizeh TZF version than v1.6 at inspection
(2026-12-13 client date). Silero v5 bundled with these models is required; the
existing Voltip VAD v4 is a separate auxiliary and cannot substitute for it.
KenLM/hotword patches are optional upstream modifications and are not integrated.
Published scores using those patches do not describe this build.

Files are downloaded separately via ModelStore, with progress, cancellation,
exact size and SHA-256 checks. The existing catalog import checks those same
files. Arbitrary custom TZF registration and other official language catalogs
remain separate work. The adapter itself is not restricted to Persian.

## Licenses

Voltip is AGPL-3.0-or-later. TinyASR and its official models are GPL-3.0-or-later;
both Shenava TZF model cards and LICENSE files specify the GPL. Silero is MIT.
This fork intentionally accepts the GPL dependency requested by the user.
`deny.toml` and `about.toml` have a package-specific exception, not a general
weakening of their third-party license policy. Distribute corresponding source
and notices; do not claim the combined binary can be relicensed commercially
without the applicable permissions.

[VoxaLocal](https://github.com/amirrezamortazavifard/VoxaLocal) (GPL-3.0) and
[Persian Voice Typing](https://github.com/mhasseli1987/persian-voice-typing) (MIT)
were reviewed as references. No code from those applications was copied.

## Offline use

After model download, select the model under **Speech models → This device**,
choose **Live insertion**, disable AI polish, and leave remote fallback chains
empty. Disable phone relay and the optional network services when not wanted.
Use auto language for bilingual recognition or the Persian hint for Persian.
Disconnect networking and perform the manual offline test before treating the
specific build as verified. Do not equate a native adapter with a completed
offline end-to-end test.

## Validation

See PROJECT_STATUS.md for actual commands and results. Automated event-mapping
tests cover corrected partials, single endpoint emission, Persian ZWNJ, mixed
script spacing and refusal of global replacement. Real-model tests are ignored
by default and explicitly require downloaded model files. Never mark microphone,
GUI, target-app or latency checks passed merely because unit tests pass.

Measure cold load, warm open, first partial, commit-to-insertion latency, real-time
factor, CPU and process working set on the target machine. Report model revision,
CPU, threads, audio duration and output mode with each measurement. No performance
claims are made from upstream benchmark numbers.

## Optional Persian normalization presets

`config/persian/` supplies importable rules for Arabic ی/ک normalization, existing ZWNJ spacing, opt-in punctuation, and either Persian or English digits. Each rule remains configurable using the existing Rules UI. See its README. No morphology is guessed and no rules are installed silently.

## Bounded pause commits

The public 14.466 s Persian recording exposed a real failure: the semantic end-of-turn head could defer every commit until finish. The adapter now also uses the model-provided native Silero VAD. After 1.2 seconds of trailing silence it flushes the current native Session and creates the next Session over the same warm model while microphone capture remains open. Native VAD state stays continuous. Word timestamps are shifted onto the recording timeline and already committed words are never replayed. Low-CPU greedy periodic refreshes retain beam search for sentence-final passes. This is a fixed pause policy, matching the existing local adapter; there is no separate pause-setting UI.
