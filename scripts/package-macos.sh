#!/usr/bin/env bash
# Build Anjarai.app and a drag-to-Applications disk image in dist/.
#
#   scripts/package-macos.sh                 # this Mac's architecture
#   ARCHS="aarch64-apple-darwin x86_64-apple-darwin" scripts/package-macos.sh
#                                            # universal (Apple silicon + Intel)
#
# Signing (optional; without it the app is ad-hoc signed and macOS asks the
# user to approve it once in System Settings › Privacy & Security):
#   SIGN_IDENTITY="Developer ID Application: Name (TEAMID)"
# Notarization (needs SIGN_IDENTITY; an app-specific password from appleid.apple.com):
#   APPLE_ID=... APPLE_TEAM_ID=... APPLE_APP_PASSWORD=...
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

name="Anjarai"
bin="anjarai"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
# macOS wants plain numbers in the bundle version: 0.2.0-beta.1 -> 0.2.0.
# The full version (with -beta.N) still shows in About, which reads Cargo's.
bundle_version="${version%%-*}"
archs="${ARCHS:-$(rustc -vV | sed -n 's/^host: //p')}"
dist="$root/dist"
app="$dist/$name.app"
dmg="$dist/$name-macOS.dmg"
# Oldest macOS the build targets; also written to the bundle.
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}"

echo "==> Building $name $version for: $archs"
bins=()
for target in $archs; do
  cargo build --release --locked --target "$target" --bin "$bin"
  bins+=("target/$target/release/$bin")
done

rm -rf "$app" "$dmg"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

# One binary, merging architectures if there are several.
if [ "${#bins[@]}" -gt 1 ]; then
  lipo -create "${bins[@]}" -output "$app/Contents/MacOS/$bin"
else
  cp "${bins[0]}" "$app/Contents/MacOS/$bin"
fi
cp assets/icon/Anjarai.icns "$app/Contents/Resources/$name.icns"

# Bundle Info.plist: the embedded one (assets/macos/Info.plist) plus the keys
# a bundle needs, with the version from Cargo.toml.
plist="$app/Contents/Info.plist"
cp assets/macos/Info.plist "$plist"
set_key() { plutil -replace "$1" -string "$2" "$plist"; }
set_key CFBundleExecutable "$bin"
set_key CFBundleIconFile "$name"
set_key CFBundlePackageType APPL
set_key CFBundleShortVersionString "$bundle_version"
set_key CFBundleVersion "$bundle_version"
set_key LSMinimumSystemVersion "$MACOSX_DEPLOYMENT_TARGET"
set_key LSApplicationCategoryType public.app-category.developer-tools
set_key NSHumanReadableCopyright "anjarai.app"
plutil -lint "$plist" >/dev/null

echo "==> Signing"
if [ -n "${SIGN_IDENTITY:-}" ]; then
  codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$app"
else
  codesign --force --sign - "$app"   # ad-hoc
fi
codesign --verify --strict "$app"

echo "==> Making disk image"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
hdiutil create -quiet -volname "$name" -srcfolder "$stage" -fs HFS+ -format UDZO -ov "$dmg"

if [ -n "${SIGN_IDENTITY:-}" ]; then
  codesign --force --timestamp --sign "$SIGN_IDENTITY" "$dmg"
  if [ -n "${APPLE_ID:-}" ]; then
    echo "==> Notarizing"
    xcrun notarytool submit "$dmg" --wait \
      --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD"
    xcrun stapler staple "$dmg"
  fi
fi

echo "==> $dmg ($(du -h "$dmg" | cut -f1))"
