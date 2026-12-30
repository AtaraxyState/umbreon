# Scénarios d'essai

Lancés par `..\essai.ps1 NOM`. Tous **prennent la souris et le clavier** quelques secondes à deux minutes : prévenir, demander, et ne rien toucher
pendant ce temps. Refusés si Valorant ou Vanguard tourne. Enregistrer son travail avant.

| Nom | Ce qu'il vérifie | Ce qu'il touche |
|---|---|---|
| `f11` | plein écran d'un programme (F11) et par le raccourci, barre cachée | ouvre et ferme une fenêtre de l'Explorateur, met la fenêtre devant en plein écran un instant |
| `jeu2` | faux jeu en plein écran, quatre sortes ; en sortir et y revenir | compile et lance `%TEMP%\jeu\fauxjeu.exe` |
| `jeu3` | le même : passage en fenêtre, espaces de travail, lanceur qui se ferme | en plus, ouvre et **ferme regedit et charmap** |
| `m1` | mémoire et processeur après tous les panneaux | ouvre et ferme les panneaux |
| `tuer` | tout revient en place quand les processus sont tués | **tue Umbreon plusieurs fois**, ferme regedit |
| `v-crash` | reprise après un plantage du gestionnaire de fenêtres | tue ce processus ; les espaces de travail sont oubliés |
| `v-drag` | 132 passages de l'autre côté de l'écran, bouton enfoncé | appuie sur ce qui est à gauche de l'écran principal : y mettre une fenêtre vide |

Les autres (barres de titre, réglages, écran débranché, Explorateur redémarré) sont restés sous Linux, dans `~/.cache/oberon-tools/scenarios` : ils effacent
des réglages, ferment des programmes ou changent les écrans. À réécrire avec soin s'il en faut un ici.

`lib`, `noteslib`, `olib`, `ttlib`, `jeulib` sont les fonctions communes. Les positions en pixels supposent l'écran 4K principal à droite et le 2560x1440 à
gauche, comme sur ce PC. Les images et les textes vont dans `%TEMP%\umbreon-essais`.
