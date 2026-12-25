# Jeu de plans (D1)

Le jeu de plans est l'ensemble des **présentations** du dessin, dans l'ordre des onglets. Rien n'est enregistré à part : le numéro, le titre, l'indice, la date et l'échelle d'une feuille sont ceux de **son cartouche**. Le dessin reste lisible partout, et il n'y a pas deux listes à tenir d'accord.

## Première livraison

- **Liste** : une ligne par présentation avec numéro, titre, indice, date, échelle, papier. Une feuille sans cartouche est signalée.
- **Cartouche commun** : on remplit le cartouche d'une feuille, puis on le donne aux autres : projet, adresse, intervenants et logos, image, langue et cases communes du code (société, lot, phase…). Ce qui est propre à chaque feuille reste : numéro, titre, indice, révisions, date, échelle, zone, niveau, type. Une feuille sans cartouche peut en recevoir un, à sa taille.
- **Numérotation** dans l'ordre des feuilles (préfixe, départ, nombre de chiffres).
- **Échelle** lue dans les fenêtres de la présentation et écrite dans le cartouche.
- **Révision** ajoutée d'un coup aux feuilles cochées.
- **Impression groupée** : les feuilles cochées dans un seul PDF, une page chacune à sa taille.
- **Liste des plans** à poser sur une feuille : une nomenclature de plus (`sheets`), qui suit les cartouches.

Commande : `sheetset`. Fonction commune : `Drawing::sheets()`.

## Pas fait

Un jeu réparti sur plusieurs dessins, les sous-ensembles, les renvois de coupe vers le numéro de la feuille, l'impression groupée sur papier de tailles différentes.
