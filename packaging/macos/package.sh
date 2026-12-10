#!/usr/bin/env bash
# Build, sign and (optionally) notarize the macOS release artifacts:
#
#   $DIST/kaleiform-<version>-macos-<arch>.dmg            虹构.app on a drag-to-Applications DMG
#   $DIST/kaleiform-cli-<version>-macos-<arch>.zip        the command-line tools
#
# Usage: packaging/macos/package.sh [--arch universal|arm64|aarch64|x86_64] [--skip-build]
#
# Signing (env):
#   MACOS_SIGN_IDENTITY   codesign identity (name or SHA-1). Default "-" = ad-hoc (local testing;
#                         Gatekeeper will reject the result on other Macs). In CI, import-cert.sh sets it.
#   MACOS_KEYCHAIN        keychain holding the identity (optional)
# Notarization (env; all three needed, and a real identity):
#   APPLE_ID, APPLE_PASSWORD (app-specific password), APPLE_TEAM_ID
set -euo pipefail
# shellcheck source=../env.sh
. "$(dirname "${BASH_SOURCE[0]}")/../env.sh"
HERE="$ROOT/packaging/macos"

ARCH=universal
SKIP_BUILD=0
while [ $# -gt 0 ]; do
  case "$1" in
    --arch) ARCH="$2"; shift 2 ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    -h | --help) sed -n '2,16p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
case "$ARCH" in
  universal) TARGETS=(aarch64-apple-darwin x86_64-apple-darwin) ;;
  arm64|aarch64) TARGETS=(aarch64-apple-darwin) ;;
  x86_64) TARGETS=(x86_64-apple-darwin) ;;
  *) echo "unknown --arch $ARCH" >&2; exit 2 ;;
esac

# Keep in sync with LSMinimumSystemVersion in Info.plist.in.
export MACOSX_DEPLOYMENT_TARGET=11.0
export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }--remap-path-prefix=$HOME=/build/home --remap-path-prefix=/private/tmp=/build/tmp"
export CARGO_PROFILE_RELEASE_STRIP=debuginfo
IDENTITY="${MACOS_SIGN_IDENTITY:--}"
SHORT_VERSION="${VERSION%%-*}"
BUILD_VERSION="${KALEIFORM_MACOS_BUILD_VERSION:-$SHORT_VERSION}"
if ! printf '%s\n' "$BUILD_VERSION" | grep -Eq '^[0-9]+(\.[0-9]+){0,2}$'; then
  echo 'error: expected a numeric macOS bundle build version' >&2
  exit 1
fi
# File-provider folders can attach FinderInfo to bundles while they are signed.
WORK="$(mktemp -d "${TMPDIR:-/tmp}/kaleiform-macos-package.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
APP="$WORK/虹构.app"
DMG="$DIST/kaleiform-$VERSION-macos-$ARCH.dmg"
CLI_ZIP="$DIST/kaleiform-cli-$VERSION-macos-$ARCH.zip"
APP_ZIP="$DIST/kaleiform-$VERSION-macos-$ARCH.zip"

NOTARIZE=0
if [ "$IDENTITY" = "-" ]; then
  warn "macOS: ad-hoc signing (no MACOS_SIGN_IDENTITY); artifacts are not notarized"
elif [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_PASSWORD:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ]; then
  NOTARIZE=1
else
  warn "macOS: APPLE_ID / APPLE_PASSWORD / APPLE_TEAM_ID incomplete; signed but not notarized"
fi

echo "==> Kaleiform $VERSION for macOS ($ARCH), identity: $IDENTITY, notarize: $NOTARIZE"

# ---- build -------------------------------------------------------------------------------------
if [ "$SKIP_BUILD" = 0 ]; then
  args=()
  for t in "${TARGETS[@]}"; do args+=(--target "$t"); done
  (cd "$ROOT" && cargo build --release --locked -p vectorcraft -p vectorcraft-cli "${args[@]}")
fi

mkdir -p "$WORK/bin"
for bin in vectorcraft vectorcraft-cli; do
  inputs=()
  for t in "${TARGETS[@]}"; do inputs+=("$CARGO_TARGET_DIR/$t/release/$bin"); done
  lipo -create -output "$WORK/bin/$bin" "${inputs[@]}"
  lipo -info "$WORK/bin/$bin"
done

# ---- signing helpers ---------------------------------------------------------------------------
sign() {
  # Hardened runtime + secure timestamp for a real identity; ad-hoc can't be timestamped.
  local ts=(--timestamp)
  [ "$IDENTITY" = "-" ] && ts=(--timestamp=none)
  local kc=()
  [ -n "${MACOS_KEYCHAIN:-}" ] && kc=(--keychain "$MACOS_KEYCHAIN")
  codesign --force --sign "$IDENTITY" ${kc[@]+"${kc[@]}"} "${ts[@]}" "$@"
}

notarize() {
  local file="$1" out id status
  echo "==> notarizing $(basename "$file") (this can take a few minutes)"
  out="$(xcrun notarytool submit "$file" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" \
    --team-id "$APPLE_TEAM_ID" --wait --timeout 1h --output-format json)" || true
  echo "$out"
  id="$(printf '%s' "$out" | plutil -extract id raw -o - - 2>/dev/null || true)"
  status="$(printf '%s' "$out" | plutil -extract status raw -o - - 2>/dev/null || true)"
  if [ "$status" != "Accepted" ]; then
    if [ -n "$id" ]; then
      xcrun notarytool log "$id" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID" || true
    fi
    echo "error: notarization of $(basename "$file") failed (status: ${status:-unknown})" >&2
    exit 1
  fi
}

# ---- macOS app ----------------------------------------------------------------------------------
echo "==> assembling $APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
# Executable and icon keep stable ASCII names; the bundle has the Chinese display name.
cp "$WORK/bin/vectorcraft" "$APP/Contents/MacOS/Kaleiform"
cp "$WORK/bin/vectorcraft-cli" "$APP/Contents/MacOS/vectorcraft-cli"
cp "$ROOT/assets/app-icon/kaleiform.icns" "$APP/Contents/Resources/Kaleiform.icns"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@SHORT_VERSION@/$SHORT_VERSION/g" -e "s/@BUILD_VERSION@/$BUILD_VERSION/g" \
  -e "s/@BUILD_SHA@/${VECTORCRAFT_BUILD_SHA:-unknown}/g" \
  "$HERE/Info.plist.in" >"$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist"
printf 'APPL????' >"$APP/Contents/PkgInfo"
# Keep the applicable licenses and inherited attribution with the installed app.
cp "$ROOT/LICENSE-MIT" "$ROOT/LICENSE-APACHE" "$ROOT/NOTICE" "$APP/Contents/Resources/"
cp "$ROOT/vendor/linesweeper/LICENSE-MIT" "$APP/Contents/Resources/LICENSE-linesweeper-MIT"
cp "$ROOT/vendor/linesweeper/LICENSE-APACHE" "$APP/Contents/Resources/LICENSE-linesweeper-APACHE"
cp "$ROOT/vendor/wgpu-hal/LICENSE.MIT" "$APP/Contents/Resources/LICENSE-wgpu-hal-MIT"
cp "$ROOT/vendor/wgpu-hal/LICENSE.APACHE" "$APP/Contents/Resources/LICENSE-wgpu-hal-APACHE"
# The licences of the craft-fonts fonts embedded in the binary (release builds).
copy_docs "$APP/Contents/Resources"

# Only the newly assembled bundle: copied Finder metadata invalidates code signatures.
xattr -cr "$APP"
# Sign inside-out: nested code first, then the bundle itself (no --deep on the final signature).
# The CLI is bundled as a separate executable and signed before the outer app.
sign --options runtime "$APP/Contents/MacOS/vectorcraft-cli"
sign --options runtime --entitlements "$HERE/entitlements.plist" "$APP/Contents/MacOS/Kaleiform"
sign --options runtime --entitlements "$HERE/entitlements.plist" "$APP"
codesign --verify --strict --deep --verbose=2 "$APP"

if [ "$NOTARIZE" = 1 ]; then
  ditto -c -k --keepParent "$APP" "$WORK/Kaleiform-notarize.zip"
  notarize "$WORK/Kaleiform-notarize.zip"
  xcrun stapler staple "$APP"
  xcrun stapler validate "$APP"
  spctl --assess --type execute -vvv "$APP"
fi

# ---- DMG ---------------------------------------------------------------------------------------
python3 "$HERE/zip.py" "$APP" "$APP_ZIP"
echo "==> building $DMG"
STAGE="$WORK/dmg"
mkdir -p "$STAGE"
ditto "$APP" "$STAGE/虹构.app"
ln -s /Applications "$STAGE/Applications"
rm -f "$DMG"
# HFS makehybrid injects FinderInfo that invalidates strict app signatures after copying.
hdiutil create -fs APFS -srcfolder "$STAGE" -volname "虹构 $VERSION" \
  -format UDZO -imagekey zlib-level=9 "$DMG"
sign "$DMG"
codesign --verify --strict --verbose=2 "$DMG"
if [ "$NOTARIZE" = 1 ]; then
  notarize "$DMG"
  xcrun stapler staple "$DMG"
  xcrun stapler validate "$DMG"
  spctl --assess --type open --context context:primary-signature -vvv "$DMG"
fi

# ---- CLI ---------------------------------------------------------------------------------------
echo "==> building $CLI_ZIP"
CLI_DIR="$WORK/vectorcraft-cli-$VERSION-macos-$ARCH"
mkdir -p "$CLI_DIR"
cp "$WORK/bin/vectorcraft-cli" "$CLI_DIR/"
copy_docs "$CLI_DIR"
xattr -cr "$CLI_DIR"
sign --options runtime "$CLI_DIR/vectorcraft-cli"
codesign --verify --strict --verbose=2 "$CLI_DIR/vectorcraft-cli"
python3 "$HERE/zip.py" "$CLI_DIR" "$CLI_ZIP"
# A bare Mach-O can't carry a stapled ticket; Gatekeeper looks the notarization up online.
if [ "$NOTARIZE" = 1 ]; then notarize "$CLI_ZIP"; fi

"$WORK/bin/vectorcraft-cli" --version
echo "==> done"
ls -lh "$DMG" "$CLI_ZIP"
