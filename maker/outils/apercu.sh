#!/bin/bash
# bash outils/apercu.sh <scène> <image.png> [largeur hauteur fr]
set -e; cd "$(dirname "$0")/.."; T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
cargo run -q --release --example apercu -- "$T" "$1" "${@:3}" && node outils/apercu.js "$T" "$2"
