#!/usr/bin/env bash
# 업데이트를 처음부터 끝까지 해 본다 (맥): 가짜 릴리스 서버를 띄우고, 실제 앱이 새 버전을 찾아 받고, 도는 중인 자신을 바꾸고,
# 새 버전으로 다시 켜지는지 본다. 알림은 앱이 스스로 누른다 (SAKADU_UPDATE_PRESS. 시험용 서버를 쓸 때만 듣는다).
#
#   mac-app/scripts/build.sh release --universal; scripts/mac-test-update.sh [Sakadu.app]
#
# 다시 켜진 앱은 진짜 설정 폴더를 읽고 쓴다: 자동 빌드의 맥에서만 한다 (내 맥에서 하려면 CI=true를 준다)
set -euo pipefail
[ -n "${CI:-}" ] || { echo "자동 빌드의 맥에서만 해요. 이 맥의 사카두 설정을 써도 되면 CI=true를 붙여 주세요" >&2; exit 2; }

ROOT=$(cd "$(dirname "$0")/.." && pwd)
SRC=${1:-$ROOT/target/mac-app/release/Sakadu.app}
WORK=$(cd "$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/sakadu-update.XXXXXX")" && pwd -P)
APP="$WORK/내 앱 폴더/Sakadu.app"
LOG="$WORK/sakadu.log"
NAME=Sakadu-v99.0.0-macos-universal
SERVERS=()
PREFS="$HOME/Library/Application Support/Sakadu/update.txt"
CHANGED=

# 시험이 바꾼 '새 버전 알리기' 설정을 되돌린다
restore_prefs() {
  [ -n "$CHANGED" ] || return 0
  if [ -f "$WORK/prefs" ]; then cp "$WORK/prefs" "$PREFS"; else rm -f "$PREFS"; fi
  CHANGED=
}

# 이 시험이 띄운 앱만: 임시 폴더의 앱에서 도는 것 (한글 폴더 이름은 맥이 풀어 쓴 꼴로 바꿀 수 있어 견주지 않는다)
pids() { pgrep -f "$(basename "$WORK")/.*/Contents/MacOS/Sakadu" || true; }
finish() {
  local code=$?
  for p in ${SERVERS[@]+"${SERVERS[@]}"} $(pids); do kill "$p" 2>/dev/null || true; done
  if [ $code -ne 0 ]; then
    echo "실패 업데이트 시험 (코드 $code)"
    echo "앱 기록:"; tail -40 "$LOG" 2>/dev/null || true
    echo "서버 기록:"; cat "$WORK"/server*.log 2>/dev/null || true
    ls -la "$WORK" "$(dirname "$APP")" || true
  fi
  restore_prefs
  rm -rf "$WORK"
}
trap finish EXIT

until_ok() { # 말, 명령… (60초까지)
  local what=$1 i
  shift
  for ((i = 0; i < 240; i++)); do
    if "$@"; then echo "통과 $what"; return 0; fi
    sleep 0.25
  done
  echo "실패 기다려도 되지 않음: $what"
  return 1
}
version() { plutil -extract CFBundleShortVersionString raw "$1/Contents/Info.plist" 2>/dev/null; }
serve() { # 이름, 덧붙일 인자… → URL에 주소
  local out="$WORK/server-$1.txt"
  python3 "$ROOT/scripts/update-server.py" "$WORK/$NAME.zip" 99.0.0 "${@:2}" >"$out" 2>"$WORK/server-$1.log" &
  SERVERS+=($!)
  until_ok "가짜 서버가 켜짐 ($1)" test -s "$out"
  URL=$(head -1 "$out")
}
# launch [ask]: 알림을 스스로 누른다. ask면 '지금 확인'까지 누른다
launch() { open -n -g --env "TEMP=$WORK" --env SAKADU_LOG=1 --env "SAKADU_UPDATE_PRESS=${1:-1}" --env "SAKADU_UPDATE_BASE=$URL" "$APP"; }
stop() { kill "$(pids)"; until_ok "시험을 위해 앱을 끔" none_running; }
one_running() { [ "$(pids | wc -l)" -eq 1 ]; }
none_running() { [ -z "$(pids)" ]; }
updated() { [ "$(version "$APP")" = 99.0.0 ]; }
replaced() { one_running && [ "$(pids)" != "$OLD" ]; }

# 지금 앱: 이 맥 안의 http 서버에 묻게만 풀어 준다 (맥은 앱이 http로 묻는 것을 막는다. 진짜 주소는 https라 앱에는 넣지 않는다)
prepare() {
  rm -rf "$APP"
  ditto "$SRC" "$APP"
  plutil -insert NSAppTransportSecurity -json '{"NSAllowsLocalNetworking":true}' "$APP/Contents/Info.plist"
  codesign --force --sign - "$APP"
}
mkdir -p "$(dirname "$APP")" "$WORK/$NAME"
prepare
# 새 버전: 같은 앱의 버전만 바꾼 것. 릴리스처럼 폴더로 감싸 묶는다 (release.yml)
ditto "$SRC" "$WORK/$NAME/Sakadu.app"
plutil -replace CFBundleShortVersionString -string 99.0.0 "$WORK/$NAME/Sakadu.app/Contents/Info.plist"
codesign --force --sign - "$WORK/$NAME/Sakadu.app"
cp "$ROOT/README.md" "$ROOT/LICENSE" "$WORK/$NAME/"
ditto -c -k --keepParent "$WORK/$NAME" "$WORK/$NAME.zip"
BEFORE=$(version "$APP")

# 1) 받은 파일이 검사값과 다르면 바꾸지 않고 계속 돈다
serve bad --bad-sum
launch
until_ok "검사값이 다르면 설치하지 않음" grep -q "Some(Failed)" "$LOG"
[ "$(version "$APP")" = "$BEFORE" ] || { echo "실패 검사값이 다른데 앱이 바뀜"; exit 1; }
until_ok "앱은 계속 돎" one_running
stop

# 2) 알리기를 꺼 두어도 '지금 확인'은 된다: 물을 수 없으면 그렇다고, 최신이면 최신이라고, 새 버전이 있으면 업데이트
mkdir -p "$(dirname "$PREFS")"
if [ -f "$PREFS" ]; then cp "$PREFS" "$WORK/prefs"; fi
CHANGED=1
printf 'sakadu-update 1\ncheck=0\n' >"$PREFS"
kill "${SERVERS[0]}"
rm -f "$LOG"
launch ask
until_ok "꺼 두고 지금 확인: 물을 수 없으면 확인하지 못했다고 알림" grep -qF "update by hand: Some(Unknown)" "$LOG"
stop
serve off --hold "$WORK/later"
launch ask
until_ok "꺼 두고 지금 확인: 최신이면 최신이라고 알림" grep -qF "update by hand: Some(Latest)" "$LOG"
stop
touch "$WORK/later"
launch ask
until_ok "앱이 켜짐" one_running
OLD=$(pids)
until_ok "꺼 두고 지금 확인: 새 버전으로 바뀜" updated
until_ok "예전 앱이 꺼지고 새 앱이 켜짐" replaced
! grep -qF "Some(Ready" "$LOG" || { echo "실패 꺼 두었는데 알림이 뜸"; exit 1; }
stop
restore_prefs
prepare

# 3) 켜 둔 사이에 새 버전이 나오면, 앱에 돌아왔을 때 바로 찾아 받아 바꾸고 다시 켠다 (10분을 기다리지 않는다)
serve good --hold "$WORK/released"
launch
until_ok "앱이 켜짐" one_running
OLD=$(pids)
until_ok "켠 뒤 처음 물음" grep -q "HEAD /releases/latest" "$WORK/server-good.log"
touch "$WORK/released"
open -a Finder
sleep 3
! grep -q ".sha256" "$WORK/server-good.log" || { echo "실패 앱에 돌아오지 않았는데 새 버전을 찾음"; exit 1; }
open "$APP"
until_ok "앱이 새 버전으로 바뀜" updated
until_ok "예전 앱이 꺼지고 새 앱이 켜짐" replaced
sleep 5
until_ok "새 앱이 계속 돎" replaced
codesign --verify --strict "$APP"
echo "통과 새 앱의 서명이 온전함"
[ "$(ls "$(dirname "$APP")")" = Sakadu.app ] || { echo "실패 앱 옆에 남은 것이 있음"; exit 1; }
[ "$(grep -c "GET /blob" "$WORK/server-good.log")" -eq 1 ] || { echo "실패 새 앱이 다시 업데이트함"; exit 1; }
echo "통과 업데이트 전체"
echo "서버가 받은 요청:"; cat "$WORK/server-good.log"
