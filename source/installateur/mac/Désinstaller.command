#!/bin/bash
# Retire Peace Melody de ce Mac. PM_ESSAI : dossier de test, sans toucher aux vrais logiciels. PM_LANGUE : langue de test.
NOM="Peace Melody"
# En français si le Mac est en français, sinon en anglais.
L="${PM_LANGUE:-$(defaults read -g AppleLanguages 2>/dev/null | sed -n '2s/[^a-z]*\([a-z]*\).*/\1/p')}"
dit() { if [ "$L" = fr ]; then echo "  $1"; else echo "  $2"; fi; }

if [ "$1" = "--retire" ]; then
  f="$PM_ESSAI/Library/Audio/Plug-Ins/VST3/$NOM.vst3"
  rm -rf "$f"; if [ -e "$f" ]; then echo "  $f"; else echo "  FINI"; fi; exit 0
fi

fin() { echo; if [ -z "$PM_ESSAI" ] && [ -t 0 ]; then read -r -n 1 -p "$(dit "Appuie sur une touche pour finir. " "Press any key to finish. ")" _; echo; fi; exit "$1"; }
echo; dit "Retrait de $NOM" "Removing $NOM"; echo
T="$(mktemp -d /private/tmp/peace.XXXXXX)" || fin 1; trap 'rm -rf "$T"' EXIT; cat "$0" > "$T/retire.sh"
if [ -n "$PM_ESSAI" ]; then R="$(bash "$T/retire.sh" --retire 2>&1)"
elif sudo -n true 2>/dev/null; then R="$(sudo bash "$T/retire.sh" --retire 2>&1)"
else
  dit "Le Mac va te demander ton mot de passe (ou ton empreinte)." "The Mac will ask for your password (or your fingerprint)."; echo
  R="$(osascript -e 'on run a' -e 'do shell script "bash " & quoted form of (item 1 of a & "/retire.sh") & " --retire 2>&1" with prompt (item 2 of a) with administrator privileges without altering line endings' -e 'end run' "$T" "$(dit "$NOM a besoin de ton accord pour être retiré." "$NOM needs your permission to be removed." | sed 's/^ *//')" 2>&1)"
fi
case "$R" in
  *"  FINI"*) dit "$NOM est retiré. Tes projets et tes morceaux ne sont pas touchés." "$NOM is removed. Your projects and your songs are untouched."; fin 0 ;;
  *"(-128)"*) dit "Sans ton accord, rien n'a été changé." "Without your permission, nothing was changed."; fin 1 ;;
  *) echo "$R"; echo; dit "Tout n'a pas été retiré. Ferme tes logiciels, puis relance ce fichier." "Not everything was removed. Close your software, then open this file again."; fin 1 ;;
esac
