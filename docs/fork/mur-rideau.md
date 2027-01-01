# Mur-rideau (`CURTAINADD`, `CURTAINEDIT`)

Une façade sur un tracé (`CurtainParams`). `build()` place chaque montant, traverse et panneau une seule fois ; le plan, le métré, l'IFC et la 3D le lisent.

- **Trame** : `bays` donne la largeur des premiers modules, les suivants sont égaux, `panel` au plus. Chaque côté du tracé a des modules entiers : il y a un montant à chaque angle.
- **Traverses** : un nombre (la première à 900 mm, les autres réparties au-dessus), une liste de hauteurs, ou un entraxe.
- **Panneaux** : vitré, plein, ouvrant ou porte, un par un (`panels: [{bay, row, fill}]`, comptés à partir de 1). Une porte a 2150 mm de haut et prend le pied de son module ; sous 930 mm de large, c'est signalé.
- **Vitrage** : clair, teinté, opale, miroir. Couleur des profilés libre. `outsideRight` : le côté extérieur, où les portes s'ouvrent.
- **Plan** : coupe à 1,20 m au-dessus du pied. Une allège pleine plus basse ne s'y voit pas.

## Métré

Dans « Garde-corps et métallerie » du métré de la structure : vitrages, panneaux pleins, portes, ouvrants et leurs quincailleries, montants, montants d'angle, traverses, traverses basse et haute, serreurs et capots, joints, cales, pattes de fixation. Longueurs et surfaces d'axe en axe : ni chutes ni jeux retirés. Deux joints par panneau (dedans, dehors), deux cales par panneau, deux pattes par montant : règles de comptage à nous, à ajuster selon la gamme.

**Non vérifié** : épaisseur du verre, section des montants, vent, sécurité aux chutes. Pas de poids. Un angle qui n'est pas droit a un montant carré, pas une section biaise.

## Fenêtre de réglage

Le « i » de Mur-rideau ouvre une fenêtre : réglages à gauche ; à droite les modèles en images, l'objet en volume à tourner, son plan et le métré d'un petit exemple. Le bouton du bas lance l'outil avec ces réglages, gardés pour les suivants. Sans la fenêtre : `CURTAINSETUP`. Une façade plus longue que l'exemple continue comme son dernier module sans porte.
