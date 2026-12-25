param(
    [switch]$Check,
    [string]$OutputDirectory = (Join-Path ([System.IO.Path]::GetTempPath()) 'virtual-life-battle-hud-fill')
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
$originalHash = (Get-FileHash -LiteralPath (Join-Path $root 'research/original/N2Game.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
if ($originalHash -ne 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0') { throw 'Original PE identity changed.' }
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
$probePrefix = Join-Path $OutputDirectory 'battle-hud-fill'
$source = Join-Path $PSScriptRoot 'export-original-battle-hud-fill.cpp'
$compileArguments = @('/nologo', '/EHsc', '/std:c++17', '/MD', '/O2', "/I$msvcRoot/include")
foreach ($part in @('ucrt', 'shared', 'um')) { $compileArguments += "/I$sdkRoot/Include/$sdkVersion/$part" }
$compileArguments += @($source, "/Fo$probePrefix.obj", "/Fe$probePrefix.exe", '/link', "/LIBPATH:$msvcRoot/lib/x64")
foreach ($part in @('ucrt', 'um')) { $compileArguments += "/LIBPATH:$sdkRoot/Lib/$sdkVersion/$part/x64" }
$compileArguments += @('ddraw.lib', 'dxguid.lib', 'user32.lib', 'kernel32.lib')
& $compiler @compileArguments
if ($LASTEXITCODE -ne 0) { throw "Probe compilation failed: $LASTEXITCODE" }
# No HWND, display-mode change, primary surface, exclusive mode or original GUI.
$probeOutput = & "$probePrefix.exe"
$probeExit = $LASTEXITCODE
$probeOutput | Set-Content -LiteralPath "$probePrefix.raw.jsonl" -Encoding utf8
if ($probeExit -ne 0) { throw "Offscreen probe failed: $probeExit" }
$rows = @($probeOutput | ForEach-Object { $_ | ConvertFrom-Json })
$fills = @($rows | Where-Object { $_.type -eq 'fill' })
$expectedChanges = @(10,600,0,0,1639,1617,0,0)
if ($fills.Count -ne $expectedChanges.Count -or $rows[-1].passed -ne $true) { throw 'Incomplete fill observations.' }
for ($i=0; $i -lt $fills.Count; $i++) {
    if ($fills[$i].mismatches -ne 0 -or $fills[$i].changedPixels -ne $expectedChanges[$i]) { throw "Unexpected surface pixels for $($fills[$i].name)." }
    if ($expectedChanges[$i] -eq 0 -and $fills[$i].hresult -ne '88760096') { throw 'Expected invalid-rectangle rejection was not observed.' }
    if ($expectedChanges[$i] -ne 0 -and $fills[$i].hresult -ne '00000000') { throw 'Expected normal rectangle did not fill.' }
}
$record = [ordered]@{
    sourceSha256 = $originalHash
    method = 'Actual modern Windows offscreen DirectDraw color-fill observations for raw rectangle examples from the ordinary-battle HUD, plus zero-size controls. Original caller arguments and 00458E40 fallback are independently executed in original-battle-hud-draws.json. No original GUI or historical Win9x behavior is claimed.'
    originalFillFunction = '00458E40'
    originalCallSites = @('00430FA9','004310B8','00431473','00431511')
    fillFlags = '01000400'
    probeSourceSha256 = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash.ToLowerInvariant()
    observations = $rows
}
$text = ($record | ConvertTo-Json -Depth 30).Replace("`r`n","`n") + "`n"
$target = Join-Path $root 'tests/fixtures/original-battle-hud-fill.json'
if ($Check) {
    if ([System.IO.File]::ReadAllText($target) -cne $text) { throw 'Actual DirectDraw fill observations differ from the fixture.' }
} else {
    [System.IO.File]::WriteAllText($target,$text,[System.Text.UTF8Encoding]::new($false))
}
[ordered]@{ verified=$true; check=[bool]$Check; cases=$fills.Count; pixelComparisons=640*480*$fills.Count;
    fixtureSha256=(Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash.ToLowerInvariant() } | ConvertTo-Json -Compress
