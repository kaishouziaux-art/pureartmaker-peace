#!/bin/bash
# Fabrique les versions Mac pour puces Apple et Intel, prêtes à livrer : l'app seule, et l'installeur qui pose l'app et le plugin.
# Sur un Mac avec Rust et les outils d'Apple (xcode-select --install) : bash outils/mac.sh [dossier de sortie]
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=11.0
mkdir -p "${1:-../livraison}"; S="$(cd "${1:-../livraison}" && pwd)"
V="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
T="${CARGO_TARGET_DIR:-target}"; P="$(mktemp -d)"; trap 'rm -rf "$P"' EXIT

rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --locked --lib --bins --target aarch64-apple-darwin --target x86_64-apple-darwin

# paquet : dossier, nom du programme, fiche, fichier construit, genre
paquet() {
  mkdir -p "$1/Contents/MacOS"
  sed "s/@VERSION@/$V/g" "installateur/mac/$3" > "$1/Contents/Info.plist"; plutil -lint -s "$1/Contents/Info.plist"
  printf '%s????' "$5" > "$1/Contents/PkgInfo"
  lipo -create "$T/aarch64-apple-darwin/release/$4" "$T/x86_64-apple-darwin/release/$4" -output "$1/Contents/MacOS/$2"
  chmod 755 "$1/Contents/MacOS/$2"
}
signe() { xattr -cr "$1"; codesign --force --sign - "$1"; codesign --verify --strict "$1"; }
# Python garde les accents et les droits ; l'outil « zip » du Mac abîme parfois les accents
zippe() {
  rm -f "$2"
  (cd "$1" && python3 - "$2" <<'FIN'
import os, sys, zipfile
with zipfile.ZipFile(sys.argv[1], 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for d, sous, fichiers in os.walk('.'):
        sous.sort()
        for f in sorted(fichiers): z.write(os.path.join(d, f), os.path.normpath(os.path.join(d, f)))
FIN
  )
}

A="$P/app/Peace Melody"
paquet "$A/Peace Melody.app" PeaceMelody app.plist PeaceMelody APPL
mkdir -p "$A/Peace Melody.app/Contents/Resources"; cp assets/icone.icns "$A/Peace Melody.app/Contents/Resources/"
signe "$A/Peace Melody.app"
sed "s/@VERSION@/$V/g" "installateur/mac/Lisez-moi app.txt" > "$A/Lisez-moi.txt"; cp installateur/Licences.txt "$A/"
chmod 644 "$A"/*.txt

D="$P/plugin/Peace Melody plugin"; B="$P/vst3/Peace Melody.vst3"; mkdir -p "$D"
paquet "$B" "Peace Melody" plugin.plist libpeace_melody.dylib BNDL
install_name_tool -id "@rpath/Peace Melody" "$B/Contents/MacOS/Peace Melody"
signe "$B"
# l'installeur porte le plugin et l'app en lui ; le même programme sans eux ne sait que retirer
for n in Installer Désinstaller; do
  I="$D/$n.app"; paquet "$I" Installer installeur.plist Installer APPL
  mkdir -p "$I/Contents/Resources"; cp assets/icone.icns "$I/Contents/Resources/"
  if [ $n = Installer ]; then ditto "$B" "$I/Contents/Resources/Peace Melody.vst3"; ditto "$A/Peace Melody.app" "$I/Contents/Resources/Peace Melody.app"; id=installer; else id=uninstaller; fi
  sed -i '' "s/@ID@/$id/" "$I/Contents/Info.plist"
  signe "$I"
done
sed "s/@VERSION@/$V/g" installateur/mac/Lisez-moi.txt > "$D/Lisez-moi.txt"; cp installateur/Licences.txt "$D/"
chmod 644 "$D"/*.txt

zippe "$P/app" "$S/PeaceMelody_Mac.zip"
zippe "$P/plugin" "$S/PeaceMelody_Plugin_Mac.zip"
ls -l "$S"/*Mac.zip
