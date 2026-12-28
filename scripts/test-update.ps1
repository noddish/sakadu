# 업데이트를 처음부터 끝까지 해 본다 (Windows): 가짜 릴리스 서버를 띄우고, 실제 앱이 새 버전을 찾아 받고, 실행 중인 자신을 바꾸고,
# 새 버전으로 다시 켜지는지 본다. 알림은 앱이 스스로 누른다 (SAKADU_UPDATE_PRESS. 시험용 서버를 쓸 때만 듣는다).
#
#   cargo build --release; ./scripts/test-update.ps1
#
# 설정 폴더(%APPDATA%)와 설치 위치(%LOCALAPPDATA%)는 임시 폴더로 돌린다. 켜져 있는 사카두가 있으면 하지 않는다
param([string]$Exe = "target/release/sakadu.exe")
$ErrorActionPreference = "Stop"
if (Get-Process sakadu -ErrorAction SilentlyContinue) { throw "사카두가 켜져 있어요. 끄고 다시 해 주세요" }

$root = Split-Path $PSScriptRoot
$base = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [IO.Path]::GetTempPath() }
$work = Join-Path $base "sakadu 업데이트 $PID"
$app = Join-Path $work "내 앱 폴더"
$pack = Join-Path $work "pack"
$temp = Join-Path $work "temp"
New-Item -ItemType Directory $app, $pack, $temp, "$work/roaming", "$work/local" | Out-Null
$target = Join-Path $app "sakadu.exe"
$log = Join-Path $temp "sakadu.log"

function Hash($p) { (Get-FileHash $p -Algorithm SHA256).Hash }
function Wait-Until([string]$what, [scriptblock]$ok, [int]$seconds = 60) {
    $end = (Get-Date).AddSeconds($seconds)
    while (-not (& $ok)) {
        if ((Get-Date) -gt $end) { throw "기다려도 되지 않음: $what" }
        Start-Sleep -Milliseconds 250
    }
    Write-Host "통과 $what"
}
function Start-Server([string[]]$more) {
    $out = Join-Path $work "server-$(Get-Random).txt"
    $argv = @("`"$root/scripts/update-server.py`"", "`"$zip`"", "99.0.0") + $more
    $p = Start-Process python -ArgumentList $argv -RedirectStandardOutput $out -RedirectStandardError "$out.log" -PassThru -NoNewWindow
    Wait-Until "가짜 서버가 켜짐" { (Test-Path $out) -and (Get-Content $out -Raw) }
    @{ process = $p; url = (Get-Content $out -TotalCount 1).Trim(); log = "$out.log" }
}
# press: 1은 알림을 누르기, ask는 설정의 '지금 확인'까지 누르기
function Start-App([string]$url, [string]$press = "1") {
    $env:SAKADU_UPDATE_BASE = $url
    $env:SAKADU_UPDATE_PRESS = $press
    $p = Start-Process $target -PassThru
    Remove-Item Env:SAKADU_UPDATE_PRESS
    $p
}
function Stop-App($p) { Stop-Process -Id $p.Id; $p.WaitForExit() }
function Asked([string]$what) { (Test-Path $log) -and (Select-String -Path $log -SimpleMatch "update by hand: $what" -Quiet) }

# 새 버전: 같은 앱 뒤에 글자를 붙인 것 (실행은 되고 내용은 다르다)
Copy-Item $Exe $target
Copy-Item $Exe "$pack/sakadu.exe"
$bytes = [Text.Encoding]::ASCII.GetBytes("new build")
$f = [IO.File]::Open("$pack/sakadu.exe", "Append"); $f.Write($bytes, 0, $bytes.Length); $f.Close()
Copy-Item "$root/README.md", "$root/LICENSE" $pack
$zip = Join-Path $work "Sakadu-v99.0.0-windows-x64.zip"
Compress-Archive -Path "$pack/*" -DestinationPath $zip
$old = Hash $target
$new = Hash "$pack/sakadu.exe"
if ($old -eq $new) { throw "시험용 새 버전이 예전 것과 같음" }

$saved = @{}
foreach ($k in "APPDATA", "LOCALAPPDATA", "TEMP", "TMP", "SAKADU_LOG") { $saved[$k] = [Environment]::GetEnvironmentVariable($k) }
$env:APPDATA = "$work/roaming"; $env:LOCALAPPDATA = "$work/local"; $env:TEMP = $temp; $env:TMP = $temp; $env:SAKADU_LOG = "1"
$servers = @()
try {
    # 1) 받은 파일이 검사값과 다르면 바꾸지 않고 계속 돈다
    $s = Start-Server @("--bad-sum"); $servers += $s
    $p = Start-App $s.url
    Wait-Until "검사값이 다르면 설치하지 않음" { (Test-Path $log) -and (Select-String -Path $log -SimpleMatch "Some(Failed)" -Quiet) }
    if ((Hash $target) -ne $old) { throw "검사값이 다른데 파일이 바뀜" }
    if ($p.HasExited) { throw "앱이 꺼짐" }
    Stop-App $p

    # 2) 알리기를 꺼 두어도 '지금 확인'은 된다: 물을 수 없으면 그렇다고, 최신이면 최신이라고, 새 버전이 있으면 업데이트
    $prefs = "$work/roaming/Sakadu/update.txt"
    $on = Get-Content $prefs -Raw
    Set-Content $prefs ($on -replace "check=1", "check=0") -NoNewline
    if (-not (Select-String -Path $prefs -SimpleMatch "check=0" -Quiet)) { throw "알리기를 끄지 못함" }
    Stop-Process -Id $s.process.Id; $s.process.WaitForExit()
    Remove-Item $log
    $p = Start-App $s.url "ask"
    Wait-Until "꺼 두고 지금 확인: 물을 수 없으면 확인하지 못했다고 알림" { Asked "Some(Unknown)" }
    Stop-App $p
    $out = Join-Path $work "later"
    $s = Start-Server @("--hold", "`"$out`""); $servers += $s
    $p = Start-App $s.url "ask"
    Wait-Until "꺼 두고 지금 확인: 최신이면 최신이라고 알림" { Asked "Some(Latest)" }
    Stop-App $p
    New-Item -ItemType File $out | Out-Null
    $p = Start-App $s.url "ask"
    Wait-Until "꺼 두고 지금 확인: 새 버전으로 바뀜" { (Test-Path $target) -and (Hash $target) -eq $new }
    Wait-Until "예전 앱이 꺼지고 새 앱이 창을 띄움" { $p.HasExited -and @(Get-Process sakadu -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 }).Count -eq 1 }
    if (Select-String -Path $log -SimpleMatch "Some(Ready" -Quiet) { throw "꺼 두었는데 알림이 뜸" }
    Wait-Until "비켜 둔 예전 파일을 지움" { -not (Test-Path "$app/sakadu.old.exe") }
    Stop-App (Get-Process sakadu)
    Copy-Item $Exe $target -Force
    Set-Content $prefs $on -NoNewline

    # 3) 켜 둔 사이에 새 버전이 나오면, 창에 돌아왔을 때 바로 찾아 받아 바꾸고 다시 켠다 (10분을 기다리지 않는다)
    $out = Join-Path $work "released"
    $s = Start-Server @("--hold", "`"$out`""); $servers += $s
    $p = Start-App $s.url
    Wait-Until "켠 뒤 처음 물음" { Select-String -Path $s.log -SimpleMatch "HEAD /releases/latest" -Quiet }
    New-Item -ItemType File $out | Out-Null
    Start-Sleep -Seconds 3
    if (Select-String -Path $s.log -SimpleMatch ".sha256" -Quiet) { throw "창에 돌아오지 않았는데 새 버전을 찾음" }
    # 창을 떠났다가 돌아온 것과 같은 알림을 보낸다 (자동 빌드에서는 다른 앱이 창을 앞으로 가져올 수 없다)
    Wait-Until "앱이 창을 띄움" { $p.Refresh(); $p.MainWindowHandle -ne 0 }
    $user = Add-Type -Name User -Namespace Win -PassThru -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);'
    foreach ($on in 0, 1) { if (-not $user::PostMessageW($p.MainWindowHandle, 6, [IntPtr]$on, [IntPtr]::Zero)) { throw "창에 알리지 못함" } }
    Wait-Until "실행 파일이 새 버전으로 바뀜" { (Test-Path $target) -and (Hash $target) -eq $new }
    Wait-Until "예전 앱이 꺼짐" { $p.HasExited }
    Wait-Until "새 앱이 창을 띄움" { @(Get-Process sakadu -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $p.Id -and $_.MainWindowHandle -ne 0 }).Count -eq 1 }
    $now = Get-Process sakadu
    if ($now.Path -ne $target) { throw "다른 자리의 앱이 켜짐: $($now.Path)" }
    Wait-Until "비켜 둔 예전 파일을 지움" { -not (Test-Path "$app/sakadu.old.exe") }
    Wait-Until "받은 임시 폴더를 지움" { @(Get-ChildItem $temp -Directory -Filter "sakadu-update-*").Count -eq 0 }
    $left = (Get-ChildItem $app).Name -join ", "
    if ($left -ne "sakadu.exe") { throw "앱 폴더에 남은 것: $left" }
    if (-not (Test-Path "$work/roaming/Sakadu/session.txt")) { throw "예전 앱이 화면을 저장하지 않음" }
    Write-Host "통과 업데이트 전체"
    Write-Host "서버가 받은 요청:"; Get-Content $s.log | Write-Host
}
finally {
    foreach ($k in $saved.Keys) { [Environment]::SetEnvironmentVariable($k, $saved[$k]) }
    Get-Process sakadu -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $target } | Stop-Process -Force
    foreach ($s in $servers) { Stop-Process -Id $s.process.Id -Force -ErrorAction SilentlyContinue }
    if (Test-Path $log) { Write-Host "앱 기록:"; Get-Content $log | Select-Object -Last 60 | Write-Host }
}
