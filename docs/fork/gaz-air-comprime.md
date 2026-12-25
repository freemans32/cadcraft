# Gaz naturel, propane et air comprimé (M7)

## Ce que c'est

Trois fluides de plus pour les tuyaux : `naturalGas` (GN), `propane` (GP) et `compressedAir` (AC), avec leurs calques `P-GAS-GN`, `P-GAS-GP`, `P-GAS-AC`. Ils se dessinent
comme les autres tuyaux (onglet Plomberie), en acier ou en cuivre. Le premier tuyau « part de la source » (compteur, dernier détendeur, compresseur) ; chaque bout libre
porte le **débit calorifique** de l'appareil en kW (celui de la plaque, sur PCI), ou l'air libre consommé en m³/h.

## Le calcul

`PIPESIZE` additionne les charges vers la source, puis cherche les plus petits diamètres pour que la perte **jusqu'au dernier bout** (tuyaux, coudes, tés, vannes) reste sous la
limite. La limite est d'abord répartie sur le plus long chemin, puis resserrée si les raccords la font dépasser. Quand ce n'est pas tenable (diamètre imposé trop petit), un
avertissement donne la perte et la limite. La perte vient de Darcy-Weisbach et Colebrook, comme pour l'air et l'eau, avec le gaz tel qu'il est dans le tuyau (15 °C).

| Valeur de départ | D'où elle vient |
|---|---|
| Perte admise pour le gaz : 1 mbar | **à confirmer** : usage courant, NF DTU 61.1 P7 (règles de calcul) non lue. Réglable |
| PCI du gaz naturel : 9,5 kWh/m³(n) | le bas de la plage du type H (9,5 à 11,3) selon [Choisir.com](https://www.choisir.com/energie/articles/127354/quel-est-le-pouvoir-calorifique-inferieur-pci-du-gaz-naturel) : c'est le cas qui demande le plus de gaz. Réglable |
| Masse volumique du gaz naturel | tirée du PCI et de 49,6 GJ/t, valeur donnée par [ENGIE](https://particuliers.engie.fr/gaz-naturel/conseils-gaz-naturel/conseils-tarifs-gaz-naturel/pci-gaz-naturel.html) |
| PCI du propane : 23,7 kWh/m³(n) | même page de Choisir.com ; masse volumique par la masse molaire |
| Viscosités du gaz naturel et du propane | valeurs physiques usuelles, **à confirmer** ; elles changent peu le résultat |
| Air comprimé : 6 m/s | la limite de 20 pieds par seconde donnée pour les collecteurs par une [formation du laboratoire d'Oak Ridge](https://bptraining.ornl.gov/wp-content/uploads/2021/09/Compressed-Air-Virtual-Session-5-Distrubution-System.pdf) ; se change par `maxVelocity` |
| Air comprimé : 7 bar et 100 mbar de perte | usage courant, **à confirmer**. Réglables |

## Le contrôle

Deux tests comparent la perte par mètre à des formules publiées : celle de Renouard pour le gaz à basse pression, avec la constante donnée par le
[ministère uruguayen de l'énergie](https://www.gub.uy/ministerio-industria-energia-mineria/sites/ministerio-industria-energia-mineria/files/documentos/publicaciones/F%C3%B3rmulas%20para%20el%20c%C3%A1lculo%20de%20di%C3%A1metros%20interiores%20de%20ca%C3%B1er%C3%ADas_0.pdf)
(écart de moins de 30 %), et celle de l'air comprimé en `450 q^1,85 / (d^5 p)` (écart de moins de 40 %). Ces sources ont été lues par le moteur de recherche, pas page à page.

**C'est une aide au calcul.** Une installation de gaz se fait contrôler et certifier par un professionnel qualifié ; le logiciel ne vérifie ni les matériaux admis, ni la ventilation du
local, ni les vannes de coupure, ni le passage des tuyaux.

## Ce que la 3D lit

`PipeParams::service`, `outer_diameter_mm()`, `layer()` : rien de nouveau à dessiner, trois couleurs de plus (jaune, jaune foncé, bleu clair ; en NF X 08-100, jaune orangé et bleu clair).

## Pas fait

- Les gaz médicaux : un réseau à part (prises, vannes de zone, double source), sans norme lue.
- Une ligne de gaz dans une colonne de tuyaux n'est pas dimensionnée : sa perte dépend des autres étages.
- L'effet de la hauteur sur la pression du gaz, et la simultanéité entre plusieurs logements : toutes les charges s'additionnent.
- Un branchement se pose au bout d'un tuyau, comme pour l'eau de chauffage.
