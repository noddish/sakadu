#!/usr/bin/env bash
# 사카두 맥 앱(Swift 화면 + Rust 공용 코드)을 빌드해 Sakadu.app으로 묶는다.
#   1. Rust 연결부(mac-app/bridge) → 정적 라이브러리 target/<프로필>/libsakadu_bridge.a
#   2. swift build (mac-app/Package.swift) → 실행 파일
#   3. target/mac-app/<프로필>/Sakadu.app 으로 묶고 애드혹 서명 (공증 없음)
#
# 쓰는 법: mac-app/scripts/build.sh [debug|release] [--universal] [--open]
#   --universal: Apple 칩과 Intel 맥에서 모두 도는 앱 하나로 묶는다 (릴리스가 쓴다). 없으면 이 맥의 칩용만 빌드한다.
#     rustup의 두 대상이 있어야 한다: rustup target add aarch64-apple-darwin x86_64-apple-darwin
set -euo pipefail

MODE=debug
UNIVERSAL=
OPEN=
for arg in "$@"; do
  case "$arg" in
    debug | release) MODE=$arg ;;
    --universal) UNIVERSAL=1 ;;
    --open) OPEN=1 ;;
    *) echo "쓰는 법: build.sh [debug|release] [--universal] [--open]" >&2; exit 2 ;;
  esac
done

PKG=$(cd "$(dirname "$0")/.." && pwd)
ROOT=$(cd "$PKG/.." && pwd)
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)

export SAKADU_RUST_PROFILE=$MODE
# 링크할 때 실제 SDK 판을 찍게 SDK 자리를 넘긴다 (Package.swift의 sdkLink)
export SAKADU_SDK_PATH=$(xcrun --sdk macosx --show-sdk-path)
SDK_VER=$(xcrun --sdk macosx --show-sdk-version)

# 실행 파일을 빌드해 BIN에 그 자리를 적는다.
# build_bin           이 맥의 칩용
# build_bin <칩>      arm64 또는 x86_64용. 두 칩의 중간 파일이 섞이지 않게 빌드 폴더를 칩마다 따로 둔다
build_bin() {
  local arch=${1:-} dir
  local cargo_args=(--manifest-path "$ROOT/Cargo.toml" -p sakadu-bridge --locked)
  local swift_args=(--package-path "$PKG" -c "$MODE")
  if [ "$MODE" = release ]; then cargo_args+=(--release); fi
  export SAKADU_RUST_TARGET=
  if [ -n "$arch" ]; then
    case "$arch" in arm64) SAKADU_RUST_TARGET=aarch64-apple-darwin ;; *) SAKADU_RUST_TARGET=$arch-apple-darwin ;; esac
    cargo_args+=(--target "$SAKADU_RUST_TARGET")
    swift_args+=(--arch "$arch" --scratch-path "$PKG/.build/universal-$arch")
  fi

  cargo build "${cargo_args[@]}"
  dir=$(swift build "${swift_args[@]}" --show-bin-path)
  BIN="$dir/Sakadu"
  # Rust 라이브러리가 바뀌어도 swift build는 다시 링크하지 않는다: 실행 파일을 지워 늘 다시 링크하게 한다
  rm -f "$BIN"
  swift build "${swift_args[@]}"

  # 실행 파일에 찍힌 SDK 판이 실제 SDK와 다르면 멈춘다: 맥이 앱을 옛 모습(유리 효과 없음)으로 보여 준다
  if ! otool -l "$BIN" | grep -A4 LC_BUILD_VERSION | grep -qE "sdk $SDK_VER\$"; then
    echo "실행 파일의 SDK 판이 $SDK_VER가 아니에요 (Package.swift의 sdkLink 확인)" >&2
    exit 1
  fi
}

if [ -n "$UNIVERSAL" ]; then
  build_bin arm64
  ARM_BIN=$BIN
  build_bin x86_64
else
  build_bin
fi

APP="$ROOT/target/mac-app/$MODE/Sakadu.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
if [ -n "$UNIVERSAL" ]; then
  lipo -create -output "$APP/Contents/MacOS/Sakadu" "$ARM_BIN" "$BIN"
  lipo "$APP/Contents/MacOS/Sakadu" -verify_arch arm64 x86_64
else
  cp "$BIN" "$APP/Contents/MacOS/Sakadu"
fi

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
if [ -n "$OPEN" ]; then open "$APP"; fi
