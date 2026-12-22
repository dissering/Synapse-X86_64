param(
    [string]$RuntimeDll,
    [switch]$SkipNativeBuild
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $MyInvocation.MyCommand.Path
$project = Join-Path $repo 'ui\synapse-x\Synapse X\Synapse X.csproj'
$dotnet = Join-Path $repo '.tools\dotnet\dotnet.exe'
if (-not (Test-Path -LiteralPath $dotnet)) {
    $command = Get-Command dotnet -ErrorAction SilentlyContinue
    if (-not $command) { throw 'A .NET SDK is required to publish Synapse X.' }
    $dotnet = $command.Source
}
if (-not (& $dotnet --list-sdks)) {
    throw 'A .NET SDK is required to publish Synapse X. The project-local .tools/dotnet SDK is missing.'
}

function Resolve-InputPath([string]$value) {
    if ([IO.Path]::IsPathRooted($value)) { return [IO.Path]::GetFullPath($value) }
    return [IO.Path]::GetFullPath((Join-Path $repo $value))
}

if (-not $SkipNativeBuild -and [string]::IsNullOrWhiteSpace($RuntimeDll)) {
    $cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
    if (-not (Test-Path -LiteralPath $cargo)) {
        $command = Get-Command cargo -ErrorAction SilentlyContinue
        if (-not $command) { throw 'Cargo is required to build the executor DLL.' }
        $cargo = $command.Source
    }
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
$key = $runtimeHash.Substring(0, 12) + '-single'
$publish = Join-Path $repo ('.build\single-file-publish\' + $key)
New-Item -ItemType Directory -Path $publish -Force | Out-Null
$publishArgs = @(
    'publish', $project, '-c', 'Release', '-r', 'win-x64',
    '--self-contained', 'true', '-p:Platform=x64',
    '-p:PublishSingleFile=true', '-p:IncludeNativeLibrariesForSelfExtract=true',
    '-p:EnableCompressionInSingleFile=true', '-p:PublishReadyToRun=true',
    '-p:SatelliteResourceLanguages=en',
    '-p:PublishTrimmed=false', '-p:DebugType=None', '-p:DebugSymbols=false',
    "-p:ExecutorDllPath=$runtime", '-o', $publish
)
& $dotnet @publishArgs
if ($LASTEXITCODE -ne 0) { throw 'Single-file UI publish failed.' }

$publishedExe = Join-Path $publish 'Synapse X.exe'
if (-not (Test-Path -LiteralPath $publishedExe -PathType Leaf)) {
    throw "Single-file publish did not produce the UI executable: $publishedExe"
}
$publishedExtras = @(Get-ChildItem -LiteralPath $publish -Force | Where-Object {
    $_.Name -ne 'Synapse X.exe'
})
foreach ($extra in $publishedExtras) {
    Remove-Item -LiteralPath $extra.FullName -Recurse -Force
}
$publishedUnexpected = @(Get-ChildItem -LiteralPath $publish -Force | Where-Object {
    $_.Name -ne 'Synapse X.exe'
})
if ($publishedUnexpected.Count -ne 0) {
    throw "The publish folder contains unexpected items: $($publishedUnexpected.Name -join ', ')"
}

$releaseDir = Join-Path $repo 'release'
New-Item -ItemType Directory -Path $releaseDir -Force | Out-Null
foreach ($staleName in @('Injector.dll', 'synapse_x_executor.dll')) {
    $stale = Join-Path $releaseDir $staleName
    if (Test-Path -LiteralPath $stale) {
        Remove-Item -LiteralPath $stale -Recurse -Force
    }
}
$unexpected = @(Get-ChildItem -LiteralPath $releaseDir -Force | Where-Object {
    $_.Name -ne 'Synapse X.exe'
})
if ($unexpected.Count -ne 0) {
    throw "The release folder contains unexpected items: $($unexpected.Name -join ', ')"
}
$releaseExe = Join-Path $releaseDir 'Synapse X.exe'
Copy-Item -LiteralPath $publishedExe -Destination $releaseExe -Force
$releaseHash = (Get-FileHash -LiteralPath $releaseExe -Algorithm SHA256).Hash.ToLowerInvariant()
if ($releaseHash -ne (Get-FileHash -LiteralPath $publishedExe -Algorithm SHA256).Hash.ToLowerInvariant()) {
    throw 'Published UI hash mismatch.'
}
$manifest = [ordered]@{
    exe = $releaseExe
    exeSha256 = $releaseHash
    exeBytes = (Get-Item -LiteralPath $releaseExe).Length
    executorSha256 = $runtimeHash
    executorDllEmbedded = $true
    singleFileCompressed = $true
    readyToRun = $true
    embeddedDecompiler = 'Synapse v2.7'
    testsRun = $false
    liveGameActions = $false
}
$manifest | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $repo '.build\single-file-release.json')
Write-Output "Published UI: $releaseExe"
Write-Output "UI SHA256: $releaseHash"
Write-Output "UI bytes: $((Get-Item -LiteralPath $releaseExe).Length)"
Write-Output "Embedded DLL SHA256: $runtimeHash"
