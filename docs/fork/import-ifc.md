# Ouvrir une maquette IFC (E8)

## Le plan de travail

1. **Fait** : lire le bâtiment. Niveaux, murs droits, portes, fenêtres et passages, locaux, dalles, comme objets CADCraft.
2. **Fait** : portes doubles, coulissantes, pliantes ou tournantes, côté et gonds, degré coupe-feu.
   **Fait** : les couches des murs, de la face extérieure vers l'intérieur.
   **Murs d'épaisseur variable** : ils restent en contour, et leur nombre est dit. Mesuré le 25 décembre 2026 sur sept modèles publics : 3 murs sur 1 707 (un en croissant, deux bouts biseautés de moins de 30 cm), aucun dont l'épaisseur change par paliers. Les lire demanderait une nouvelle sorte de mur : à reprendre si un vrai fichier en a besoin.
3. **Fait** : poteaux et poutres, murs courbes, dalles et toits en pente.
4. **Fait** : l'usage des locaux d'après leur nom ou leur type d'occupation, leurs températures, leurs occupants et leurs débits quand le fichier les donne.
5. **Fait** : les réseaux. Dans nos fichiers, gaines, tuyaux, colonnes, câbles, goulottes, bouches, accessoires, centrales, équipements, sanitaires, appareils électriques et mobilier reviennent tels qu'ils étaient, là où le fichier les place. Depuis le 25 décembre aussi : vannes, pompes, chaudières, ballons et autres pièces de tuyauterie, régulation, planchers chauffants, escaliers, garde-corps, murs-rideaux, faux plafonds et toits (avant, l'export les oubliait sans le dire). Un faux plafond et un toit n'ont pas d'épaisseur dans CADCraft : ils sont écrits avec 20 et 200 mm.
   Dans ceux des autres logiciels, les gaines, les tuyaux, les colonnes, les bouches et les radiateurs.
   Leurs luminaires aussi. Leurs autres appareils (chaudières, pompes, centrales, sanitaires, tableaux) sont des blocs avec leur vraie forme, sans données de calcul : leur sorte, leur face avant ou leurs raccords ne sont pas assez dits.
   Leurs vannes, quand le fichier dit leur sorte (isolement, anti-retour, équilibrage, réglage, détente) et qu'un tuyau dessiné les traverse ; dans le modèle public essayé, les 4 vannes d'isolement sont sur des bouts verticaux non lus et ne sont donc pas posées.
   Leurs registres, clapets coupe-feu, silencieux et boîtes à débit variable ou constant, de la même façon, sur la gaine qui les traverse (essayé sur nos fichiers sans leurs données ; aucun modèle public essayé n'en a). Un clapet anti-retour ou de désenfumage n'a pas d'équivalent ici : il n'est pas lu.

## Ce qui est lu

- Fichier > Ouvrir, un `.ifc` (IFC2x3 et IFC4), sur le PC et sur le web. Le fichier d'origine n'est jamais réécrit : « Enregistrer » demande un nom.
- Unités : millimètres, mètres, pieds… Le dessin est toujours en millimètres.
- **Niveaux** : nom et hauteur du sol. Le premier niveau qui a des murs (ou, sans aucun mur, un objet) est affiché, les autres sont cachés (palette Architecture, Niveaux).
- **Murs** droits, ou droits d'un angle au suivant (fermés aussi) : axe, épaisseur, hauteur. Leurs couches (`IfcMaterialLayerSet`), la première du fichier sur la face extérieure ; une seule couche quand le fichier n'en donne pas dont l'épaisseur est celle du mur, et c'est dit. Un mur qui ne part pas du sol de son niveau y est ramené, et c'est dit.
- **Portes et fenêtres** : à la place et à la taille du trou qu'elles remplissent dans leur mur, sinon dans le mur où elles se trouvent. Un trou vide de 400 × 400 mm ou plus, qui traverse le mur, devient une baie libre ; les autres sont comptés et annoncés.
- **Sens des portes** : la norme dit qu'un vantail s'ouvre vers l'axe y du repère de la porte, gonds à gauche ou à droite pour qui regarde de ce côté (`IfcDoorTypeOperationEnum`, lu sur la porte ou sur son type). Une porte qui ne le dit pas est comptée et annoncée.
- **Nos propres fichiers** : chaque objet garde ses données CADCraft (jeu de propriétés `CADCRAFT_Data`). Une fenêtre ou une porte relue retrouve donc son style, son appui et son angle ; sa taille et sa place viennent toujours du trou.
- **Poteaux et poutres** : droits, de niveau, quand leur section est un profilé de la bibliothèque nommé par le fichier (et dont les cotes sont justes à 3 mm), ou un rectangle ou un cercle plein en béton. Les autres (profilés américains, bois, pentes) restent un contour sur `IFC-OUTLINES`, et c'est dit.
- **Locaux** : contour exact, numéro et nom, hauteur, usage, occupants, températures d'hiver et d'été, débit (`Pset_SpaceOccupancyRequirements`, `Pset_SpaceThermalRequirements`, `Pset_SpaceThermalDesign`), dans l'unité du fichier. Une valeur hors limites est laissée de côté, et c'est dit. **Dalles** : contour, trémies, épaisseur, altitude, sorte (plancher, toit, fondation) et pente. L'épaisseur d'un toit en pente est mesurée à la verticale.
- **Réseaux d'un autre logiciel** : une gaine ou un tuyau droit est lu dans sa forme (axe, section, dessous au-dessus du sol de son niveau). Une gaine souple va tout droit entre ses deux raccords. Là où un coude, un té ou une vanne les sépare, les axes sont prolongés jusqu'à leur croisement.
  - L'air et le fluide viennent du nom ou de la sorte du réseau (« Return Air », « Hydronic Supply », « ECS »…), en français et en anglais. Une gaine qui ne le dit pas est prise en soufflage, et c'est dit ; un tuyau qui ne le dit pas reste un contour.
  - Un tronçon vertical qui traverse un plancher devient une colonne sur chaque niveau, sous un même nom. Les autres restent des contours, et leur nombre est dit.
  - **Bouches** : place, taille, altitude. Le débit est rarement écrit : il est alors supposé à 2,5 m/s dans le col, et c'est dit. **Radiateurs** : place, taille, altitude ; leur puissance n'est pas lue.
- **Murs courbes** : un arc entre deux cercles de même centre, seul ou entre des côtés droits.

## Les objets : modèles de fabricants, mobilier, sanitaires, escaliers

- Un objet sans équivalent dans CADCraft garde sa **vraie forme** : un bloc fait de maillages (`PolyfaceMesh`), posé là où le fichier le place. Les objets qui répètent la même forme partagent un bloc. Un fichier qui ne contient qu'un objet s'ouvre donc aussi.
- **Dans le dessin ouvert** : Fichier > Importer..., ou la commande `INSERT` avec le chemin du fichier. L'objet est mis à l'échelle de l'unité du dessin ; son point de base est au milieu de son pied.
- En plan, seules les arêtes vues de dessus sont dessinées : les découpes d'une face plate sont cachées, et aussi les plis de moins de 30°.
- **Bibliothèque** : un modèle importé (objet IFC, DWG ou DXF qui contient de la 3D) est copié dans votre dossier de modèles et se repose depuis la palette Blocs. Sans dossier, une fenêtre le demande. Rien n'est jamais remplacé : un nom déjà pris reçoit un numéro. Réglages dans Options ▸ Ouvrir et enregistrer ; sans fenêtre, commande `modellibrary`. Sur le web, rien n'est copié. Un bâtiment avec ses niveaux n'est pas un modèle : il n'est pas copié.
- **Limites** : 500 000 faces par fichier, 2 000 points par face, 32 000 sommets par maillage (un objet plus gros en a plusieurs). Au-delà, ou pour une surface courbe (`IfcAdvancedBrep`, balayage), l'objet est la boîte de chacun de ses morceaux, et c'est dit. Un trou découpé dans une forme (`IfcBooleanResult`) n'est pas fait.

## Ce qui n'est pas lu est dit

À l'ouverture, la ligne de commande donne le nombre d'objets lus et de ceux qui ne le sont pas. Un mur qui n'est pas droit est laissé en contour sur le calque `IFC-OUTLINES`. Une porte dans un mur-rideau ou un toit n'est pas posée. Un local dont l'usage n'est pas connu est pris comme un bureau sans personne ; leur nombre est dit : à vérifier avant tout calcul de débit. Les noms sont compris en français et en anglais.

## Ce que notre export écrit en plus

Chaque ouverture perce maintenant son mur (`IfcOpeningElement`, `IfcRelVoidsElement`, `IfcRelFillsElement`) : les autres logiciels peuvent faire le trou. Une baie libre est un trou sans porte. Un fichier écrit puis rouvert rend les mêmes murs, ouvertures, locaux et dalles.

## Mesures (maquettes publiques)

| Maquette | Lecture | Murs | Portes, fenêtres et baies | Locaux | Pas lus |
|---|---|---|---|---|---|
| Maison (IFC4) | 0,02 s | 5 | 7 | 4 | 0 |
| Maison à combles (IFC4) | 0,03 s | 13 | 16 | 7 | 4 poutres (contour) |
| Deux logements (IFC2x3) | 0,04 s | 57 | 36 | 19 | 2 fenêtres de toit, 2 locaux |
| Bureaux, 2 niveaux (IFC2x3) | 0,25 s | 487 | 173 | 99 | 0 |
| Clinique, 2 niveaux (IFC2x3) | 0,8 s | 1 077 | 342 | 269 | 3 murs, 6 portes |

| Maquette de réseaux | Gaines et tuyaux lus | En contours | Autres |
|---|---|---|---|
| Deux logements, chauffage (IFC2x3) | 185 sur 246 | 61 verticaux | 20 radiateurs |
| Deux logements, plomberie (IFC2x3) | 153 sur 231 | 78 verticaux | |
| Bâtiment de réseaux (IFC4) | 1 134 sur 1 328 | 184 verticaux, 10 autres | 309 bouches |

Temps d'un programme non optimisé. Surface des locaux comparée à celle écrite dans le fichier : 19 sur 19 à moins de 1 % pour trois maquettes. Les trois autres écrivent une surface mesurée autrement (toujours plus grande, sans doute à l'axe des murs) : non comparable.

Source : schéma public ISO 16739 (IFC), sans lire le code d'un autre logiciel.
