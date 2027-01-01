# Clôtures

Outil **Clôture** (Dessin ▸ Architecture, palette Ensembles d'outils ▸ Bâtiment) : poteaux, remplissage, soubassement et portails le long d'un tracé. Même fonctionnement que le garde-corps et le mur-rideau.

## Dessiner

1. « Type » choisit un modèle prêt : panneaux grillagés (avec ou sans lamelles), grillage souple, lames aluminium (jointives ou ajourées), planches de bois (régulières ou de hauteurs variées), lames composites, muret avec piliers. « Hauteur » change sa hauteur.
2. Cliquez les angles, puis Entrée ; « Fermer » revient au premier point.
   Chaque côté est dans le dessin dès son deuxième point : Annuler retire le dernier, Échap garde les autres, un clic sur le premier point ferme la clôture.
3. Un portail ou un portillon : outil **Portail**, un clic sur la clôture (voir [`portail.md`](portail.md)).

Tout se change ensuite dans Propriétés : remplissage, matière, couleurs, poteaux, soubassement, terrain, portails.

## Règles suivies

- Un poteau à chaque angle et de chaque côté d'un portail ; l'espacement demandé est un maximum, les travées d'un côté sont égales.
- La hauteur est prise au-dessus du terrain, soubassement compris.
- Terrain en pente : « Dénivelé du terrain » pour une pente régulière, ou `ground` (une hauteur par point) par la commande. « Suit le terrain » incline le remplissage ; « Par paliers » garde chaque travée de niveau, à la hauteur de son point haut. Un portail est toujours de niveau.
- Des panneaux rigides inclinés, ou un portail coulissant sans place pour coulisser, sont signalés.
- Bois, lames et panneaux pleins sans soubassement restent à 50 mm du sol.

Les règles de hauteur en limite de propriété (urbanisme, voisinage) ne sont pas vérifiées : voyez votre mairie.

## Métré

Métré de structure, tableau « Garde-corps et métallerie » (écran, Excel, CSV) : poteaux et chapeaux, panneaux, grillage et fils de tension, lames, planches et lisses, treillage, lamelles, plaques, mètres et surface de muret, portails avec leur cadre et leurs ferrures. Les longueurs sont celles des pièces en place : ni chutes, ni partie enterrée des poteaux, ni fondations.

## Commandes

`FENCEADD`, `FENCEEDIT` ; les portails par `GATEADD` et `GATEEDIT`.

## Pour le code

`crates/doc/src/ventilation/fence.rs` : `FenceParams::build()` donne toutes les pièces en mm dans le repère du bloc ; le plan, le métré, l'export IFC et la 3D lisent les mêmes. Commandes : `crates/engine/src/cmd/fence.rs`. Propriétés : `palettes/fenceprops.rs`.

## Fenêtre de réglage

Le « i » de Clôture, de Garde-corps ou de Pergola ouvre une fenêtre : réglages à gauche ; à droite les modèles en images, l'objet en volume (à tourner à la souris ou au curseur), son plan et son métré pour un petit exemple. « Dessiner » ferme la fenêtre et lance l'outil avec ces réglages, gardés pour les suivants. Mêmes réglages sans la fenêtre : `FENCESETUP`, `RAILSETUP`, `PERGOLASETUP`.
