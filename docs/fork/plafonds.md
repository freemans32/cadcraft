# Plafonds et planchers à poutrelles

## Plafond (`CEILINGADD`, `DESIGNEDIT`)

Un seul outil, le genre se choisit : dalles 600x600 (comme avant), placo sur fourrures, placo sans suspentes (montants de mur à mur), lambris, plâtre. **Les plafonds déjà dessinés ne changent pas.**

Il lit ce qui est dessiné au-dessus de lui, au même étage :

| Au-dessus | Accroche |
|---|---|
| Charpente | une suspente sur chaque ferme utile, 1,20 m au plus entre deux |
| Chevrons (plafond en pente) | idem, le long de la pente |
| Solives, poutrelles et hourdis, poutres acier | sur chacune, 1,20 m au plus |
| Dalle pleine, ou rien | réparties, 1,20 m au plus |

- Les fourrures vont en travers de ce qui porte. Tout est relu quand une commande change le dessin.
- Sous un comble, l'isolant (laine de verre 300 mm) et le pare-vapeur sont ajoutés si rien n'est demandé.
- La charpente prend le poids du plafond dessiné à la place de celui qu'elle suppose, et rechoisit ses sections.
- Le bilan thermique prend la résistance de l'isolant du plafond, sous un comble ou sous une toiture. Avec une dalle de toiture dont les couches sont connues, les deux s'ajoutent.
- `CEILINGCASING` : caisson autour d'une gaine, ou tracé. `CEILINGHATCH` : trappe.
- Un plafond ne suit pas un mur qu'on déplace : bougez ses poignées.

Règles, lues dans le guide d'un fabricant de plaques (« L'Intégrale », plafonds, avril 2023) : fourrures tous les 60, 50 ou 40 cm pour un isolant de moins de 6, 10 ou 15 kg/m² ; charge d'une suspente 38 kg sous bois, 55 sous béton ou acier, 63 sous hourdis, vent de 10 kg/m² compris ; portées des montants.

Isolants soufflés, d'après des fiches de fabricants : laine de verre 13 kg/m³ (11 à 15) et λ 0,046, sacs de 17 kg ; laine de roche 23 kg/m³ (21 à 25) et λ 0,045, sacs de 20 kg. Un isolant soufflé est refusé (avertissement) au-dessus de dalles et sur un plafond en pente.

Métré : plaques, fourrures ou montants, cornière et ses fixations, suspentes et leurs fixations, vis, bandes, enduit, caissons (ossature, bande d'angle), trappes, isolant (m², kg, sacs), pare-vapeur et son adhésif ; pour les dalles : porteurs, entretoises, cornière, suspentes. Chutes comprises pour les plaques (5 %) et le pare-vapeur (10 %) ; le reste est net. Rallonges de fourrures et longueurs de tiges non comptées.

Hypothèses : plaques de 10 et 13 kg/m², isolants en rouleaux ou panneaux de 15, 30 et 50 kg/m³, ouate 30 kg/m³, pare-vapeur en rouleaux de 1,50 m, fourrures à 40 cm sous plaque hydrofuge, plâtre de 12 mm. Les DTU n'ont pas été lus. L'ossature primaire est signalée quand elle manque, elle n'est pas dessinée. Les découpes des luminaires et des bouches ne sont pas comptées.

## Plancher (`SLABADD`, `SLABEDIT`, « Porté par »)

Poutrelles et hourdis (béton, terre cuite, polystyrène) ou solives en bois. La dalle garde ce qui porte, le plafond ce qui pend : rien n'est compté deux fois. Au métré, le béton d'une dalle à poutrelles est celui qu'on coule (dalle de compression et nervures), plus son épaisseur entière.

Entraxe de 60 cm par défaut, 75 au plus ; 4 cm de béton sur hourdis, 5 sur polystyrène (fédération française du bâtiment). Rien n'est calculé : hauteur et portée viennent du fabricant.

## Dans le code

`doc/ventilation/ceiling_build.rs` (`CeilingParams::works()` : toutes les pièces, lues par le plan, la coupe, le métré et la 3D ; `study()` : charges et avertissements ; `Drawing::above_ceiling`), `doc/ventilation/slab_joists.rs`, `engine/cmd/ceiling.rs` (`after_command` : relecture).

## Fenêtre de réglage

Le « i » de Plafond, Sous-face, Caisson ou Trappe ouvre une fenêtre : réglages à gauche ; à droite les modèles en images, l'objet en volume à tourner, son plan et le métré d'un petit exemple. Le bouton du bas lance l'outil avec ces réglages, gardés pour les suivants. Sans la fenêtre : `CEILINGSETUP`, `SOFFITSETUP`, `CEILINGCASINGSETUP`, `CEILINGHATCHSETUP`. La pente et ce qui porte le plafond se règlent une fois posé.
