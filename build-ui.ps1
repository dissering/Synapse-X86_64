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
$tovekSource = Join-Path $repo 'tools\tovek\bin\Tovek-V2.7-windows-x86_64'
$tovekHashes = [ordered]@{
    'web-server.exe' = '5e8e090766aeee227cc9579a1d086d825955e23a606795eeb58bab15c1990990'
    'luau-lifter.exe' = 'c964a5cb43bb94dbdc0daea574856cc3d944a5cbaecd63c8f7ba1f8a9a8d910a'
}
foreach ($name in $tovekHashes.Keys) {
    $file = Join-Path $tovekSource $name
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Tovek component is missing: $file" }
    if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant() -ne $tovekHashes[$name]) {
        throw "Tovek component hash mismatch: $file"
    }
}
if (-not (Test-Path -LiteralPath (Join-Path $tovekSource 'LICENSE.txt') -PathType Leaf)) {
    throw 'Tovek license is missing.'
}

$runtimeHash = (Get-FileHash -LiteralPath $runtime -Algorithm SHA256).Hash.ToLowerInvariant()
$key = $runtimeHash.Substring(0, 12) + '-' + $tovekHashes['web-server.exe'].Substring(0, 12)
$publish = Join-Path $repo ('.build\single-file-publish\' + $key)
New-Item -ItemType Directory -Path $publish -Force | Out-Null
$publishArgs = @(
    'publish', $project, '-c', 'Release', '-r', 'win-x64',
    '--self-contained', 'true', '-p:Platform=x64',
    '-p:PublishSingleFile=true', '-p:IncludeNativeLibrariesForSelfExtract=true',
    '-p:PublishTrimmed=false', '-p:DebugType=None',
    "-p:ExecutorDllPath=$runtime", '-o', $publish
)
& $dotnet @publishArgs
if ($LASTEXITCODE -ne 0) { throw 'Single-file UI publish failed.' }

$publishedExe = Join-Path $publish 'Synapse X.exe'
if (-not (Test-Path -LiteralPath $publishedExe -PathType Leaf)) {
    throw "Single-file publish did not produce the UI executable: $publishedExe"
}
foreach ($name in @('web-server.exe', 'luau-lifter.exe', 'LICENSE.txt')) {
    $publishedTovek = Join-Path $publish (Join-Path 'tovek' $name)
    if (-not (Test-Path -LiteralPath $publishedTovek -PathType Leaf)) {
        throw "Single-file publish omitted Tovek component: $publishedTovek"
    }
    if ($tovekHashes.Contains($name) -and
        (Get-FileHash -LiteralPath $publishedTovek -Algorithm SHA256).Hash.ToLowerInvariant() -ne $tovekHashes[$name]) {
        throw "Published Tovek component hash mismatch: $publishedTovek"
    }
}
$releaseDir = Join-Path $repo 'release'
New-Item -ItemType Directory -Path $releaseDir -Force | Out-Null
$staleSidecar = Join-Path $releaseDir 'Injector.dll'
if (Test-Path -LiteralPath $staleSidecar) {
    Remove-Item -LiteralPath $staleSidecar -Force
}
$unexpected = @(Get-ChildItem -LiteralPath $releaseDir -Force | Where-Object {
    $_.Name -notin @('Synapse X.exe', 'tovek')
})
if ($unexpected.Count -ne 0) {
    throw "The release folder contains unexpected items: $($unexpected.Name -join ', ')"
}
$releaseTovek = Join-Path $releaseDir 'tovek'
if (Test-Path -LiteralPath $releaseTovek) {
    $unexpectedTovek = @(Get-ChildItem -LiteralPath $releaseTovek -Force | Where-Object {
        $_.Name -notin @('web-server.exe', 'luau-lifter.exe', 'LICENSE.txt')
    })
    if ($unexpectedTovek.Count -ne 0) {
        throw "The release Tovek folder contains unexpected items: $($unexpectedTovek.Name -join ', ')"
    }
} else {
    New-Item -ItemType Directory -Path $releaseTovek -Force | Out-Null
}
$releaseExe = Join-Path $releaseDir 'Synapse X.exe'
Copy-Item -LiteralPath $publishedExe -Destination $releaseExe -Force
foreach ($name in @('web-server.exe', 'luau-lifter.exe', 'LICENSE.txt')) {
    Copy-Item -LiteralPath (Join-Path $publish (Join-Path 'tovek' $name)) -Destination (Join-Path $releaseTovek $name) -Force
}
$releaseHash = (Get-FileHash -LiteralPath $releaseExe -Algorithm SHA256).Hash.ToLowerInvariant()
if ($releaseHash -ne (Get-FileHash -LiteralPath $publishedExe -Algorithm SHA256).Hash.ToLowerInvariant()) {
    throw 'Published UI hash mismatch.'
}
foreach ($name in $tovekHashes.Keys) {
    if ((Get-FileHash -LiteralPath (Join-Path $releaseTovek $name) -Algorithm SHA256).Hash.ToLowerInvariant() -ne $tovekHashes[$name]) {
        throw "Release Tovek component hash mismatch: $name"
    }
}
$manifest = [ordered]@{
    exe = $releaseExe
    exeSha256 = $releaseHash
    executorSha256 = $runtimeHash
    executorDllEmbedded = $true
    injectorEmbedded = $false
    tovekServer = (Join-Path $releaseTovek 'web-server.exe')
    tovekServerSha256 = $tovekHashes['web-server.exe']
    tovekLifterSha256 = $tovekHashes['luau-lifter.exe']
    testsRun = $false
    liveGameActions = $false
}
$manifest | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $repo '.build\two-file-release.json')
Write-Output "Published UI: $releaseExe"
Write-Output "Published Tovek server: $(Join-Path $releaseTovek 'web-server.exe')"
Write-Output "UI SHA256: $releaseHash"
Write-Output "Embedded DLL SHA256: $runtimeHash"
