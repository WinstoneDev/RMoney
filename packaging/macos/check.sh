#!/usr/bin/env bash
# Copie l'application, la lance et la photographie. Réservé à une machine jetable.
set -euo pipefail
dmg=$1 shot=$2
open "$dmg"; sleep 8
screencapture -x "${shot%.png}-dmg.png" || :
cp -R /Volumes/RMoney/RMoney.app /Applications/
hdiutil detach /Volumes/RMoney || :
codesign --verify --strict /Applications/RMoney.app

data="$HOME/Library/Application Support/RMoney/rmoney.db"
open -a /Applications/RMoney.app; sleep 12
pgrep -x RMoney
test -f "$data"
# Même chemin que ⌘Q.
osascript -e 'tell application "RMoney" to quit'; sleep 4
if pgrep -x RMoney; then echo "RMoney ne quitte pas" >&2; exit 1; fi

open -a /Applications/RMoney.app --args --demo; sleep 12
pgrep -x RMoney
screencapture -x "$shot"
osascript -e 'tell application "RMoney" to quit'; sleep 4
if pgrep -x RMoney; then echo "RMoney ne quitte pas" >&2; exit 1; fi
/Applications/RMoney.app/Contents/MacOS/RMoney --check

# Mise à jour par l'application elle-même : le paquet est remplacé et rouvert.
maj=$(mktemp -d); cp "$1" "$maj/"
(cd "$maj" && shasum -a 256 *.dmg > SHA256SUMS)
app=/Applications/RMoney.app
before=$(stat -f %i "$app")
"$app/Contents/MacOS/RMoney" --update "$maj"; sleep 8
test "$(stat -f %i "$app")" != "$before"
codesign --verify --strict "$app"
pgrep -x RMoney
test -z "$(find /Applications -maxdepth 1 -name '.RMoney-*')"
osascript -e 'tell application "RMoney" to quit'; sleep 4
if pgrep -x RMoney; then echo "RMoney ne quitte pas" >&2; exit 1; fi
echo altere >> "$maj/$(basename "$1")"; before=$(stat -f %i "$app")
if "$app/Contents/MacOS/RMoney" --update "$maj"; then echo "fichier altéré accepté" >&2; exit 1; fi
test "$(stat -f %i "$app")" = "$before"
test -z "$(find ~/Library/Logs/DiagnosticReports -name 'RMoney*' 2>/dev/null)"
echo "Installation et lancement réussis."
