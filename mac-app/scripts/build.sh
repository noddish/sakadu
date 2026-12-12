#!/usr/bin/env bash
# 사카두 맥 앱(Swift 화면 + Rust 공용 코드)을 빌드해 Sakadu.app으로 묶는다.
#   1. Rust 연결부(mac-app/bridge) → 정적 라이브러리 target/<프로필>/libsakadu_bridge.a
#   2. swift build (mac-app/Package.swift) → 실행 파일
#   3. target/mac-app/<프로필>/Sakadu.app 으로 묶고 애드혹 서명 (공증 없음)
#
# 쓰는 법: mac-app/scripts/build.sh [debug|release] [--open]
set -euo pipefail

MODE=${1:-debug}
OPEN=${2:-}
case "$MODE" in debug | release) ;; *) echo "debug 또는 release" >&2; exit 2 ;; esac

PKG=$(cd "$(dirname "$0")/.." && pwd)
ROOT=$(cd "$PKG/.." && pwd)
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)

if [ "$MODE" = release ]; then
  cargo build --manifest-path "$ROOT/Cargo.toml" -p sakadu-bridge --release --locked
else
  cargo build --manifest-path "$ROOT/Cargo.toml" -p sakadu-bridge --locked
fi

export SAKADU_RUST_PROFILE=$MODE
# 링크할 때 실제 SDK 판을 찍게 SDK 자리를 넘긴다 (Package.swift의 sdkLink)
export SAKADU_SDK_PATH=$(xcrun --sdk macosx --show-sdk-path)
BIN_DIR=$(swift build --package-path "$PKG" -c "$MODE" --show-bin-path)
# Rust 라이브러리가 바뀌어도 swift build는 다시 링크하지 않는다: 실행 파일을 지워 늘 다시 링크하게 한다
rm -f "$BIN_DIR/Sakadu"
swift build --package-path "$PKG" -c "$MODE"

# 실행 파일에 찍힌 SDK 판이 실제 SDK와 다르면 멈춘다: 맥이 앱을 옛 모습(유리 효과 없음)으로 보여 준다
SDK_VER=$(xcrun --sdk macosx --show-sdk-version)
if ! otool -l "$BIN_DIR/Sakadu" | grep -A4 LC_BUILD_VERSION | grep -qE "sdk $SDK_VER\$"; then
  echo "실행 파일의 SDK 판이 $SDK_VER가 아니에요 (Package.swift의 sdkLink 확인)" >&2
  exit 1
fi

APP="$ROOT/target/mac-app/$MODE/Sakadu.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN_DIR/Sakadu" "$APP/Contents/MacOS/Sakadu"

# 아이콘: Windows 아이콘(.ico)을 icns로 (안 되면 아이콘 없이)
ICON_TMP="$ROOT/target/mac-app/$MODE/icon"
rm -rf "$ICON_TMP" && mkdir -p "$ICON_TMP/AppIcon.iconset"
if sips -s format png "$ROOT/assets/sakadu.ico" --out "$ICON_TMP/icon.png" >/dev/null 2>&1; then
  for s in 16 32 128 256; do
    sips -z $s $s "$ICON_TMP/icon.png" --out "$ICON_TMP/AppIcon.iconset/icon_${s}x${s}.png" >/dev/null
    d=$((s * 2)); sips -z $d $d "$ICON_TMP/icon.png" --out "$ICON_TMP/AppIcon.iconset/icon_${s}x${s}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICON_TMP/AppIcon.iconset" -o "$APP/Contents/Resources/AppIcon.icns" 2>/dev/null || true
fi

sed "s/__VERSION__/$VERSION/g" "$PKG/Info.plist" > "$APP/Contents/Info.plist"
codesign --force --sign - "$APP" >/dev/null

echo "$APP"
if [ "$OPEN" = --open ]; then open "$APP"; fi
