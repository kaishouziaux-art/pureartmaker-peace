# PEACE Sample Maker

Deux sons, A et B, et une goutte entre les deux : au milieu, un seul nouveau son, joué juste au clavier MIDI. On voit les ondes et les hertz.
App et plugin VST3, Windows et Mac, en Rust. Ce qui ne change pas vient de `../source` (Peace Melody), sans copie : garde les deux dossiers.

- `src/son/fonte.rs` : le mélange. Il analyse chaque son, puis déplace son timbre vers celui de l'autre : au milieu on entend un son, pas deux.
- `src/vue` : l'image, dans le style de Peace Melody. `onde.rs` calcule les ondes et les hertz montrés. Voir l'interface sans Windows ni Mac : `bash outils/apercu.sh base image.png 1600 900 fr`.
- `src/params.rs` : les réglages. Leurs numéros ne changent jamais, les projets des clients s'en servent.
- Fabriquer : `outils\windows.ps1` et `outils/mac.sh`. Essayer : `outils\windows_essais.ps1` et `outils/mac_essais.sh`.
- Sur GitHub, onglet Actions : « PEACE Sample Maker Windows », et « Versions Mac » avec « maker ».
- `PeaceSampleMaker.exe --scenario fichier.txt` joue des gestes tout seul (`essais/jeu.txt` ; la liste des commandes est dans `src/scenario.rs`).
