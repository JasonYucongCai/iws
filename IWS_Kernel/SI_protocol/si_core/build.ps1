<#
Builds the SI v4.0.0 kernel component with MSVC:
  build\si_core.lib       backend services (SQLite, schema, Standards, classification, migration, service loop)
  build\si_operation.lib  document operations (..\si_operation)
  build\iws_si.exe        CLI and JSON-lines service
-Test then runs the Python regression suite in ..\si_tests against build\iws_si.exe
(Python 3 with the standard library only: IWS_SI_PYTHON, else python/python3/py on PATH, else a user Anaconda/Miniconda).
Usage: .\build.ps1 [-Test] [-Clean] [-Configuration Release|Debug]
#>
param(
    [switch]$Test,
    [switch]$Clean,
    [ValidateSet('Release', 'Debug')][string]$Configuration = 'Release'
)

$ErrorActionPreference = 'Stop'
$core = $PSScriptRoot
$operation = Join-Path (Split-Path $core -Parent) 'si_operation'
$build = Join-Path $core 'build'

if ($Clean -and (Test-Path $build)) { Remove-Item -Recurse -Force $build }
New-Item -ItemType Directory -Force -Path $build | Out-Null

function Find-VcVars {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path $vswhere) {
        $install = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($install) {
            $candidate = Join-Path $install 'VC\Auxiliary\Build\vcvars64.bat'
            if (Test-Path $candidate) { return $candidate }
        }
    }
    throw 'MSVC (vcvars64.bat) not found; install Visual Studio Build Tools with the C++ workload.'
}

# Python 3 for the si_tests suite (standard library only); a candidate must import sqlite3 to qualify,
# which also skips the Microsoft Store python.exe stub.
function Find-Python {
    $candidates = @()
    if ($env:IWS_SI_PYTHON) { $candidates += $env:IWS_SI_PYTHON }
    foreach ($name in 'python', 'python3', 'py') {
        $command = Get-Command $name -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($command) { $candidates += $command.Source }
    }
    $candidates += @(Get-ChildItem "$env:LOCALAPPDATA\Programs\Python\Python3*\python.exe" -ErrorAction SilentlyContinue |
        Sort-Object FullName -Descending | ForEach-Object FullName)
    $candidates += "$env:USERPROFILE\anaconda3\python.exe", "$env:USERPROFILE\miniconda3\python.exe"
    foreach ($candidate in $candidates) {
        if (-not (Test-Path $candidate)) { continue }
        & $candidate -c 'import sqlite3, sys; sys.exit(sys.version_info < (3, 9))' 2>$null
        if ($LASTEXITCODE -eq 0) { return $candidate }
    }
    throw 'Python 3.9+ not found for si_tests; set IWS_SI_PYTHON to a python.exe.'
}

$vcvars = Find-VcVars
$flags = '/nologo /std:c++20 /W4 /WX /utf-8 /EHsc /permissive- /Zc:__cplusplus /DNOMINMAX /DUNICODE /D_UNICODE'
if ($Configuration -eq 'Release') { $flags += ' /O2 /MD /DNDEBUG' } else { $flags += ' /Od /Zi /MDd /D_DEBUG' }
$includes = "/I`"$core\include`" /I`"$operation\include`""
$systemLibs = 'winsqlite3.lib bcrypt.lib'

function Get-Sources([string]$dir) {
    (Get-ChildItem -Path $dir -Filter *.cpp -File | Sort-Object Name | ForEach-Object { "`"$($_.FullName)`"" }) -join ' '
}

$objCore = Join-Path $build 'obj\core'
$objOperation = Join-Path $build 'obj\operation'
$objOther = Join-Path $build 'obj\other'
New-Item -ItemType Directory -Force -Path $objCore, $objOperation, $objOther | Out-Null

$script = @"
@echo off
call "$vcvars" >nul || exit /b 1
cl $flags /MP $includes /c /Fo"$objCore\\" $(Get-Sources "$core\src") || exit /b 1
lib /nologo /OUT:"$build\si_core.lib" "$objCore\*.obj" || exit /b 1
cl $flags /MP $includes /c /Fo"$objOperation\\" $(Get-Sources "$operation\src") || exit /b 1
lib /nologo /OUT:"$build\si_operation.lib" "$objOperation\*.obj" || exit /b 1
cl $flags $includes /Fo"$objOther\\" /Fe"$build\iws_si.exe" "$core\app\main.cpp" /link "$build\si_operation.lib" "$build\si_core.lib" $systemLibs || exit /b 1
"@
$scriptPath = Join-Path $build 'build_msvc.cmd'
Set-Content -Path $scriptPath -Value $script -Encoding ascii
& $env:ComSpec /d /c "`"$scriptPath`""
if ($LASTEXITCODE -ne 0) { throw "MSVC build failed ($LASTEXITCODE)" }
Write-Host "Built $build\iws_si.exe"

if ($Test) {
    $python = Find-Python
    $tests = Join-Path (Split-Path $core -Parent) 'si_tests'
    $env:IWS_SI_EXECUTABLE = Join-Path $build 'iws_si.exe'
    $env:IWS_SI_STANDARDS = Join-Path (Split-Path $core -Parent) 'Standards'
    & $python -B -m unittest discover -s $tests -t $tests -v
    if ($LASTEXITCODE -ne 0) { throw "si_tests failed ($LASTEXITCODE)" }
}
