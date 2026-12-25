param(
    [switch]$Check,
    [string]$OutputDirectory = (Join-Path ([System.IO.Path]::GetTempPath()) 'virtual-life-overview-sampling')
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
$locator = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
$compiler = (& $locator -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find 'VC/Tools/MSVC/**/bin/Hostx64/x64/cl.exe' | Select-Object -First 1)
if (-not $compiler) { throw 'Visual Studio x64 C++ compiler is required.' }
$compilerDirectory = Split-Path -Parent $compiler
$msvcRoot = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $compilerDirectory))
$sdkRoot = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits/10'
$sdkVersion = Get-ChildItem -LiteralPath (Join-Path $sdkRoot 'Include') -Directory |
    Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'um/ddraw.h') } |
    Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1 -ExpandProperty Name
if (-not $sdkVersion) { throw 'Windows SDK DirectDraw headers are required.' }
[System.IO.Directory]::CreateDirectory($OutputDirectory) | Out-Null
$probePrefix = Join-Path $OutputDirectory 'overview-sampling'
$source = Join-Path $PSScriptRoot 'export-original-overview-sampling.cpp'
$compileArguments = @('/nologo', '/EHsc', '/std:c++17', '/MD', '/O2', "/I$msvcRoot/include")
foreach ($part in @('ucrt', 'shared', 'um')) { $compileArguments += "/I$sdkRoot/Include/$sdkVersion/$part" }
$compileArguments += @($source, "/Fo$probePrefix.obj", "/Fe$probePrefix.exe", '/link', "/LIBPATH:$msvcRoot/lib/x64")
foreach ($part in @('ucrt', 'um')) { $compileArguments += "/LIBPATH:$sdkRoot/Lib/$sdkVersion/$part/x64" }
$compileArguments += @('ddraw.lib', 'dxguid.lib', 'user32.lib', 'kernel32.lib')
& $compiler @compileArguments
if ($LASTEXITCODE -ne 0) { throw "Probe compilation failed: $LASTEXITCODE" }
# The probe creates no HWND and uses only NULL/DDSCL_NORMAL and system-memory
# offscreen surfaces. It never changes display mode or launches the original EXE.
$probeOutput = & "$probePrefix.exe"
$probeExit = $LASTEXITCODE
$rawPath = "$probePrefix.raw.jsonl"
$probeOutput | Set-Content -LiteralPath $rawPath -Encoding utf8
if ($probeExit -ne 0) { throw "Offscreen probe failed: $probeExit. HRESULTs are in $rawPath" }
$dumpPath = "$probePrefix.disasm.txt"
& (Join-Path $compilerDirectory 'dumpbin.exe') /nologo /disasm (Join-Path $root 'research/original/N2Game.exe') |
    Set-Content -LiteralPath $dumpPath -Encoding utf8
if ($LASTEXITCODE -ne 0) { throw "Original EXE disassembly failed: $LASTEXITCODE" }
$exportArguments = @((Join-Path $PSScriptRoot 'export-original-overview-sampling.mjs'), "--observe=$rawPath", "--dump=$dumpPath")
if ($Check) { $exportArguments += '--check' }
& node @exportArguments
if ($LASTEXITCODE -ne 0) { throw "Sampling evidence validation failed: $LASTEXITCODE" }
