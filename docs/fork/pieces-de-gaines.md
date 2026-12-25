# Pièces de gaines à fabriquer (M5)

## Ce que c'est

Chaque tronçon de gaine reçoit un **repère** (`D12`), et ses pièces un numéro à la suite : `D12-1`, `D12-2`… Un tronçon qu'on allonge ne prend donc jamais
le numéro d'un autre. Le repère est un réglage du tronçon (`pieceMark` dans ses données) : les pièces sont recalculées à chaque modification.

| Pièce | D'où elle vient | Longueur écrite |
|---|---|---|
| Gaine droite | entre deux joints, 3 m en rond, la longueur de tronçon réglée en rectangulaire (1,5 m au départ) | la vraie longueur, pente comprise |
| Coude | celui que le dimensionnement a posé | le long de l'axe ; le détail donne l'angle |
| Réduction | le cône du tronçon | celle du cône ; le détail donne les deux sections |
| Dévoiement | un passage dessous ou dessus, une marche de niveau | en suivant les pentes à 45° ; le détail donne la hauteur |
| Gaine souple | tout le tronçon | la longueur en plan |

Commande `DUCTPIECES` (outil **Pièces à fabriquer**) : sans sélection, elle prend toutes les gaines. Relancée, elle garde les repères déjà donnés et n'en crée que pour
les tronçons sans repère ou qui portent celui d'un autre (une copie). Un tronçon coupé en deux garde le repère sur sa première partie. Le repère se change dans
les Propriétés.

La liste : une nomenclature du genre **Pièces à fabriquer**, et une feuille du classeur du métré CVC. Un accessoire posé sur une pièce y est écrit avec sa distance au
début de la pièce (`CCF 1200 mm`).

## Ce qui est indicatif

Le poids est celui de la tôle nue, avec l'épaisseur indicative du métré : **à confirmer** avec l'atelier. Il ne compte ni brides, ni manchons, ni isolant.

## Ce que la 3D lit

`Drawing::duct_pieces()` : pour chaque pièce, le tronçon, le repère, le genre, la section, la longueur, le milieu sur l'axe et la direction. C'est la même fonction que le
plan, la nomenclature et le métré. `DuctParams::piece_cuts()` donne le début et la fin de chaque pièce le long du tronçon.

## Pas fait

- Les tés et piquages : ils appartiennent à deux tronçons, le métré les compte, mais ils n'ont pas de numéro.
- Une longueur qui se prolonge après un piquage, ou la chute qui repart après un coude, est listée en deux pièces, une par tronçon.
- Un joint à moins de 200 mm du bout d'une gaine ronde (80 mm en rectangulaire) n'est pas dessiné faute de place, ni compté comme manchon ; la liste montre bien les deux pièces.
- Les montées et descentes ajoutées à la main (« longueur en plus ») n'ont pas de pièce.
- Les tuyaux (barres) et les supports.
