# Valeurs de normes à contrôler sur les textes

> Fichier du fork (branche `perso`). Pour chaque norme payante, ce que le logiciel utilise et où le chercher. **Les articles sont supposés** : ils n'ont pas été lus. Remplir la dernière colonne suffit : inutile de fournir le texte ni d'en recopier un tableau.
>
> Rien n'est changé dans le code tant que le texte n'a pas été lu.

## NF C 15-100 (partie 1, août 2024 ; 2e tirage d'octobre 2026)

La norme de 2002 et ses amendements sont remplacés par une série de textes. La partie 1 reprend les anciens titres 1 à 6 (présentation de la révision par la profession ; la numérotation des articles n'a pas été vérifiée).

| Valeur utilisée | Fichier | Article supposé | Lu dans le texte |
|---|---|---|---|
| Section minimale des circuits de puissance et d'éclairage : 1,5 mm² en cuivre | `elec_circuits.rs` | 524 | |
| Courant admissible, 16 mm² cuivre, 3 conducteurs chargés : B PVC 68 A, C PVC 76 A, E PVC 80 A, B PR 85 A, C PR 94 A, E PR 100 A | `hvac/electrical.rs` (`IZ_COPPER`) | 523, tableau 52H | |
| Courant admissible, 120 mm² aluminium : B PVC 186 A, F PR 337 A | `hvac/electrical.rs` (`IZ_ALUMINIUM`) | 523, tableau 52H | |
| Température ambiante (K3) : à 40 °C, 0,87 en PVC et 0,91 en PR ; à 50 °C, 0,71 et 0,82 | `hvac/electrical.rs` (`k3`) | 523, tableau 52K | |
| Groupement (K2), 4 circuits : encastrés 0,65 ; murs 0,75 ; plafond 0,72 ; tablette perforée 0,77 ; échelle 0,80 | `hvac/electrical.rs` (`k2`) | 523, tableau 52N | |
| Neutre chargé : 0,84 | `hvac/electrical.rs` | 523 et 524 | |
| Chute de tension : 3 % éclairage et 5 % autres usages ; 6 % et 8 % avec un poste privé | `hvac/electrical.rs` | 525 | |
| Résistivité en service : cuivre 22,5 et aluminium 36 Ω·mm²/km ; réactance 0,08 Ω/km | `hvac/electrical.rs` | annexe de l'article 525 | |

## Guide UTE C 15-105 (juillet 2003 : demander s'il reste applicable avec la série de 2024)

| Valeur utilisée | Fichier | Article supposé | Lu dans le texte |
|---|---|---|---|
| Résistivité au plus petit court-circuit derrière un disjoncteur : 23 cuivre, 37 aluminium | `hvac/electrical.rs` | tableau GA et C.2.3.10 | |
| Facteur de tension : 1,05 au plus grand court-circuit, 0,95 au plus petit | `hvac/electrical.rs` | C.2 | |
| Longueur protégée : 0,8 U0 S / (2 ρ Im) | `hvac/electrical.rs` | méthode conventionnelle | |

## NF EN 12831-1 (juillet 2017) et NF P 52-612/CN (décembre 2010)

| Valeur utilisée | Fichier | Article supposé | Lu dans le texte |
|---|---|---|---|
| Température intérieure par défaut : 19 °C (réglable) | `space.rs` | complément national, températures intérieures | |
| Relance : 0 W/m² par défaut (à saisir) | `heat_load.rs` | annexe sur la relance | |
| Chaleur de l'air : 0,34 Wh/(m³·K) | `heat_load.rs` | renouvellement d'air | |
| Température extérieure : saisie par l'utilisateur ; −7 °C supposés sinon, et c'est dit | `heat_load.rs` | complément national, températures de base | |

## NF DTU 60.11 (août 2013) et NF EN 12056-2

| Valeur utilisée | Fichier | Article supposé | Lu dans le texte |
|---|---|---|---|
| Simultanéité : 0,8 / √(n − 1), au-delà de 5 appareils | `hvac/plumbing.rs` | P1-1 | |
| Vitesse : 1,5 m/s dans les logements, 2 m/s en sous-sol | `hvac/plumbing.rs` | P1-1 | |
| Évacuations : K = 0,5 habitation ; 0,7 collectif ; 1,0 public ; 1,2 laboratoire | `hvac/plumbing.rs` | EN 12056-2, tableau 3 | |
| Branchements : 0,4 l/s en 25 mm, 0,5 en 33, 1,0 en 43, 1,5 en 56 | `hvac/plumbing.rs` | P2, tableau 5 | |
| Chutes : 0,5 l/s en 56 mm, 1,5 en 68, 2,7 en 83, 4,0 en 93, 5,8 en 117, 9,5 en 150 | `hvac/plumbing.rs` | P2, tableau 7 | |
| Longueur d'un branchement : 10 m au plus | `hvac/plumbing.rs` | P2 | |

## NF EN 378-1+A1 (octobre 2020 ; projet de révision en 2025)

| Valeur utilisée | Fichier | Article supposé | Lu dans le texte |
|---|---|---|---|
| Limite pratique du R410A : 0,44 kg/m³ du plus petit local | `refrigerant_charge.rs` | annexe C | |
| R32 et les autres fluides : non contrôlés, et c'est dit | `refrigerant_charge.rs` | annexe C | |

## NF DTU 65.14 (juillet 2023), NF EN 1264-2 et 1264-3

| Valeur utilisée | Fichier | Article supposé | Lu dans le texte |
|---|---|---|---|
| Sol à 29 °C au plus (9 K au-dessus d'une pièce à 20 °C) | `hvac/underfloor.rs`, `heat_load.rs` | 1264-2 et 65.14 | |
| Tube à 50 mm au moins des parois, 200 mm d'une cheminée | `floor_path.rs`, `floor_layout.rs` | 65.14 | |
| Pas de 100 à 350 mm ; boucle de 120 m au plus (réglable) | `floor_layout.rs` | 65.14, 1264-4 | |

## UTE C 15-712-1 (juillet 2013 ; révision attendue)

| Valeur utilisée | Fichier | Article supposé | Lu dans le texte |
|---|---|---|---|
| Température la plus basse : −10 °C (réglable) | `pv_check.rs` | tension maximale à vide | |
| Cellules à 70 °C au plus chaud (réglable) | `pv_check.rs` | courant et tension de service | |
| Chute de tension d'une chaîne : 1 % (réglable) | `pv_check.rs` | chutes de tension | |
