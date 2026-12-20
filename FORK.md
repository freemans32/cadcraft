# Fork freemans32/cadcraft — consignes pour les IA

Ce fichier s'adresse à toute IA ou tout agent qui travaille sur ce fork : Claude, Codex, Copilot, Cursor, Gemini, Aider, etc. Il **complète** `AGENTS.md`, qui reste la référence pour le code. En cas de désaccord, la règle la plus stricte s'applique.

Il n'existe que sur les branches personnelles (`perso`, `murs-local`). Il ne doit **jamais** figurer dans une branche destinée à une PR vers `storytold/cadcraft`.

## Qui travaille ici

- Propriétaire : `@freemans32`, technicien et référent technique CVC (climatisation, froid, ventilation).
- Il débute en programmation et veut apprendre. Explique les choix simplement, en français. Montre les commandes qu'il pourra relancer lui-même.
- Pour éditer un fichier, propose `micro` (ou `sudo micro`), pas `nano` ni `vim`.

## Règle n° 1 : valider avant d'agir

Avant toute modification de code, de branche ou de script, présente ce que tu comptes faire et **attends son accord**. Ça vaut aussi pour les commits, les pushs, les PR et les issues. Lire, analyser et compiler pour vérifier ne demande pas d'accord.

## Règle n° 2 : tenir ce fichier à jour, sans le faire grossir

À chaque étape terminée (commit, push, décision de Guillaume, question posée, problème rencontré), mets à jour « Où nous en sommes » et pousse sur `perso` dans la foulée, sans attendre la fin de la session. Une conversation peut s'arrêter à tout moment : ce fichier doit toujours permettre de reprendre là où on en était. Cette mise à jour fait partie de la tâche et ne demande pas d'accord séparé.

**Réécris, n'ajoute pas** : « Où nous en sommes » ne garde que l'état actuel, en 40 lignes au plus. Une étape terminée part dans [`docs/fork/journal.md`](docs/fork/journal.md) (1 à 3 lignes, en haut du fichier) ; le détail d'un plan va dans le fichier du projet sous `docs/fork/`. `FORK.md` doit rester sous 20 Ko : il est lu au début de chaque session, par des modèles locaux à contexte limité comme par Claude.

## Règle n° 3 : économiser le quota

Guillaume a un forfait limité. Lis seulement les passages utiles (`grep`, `sed -n`), filtre les sorties de compilation et de tests (`| grep -E "FAILED|panicked|^error"`), lance seulement les tests du crate touché, puis la suite complète une fois avant de fusionner. Une étape par conversation. Si ça économise, exécute sur son PC (il l'autorise).

## Règle n° 4 : le français toujours disponible

Tout texte affiché ajouté sur `perso` (menu, commande, Propriétés, boîte de dialogue) reçoit sa traduction française dans `crates/ui-egui/src/i18n/fr.tsv` dans le même commit. Les tests `french_menus_and_commands_are_fully_translated` et `french_first_prompts_of_commands_are_translated` vérifient les menus, les commandes et leur première question ; les libellés de Propriétés et les autres messages se vérifient à la main (un message avec des valeurs va en entrée `echo`, avec du texte entre deux valeurs).

## Les branches

| Branche | Rôle | Règles |
|---|---|---|
| `main` | Miroir exact de `storytold/cadcraft` `main` | Jamais de commit. Avance seulement en fast-forward depuis `upstream`. |
| `feat/*` | Une fonctionnalité destinée à une PR upstream (ex. `feat/murs`) | Règles de `AGENTS.md` à la lettre. Ni `FORK.md`, ni fichier personnel, ni attribution d'agent. |
| `perso` | Version personnelle : upstream + PR upstream non fusionnées + fonctions perso (murs, gaines CVC, BIM…) | Reconstruite par assemblage. Liste des PR intégrées et écartées dans `perso/pr-integrees.tsv`. **C'est ici que vit ce fichier** : une IA qui reprend le travail lit `FORK.md` sur `perso`. |
| `murs-local` | Ancienne branche de test des murs | Remplacée par `perso`. |

Remotes : `origin` = ce fork, `upstream` = `storytold/cadcraft`. Ne pousse jamais vers `upstream`.

## Mises à jour sans perte

- **Deux dossiers, deux rôles** (14 novembre) : `/mnt/Jeux/artcraft/cadcraft-perso` est le dossier d'installation de `cadcraft-maj`, qui le remet de force en HEAD détaché sur `origin/perso` (`checkout --force --detach`) : tout ce qui n'y est pas poussé peut être perdu. **Le travail (modifications, commits) se fait dans `/mnt/Jeux/artcraft/cadcraft-perso-dev`**, worktree rattaché à la branche `perso`, que le script ne touche pas. Pousser après chaque commit.

- Les modifications personnelles vivent dans des commits sur le fork, jamais dans le dossier d'installation.
- La mise à jour se fait par le script `cadcraft-maj` sur son PC. Il récupère `origin/perso` dans un worktree séparé, compile et installe « CADCraft Perso » à côté de la version officielle du launcher ArtCraft. Le launcher n'est jamais modifié.
- Pour réassembler `perso` : partir de `upstream/main`, fusionner les PR de `perso/pr-integrees.tsv` dans l'ordre, puis les branches `feat/*` du fork, puis ce fichier. Une PR qui casse la compilation ou les tests est retirée et notée avec la raison.
- Ne réécris l'historique de `perso` (force-push) qu'après accord.

## Compiler et tester

- `cargo xtask ci` avant chaque commit sur une branche `feat/*`.
- Polices : `CRAFT_FONTS_DIR` pointe vers un clone de `storytold/craft-fonts`. Le code doit marcher sans.
- Le disque est souvent presque plein : `CARGO_INCREMENTAL=0`, et nettoie `target/` après usage.
- Lance les tests en mode debug. En release, `dwg_exhausted_handles_are_preserved_or_refused` échoue à cause d'un bug upstream connu.

## Projets en cours

- **Murs paramétriques** (`feat/murs`) : styles multicouches (béton 200, brique + laine + BA13, ossature bois, cloisons), commandes `walladd` et `wallstyleedit`. Prévu ensuite : onglet Architecture et dialogue des styles (PR 2), raccords L/T/X (PR 3), ouvertures (portes, fenêtres, baies).
- **Gaines de ventilation** (perso uniquement) : réseaux circulaires et rectangulaires, débits par pièce, dimensionnement automatique, métré par pièce. Moteur générique, réutilisable pour les liaisons frigorifiques, les condensats, l'eau glacée et les chemins de câbles.
- **BIM** (perso uniquement) : export IFC (ISO 16739, spécification publique buildingSMART) des murs, ouvertures, pièces et gaines.


## Où nous en sommes (reprise de session)

*Dernière mise à jour : 18 décembre 2026 (base : officiel a3b897daa du 18 décembre). L'historique et les plans détaillés sont dans `docs/fork/`.*

### Derniers travaux (détail dans le journal)

- Fenêtre unique « Métré » à onglets par métier (architecture, structure, CVC, électricité, régulation) ; nouvel onglet Architecture : murs par style et couche, portes/fenêtres avec repères, locaux, mobilier (20 décembre) ; cotes superposées des ouvertures en cm (largeur sur hauteur) + repères (Cotation > Cotes des ouvertures) ; commande « Vérifier le plan » (ouvertures superposées ou trop hautes, pièces sans nom) ; phases existant / à démolir / neuf par calques (Modification > Phase) ; « Vérifier les pièces » (surface, fenêtres, minimums donnés par l'utilisateur) ; « Vérifier les conflits » (gaines contre poutres et poteaux) ; les trois vérifications dans une fenêtre « Vérifications » (Afficher = sélection + zoom) ; « Pression par pièce » (perte jusqu'à la bouche la plus défavorisée, marge pour le registre) ; à essayer
- Conversion d'un plan existant étendue à tout le plan (murs, ouvertures, toit, dalles, poteaux, mobilier, sanitaires…) dans la fenêtre existante, avec détection par le nom et avertissements (20 décembre) ; à essayer sur de vrais plans par Guillaume
- Mise à jour sur l'officiel (18 décembre, 176 changements) ; le DWG du web reste par `vendor/craft-dwg` (craft-libs 8585614)
- Gaines : manchons ronds tous les 3 m de gaine cumulée (la chute au coude continue ; PAS pour les rectangulaires), brides rectangulaires hors métré (serties par le fournisseur), un seul « Té » ou « Piquage » par raccord, un dessin avec des gaines s'ouvre sans être « modifié »
- Locaux : noms usuels d'un logement reconnus (dressing, vestibule, « Ch. 2 »…), balcon/terrasse/cave non chauffés ; détection des murs par la forme essayée sur le plan GTB, non gardée
- Références des normes citées par le code : `docs/fork/references-normes.md`
- Convertir un plan existant (`DUCTCONVERT`, 9 décembre) : onglets Calques, Tronçons (un par un) et Blocs ; réduction après le té ; coudes ronds en gores ; **guide intégré avec images** (Aide > Guide de la conversion, ou bouton Guide) ; **à essayer en entier par Guillaume** (PC et web)
- Mise à jour sur l'officiel (6 décembre) : `perso` = officiel 787864e05 + fork ; web DWG par `vendor/craft-dwg` ; officiel gardé pour #3139, #2785, #1277 ; clic sur un récent de la page de démarrage corrigé sur le web
- Poignées, aperçu et Tab : poutres, poteaux, goulottes, murs-rideaux, escalier ; poignées de sommets des objets à contour (4 décembre, plan terminé)
- Portes/fenêtres : déplacement visible et gardé dans un mur, Tab = sens d'ouverture, fenêtres à battants réglables (4 décembre)
- Dalles : texte libre sur l'étiquette, nom/épaisseur/niveau masquables (4 décembre)
- Locaux : tertiaire ou habitation (débits arrêté 1982), débit masquable, surface modifiable (4 décembre) ; contrôle par logement (art. 4), hygroréglable, hotte
- Ligne de commande en français : questions, erreurs et messages (4 décembre)
- Couleur des objets : tout objet tracé prend la couleur donnée dans les Propriétés, poutres comprises (4 décembre)
- Capot de la CTA : sur l'air neuf ou sur le rejet, jamais les deux (3 décembre)
- Goulottes clim et électriques : `TRUNKINGADD` / `TRUNKINGEDIT`, raccords, manchons, métré (1er décembre)
- Version web : enregistrer comme sur PC, avec Chrome, Edge, Chromium ou Brave (28 novembre)
- Sortie couverte, modèles de capot et capots sur la CTA (28 novembre)
- Sous-réseaux des gaines, câbles et tuyauteries ; longueur en plus (28 novembre)
- Étiquettes déplaçables et masquables pour les objets CVC (28 novembre)

### En cours

- À confirmer avec Guillaume en début de session, puis à noter ici.

### Ensuite (chaque étape à présenter et faire valider avant de coder)

**Contrôle du code, 14 novembre (demandé par Guillaume).** Déjà fait, à ne plus compter : gaines rectangulaires, CTA verticale (`StackedDoubleFlow`), colonne comme origine du réseau d'un étage (débit de l'étage plus débit des autres étages **saisi à la main**), section de colonne choisie pour tenir dans la trémie, CTA avec hauteur / modèle / poids, marche au milieu d'un tronçon (`DuctStep`), métré par niveau (un dessin par niveau), retours de menuiserie (`returning`).
**Décidé : on ne fera pas** les groupes d'eau glacée au-delà de 570 kW ni les VRV au-dessus de 20 CV.
**Ordre décidé par Guillaume (vérifié le 18 décembre : fait pour l'essentiel) :**
1. Murs : recalcul automatique après déplacement (passe après chaque commande), murs en arc (`bulges`), extrémité libre (`startFree` / `endFree`) : **fait**.
2. Ouvertures : cote depuis la face du mur, cotes provisoires à la pose, élévations (`WALLELEVATION`), reconnaissance des blocs (`OPENINGCONVERT`) : **fait**. Sens d'ouverture lu sur le bloc et élévation qui suit le plan : **fait**. Cotes provisoires d'une ouverture déjà posée : **fait** (saisie dynamique à la poignée). Reste : reconnaissance dans les présentations et les xrefs.
3. Autres réseaux : tuyauteries et liaisons frigorifiques (`PIPEADD`, `PIPENETWORK`, `PIPESIZE`, `REFRIGERANTCHARGE`) : **fait** ; reste le dimensionnement de la plomberie (collecteurs, chutes, simultanéité EF / ECS) et son métré.
Reste aussi, sans ordre : une seule cote imposée avec l'autre calculée ; croisement avec une gaine souple ; métré (prix, cumul de niveaux) ; altitude d'un raccord de CTA ou d'une bouche ; perte de charge d'une gaine inclinée ; modèle d'équipement propre au dessin.

Plans détaillés, par projet :

1. **Murs (PR 2 et 3) et ouvertures** : [`docs/fork/murs-ouvertures.md`](docs/fork/murs-ouvertures.md)
2. **Gaines CVC et autres réseaux** : [`docs/fork/cvc-reseaux.md`](docs/fork/cvc-reseaux.md)
3. **Onglet Électricité et normes** : [`docs/fork/electricite-normes.md`](docs/fork/electricite-normes.md)
4. **Export IFC** (BIM).
5. Publier en amont, plus tard : une issue de cadrage chez `storytold/cadcraft`, puis les PR des murs une par une.

## Rappels qui valent partout

- Clean room : aucun code, aucun asset, aucun texte d'Autodesk, ni de code GPL/LGPL/AGPL (LibreDWG, LibreCAD, QCAD, FreeCAD…).
- Aucun secret, aucune adresse e-mail et aucune donnée personnelle dans le dépôt, les commits ou les logs.
- Crédit : par nom d'utilisateur GitHub uniquement, pas d'entrée dans `contributors/people.toml`.

## Où trouver le reste

- [`docs/fork/journal.md`](docs/fork/journal.md) : tout ce qui a été fait, avec les noms de fonctions, fichiers et tests. À lire seulement pour retrouver comment une chose a été faite.
- `docs/fork/*.md` : un fichier de plan par projet, à lire seulement quand la tâche le concerne.
- `git log` : l'historique exact des modifications.
