# Notice : convertir un plan existant

> Fichier du fork (branche `perso`). Index : [`FORK.md`](../../FORK.md). Les images viennent du logiciel lui-même, sur un petit plan d'exemple inventé (une pièce de 8 m × 6 m, une cloison, une porte, deux fenêtres, un meuble).

**À quoi ça sert.** Vous avez un plan fait de simples traits (un DWG ou DXF reçu d'un architecte, d'un bureau d'études, ou dessiné par vous). Ces traits ne « savent » rien : un mur n'est que deux lignes. La conversion les transforme en vrais objets : murs avec leur épaisseur et leurs matériaux, portes, fenêtres, meubles, gaines… Les métrés, le bilan thermique et les vérifications peuvent alors les compter.

**Où la trouver.** Menu **Dessin > CVC > Convertir un plan existant**, ou le jeu d'outils **Plan existant**.

## 1. La version rapide (3 clics)

| Avant : des traits | Après : de vrais objets |
|---|---|
| ![Plan fait de traits](images/convertir-avant.png) | ![Plan converti](images/convertir-apres.png) |

1. Ouvrez la fenêtre. Chaque **calque** du plan est listé, avec ce que le logiciel a compris d'après son nom (`A-MURS` → Murs, `A-PORTE` → Portes, `A-FENETRE` → Fenêtres, `A-MOBILIER` → Mobilier…). Les noms en français ou en anglais sont reconnus.
2. **Cochez** les calques à convertir.
3. Cliquez sur **Convertir**.

![La fenêtre de conversion](images/convertir-fenetre.png)

C'est tout. Le calque d'origine est éteint une fois converti (les traits d'origine ne gênent plus), et **un seul Annuler** remet tout comme avant.

Un **⚠** devant « Détecté comme » veut dire « je n'en suis pas sûr » : passez la souris dessus pour savoir pourquoi. Corrigez alors avec la colonne **Convertir en**.

## 2. Ce que fait chaque type

- **Murs.** Deux lignes parallèles distantes de 5 à 70 cm deviennent un mur, centré entre elles. Le logiciel liste les **morceaux trouvés par épaisseur** (nombre, longueur) et propose le **style de la bibliothèque** dont l'épaisseur est la plus proche : une cloison placo vers 7 à 10 cm, un mur de brique, laine et placo vers 33 cm, du béton, etc. Un menu permet d'en choisir un autre par épaisseur, et le bouton **Afficher** sélectionne sur le dessin les lignes d'une épaisseur pour les repérer.
- **Portes et fenêtres.** Elles se posent **sur des murs** : convertissez donc les murs d'abord (ou en même temps). Une porte tracée en arc de cercle (le débattement), en rectangle (le battant) ou en bloc est reconnue ; le trou que le plan laisse dans le mur est comblé avant de poser l'ouverture.
- **Mobilier.** Un bloc ou un contour fermé (rectangle) devient le meuble du catalogue **le plus proche en taille** (modifiable ensuite dans *Modifier le mobilier*).
- **Dalles, toit, plafonds, poteaux, poutres, garde-corps, murs-rideaux, sanitaires, gaines et tuyaux** : même principe, selon le nom du calque ou du bloc.

## 3. Pour aller plus loin (usage professionnel)

- **Onglet Blocs** : donner un type à chaque bloc (porte, meuble, sanitaire, bouche de soufflage…), même si son nom ne dit rien.
- **Onglet Tronçons** : un tronçon de gaine à la fois (type, taille, air).
- **Conversion automatique** : coche tout ce qui est reconnu en une fois.
- **Murs épais dessinés en couches.** Un mur extérieur de 340 mm peut être dessiné avec une ligne à chaque face de chaque couche : 20 d'enduit, 200 de brique, 120 de laine. Le tableau liste les morceaux **tels que trouvés** (par exemple 220 et 120). Pour dire que **telle ligne + telle ligne = un seul mur** : cochez les deux lignes du tableau, puis **Additionner les morceaux cochés**. Les morceaux qui se touchent côte à côte deviennent un mur de 340 mm, affiché « 340 = 20 + 200 + 120 » ; le bouton « 120 + 220 ✕ » à côté sépare de nouveau les morceaux. Sous la ligne, une liste par couche permet de dire de quel matériau il s'agit (enduit extérieur, brique, parpaing, béton, pierre, terre crue, laine de verre, laine minérale, fibre de bois, polystyrène, BA13, BA18, enduit intérieur, bardage bois, lame d'air) ; le mur est alors fait de ces couches, avec leurs épaisseurs. Si vous préférez un style de la bibliothèque, choisissez-le dans la liste de droite : il remplace les couches. Dans toutes ces listes, **tapez quelques lettres** en haut pour réduire la liste (« brique », « laine »…). La case « Additionner automatiquement tous les morceaux dessinés côte à côte » le fait pour tout le plan d'un coup (décochée par défaut).
  L'ordre des couches suit le sens du dessin : si l'extérieur se retrouve du mauvais côté, la commande *Inverser* du mur (palette Propriétés) le remet.
- **Traits seuls en murs de (mm)** : un mur tracé avec **une seule ligne** n'a pas de face en face, donc pas d'épaisseur. Donnez ici l'épaisseur (par exemple 100) pour que ces lignes deviennent des murs ; 0 = les laisser.
- **Garder les originaux visibles** : ne pas éteindre les calques convertis.
- Les valeurs **réglementaires** (épaisseurs minimales, débits…) ne sont jamais imposées : ce sont toujours les vôtres.

## 4. Si quelque chose manque

| Constat | Cause probable | Que faire |
|---|---|---|
| Une porte ou une fenêtre n'est pas faite | Le plan n'a aucun mur à cet endroit, ou le mur y est plus court que l'ouverture | Convertir d'abord les murs ; ajouter le mur à la main ; la fenêtre dit « non converti » et son calque reste lisible |
| « Convertir » est grisé pour les portes | Aucun mur dans le dessin | Cocher aussi le calque des murs |
| Un mur manque | Un seul trait dessiné, ou deux traits trop écartés | Champ « Traits seuls en murs de » ; ou *Mur* à la main |
| Mauvais type | Le nom du calque ne dit rien | Colonne **Convertir en** |

## 5. Pour un usage non professionnel

Vous n'avez rien à régler : ouvrez la fenêtre, cochez ce qui est reconnu sans ⚠, **Convertir**, puis regardez le résultat. Si le résultat ne vous plaît pas, **Annuler** (Ctrl+Z) et recommencez en décochant le calque qui pose problème. Rien n'est jamais détruit : les traits d'origine restent dans le dessin sur un calque éteint.
