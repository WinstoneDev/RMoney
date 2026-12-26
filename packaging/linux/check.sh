#!/usr/bin/env bash
# Installe, lance, photographie puis désinstalle. Réservé à une machine jetable.
# À lancer sous xvfb-run, avec imagemagick et expect.
set -euo pipefail
setup=$(realpath "$1") shot=$2
desktop=$(xdg-user-dir DESKTOP 2>/dev/null || echo "$HOME/Desktop")
[ "$desktop" != "$HOME" ] || desktop=$HOME/Desktop
mkdir -p "$desktop"

# Refuser la licence ne doit rien installer.
expect <<TCL
set timeout 20
spawn "$setup" --text
expect "Accepter la licence" { send "n\r" } timeout { exit 1 }
expect eof
TCL
test ! -e "$HOME/.local/opt/rmoney"

# Parcours complet : licence, dossier avec espace, raccourci.
dir="$HOME/Mes logiciels/RMoney"
expect <<TCL
set timeout 20
spawn "$setup" --text
expect "Accepter la licence" { send "o\r" } timeout { exit 1 }
expect "Dossier d'installation" { send "$dir\r" } timeout { exit 1 }
expect "raccourci sur le bureau" { send "o\r" } timeout { exit 1 }
expect eof
TCL
test -x "$dir/rmoney"
test -x "$desktop/RMoney.desktop"
desktop-file-validate "$HOME/.local/share/applications/io.github.winstonedev.rmoney.desktop"

run() { "$dir/rmoney" "$@" & pid=$!; sleep 12; kill -0 "$pid"; }
run; test -f "$HOME/.local/share/rmoney/rmoney.db"; kill "$pid"; wait "$pid" || :
run --demo; import -window root "$shot"; kill "$pid"; wait "$pid" || :
timeout 120 "$dir/rmoney" --check

# Une mise à jour garde le même dossier.
"$setup" --accept-license --dir "$dir" --no-desktop
test -x "$dir/rmoney"
# Un dossier déjà occupé n'est pas mélangé à RMoney.
mkdir -p "$HOME/occupe"; touch "$HOME/occupe/a"
"$setup" --accept-license --dir "$HOME/occupe" --desktop
test -x "$HOME/occupe/rmoney/rmoney"
"$HOME/occupe/rmoney/desinstaller.sh"
test -e "$HOME/occupe/a"; test ! -e "$HOME/occupe/rmoney"; test ! -e "$desktop/RMoney.desktop"
sh "$dir/desinstaller.sh"
test ! -e "$dir"
test -f "$HOME/.local/share/rmoney/rmoney.db"
echo "Installation, lancement et désinstallation réussis."
