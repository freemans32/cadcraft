# Importer un catalogue d'appareils (M1)

## Ce que c'est

L'utilisateur a un tableau de son fournisseur (CSV ou Excel `.xlsx`). Il l'importe : chaque ligne devient un **modèle du dessin**, choisi ensuite comme
ceux de la bibliothèque (outil Équipement, Propriétés → Modèle, bilan thermique). Rien n'est livré avec le logiciel : ni marque, ni référence, ni valeur.

## Comment le fichier est lu

- **Titre des colonnes** : la ligne qui a le plus de titres connus, parmi les 30 premières. Les titres sont reconnus en français et en anglais, sans
  tenir compte des accents ni des majuscules. L'utilisateur peut corriger chaque colonne avant d'importer.
- **Unités** : lues dans le titre (« Longueur (cm) », « Débit (l/s) », « Puissance (W) »). Sans unité : mm, kW, kg, m³/h.
- **Dimensions** : *longueur* est la façade, *largeur* la profondeur. Quand le tableau dit *largeur* et *profondeur*, la largeur est la façade.
- **Type** : la colonne « Type » si elle dit un type connu ; sinon celui choisi dans la fenêtre pour tout le fichier.
- **Une ligne douteuse n'est jamais corrigée** : elle est refusée, avec son numéro et la raison (pas de nom, taille manquante, nombre illisible, type
  inconnu, nom en double).

## Ce qui est gardé

Nom, type, marque et référence, puissances froide, chaude et électrique, débit d'air, niveau sonore, trois dimensions, poids, ventilateurs, raccords.
Le débit et le niveau sonore restent aussi dans l'appareil posé. Le niveau sonore est un seul nombre, tel qu'écrit sur la fiche : il n'entre pas dans
le calcul de bruit, qui demande huit bandes.

## Limites (le fichier n'est pas sûr)

16 Mo, 64 Mo une fois décompressé, 20 000 lignes, 256 colonnes, 500 caractères par case ; 512 modèles par dessin (la limite qui existait déjà : un
dessin qui en a plus serait refusé par une version plus ancienne). Au-delà, rien n'est importé et la fenêtre le dit.

## Ce que la 3D lit

Les mêmes champs que pour tout appareil : `EquipmentParams` (longueur, largeur, hauteur, type). Un modèle importé n'a pas de forme à lui.

## Pas fait

- Les bouches, vannes, pompes et appareils électriques : ils ont leurs propres modèles.
- Une seule colonne « HxLxP » : l'ordre change d'un fournisseur à l'autre, il faut la couper en trois.
- Les raccords placés (position et diamètre de chaque raccord sur l'appareil).
