#!/usr/bin/env bash
# Construit une image disque macOS : build.sh silicon|intel
set -euo pipefail
cd "$(dirname "$0")/../.."
name=$1
case $name in
  silicon) target=aarch64-apple-darwin ;;
  intel) target=x86_64-apple-darwin ;;
  *) echo "architecture inconnue : $name" >&2; exit 2 ;;
esac
version=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/desktop/Cargo.toml)
# L'interface utilise light-dark(), disponible dans WebKit depuis macOS 14.5.
export MACOSX_DEPLOYMENT_TARGET=14.5
cargo build --release --locked -p rmoney-desktop --target "$target"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
app=$stage/RMoney.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" dist
cp "target/$target/release/rmoney-desktop" "$app/Contents/MacOS/RMoney"
cp packaging/macos/icon.icns LICENSE "$app/Contents/Resources/"
sed -e "s/@VERSION@/$version/g" -e "s/@MINIMUM@/$MACOSX_DEPLOYMENT_TARGET/" \
  packaging/macos/Info.plist > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
# Signature locale, sans identité Apple : exigée par les puces Apple.
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ln -s /Applications "$stage/Applications"
mkdir "$stage/.background"
tiffutil -cathidpicheck packaging/macos/background.png packaging/macos/background@2x.png \
  -out "$stage/.background/fond.tiff"

draft=$(mktemp -d)/RMoney.dmg
hdiutil create -volname RMoney -srcfolder "$stage" -ov -format UDRW -fs HFS+ "$draft"
hdiutil attach "$draft" -noautoopen -mountpoint /Volumes/RMoney
# Mise en page de la fenêtre : sans elle, l'image reste utilisable.
osascript <<'SCRIPT' || echo "::warning::mise en page de l'image disque ignorée"
tell application "Finder"
  tell disk "RMoney"
    open
    set current view of container window to icon view
    set toolbar visible of container window to false
    set statusbar visible of container window to false
    set the bounds of container window to {200, 160, 800, 568}
    set options to the icon view options of container window
    set arrangement of options to not arranged
    set icon size of options to 112
    set background picture of options to file ".background:fond.tiff"
    set position of item "RMoney.app" of container window to {150, 195}
    set position of item "Applications" of container window to {450, 195}
    update without registering applications
    delay 2
    close
  end tell
end tell
SCRIPT
sync
# Spotlight ou le Finder peuvent retenir le volume quelques secondes.
for attempt in 1 2 3 4 5 6; do
  [ ! -d /Volumes/RMoney ] || hdiutil detach /Volumes/RMoney -force || :
  sleep 5
  if hdiutil convert "$draft" -ov -format UDZO -o "dist/RMoney-$version-macos-$name.dmg"; then exit 0; fi
  echo "image encore occupée, essai $attempt"
done
exit 1
