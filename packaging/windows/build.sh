#!/usr/bin/env bash
# Construit un installateur Windows : build.sh x64|x86|arm64
set -euo pipefail
cd "$(dirname "$0")/../.."
arch=$1
case $arch in
  x64) target=x86_64-pc-windows-msvc ;;
  x86) target=i686-pc-windows-msvc ;;
  arm64) target=aarch64-pc-windows-msvc ;;
  *) echo "architecture inconnue : $arch" >&2; exit 2 ;;
esac
version=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/desktop/Cargo.toml)
cargo build --release --locked -p rmoney-desktop --target "$target"
exe=target/$target/release/rmoney-desktop.exe
# L'exécutable doit démarrer sur un Windows neuf, sans runtime à installer.
if grep -aqi 'vcruntime140' "$exe"; then
  echo "runtime C dynamique dans $exe" >&2; exit 1
fi
MSYS2_ARG_CONV_EXCL='*' "${ISCC:-/c/Program Files (x86)/Inno Setup 6/ISCC.exe}" /Qp \
  "/DVersion=$version" "/DArch=$arch" "/DExe=$(cygpath -aw "$exe")" \
  "$(cygpath -aw packaging/windows/rmoney.iss)"
