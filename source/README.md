# Peace Melody : le code source

Un synthé dans la forêt, en app et en plugin VST3, écrit en Rust. Un seul programme pour Windows et Mac.

## Refaire la version Windows

1. Installe Rust : https://rustup.rs (il propose aussi d'installer les outils de Microsoft, dis oui).
2. Dans ce dossier :

```
powershell -ExecutionPolicy Bypass -File outils\windows.ps1
```

Au bout d'une minute ou deux, `PeaceMelody.exe` et `PeaceMelody_Plugin.zip` sont dans `livraison`.

## Refaire la version Mac

Sans Mac : sur la page GitHub du dépôt, onglet **Actions** > **Versions Mac** > **Run workflow**. GitHub la fabrique et
l'essaie sur un vrai Mac. Les deux zips sont à télécharger en bas de la page du travail, sous « livraison ».
C'est gratuit tant que le dépôt est public. S'il devient privé, le temps de Mac est compté.

Avec un Mac : installe Rust et les outils d'Apple (`xcode-select --install`), puis `bash outils/mac.sh`.

## Changer de version

Le numéro est écrit à un seul endroit : `version` dans `Cargo.toml`. Il se retrouve partout (exe, plugin, Mac, réglages).
Change aussi celui de `livraison/fiche.json`.

Ne change jamais l'identifiant du plugin (`ID` dans `src/plugin.rs`) : les projets des clients ne le retrouveraient plus.

## Essayer

```
cargo test --lib                                   les tests du son, du MIDI et du plugin
cargo run --release                                l'app
PeaceMelody.exe --scenario essais\lieux.txt        l'app toute seule, voir SCENARIO.md
```

Dans les fichiers de `essais`, remplace `@` par le dossier des résultats et `%` par le dossier `essais`.

Les images du site se refont avec `essais\images.txt` (`@` : le dossier `livraison\images`).

## Où est quoi

| Dossier | Ce qu'il y a dedans |
|---|---|
| `src/son` | le synthé : voix, effets, les 8 lieux, la nature |
| `src/vue` | l'image : paysages, interface, nuanceurs communs à Direct3D et Metal |
| `src/app` | l'app : écouter, enregistrer, exporter, scénarios |
| `src/plugin.rs` | le plugin VST3 |
| `src/sys/windows`, `src/sys/mac` | fenêtre, son, MIDI et vidéo de chaque système |
| `assets` | photos, sons de nature, polices, icône |
| `installateur` | installateurs, notices et licences livrés avec le plugin |
| `outils` | fabrication des versions, et scripts Python qui ont créé les fichiers de `assets` |

Régler le son d'un lieu : `src/son/lieux.rs`. Régler son image : le tableau `DECORS` de `src/vue/scene.rs`.
