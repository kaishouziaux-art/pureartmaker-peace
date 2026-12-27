#!/bin/bash
# Installe Peace Melody sur ce Mac. PM_ESSAI : dossier de test, sans toucher aux vrais logiciels.
NOM="Peace Melody"

# Deuxième temps, avec l'autorisation du Mac : pose le plugin à sa place.
if [ "$1" = "--pose" ]; then
  T="$2"; RATE=0
  copie() {
    if mkdir -p "$(dirname "$2")" && rm -rf "$2" && ditto "$1" "$2" && chmod -R a+rX "$2" && { [ "$(id -u)" != 0 ] || chown -R root:wheel "$2"; }; then echo "  OK   $3"; else echo "  NON  $3"; RATE=1; fi
    xattr -cr "$2" 2>/dev/null
  }
  copie "$T/VST3/$NOM.vst3" "$PM_ESSAI/Library/Audio/Plug-Ins/VST3/$NOM.vst3" "FL Studio, Ableton et les autres logiciels de musique"
  [ $RATE = 0 ] && echo "  FINI"; exit 0
fi

fin() { echo; if [ -z "$PM_ESSAI" ] && [ -t 0 ]; then read -r -n 1 -p "  Appuie sur une touche pour finir. " _; echo; fi; exit "$1"; }
ICI="$(cd "$(dirname "$0")" && pwd)"; echo; echo "  Installation de $NOM"; echo
if [ ! -d "$ICI/VST3/$NOM.vst3/Contents" ]; then
  echo "  Il manque des fichiers, ou le Mac m'empêche de les lire."; echo "  Garde tout le dossier ensemble, autorise le Terminal s'il le demande,"; echo "  puis relance « Installer.command »."; fin 1
fi

# Une copie à part : avec l'autorisation, le Mac n'a pas toujours le droit de lire Téléchargements. La marque « vient d'Internet » est retirée.
T="$(mktemp -d /private/tmp/peace.XXXXXX)" || fin 1; trap 'rm -rf "$T"' EXIT
ditto "$ICI/VST3" "$T/VST3" && ditto "$0" "$T/pose.sh" || { echo "  La copie a échoué : y a-t-il assez de place ?"; fin 1; }
xattr -cr "$T" 2>/dev/null

if [ -n "$PM_ESSAI" ]; then R="$(bash "$T/pose.sh" --pose "$T" 2>&1)"
elif sudo -n true 2>/dev/null; then R="$(sudo bash "$T/pose.sh" --pose "$T" 2>&1)"
else
  echo "  Le Mac va te demander ton mot de passe (ou ton empreinte)."; echo
  R="$(osascript -e 'on run a' -e 'do shell script "bash " & quoted form of (item 1 of a & "/pose.sh") & " --pose " & quoted form of item 1 of a & " 2>&1" with prompt (item 2 of a) & " a besoin de ton accord pour s’installer." with administrator privileges without altering line endings' -e 'end run' "$T" "$NOM" 2>&1)"
fi
case "$R" in
  *"  FINI"*) echo "${R%  FINI*}"; echo "  C'est prêt. Relance ton logiciel, puis cherche « $NOM »."; echo "  Où le trouver : voir « Lisez-moi.txt »."; fin 0 ;;
  *"(-128)"*) echo "  Sans ton accord, rien n'a été changé. Relance ce fichier quand tu veux."; fin 1 ;;
  *) echo "$R"; echo; echo "  Le plugin n'a pas été installé. Ferme tes logiciels de musique,"; echo "  puis relance ce fichier."; fin 1 ;;
esac
