# Supports en rail 41 mm (`RAILSUPPORTADD`)

Une rangée de supports en rail à fente, posée le long des réseaux : premier support, dernier support, ceux du milieu sont répartis. C'est un objet à part (`RackParams`), pas un réglage du réseau : il porte plusieurs réseaux à la fois.

| Montage | Ce que c'est |
|---|---|
| `rods` | rails suspendus par deux tiges filetées, M8, M10 ou M12 |
| `rails` | montants en rail fixés au plafond, traverses entre eux |
| `wall` | consoles sur platine, avec ou sans jambe de force |
| `floor` | cadre en rail sur deux platines |

1 à 5 niveaux. L'altitude donnée est le dessus du rail le plus bas (le pied pour un cadre au sol). Équerres « Grande, 2 + 2 trous » ou « Petite, 1 + 1 trou », dans l'angle sous la traverse.

## Le rail

41x21x1,5, 41x21x2, 41x41x2, 41x41x2,5, 41x62x2,5 ; en double pour 41x21x2, 41x41x2 et 41x62x2,5. Poids, inertie, module, contrainte admise et charge maximale : [fiche du fabricant](https://www.muepro.com/out/media/INSTALLATIONSSCHIENEN-MPR-SYSTEMSCHIENE-4121-1_5_FR.PDF), lue.

La charge admise est la plus petite des trois : contrainte, flèche de 1/200 de la portée, charge maximale de la fiche ; le poids du rail est enlevé. Charge répartie, rail sur deux appuis ou console. « Automatique » prend le rail le plus léger qui suffit. La jambe de force n'augmente pas la charge admise.

**Seul le rail est vérifié** : ni les tiges, ni les chevilles, ni les équerres, ni le cadre.

## La charge

Lue sur les gaines et les tuyaux du même niveau qui croisent le rail et dont le dessous est à 60 mm près au dessus d'un rail (sans altitude : sur le plus bas). Chacun pèse sur un support la distance jusqu'au suivant ; le support le plus chargé compte.

- Gaine : tôle selon la taille, 10 % en plus pour les joints, isolant à 50 kg/m³ (hypothèse).
- Tuyau : plein d'eau. Acier : le diamètre nominal est pris comme diamètre intérieur, donc un peu trop lourd. Les autres tubes : cuivre de 1,5 mm (hypothèse, plus lourd que le plastique).
- Chemin de câbles : non pesé, à taper.

La charge est relue quand le support est modifié ou par « Relire la charge sur les réseaux », pas quand un réseau bouge.

## Les supports déjà là (`SUPPORTS`)

`rail` (`auto`, un rail, `none`) et `double` : le trapèze, la console et le support en H disent leur rail, choisi avec le poids du réseau et l'espacement. Sans réponse, rien ne change au métré. La longueur des tiges y reste inconnue.

## Le métré

Métré CVC, tableau « Rails et équerres » : rail (coupes, mètres, kg), tiges (nombre, mètres), écrous et rondelles (deux par tige et par niveau), équerres, boulons (un par trou), platines, chevilles (une par tige, deux par platine), jambes de force, capuchons. Repris dans les prix, l'Excel et le CSV.

## Pour la 3D

`RackParams::build()` : barres et platines (`Metalwork`), `corners` (équerres : l'angle, le sens, la longueur, les trous), `caps` (capuchons). `metalwork()` donne tout en barres simples. IFC : `IfcElementAssembly`.

## Fenêtre de réglage

Le « i » de Support en rail ouvre une fenêtre : réglages à gauche ; à droite les modèles en images, l'objet en volume à tourner, son plan et le métré d'un petit exemple. Le bouton du bas lance l'outil avec ces réglages, gardés pour les suivants. Sans la fenêtre : `RAILSUPPORTSETUP`.
