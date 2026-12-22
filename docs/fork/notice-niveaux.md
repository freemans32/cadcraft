# Notice : les niveaux (étages)

> Fichier du fork (branche `perso`). Index : [`FORK.md`](../../FORK.md).

Un dessin garde une **liste de niveaux** : un nom, la hauteur du sol (mm) et la hauteur d'étage (mm). Chaque objet (mur, fenêtre, dalle, poteau, escalier, toiture, meuble, appareil, gaine…) peut se trouver sur un niveau. Un objet sans niveau est à l'altitude 0, comme avant.

## Où les trouver

Palette **Architecture**, groupe **Niveaux** (tout en haut) :

| Ligne | Ce qu'elle fait |
|---|---|
| Niveau affiché | Choisit le niveau courant (ou « Tous les niveaux »). Le plan ne montre que lui. |
| Autres niveaux | Estompés, masqués ou affichés comme le courant. |
| *(liste)* | Chaque niveau avec son sol et sa hauteur, et un bouton Supprimer. |
| Nouveau niveau | Nom, sol (mm), hauteur (mm), puis Ajouter. Sol vide : au-dessus du niveau le plus haut. Hauteur vide : 2800 mm. |

- **Les objets que tu dessines ensuite** sont mis sur le niveau courant.
- **Un mur** prend la hauteur d'étage du niveau courant (au lieu de celle de son style).
- **Une toiture** prend pour égouts la hauteur des murs qu'elle recouvre ; sans mur dessous, la hauteur d'étage du niveau courant ; sinon 3 m.
- **Supprimer un niveau** qui porte encore des objets est refusé. Par la ligne de commande, `leveldelete` avec `force` les laisse sans niveau.
- **Renommer** un niveau (`leveledit`, `rename`) emmène ses objets avec lui.
- **Fichier DXF et DWG** : la liste et le niveau de chaque objet sont enregistrés.
- **Export IFC** : un étage (IfcBuildingStorey) par niveau, à la hauteur de son sol, avec ses objets ; les objets sans niveau vont dans « Level 0 ».

## Commandes (moteur, MCP, ligne de commande)

| Commande | Paramètres |
|---|---|
| `leveladd` | `name`, `elevation`?, `height`? (mm) |
| `leveledit` | `name`, `rename`?, `elevation`?, `height`? |
| `leveldelete` | `name`, `force`? (destructive : le niveau disparaît) |
| `levelset` | `handles`, `level` (vide : aucun niveau) |
| `levelcurrent` | `name` (vide : tous les niveaux) |
| `levelview` | `others` : `dim`, `hide` ou `show` |
| `levellist` | rien ; rend les niveaux, le nombre d'objets de chacun, le niveau courant |

## Pour le programme (rendu 3D)

- `Drawing::levels()` et `Drawing::level_elevation_mm(&Entity)` (0 sans niveau).
- Le nom du niveau d'un objet se lit avec `cadcraft_doc::level_of(&Entity)`. Il est rangé dans un bloc de données étendues à part (application `CADCRAFT_LEVEL`), à côté des paramètres de l'objet : il suit l'objet quand on le copie ou qu'on le modifie, pour tous les types d'objets, sans toucher à leurs paramètres.
- Le niveau affiché et l'option des autres niveaux sont dans `Drawing::level_view` (non enregistrés dans le fichier).
