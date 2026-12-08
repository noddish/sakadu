# sakadu-office.exe에 들어가는 다른 꾸러미(코드·글꼴·자료)의 라이선스 고지를 한 파일로 모은다.
# 릴리스 묶음에 sakadu-office-notices.txt로 넣는다 (.github/workflows/release.yml). CI도 한 번 돌려 깨지지 않았는지 본다.
# 손으로 돌리기: powershell -File office/notices.ps1 -Out notices.txt (Windows PowerShell 5.1과 PowerShell 7 모두)
#
# Cargo.lock에 적힌 꾸러미마다 그 폴더의 LICENSE·COPYING·NOTICE 파일을 싣는다. Craft처럼 한 저장소에 여러 꾸러미가 있으면
# 라이선스가 저장소 맨 위에 있어서, 찾을 때까지 받아 둔 저장소의 맨 위(.cargo-ok가 있는 폴더)까지 올라간다.
# 글꼴의 라이선스(OFL 등)는 글꼴 옆에 있어서 fonts/와 assets/fonts/의 .txt도 싣는다.
# 같은 글은 한 번만 싣고, 그 글을 쓰는 꾸러미를 위에 적는다
param([Parameter(Mandatory = $true)][string]$Out)
$ErrorActionPreference = 'Stop'

$manifest = Join-Path $PSScriptRoot 'Cargo.toml'
$json = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc --manifest-path $manifest
if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
$meta = $json | ConvertFrom-Json
$used = @{}
foreach ($node in $meta.resolve.nodes) { $used[$node.id] = $true }

$noticeName = '^(LICEN[CS]E|COPYING|COPYRIGHT|NOTICE|UNLICENSE)'
function Get-NoticeFiles([string]$dir) {
    @(Get-ChildItem -LiteralPath $dir -File -ErrorAction SilentlyContinue | Where-Object { $_.Name -match $noticeName })
}

$texts = [ordered]@{}   # 글의 해시 → @{ Names; Text; Packages }
$rows = New-Object System.Collections.Generic.List[string]
$missing = New-Object System.Collections.Generic.List[string]
$packages = $meta.packages | Where-Object { $used[$_.id] -and $_.source } | Sort-Object name, version
foreach ($p in $packages) {
    $label = "$($p.name) $($p.version)"
    $dir = Split-Path -Parent $p.manifest_path
    $files = @(Get-NoticeFiles $dir)
    $root = $dir
    while (-not (Test-Path -LiteralPath (Join-Path $root '.cargo-ok'))) {
        $up = Split-Path -Parent $root
        if (-not $up -or $up -eq $root) { break }
        $root = $up
        if ($files.Count -eq 0) { $files = @(Get-NoticeFiles $root) }
    }
    foreach ($fonts in @((Join-Path $dir 'fonts'), (Join-Path $root 'assets\fonts'))) {
        $files += @(Get-ChildItem -LiteralPath $fonts -File -Filter *.txt -ErrorAction SilentlyContinue)
    }
    $source = if ($p.source -like 'git+*') { ($p.source -replace '^git\+', '' -replace '#.*$', '') } else { 'crates.io' }
    $rows.Add(("{0,-48} {1,-40} {2}" -f $label, $p.license, $source))
    if ($files.Count -eq 0) { $missing.Add($label) }
    foreach ($f in $files) {
        $text = [IO.File]::ReadAllText($f.FullName).Replace("`r`n", "`n").Trim()
        $key = $text.GetHashCode().ToString() + ':' + $text.Length
        if (-not $texts.Contains($key)) { $texts[$key] = @{ Names = @(); Text = $text; Packages = @() } }
        $entry = $texts[$key]
        if ($entry.Names -notcontains $f.Name) { $entry.Names += $f.Name }
        if ($entry.Packages -notcontains $label) { $entry.Packages += $label }
    }
}

$sb = New-Object System.Text.StringBuilder
$line = '=' * 100
[void]$sb.AppendLine('sakadu-office.exe - third-party notices')
[void]$sb.AppendLine('사카두의 훑어보기 도우미 sakadu-office.exe에 들어간 다른 꾸러미와 그 라이선스예요.')
[void]$sb.AppendLine('sakadu-office.exe is part of Sakadu (GPL-3.0-or-later). It is built from the packages below.')
[void]$sb.AppendLine('Their license and notice texts follow the list.')
[void]$sb.AppendLine('')
[void]$sb.AppendLine($line)
[void]$sb.AppendLine(("{0,-48} {1,-40} {2}" -f 'Package', 'License', 'Source'))
[void]$sb.AppendLine($line)
foreach ($r in $rows) { [void]$sb.AppendLine($r) }
if ($missing.Count -gt 0) {
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('No license file was found in these packages; their license is the one named in the list above:')
    [void]$sb.AppendLine('  ' + ($missing -join ', '))
}
foreach ($entry in $texts.Values) {
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine($line)
    [void]$sb.AppendLine(($entry.Names -join ', ') + ' - used by: ' + ($entry.Packages -join ', '))
    [void]$sb.AppendLine($line)
    [void]$sb.AppendLine($entry.Text)
}
$full = [IO.Path]::GetFullPath($Out)
[IO.File]::WriteAllText($full, $sb.ToString().Replace("`r`n", "`n").Replace("`n", "`r`n"), (New-Object System.Text.UTF8Encoding $true))
Write-Host ("{0}: {1} packages, {2} texts, {3} without a license file" -f $full, $rows.Count, $texts.Count, $missing.Count)
