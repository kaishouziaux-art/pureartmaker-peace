#!/bin/bash
# Retire Peace Melody de ce Mac. PM_ESSAI : dossier de test, sans toucher aux vrais logiciels.
NOM="Peace Melody"

if [ "$1" = "--retire" ]; then
  f="$PM_ESSAI/Library/Audio/Plug-Ins/VST3/$NOM.vst3"
  rm -rf "$f"; if [ -e "$f" ]; then echo "  NON  $f"; else echo "  FINI"; fi; exit 0
fi

fin() { echo; if [ -z "$PM_ESSAI" ] && [ -t 0 ]; then read -r -n 1 -p "  Appuie sur une touche pour finir. " _; echo; fi; exit "$1"; }
echo; echo "  Retrait de $NOM"; echo
T="$(mktemp -d /private/tmp/peace.XXXXXX)" || fin 1; trap 'rm -rf "$T"' EXIT; cat "$0" > "$T/retire.sh"
if [ -n "$PM_ESSAI" ]; then R="$(bash "$T/retire.sh" --retire 2>&1)"
elif sudo -n true 2>/dev/null; then R="$(sudo bash "$T/retire.sh" --retire 2>&1)"
else
  echo "  Le Mac va te demander ton mot de passe (ou ton empreinte)."; echo
  R="$(osascript -e 'on run a' -e 'do shell script "bash " & quoted form of (item 1 of a & "/retire.sh") & " --retire 2>&1" with prompt (item 2 of a) & " a besoin de ton accord pour être retiré." with administrator privileges without altering line endings' -e 'end run' "$T" "$NOM" 2>&1)"
fi
case "$R" in
  *"  FINI"*) echo "  $NOM est retiré. Tes projets et tes morceaux ne sont pas touchés."; fin 0 ;;
  *"(-128)"*) echo "  Sans ton accord, rien n'a été changé."; fin 1 ;;
  *) echo "$R"; echo; echo "  Tout n'a pas été retiré. Ferme tes logiciels, puis relance ce fichier."; fin 1 ;;
esac
