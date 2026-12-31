# Supports de gaines, de tuyaux et de chemins de câbles (M2)

## Ce que c'est

Un support n'est pas un objet à part : c'est un réglage du tronçon qu'il porte (`supports` dans les données de la gaine, du tuyau ou du chemin de
câbles). Le tronçon s'allonge, se déplace ou change de taille : ses supports suivent, et le métré aussi. Aucune ligne n'est à reposer.

| Genre | Ce qu'il montre en plan |
|---|---|
| Trapèze (`trapeze`) | un rail en travers, plus large que le tronçon, et une tige de chaque côté |
| Collier (`clamp`) | un trait en travers et une tige sur l'axe |
| Support en H sur pieds (`feet`) | une traverse, un montant de chaque côté et le pied carré de 300 mm sous chacun |
| Console (`bracket`) | un bras en travers et sa platine, du côté du mur (réglage « autre côté ») |

## La règle de pose

- Sur la partie droite d'un tronçon (sans ses coudes ni ses cônes), le nombre de supports est la longueur divisée par l'espacement, arrondie au-dessus,
  et ils sont répartis également, un demi-pas à chaque bout. Deux tronçons qui se suivent ont donc toujours un espacement au plus égal à celui demandé.
- Un morceau droit de moins de 500 mm n'en porte pas : ses voisins le tiennent.
- Une montée ou une descente, une goulotte vissée au mur et une boucle de plancher n'en ont pas.

## L'espacement

Aucune valeur n'a de source lue : les normes qui en parlent (NF EN 12236 pour les gaines, NF EN 61537 pour les chemins de câbles) sont payantes, et la
charge admise vient du fabricant du support. Les espacements de départ (2 m pour une gaine, 1,5 m pour un tuyau ou un chemin de câbles) sont donc de
simples points de départ, écrits **« à confirmer »** tant que l'utilisateur n'a pas tapé le sien.

## Ce que la 3D lit

`Drawing::supports_of(h)` : pour chaque support d'un tronçon, son point sur l'axe, la direction du tronçon, le genre, la largeur et la hauteur portées
(isolant compris), le dessous quand il est connu, et le point en plan de chaque tige. C'est la même fonction que le dessin 2D et le métré.

Pour un support en H, `rods` donne les deux montants, `SUPPORT_FOOT_MM` le côté du pied ; il est posé au zéro du niveau (le dessus du toit).

## Les supports d'appareils (`STAND`)

Un appareil posé en toiture porte un réglage `stand` (`UnitStand`) : groupe extérieur, CTA (sauf tourelle et extracteur de gaine), déshumidificateur,
pompe, ballon, vase, bouteille, échangeur, chaudière.

| Genre | Ce que c'est |
|---|---|
| Châssis sur pieds (`feet`) | des rails dans la longueur, une traverse à chaque rangée de pieds, un pied de 300 mm sous chaque croisement ; 400 mm de haut au départ |
| Châssis pour toit incliné (`pitched`) | deux bras dans la pente, sur deux barres posées en travers du toit ; l'appareil reste de niveau, à 100 mm du toit côté haut au départ |

- **Une seule hauteur** : l'altitude de l'appareil. Donner une hauteur au support règle l'altitude d'après la dalle ou le toit dessiné dessous
  (`Drawing::decks`) ; changer l'altitude allonge les pieds. Un appareil déjà 150 à 1500 mm au-dessus du toit garde son altitude quand on lui met des pieds.
- **La pente** et son côté sont lus sur le toit à la pose, puis gardés : après avoir déplacé ou tourné l'appareil, choisir de nouveau sa hauteur.
- **Les raccords d'une CTA** montent avec elle ; une gaine ou un tuyau qui a sa propre altitude ne bouge pas.
- **Espacement des pieds** : 2 m au départ, sans source lue, écrit « à confirmer ».
- **Poids par pied** : le poids de l'appareil divisé par le nombre de pieds, sans le châssis ni le vent ni un centre de gravité décalé.
- **La 3D** lit `Drawing::stand_of(h, &decks)` : barres, pieds avec la hauteur de ce qu'il y a dessous, dessous de l'appareil.

## Pas fait

- La longueur des tiges : elle demande la hauteur du plafond au-dessus de chaque support.
- La charge d'un chemin de câbles. Le rail des autres supports : `supports-rail.md`.
- Un support déplacé à la main, un support évité au droit d'un clapet ou d'une trappe.
