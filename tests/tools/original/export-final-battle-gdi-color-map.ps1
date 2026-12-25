# Reproduce the modern offscreen observation; never execute the original game.
# The checked-in fixture supplies the independently parsed, frozen input palette.
# Each run writes a new evidence directory and never replaces that reference.
param(
    [string]$PaletteJson = (Join-Path $PSScriptRoot '../../../tests/fixtures/final-battle-gdi-color-map.json'),
    [string]$OutputDirectory = '',
    [switch]$CompileOnly
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$expectedPaletteSha256 = 'a6e09b44dc2087a84c88167fc98aedd9eed5f834529b4a76d97ebeca6062a403'
$utf8 = [System.Text.UTF8Encoding]::new($false)
function Hash-Bytes([byte[]]$Bytes) {
    $algorithm = [System.Security.Cryptography.SHA256]::Create()
    try { return ([System.BitConverter]::ToString($algorithm.ComputeHash($Bytes))).Replace('-', '').ToLowerInvariant() }
    finally { $algorithm.Dispose() }
}
function Write-Json([string]$Path, $Value) {
    $jsonText = ($Value | ConvertTo-Json -Depth 40).Replace(([string][char]13 + [char]10), [string][char]10) + [char]10
    [System.IO.File]::WriteAllText($Path, $jsonText, $utf8)
}
$palettePath = (Resolve-Path -LiteralPath $PaletteJson).Path
$paletteDocument = [System.IO.File]::ReadAllText($palettePath) | ConvertFrom-Json
if ($paletteDocument.paletteRgbaSha256 -cne $expectedPaletteSha256) { throw 'Frozen palette identity metadata changed.' }
if (@($paletteDocument.paletteRgba).Count -ne 1024) { throw 'The frozen palette must contain exactly 1024 RGBA bytes.' }
$rgba = [byte[]]::new(1024)
for ($i = 0; $i -lt 1024; $i++) {
    $value = $paletteDocument.paletteRgba[$i]
    if ($value -isnot [ValueType] -or $value -lt 0 -or $value -gt 255 -or [Math]::Floor([double]$value) -ne [double]$value) {
        throw "Invalid palette byte at $i."
    }
    if ($i % 4 -eq 3 -and $value -ne 255) { throw "Unexpected nonopaque palette alpha at $i." }
    $rgba[$i] = [byte]$value
}
if ((Hash-Bytes $rgba) -cne $expectedPaletteSha256) { throw 'Frozen palette bytes changed.' }

$source = Join-Path $PSScriptRoot 'export-final-battle-gdi-color-map.cpp'
if (-not (Test-Path -LiteralPath $source -PathType Leaf)) { throw 'The adjacent C++ source is missing.' }
$programFilesX86 = [Environment]::GetFolderPath([Environment+SpecialFolder]::ProgramFilesX86)
$locator = Join-Path $programFilesX86 'Microsoft Visual Studio/Installer/vswhere.exe'
if (-not (Test-Path -LiteralPath $locator -PathType Leaf)) { throw 'Visual Studio vswhere.exe is required.' }
$compilerCandidates = @(& $locator -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find 'VC/Tools/MSVC/**/bin/Hostx64/x64/cl.exe')
$locatorExit = $LASTEXITCODE
$compiler = $compilerCandidates | Select-Object -First 1
if (-not $compiler -or $locatorExit -ne 0) { throw 'Visual Studio x64 C++ compiler is required.' }
$compilerDirectory = Split-Path -Parent $compiler
$msvcRoot = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $compilerDirectory))
$sdkRoot = Join-Path $programFilesX86 'Windows Kits/10'
$sdkVersion = Get-ChildItem -LiteralPath (Join-Path $sdkRoot 'Include') -Directory |
    Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'um/ddraw.h') } |
    Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1 -ExpandProperty Name
if (-not $sdkVersion) { throw 'Windows SDK DirectDraw headers are required.' }

if ([string]::IsNullOrWhiteSpace($OutputDirectory)) {
    $runId = (Get-Date).ToUniversalTime().ToString('yyyyMMddTHHmmssfffZ') + '-' + [Guid]::NewGuid().ToString('N').Substring(0, 8)
    $OutputDirectory = Join-Path $PSScriptRoot "../../../output/final-battle-gdi-$runId"
}
$runDirectory = [System.IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path -LiteralPath $runDirectory) { throw "Refusing to overwrite an existing run directory: $runDirectory" }
[System.IO.Directory]::CreateDirectory($runDirectory) | Out-Null
$copiedSource = Join-Path $runDirectory 'modern-offscreen-gdi.cpp'
Copy-Item -LiteralPath $source -Destination $copiedSource
Copy-Item -LiteralPath $PSCommandPath -Destination (Join-Path $runDirectory 'run-modern-offscreen-gdi.ps1')
Copy-Item -LiteralPath $palettePath -Destination (Join-Path $runDirectory 'display-palette.json')
$paletteBinary = Join-Path $runDirectory 'palette.rgba.bin'
[System.IO.File]::WriteAllBytes($paletteBinary, $rgba)
$probePrefix = Join-Path $runDirectory 'modern-offscreen-gdi'
$ddrawPath = Join-Path ([Environment]::GetFolderPath([Environment+SpecialFolder]::System)) 'ddraw.dll'
$record = [ordered]@{
    formatVersion = 1
    method = 'Actual modern Windows DirectDrawCreate / IDirectDrawSurface3 offscreen 8-bit system-memory GetDC, transparent TextOutA and SetPixel, ReleaseDC then Lock raw index readback. No HWND, primary surface, display change, original executable, browser or GUI. Historical Win9x mapping and glyph shape are not claimed.'
    scope = 'Observed GDI RGB-to-index mapping for a frozen final-battle display palette; no nearest-color inference.'
    limits = @(
        'The numeric helper inherits its DC font; current DC metadata is reported and is not an original font oracle.',
        'Additional CreateFontA variants request the original raw GBK face bytes cbcecce5 and wrapper flags on this modern host; actual font selection may depend on the recorded ANSI code page.',
        'Changed-text histograms exclude pixels already equal to each baseline index. Both baselines and all complete raw index buffers are retained.',
        'This is an isolated modern offscreen surface, not an observation of the original full-screen front/back surface or historical display driver.'
    )
    startedUtc = (Get-Date).ToUniversalTime().ToString('o')
    outputDirectory = $runDirectory
    paletteJson = $palettePath
    paletteJsonSha256 = (Get-FileHash -LiteralPath $palettePath -Algorithm SHA256).Hash.ToLowerInvariant()
    paletteRgbaSha256 = $expectedPaletteSha256
    paletteFlags = '00000044'
    sourceSha256 = (Get-FileHash -LiteralPath $copiedSource -Algorithm SHA256).Hash.ToLowerInvariant()
    wrapperSha256 = (Get-FileHash -LiteralPath $PSCommandPath -Algorithm SHA256).Hash.ToLowerInvariant()
    host = [ordered]@{
        osVersion = [Environment]::OSVersion.VersionString
        processIs64Bit = [Environment]::Is64BitProcess
        powershellVersion = $PSVersionTable.PSVersion.ToString()
        compilerPath = $compiler
        compilerSha256 = (Get-FileHash -LiteralPath $compiler -Algorithm SHA256).Hash.ToLowerInvariant()
        windowsSdkVersion = $sdkVersion
        ddrawDllPath = $ddrawPath
        ddrawDllSha256 = (Get-FileHash -LiteralPath $ddrawPath -Algorithm SHA256).Hash.ToLowerInvariant()
        ddrawDllFileVersion = (Get-Item -LiteralPath $ddrawPath).VersionInfo.FileVersion
    }
    compileOnly = [bool]$CompileOnly
    compiled = $false
    executed = $false
    completed = $false
}
Write-Json (Join-Path $runDirectory 'receipt.json') $record
$compileArguments = @('/nologo', '/EHsc', '/std:c++17', '/MD', '/O2', '/W4', "/I$msvcRoot/include")
foreach ($part in @('ucrt', 'shared', 'um')) { $compileArguments += "/I$sdkRoot/Include/$sdkVersion/$part" }
$compileArguments += @($copiedSource, "/Fo$probePrefix.obj", "/Fe$probePrefix.exe", '/link', "/LIBPATH:$msvcRoot/lib/x64")
foreach ($part in @('ucrt', 'um')) { $compileArguments += "/LIBPATH:$sdkRoot/Lib/$sdkVersion/$part/x64" }
$compileArguments += @('ddraw.lib', 'dxguid.lib', 'gdi32.lib', 'user32.lib', 'kernel32.lib')
$record.compileArguments = $compileArguments
$compilerOutput = & $compiler @compileArguments 2>&1
$compileExit = $LASTEXITCODE
[System.IO.File]::WriteAllLines((Join-Path $runDirectory 'compile.log'), [string[]]@($compilerOutput | ForEach-Object { $_.ToString() }), $utf8)
$record.compileExitCode = $compileExit
$record.compiled = $compileExit -eq 0
if (-not $record.compiled) {
    Write-Json (Join-Path $runDirectory 'receipt.json') $record
    throw "Probe compilation failed with exit $compileExit; evidence preserved at $runDirectory."
}
$record.executableSha256 = (Get-FileHash -LiteralPath "$probePrefix.exe" -Algorithm SHA256).Hash.ToLowerInvariant()
if ($CompileOnly) {
    Write-Json (Join-Path $runDirectory 'receipt.json') $record
    [ordered]@{ compiled = $true; executed = $false; outputDirectory = $runDirectory } | ConvertTo-Json -Compress
    return
}

# Explicitly invoking this wrapper runs only the new probe. It creates no window or primary surface.
$record.executed = $true
Write-Json (Join-Path $runDirectory 'receipt.json') $record
$probeOutput = & "$probePrefix.exe" $paletteBinary $runDirectory 2> (Join-Path $runDirectory 'probe.stderr.txt')
$probeExit = $LASTEXITCODE
$rawPath = Join-Path $runDirectory 'probe.raw.jsonl'
[System.IO.File]::WriteAllLines($rawPath, [string[]]@($probeOutput | ForEach-Object { $_.ToString() }), $utf8)
$record.probeExitCode = $probeExit
$record.finishedUtc = (Get-Date).ToUniversalTime().ToString('o')
$record.rawJsonlSha256 = (Get-FileHash -LiteralPath $rawPath -Algorithm SHA256).Hash.ToLowerInvariant()
Write-Json (Join-Path $runDirectory 'receipt.json') $record
try {
    $rows = @($probeOutput | ForEach-Object { $_ | ConvertFrom-Json })
} catch {
    $record.parseError = $_.Exception.Message
    Write-Json (Join-Path $runDirectory 'receipt.json') $record
    throw "Probe output is not valid JSONL; preserved at $runDirectory."
}
$record.observations = $rows
$observations = @($rows | Where-Object { $_.type -eq 'observation' })
$results = @($rows | Where-Object { $_.type -eq 'result' })
$files = @()
foreach ($item in $observations) {
    if ($item.indicesFile -notmatch '^[a-z0-9-]+[.]indices[.]bin$') { throw 'Unexpected observation filename.' }
    $path = Join-Path $runDirectory $item.indicesFile
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw 'Missing raw index observation.' }
    $files += [ordered]@{
        case = $item.case
        name = $item.indicesFile
        bytes = (Get-Item -LiteralPath $path).Length
        sha256 = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
    }
}
$record.indexFiles = $files
$record.completed = $probeExit -eq 0 -and $observations.Count -eq 12 -and $results.Count -eq 1 -and
    $results[0].completed -eq $true -and $results[0].completedCases -eq 12 -and
    @($observations | Where-Object { $_.apiSucceeded -ne $true -or $_.saved -ne $true -or $_.indicesBytes -ne 307200 }).Count -eq 0 -and
    @($files | Where-Object { $_.bytes -ne 307200 }).Count -eq 0
Write-Json (Join-Path $runDirectory 'receipt.json') $record
if (-not $record.completed) { throw "Probe did not complete all cases; evidence preserved at $runDirectory." }
[ordered]@{
    completed = $true
    cases = $observations.Count
    outputDirectory = $runDirectory
    receiptSha256 = (Get-FileHash -LiteralPath (Join-Path $runDirectory 'receipt.json') -Algorithm SHA256).Hash.ToLowerInvariant()
} | ConvertTo-Json -Compress
