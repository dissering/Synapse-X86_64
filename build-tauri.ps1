param(
    [string]$RuntimeDll,
    [switch]$SkipNativeBuild,
    [switch]$SkipInstall,
    [switch]$NoBundle
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $MyInvocation.MyCommand.Path
$ui = Join-Path $repo 'ui-tauri'
$srcTauri = Join-Path $ui 'src-tauri'
$releaseDir = Join-Path $repo 'release'
$releaseExe = Join-Path $releaseDir 'Synapse X.exe'
$executorName = 'synapse_x_executor.dll'

function Resolve-InputPath([string]$value) {
    if ([IO.Path]::IsPathRooted($value)) { return [IO.Path]::GetFullPath($value) }
    return [IO.Path]::GetFullPath((Join-Path $repo $value))
}

function Find-Cargo {
    $cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
    if (Test-Path -LiteralPath $cargo) { return $cargo }
    $command = Get-Command cargo -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    return $null
}

if (-not $SkipNativeBuild -and [string]::IsNullOrWhiteSpace($RuntimeDll)) {
    $cargo = Find-Cargo
    if (-not $cargo) { throw 'Cargo is required to build the executor DLL.' }
    Push-Location (Join-Path $repo 'rust')
    try {
        & $cargo build --release --offline -p synapse-x-executor
        if ($LASTEXITCODE -ne 0) { throw 'Executor DLL build failed.' }
    }
    finally { Pop-Location }
}

$runtime = if ([string]::IsNullOrWhiteSpace($RuntimeDll)) {
    Join-Path $repo 'rust\target\release\synapse_x_executor.dll'
} else { Resolve-InputPath $RuntimeDll }
if (-not (Test-Path -LiteralPath $runtime -PathType Leaf)) {
    throw "Required native component is missing: $runtime"
}
$runtimeHash = (Get-FileHash -LiteralPath $runtime -Algorithm SHA256).Hash.ToLowerInvariant()

$npm = Get-Command npm -ErrorAction SilentlyContinue
if (-not $npm) { throw 'npm is required for the Tauri UI.' }
$nodeModules = Join-Path $ui 'node_modules'
Push-Location $ui
try {
    if (-not $SkipInstall -and -not (Test-Path -LiteralPath $nodeModules)) {
        if (Test-Path -LiteralPath (Join-Path $ui 'package-lock.json')) {
            & npm ci
            if ($LASTEXITCODE -ne 0) {
                Write-Warning 'npm ci failed; retrying with npm install.'
                & npm install
                if ($LASTEXITCODE -ne 0) { throw 'The npm registry is unavailable.' }
            }
        }
        else {
            & npm install
            if ($LASTEXITCODE -ne 0) { throw 'The npm registry is unavailable.' }
        }
    }
    & npm run build
    if ($LASTEXITCODE -ne 0) { throw 'The Svelte frontend build failed.' }
}
finally { Pop-Location }

$cargo = Find-Cargo
$tauriCli = Join-Path $ui 'node_modules\.bin\tauri.cmd'
$cargoHasTauri = $false
if ($cargo) {
    # Redirected stderr from a native command can surface as an ErrorRecord,
    # which $ErrorActionPreference='Stop' would turn into a terminating error.
    try {
        & $cargo tauri --version *> $null
        $cargoHasTauri = ($LASTEXITCODE -eq 0)
    }
    catch {
        $cargoHasTauri = $false
    }
}

$exe = Join-Path $srcTauri 'target\release\synapse-x.exe'
$before = if (Test-Path -LiteralPath $exe) { (Get-Item -LiteralPath $exe).LastWriteTimeUtc } else { $null }
$tauriExit = 0
if (Test-Path -LiteralPath $tauriCli) {
    Push-Location $ui
    try {
        if ($NoBundle) { & npm run tauri build -- --no-bundle } else { & npm run tauri build }
        $tauriExit = $LASTEXITCODE
    }
    finally { Pop-Location }
}
elseif ($cargoHasTauri) {
    Push-Location $ui
    try {
        if ($NoBundle) { & $cargo tauri build --no-bundle } else { & $cargo tauri build }
        $tauriExit = $LASTEXITCODE
    }
    finally { Pop-Location }
}
else {
    if (-not $cargo) { throw 'The Tauri CLI and Cargo are both unavailable.' }
    Write-Warning 'The Tauri CLI is unavailable; building the executable with cargo build --release.'
    Push-Location $srcTauri
    try {
        & $cargo build --release
        $tauriExit = $LASTEXITCODE
    }
    finally { Pop-Location }
}

$fresh = (Test-Path -LiteralPath $exe) -and ((Get-Item -LiteralPath $exe).LastWriteTimeUtc -ne $before)
if ($tauriExit -ne 0) {
    # A bundling failure (NSIS/MSI tooling) still leaves a usable executable;
    # a compile failure leaves the old one, which must not be shipped.
    if ($fresh) { Write-Warning 'The Tauri bundling step failed, but the executable was rebuilt; continuing with it.' }
    else { throw 'The Tauri build failed.' }
}
if (-not (Test-Path -LiteralPath $exe)) {
    throw "The Tauri build did not produce $exe."
}

Copy-Item -LiteralPath $runtime -Destination (Join-Path (Split-Path -Parent $exe) $executorName) -Force

New-Item -ItemType Directory -Path $releaseDir -Force | Out-Null
$locked = $false
if (Test-Path -LiteralPath $releaseExe) {
    try {
        $stream = [IO.File]::Open($releaseExe, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
        $stream.Dispose()
    }
    catch { $locked = $true }
}
if ($locked) {
    Write-Warning "release\Synapse X.exe is locked (still running?); the Tauri build stays at $exe."
}
else {
    Copy-Item -LiteralPath $exe -Destination $releaseExe -Force
    Copy-Item -LiteralPath $runtime -Destination (Join-Path $releaseDir $executorName) -Force
    $releaseHash = (Get-FileHash -LiteralPath $releaseExe -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($releaseHash -ne (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()) {
        throw 'Published UI hash mismatch.'
    }
    Write-Output "Published UI: $releaseExe"
    Write-Output "UI SHA256: $releaseHash"
    Write-Output "UI bytes: $((Get-Item -LiteralPath $releaseExe).Length)"
    Write-Output "Executor DLL: $(Join-Path $releaseDir $executorName)"
}
Write-Output "Executor DLL SHA256: $runtimeHash"
Write-Output "Tauri UI: $exe"
