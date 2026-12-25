# Acoustique des réseaux de ventilation

But : dire le bruit de la centrale **dans chaque pièce**, à travers les gaines comme elles sont dessinées. Estimation d'étude : elle ne remplace ni la fiche du fabricant ni une mesure.

## Fait (commande DUCTNOISE, onglet « Bruit » des Vérifications)

1. **Ventilateur** : spectre du fabricant s'il est donné, sinon 40 + 10 log Q + 20 log p (Q en m³/s, p en Pa : perte des gaines plus perte interne de la centrale) et une répartition par bande selon le type de roue.
2. **Pertes** le long du réseau : gaine droite (nue, isolée autour, ou isolée à l'intérieur : voir plus bas), coude à 90°, partage du bruit aux dérivations (comme le débit), réflexion à la bouche (63 Hz seulement, car un diffuseur l'annule presque au-dessus), silencieux avec son atténuation propre (Propriétés, huit nombres de la fiche), sinon celle tapée dans l'onglet ; sans l'une ni l'autre il est annoncé comme non compté.
3. **Pièce** : son direct du terminal le plus fort (dans un demi-espace) et son renvoyé par les parois, A = 0,16 V / T. Résultat en dB(A) et en NR.
4. **Bruit propre des bouches, des registres et des boîtes** : tapé dans Propriétés d'après la fiche du fabricant (puissance sonore, huit nombres de 63 à 8000 Hz, au débit de l'objet). Il reste dans l'objet ; pour une bouche, son modèle le garde pour les suivantes. Celui d'un registre part avec l'air vers les bouches qui le suivent, pris au bout de sa gaine. Tant qu'il manque, l'onglet le dit : « Bruit des bouches non compté ».
5. **Vitesse** : le bruit d'air du dernier tronçon (10 + 50 log v + 10 log S) est comparé au bruit qui arrive ; s'il est plus fort, « trop rapide » est écrit.

## Ce qui n'est pas compté

- Le bruit propre d'un objet dont la fiche n'a pas été tapée, et celui d'une fiche qui ne donne qu'un seul nombre en dB(A) : les huit bandes sont nécessaires.
- Le changement de ce bruit quand le débit change : le taper à nouveau.
- Le bruit qui traverse la paroi des gaines, le bruit de la centrale dans son local, l'interphonie d'une pièce à l'autre.
- Les gaines souples, les gaines rondes isolées à l'intérieur, un isolant intérieur de moins de 25 mm et une gaine isolée plus grande que 1,22 × 3,66 m : comptés comme de l'acier nu, faute de valeur publique lue. L'onglet dit combien ; le vrai bruit est plus faible.
- Les réseaux qui partent d'une colonne : leur centrale est sur un autre plan, il faut donner son spectre.

## Reste à faire

- Gaines souples et gaines rondes isolées (il faut une source publique à lire), bruit au travers des parois, interphonie.
- Colonne « bruit » dans le rapport et étiquette sur le plan.

## D'où viennent les valeurs (toutes « à vérifier » contre le texte d'origine)

- Ventilateur, bruit d'air dans les gaines, courbes NR : pages publiques d'Engineering ToolBox (Fan Noise, Noise generated in Air Ducts, NR).
- Gaines nues, coudes, dérivations, réflexion : cours public présenté à l'AMCA en 2018 (tableaux de la profession américaine, en dB par pied).
- Gaines rectangulaires isolées : guide public UFC 3-450-01 (8 décembre 2022), tableaux C-33 et C-34, lus dans le texte. Isolant intérieur de 25 mm : ajouté à la perte de l'acier ; un isolant plus épais compte comme 25 mm ; à partir de 1000 Hz, seulement sur 3 m entre deux coudes ; rien n'est donné à 8000 Hz. Isolant autour : la perte de l'acier est doublée. Trois lignes du tableau (4 × 8, 8 × 16 et 12 × 18 pouces) ont une valeur qui ne suit pas ses voisines : elles sont laissées de côté. **Ce même guide interdit l'isolant intérieur** dans les bâtiments qu'il régit, sauf dérogation.
- Pondération A : valeurs usuelles par bande d'octave.
- Limites réglementaires : aucune n'est fixée par le logiciel. L'utilisateur donne la sienne.
