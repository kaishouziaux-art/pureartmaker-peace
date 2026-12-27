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
l'essaie sur cinq vrais Mac. Chacun range tout dans une branche à son nom (`macos-15-intel`, `macos-26-intel`, `macos-26`,
`macos-15`, `xcode-27`) : les deux zips dans `livraison`, les images et les journaux dans `essais`. Un seul Mac content suffit
pour livrer : range ses deux zips dans `livraison` de la branche `main`, puis efface ces branches.
GitHub manque parfois de Mac : ceux qui ne viennent pas sont redemandés tout seuls, soixante fois au plus.
C'est gratuit tant que le dépôt est public. S'il devient privé, le temps de Mac est compté.

Avec un Mac : installe Rust et les outils d'Apple (`xcode-select --install`), puis `bash outils/mac.sh`.

## Le jour où on a une signature

Sans signature, Windows et le Mac préviennent la personne à la première ouverture. Sur les Windows 11 où le « Contrôle
intelligent des applications » est allumé, l'installeur et le plugin peuvent même être bloqués, sans bouton pour continuer.

Dans `outils\windows.ps1`, dans cet ordre : copie `Installer.exe` en `Installer complet.exe`, signe `peace_melody.dll`,
`PeaceMelody.exe` et `Installer.exe`, range-les dans `Installer complet.exe`, puis signe-le lui aussi, juste avant le zip.
Un fichier signé ne doit plus jamais changer. Sur le Mac, c'est la fonction `signe` de `outils/mac.sh`, puis la vérification
d'Apple (`notarytool`, `stapler`) avant les zips.

## Changer de version

Le numéro se change dans `Cargo.toml` (`version`). De là, il va partout : exe, plugin, Mac, réglages.
Lance ensuite `cargo update --workspace` : il le recopie dans `Cargo.lock`, sans quoi la fabrication s'arrête.
Change aussi celui de `livraison/fiche.json` et du tableau de `README.md`, à la racine.

Ne change jamais l'identifiant du plugin (`ID` dans `src/plugin.rs`) : les projets des clients ne le retrouveraient plus.

## Envoyer une mise à jour sans se connecter

La page GitHub ouverte dans le navigateur suffit, sans clé ni mot de passe sur l'ordinateur. Dans Git Bash :

```
git pull --rebase origin main
git bundle create envoi.bundle main ^origin/main
split -d -b 9000000 envoi.bundle partie-
```

Dépose les fichiers `partie-…` sur la page **Add file** > **Upload files**, choisis « Create a new branch » et nomme-la `envoi`.
Le travail **Recevoir** range tes changements dans `main`, puis efface `envoi`. La « pull request » proposée ne sert à rien.

GitHub prend trois morceaux à la fois, pas plus. S'il y en a davantage, dépose les premiers dans une branche `morceaux`, puis
les derniers à partir d'elle dans une nouvelle branche `envoi`. Efface `morceaux` à la fin.
Les fichiers de `.github/workflows` font exception : eux se changent directement sur la page GitHub.

## Essayer

```
cargo test --lib                                   les tests du son, du MIDI et du plugin
cargo run --release --bin PeaceMelody              l'app
PeaceMelody.exe --scenario essais\lieux.txt        l'app toute seule, voir SCENARIO.md
```

Dans les fichiers de `essais`, remplace `@` par le dossier des résultats et `%` par le dossier `essais`.

Essayer l'installeur sans rien installer : donne un dossier à la variable `PM_ESSAI`, il y pose tout au lieu du vrai
emplacement. `Installer.exe --scenario essais\installe.txt` le joue tout seul, `essais\retire.txt` retire.
L'app et le plugin suivent aussi `PM_ESSAI` : leurs réglages et les sons gardés vont alors dans ce dossier.

Les images du site se refont avec `essais\images.txt` (`@` : le dossier `livraison\images`).

## Où est quoi

| Dossier | Ce qu'il y a dedans |
|---|---|
| `src/son` | le synthé : voix, effets, les 8 lieux, la nature |
| `src/vue` | l'image : paysages, interface, nuanceurs communs à Direct3D et Metal |
| `src/sons.rs` | les 56 sons prêts à jouer, et ceux que la personne garde |
| `src/app` | l'app : écouter, enregistrer, exporter, scénarios |
| `src/plugin.rs` | le plugin VST3 |
| `src/installeur.rs`, `src/pose.rs` | l'installeur : une seule fenêtre, le plugin et l'app sont dedans |
| `src/sys/windows`, `src/sys/mac` | fenêtre, son, MIDI et vidéo de chaque système |
| `assets` | photos, sons de nature, polices, icône |
| `installateur` | notices et licences livrées avec le plugin |
| `outils` | fabrication des versions, et scripts Python qui ont créé les fichiers de `assets` |

Ajouter ou régler un son : `src/sons.rs`. Régler le son d'un lieu : `src/son/lieux.rs`. Régler son image : le tableau `DECORS` de `src/vue/scene.rs`.
