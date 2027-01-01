# Toitures : gouttières, planches de rive, sous-face

Un toit (`ROOFADD`, `ROOFEDIT`) reçoit tout seul ce qui finit ses bords. Tout suit le toit : pente, débord, forme.

| Bord du toit | Ce qu'il reçoit |
|---|---|
| Bas de pente | gouttière, descentes, planche de rive, sous-face |
| Pignon | planche de rive en pente, sous-face |
| Haut d'une seule pente | planche de rive, sous-face |
| En biais (noue d'une aile) | rien |

- **Les toits déjà dessinés ne changent pas.** Cocher Gouttières, Planches de rive ou Sous-face dans leurs propriétés les ajoute.
- Un nouveau toit reprend les réglages du dernier toit modifié.
- Là où un autre toit du même niveau passe au-dessus, rien n'est posé (toit en L ou en T). C'est recalculé quand l'un des deux est ajouté ou modifié par une commande, pas quand il est seulement déplacé ou effacé.
- « Côté par côté » dans Propriétés : ce que chaque bord reçoit, et la place de ses descentes.

## Tailles

La surface de toit vue de dessus est partagée entre les descentes. La gouttière et la descente prennent la plus petite taille qui suffit (descente de 80 mm au moins). Une taille imposée trop petite est signalée.

| Développé de la gouttière | Surface par descente |
|---|---|
| 250 mm | 35 m² |
| 330 mm | 95 m² |
| 400 mm | 180 m² |

Descentes : 60 mm pour 40 m², 80 pour 71, 100 pour 113, 120 pour 161, 160 pour 287. Source, lue : [CAPEB, évacuation des eaux pluviales](https://www.capeb.fr/www/capeb/media//herault/document/Evacuation_eaux_pluviales.pdf), gouttière demi-ronde posée à 5 mm par mètre, 3 l/min par m².

Hypothèses à confirmer avec le fabricant : les gouttières carrées, moulurées et rampantes prennent les surfaces de la demi-ronde ; un crochet tous les 50 cm ; un collier de descente tous les 2 m. La pente de la gouttière n'est pas dessinée. Le texte du DTU n'a pas été lu.

## Sous-face seule

`SOFFITADD` dessine la même sous-face sous un porche, un auvent ou un balcon. C'est un plafond (`CeilingParams`) dont `lining` donne la matière : mêmes poignées, même hauteur, même coupe.

## Toit et charpente

Les deux se suivent. Changer la forme, la pente, le débord ou la hauteur du toit change la charpente qui le porte et rechoisit ses sections, et l'inverse. Une charpente qui ne peut pas prendre la forme demandée reste comme elle est et le dit. Si le faîtage tourne, il faut redessiner la charpente.

## Pente en degrés ou en %

Dans Propriétés, la pente d'un toit ou d'une charpente se tape dans l'unité choisie à « Pente exprimée en ». Un nombre suivi de `%` ou de `°` passe dans cette unité : `35%` ou `30°`. L'unité se voit aussi dans le repère du plan et dans la note de calcul ; le toit et sa charpente gardent la même, et le toit suivant la reprend. En commande : `pitch` est un nombre de degrés ou un texte comme `"35%"`, et `pitchUnit` vaut `degrees` ou `percent`. 100 % font 45°.

## Pente et débord par côté

Dans Propriétés, « Côté par côté » : chaque bord d'où part une pente a la sienne, chaque bord a son débord ; une case vidée reprend la valeur du toit. En commande : `sides: [{edge, pitch, overhang}]`. Toutes les pentes partent des murs, à la même hauteur : la plus raide pousse le faîtage vers l'autre côté. Au même débord, son bord bas est aussi plus bas : la gouttière de chaque côté reste de niveau, et Propriétés donne le débord qui remet les deux bords à la même hauteur.

Une charpente a la même pente des deux côtés : elle ne se pose pas sous un toit dissymétrique, et une charpente déjà là garde sa forme (c'est dit). Un débord propre à un côté ne change pas la charpente : ses chevrons gardent le débord général.

## Export IFC

Le toit est un `IfcRoof` ; gouttières et descentes (`IfcPipeSegment`), planches et sous-face (`IfcCovering`) en sont les parties (`IfcRelAggregates`). Relues par CADCraft, elles reviennent avec le toit, pas à part. Les crochets et les colliers ne sont pas exportés.

## Dans le code

`crates/doc/src/ventilation/roof_edge.rs` : `RoofTrim` (réglages, dans `RoofParams::trim`), `RoofParams::works()` (toutes les pièces en millimètres, lues par le plan, la coupe et le métré), `gutter_profile()`. Calque du plan : `A-ROOF-GUTR`.

Pas encore fait : les lucarnes.

## Fenêtre de réglage

Le « i » de Toit ouvre une fenêtre : réglages à gauche ; à droite les modèles en images, l'objet en volume à tourner, son plan et le métré d'un petit exemple. Le bouton du bas lance l'outil avec ces réglages, gardés pour les suivants. Sans la fenêtre : `ROOFSETUP`.
