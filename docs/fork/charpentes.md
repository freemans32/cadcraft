# Charpentes en bois et en acier : ce que l'outil calcule, d'où viennent les valeurs, et ce qu'il ne fait pas

Commandes : `ROOFFRAMEADD`, `ROOFFRAMEEDIT`, `ROOFFRAMECHECK`, `ROOFFRAMEELEVATION`, `ROOFFRAMENOTE`, `ROOFFRAMECOVER`. Code : `crates/doc/src/ventilation/framing/`.

C'est un **prédimensionnement**, pour un plan et un chiffrage. Un bureau d'études vérifie avant toute commande et toute construction.

## Ce qui est calculé

- Sept modèles : ferme traditionnelle, entrait retroussé, fermettes en W, fermettes de comble, une pente en lamellé-collé, et en acier portique et ferme treillis sur poteaux.
- Charges : couverture, bois, isolation, plafond, panneaux solaires, charges suspendues, plancher de comble, une personne sur le toit.
- Neige : région, altitude, forme du toit, arrêts de neige, neige exceptionnelle. Vent : région, terrain, relief, hauteur, vent de face, arrière et de pignon, grande porte ouverte, soulèvement en rive.
- Une ferme est résolue comme un portique plan. Chaque barre est vérifiée en résistance, flambement, déversement, cisaillement, flèche et, si on le demande, au feu.
- Le débord est vérifié en porte-à-faux, chevron ou fermette, avec une personne en rive partagée entre deux chevrons.
- L'arêtier est aussi vérifié dans son débord, à l'angle du toit.
- L'acier est du S235, vérifié en élastique : résistance, flambement, déversement, cisaillement, flèche, déplacement des têtes de poteaux (H/150). Le vent sur les murs charge les poteaux. Ceux du portique sont articulés au pied ; ceux du treillis sont encastrés.
- Un arbalétrier n'est tenu dans le plan de la ferme que par la contrefiche, la jambette ou l'entrait retroussé, pas par les pannes. Avant le 31 décembre 2026 au soir, l'outil comptait les pannes : il pouvait choisir un arbalétrier trop petit.
- Les assemblages, les appuis et les efforts de contreventement (vent, séisme) sont donnés en kN.
- Les sections sont choisies parmi celles du commerce pour ne pas dépasser le taux de travail demandé (85 % au départ). Une section tapée à la main est gardée.

## D'où viennent les valeurs

Les DTU et les normes AFNOR sont payants : **leur texte n'a pas été lu**. Les valeurs viennent de documents publics qui en donnent les tableaux. Documents lus :

- [Actions du vent sur les bâtiments selon l'Eurocode 1, article C 3 306](https://educnet.enpc.fr/pluginfile.php/40694/mod_resource/content/0/Actions%20du%20vent%20sur%20les%20b%C3%A2timents%20selon%20lEurocode%201%20%E2%80%93%20Partie%201-4.pdf) : terrains, pression de pointe, coefficients des toits et des murs
- [CSTB, cahier 3656 de février 2009](https://icab.eu:443/force/doc/cstb_ecahier_3656_nv.pdf) : zones de vent par département ; un découpage par commune l'a remplacé depuis
- [ArcelorMittal, guide des actions climatiques, 2025](https://cdn.buildingsolutions.arcelormittal.com/datasheet/10359729225758/Guide-Actions-climatiques-sismiques-Ed.-4A-Septembre-2025.pdf) : pressions de contrôle, bâtiment ouvert
- [Codifab, assemblages par tiges](https://www.codifab.fr/uploads/media/61702ea2e9525/guide-assemblages-tiges-a-froid.pdf) : résistance des boulons avec plaque au centre
- [Éduscol, vérification des assemblages](https://sti.eduscol.education.fr/sites/eduscol.education.fr.sti/files/ressources/pedagogiques/12254/12254-verification-des-assemblages-aux-eurocodes.pdf) : embrèvement et appui
- [Codifab, assemblages traditionnels au feu](https://www.codifab.fr/uploads/media/61af7eecca0bd/dimensionnement-au-feu-des-assemblages-traditionnels-2016-06-29.pdf) et [guide des entrepôts en lamellé-collé](https://www.codifab.fr/uploads/media/61af7e8c39171/guide-isi-de-verification-des-entrepots-en-blc.pdf) : vitesse de combustion et section restante
- [Arrêté du 22 octobre 2010](https://www.doubs.gouv.fr/contenu/telechargement/37929/234326/file/arrete_du_22_10_10_regles_parasismiques_batiments_risque_normal.pdf) : accélérations, sols et catégories de bâtiment
- [Codifab, Initiation à la charpente](https://www.codifab.fr/sites/default/files/guideinitiationcharpente_web.pdf) : poids des couvertures, neige et altitude, combinaisons, flèches, tableaux de pannes et de chevrons (Eurocodes 1 et 5, EN 338)
- [CSTB, cahier 3655 de février 2009](https://www.icab.eu/force/doc/cstb_ecahier_3655_n.pdf) : zones de neige par département
- [Codifab, guide de la charpente industrialisée](https://codifab.fr/uploads/media/664f55a1c0b0b/guide-technique-charpente-150424-sp.pdf) : familles de fermettes, épaisseurs, antiflambement et contreventement
- [Compagnons du Devoir, charpente traditionnelle](https://biblio-bois.info/wp-content/uploads/2018/06/IdentifierSystConstrCharpTradi.pdf) : types de fermes et vocabulaire
- [Livret de ressources du BTS bois 2022](https://sti.eduscol.education.fr/sites/eduscol.education.fr.sti/files/concours-examens/15123/15123-e42-bts-scbh-2022-livret-ressources-copie.docx) et [manuel SCIA bois](https://downloads.scia.net/support/sciaengineer/manuals/24/MAN%20%5BFra%5D%20SCIA24.0%20-%20Advanced%20Concept%20Training%20Timber.pdf) : coefficients de durée, d'humidité et de sécurité
- [FFB, à chaque ouvrage son NF DTU](https://www.ffbatiment.fr/techniques-batiment/gros-oeuvre-structure/construction-charpente-bois/dossier-bam/construction-bois-a-chaque-ouvrage-son-nf-dtu) : DTU 31.1 pour la charpente traditionnelle, 31.3 pour les fermettes

Non recoupé avec une deuxième source : la classe GL24h, la formule de déversement, les limites de flèche, et pour l'acier : le S235, les courbes de flambement, les boulons 8.8, les soudures et la limite de déplacement des poteaux. Les cotes des IPE sont comparées à celles de la table d'un IPE 200.

Un contrôle a été fait sur des tableaux publics de portées de pannes C24 : l'outil accepte 13 à 33 % de charge permanente en plus que ces tableaux. C'est la raison du taux de travail visé de 85 %.

## Ce que l'outil ne fait pas

- Une charpente couvre un rectangle. Un bâtiment en L ou en T reçoit une charpente par partie ; celle de l'aile se prolonge sur le toit voisin (`valley`), avec sa noue. Les deux couvertures doivent partir de la même hauteur : si les sections diffèrent, il faut corriger la hauteur des murs de l'aile de l'écart affiché.
- Noue : la neige y suit la règle des toits à versants multiples (Codifab, p. 26) : coefficient `0,8 + 0,8 α/30`, 1,6 au plus, avec la moyenne des deux pentes, puis elle redescend vers les faîtages. La charpente voisine porte le bout de l'aile (`wing`, rempli tout seul quand l'aile est dessinée) : chevrons, pannes et fermes sont vérifiés à l'endroit le plus défavorable, avec la même couverture et le même isolant que les siens. Une seule section par type de pièce : loin de l'aile, plus petit peut suffire. De plusieurs ailes, seule la plus large compte. Si la charpente de l'aile est effacée, remettre à 0 la portée de l'aile dans les propriétés de celle qui la portait. Un toit sans charpente dessinée sous l'aile reste à vérifier à part.
- Les pannes des pignons sont portées par les murs pignons, sauf en acier et en fermettes.
- Au-dessus de 1000 m, les accumulations de neige et la glace en rive sont à étudier à part.
- En fermettes, les plaques à dents sont choisies par leur fabricant.
- En acier : le feu, les platines, les jarrets, les tiges d'ancrage, les massifs, le bardage et ses lisses ne sont pas calculés. Les boulons du portique sont une estimation.

## Fenêtre de réglage

Le « i » de Charpente ouvre une fenêtre : réglages à gauche ; à droite les modèles en images, l'objet en volume à tourner, son plan et le métré d'un petit exemple. Le bouton du bas lance l'outil avec ces réglages, gardés pour les suivants. Sans la fenêtre : `ROOFFRAMESETUP`. Les sections et le taux affichés sont ceux de l'exemple : chaque charpente posée est recalculée pour sa portée.
