# Où en est le travail (2 janvier 2027)

## Peace Melody 1.2.1 : fini, livré
- L'installeur Windows retire l'ancienne 1.1.0, seulement si sa trace `Uninstall.txt` est là, sans jamais lancer son désinstalleur. Testé.
- CC 123 lâche les touches au lieu de tout couper (CC 120 coupe toujours). Un réglage caché de plus, aucun numéro changé.
- Mac : tous les essais réussis sur `macos-15-intel`. Windows : tests, installeur par-dessus une fausse 1.1.0, pluginval niveau 10, petits écrans.
- Pas essayé sous Windows : les grands écrans et l'export vidéo de la 1.2.1. La machine de GitHub n'a pas de carte graphique et dépasse le temps. Ils réussissent sur Mac.
- Sur `macos-26-intel`, les tests du code s'arrêtent net (SIGABRT). La cause n'est pas trouvée ; les fichiers y passent tous les essais.

## PEACE Sample Maker 2.0.0 : un vrai outil pour chopper
- La 1.1 (mélanger deux sons) n'était pas ce qui était demandé. Maintenant : on pose un sample, il est coupé tout seul, puis on choisit le BPM, la key, un des 12 styles. On enregistre la boucle, ou tous les chops avec un fichier MIDI.
- Stop coupe tout en deux centièmes de seconde, effets compris. Mesuré par les tests, dans chaque style.
- BPM et key trouvés tout seuls ; s'ils sont faux, on clique dessus pour les corriger. MP3, WAV, AIFF, FLAC, M4A, OGG.
- Essayé sur Windows et Mac (Intel) : tests, installeur, pluginval niveau 10, scénario complet, vraie fenêtre. Tout réussit.
- Le plugin suit le BPM et la position du projet. Son identité et les numéros des réglages n'ont pas changé ; un projet 1.x s'ouvre avec son premier son.

## Pas vérifié
- 60 images par seconde : les machines de GitHub n'ont pas de carte graphique (environ 30 ms par image). À regarder sur un vrai PC.
- Un vrai clavier MIDI branché, et PEACE Sample Maker dans FL Studio ou Ableton.
- Les versions Mac (les deux logiciels) sur une puce Apple : aucune machine de GitHub n'était libre, deux demandes le 2 janvier. Seule la moitié Intel a tourné. Pour réessayer : Actions > Versions Mac, machines `["macos-15"]`.

- Le son n'a été écouté par personne : il est seulement mesuré. La détection n'a pas été essayée sur de vrais morceaux du commerce.

## Idées pour la suite
- Glisser la boucle directement de la fenêtre vers le logiciel de musique.
