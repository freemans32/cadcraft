# Ascenseurs (A2)

`ELEVATORADD` (« Ascenseur », section Aménagement) : la charge, le milieu de la porte palière sur la face intérieure de la gaine, puis le côté de la gaine. `ELEVATOREDIT` et Propriétés changent le reste.
L'objet (`ElevatorParams`, `crates/doc/src/ventilation/elevator.rs`) dessine la gaine, la cabine, le contrepoids et les portes sur `A-FLOR-EVTR`. **Les murs de la gaine et l'ouverture de
la porte** se dessinent comme les autres : l'ascenseur se pose dedans.

| Valeur de départ | D'où elle vient |
|---|---|
| Cabine 1000 × 1250, porte 800 (450 kg) ; 1100 × 1400, porte 900 (630 kg) | fiches publiques de fabricants |
| Cabine 1100 × 2100 (1000 kg), 2000 × 1400, porte 1100 (1275 kg) | usage courant, **à confirmer** |
| Gaine : cabine + 500 mm en largeur, + 350 mm en profondeur ; cuvette 1400 ; dernier niveau 3600 | usage courant, **à confirmer** : c'est le plan du fabricant qui compte |
| 75 kg par personne | usage courant, **à confirmer** (NF EN 81-20, non lue) |
| Fauteuil roulant : 1000 × 1250, porte 800 au moins | **à confirmer** (NF EN 81-70, non lue) ; dans un établissement recevant du public la règle peut demander plus |

Avec des niveaux dans le dessin, la course et le nombre de niveaux viennent d'eux, à partir du niveau courant.

**Ce qui le lit** : le contrôle des conflits (rien d'autre ne traverse la gaine), le tracé automatique, le plancher chauffant (pas de tube dessous), le métré de structure, l'export IFC
(`IfcTransportElement`, relu tel quel).

**Ce que la 3D doit dessiner** : avec `plan_mm()` (deux coins de la gaine, puis de la cabine, l'origine au milieu de la porte, x vers le fond) et `shaft_span_mm()` (du fond de la cuvette
à la dalle du dessus) : le vide de la gaine à travers les niveaux, la cabine de `car_height_mm` au niveau le plus bas, une porte palière de `door_mm` × `door_height_mm` par niveau.

**Pas fait** : le trou dans les dalles (à dessiner), les conflits avec les réseaux des autres niveaux, la puissance électrique du moteur, l'obligation d'avoir un ascenseur selon les
étages, la conversion d'un ascenseur déjà dessiné sur un plan.
