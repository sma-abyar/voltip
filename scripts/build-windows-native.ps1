#requires -Version 7
param([string]$OutputDirectory = 'dist/windows-x64')
$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $repoRoot

function Invoke-Checked([scriptblock]$Action) {
    & $Action
    if ($LASTEXITCODE -ne 0) { throw "Build command failed with exit code $LASTEXITCODE" }
}

foreach ($tool in @('cargo', 'cmake', 'python', 'git', 'npx', 'cargo-about', 'cargo-deny')) {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { throw "Required tool is missing from PATH: $tool" }
}

# Corresponding source must identify the actual code being packaged.
Invoke-Checked { git diff --quiet HEAD }
Invoke-Checked { cargo deny check licenses }
Invoke-Checked { npx --yes pnpm@9.15.9 install --frozen-lockfile }
$resources = Join-Path $repoRoot 'apps/desktop/src-tauri/resources'
New-Item -ItemType Directory -Path $resources -Force | Out-Null
$metadata = Join-Path $repoRoot 'target/native-package-metadata'
New-Item -ItemType Directory -Path $metadata -Force | Out-Null
$aboutJson = Join-Path $metadata 'cargo-about.json'
$pnpmJson = Join-Path $metadata 'pnpm-licenses.json'

# cargo-about deliberately refuses a PowerShell stdout pipe. Its output-file option
# also avoids locale-dependent encoding. Python's UTF-8 mode handles cargo metadata.
Invoke-Checked { cargo-about generate --format json -m apps/desktop/src-tauri/Cargo.toml --locked --fail --output-file $aboutJson }
$licenses = & npx --yes pnpm@9.15.9 --dir apps/desktop licenses list --prod --json
if ($LASTEXITCODE -ne 0) { throw 'pnpm license collection failed' }
$licenses | Set-Content -LiteralPath $pnpmJson -Encoding utf8
Invoke-Checked { python -X utf8 scripts/release/third-party-notices.py --about-json $aboutJson --pnpm-json $pnpmJson --out apps/desktop/src-tauri/resources/THIRD-PARTY-NOTICES.txt }
$notice = Join-Path $resources 'THIRD-PARTY-NOTICES.txt'
$noticeText = Get-Content -LiteralPath $notice -Raw
$noticeText = $noticeText -replace 'The complete source code of this version: [^\r\n]+', 'The complete source of this TinyASR fork is included in Voltip-TinyASR-source.zip, next to this notice.'
Set-Content -LiteralPath $notice -Value $noticeText -Encoding utf8
$sourceZip = Join-Path $resources 'Voltip-TinyASR-source.zip'
Invoke-Checked { git archive --format=zip --output=$sourceZip HEAD }

Invoke-Checked { npx --yes pnpm@9.15.9 --filter @voltip/desktop exec tauri build --ci --bundles nsis --no-sign --config src-tauri/tauri.tinyasr-windows.conf.json }
$output = [IO.Path]::GetFullPath((Join-Path $repoRoot $OutputDirectory))
if (-not $output.StartsWith($repoRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'OutputDirectory must be inside this checkout'
}
New-Item -ItemType Directory -Path $output -Force | Out-Null
$portable = Join-Path $output 'Voltip-TinyASR-portable'
New-Item -ItemType Directory -Path $portable -Force | Out-Null
foreach ($file in @('voltip-desktop.exe', 'sherpa-onnx-c-api.dll', 'onnxruntime.dll', 'onnxruntime_providers_shared.dll')) {
    Copy-Item -LiteralPath (Join-Path $repoRoot "target/release/$file") -Destination $portable
}
Copy-Item -LiteralPath $sourceZip, $notice -Destination $portable
$version = (Get-Content -LiteralPath package.json -Raw | ConvertFrom-Json).version
$setup = Join-Path $repoRoot "target/release/bundle/nsis/Voltip_${version}_x64-setup.exe"
Copy-Item -LiteralPath $setup, $sourceZip, $notice -Destination $output
Compress-Archive -LiteralPath $portable -DestinationPath (Join-Path $output 'Voltip-TinyASR-portable.zip') -Force
$checksums = Get-ChildItem -LiteralPath $output -File | Where-Object { $_.Name -match '\.(exe|zip)$' } | ForEach-Object {
    $hash = Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256
    "$($hash.Hash.ToLowerInvariant())  $($_.Name)"
}
$checksums | Set-Content -LiteralPath (Join-Path $output 'SHA256SUMS.txt') -Encoding utf8
Write-Host "Windows package and corresponding source: $output"
