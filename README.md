# PEACE

Des instruments calmes, nés de la vraie nature. Premier de la gamme : **Peace Melody**, un synthé dans la forêt.

![La fenêtre de Peace Melody](livraison/images/PeaceMelody.png)

Ce sont des logiciels payants, vendus sur [pureartmaker.com](https://pureartmaker.com). Le code est visible, mais il n'est pas libre :
tous droits réservés, sauf les éléments listés dans [Licences.txt](source/installateur/Licences.txt).

## Ce qu'on livre (dossier `livraison`)

| Logiciel | Ce qu'il fait | App Windows | App Mac | Plugin Windows | Plugin Mac |
|---|---|---|---|---|---|
| **Peace Melody** 1.2.1 | 8 lieux, 56 sons, une branche qu'on plie pour fabriquer le sien | [PeaceMelody.exe](livraison/PeaceMelody.exe) | [PeaceMelody_Mac.zip](livraison/PeaceMelody_Mac.zip) | [PeaceMelody_Plugin.zip](livraison/PeaceMelody_Plugin.zip) | [PeaceMelody_Plugin_Mac.zip](livraison/PeaceMelody_Plugin_Mac.zip) |

- `livraison/images` : la fenêtre en 1920 x 1080, et une image par lieu, une pour les sons, une pour la branche.
- `livraison/fiche.json` : les textes pour le site.

**App Windows** (10 ou 11) : un seul fichier, on double-clique. Au premier lancement, Windows peut afficher « Windows a protégé
votre ordinateur », parce que le logiciel n'a pas de signature payante : « Informations complémentaires », puis « Exécuter quand même ».
Sur les Windows 11 où le « Contrôle intelligent des applications » est allumé, ce bouton n'existe pas : seule une signature règle ça.

**App Mac** (macOS 11 ou plus récent, Apple ou Intel) : on dézippe et on glisse « Peace Melody » dans Applications. Le Mac refuse
la première fois : « Terminé », puis Réglages Système > Confidentialité et sécurité > « Ouvrir quand même ».

**Plugin** (VST3, pour FL Studio, Ableton Live et les autres) : on dézippe et on lance `Installer`. Une fenêtre dans le style du
plugin met le plugin là où ces logiciels le cherchent, et l'app avec les autres programmes de l'ordinateur. Pour les retirer :
`Désinstaller`. Tout est expliqué dans `Lisez-moi.txt`.

## PEACE Sample Maker (dossier `maker`)

On pose un sample : il est découpé en chops, rejoué au BPM, dans la key et dans le style qu'on veut (12 styles). App et plugin VST3, Windows et Mac. Dans `livraison` :
`PeaceSampleMaker.exe`, `PeaceSampleMaker_Plugin.zip`, `PeaceSampleMaker_Mac.zip` et `PeaceSampleMaker_Plugin_Mac.zip`, qui s'installent comme ceux de Peace Melody.
Le code s'appuie sur celui de Peace Melody : garde les deux dossiers. Plus de détails dans [maker/README.md](maker/README.md).

## Le code de Peace Melody (dossier `source`)

Tout est écrit en Rust. La marche à suivre pour refaire les versions Windows et Mac est dans [source/README.md](source/README.md).
La liste des commandes pour tester ou filmer le logiciel tout seul est dans [source/SCENARIO.md](source/SCENARIO.md).

Ne perds jamais ce dossier : sans lui, on ne peut plus rien corriger.
