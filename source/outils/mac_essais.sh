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
PLUGIN="$T/Peace Melody plugin/VST3/Peace Melody.vst3"; L="$PLUGIN/Contents/MacOS/Peace Melody"

fichiers() {
  ls -lR "$T/Peace Melody" "$T/Peace Melody plugin"
  [ -x "$T/Peace Melody plugin/Installer.command" ]
  codesign --verify --strict --verbose=2 "$APP"; codesign --verify --strict --verbose=2 "$PLUGIN"
  local f
  for f in "$X" "$L"; do
    lipo "$f" -verify_arch arm64 x86_64
    # macOS 11 partout, et rien d'autre que ce qui vient avec le Mac
    vtool -show-build "$f" | grep minos; [ -z "$(vtool -show-build "$f" | grep minos | grep -v 'minos 11.0')" ]
    otool -L "$f"; [ -z "$(otool -L "$f" | grep '^[[:space:]]' | grep -vE '/System/Library/|/usr/lib/|@rpath/Peace Melody')" ]
  done
  [ "$(nm -gU -arch arm64 "$L" | grep -cE ' _(bundleEntry|bundleExit|GetPluginFactory)$')" = 3 ]
}
installe() {
  local E="$T/essai" d="Library/Audio/Plug-Ins/VST3/Peace Melody.vst3"; mkdir -p "$E"
  PM_ESSAI="$E" bash "$T/Peace Melody plugin/Installer.command"; diff -r "$PLUGIN" "$E/$d"; codesign --verify --strict "$E/$d"
  PM_ESSAI="$E" bash "$T/Peace Melody plugin/Désinstaller.command"; [ ! -e "$E/$d" ]
  # puis pour de vrai, sur le Mac jetable de GitHub seulement : ailleurs, on ne touche pas aux logiciels de la personne
  if [ -n "${GITHUB_ACTIONS:-}" ]; then
    bash "$T/Peace Melody plugin/Installer.command"; diff -r "$PLUGIN" "/$d"; codesign --verify --strict "/$d"
    [ "$(stat -f '%Su:%Sg' "/$d")" = root:wheel ]
    bash "$T/Peace Melody plugin/Désinstaller.command"; [ ! -e "/$d" ]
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
  # une seule vidéo suffit pour regarder les couleurs
  find "$R/films" -name '*.mp4' ! -name '*1x1 2.mp4' -delete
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
  curl -sSL --fail -o "$T/pv.zip" https://github.com/Tracktion/pluginval/releases/latest/download/pluginval_macOS.zip; ditto -x -k "$T/pv.zip" "$T/pv"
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
# des images légères à télécharger
for f in "$R"/*.png; do sips -s format jpeg -s formatOptions 88 "$f" --out "${f%.png}.jpg" > /dev/null && rm "$f"; done
exit $RATE
