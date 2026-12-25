# Vue isométrique cotée d'un réseau (M4)

`ISOVIEW` (palette CVC, menu Dessin > CVC) : on choisit un tuyau ou une gaine, puis l'endroit de la vue. Un seul tronçon montre tout ce qui lui est relié, du même service ; l'aller et le retour ont chacun leur vue. Plusieurs tronçons ne montrent qu'eux.

- **À l'échelle.** Les trois directions sont dessinées à leur vraie longueur, à 30° : on mesure le long d'elles.
- **Coté.** Taille et longueur de chaque tronçon (sa longueur ajoutée comprise), hauteur de chaque verticale, altitude aux extrémités libres et aux changements de niveau.
- **Les verticales** viennent des altitudes : deux tronçons qui se rejoignent à deux niveaux différents.
- **Les vannes et pompes en ligne** sont dessinées et nommées ; le réseau continue de l'autre côté.
- **Au bout des tronçons** : le nom de l'appareil (équipement, centrale, appareil sanitaire) ou le débit de la bouche.
- **Elle suit le plan** : déplacer, changer d'altitude, ajouter un tuyau, une vanne ou un appareil la redessine. Si le tuyau choisi au départ est supprimé, elle suit le reste de son réseau ; si tout est supprimé, elle reste telle quelle.
- **Propriétés** : le coin d'où on regarde (quatre), tout le réseau ou les tronçons choisis, hauteur du texte.
- Un tronçon sans altitude est dessiné au niveau de celui qu'il rejoint, sinon à zéro, et leur nombre est dit.

**Pour la 3D.** Rien à dessiner : c'est un dessin à plat. `Drawing::iso_view_pieces` donne les pièces ; les verticales y sont calculées par `rises`, la 3D a déjà les siennes.

**Pas fait.** Le tuyau qui passe derrière un autre n'est pas coupé ; la pente d'une évacuation n'est pas dessinée  ; les colonnes entre deux étages ne sont pas suivies ; 800 tronçons au plus par vue ; une vue copiée dans un autre fichier ne suit plus rien de sûr, à refaire là-bas.
