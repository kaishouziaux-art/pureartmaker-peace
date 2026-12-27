#!/bin/bash
# Installe Peace Melody sur ce Mac. PM_ESSAI : dossier de test, sans toucher aux vrais logiciels. PM_LANGUE : langue de test.
NOM="Peace Melody"
# En français si le Mac est en français, sinon en anglais.
L="${PM_LANGUE:-$3}"; [ -n "$L" ] || L="$(defaults read -g AppleLanguages 2>/dev/null | sed -n '2s/[^a-z]*\([a-z]*\).*/\1/p')"
dit() { if [ "$L" = fr ]; then echo "  $1"; else echo "  $2"; fi; }

# Deuxième temps, avec l'autorisation du Mac : pose le plugin à sa place.
if [ "$1" = "--pose" ]; then
  A="$PM_ESSAI/Library/Audio/Plug-Ins/VST3/$NOM.vst3"
  if mkdir -p "$(dirname "$A")" && rm -rf "$A" && ditto "$2/VST3/$NOM.vst3" "$A" && chmod -R a+rX "$A" && { [ "$(id -u)" != 0 ] || chown -R root:wheel "$A"; }; then
    xattr -cr "$A" 2>/dev/null
    dit "OK   FL Studio, Ableton et les autres logiciels de musique" "OK   FL Studio, Ableton and other music software"; echo "  FINI"
  fi
  exit 0
fi

fin() { echo; if [ -z "$PM_ESSAI" ] && [ -t 0 ]; then read -r -n 1 -p "$(dit "Appuie sur une touche pour finir. " "Press any key to finish. ")" _; echo; fi; exit "$1"; }
ICI="$(cd "$(dirname "$0")" && pwd)"; echo; dit "Installation de $NOM" "Installing $NOM"; echo
if [ ! -d "$ICI/VST3/$NOM.vst3/Contents" ]; then
  dit "Il manque des fichiers, ou le Mac m'empêche de les lire." "Some files are missing, or the Mac won't let me read them."
  dit "Garde tout le dossier ensemble, autorise le Terminal s'il le demande," "Keep the whole folder together, allow Terminal if it asks,"
  dit "puis relance « Installer.command »." "then open Installer.command again."; fin 1
fi

# Une copie à part : avec l'autorisation, le Mac n'a pas toujours le droit de lire Téléchargements. La marque « vient d'Internet » est retirée.
T="$(mktemp -d /private/tmp/peace.XXXXXX)" || fin 1; trap 'rm -rf "$T"' EXIT
ditto "$ICI/VST3" "$T/VST3" && ditto "$0" "$T/pose.sh" || { dit "La copie a échoué : y a-t-il assez de place ?" "The copy failed: is there enough free space?"; fin 1; }
xattr -cr "$T" 2>/dev/null

if [ -n "$PM_ESSAI" ]; then R="$(bash "$T/pose.sh" --pose "$T" "$L" 2>&1)"
elif sudo -n true 2>/dev/null; then R="$(sudo bash "$T/pose.sh" --pose "$T" "$L" 2>&1)"
else
  dit "Le Mac va te demander ton mot de passe (ou ton empreinte)." "The Mac will ask for your password (or your fingerprint)."; echo
  R="$(osascript -e 'on run a' -e 'do shell script "bash " & quoted form of (item 1 of a & "/pose.sh") & " --pose " & quoted form of item 1 of a & " " & quoted form of item 2 of a & " 2>&1" with prompt (item 3 of a) with administrator privileges without altering line endings' -e 'end run' "$T" "$L" "$(dit "$NOM a besoin de ton accord pour s’installer." "$NOM needs your permission to install." | sed 's/^ *//')" 2>&1)"
fi
case "$R" in
  *"  FINI"*) echo "${R%  FINI*}"; dit "C'est prêt. Relance ton logiciel, puis cherche « $NOM »." "All set. Restart your music software, then look for $NOM."
    dit "Où le trouver : voir « Lisez-moi.txt »." "Where to find it: see Lisez-moi.txt, in English at the bottom."; fin 0 ;;
  *"(-128)"*) dit "Sans ton accord, rien n'a été changé. Relance ce fichier quand tu veux." "Without your permission, nothing was changed. Open this file again whenever you like."; fin 1 ;;
  *) echo "$R"; echo; dit "Le plugin n'a pas été installé. Ferme tes logiciels de musique," "The plugin was not installed. Close your music software,"; dit "puis relance ce fichier." "then open this file again."; fin 1 ;;
esac
