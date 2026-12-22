param(
    [switch]$SkipBuild,
    [string]$Filter = ""
)

$ErrorActionPreference = 'Stop'
$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$luauSrc = Join-Path $repo '.build\luau-0.750-src'
$luauLib = Join-Path $repo '.build\luau-0.750-build\Release\luau.lib'
$initPath = Join-Path $repo 'rust\env\init.lua'
$workDir = Join-Path $repo '.build\offline-tests'
$buildDir = Join-Path $repo '.build\offline-tests-build'

if (-not (Test-Path -LiteralPath $luauLib -PathType Leaf)) {
    throw "Pinned Luau 0.750 library is missing: $luauLib. Run scripts\build-luau-0750.ps1 first."
}
if (-not (Test-Path -LiteralPath $initPath -PathType Leaf)) {
    throw "Executor environment source is missing: $initPath"
}
New-Item -ItemType Directory -Path $workDir -Force | Out-Null

function Find-CMake {
    $command = Get-Command cmake -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    $candidates = @(
        'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe',
        'C:\Program Files\Microsoft Visual Studio\2022\Enterprise\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe',
        'C:\Program Files\Microsoft Visual Studio\2022\Professional\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe',
        'C:\Program Files\Microsoft Visual Studio\2022\Community\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe',
        'C:\Program Files\CMake\bin\cmake.exe'
    )
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) { return $candidate }
    }
    throw 'CMake is required for the offline test harness.'
}

$harness = Join-Path $buildDir 'Release\synapse_offline_tests.exe'
if (-not $SkipBuild -or -not (Test-Path -LiteralPath $harness -PathType Leaf)) {
    $cmake = Find-CMake
    $ninja = Get-Command ninja -ErrorAction SilentlyContinue
    $generatorArgs = if ($ninja) { @('-G', 'Ninja Multi-Config') } else { @('-G', 'Visual Studio 17 2022', '-A', 'x64') }
    & $cmake -S (Join-Path $repo 'tests') -B $buildDir @generatorArgs `
        "-DLUAU_SRC=$luauSrc" "-DLUAU_LIB=$luauLib"
    if ($LASTEXITCODE -ne 0) { throw 'Offline harness configure failed.' }
    & $cmake --build $buildDir --config Release --parallel 4
    if ($LASTEXITCODE -ne 0) { throw 'Offline harness build failed.' }
}
if (-not (Test-Path -LiteralPath $harness -PathType Leaf)) {
    throw "Offline harness was not produced: $harness"
}

function Normalize-Text([string]$text) {
    return ($text -replace "`r`n", "`n" -replace "`r", "`n")
}

$source = Normalize-Text ([IO.File]::ReadAllText($initPath, [Text.Encoding]::UTF8))

function Extract-Between([string]$startMarker, [string]$endMarker) {
    $start = $source.IndexOf($startMarker, [StringComparison]::Ordinal)
    if ($start -lt 0) { throw "Missing source marker: $startMarker" }
    $start += $startMarker.Length
    $end = $source.IndexOf($endMarker, $start, [StringComparison]::Ordinal)
    if ($end -lt 0) { throw "Missing source marker: $endMarker" }
    return $source.Substring($start, $end - $start).Trim()
}

$debugWrapper = Extract-Between "-- @wrapper debug.WRAPPER`n" "-- @wrapper drawing.WRAPPER"
$errorReporting = Extract-Between "-- @error-reporting start`n" "-- @error-reporting end"
$cryptoWrapper = Extract-Between "-- @wrapper crypto.WRAPPER`n" "-- @wrapper debug.WRAPPER"
$osWrapper = Extract-Between "-- @wrapper os.WRAPPER`n" "-- @wrapper origin.WRAPPER"
$protoTrampolineStart = 'local raw_getthreadidentity = getthreadidentity'
$protoTrampolineEnd = 'local native_runonthread = runonthread'
$protoTrampoline = $protoTrampolineStart + "`n" + (Extract-Between $protoTrampolineStart $protoTrampolineEnd)

$preludeSynStart = 'local syn_namespace = type(rawget(genv, "syn"))'
$preludeSynEnd = 'rawset(genv, "syn", syn_namespace)'
$preludeStartIndex = $source.IndexOf($preludeSynStart, [StringComparison]::Ordinal)
if ($preludeStartIndex -lt 0) { throw 'Missing prelude syn namespace block.' }
$preludeEndIndex = $source.IndexOf($preludeSynEnd, $preludeStartIndex, [StringComparison]::Ordinal)
if ($preludeEndIndex -lt 0) { throw 'Missing end of prelude syn namespace block.' }
$preludeEndIndex += $preludeSynEnd.Length
$preludeSyn = $source.Substring($preludeStartIndex, $preludeEndIndex - $preludeStartIndex)

$protoSynStart = "do`n    local syn = rawget(getgenv(), `"syn`")"
$protoSynStartIndex = $source.IndexOf($protoSynStart, [StringComparison]::Ordinal)
if ($protoSynStartIndex -lt 0) { throw 'Missing proto syn block.' }
$protoSynEnd = "    rawset(getgenv(), `"syn`", syn)`nend"
$protoSynEndIndex = $source.IndexOf($protoSynEnd, $protoSynStartIndex, [StringComparison]::Ordinal)
if ($protoSynEndIndex -lt 0) { throw 'Missing end of proto syn block.' }
$protoSynEndIndex += $protoSynEnd.Length
$protoSyn = $source.Substring($protoSynStartIndex, $protoSynEndIndex - $protoSynStartIndex)

$bit32ShimStart = 'local private_bit32 = bit32'
$bit32ShimEnd = '"saveinstance: bit32.byteswap unavailable")'
$bit32Shim = $bit32ShimStart + "`n" + (Extract-Between $bit32ShimStart $bit32ShimEnd) + $bit32ShimEnd

$debugWrapperPath = Join-Path $workDir 'debug_wrapper.lua'
$utf8 = New-Object System.Text.UTF8Encoding($false)
[IO.File]::WriteAllText($debugWrapperPath, ($debugWrapper + "`n"), $utf8)

function Expand-Case([string]$name, [hashtable]$replacements) {
    $template = Join-Path (Join-Path $PSScriptRoot 'cases') $name
    $text = Normalize-Text ([IO.File]::ReadAllText($template, [Text.Encoding]::UTF8))
    foreach ($key in $replacements.Keys) {
        $text = $text.Replace("-- @@$key@@", $replacements[$key])
    }
    if ($text -match '@@INSERT_') {
        throw "Template $name still has an unresolved insert marker."
    }
    $path = Join-Path $workDir $name
    [IO.File]::WriteAllText($path, $text, $utf8)
    return $path
}

$synCase = Expand-Case 'syn_api.lua' @{
    'INSERT_PRELUDE_SYN' = $preludeSyn
    'INSERT_PROTO_SYN' = $protoSyn
}
$errorCase = Expand-Case 'error_reporting.lua' @{
    'INSERT_ERROR_REPORTING' = $errorReporting
}
$cryptoCase = Expand-Case 'crypto_api.lua' @{
    'INSERT_CRYPTO_WRAPPER' = $cryptoWrapper
}
$trampolineCase = Expand-Case 'trampoline_api.lua' @{
    'INSERT_PROTO_TRAMPOLINE' = $protoTrampoline
    'INSERT_PROTO_SYN' = $protoSyn
}
$osCase = Expand-Case 'os_api.lua' @{
    'INSERT_OS_WRAPPER' = $osWrapper
}
$stockCase = Expand-Case 'stock_surface.lua' @{
    'INSERT_BIT32_SHIM' = $bit32Shim
}
$debugCase = Normalize-Text ([IO.File]::ReadAllText((Join-Path $PSScriptRoot 'cases\debug_fidelity.lua'), [Text.Encoding]::UTF8))
$debugCasePath = Join-Path $workDir 'debug_fidelity.lua'
[IO.File]::WriteAllText($debugCasePath, $debugCase, $utf8)

function Invoke-Harness([string[]]$arguments) {
    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = $harness
    $info.Arguments = ($arguments | ForEach-Object { '"' + ($_ -replace '"', '\"') + '"' }) -join ' '
    $info.UseShellExecute = $false
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.StandardOutputEncoding = [Text.Encoding]::UTF8
    $info.StandardErrorEncoding = [Text.Encoding]::UTF8
    $process = [System.Diagnostics.Process]::Start($info)
    $stdout = $process.StandardOutput.ReadToEnd()
    $stderr = $process.StandardError.ReadToEnd()
    $process.WaitForExit()
    return @{ Output = $stdout; Error = $stderr; Code = $process.ExitCode }
}

$failures = New-Object System.Collections.Generic.List[string]
function Run-ResultCase([string]$label, [string]$casePath) {
    if ($Filter -and $label -notlike "*$Filter*") { return }
    $result = Invoke-Harness @($debugWrapperPath, $casePath)
    $combined = $result.Output + $result.Error
    if ($result.Code -ne 0 -or $combined -notmatch 'RESULT passed=\d+ failed=0') {
        $failures.Add($label)
        Write-Output "FAIL $label"
        Write-Output $combined.Trim()
    } else {
        $summary = ($combined -split "`n" | Where-Object { $_ -match 'RESULT passed=' } | Select-Object -Last 1).Trim()
        Write-Output "ok   $label ($summary)"
    }
}

Run-ResultCase 'syn_api' $synCase
Run-ResultCase 'error_reporting' $errorCase
Run-ResultCase 'crypto_api' $cryptoCase
Run-ResultCase 'trampoline_api' $trampolineCase
Run-ResultCase 'os_api' $osCase
Run-ResultCase 'stock_surface' $stockCase
if (-not $Filter -or 'debug_fidelity' -like "*$Filter*") {
    $stock = Invoke-Harness @($debugWrapperPath, $debugCasePath, 'stock')
    $wrapped = Invoke-Harness @($debugWrapperPath, $debugCasePath)
    if ($stock.Code -ne 0 -or $wrapped.Code -ne 0 -or $stock.Error -ne '' -or $wrapped.Error -ne '' -or $stock.Output -cne $wrapped.Output) {
        $failures.Add('debug_fidelity')
        Write-Output 'FAIL debug_fidelity'
        if ($stock.Error) { Write-Output $stock.Error.Trim() }
        if ($wrapped.Error) { Write-Output $wrapped.Error.Trim() }
    } else {
        $lineCount = ($stock.Output -split "`n").Count
        Write-Output "ok   debug_fidelity (stock/wrapped matched, $lineCount lines)"
    }
}

if ($failures.Count -ne 0) {
    throw ("Offline test failures: " + ($failures -join ', '))
}
& (Join-Path $PSScriptRoot 'check-completions.ps1')
if ($LASTEXITCODE -ne 0) { throw 'Editor completion sync check failed.' }
Write-Output 'Offline tests passed.'
