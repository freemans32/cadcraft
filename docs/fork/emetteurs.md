# Radiateurs et planchers posés d'après le bilan (E6)

## Fait : les radiateurs

- `RADIATORS`, et le bouton « Poser les radiateurs » du Bilan thermique (type de panneaux 11, 21, 22 ou 33, hauteur).
- Puissance demandée : celle du bilan, ramenée à ΔT 50 K avec la température de l'eau. Longueurs par pas de 100 mm, de 400 à 3 000 mm.
- Place : sous les fenêtres dont l'allège laisse passer le radiateur, sinon le long du mur libre le plus long ; portes, portes-fenêtres, appareils et sanitaires évités.
- Une pièce qui a déjà un radiateur est laissée ; une pièce sans assez de mur est dite, avec les watts posés et demandés.
- Puissance au mètre **indicative** (type 22, 600 mm : 1 700 W/m) : `perMetre` prend celle de la fiche du fabricant.
- La puissance donnée est écrite sur le radiateur : « Dimensionner les tuyauteries » la lit au bout des tuyaux d'eau chaude.

Pour la 3D : `EquipmentKind::{Radiator, TowelRail, ColumnRadiator}` (dos vers +y du bloc, contre le mur à 40 mm), `EquipmentParams::radiator` = `RadiatorFit` (`side`, `centres_mm`, `valve`, `dt50_w`), dessous à 150 mm (sèche-serviettes : 600 mm), `equipment_low` complété.

## Reste : le plancher chauffant

Deux objets nouveaux : la **boucle** (tracé aller et retour en polyligne, diamètre et pas du tube, repère, collecteur d'où elle part) et le **collecteur** (armoire murale, nombre de départs). La puissance au m² et la température de surface sont déjà dans le bilan.
