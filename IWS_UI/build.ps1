#Requires -Version 5.1
<#
.SYNOPSIS
  Configure, build and test the C++ IWS UI (TECH 5.6).

.EXAMPLE
  .\build.ps1 -Preset win-msvc-debug -Test
  .\build.ps1 -Preset win-msvc-debug -Run -- --demo
#>
param(
  [string]$Preset = "win-msvc-debug",
  [string]$Target = "all",
  [switch]$Test,
  [switch]$Clean,
  [switch]$Run,
  [switch]$Reconfigure,
  [Parameter(ValueFromRemainingArguments = $true)]
  [string[]]$Rest
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$presetName = $Preset

# Remaining args after `--`
$runArgs = @()
if ($Rest) {
  $dash = [Array]::IndexOf($Rest, "--")
  if ($dash -ge 0) {
    if ($dash + 1 -lt $Rest.Count) { $runArgs = $Rest[($dash + 1)..($Rest.Count - 1)] }
  }
}

if ($Clean) {
  $buildDir = Join-Path $root "build\$presetName"
  if (Test-Path $buildDir) { Remove-Item -Recurse -Force $buildDir }
}

function Find-Tool([string]$name, [string]$vsPath) {
  $cmd = Get-Command $name -ErrorAction SilentlyContinue
  if ($cmd) { return $cmd.Source }
  if ($vsPath) {
    $candidates = @(
      (Join-Path $vsPath "Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe"),
      (Join-Path $vsPath "Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja\ninja.exe"),
      (Join-Path $vsPath "Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja\ninja.exe")
    )
    foreach ($c in $candidates) {
      if ((Test-Path $c) -and ((Split-Path -Leaf $c) -ieq "$name.exe")) { return $c }
    }
  }
  return $null
}

$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
$vsPath = $null
if (Test-Path $vswhere) {
  $vsPath = (& $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | Select-Object -First 1)
}

$cmake = Find-Tool "cmake" $vsPath
$ninja = Find-Tool "ninja" $vsPath
if (-not $cmake) { throw "cmake.exe not found on PATH or in Visual Studio." }
if (-not $ninja) { throw "ninja.exe not found on PATH or in Visual Studio." }
if (-not $vsPath) { throw "Visual Studio C++ build tools not found (vswhere)." }

$vcvars = Join-Path $vsPath "VC\Auxiliary\Build\vcvars64.bat"
if (-not (Test-Path $vcvars)) { throw "vcvars64.bat not found at $vcvars" }

$buildDir = Join-Path $root "build\$presetName"
$needConfigure = $Reconfigure -or -not (Test-Path (Join-Path $buildDir "build.ninja"))

$env:NINJA_PATH = $ninja
$env:CMAKE_PATH = $cmake

$stamp = Join-Path $env:TEMP ("iws_ui_build_{0}.cmd" -f [guid]::NewGuid().ToString("N"))
$lines = @(
  "@echo off",
  "call `"$vcvars`" >nul || exit /b 1",
  "set PATH=$([System.IO.Path]::GetDirectoryName($cmake));$([System.IO.Path]::GetDirectoryName($ninja));%PATH%"
)
if ($needConfigure) {
  $lines += "`"$cmake`" --preset $presetName -DCMAKE_MAKE_PROGRAM=`"$ninja`" -DCMAKE_COMMAND=`"$cmake`" || exit /b 1"
}
$lines += "`"$cmake`" --build --preset $presetName --target $Target || exit /b 1"
if ($Test) {
  $lines += "`"$cmake`" --build --preset $presetName || exit /b 1"
  $lines += "ctest --preset $presetName --output-on-failure || exit /b 1"
}
Set-Content -Path $stamp -Value ($lines -join "`r`n") -Encoding ASCII

Push-Location $root
try {
  & cmd.exe /c "`"$stamp`""
  $code = $LASTEXITCODE
} finally {
  Pop-Location
  Remove-Item $stamp -Force -ErrorAction SilentlyContinue
}
if ($code -ne 0) { exit $code }

# Verify _source clones are clean (TECH 5.6 step 5)
foreach ($d in @("imgui", "sdl", "glfw")) {
  $srcDir = Join-Path $root "_source\$d"
  if (Test-Path (Join-Path $srcDir ".git")) {
    $status = & git -C $srcDir status --porcelain
    if ($status) { Write-Warning "_source\$d has local changes (must stay clean)." }
  }
}

if ($Run) {
  $exe = Join-Path $buildDir "bin\iws_ui_core.exe"
  if (-not (Test-Path $exe)) { throw "iws_ui_core.exe not found at $exe" }
  & $exe @runArgs
  exit $LASTEXITCODE
}
exit 0
