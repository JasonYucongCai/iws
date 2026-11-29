param([switch]$SkipTests)

$ErrorActionPreference = 'Stop'
$manifest = Join-Path $PSScriptRoot 'Cargo.toml'
$runtime = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../runtime'))
$target = Join-Path $runtime 'build'

if (-not $SkipTests) {
    & cargo test --locked --manifest-path $manifest --target-dir $target
    if ($LASTEXITCODE -ne 0) { throw 'SI tests failed.' }
}

& cargo build --locked --release --manifest-path $manifest --target-dir $target
if ($LASTEXITCODE -ne 0) { throw 'SI release build failed.' }

$suffix = if ($IsWindows) { '.exe' } else { '' }
$binary = Join-Path $runtime "bin/iws-si$suffix"
New-Item -ItemType Directory -Force -Path (Split-Path $binary -Parent) | Out-Null
Copy-Item -LiteralPath (Join-Path $target "release/iws-si$suffix") -Destination $binary -Force
Write-Output "Built $binary"