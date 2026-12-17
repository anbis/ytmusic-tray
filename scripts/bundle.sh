#!/usr/bin/env bash
# Builds target/Дзиґа.app: a menu-bar-only app (LSUIElement), signed locally (design D12).
# Usage: scripts/bundle.sh [--install | --zip]
#   --install  also copies it to ~/Applications
#   --zip      also packs target/dzyga-<version>-arm64.zip with an install note, to hand to others
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
name="Дзиґа"
app="target/$name.app"

# Keep the builder's home folder out of the binary (panic locations carry source paths) and drop
# symbols; both only change this build, not `cargo build --release` run by hand.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~ --remap-path-prefix=$HOME/.cargo/registry/src=/cargo --remap-path-prefix=$root=/ytmusic-tray"
export CARGO_PROFILE_RELEASE_STRIP=symbols
cargo build --release
if strings target/release/ytmusic-tray | grep -q "$HOME"; then
    echo "The binary still contains $HOME; not bundling." >&2
    exit 1
fi

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/ytmusic-tray "$app/Contents/MacOS/ytmusic-tray"

# The icon is drawn by scripts/make-icon.py.
iconset="$(mktemp -d)/AppIcon.iconset"
mkdir "$iconset"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/icon.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
    sips -z "$((size * 2))" "$((size * 2))" assets/icon.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/AppIcon.icns"
rm -rf "$(dirname "$iconset")"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key>
    <string>local.ytmusic-tray</string>
    <key>CFBundleName</key>
    <string>${name}</string>
    <key>CFBundleDisplayName</key>
    <string>${name}</string>
    <key>CFBundleDevelopmentRegion</key>
    <string>uk</string>
    <key>CFBundleLocalizations</key>
    <array>
        <string>uk</string>
        <string>en</string>
    </array>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleExecutable</key>
    <string>ytmusic-tray</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${version}</string>
    <key>CFBundleVersion</key>
    <string>${version}</string>
    <key>LSMinimumSystemVersion</key>
    <string>13.0</string>
    <key>LSUIElement</key>
    <true/>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST

plutil -lint "$app/Contents/Info.plist" >/dev/null
# Signed with the hardened runtime, so no library can be injected into a process that holds Full
# Disk Access. With the certificate from scripts/make-signing-cert.sh macOS keeps its grants across
# rebuilds; without it the signature is ad-hoc and every build has to be granted again. The key is
# looked up only in its own keychain and by its exact name; macOS asks for that keychain's password
# to sign, and the keychain is locked again right after.
keychain="$HOME/Library/Keychains/ytmusic-tray-signing.keychain-db"
identities=""
if [[ -e "$keychain" ]]; then
    identities="$(security find-identity -p codesigning "$keychain" 2>/dev/null \
        | awk '$3 == "\"ytmusic-tray" && $4 == "local" && $5 == "signing\"" {print $2}' | sort -u)"
fi
if [[ "$(wc -l <<<"$identities")" -gt 1 ]]; then
    echo "More than one \"ytmusic-tray local signing\" identity in $keychain; not signing." >&2
    exit 1
fi
if [[ -n "$identities" ]]; then
    codesign --force --options runtime --keychain "$keychain" --sign "$identities" "$app"
    security lock-keychain "$keychain"
else
    echo "No signing certificate; signing ad-hoc. Run scripts/make-signing-cert.sh once to keep grants across rebuilds." >&2
    codesign --force --options runtime --sign - "$app"
fi

if [[ "${1:-}" == "--zip" ]]; then
    zip="target/dzyga-${version}-arm64.zip"
    stage="$(mktemp -d)"
    trap 'rm -rf "$stage"' EXIT
    mkdir "$stage/$name"
    cp -R "$app" "$stage/$name/"
    cp scripts/install-note.txt "$stage/$name/Як встановити.txt"
    rm -f "$zip"
    ditto -c -k --norsrc --noextattr --keepParent "$stage/$name" "$zip"
    echo "Packed: $root/$zip"
elif [[ "${1:-}" == "--install" ]]; then
    mkdir -p "$HOME/Applications"
    rm -rf "$HOME/Applications/$name.app"
    cp -R "$app" "$HOME/Applications/"
    echo "Installed: $HOME/Applications/$name.app"
else
    echo "Built: $root/$app"
fi
