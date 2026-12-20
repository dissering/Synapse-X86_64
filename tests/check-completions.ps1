$ErrorActionPreference = 'Stop'
$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$editorPath = Join-Path $repo 'ui\synapse-x\Synapse X\Resources\editor.html'
$apiPath = Join-Path $repo 'rust\env\api.d.lua'
$initPath = Join-Path $repo 'rust\env\init.lua'

foreach ($path in @($editorPath, $apiPath, $initPath)) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "Required file is missing: $path"
    }
}

$editor = [IO.File]::ReadAllText($editorPath, [Text.Encoding]::UTF8)
if ($editor -notmatch '<meta name="synapse-editor-api" content="\d+">') {
    throw 'editor.html is missing the synapse-editor-api version marker.'
}
$apiMatch = [regex]::Match($editor, '// BEGIN SYNAPSE API COMPLETIONS\r?\n(?<body>.*?)\r?\n\s*// END SYNAPSE API COMPLETIONS', [Text.RegularExpressions.RegexOptions]::Singleline)
if (-not $apiMatch.Success) { throw 'editor.html is missing the API completion markers.' }
$engineMatch = [regex]::Match($editor, '// BEGIN SYNAPSE COMPLETION ENGINE\r?\n(?<body>.*?)\r?\n\s*// END SYNAPSE COMPLETION ENGINE', [Text.RegularExpressions.RegexOptions]::Singleline)
if (-not $engineMatch.Success) { throw 'editor.html is missing the completion engine markers.' }

$labels = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
$duplicates = New-Object 'System.Collections.Generic.List[string]'
$functionCount = 0
$missingParams = New-Object 'System.Collections.Generic.List[string]'
foreach ($line in ($apiMatch.Groups['body'].Value -split "`r?`n")) {
    $m = [regex]::Match($line, '\{\s*label:\s*"(?<label>(?:[^"\\]|\\.)*)",\s*kind:\s*"(?<kind>(?:[^"\\]|\\.)*)"')
    if (-not $m.Success) { continue }
    $label = $m.Groups['label'].Value.Replace('\"', '"').Replace('\\', '\')
    if (-not $labels.Add($label)) { $duplicates.Add($label) }
    if ($m.Groups['kind'].Value -eq 'function') {
        $functionCount++
        if ($line -notmatch 'params:\s*\[') { $missingParams.Add($label) }
    }
}
if ($labels.Count -lt 600) { throw "editor.html has only $($labels.Count) completion entries." }
if ($duplicates.Count -ne 0) { throw ("Duplicate completion labels: " + (($duplicates | Sort-Object -Unique) -join ', ')) }
if ($missingParams.Count -ne 0) { throw ("Functions without parameter metadata: " + ($missingParams -join ', ')) }

$required = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
function Add-Required([string]$name) {
    if (-not [string]::IsNullOrWhiteSpace($name)) { [void]$required.Add($name) }
}

# api.d.lua: declared globals plus table members.
$api = [IO.File]::ReadAllText($apiPath, [Text.Encoding]::UTF8)
$api = [regex]::Replace($api, '(?s)--\[\[.*?\]\]', '')
$api = (($api -split "`r?`n" | ForEach-Object { ($_ -replace '--.*$', '') }) -join "`n")
foreach ($m in [regex]::Matches($api, 'declare\s+function\s+([A-Za-z_]\w*)\s*\(')) {
    $name = $m.Groups[1].Value
    if ($name.StartsWith('__')) { continue }
    Add-Required $name
}
foreach ($table in @(
    @{ Name = 'syn'; Prefix = 'syn.' },
    @{ Name = 'Drawing'; Prefix = 'Drawing.' },
    @{ Name = 'elixir'; Prefix = 'elixir.' }
)) {
    $m = [regex]::Match($api, 'declare\s+' + $table.Name + '\s*:\s*\{(?<body>[^}]*)\}', [Text.RegularExpressions.RegexOptions]::Singleline)
    if (-not $m.Success) { throw "Could not find declaration table: $($table.Name)" }
    foreach ($member in [regex]::Matches($m.Groups['body'].Value, '(?m)^\s*([A-Za-z_]\w*)\s*:')) {
        Add-Required ($table.Prefix + $member.Groups[1].Value)
    }
}

# init.lua: published globals, global functions, syn members, and V3/legacy crypto tables.
$init = [IO.File]::ReadAllText($initPath, [Text.Encoding]::UTF8)
foreach ($m in [regex]::Matches($init, '(?m)^publish\("([^"]+)"')) {
    Add-Required $m.Groups[1].Value
}
foreach ($m in [regex]::Matches($init, '(?m)^function\s+([A-Za-z_]\w*)\s*\(')) {
    Add-Required $m.Groups[1].Value
}
foreach ($m in [regex]::Matches($init, '(?m)^\s*syn_namespace\.([A-Za-z_]\w*)\s*=')) {
    Add-Required ('syn.' + $m.Groups[1].Value)
}
foreach ($m in [regex]::Matches($init, '(?m)^\s*syn\.([A-Za-z_]\w*)\s*=')) {
    Add-Required ('syn.' + $m.Groups[1].Value)
}

function Add-CryptV3([string]$member) {
    Add-Required ('syn.crypt.' + $member)
    Add-Required ('syn.crypto.' + $member)
}

foreach ($m in [regex]::Matches($init, '(?m)^v3crypt\.([A-Za-z_]\w*)\s*=|^function\s+v3crypt\.([A-Za-z_]\w*)\s*\(')) {
    $member = if ($m.Groups[1].Success) { $m.Groups[1].Value } else { $m.Groups[2].Value }
    Add-CryptV3 $member
}
foreach ($m in [regex]::Matches($init, '(?m)^\s*local\s+(base64_namespace|lz4_namespace|zstd_namespace)\s*=\s*\{(?<body>.*?)\}', [Text.RegularExpressions.RegexOptions]::Singleline)) {
    $prefix = switch ($m.Groups[1].Value) {
        'base64_namespace' { 'base64' }
        'lz4_namespace' { 'lz4' }
        'zstd_namespace' { 'zstd' }
    }
    foreach ($key in [regex]::Matches($m.Groups['body'].Value, '(?m)([A-Za-z_]\w*)\s*=')) {
        Add-CryptV3 ($prefix + '.' + $key.Groups[1].Value)
    }
}
$tablePrefixes = @{
    'crypt' = 'crypt.'
    'custom' = 'custom.'
    'hex_namespace' = 'hex.'
    'url_namespace' = 'url.'
    'derive' = 'derive.'
    'user' = 'user.'
    'user_prompt' = 'user.prompt.'
    'seal' = 'seal.'
    'sign' = 'sign.'
    'detached' = 'sign.detached.'
}
foreach ($m in [regex]::Matches($init, '(?m)^function\s+([A-Za-z_]\w*)\.([A-Za-z_]\w*)\s*\(')) {
    $tableName = $m.Groups[1].Value
    $member = $m.Groups[2].Value
    if (-not $tablePrefixes.ContainsKey($tableName)) { continue }
    $relative = $tablePrefixes[$tableName] + $member
    if ($tableName -eq 'crypt') {
        Add-Required $relative
    } elseif ($tableName -eq 'custom') {
        Add-Required ('crypt.' + $relative)
        Add-CryptV3 $relative
    } else {
        Add-CryptV3 $relative
    }
}
foreach ($m in [regex]::Matches($init, '(?m)^\s*crypt_ordered\.([A-Za-z_]\w*)\s*=')) {
    Add-Required ('crypt.base64.' + $m.Groups[1].Value)
}
foreach ($m in [regex]::Matches($init, '(?m)^\s*base64\.([A-Za-z_]\w*)\s*=')) {
    Add-Required ('base64.' + $m.Groups[1].Value)
}
# Explicit aliases exposed by init.lua that are not plain assignments.
foreach ($name in @('syn.trampolinecall', 'syn.crypt.base64encode', 'syn.crypt.base64decode', 'syn.crypt.base64_encode', 'syn.crypt.base64_decode', 'syn.crypt.generatebytes', 'syn.crypt.generatekey')) {
    Add-Required $name
    if ($name.StartsWith('syn.crypt.')) { Add-Required ($name.Replace('syn.crypt.', 'syn.crypto.')) }
}

$missing = @($required | Where-Object { -not $labels.Contains($_) } | Sort-Object)
if ($missing.Count -ne 0) {
    throw ("Missing editor completions for $($missing.Count) API functions: " + ($missing -join ', '))
}

$node = Get-Command node -ErrorAction SilentlyContinue
if (-not $node) {
    throw 'Node.js is required to run tests\editor-completions.test.js.'
}
& $node.Source (Join-Path $PSScriptRoot 'editor-completions.test.js')
if ($LASTEXITCODE -ne 0) { throw 'Editor completion behavior tests failed.' }

Write-Output "ok   completion_sync ($($labels.Count) labels, $functionCount functions, $($required.Count) required API names present)"
