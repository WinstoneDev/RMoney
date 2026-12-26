#!/bin/sh
# Installation de RMoney pour l'utilisateur courant, sans droits d'administrateur.
# Assistant graphique avec zenity, sinon questions dans le terminal.
set -eu

version=@VERSION@
arch=@ARCH@
here=$(cd "$(dirname "$0")" && pwd)
dir=$HOME/.local/opt/rmoney
accepted=no
shortcut=ask
ui=text

usage() {
  cat <<'TXT'
Options :
  --accept-license   accepter la licence MIT sans question
  --dir DOSSIER      dossier d'installation (absolu)
  --desktop          créer un raccourci sur le bureau
  --no-desktop       ne pas en créer
  --update           mettre à jour sans question, en gardant les raccourcis
  --text             questions dans le terminal, sans fenêtre
Avec --accept-license, aucune question n'est posée.
TXT
}

force_text=no
while [ $# -gt 0 ]; do
  case $1 in
    --accept-license) accepted=yes ;;
    --dir) [ $# -ge 2 ] || { usage >&2; exit 2; }; dir=$2; shift ;;
    --desktop) shortcut=yes ;;
    --no-desktop) shortcut=no ;;
    --text) force_text=yes ;;
    --update) accepted=yes; shortcut=keep ;;
    --help) usage; exit 0 ;;
    *) usage >&2; exit 2 ;;
  esac
  shift
done

if [ "$accepted" = yes ]; then
  ui=silent
elif [ "$force_text" = no ] && [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ] && command -v zenity >/dev/null 2>&1; then
  ui=window
elif [ ! -t 0 ]; then
  echo "Aucune fenêtre ni terminal disponible : utiliser --accept-license." >&2
  exit 2
fi

fail() {
  echo "$1" >&2
  [ "$ui" != window ] || zenity --error --title="RMoney" --no-markup --text="$1" || :
  exit 1
}
cancel() { echo "Installation annulée, rien n'a été modifié."; exit 1; }

[ "$(uname -m)" = "$arch" ] || fail "Cette version est prévue pour $arch, pas pour $(uname -m)."

case $ui in
  window)
    zenity --text-info --title="Installer RMoney $version" --width=640 --height=520 \
      --filename="$here/LICENSE" --checkbox="J'accepte la licence" \
      --ok-label="Suivant" --cancel-label="Annuler" >/dev/null || cancel
    dir=$(zenity --entry --title="Installer RMoney $version" --width=520 \
      --text="Dossier d'installation :" --entry-text="$dir" \
      --ok-label="Suivant" --cancel-label="Annuler") || cancel
    if [ "$shortcut" = ask ]; then
      if zenity --question --title="Installer RMoney $version" --no-markup \
        --text="Créer un raccourci sur le bureau ?" --ok-label="Oui" --cancel-label="Non"; then
        shortcut=yes
      else
        shortcut=no
      fi
    fi
    ;;
  text)
    echo "Installation de RMoney $version"
    echo
    cat "$here/LICENSE"
    echo
    printf "Accepter la licence ? [o/N] "
    read -r answer || cancel
    case $answer in [oOyY]*) ;; *) cancel ;; esac
    printf "Dossier d'installation [%s] : " "$dir"
    read -r answer || cancel
    [ -z "$answer" ] || dir=$answer
    if [ "$shortcut" = ask ]; then
      printf "Créer un raccourci sur le bureau ? [o/N] "
      read -r answer || cancel
      case $answer in [oOyY]*) shortcut=yes ;; *) shortcut=no ;; esac
    fi
    ;;
esac

case $dir in
  "~/"*) dir=$HOME/${dir#"~/"} ;;
esac
# Ces caractères demanderaient un échappement dans le lanceur.
case $dir in
  *[\"\\\`\$%\&\|]* | *"
"*) fail "Le dossier contient un caractère non pris en charge." ;;
  /*) ;;
  *) fail "Le dossier doit être un chemin absolu." ;;
esac
dir=${dir%/}
[ -n "$dir" ] || fail "Choisir un dossier dédié à RMoney."
# Ne jamais mélanger RMoney à un dossier qui contient déjà autre chose.
if [ -d "$dir" ] && [ -n "$(ls -A "$dir")" ] && [ ! -f "$dir/.rmoney-install" ]; then
  dir=$dir/rmoney
  [ ! -e "$dir" ] || [ -f "$dir/.rmoney-install" ] || fail "$dir existe déjà et n'est pas une installation de RMoney."
fi

apps=${XDG_DATA_HOME:-$HOME/.local/share}/applications
desktop=
if [ "$shortcut" = yes ]; then
  desktop=$(xdg-user-dir DESKTOP 2>/dev/null || echo "$HOME/Desktop")
  # xdg-user-dir répond le dossier personnel quand aucun bureau n'existe.
  if [ "$desktop" = "$HOME" ] || [ ! -d "$desktop" ]; then desktop=; fi
fi

if [ "$shortcut" = keep ]; then
  [ -f "$dir/.rmoney-install" ] || fail "RMoney n'est pas installé dans $dir."
  desktop=$(sed -n 's/^desktop="\(.*\)"$/\1/p' "$dir/desinstaller.sh" 2>/dev/null || :)
  # Un raccourci supprimé par la personne ne revient pas.
  [ -f "$desktop/RMoney.desktop" ] || desktop=
fi

mkdir -p "$dir" "$apps" || fail "Impossible d'écrire dans $dir."
# Copie puis renommage : une mise à jour ne laisse jamais un exécutable tronqué.
cp "$here/rmoney" "$dir/rmoney.new" || fail "Impossible d'écrire dans $dir."
chmod 755 "$dir/rmoney.new"
mv -f "$dir/rmoney.new" "$dir/rmoney"
cp "$here/LICENSE" "$here/rmoney.svg" "$dir/"
printf '%s\n' "$version" > "$dir/.rmoney-install"

entry=$apps/io.github.winstonedev.rmoney.desktop
cat > "$entry" <<TXT
[Desktop Entry]
Type=Application
Name=RMoney
Comment=Budget personnel local et privé
Exec="$dir/rmoney"
Icon=$dir/rmoney.svg
Categories=Office;Finance;
Terminal=false
StartupWMClass=rmoney
TXT
if [ -n "$desktop" ]; then
  cp "$entry" "$desktop/RMoney.desktop"
  chmod 755 "$desktop/RMoney.desktop"
  ! command -v gio >/dev/null 2>&1 || gio set "$desktop/RMoney.desktop" metadata::trusted true 2>/dev/null || :
fi

cat > "$dir/desinstaller.sh" <<TXT
#!/bin/sh
# Retire RMoney. Les données personnelles sont conservées.
set -eu
rm -f "$entry" "$dir/rmoney" "$dir/rmoney.svg" "$dir/LICENSE" "$dir/.rmoney-install"
desktop="$desktop"
[ -z "\$desktop" ] || rm -f "\$desktop/RMoney.desktop"
rm -f "$dir/desinstaller.sh"
rmdir "$dir" 2>/dev/null || :
echo "RMoney est désinstallé. Données conservées dans \${XDG_DATA_HOME:-\$HOME/.local/share}/rmoney"
TXT
chmod 755 "$dir/desinstaller.sh"

message="RMoney $version est installé dans $dir.
Pour le retirer : $dir/desinstaller.sh"
if ldd "$dir/rmoney" 2>/dev/null | grep -q "not found"; then
  message="$message

Il manque WebKitGTK 4.1, nécessaire au démarrage :
  Debian, Ubuntu : sudo apt install libwebkit2gtk-4.1-0
  Fedora : sudo dnf install webkit2gtk4.1
  Arch : sudo pacman -S webkit2gtk-4.1"
fi
echo "$message"
[ "$ui" != window ] || zenity --info --title="RMoney est prêt" --width=460 --no-markup --text="$message" || :
