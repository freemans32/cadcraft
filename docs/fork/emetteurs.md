# Radiateurs et planchers posés d'après le bilan (E6)

## Fait : les radiateurs

- `RADIATORS`, et le bouton « Poser les radiateurs » du Bilan thermique (type de panneaux 11, 21, 22 ou 33, hauteur).
- Puissance demandée : celle du bilan, ramenée à ΔT 50 K avec la température de l'eau. Longueurs par pas de 100 mm, de 400 à 3 000 mm.
- Place : sous les fenêtres dont l'allège laisse passer le radiateur, sinon le long du mur libre le plus long ; portes, portes-fenêtres, appareils et sanitaires évités.
- Une pièce qui a déjà un radiateur est laissée ; une pièce sans assez de mur est dite, avec les watts posés et demandés.
- Puissance au mètre **indicative** (type 22, 600 mm : 1 700 W/m) : `perMetre` prend celle de la fiche du fabricant.
- La puissance donnée est écrite sur le radiateur : « Dimensionner les tuyauteries » la lit au bout des tuyaux d'eau chaude.

Pour la 3D : `EquipmentKind::{Radiator, TowelRail, ColumnRadiator}` (dos vers +y du bloc, contre le mur à 40 mm), `EquipmentParams::radiator` = `RadiatorFit` (`side`, `centres_mm`, `valve`, `dt50_w`), dessous à 150 mm (sèche-serviettes : 600 mm), `equipment_low` complété.

## Les ventilo-convecteurs : fait

- Une cassette, un gainable, un mural, un plafonnier ou une console a une **alimentation** (Propriétés) : frigorigène, eau 2 tubes, eau 4 tubes. Avec de l'eau, il porte un `WaterCoil` : régimes (7/12 et 45/40 °C proposés), raccords, condensats, pertes de charge lues sur la fiche. Le débit est calculé.
- 48 modèles génériques, tous à remplacer par la fiche. Ils ne sont jamais choisis tout seuls : il faut demander de l'eau (Bilan thermique, « Alimentation »).
- « Dimensionner les tuyauteries » lit la puissance au bout des tuyaux. 4 tubes : un réseau d'eau glacée et un d'eau chaude. 2 tubes : sur un réseau change over, le plus grand des deux débits.
- Ce qui manque est dit : tuyau d'eau, condensats, écart de température du réseau différent de celui de l'appareil. La perte de charge de l'appareil entre dans celle du circuit.
- Puissance chaude des splits : 1,15 fois le froid, valeur générique arrondie ; si un modèle n'en a pas, le bilan dit que l'hiver n'est pas vérifié.

## Le plancher chauffant : fait

- `UNDERFLOOR`, et le bouton « Poser le plancher chauffant » du Bilan thermique (émetteurs : plancher chauffant ; forme, pas le plus large).
- `FLOORLOOPEDIT` et les Propriétés d'une boucle : pas, distance aux murs, forme, tube, profondeur, puissance ; le tube est retracé.
- `FLOORLOOPS`, les Propriétés du collecteur et le Métré : longueur, débit, perte de charge, réglage de chaque vanne ; mètres de tube par diamètre.
- **Pour la 3D** : `Drawing::floor_tube(h)` donne la boucle et son tube (`FloorTube` : `path` en coordonnées du dessin, bombements compris, `tube_mm`, `depth_mm` sous le sol fini) ; `FloorLoopParams::tube()` donne le même dans le repère du bloc. Le collecteur est un `EquipmentKind::Manifold` : dos vers +y, `outlets` départs, dessous à 400 mm (`equipment_low`).
- Reste : les points du contour ne se tirent pas encore à la souris ; 29 °C au sol partout (une salle de bains peut aller plus haut).

**Deux objets.**

- La **boucle** (`FloorLoopParams`, `crates/doc/src/ventilation/floor_loop.rs`) : contour chauffé, zones évitées, pas, tube (diamètre et épaisseur), bande laissée au bord, forme (escargot ou serpentin), repère « C1.3 », collecteur, amenée, puissance demandée.
- Le **collecteur** (`EquipmentKind::Manifold`) : une armoire murale, comme un radiateur le dos au mur ; `outlets` départs, la largeur en découle.

**Un seul tracé, sans croisement par construction.** `FloorLoopParams::tube()` le calcule ; le dessin, le métré et la 3D l'appellent.
Le sol libre est découpé en cases de deux pas de côté. Un arbre relie les cases de proche en proche, et le tube fait le tour de l'arbre : il part du collecteur, longe un côté de l'arbre jusqu'au bout, revient par l'autre. L'aller et le retour sont donc toujours côte à côte, l'écart est partout d'un pas, et deux tubes ne peuvent pas se croiser. Un arbre qui s'enroule donne l'escargot ; un arbre en lacets donne le serpentin. Une pièce en L ou un îlot central ne demandent rien de plus.

**La pose** (`UNDERFLOOR`, `floor_layout.rs`) :

1. pour chaque pièce chauffée du bilan, le pas le plus large qui donne la puissance ;
2. le nombre de boucles, d'après la longueur la plus grande permise ;
3. les amenées, du collecteur à chaque boucle : toutes tracées ensemble, un carreau de sol voulu par plusieurs devenant plus cher à chaque tour, jusqu'à ce que chacune ait le sien ; par les portes quand c'est possible, sinon sous une cloison (dit) ;
4. les boucles, qui contournent les amenées des autres ;
5. on recommence avec une boucle de plus là où c'est trop long.

**Ce qui est dit** : puissance non atteinte (watts donnés et demandés), pièce trop petite, boucle trop longue ou qui perd trop, collecteur trop loin, eau trop froide.

**Les valeurs** : `docs/fork/references-normes.md`. Toutes se règlent.
