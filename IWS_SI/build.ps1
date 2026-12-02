param([switch]$SkipTests)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$runtime = Join-Path $root 'runtime'
$target = Join-Path $runtime 'build'
$systemManifest = Join-Path $root 'SI_core/Cargo.toml'
$utilityManifest = Join-Path $root 'SI_Utility_module/Cargo.toml'
$workspaceManifest = Join-Path $root '../Cargo.toml' # iws-si build the existing construction crate from the root lockfile 2026-12-02-09-47

New-Item -ItemType Directory -Force -Path (Join-Path $runtime 'bin') | Out-Null

if (-not $SkipTests) {
    & cargo test --manifest-path $systemManifest --target-dir $target --workspace --locked
    if ($LASTEXITCODE -ne 0) { throw 'SI system tests failed.' }
    & cargo test --manifest-path $utilityManifest --target-dir $target --workspace --locked
    if ($LASTEXITCODE -ne 0) { throw 'SI utility tests failed.' }
    & cargo test --manifest-path $workspaceManifest --target-dir $target -p iws-si-construct --locked # iws-si include isolated construction fixtures in the SI build 2026-12-02-09-47
    if ($LASTEXITCODE -ne 0) { throw 'SI construction tools tests failed.' } # iws-si stop installation after failed construction tests 2026-12-02-09-47
}

& cargo build --manifest-path $systemManifest --target-dir $target --release --workspace --locked
if ($LASTEXITCODE -ne 0) { throw 'SI system release build failed.' }
& cargo build --manifest-path $utilityManifest --target-dir $target --release --workspace --locked
if ($LASTEXITCODE -ne 0) { throw 'SI utility release build failed.' }
& cargo build --manifest-path $workspaceManifest --target-dir $target --release -p iws-si-construct --locked # iws-si build the operator CLI as part of the SI release 2026-12-02-09-47
if ($LASTEXITCODE -ne 0) { throw 'SI construction tools release build failed.' } # iws-si stop before installation if the CLI build fails 2026-12-02-09-47

$suffix = if ($IsWindows) { '.exe' } else { '' }
$binaries = @(
    @{ Source = "iws-si-system$suffix"; Destination = "iws-si-system$suffix" },
    @{ Source = "iws-si$suffix"; Destination = "iws-si$suffix" },
    @{ Source = "iws_si_core_basic$suffix"; Destination = "iws_si_core_basic$suffix" },
    @{ Source = "iws_si_core_utility$suffix"; Destination = "iws_si_core_utility$suffix" },
    @{ Source = "iws_si_extraction$suffix"; Destination = "iws_si_extraction$suffix" },
    @{ Source = "iws_si_ai_adjustment_write$suffix"; Destination = "iws_si_ai_adjustment_write$suffix" }, # iws-si retain the adjustment writer in the SI release 2026-12-02-09-47
    @{ Source = "iws-si-construct$suffix"; Destination = "iws-si-construct$suffix" } # iws-si install the existing operator CLI without registering it as a routed tool 2026-12-02-09-47
)
foreach ($binary in $binaries) {
    $source = Join-Path $target "release/$($binary.Source)"
    if (-not (Test-Path -LiteralPath $source)) { throw "Expected executable was not built: $source" }
    Copy-Item -LiteralPath $source -Destination (Join-Path $runtime "bin/$($binary.Destination)") -Force
}

$system = Join-Path $runtime "bin/iws-si-system$suffix"
$map = Join-Path $runtime 'file_map_sql.sqlite'
Push-Location $runtime
try {
    & $system --map $map init-map --database-root '../SI_database_sqlite_corpus_version' --tool-root 'bin'
    if ($LASTEXITCODE -ne 0) { throw 'Could not initialize file_map_sql.sqlite.' }
} finally {
    Pop-Location
}

Write-Output "Built $($binaries.Count) executables in $(Join-Path $runtime 'bin')" # iws-si report the actual installed tool count 2026-12-02-09-47
Write-Output "File map: $map"