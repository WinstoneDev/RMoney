#!/usr/bin/env bash
# Construit un installateur Linux autonome pour l'architecture de la machine.
set -euo pipefail
cd "$(dirname "$0")/../.."
arch=$(uname -m)
case $arch in
  x86_64) name=x64 ;;
  aarch64) name=arm64 ;;
  *) echo "architecture inconnue : $arch" >&2; exit 2 ;;
esac
version=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/desktop/Cargo.toml)
cargo build --release --locked -p rmoney-desktop
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p dist
cp target/release/rmoney-desktop "$stage/rmoney"
cp LICENSE "$stage/"
cp packaging/icon.svg "$stage/rmoney.svg"
sed -e "s/@VERSION@/$version/" -e "s/@ARCH@/$arch/" packaging/linux/install.sh > "$stage/install.sh"
out=dist/RMoney-$version-linux-$name-setup.run
cat > "$out" <<'HEAD'
#!/bin/sh
# Installateur RMoney : une archive suit la ligne __ARCHIVE__.
set -eu
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
line=$(awk '/^__ARCHIVE__$/ { print NR + 1; exit }' "$0")
tail -n +"$line" "$0" | tar -xzf - -C "$tmp"
sh "$tmp/install.sh" "$@"
exit
__ARCHIVE__
HEAD
tar -C "$stage" --owner=0 --group=0 -czf - install.sh rmoney rmoney.svg LICENSE >> "$out"
chmod 755 "$out"
