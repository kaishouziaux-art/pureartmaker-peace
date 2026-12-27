# Peace Melody : l'option cachée `--scenario`

```
PeaceMelody.exe --scenario fichier.txt
```

L'app joue toute seule les actions du fichier, sans fenêtre à l'écran, puis se ferme. Sur Mac :
`"Peace Melody.app/Contents/MacOS/PeaceMelody" --scenario fichier.txt`.

- Une action par ligne. Une ligne qui commence par `#` est un commentaire. Le fichier est en UTF-8.
- Le temps est simulé : `attends 5000` avance de 5 secondes, mais l'attente réelle est bien plus courte.
- Au départ : 1600 x 900, en anglais, lieu Clearing.
- Code de sortie 0 si tout va bien. Sinon 1, et l'erreur est dans `fichier.erreur.txt`, à côté du scénario.
- Rien n'est lu ni gardé dans les vrais réglages. Aucun son ne sort des enceintes. Les sons gardés avec Keep vont dans
  `fichier.sons.txt`, à côté du scénario, et repartent de zéro à chaque fois.

## Les actions

| Action | Ce qu'elle fait |
|---|---|
| `taille 1600 900` | taille de la fenêtre, en pixels |
| `langue en` ou `langue fr` | langue de l'écran |
| `attends 800` | laisse passer 800 ms |
| `bouge 800 450 300` | amène la souris là, en 300 ms (la durée est facultative) |
| `clic 1143 62` | clic |
| `double 392 546` | double clic : le brin d'herbe, la feuille ou le nœud revient au réglage du son choisi ; sur le nom d'un lieu, tous ses réglages du début reviennent ; sur un son à soi, dans la liste, on écrit son nom |
| `droit 392 546` | clic droit : le brin d'herbe attend un bouton du clavier MIDI (sans clavier branché, l'app demande d'en brancher un) |
| `glisse 392 662 392 480 600` | glisse d'un point à l'autre, en 600 ms |
| `tiens 392 662`, puis `relache` | appuie et reste appuyé ; entre les deux, `bouge` tire |
| `molette 392 546 3` | trois crans de molette vers le haut (négatif : vers le bas) |
| `bouton 21 0.8` | tourne le bouton MIDI 21 (valeur de 0 à 1) |
| `appuie 50 57 62 0.7` | enfonce des touches MIDI (60 = do du milieu) ; force à la fin, si on veut |
| `lache 50 57 62` | relâche ces touches |
| `pedale oui` ou `pedale non` | pédale de maintien |
| `tape Ma basse` | écrit ces lettres, après un double clic sur un son à soi ; puis `touche entree` valide, `touche echap` renonce |
| `touche espace` | touche de l'ordinateur : `espace` ou `entree` (écouter), `r` (enregistrer), `ctrl+e` (exporter), `ctrl+z` (annuler), `ctrl+y` (rétablir), `echap`, `1` à `8` (lieux), `gauche` et `droite` (une octave plus bas, plus haut), ou une lettre du piano |
| `ouvre C:\dossier\morceau.mid` | ouvre un fichier MIDI |
| `dossier C:\sortie` | dossier où vont les exports |
| `attends_export` | attend la fin de l'export en cours |
| `capture C:\image.png` | photo de la fenêtre entière |
| `photo 1920 1080 C:\image.png` | photo du paysage seul, à la taille voulue |
| `filme C:\demo.mp4` puis `coupe` | filme la fenêtre entière, avec le son, à 60 images par seconde |
| `boutons C:\liste.txt` | écrit le nom et la place de tous les boutons visibles |
| `ferme_panneau` | revient à la forêt |
| `attends_pose` | dans l'installeur : attend qu'il ait fini de poser ou de retirer |

Exemples prêts à jouer : le dossier `essais`.

## La place des boutons, en 1600 x 900

Le tableau vaut quand le lieu choisi est Clearing. Avec un autre lieu, les noms de la liste de gauche se décalent un peu :
pour changer de lieu à coup sûr, utilise `touche 1` à `touche 8`. En 1920 x 1080, tout est multiplié par 1,2. Pour une autre
taille, demande la liste avec `boutons`.

**Lieux** : Clearing 143,191. Dawn 135,264. Spring 135,301. Mist 135,338. Rain 135,375. Fireflies 135,412. Mirror 135,449. River 135,486.

**Le son** : son d'avant 49,221, son d'après 76,221, le nom 159,221 ouvre la liste.

**En haut à droite** : Sounds 877,62. Sculpt 1013,62. Listen 1143,62. Record 1276,62. Export 1399,62. Settings 1513,62. Open a MIDI file 1495,103.

**Réglages de droite** :

| | |
|---|---|
| Chords | Off 1335,167. Chords 1399,167. Dreamy 1486,167 |
| Arpeggio | Off 1335,215. 1/4 1378,215. 1/8 1423,215. 1/8T 1473,215. 1/16 1528,215 |
| Key | 1368,262 (ouvre la liste) |
| Tempo | 1375,310 (glisse vers le haut ou le bas) |
| Volume | 1430,355 (glisse de gauche à droite) |

**Nature** : Mute nature 1338,703.

**Brins d'herbe** : la goutte monte de y = 662 (0 %) à y = 440 (100 %).

| Light | Bloom | Drift | Distance | Memory | Wind | Water | Birds | Night |
|---|---|---|---|---|---|---|---|---|
| x 392 | x 494 | x 596 | x 698 | x 800 | x 902 | x 1004 | x 1106 | x 1208 |

**La branche** (Sculpt) : Back to the forest 1467,62. Listen 1296,62. Gust of wind 1149,62. Quand ils servent : Undo 1019,62, puis
Keep 926,62 ; avec Redo, Redo prend 925,62 et Keep passe à 834,62. Son d'avant 49,115, son d'après 76,115, le nom 159,115 ouvre la
liste. Le bois se plie : les nœuds bougent avec le son, demande leur place avec `boutons`. Dans Clearing, au départ :

| Attack | Decay | Sustain | Release |
|---|---|---|---|
| 175,340 | 461,532 | 651,537 | 942,534 |

| Body | Sub | Bell | Breath | Strike | Wave | Voices | Width |
|---|---|---|---|---|---|---|---|
| 112,262 | 329,351 | 493,475 | 682,483 | 867,473 | 1056,462 | 1240,469 | 1433,467 |

| Resonance | Sweep | Sweep time | Vibrato | Glide | Warmth | Echo | Echo time |
|---|---|---|---|---|---|---|---|
| 213,406 | 401,592 | 599,607 | 776,592 | 960,590 | 1144,586 | 1335,607 | 1526,599 |

Exemple : `glisse 493 475 493 385` fait pousser Bell.

**La liste des sons** (Sounds) : cinq colonnes, x = 100, 405, 710, 1015, 1320. Clearing, Dawn, Spring et Mist en haut, à partir de
y = 196, puis 32 pixels par son. Rain, Fireflies, Mirror et River en bas, à partir de y = 485. Tes sons sont dans la cinquième
colonne, à partir de y = 196 ; leur × est à x = 1547. Back to the forest 1467,62. Listen 1296,62. Sculpt 1166,62. Undo 1053,62,
Redo 960,62 et Keep quand ils servent.

Les familles, en y = 125 :

| All | Bass | Keys | Plucks | Bells | Pads | Leads | Voices and flutes |
|---|---|---|---|---|---|---|---|
| x 57 | x 112 | x 175 | x 245 | x 315 | x 378 | x 446 | x 559 |

**Panneau Export** : Video 16:9 850,299. Video 9:16 850,361. Video 1:1 850,423. Sound 850,485. Notes 850,547. Save to 850,613. Show in folder (à la fin) 800,699. Back to the forest 800,840.

**Panneau Settings** : English 750,431. Français 755,471. Licenses 755,571. Back to the forest 800,840.

**Panneau Key** : majeur en x = 650, mineur en x = 950 ; do en y = 253, puis 39 pixels par demi-ton.

## Une démo pour le site

```
taille 1920 1080
langue en
filme C:\demo.mp4
touche 1
touche espace
attends 9000
touche 6
attends 9000
touche espace
attends 2000
coupe
```
