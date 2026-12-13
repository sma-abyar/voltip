# Voltip TinyASR Windows development

Full source is retained in `Documents/GitHub/voltip`, branch `feature/tinyasr-windows`.
The `upstream` remote is read-only in this workflow. A GitHub fork is optional.

Requirements: Windows 10/11 x64, Visual Studio C++ Build Tools and Windows SDK,
Rust 1.98 (rust-toolchain.toml), CMake on PATH, Node >=20.19, pnpm 9.15.9.

From a PowerShell terminal in the repository:

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;C:\Program Files\CMake\bin;" + $env:Path
npx --yes pnpm@9.15.9 install --frozen-lockfile
npx --yes pnpm@9.15.9 --filter @voltip/desktop build
cargo build -p voltip-desktop --locked
cargo test -p voltip-asr-local --lib
cargo test -p voltip-core --lib
npx --yes pnpm@9.15.9 --filter @voltip/shared test
```

Native CPU packaging uses the existing Tauri shell and Windows NSIS configuration.
The upstream `scripts/build-windows-x64.sh` is a Linux cross-build with Vulkan;
it is not the native Windows build command. TinyASR itself always uses CPU.

Keep the pinned vendored TinyASR source and its GPL LICENSE with source archives.
`vendor/tinyasr/UPSTREAM_COMMIT.txt` identifies the inspected upstream revision.
No modifications to its Rust source should be hidden as original upstream code.

Before pushing, run the repository's full `make verify` gates where available;
individual checks do not substitute for that gate. Do not push upstream or publish
a release without the user's approval.

## Native Windows packaging

Generate third-party notices with cargo-about 0.9.3 using `--output-file` (PowerShell cannot pipe its JSON), then the existing `third-party-notices.py --about-json ... --pnpm-json ...` with `python -X utf8`. The first script run audits licenses; it does not compile or upload audio. After committing the source, create `apps/desktop/src-tauri/resources/Voltip-TinyASR-source.zip` with `git archive --format=zip HEAD`.

Build with `npx --yes pnpm@9.15.9 --filter @voltip/desktop exec tauri build --ci --bundles nsis --no-sign`. Bundle the same binary with `tauri bundle --ci --bundles nsis --config src-tauri/tauri.tinyasr-windows.conf.json` so notices and corresponding source accompany it. Preserve the three sherpa-onnx runtime DLLs beside a portable executable. No signing credentials are required for the local package.
