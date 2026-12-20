$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$project = Join-Path $PSScriptRoot 'theme-merge\ThemeMergeTest.csproj'
$editor = Join-Path $repo 'ui\synapse-x\Synapse X\Resources\editor.html'

foreach ($path in @($project, $editor)) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing theme merge test input: $path" }
}

$dotnet = Join-Path $repo '.tools\dotnet\dotnet.exe'
if (-not (Test-Path -LiteralPath $dotnet -PathType Leaf)) {
    $command = Get-Command dotnet -ErrorAction SilentlyContinue
    if (-not $command) { throw 'A .NET SDK is required for the theme merge test.' }
    $dotnet = $command.Source
}

& $dotnet run --project $project -c Release -v q -- $editor
if ($LASTEXITCODE -ne 0) { throw "Theme merge test failed with exit code $LASTEXITCODE." }
