# Notice : murs ossature bois, terre crue, et canapés inversés

> Fichier du fork (branche `perso`). Index : [`FORK.md`](../../FORK.md). Image prise dans le logiciel.

![Mur ossature bois, mur en terre crue, canapé d'angle et son inverse](images/murs-ossature-terre.png)

## 1. Mur « Ossature bois 145 + laine de bois »

Dans la liste des styles de mur (outil **Mur**, ou le menu des styles du tableau de conversion). De l'extérieur vers l'intérieur :

| Couche | Épaisseur par défaut |
|---|---|
| Bardage bois posé à l'horizontale | 22 mm |
| Liteaux et lame d'air ventilée | 27 mm |
| Panneau OSB | 12 mm |
| Montants bois 145 mm + laine de bois entre eux (montants tous les 57,5 cm) | 145 mm |
| Laine de bois croisée dans l'ossature acier du placo | 45 mm |
| Plaque de plâtre BA13 | 12,5 mm |

Total : 263,5 mm.

- **Chaque couche est modifiable** : gestionnaire de styles de mur (menu Format), changer l'épaisseur de la ligne voulue. Les épaisseurs ci-dessus sont des valeurs de départ, pas une prescription : mets les tiennes.
- **Pare-pluie et pare-vapeur** ne sont pas dessinés sur le plan (sans épaisseur utile). Ils font partie de la composition : le pare-pluie se pose entre l'OSB et les liteaux, côté extérieur ; le pare-vapeur entre les montants (avec la laine de bois) et la laine croisée, côté intérieur. À écrire dans tes descriptifs et tes notes de chantier.
- **L'entraxe de 57,5 cm** est dans le nom et la description du style, mais **il n'est pas dessiné** : bois et laine forment une seule couche hachurée. Un mur dessiné en plan ne montre pas chaque montant.

## 2. Mur « Terre crue 600 »

Une seule couche de terre crue (pisé, bauge ou adobe), **600 mm par défaut**. Pour changer l'épaisseur : gestionnaire de styles de mur, ligne « Terre crue ». Pour ajouter un enduit sur une face ou les deux : ajouter une couche dans le même gestionnaire.

## 3. Conversion d'un plan

Dans **Convertir un plan existant**, la liste des styles de mur est maintenant **en français** (« Cloison 72/48 », « Voile-refend 180 »…). Les deux nouveaux styles y sont proposés comme les autres.

## 4. Canapé avec méridienne : choisir le côté

- **À la pose** (outil Mobilier) : taper **M** (« Miroir ») avant de cliquer ; l'aperçu change de côté, et le choix est gardé pour les canapés suivants.
- **Sur un canapé déjà posé** : sélectionne-le, puis dans les **Propriétés**, coche **Inversé (autre côté)**.
- En ligne de commande : `furnitureadd` / `furnitureedit` avec `mirror: true` ou `false`.

Cela marche pour tout meuble qui n'est pas symétrique (canapé d'angle, par exemple).
