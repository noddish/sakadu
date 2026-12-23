#!/usr/bin/env bash
# CI가 바뀐 파일 목록(한 줄에 하나, 표준 입력)을 보고 어느 검사를 돌릴지 정한다 (.github/workflows/ci.yml의 changes 작업).
# 내보내는 줄: windows=true|false, mac=true|false, office=true|false
#
# 건너뛸 곳만 적는다: 여기 없는 파일(공용 코드, Cargo.toml 등)은 Windows와 맥 검사를 둘 다 돌린다.
# 그래서 새 공용 파일이 생겨도 검사가 빠지지 않는다. Windows 전용 모듈을 새로 만들면 아래 목록에 더해야 맥 검사를 건너뛴다.
set -euo pipefail

windows=false
mac=false
office=false

while IFS= read -r f; do
  f=${f%$'\r'}
  [ -z "$f" ] && continue
  case "$f" in
    # 검사를 고르는 곳 자체가 바뀌면 모두 돌린다
    .github/workflows/ci.yml | scripts/ci-changes.sh)
      windows=true; mac=true; office=true ;;
    # Office 도우미: 본체 코드를 쓰지 않는 따로 된 작업 공간
    office/*)
      office=true ;;
    # 문서·시안: 빌드에 들어가지 않는다
    docs/* | design/* | *.md | LICENSE | .gitignore)
      ;;
    # 맥 전용: 맥 앱, 예전 맥 시제품, 맥에서만 빌드하는 공용 엔진 (src/lib.rs의 cfg(target_os = "macos"))
    mac-app/* | src/mac/* | src/mac.rs | scripts/mac-* \
      | src/archive_mac.rs | src/disks.rs | src/jobs.rs | src/jobs/* | src/search.rs | src/search/* | src/watch.rs)
      mac=true ;;
    # Windows 전용: Windows 실행 파일(src/main.rs)만 쓰는 모듈과 src/lib.rs의 cfg(windows) 모듈
    src/main.rs | src/app.rs | src/app/* | src/win.rs | src/win/* \
      | src/acl.rs | src/archive.rs | src/defaultfm.rs | src/droptarget.rs | src/folders.rs | src/gfx.rs \
      | src/logo.rs | src/office.rs | src/origin.rs | src/page.rs | src/popup.rs | src/service.rs | src/shell.rs \
      | src/space_probe.rs | src/stall.rs | src/testutil.rs | src/theme.rs | src/thumbs.rs | src/tray.rs | src/undo.rs | src/updater.rs)
      windows=true ;;
    # 그 밖(공용 코드, Cargo.toml·Cargo.lock, 다른 설정): 둘 다
    *)
      windows=true; mac=true ;;
  esac
done

echo "windows=$windows"
echo "mac=$mac"
echo "office=$office"
