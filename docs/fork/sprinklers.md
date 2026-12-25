# Sprinklers (M6, première partie)

**Ce qui est fait.** Une tête de sprinkler est un appareil de « Lutte contre l'incendie » (onglet Électricité), sans circuit. `SPRINKLERS` remplit les pièces choisies, ou toutes ; `SPRINKLERCHECK` contrôle celles qui sont dessinées, posées à la main ou non.

**La pose.** D'équerre avec le mur le plus long. La pièce est essayée d'un bloc, puis découpée en rectangles dans un sens et dans l'autre ; le découpage gardé est celui qui a le moins de défauts, puis le moins de têtes. Dans chaque rectangle, la grille prend le moins de têtes possible, puis les cases les plus carrées, sans dépasser la surface d'une tête ni l'écart. Chaque endroit resté à sec (angle, retour de mur) en reçoit une. Une tête n'arrose pas derrière un mur de la pièce. Hauteur : celle du plafond du local si elle est connue, 2,50 m sinon. Une pièce qui a déjà une tête est laissée.

**Le contrôle.** Par pièce : aucune tête, trop peu pour la surface, un endroit trop loin de la tête la plus proche (le coin du plus grand rectangle qu'une tête couvre), deux têtes trop proches, une tête trop loin de la suivante.

**Les valeurs, à confirmer.** La NF EN 12845 n'a pas été lue. Tout se change dans la palette.

| Risque | Surface par tête | Écart au plus | Écart au moins |
|---|---|---|---|
| Faible | 21 m² | 4,6 m | 2 m |
| Courant | 12 m² | 4 m | 2 m |
| Élevé | 9 m² | 3,7 m | 2 m |

21 m², 12 m² et 2 m sont cités par des documents publics secondaires ; 9 m² et les trois écarts n'ont été confirmés par aucune source lue.

**Mesuré.** Un hall de 100 × 60 m avec un décrochement : 499 têtes posées et contrôlées en 0,33 s. Une pièce en L de 84 m² : 7 têtes, aucune à moins de 90 cm d'un mur.

**Pour la 3D.** Lire l'appareil `DeviceKind::Sprinkler` à `height_mm` : un petit corps sous le plafond et son déflecteur. IFC : `IFCFIRESUPPRESSIONTERMINAL .SPRINKLER.`

**Pas fait.** Le réseau de tuyaux et son calcul, la pompe et la réserve d'eau ; les obstacles (poutres, gaines, rayonnages) ; la distance sous le plafond ; les têtes murales ; la distance aux murs seule (elle est comprise dans la portée) ; la couverture des robinets d'incendie armés, qui demande de suivre le chemin du tuyau par les portes.
