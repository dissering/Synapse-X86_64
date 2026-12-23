# Applies a verified Synapse X update after the UI exits.
# The zip digest is checked again here because the archive can sit on disk
# while the user keeps working; only a matching archive is ever extracted.
param(
    [int]$TargetPid,
    [string]$TargetPath,
    [string]$WorkDir,
    [string]$ExpectedSha256,
    [string]$MarkerPath,
    [string]$ReleaseTag
)

$ErrorActionPreference = 'SilentlyContinue'
$zip = Join-Path $WorkDir 'payload.zip'
$extract = Join-Path $WorkDir 'payload'

function Remove-WorkDir {
    Remove-Item -LiteralPath $WorkDir -Recurse -Force -ErrorAction SilentlyContinue
}

# The exe and the executor DLL stay locked until the UI process is gone.
Wait-Process -Id $TargetPid -Timeout 600 -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 500
if (Get-Process -Id $TargetPid -ErrorAction SilentlyContinue) {
    exit 1
}

$expected = $ExpectedSha256.Trim().ToLowerInvariant()
if (-not (Test-Path -LiteralPath $zip)) {
    Remove-WorkDir
    exit 1
}
$actual = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
if ($actual -ne $expected) {
    Remove-WorkDir
    exit 1
}

Expand-Archive -LiteralPath $zip -DestinationPath $extract -Force
$newExe = Join-Path $extract 'Synapse X.exe'
if (-not (Test-Path -LiteralPath $newExe)) {
    $candidate = Get-ChildItem -LiteralPath $extract -Recurse -Filter 'Synapse X.exe' | Select-Object -First 1
    if ($candidate) { $newExe = $candidate.FullName }
}
$newDll = Join-Path $extract 'synapse_x_executor.dll'
if (-not (Test-Path -LiteralPath $newExe) -or -not (Test-Path -LiteralPath $newDll)) {
    Remove-WorkDir
    exit 1
}

$targetDir = Split-Path -Parent $TargetPath
if (-not $targetDir) { $targetDir = '.' }
$newHash = (Get-FileHash -LiteralPath $newExe -Algorithm SHA256).Hash.ToLowerInvariant()

# Antivirus and the still-closing process can hold the file for a moment, so
# the replace retries and only accepts a copy whose hash matches the payload.
$replaced = $false
for ($attempt = 0; $attempt -lt 30 -and -not $replaced; $attempt++) {
    Copy-Item -LiteralPath $newExe -Destination $TargetPath -Force
    if (Test-Path -LiteralPath $TargetPath) {
        $copied = (Get-FileHash -LiteralPath $TargetPath -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($copied -eq $newHash) { $replaced = $true }
    }
    if (-not $replaced) { Start-Sleep -Milliseconds 500 }
}
if (-not $replaced) {
    exit 1
}

# Remember what is installed: the exe's own version string may lag behind the
# release it came from.
if ($MarkerPath) {
    $markerDir = Split-Path -Parent $MarkerPath
    if ($markerDir -and -not (Test-Path -LiteralPath $markerDir)) {
        New-Item -ItemType Directory -Path $markerDir -Force | Out-Null
    }
    Set-Content -LiteralPath $MarkerPath -Value @("tag=$ReleaseTag", "exe=$newHash") -Encoding Ascii
}

$targetDll = Join-Path $targetDir 'synapse_x_executor.dll'
$dllHash = (Get-FileHash -LiteralPath $newDll -Algorithm SHA256).Hash.ToLowerInvariant()
$dllReplaced = $false
for ($attempt = 0; $attempt -lt 30 -and -not $dllReplaced; $attempt++) {
    Copy-Item -LiteralPath $newDll -Destination $targetDll -Force
    if (Test-Path -LiteralPath $targetDll) {
        $targetHash = (Get-FileHash -LiteralPath $targetDll -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($targetHash -eq $dllHash) { $dllReplaced = $true }
    }
    if (-not $dllReplaced) { Start-Sleep -Milliseconds 500 }
}

Start-Process -FilePath $TargetPath -WorkingDirectory $targetDir
Start-Sleep -Seconds 2
Remove-WorkDir
if ($dllReplaced) { exit 0 } else { exit 1 }
