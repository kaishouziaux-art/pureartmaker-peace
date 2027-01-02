# PEACE Sample Maker

On pose un sample : il est découpé en chops, rejoué au BPM, dans la key et dans le style qu'on veut.
App et plugin VST3, Windows et Mac, en Rust. Ce qui ne change pas vient de `../source` (Peace Melody), sans copie : garde les deux dossiers.

- `src/son/sample.rs` : l'analyse (BPM, key, frappes, premier temps). `etire.rs` : changer la vitesse ou la hauteur, l'une sans l'autre. `style.rs` : les 12 styles. `projet.rs` : ce que la personne a fait, et le fichier de projet. `mod.rs` : le moteur, et le fil à côté qui prépare les sons.
- Entendre sans l'app : `cargo run --release --example ecoute -- son.mp3 sortie.wav 5 142 -2` (style, BPM, demi-tons).
- `src/vue` : l'image, dans le style de Peace Melody. Voir l'interface sans Windows ni Mac : `bash outils/apercu.sh jeu image.png 1600 900 fr`.
- `src/params.rs` : les réglages. Leurs numéros ne changent jamais, les projets des clients s'en servent.
- Fabriquer : `outils\windows.ps1` et `outils/mac.sh`. Essayer : `outils\windows_essais.ps1` et `outils/mac_essais.sh`.
- Sur GitHub, onglet Actions : « PEACE Sample Maker Windows », et « Versions Mac » avec « maker ».
- `PeaceSampleMaker.exe --scenario fichier.txt` joue des gestes tout seul (`essais/jeu.txt` ; la liste des commandes est dans `src/scenario.rs`).
