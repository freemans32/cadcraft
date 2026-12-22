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

### Les montants sont dessinés et comptés

![Montants bois (en marron) et montants métalliques (en gris) vus en plan](images/murs-montants.png)

- Chaque montant est dessiné en plan : **bois 45 × 145 mm**, tous les 57,5 cm, un à chaque bout, aucun dans une ouverture. Les montants **métalliques** (gris) sont dans les cloisons « Cloison 72/48 » et « Cloison 98/48 » et dans la couche de laine de 45 mm contre le placo : **48 × 48 mm tous les 60 cm**. Ces dimensions sont des valeurs de départ à vérifier, et l'entraxe de 60 cm pour l'acier est une valeur courante que tu n'as pas donnée.
- **Longueur d'un montant bois : 3 m** (une planche de 6 m coupée en deux), quelle que soit la hauteur du mur. Un montant métallique prend la hauteur du mur.
- Ils sont comptés dans le **Métré**, onglet Architecture, tableau **Montants des murs à ossature** : style, composant, section, longueur d'un montant, nombre, longueur totale. Ils partent aussi dans l'export Excel (feuille « Studs ») et CSV.
- **Entraxe de l'ossature placo : 60 cm** (valeur de départ des cloisons et de la couche de 45 mm).
- **Doubler les montants** : un style peut avoir `doubled` (tous les montants doublés, collés côte à côte, comptés deux fois) et `doubleAboveMm` (doublés dès que le mur est plus haut que cette hauteur). Dans la commande de style de mur (`wallstyleedit`), sur la couche concernée : `"studs": {"widthMm": 48, "spacingMm": 600, "doubleAboveMm": ...}`. **Valeur de départ pour les montants acier M48 à 60 cm : 2,50 m.** C'est la plus basse des valeurs trouvées (tableaux fabricants et DTU 25.41 : 2,45 à 2,60 m pour des montants simples à 60 cm). **À vérifier** sur la fiche du système que tu poseras : la limite dépend du profilé, de l'entraxe et des plaques. Change-la dans l'éditeur de styles de mur (tableau « Montants ») pour tout le style, ou dans la palette Propriétés d'un mur sélectionné (cases « Montants doublés » et « Doubler au-dessus de (mm) ») pour ce mur seulement ; en commande, c'est `doubleAboveMm`. Les montants bois n'ont pas de hauteur de doublage par défaut.
- **Pas comptés** : doubles montants et linteaux autour des portes et fenêtres, lisses haute et basse, entretoises, ni les murs courbes (sans montants). Le volume de laine n'est pas diminué du volume des montants.



Une seule couche de terre crue (pisé, bauge ou adobe), **600 mm par défaut**. Pour changer l'épaisseur : gestionnaire de styles de mur, ligne « Terre crue ». Pour ajouter un enduit sur une face ou les deux : ajouter une couche dans le même gestionnaire.

## 3. Conversion d'un plan

Dans **Convertir un plan existant**, la liste des styles de mur est maintenant **en français** (« Cloison 72/48 », « Voile-refend 180 »…). Les deux nouveaux styles y sont proposés comme les autres.

## 4. Canapé avec méridienne : choisir le côté

- **À la pose** (outil Mobilier) : taper **M** (« Miroir ») avant de cliquer ; l'aperçu change de côté, et le choix est gardé pour les canapés suivants.
- **Sur un canapé déjà posé** : sélectionne-le, puis dans les **Propriétés**, coche **Inversé (autre côté)**.
- En ligne de commande : `furnitureadd` / `furnitureedit` avec `mirror: true` ou `false`.

Cela marche pour tout meuble qui n'est pas symétrique (canapé d'angle, par exemple).
