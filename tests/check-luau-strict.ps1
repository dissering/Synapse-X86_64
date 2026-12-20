$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$apiPath = Join-Path $repo 'rust\env\api.d.lua'
$stubsPath = Join-Path $PSScriptRoot 'luau\roblox_stubs.d.lua'
$strictCasePath = Join-Path $PSScriptRoot 'cases\strict_api.lua'
foreach ($path in @($apiPath, $stubsPath, $strictCasePath)) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing strict Luau check input: $path" }
}

$version = '1.71.0'
$downloadUrl = "https://github.com/JohnnyMorganz/luau-lsp/releases/download/$version/luau-lsp-win64.zip"
$expectedZipSha256 = '161e790671463b39b2f5060df1846c2e7cb1caa62bb579d0e49c695045cf1693'
$toolDir = Join-Path $repo '.build\tools\luau-lsp'
$toolExe = Join-Path $toolDir 'luau-lsp.exe'
$zipPath = Join-Path $toolDir 'luau-lsp-win64.zip'

function Test-LuauLsp {
    if (-not (Test-Path -LiteralPath $toolExe -PathType Leaf)) { return $false }
    try {
        $detected = (& $toolExe --version 2>&1 | Out-String).Trim()
        return $detected -eq $version
    } catch {
        return $false
    }
}

if (-not (Test-LuauLsp)) {
    New-Item -ItemType Directory -Path $toolDir -Force | Out-Null
    if (-not (Test-Path -LiteralPath $zipPath -PathType Leaf) -or
        (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant() -ne $expectedZipSha256) {
        Write-Output "Downloading luau-lsp $version..."
        if ($PSVersionTable.PSVersion.Major -ge 6) {
            Invoke-WebRequest -Uri $downloadUrl -OutFile $zipPath
        } else {
            Invoke-WebRequest -Uri $downloadUrl -OutFile $zipPath -UseBasicParsing
        }
    }
    $actualHash = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actualHash -ne $expectedZipSha256) {
        throw "luau-lsp archive checksum mismatch: expected $expectedZipSha256, got $actualHash"
    }
    Expand-Archive -LiteralPath $zipPath -DestinationPath $toolDir -Force
    if (-not (Test-LuauLsp)) { throw "luau-lsp $version failed to start after extraction." }
}

$strictDir = Join-Path $repo '.build\luau-strict'
New-Item -ItemType Directory -Path $strictDir -Force | Out-Null
$combinedDefinitions = Join-Path $strictDir 'api_with_stubs.d.lua'
$utf8 = New-Object System.Text.UTF8Encoding($false)
$stubs = [IO.File]::ReadAllText($stubsPath, [Text.Encoding]::UTF8).TrimStart([char]0xFEFF)
$api = [IO.File]::ReadAllText($apiPath, [Text.Encoding]::UTF8).TrimStart([char]0xFEFF)
[IO.File]::WriteAllText($combinedDefinitions, ($stubs.TrimEnd() + "`n`n" + $api + "`n"), $utf8)

& $toolExe analyze --platform=standard "--definitions=$combinedDefinitions" $strictCasePath
if ($LASTEXITCODE -ne 0) { throw "Strict Luau analysis failed with exit code $LASTEXITCODE." }
Write-Output "ok   luau_strict (luau-lsp $version, api.d.lua strict surface check)"
