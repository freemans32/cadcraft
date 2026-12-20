# Notice : métré, phases et vérifications

> Fichier du fork (branche `perso`). Index : [`FORK.md`](../../FORK.md). Images prises dans le logiciel sur le plan d'exemple de la [notice de conversion](notice-convertir-un-plan.md) (une pièce, une cloison, une porte, deux fenêtres, une armoire).

## 1. Le métré (menu Dessin > Métré)

La fenêtre **Métré** compte ce qui est dessiné, **un onglet par métier** : Architecture, Structure, CVC et plomberie, Électricité, Régulation, Pression par pièce.

![Métré, onglet Architecture](images/metre-architecture.png)

- **Murs par style** : nombre, longueur, surface brute, surface des baies, **surface nette**, volume.
- **Couches des murs** : par matériau (béton, plaque de plâtre, ossature…), pour commander les fournitures.
- **Portes et fenêtres** : un repère (P1, F1…) par taille, la largeur, la hauteur, l'allège, le nombre.
- **Mobilier** : par modèle.
- **Exporter vers Excel** ou **en CSV** : un fichier prêt à envoyer. Le nom du fichier se règle dans la case « Fichier ».
- **Recompter** : refait le calcul après une modification du dessin.

> Le métré ne compte que les **vrais objets** (murs, portes…). Un plan fait de simples traits se convertit d'abord : voir la notice de conversion.

## 2. Compter par phase (rénovation)

Un chantier de rénovation a trois sortes d'objets : ce qui est **neuf**, ce qui est **existant** (conservé tel quel) et ce qui est **à démolir**. On le dit au logiciel par le menu **Modifier > Phase** : *Existant*, *À démolir*, *Nouveau*. L'objet passe sur un calque de même nom avec un suffixe (`-EXIST`, `-DEMOL`) et **change de couleur** : l'existant en gris, ce qui est à démolir en rouge.

![Plan avec une armoire à démolir en rouge](images/phase-demolir.png)

Dans la fenêtre **Métré**, la ligne **Phase** choisit ce qui est compté : *Tous*, *Nouveau*, *Existant*, *À démolir*. On sort ainsi **ce qu'on achète** (neuf) et **ce qu'on enlève** (à démolir) sans doublon.

![Métré de ce qui est à démolir : l'armoire](images/metre-a-demolir.png)

Le métré des gaines et des terminaux (onglet CVC) ne tient pas encore compte des phases.

## 3. Les vérifications (menu Dessin > Vérifier le plan)

La fenêtre **Vérifications** cherche les erreurs courantes avant que vous ne les découvriez sur le chantier. Chaque ligne a un bouton **Afficher** qui **sélectionne et zoome** sur les objets en cause.

### Onglet Plan

Deux ouvertures qui se superposent, une ouverture hors d'un mur, une porte plus haute que le mur, un mur sans longueur, un local sans nom, sans surface ou dont le nom est donné deux fois.

![Deux ouvertures se superposent](images/verifications-plan.png)

« Rien d'anormal trouvé » = tout va bien.

### Onglet Locaux

Liste les locaux avec leur **surface**, la surface de **fenêtres** et le rapport fenêtres / sol.

![Onglet Locaux](images/verifications-locaux.png)

Deux cases sont à **vous** : *Surfaces minimales* (`Chambre=9; Salon=15`, nom = m²) et *Rapport minimal fenêtres / sol*. **Le logiciel n'impose aucune valeur réglementaire** : sans valeur donnée, il liste seulement. Avec une valeur, la colonne **Problèmes** signale « trop petit » ou « éclairage insuffisant ».

### Onglet Conflits

Cherche les **gaines qui rencontrent une poutre ou un poteau** dans le plan, avec des hauteurs qui se chevauchent. Une marge (mm) se règle. Une gaine sans altitude connue est signalée « incertain » plutôt que passée sous silence.

## 4. Pression par pièce (onglet « Pression par pièce » du Métré)

Pour chaque pièce : le débit total de ses bouches et la **perte de charge jusqu'à la bouche la plus défavorisée**, avec la **marge** que devra absorber le registre de la pièce pour équilibrer le réseau. Une ligne par centrale donne la pression totale à fournir.

## 5. Pour un usage non professionnel

Ouvrez **Métré**, lisez le résumé en haut (« Murs : 32 m, 75 m² nets… »), exportez en Excel si on vous le demande. Ignorez les cases de valeurs réglementaires des *Vérifications* : elles servent aux professionnels.
