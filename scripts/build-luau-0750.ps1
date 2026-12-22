# Builds the exact upstream Luau 0.750 compiler and VM for the native runtimes.
                                                                               
param([switch]$Force)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$source = Join-Path $repo '.build\luau-0.750-src'
$build = Join-Path $repo '.build\luau-0.750-build'
$library = Join-Path $build 'Release\luau.lib'
$manifestPath = Join-Path $build 'luau.manifest.json'
$tag = '0.750'
$commit = 'd87dca357ec377579c12e68651356f7d08fbedfb'

function Assert-Exit([string]$step) {
    if ($LASTEXITCODE -ne 0) { throw "$step failed with exit code $LASTEXITCODE" }
}

$git = (Get-Command git -ErrorAction Stop).Source
if (-not (Test-Path -LiteralPath $source)) {
    New-Item -ItemType Directory -Path (Split-Path -Parent $source) -Force | Out-Null
    & $git clone --depth 1 --branch $tag --single-branch https://github.com/luau-lang/luau.git $source
    Assert-Exit 'Luau clone'
}
if (-not (Test-Path -LiteralPath (Join-Path $source '.git'))) {
    throw "Luau source directory is not a Git checkout: $source"
}
$actualCommit = (& $git -C $source rev-parse HEAD).Trim()
Assert-Exit 'Luau commit lookup'
if ($actualCommit -ne $commit) {
    throw "Luau source commit mismatch: expected $commit, got $actualCommit"
}
$dirty = & $git -C $source status --porcelain
Assert-Exit 'Luau source status'
if ($dirty) { throw "Luau source has modified or untracked files: $source" }

if (-not $Force -and (Test-Path -LiteralPath $library -PathType Leaf) -and
    (Test-Path -LiteralPath $manifestPath -PathType Leaf)) {
    $manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
    $hash = (Get-FileHash -LiteralPath $library -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($manifest.tag -eq $tag -and $manifest.commit -eq $commit -and
        $manifest.sha256 -eq $hash -and $manifest.architecture -eq 'x64' -and
        $manifest.runtime -eq 'dynamic' -and $manifest.externC -eq $false) {
        Write-Output "Luau $tag verified: $library ($hash)"
        return
    }
}

$cmakeCommand = Get-Command cmake -ErrorAction SilentlyContinue
$cmake = if ($cmakeCommand) { $cmakeCommand.Source } else {
    'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe'
}
if (-not (Test-Path -LiteralPath $cmake -PathType Leaf)) {
    throw 'CMake is required to build Luau 0.750.'
}
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (Test-Path -LiteralPath $vswhere -PathType Leaf) {
    $installation = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    Assert-Exit 'Visual Studio lookup'
    if (-not $installation) { throw 'Visual Studio C++ x64 tools are required.' }
    $vcTools = Join-Path $installation 'VC\Tools\MSVC'
    $toolset = Get-ChildItem -LiteralPath $vcTools -Directory | Sort-Object Name -Descending | Select-Object -First 1
    $libTool = Join-Path $toolset.FullName 'bin\Hostx64\x64\lib.exe'
} else {
    $libCommand = Get-Command lib.exe -ErrorAction SilentlyContinue
    if (-not $libCommand) { throw 'Visual Studio lib.exe is required to merge the Luau archives.' }
    $libTool = $libCommand.Source
}
if (-not (Test-Path -LiteralPath $libTool -PathType Leaf)) { throw "lib.exe not found: $libTool" }

$ninja = Get-Command ninja -ErrorAction SilentlyContinue
$generatorArgs = if ($ninja) { @('-G', 'Ninja Multi-Config') } else { @('-G', 'Visual Studio 17 2022', '-A', 'x64') }
& $cmake -S $source -B $build @generatorArgs `
    -DLUAU_BUILD_CLI=OFF -DLUAU_BUILD_TESTS=OFF -DLUAU_BUILD_WEB=OFF `
    -DLUAU_BUILD_SHARED=OFF -DLUAU_STATIC_CRT=OFF -DLUAU_EXTERN_C=OFF
Assert-Exit 'Luau configure'
& $cmake --build $build --config Release --target Luau.Compiler Luau.VM --parallel 4
Assert-Exit 'Luau build'

$archiveNames = @('Luau.Compiler', 'Luau.Ast', 'Luau.Bytecode', 'Luau.Common', 'Luau.VM')
$archives = foreach ($name in $archiveNames) {
    $archive = Join-Path $build "Release\$name.lib"
    if (-not (Test-Path -LiteralPath $archive -PathType Leaf)) { throw "Luau archive missing: $archive" }
    $archive
}
& $libTool /NOLOGO "/OUT:$library" @archives
Assert-Exit 'Luau archive merge'
if (-not (Test-Path -LiteralPath $library -PathType Leaf)) { throw "Luau merged archive missing: $library" }

$hash = (Get-FileHash -LiteralPath $library -Algorithm SHA256).Hash.ToLowerInvariant()
$manifest = [ordered]@{
    source = 'https://github.com/luau-lang/luau.git'
    tag = $tag
    commit = $commit
    architecture = 'x64'
    configuration = 'Release'
    runtime = 'dynamic'
    externC = $false
    archives = $archiveNames
    sha256 = $hash
    bytes = (Get-Item -LiteralPath $library).Length
    cmake = (& $cmake --version | Select-Object -First 1)
    libTool = $libTool
}
$manifest | ConvertTo-Json -Depth 3 | Set-Content -LiteralPath $manifestPath -Encoding utf8
Write-Output "Luau $tag built from $commit`: $library ($hash)"
