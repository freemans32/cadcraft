# Nomenclatures configurables (A1)

Une nomenclature est un **vrai tableau du dessin** (`TABLE`) qui garde sa définition : quels objets, quelles colonnes, quels filtres. Il se recalcule après chaque commande.

## Ce que l'on choisit

- **Objets** : locaux, murs, portes, fenêtres, dalles, équipements, bouches, gaines, tuyaux, appareils électriques, sanitaires, mobilier.
- **Colonnes** : celles de l'objet (nom, taille, puissance, débit…), dans l'ordre voulu, plus le niveau, le local, la phase, le calque et le nombre. Le titre d'une colonne se change.
- **Filtres** : égal, différent, contient, au moins, au plus, vide, rempli. Tous doivent être vrais.
- **Tri** par une colonne ; « F2 » vient avant « F10 ».
- **Regrouper** : les lignes identiques n'en font qu'une, avec leur nombre ; longueurs, surfaces, débits et puissances s'additionnent.
- **Totaux** : une dernière ligne.

## Règles

- La définition est enregistrée dans les données étendues du tableau : elle suit le DWG et le DXF.
- Une mise à jour réécrit les lignes de données seulement. Titre, en-têtes, largeurs et mise en forme restent comme l'utilisateur les a faits. Une cellule de données changée à la main est réécrite à la modification suivante : c'est l'objet qu'il faut changer.
- Le tableau lit l'espace objet, même posé sur une présentation.
- Un nombre jamais donné reste vide, il n'est pas compté comme zéro.
- Au plus 1 900 lignes ; au-delà, le nombre d'objets laissés de côté est annoncé.

## Pour la 3D

`Drawing::schedule_rows(&ScheduleParams)` rend les lignes sans dessiner. Rien à dessiner en 3D.

## Pas fait

Formules entre colonnes, nomenclature sur plusieurs familles d'objets à la fois, sous-totaux par groupe, modification d'un objet depuis le tableau.
