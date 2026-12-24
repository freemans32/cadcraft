# Acoustique des réseaux de ventilation

But : dire le bruit de la centrale **dans chaque pièce**, à travers les gaines comme elles sont dessinées. Estimation d'étude : elle ne remplace ni la fiche du fabricant ni une mesure.

## Fait (commande DUCTNOISE, onglet « Bruit » des Vérifications)

1. **Ventilateur** : spectre du fabricant s'il est donné, sinon 40 + 10 log Q + 20 log p (Q en m³/s, p en Pa : perte des gaines plus perte interne de la centrale) et une répartition par bande selon le type de roue.
2. **Pertes** le long du réseau : gaine droite nue, coude à 90°, partage du bruit aux dérivations (comme le débit), réflexion à la bouche (63 Hz seulement, car un diffuseur l'annule presque au-dessus), silencieux si son atténuation est donnée.
3. **Pièce** : son direct du terminal le plus fort (dans un demi-espace) et son renvoyé par les parois, A = 0,16 V / T. Résultat en dB(A) et en NR.
4. **Vitesse** : le bruit d'air du dernier tronçon (10 + 50 log v + 10 log S) est comparé au bruit qui arrive ; s'il est plus fort, « trop rapide » est écrit.

## Ce qui n'est pas compté

- Le bruit propre des diffuseurs, des registres et des boîtes à débit variable : le lire sur leur fiche.
- Le bruit qui traverse la paroi des gaines, le bruit de la centrale dans son local, l'interphonie d'une pièce à l'autre.
- Les gaines isolées à l'intérieur et les gaines souples : comptées comme des gaines nues, donc le résultat est plus fort qu'en réalité.
- Les réseaux qui partent d'une colonne : leur centrale est sur un autre plan, il faut donner son spectre.

## Reste à faire

- Atténuation propre à chaque silencieux et spectre propre à chaque terminal, gardés dans l'objet et dans les modèles.
- Gaines isolées et souples, bruit au travers des parois, interphonie.
- Colonne « bruit » dans le rapport et étiquette sur le plan.

## D'où viennent les valeurs (toutes « à vérifier » contre le texte d'origine)

- Ventilateur, bruit d'air dans les gaines, courbes NR : pages publiques d'Engineering ToolBox (Fan Noise, Noise generated in Air Ducts, NR).
- Gaines nues, coudes, dérivations, réflexion : cours public présenté à l'AMCA en 2018 (tableaux de la profession américaine, en dB par pied).
- Pondération A : valeurs usuelles par bande d'octave.
- Limites réglementaires : aucune n'est fixée par le logiciel. L'utilisateur donne la sienne.
