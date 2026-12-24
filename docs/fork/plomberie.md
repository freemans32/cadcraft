# Dimensionnement de la plomberie (E5)

`PIPESIZE` (onglet Plomberie > Outils > Dimensionner les tuyauteries) lit les réseaux dessinés et les appareils posés au bout.

## Fait

- **Eau froide et eau chaude** : débits de base des appareils, simultanéité 0,8 / √(n − 1), plus petit tube (multicouche ou cuivre) sous 1,5 m/s, perte de charge jusqu'à l'appareil le plus défavorisé.
- **Eaux usées et eaux vannes** : K √ΣDU, jamais moins que le plus gros appareil ; branchement (moins de 10 m) d'après le tableau des branchements, collecteur à demi plein à sa pente au-delà ; jamais plus petit que ce qui arrive dedans.
- **Chutes** (lignes d'une colonne de tuyauterie) : débit de l'étage et des autres étages, DN 100 au moins pour les eaux vannes. La chute continue jusqu'à l'air libre **dans le même diamètre** : c'est sa ventilation.
- Une branche peut arriver au milieu d'un collecteur, comme « Raccorder les appareils » la dessine.
- Un diamètre saisi n'est jamais changé ; s'il est trop petit, c'est dit, avec celui qu'il faut. Un tuyau sans appareil garde le sien.

## Reste

- Bouclage d'eau chaude : son débit dépend des pertes de chaleur (non calculé, c'est dit).
- Eaux pluviales : débit à saisir (l/h) ; pas encore de surface de toiture.
- Collecteur unitaire (eaux usées et vannes ensemble, 7/10 plein) et ventilation secondaire.
- Petits groupes (5 appareils ou moins) : la norme a une autre méthode ; la même formule est appliquée et c'est dit.
- Robinets de chasse directe (WC), qui se comptent à part.
