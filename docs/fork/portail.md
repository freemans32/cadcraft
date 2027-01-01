# Portails

Outil **Portail** (Dessin ▸ Architecture, palette Ensembles d'outils ▸ Bâtiment) : un seul outil pour les portails et les portillons, seuls ou dans une clôture. Il remplace « Portail de clôture » ; les clôtures déjà dessinées avec un portail s'ouvrent comme avant.

## La fenêtre du « i »

Le petit « i » à côté de l'outil ouvre une fenêtre où tout se règle : neuf modèles prêts en images, le portail vu de face avec une personne à côté pour juger la taille, la vue de dessus avec l'ouverture, tous les réglages à gauche et le métré en bas. « Dessiner ce portail » lance le tracé avec ces réglages. C'est la première fenêtre de ce genre : les autres outils gardent pour l'instant leur notice dessinée.

## Dessiner

- Seul : cliquez un côté du passage, l'autre côté, puis le côté où il s'ouvre.
- Dans une clôture : un seul clic, à moins de 30 cm de la clôture. Il en prend la hauteur, le remplissage, les couleurs et les poteaux. « Aspect propre » lui donne les siens ; ses piliers remplacent alors les poteaux de la clôture. Dès que vous choisissez un modèle ou un aspect, « Aspect propre » se coche.

Propriétés change tout ensuite. Poignées d'un portail seul : la première le déplace, la deuxième règle sa largeur et sa direction, la troisième choisit le côté d'ouverture. Dans une clôture, sélectionnez la clôture : chaque portail a les trois mêmes, la première le fait glisser le long de la clôture sans dépasser ses poteaux. Avant le clic de pose, le portail se voit sur la clôture ; s'il n'y tient pas, rien ne s'affiche.

## Ce qui se règle

- Ouverture : un vantail (portillon jusqu'à 1,50 m), deux vantaux égaux ou inégaux, coulissant sur rail, coulissant autoportant, pliant à quatre vantaux.
- Remplissage : lames horizontales ou verticales, barreaux, planches, panneau plein, plein en bas et barreaux en haut, tôle perforée, grillage, treillage ; largeur et vide des lames. Une case vidée reprend la valeur courante.
- Haut droit, bombé, creux ou en biais (hauteur donnée côté gonds), avec ou sans pointes. Un haut bombé dépasse la hauteur donnée de 16 % au milieu ; un haut creux descend de 20 %.
- Piliers, chapeaux, matière et couleurs.
- Moteur à bras ou enterré (battant), à crémaillère (coulissant). Changer d'ouverture retire un moteur qui ne convient plus.
- « Ouvert à l'écran » : de 0 à 100 %, pour le plan et la 3D. Le métré n'en dépend pas.

Un portail coulissant indique la place à garder libre : sa largeur (1,4 fois pour un autoportant) plus le pilier. Dans une clôture, le manque de place est signalé.

## Métré

Métré de structure, « Garde-corps et métallerie », ligne par ligne : portail, vantaux et leur surface, cadre, chaque lame, barreau ou planche, pointes, piliers et chapeaux, rail, galets, guide, chariots, réception, butées, gonds, serrure et poignée, moteurs, crémaillère, photocellules, feu. Les longueurs sont celles des pièces en place, sans chutes.

## Ce que l'outil ne fait pas

Ni les fondations, ni la force du moteur, ni la conformité d'un portail motorisé (sécurité des personnes) : voyez avec le fabricant et l'installateur. Les tailles des moteurs et des ferrures dessinés sont indicatives.

## Commandes

`GATEADD` (`{points}` seul, `{at}` dans une clôture), `GATEEDIT` (`{handle}` ; pour une clôture `gate` donne le numéro du portail, `remove` le retire), `GATESETUP` (le prochain portail tracé à la main).

## Pour le code

`crates/doc/src/ventilation/gate.rs` : `GateSpec` dit ce qu'est un portail, `GateParams::build()` donne ses pièces en mm dans le repère du bloc (ouvert comme à l'écran), `GateSpec::colour_of` leur couleur. Une clôture donne ses portails dans `FenceBuilt::gates`, et `FenceParams::gate_spec` leur aspect. Le plan, le métré, l'export IFC, l'image de la fenêtre et la 3D lisent les mêmes pièces. Commandes : `cmd/gate.rs`. Fenêtre : `palettes/gatewindow.rs`, Propriétés : `palettes/gateprops.rs`.
