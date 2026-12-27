#!/bin/bash
# Essaie les versions Mac telles qu'elles seront livrées. Usage : bash outils/mac_essais.sh <dossier des zips> <dossier des résultats>
# Chaque essai écrit son résultat ; à la fin, un seul raté suffit pour dire non.
cd "$(dirname "$0")/.."
Z="$(cd "$1" && pwd)"; mkdir -p "$2"; R="$(cd "$2" && pwd)"; T="$(mktemp -d)"; RATE=0
essai() {
  local n="$1" t0=$SECONDS; shift
  # en tâche de fond : sinon, dans un « if », bash oublie de s'arrêter à la première erreur
  ( set -ex; "$@" ) > "$R/$n.txt" 2>&1 &
  if wait $!; then echo "OK   $n ($((SECONDS - t0)) s)"; else echo "RATE $n ($((SECONDS - t0)) s)"; tail -40 "$R/$n.txt"; RATE=1; fi
}

ditto -x -k "$Z/PeaceMelody_Mac.zip" "$T"; ditto -x -k "$Z/PeaceMelody_Plugin_Mac.zip" "$T"
APP="$T/Peace Melody/Peace Melody.app"; X="$APP/Contents/MacOS/PeaceMelody"
POSE="$T/Peace Melody plugin/Installer.app"; ENLEVE="$T/Peace Melody plugin/Désinstaller.app"
PLUGIN="$POSE/Contents/Resources/Peace Melody.vst3"; L="$PLUGIN/Contents/MacOS/Peace Melody"

fichiers() {
  ls -lR "$T/Peace Melody" "$T/Peace Melody plugin"
  local f
  for f in "$APP" "$PLUGIN" "$POSE" "$ENLEVE"; do codesign --verify --strict --verbose=2 "$f"; done
  for f in "$X" "$L" "$POSE/Contents/MacOS/Installer"; do
    lipo "$f" -verify_arch arm64 x86_64
    # macOS 11 partout, et rien d'autre que ce qui vient avec le Mac
    vtool -show-build "$f" | grep minos; [ -z "$(vtool -show-build "$f" | grep minos | grep -v 'minos 11.0')" ]
    otool -L "$f"; [ -z "$(otool -L "$f" | grep '^[[:space:]]' | grep -vE '/System/Library/|/usr/lib/|@rpath/Peace Melody')" ]
  done
  [ "$(nm -gU -arch arm64 "$L" | grep -cE ' _(bundleEntry|bundleExit|GetPluginFactory)$')" = 3 ]
}
# pose_dans : le plugin et l'app y sont, entiers et signés
D="Library/Audio/Plug-Ins/VST3/Peace Melody.vst3"; DA="Applications/Peace Melody.app"
pose_dans() { diff -r "$PLUGIN" "$1/$D"; diff -r "$APP" "$1/$DA"; codesign --verify --strict "$1/$D"; codesign --verify --strict "$1/$DA"; }
installe() {
  local E="$T/essai" i="$POSE/Contents/MacOS/Installer" r="$ENLEVE/Contents/MacOS/Installer"; mkdir -p "$E"
  X="$i" PM_ESSAI="$E" joue installe; pose_dans "$E"
  X="$r" PM_ESSAI="$E" joue retire; [ ! -e "$E/$D" ]; [ ! -e "$E/$DA" ]
  # puis pour de vrai, sur le Mac jetable de GitHub seulement : ailleurs, on ne touche pas aux logiciels de la personne
  if [ -n "${GITHUB_ACTIONS:-}" ]; then
    # deux fois : la deuxième remplace la première, comme une mise à jour
    sudo "$i" --pose; sudo "$i" --pose; pose_dans ""
    [ "$(stat -f '%Su:%Sg' "/$D")" = root:wheel ]; [ "$(stat -f '%Su:%Sg' "/$DA")" = root:wheel ]
    PM_LANGUE=fr "$i" & local p=$!; sleep 6; screencapture -x "$R/fenetre_installeur.png"; kill $p
    # sur un Mac virtuel, un programme tué en plein dessin peut faire rater le premier travail graphique du suivant
    sleep 5
    sudo "$r" --retire; [ ! -e "/$D" ]; [ ! -e "/$DA" ]
  fi
}
# joue : nom du scénario, puis de quoi lancer l'app
joue() {
  local n="$1"; shift
  sed "s|@|$R/|g; s|%|$PWD/essais/|g" "essais/$n.txt" > "$T/$n.txt"
  "$@" "$X" --scenario "$T/$n.txt" || { cat "$T/$n.erreur.txt"; return 1; }
}
exports() {
  joue exports
  local f; for f in "$R"/films/*.mp4; do avmediainfo "$f"; done; ls -l "$R/films"
  # une seule vidéo suffit pour regarder les couleurs : celle de la prise
  find "$R/films" -name '*.mp4' ! -name '* - Take - *' -delete
}
# tape : une vraie touche du clavier, sans attendre plus de 10 secondes une permission du Mac
tape() { osascript -e "tell application \"System Events\" to $1" & local o=$!; ( sleep 10; kill $o ) 2>/dev/null & wait $o; }
maintenant() { python3 -c 'import time; print(int(time.time() * 1000))'; }
fenetre() {
  local t0; t0=$(maintenant)
  PM_MESURE="$R/mesure.txt" "$X" & local p=$!
  sleep 5; screencapture -x "$R/fenetre.png"
  tape 'keystroke " "' || true; sleep 5; screencapture -x "$R/fenetre_joue.png"
  ps -o rss=,%cpu=,time= -p $p
  tape 'keystroke "q" using command down' || true; sleep 3
  # si ce Mac refuse les fausses touches, on demande à l'app de quitter
  if kill -0 $p 2>/dev/null; then echo "Commande+Q n'est pas passé"; osascript -e 'tell application id "com.pureartmaker.peacemelody" to quit' || true; sleep 3; fi
  if kill -0 $p 2>/dev/null; then echo "l'app ne se ferme pas"; kill $p; return 1; fi
  cat "$R/mesure.txt"; echo "ouverture : $(($(sed -n 's/^premiere //p' "$R/mesure.txt") - t0)) ms"
  ls -l "$HOME/Library/Application Support/Pure Art Maker/"
}
ouvre_midi() {
  # un fichier MIDI avec des accents, ouvert depuis le Finder
  cp "essais/Été à l'étang.mid" "$T/"; open -a "$APP" "$T/Été à l'étang.mid"; sleep 6; screencapture -x "$R/fenetre_midi.png"
  pgrep -f "$X"; tape 'keystroke "q" using command down' || true; sleep 3; if pkill -f "$X"; then echo "encore ouverte"; fi
}
hote() {
  curl -sSL --fail --retry 8 --retry-all-errors --retry-delay 15 -o "$T/pv.zip" https://github.com/Tracktion/pluginval/releases/latest/download/pluginval_macOS.zip; ditto -x -k "$T/pv.zip" "$T/pv"
  "$T/pv/pluginval.app/Contents/MacOS/pluginval" --strictness-level 10 --timeout-ms 120000 --validate-in-process "$PLUGIN"
}

essai fichiers fichiers
essai installateur installe
essai lieux joue lieux
essai ecrans joue ecrans
essai exports exports
essai intel joue intel arch -x86_64
essai fenetre fenetre
essai ouvre_midi ouvre_midi
essai pluginval hote
# un programme a planté ? son rapport dit où
cp "$HOME"/Library/Logs/DiagnosticReports/{PeaceMelody,Installer,pluginval}*.ips "$R/" 2>/dev/null || true
# des images légères à télécharger
for f in "$R"/*.png; do sips -s format jpeg -s formatOptions 88 "$f" --out "${f%.png}.jpg" > /dev/null && rm "$f"; done
exit $RATE
