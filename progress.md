# Où en est le travail (2 janvier 2027)

## Peace Melody 1.2.1 : fini, livré
- L'installeur Windows retire l'ancienne 1.1.0, seulement si sa trace `Uninstall.txt` est là, sans jamais lancer son désinstalleur. Testé.
- CC 123 lâche les touches au lieu de tout couper (CC 120 coupe toujours). Un réglage caché de plus, aucun numéro changé.
- Mac : tous les essais réussis sur `macos-15-intel`. Windows : tests, installeur par-dessus une fausse 1.1.0, pluginval niveau 10, petits écrans.
- Pas essayé sous Windows : les grands écrans et l'export vidéo de la 1.2.1. La machine de GitHub n'a pas de carte graphique et dépasse le temps. Ils réussissent sur Mac.
- Sur `macos-26-intel`, les tests du code s'arrêtent net (SIGABRT). La cause n'est pas trouvée ; les fichiers y passent tous les essais.

## PEACE Sample Maker 1.1.0 : écran refait, livré
- L'étang de la 1.0 n'était pas compris. Maintenant, dans le style de Peace Melody : deux sons A et B avec leurs ondes, une goutte à glisser, le résultat avec son onde et ses hertz, un piano.
- App, plugin VST3 et installeur, Windows et Mac, anglais et français. Dossier `maker`. Les projets de la 1.0 s'ouvrent encore ; les numéros des réglages n'ont pas changé (1 à 4 sont cachés).
- Essayé sur les deux : tests, installeur, pluginval niveau 10, scénario complet (`maker/essais/jeu.txt`), vraie fenêtre.
- Au milieu de deux sons, on entend une seule note, mesuré par les tests. Personne ne l'a encore écouté à l'oreille.

## Pas vérifié
- 60 images par seconde : les machines de GitHub n'ont pas de carte graphique (environ 30 ms par image). À regarder sur un vrai PC.
- Un vrai clavier MIDI branché, et PEACE Sample Maker dans FL Studio ou Ableton.
- Les versions Mac (les deux logiciels) sur une puce Apple : aucune machine de GitHub n'était libre, deux demandes le 2 janvier. Seule la moitié Intel a tourné. Pour réessayer : Actions > Versions Mac, machines `["macos-15"]`.

## Idées pour la suite
- Lire aussi les MP3 et FLAC (WAV et AIFF pour l'instant).
