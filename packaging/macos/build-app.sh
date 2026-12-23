#!/bin/sh
# Makes vNomen.app from built programs (macOS only):
#   packaging/macos/build-app.sh <folder with vnomen and vnomen-cli> <output folder>
# No certificate: the signature is "ad hoc", which Apple silicon needs to run a
# program at all. macOS still asks the user to allow it the first time.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
bin=$1
out=$2
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
app="$out/vNomen.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
sed "s/@VERSION@/$version/g" "$root/packaging/macos/Info.plist" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
install -m 755 "$bin/vnomen" "$bin/vnomen-cli" "$app/Contents/MacOS/"
cp "$root/LICENSE" "$root/THIRD-PARTY-LICENSES.txt" "$app/Contents/Resources/"

icons=$(mktemp -d)/vnomen.iconset
mkdir -p "$icons"
for size in 16 32 128 256 512; do
  sips -z $size $size "$root/assets/icon.png" --out "$icons/icon_${size}x${size}.png" > /dev/null
  twice=$((size * 2))
  sips -z $twice $twice "$root/assets/icon.png" --out "$icons/icon_${size}x${size}@2x.png" > /dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/vnomen.icns"

codesign --force --sign - "$app/Contents/MacOS/vnomen-cli"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
echo "Built $app ($version)"
