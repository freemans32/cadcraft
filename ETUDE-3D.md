# ETUDE-3D : la 3D pour CADCraft (phase 0, aucune modification de code)

Date : 21 décembre 2026. Sources lues : `FORK.md`, `AGENTS.md`, `ROADMAP.md`, `docs/gaps.md`, `Cargo.toml` de CADCraft (`origin/perso` = `c3f1564df`) ; SolidCraft cloné en lecture seule dans `/mnt/Jeux/artcraft/solidcraft-ref` (commit `df6070830`, 21 déc. 2026). Pas de `CONTRIBUTING.md` chez CADCraft (il existe chez SolidCraft). `docs/mcp.md` de CADCraft n'a pas été relu en détail.

**Légende** : [V] vérifié dans le code ou la doc ; [E] estimation ou déduction, à confirmer par le test de faisabilité (§7).

## 0. Inventaire : ce qui existe déjà dans CADCraft (à ne pas recoder)

Relevé en lecture seule sur `origin/perso` (`c3f1564df`). Source de la liste des manques : `docs/parity-checklist.md` (**143 lignes de menu marquées `engine-gap`**, dont tout `View > 3D Views / Visual Styles / Render / Camera`, `Draw > 3D Modeling`, `Modify > Solid Editing`, `Tools > New UCS`) et `docs/gaps.md` F24 (« No 3D », 300 à 450 h, jalon M11 à ≈ 2 %).

**Déjà là, à réutiliser tel quel**
| Domaine | Ce qui existe [V] | Conséquence pour la 3D |
|---|---|---|
| Géométrie | `Vec3` en f64 dans `cadcraft-geom` ; `Polyline3d`, `Face3d` (4 coins, arêtes cachées), `PolyfaceMesh` (sommets + faces) dans `doc/src/entity/curves.rs` ; `thickness` et `extrusion` (normale) sur **toutes** les entités (`entity/common.rs`) ; `elevation` sur polylignes et hachures | Pas de nouveau type pour le maillage de repli : `PolyfaceMesh` existe |
| Commandes | `3dpoly` (+ interactif), `thickness`, `flatten`, variable `ELEVATION`, `region` / `union` / `subtract` / `intersect` (**2D**, régions sans ACIS), `massprop` (**régions seulement**), `measuregeom`, `ucs` (dans le plan de dessin), `dview` (**torsion seulement**), `vports`, `mview`, `vpclip`, `vplayer`, `hideobjects` | Les commandes 3D reprennent ces ids ; `union`/`subtract`/`intersect`/`massprop` devront accepter les solides **sans casser** le cas région |
| Accrochages | `snap.rs` reprend le Z de l'objet visé (`plan_z`) | Base des accrochages 3D, à étendre |
| UCS | Module `ucs` + table des UCS nommés ; les options X, Y, ZAxis, Face **refusent** (« CADCraft doesn't draw in yet ») | La 3D lève ce refus |
| Fichiers | `3DSOLID`/`REGION`/`BODY` d'AutoCAD **conservés** avec leurs données ACIS (`ACDSDATA`, #781), DXF et DWG ; polyface = **un seul objet** en DXF et DWG, arêtes cachées conservées (`polyface_roundtrip.rs`) ; `3DFACE` lu/écrit ; entités à proxy dessinées depuis leurs graphiques proxy (`entity/proxy.rs`) ; xdata et objets inconnus conservés | Voir les deux corrections du §4 |
| Objets bâtiment (`crates/doc/src/ventilation/*`, `wall.rs`, `opening.rs`) | Murs multicouches (`height`), jonctions L/T/X (`wallcleanup`), ouvertures (`height_mm`, `sill_mm`), dalles (`elevation_mm`, `slope_pct`, `slope_direction_deg`, trous `slabhole`), **toits** (`pitch_deg`, `elevation_mm`, `roofadd`), poteaux/poutres (`elevation_mm`, `height_mm`), murs-rideaux, **escaliers** (`stairadd`, `StairParams`), locaux (`space.rs`, hauteur et source), mobilier, sanitaires, équipements (`height_mm`), gaines/tuyaux/goulottes (`level_mm`, `end_level_mm`, `slope_pct`) | **Toutes les hauteurs et altitudes nécessaires à une 3D dérivée sont déjà stockées.** Phases 4 et 8 : dériver, pas ressaisir |
| Coupes et élévations | `sectionadd` (coupe de bâtiment : murs + ouvertures, dalles, poteaux, poutres, plafonds), `wallelevation` (élévation avec vitrage et allèges), `plancheck` | **Déjà faites en 2D symbolique, sans modèle 3D.** La phase 6 ne les refait pas : seul FLATSHOT/VIEWBASE des **solides** est à écrire |
| Contrôles 3D partiels | `clash.rs` : conflits gaines / poutres / poteaux (plan + comparaison des hauteurs), `crossing.rs` : quel réseau passe dessous | Détection d'interférence à réutiliser avant d'écrire celle du noyau |
| IFC | `doc/src/ifc.rs` (502 lignes) : IFC4, murs, dalles, poteaux, poutres, portes/fenêtres, locaux, gaines, tuyaux, câbles, CTA, mobilier… en prismes extrudés, déterministe | Phase 8 = **améliorer** (ouvertures découpées, jonctions, matériaux), pas écrire |
| MCP / sans écran | `mcp` : `execute` (n'importe quelle commande du moteur), `list_commands`, `command_line`, `script`, `render` (PNG sans fenêtre), `screenshot`, `query_entities`, `inspect_drawing`, `save`… ; `cadcraft-cli run --script --export out.png` | **Toute commande 3D enregistrée dans le moteur est automatiquement un outil MCP/CLI/script.** Il ne manque que : requêtes de topologie, capture 3D (paramètres de `render`), export STEP/glTF |
| Interface | Canevas 2D GPU (`ui-egui/src/canvas*`, `gpu.rs`, WGSL validé aussi en WebGL2 et Metal), docks, palettes, ruban d'onglets (Architecture, CVC…), i18n `fr.tsv`, tests kittest | Le canevas 3D se branche comme un second canevas ; on garde les tests de validation WGSL |

**Un seul vrai « stub » à remplacer** : `3dorbit` (`engine/src/cmd/exchange.rs:80`) répond « CADCraft draws in 2D (plan view) only ». C'est le point d'accroche naturel du visualiseur.

**N'existe pas** (donc à écrire) : entité solide, caméra/vue 3D (`VPOINT`, `DVIEW` hors torsion, `3DORBIT`), styles visuels, rendu 3D (la crate `render` est une liste d'affichage 2D ; `Face3d`/`PolyfaceMesh` ne sont dessinés qu'en plan [E, à confirmer en phase 2]), commandes `3DFACE`/`MESH`/`SURFACE`/primitives/booléens 3D, lumières, matériaux, section plane, table des niveaux avec altitudes (les « niveaux » ne sont que des noms de texte dans les métrés).

**Deux corrections au reste de l'étude, tirées de cet inventaire** (déjà appliquées plus bas) :
1. `MESH`, `SURFACE`, `LIGHT`, `CAMERA`, `SECTION` sont **supprimés à l'enregistrement DWG** (`docs/file-format-parity.md`, acadrust). Le repli lisible par AutoCAD ne peut donc **pas** être un `MESH` : ce sera le `PolyfaceMesh` existant.
2. Les murs, dalles, toits et gaines sont déjà des objets dotés de leurs hauteurs : la 3D est dérivée de ces objets, sans nouveau stockage.

## 0bis. Issues et PR 3D existantes (upstream `storytold/cadcraft` et votre fork)

Relevé du 21 décembre 2026 avec `gh` (lecture seule) : 10 recherches d'issues et 15 de PR, 40 résultats au plus chacune, donc **possiblement incomplet**. J'ai lu les descriptions et les commentaires de relecture des principales ; **je n'ai pas lu leurs diffs**. `AGENTS.md` règle 5 demande exactement cette vérification avant d'écrire du code : elle aurait dû précéder l'étude.

**Constat : plus d'une douzaine de PR 3D sont ouvertes chez l'officiel, aucune n'est fusionnée.** Ce qui est fusionné : UCS (#1533, #1547, #3310), UCS par fenêtre de présentation (#1484), polyface = un objet (#2600), conservation de l'ACIS (#781, #2474, #2882), dessin des graphiques proxy (#2697), pastille WCS du ViewCube (#1558), ligne de commande/ViewCube/icône UCS qui prennent le pointeur (#181), message « 3DORBIT not available » (#186).

| PR / issue | Contenu | État au 21 déc. | Dans votre `perso` |
|---|---|---|---|
| **#2544** (A-Gift-Of-Flame) | **Pile 3D complète** : primitives, extrusion/révolution/balayage/lissage, booléens (facettés), coupe, transformations ; **B-rep exact Truck** (Apache-2.0, wasm) **stocké dans des xdata DXF versionnées à côté de proxys 3DFACE avec empreinte** ; ViewCube, caméra, perspective, styles visuels, lumière, matériaux, saisie XYZ/UCS, **accrochages 3D** ; OBJ/STL/glTF/3MF/STEP/IGES ; **28 outils MCP** ; `docs/3d-modeling.md`. +15 601 / −251, 82 fichiers. `cargo xtask ci` vert (3 176 tests, couches et WASM compris) | **Approuvée** par un mainteneur (18 déc.), **en conflit avec `main`** (`Cargo.lock`, `args.rs`…), deux décisions ouvertes | écartée (conflit, base du 10 nov.) |
| **#2259** + série (#2262, #2263, #2264, #2265, #2279, #2280, #2282, #2283, #2285, #2290, #2293, #2307, #2308, #2315) (MortenHusted) | **Autre pile 3D**, noyau de **maillages fermés** (`crates/geom/src/solid`), entité `Solid3d`, commandes, RENDER ombré, MASSPROP/INTERFERE/SLICE, STL/3MF, FILLETEDGE, SWEEP/LOFT, STEP | À rebaser, « aucun défaut trouvé à la lecture » | écartées |
| **#3967** (PoldiLinz, remplace #2796) | Caméra dérivée de VIEWDIR/VIEWTWIST (`geom/src/camera.rs`), `view.set`, `view.roll`, `3dorbit`, cube de navigation, lecture/écriture VIEWDIR (VIEW, VPORT, présentations) | Rebasée le 20 déc., relecture en cours, mergeable | non |
| **#1005** (Adiakys), **#2091** (Torentje), #1954, #1675 (fermée) | VPOINT/PLAN/3DORBIT, ViewCube qui orbite, projection 3D du picking et des accrochages. #1005 : 89 fichiers, ~60 en conflit. #2091 : 21 fichiers en conflit | À rebaser | écartées |
| **#1784, #1800, #1801** (WladmirJunior) | BOX/CYLINDER/EXTRUDE en groupes de `Face3d`, EXTRUDE avec trous, `3DFACE`, WEDGE/CONE/PYRAMID/SPHERE/TORUS | Ouvertes | écartées |
| #2183 (brouillon) | « 3D Part » paramétrique esquisse + extrusion (utilisateur de Creo) | Brouillon, 26 oct. | écartée |
| #2735 | Boutons de souris 3D configurables | Ouverte | non |
| Issues | **#414** (proposition SolidCraft : noyau B-rep partagé, ouverte, 8 commentaires ; la décision « 2D et 3D séparés » y est évoquée), **#1797** (discussion booléens : maillage ou B-rep), **#612** (Z aplati : en fait déjà conservé), #893 (calendrier 3D), #1737 (import STEP/STL), #1795 (matériaux), #1796 (rendu CPU à z-buffer), #1817/#3053 (UCS), #7 (ViewCube : le glisser ne fait rien), #1542 (filaire 3D), #2174 et #2173 (fichier 2007 avec objets 3D qui plante ou s'ouvre vide), #3957 (DWG avec solide à profil REGION refusé par Autodesk), #4005 (palette Propriétés sans coordonnées d'une polyligne 3D), #3849 | Ouvertes | — |

**Le moteur de SolidCraft dans ces échanges** (recherche « solidcore », « SolidCraft », « tangency », « B-rep kernel », « Truck »…) : **aucune issue ni PR ne propose de réutiliser `solidcore` dans CADCraft.** Les mentions sont :
- **#414** (ouverte, 8 commentaires, aucun de mainteneur) : propose un noyau B-rep partagé (`craft-brep` dans `craft-libs`) dont « CADCraft 3D » serait le premier utilisateur, avec un test d'entrée : moins de 1 % d'échecs de booléens et STEP aller-retour, en évaluant **Truck** d'abord. Écrite avant l'existence de `solidcore`.
- **#700, #1523, #347, #1141** (fermées comme doublons) : demandes de « SolidCraft » ou de CAO 3D à la Fusion, renvoyées vers #414 ou vers le projet externe.
- **#1797** : demande aux mainteneurs « maillage ou B-rep partagé » ; pas de réponse.
- **#2832** : « choisir le GPU comme dans SolidCraft » ; rien sur le moteur.
- Côté SolidCraft : sa doc dit « pas d'application fusionnée, pas de format partagé » (RFC 0001 *Craft bridge*, entre SolidCraft, CamCraft et PCBCraft ; CADCraft n'y figure pas). `NOTICE` : une partie de leur code vient de CADCraft et GridCraft.
- Un commentaire de #414 affirme que « l'équipe a décidé de séparer 2D et 3D paramétrique » : c'est l'avis d'un utilisateur, pas une position officielle relevée.

**Donc : réutiliser `solidcore` dans CADCraft n'est ni encouragé ni refusé en public.** Les deux PR qui existent (#2544, #2259) ont été écrites avec Truck et un noyau maillé, probablement sans connaître `solidcore`. Si vous voulez l'avis des mainteneurs, #414 est l'endroit ; je ne publie rien sans votre accord.

**Ce que ça change, honnêtement**

1. **Un pan entier de mon plan est déjà écrit ailleurs, deux fois.** Visualiseur, caméra, ViewCube, 3DORBIT : #3967, #1005, #2091. Noyau, primitives, booléens, export, MCP : #2544 et #2259. Écrire la phase 2 et la phase 3 de zéro serait exactement « coder pour rien ».
2. **#2544 recoupe presque point pour point ma stratégie de stockage** (B-rep en xdata versionnées + repli 3DFACE, avec empreinte pour détecter un repli périmé). C'est un signe que l'idée est bonne, et une raison de ne pas la réinventer.
3. **#2544 utilise Truck comme noyau, pas `solidcore`.** Limites annoncées par son auteur : booléens et coupes **facettés**, congés seulement sur prismes verticaux convexes, pas de coque sur face quelconque. `solidcore` annonce booléens exacts, congés, coque, décalage, balayage : mais il est lui aussi **0.0.x**, et je n'ai testé ni l'un ni l'autre. **Mon choix de `solidcore` n'est donc plus acquis** : il faut comparer sur vos cas (mur + porte) avant de décider.
4. **Suivre l'officiel :** si #2544 (approuvée) ou #3967 est fusionnée, une branche `perso-3d` bâtie sur ses propres crates `3d-*` **diverge** de l'officiel sur les mêmes fichiers (`EntityKind`, `doc_state.rs`, `cmd/view.rs`, canevas). C'est le contraire de votre objectif « maximiser la possibilité de suivre l'officiel ».
5. **Votre table `perso/pr-integrees.tsv` les a toutes écartées pour conflit** (base du 10 novembre), pas pour leur qualité. Elles ont peut-être changé depuis : un `git merge-tree` de chacune contre `origin/perso` dira lesquelles s'appliquent (lecture seule, à faire).

**Contrainte de votre cahier des charges (sections 3 et 9) : séparer pour pouvoir mettre à jour chaque côté sans conflit.** Elle tranche entre les voies :
- Rebaser #2544 ou #3967 **dans** `perso-3d` modifie ~80 fichiers existants (`cmd/view.rs`, `doc_state.rs`, `canvas.rs`, `Cargo.lock`…) : chaque mise à jour de l'officiel redonnerait des conflits. **Voie écartée.**
- **Voie retenue : tout dans de nouvelles crates `3d-*` derrière la feature `3d`, avec quelques points d'accroche minimes et listés dans `FORK-3D.md`.** Les PR existantes ne sont **pas fusionnées** : elles servent de **référence de conception** (formules de caméra de #3967, format des xdata de #2544, découpage des commandes de #2259) à lire, pas à importer.
- Seule exception à étudier : adopter le **même format de stockage** que #2544 (xdata versionnées + proxys 3DFACE avec empreinte) pour que nos fichiers restent lisibles si cette PR est fusionnée un jour. Le noyau, lui, reste le nôtre.

**Séparation du côté SolidCraft**
- `solidcore` est une **dépendance git épinglée** (`rev`) : aucun fichier de SolidCraft dans l'arbre de CADCraft, donc rien à fusionner. Sa mise à jour = changer un `rev` + relancer les tests de volume.
- Notre code ne parle qu'à notre crate `3d-kernel` (couche mince) : changer de noyau ou de version ne touche pas le reste.
- Repli si le miroir disparaît : vendoring dans `third_party/solidcraft/`, **jamais modifié sur place** (on remplace le dossier entier à chaque mise à jour, avec son `NOTICE`) ; nos corrections éventuelles vont dans `3d-kernel`, pas dans la copie.
- Rien de SolidCraft venant de leur interface, de leur marque ou de leurs icônes.

---

## 0ter. Forks de CADCraft plus avancés en 3D (relevé du 21 déc. 2026)

Méthode : les **3 741 forks** de `storytold/cadcraft` parcourus par l'API GitHub (GraphQL), à la recherche de branches nommées `3d`, `solid`, `orbit`, `viewcube`, `mesh`, `view3d`, plus les forks renommés. **Limite** : un fork qui ferait de la 3D sur sa branche principale sans nom parlant peut avoir échappé.

Résultat : 39 forks ont une branche de ce genre. Presque tous sont les branches des PR déjà listées au §0bis (#2544, #2259, #3967, #1005, #2091, #2183, #1784…) ou des correctifs de hachures « solid ». **Un seul est nettement plus avancé que `perso` en 3D :**

**`andydhamm/cadcraft-arch3d`** (branche `arch3d`, Apache-2.0, créé le 22 oct., 0 étoile, un propriétaire) : « du plan au 3D meublé », à la manière de Chief Architect / Sweet Home 3D.
- **Contenu (lu dans son README et son `docs/arch3d/DESIGN.md`, code non lu)** : murs avec ouvertures découpées, sols et plafonds par pièce, niveaux, toits automatiques, escaliers, garde-corps, terrasses, fondations, cuisine et bains, mobilier en bibliothèque, électricité, terrain ; élévations et coupes générées (lignes cachées `hlr`), nomenclatures, planches PDF ; export **glTF, OBJ, STEP, IFC4** (ouvertures en vides, niveaux, espaces) ; reconnaissance des murs d'un DXF (`ARCHDETECT`) ; vue 3D raster **et** moteur de rendu par lancer de chemins ; tout pilotable par MCP et CLI.
- **État annoncé** : 28 phases construites, 321 contrôles d'acceptation au vert ; écrit par un « essaim » de modèles d'IA (locaux et cloud), revu par une personne. **Synchronisé avec l'officiel le jour même** (base `07584d62f`, en retard de 136 commits sur `main`, en avance de 9 968).
- **Architecture** : crates nouvelles `arch` (modèle bâtiment, plan), `arch3d` (dérivation 3D), `render3d` (rendu wgpu), `gpu-optin` (deux appels `unsafe` de wgpu, justifiés). **Mais aussi 126 fichiers existants modifiés**, dont environ 11 000 lignes ajoutées dans `engine`, `ui-egui`, `io`, `doc`, `render`, `mcp` : ce n'est **pas** « des points d'accroche minimes ».
- **Choix techniques utiles pour nous** (décisions 2 à 5 et 20 de son DESIGN.md) : **pas de CSG 3D** (murs découpés par booléen 2D sur leur profil d'élévation, puis extrudés ; dalles sur le polygone des pièces ; toits en prismes) ; l'objet est la seule source de vérité, les proxys DXF ne sont écrits qu'à l'enregistrement ; données dans un **XRECORD `CADCRAFT_ARCH`** (jusqu'à 64 Mio) ; vue 3D rendue hors écran puis affichée en image, **identique en WebGPU et WebGL2** ; limites WebGL2 partout.

**Pourquoi on ne part pas de ce fork** :
1. **Autre modèle de bâtiment** : ses murs, ouvertures, pièces et niveaux sont les siens (crate `arch`, habitat nord-américain), pas vos murs multicouches de `feat/murs`, ni vos dalles, poteaux, gaines et objets CVC. Il faudrait choisir entre les deux modèles ou les convertir.
2. **Il modifie largement le cœur** (126 fichiers) : le reprendre ramènerait les conflits que la séparation doit éviter.
3. **Pas de modélisation solide de type AutoCAD** (pas de B-rep ni de booléens 3D) : c'est un modeleur d'architecture, pas un 3D général.
4. Code généré en masse, qualité non vérifiée par moi.

**Ce qu'on en prend** (Apache-2.0, avec attribution si du code est repris) : la méthode des murs (découpe 2D du profil d'élévation, sans CSG), le rendu hors écran compatible WebGL2, le stockage en XRECORD + proxys à l'enregistrement, et la grammaire IFC testée par relecture. À lire au moment des phases 2, 4 et 8, sans fusionner sa branche.

**Comparaison `perso` / `arch3d` (commandes enregistrées dans le moteur, relevé du 21 déc.)** : `perso` a 600 commandes, `arch3d` 615, l'officiel du jour 485. `perso` en ajoute **120** à l'officiel, `arch3d` **133**, et **aucune n'est commune aux deux ajouts**.
- **Absent d'`arch3d`, présent dans `perso`** : tout le CVC (gaines, CTA, bouches, accessoires, dimensionnement, conversion `DUCTCONVERT`, croisements), tuyauteries et frigorifique (`pipe*`, `refrigerantcharge/check`), électricité (`elec*`, circuits, colonnes, unifilaire), régulation (`control*`), goulottes, équipements, métrés (`archtakeoff`, `hvactakeoff`, `electakeoff`, `structtakeoff`, `quantities`), contrôles réglementaires (`roomcheck`, `dwellingcheck`, `lightingcheck`, `emergencycheck`, `plancheck`, `clashes`), phases existant/démolir/neuf, cartouches, fond PDF (`pdfattach`, `pdfadjust`), et **vos murs multicouches** (`walladd`, `wallstyleedit`, `wallcleanup`, `wallelevation`), ouvertures, dalles, toits, poteaux/poutres, escaliers, locaux, mobilier, coupes (`sectionadd`).
- **Présent dans `arch3d` seulement** : son propre modèle bâtiment (`wall`, `door`, `window`, `room`, `level`, `stair`, `roofauto`, `foundation`…), la 3D (`view3d`, `build3d`, `camera.*`, `pick3d`, `walkthrough`, `render`, `sun`, `look`), cuisine et bains, électricité résidentielle simple, terrain, végétation, bibliothèque, planches et nomenclatures, `archdetect`.
- **Autres écarts** : traductions françaises 4 947 lignes dans `perso` contre 1 627 dans `arch3d` (identique à l'officiel, donc **aucune traduction de ses ajouts**) ; 187 PR de l'officiel intégrées dans `perso` (sur 710 examinées), aucune dans `arch3d` ; `arch3d` en mètres et en habitat nord-américain.

**Conclusion : `arch3d` n'est pas une meilleure base.** Il faudrait y reporter vos 120 commandes et votre modèle de murs, en conflit direct avec le sien (deux commandes « mur », deux modèles d'ouvertures, deux de niveaux). `perso` reste le point de départ ; `arch3d` sert de **source d'idées et de code** (Apache-2.0, avec attribution), surtout pour le rendu 3D et la dérivation des murs.

Les autres forks notables ne font pas de 3D : `convyares-FCSL/ecadcraft` (DAO électrique ; sa branche `solidcraft-plugin` est un lien d'échange avec SolidCraft, déjà fusionné, sans moteur 3D).

## 1. Décision recommandée : GO conditionnel *(noyau confirmé : `solidcore`, §8)*

Utiliser le **noyau de SolidCraft (`solidcore`) comme dépendance git épinglée**, et **écrire nous-mêmes** tout le reste (document 3D, rendu, commandes, MCP, fichiers). Ne pas reprendre l'application, l'interface ni le rendu de SolidCraft. Le « conditionnel » : un test de faisabilité de 1 à 2 heures (§7) doit d'abord montrer que `solidcore` compile en wasm et que sa taille reste acceptable.

Pourquoi ça tient :
- `solidcore` est un noyau B-rep en Rust sûr (`unsafe` interdit, pas de panique sur entrée invalide, sans état global, visé `wasm32`) [V]. Il contient déjà booléens, congés, chanfreins, coque, épaississement, balayage, import/export STEP, propriétés de masse [V : `solidcore-ops`, `solidcore-step`].
- **Il ne dépend ni de wgpu, ni d'egui, ni de winit** [V : `Cargo.toml` de `solidcore-ops`, `-tess`, `-record`, `-step`]. Le risque « deux wgpu dans un binaire » ne se pose donc pas. Il ne se poserait que si on reprenait leurs crates d'interface (`viewport-egui`, `ui-kit`) : on ne le fait pas.
- Licence : Apache-2.0 [V], compatible avec le code `MIT OR Apache-2.0` de CADCraft.
- Même axe vertical et mêmes unités : **Z vers le haut**, **millimètres**, repère direct, f64 [V : `camera.rs`, `kernel-layer.md`]. Même famille de conventions que CADCraft (`Vec3` en f64, Z haut) [V].

Ce qui reste risqué : le noyau est annoncé **expérimental (0.0.x)** [V] ; les booléens sur faces coplanaires et la robustesse sur de vrais murs avec ouvertures sont à mesurer sur nos cas (test de faisabilité).

## 2. Moteur SolidCraft : ce qui est séparable

| Couche SolidCraft | Taille [V] | Réutilisable ? |
|---|---|---|
| `solidcore/` (noyau, ~2 M de lignes avec ses tests) : `solidcore-ops` (API de modélisation), `-tess` (maillages d'affichage), `-record` (B-rep sérialisable, serde), `-step` (STEP), `cad-mesh`, `cad-values` | workspace séparé, édition 2021, MSRV 1.85 | **Oui**, c'est la couche visée. Miroir en lecture seule : `github.com/tangency-labs/solidcore` (existe, vérifié) |
| `crates/kernel-solidcore` (adaptateur, 163 k lignes), `doc` (arbre paramétrique, 339 k), `engine` (876 k), `sketch` (solveur de contraintes, 81 k) | liés à leur modèle de document | **Non** : trop couplés à leur « timeline » d'esquisses. À lire pour s'inspirer |
| `viewport`, `viewport-gpu`, `viewport-egui` | `viewport-gpu` évalue un « plan d'affichage » dans un **compute shader** | **Non** pour le rendu : pas de compute shader en WebGL2 (voir §6). On rend les maillages de `solidcore-tess` avec un pipeline classique |
| `ui-kit`, `look`, `theme`, icônes | egui 0.37 patché chez eux | **Non**. Les icônes sont sous licence de marque (`LICENSE-BRAND`) |
| `mcp`, `mcp-server` | MCP complet (`call_command`, `batch`, `run_script`…) | **Inspiration seulement** : on étend le MCP de CADCraft |
| `cadmpeg` | lecture FreeCAD / Rhino / IGES | Hors périmètre |

**Dépendances comparées** [V] : wgpu 30 des deux côtés (30.0.1 chez vous, 30.0.2 chez eux : même version majeure, Cargo n'en garde qu'une) ; egui/eframe 0.37 des deux côtés, mais forks différents (`storytold/egui` chez vous, `vendor/egui` chez eux), raison de plus pour ne pas importer leurs crates egui. winit 0.30. Édition 2024 / MSRV 1.95 chez vous ; Rust 1.99.1 chez eux, votre `rustc` est en 1.99.1 : aucun souci.

**Compilation wasm** : le noyau vise `wasm32-unknown-unknown` [V : README et règle « every crate builds for wasm32 »]. `rayon` n'est utilisé que hors wasm ; les threads passent par `solidcore-par` (threads std sur bureau, **repli séquentiel dans le navigateur sans threads**) [V]. Donc **pas besoin de COOP/COEP ni de `SharedArrayBuffer`** pour une première version web, au prix de calculs plus lents. La taille du `.wasm` n'est pas connue [E] : le `.wasm` web actuel de CADCraft pèse déjà **62,4 Mo** dans `dist/web` (build de développement ou non, à confirmer). Mesure à faire (§7).

## 3. Trois stratégies

| | A. Dépendance git épinglée | B. Vendoring dans `third_party/solidcraft/` | C. Écrire un noyau adapté |
|---|---|---|---|
| Effort initial | **Faible** (quelques lignes de `Cargo.toml`) | Moyen (copie + NOTICE + adaptation des workspaces) | **Énorme** (300 à 450 h pour un noyau, d'après votre propre `ROADMAP.md`) |
| Risque | Dépôt qui disparaît ou change de licence ; API 0.0.x qui bouge | Dérive : on maintient une copie | Booléens robustes = le problème le plus dur de la CAO |
| Mises à jour | Changer un `rev` | Re-copier + résoudre les conflits | Sans objet |
| Taille de dépôt | Aucune | Grande (~2 M de lignes) | — |
| Compatibilité `AGENTS.md` | « git deps only from storytold » : écart documenté (la branche `perso-3d` ne va jamais en amont) | idem | OK |

**Recommandation : A**, avec le `rev` du miroir `tangency-labs/solidcore`. Plan de repli : passer en B (vendoring des seuls 8 à 10 crates utiles) si le miroir disparaît ou si on doit corriger le noyau. C est écartée.

Licences à reporter dans la branche [V] : `solidcore` est dérivé de USD BRep de NVIDIA (Apache-2.0, notice obligatoire) ; il faut ajouter son `NOTICE` à celui de CADCraft et une ligne dans `ATTRIBUTION.md`. **Ne jamais copier** : nom, logo, icônes SolidCraft (`LICENSE-BRAND`), ni leurs icônes SVG. Toutes les icônes 3D de CADCraft 3D seront dessinées dans `icons.rs` comme les autres.

## 4. Fichiers et compatibilité AutoCAD (risque n° 1)

**État actuel de CADCraft** [V] :
- `EntityKind` connaît `Face3d`, `PolyfaceMesh`, `Polyline3d`, `Region` (2D), mais **pas** `3DSOLID`, `MESH`, `SURFACE`, `BODY`, `SECTIONPLANE`, `LIGHT` : ils passent par `Unknown` (proxy). **Ceux de `MESH`, `SURFACE`, `LIGHT`, `CAMERA`, `SECTION` sont supprimés par l'enregistrement DWG** (acadrust) ; `3DSOLID`/`REGION`/`BODY` sont conservés avec leurs données ACIS.
- Les données ACIS des solides sont déjà **conservées telles quelles** à l'enregistrement (section ACDSDATA, test `acis_data_store.rs`) : un DWG avec des solides AutoCAD ne les perd pas.
- `acadrust` (le fork `storytold`) définit `Solid3D`, `Region`, `Body`, `Mesh`, `Surface`, `Light`, `Material`, `VisualStyle` [V : `src/entities/`] ; ce que CADCraft en lit et réécrit en pratique reste à confirmer ligne à ligne (phase 3).
- Un export IFC existe déjà dans `crates/doc/src/ifc.rs` (murs, dalles, poteaux, portes…, en prismes extrudés, sans murs coupés par les ouvertures, non vérifié dans un viewer).

**Stratégie de stockage proposée** :
1. **Le B-rep est la source de vérité interne** : le `Brep` de `solidcore-record` (serde, structure validée), sérialisé dans un objet nommé du dessin (XRECORD dans un dictionnaire `CADCRAFT3D`), lié à l'entité par XDATA et une empreinte (hash).
2. **Repli lisible par AutoCAD** : le même solide est écrit en **`PolyfaceMesh`**, entité qui **existe déjà** dans CADCraft et survit telle quelle au DXF et au DWG, arêtes cachées comprises (`polyface_roundtrip.rs`). **Pas de `MESH`** : il serait perdu à l'enregistrement DWG. L'objet B-rep est porté par les xdata de ce polyface (mécanisme déjà employé par `CADCRAFT_SLAB`, etc.). **Limite à vérifier** : AutoCAD borne les xdata d'une entité (16 Ko d'après mes connaissances [E], pas relevé dans le dépôt) ; un B-rep plus gros devra être compressé et découpé, ou stocké dans un objet nommé, dont la survie au DWG reste à tester (le gaps.md #1 dit que acadrust perd les objets de classe personnalisée).
3. **Objets paramétriques** (murs, gaines…) : on ne stocke **pas** de 3D ; la 3D est **dérivée** à l'ouverture depuis les objets 2D déjà enregistrés (hauteur, composants, ouvertures). Fichiers plus petits, aucune désynchronisation possible.
4. À la lecture : si l'empreinte du repli ne correspond plus au B-rep stocké (le solide a été déplacé ou modifié dans AutoCAD), on **avertit** et on propose de garder le maillage ou le B-rep.

**Ce qui sera perdu en aller-retour AutoCAD ↔ CADCraft 3D** (à dire sans fard) :
- Les solides AutoCAD (`3DSOLID`, ACIS SAT/SAB) sont **conservés mais pas modifiables** dans CADCraft 3D : on n'a pas de lecteur ACIS (format propriétaire ; un lecteur « clean room » sans spécification publique est hors de portée). On les affiche à partir de leur représentation de repli si elle existe. Pour les modifier : échange par **STEP**.
- Nos solides deviennent des **maillages** dans AutoCAD : plus de booléens ni de congés éditables là-bas, plus d'historique.
- L'historique paramétrique de CADCraft 3D n'existe pas dans AutoCAD.
- Surfaces NURBS, congés variables, matériaux avancés : repli en maillage, détail perdu.
- Si AutoCAD modifie le maillage de repli, le B-rep est dépassé (cas 4 ci-dessus).

**Compatibilité ascendante** : un fichier de CADCraft 3D s'ouvre dans l'officiel (entités inconnues conservées, repli polyface affiché). À prouver par un test d'aller-retour DXF/DWG dès la phase 3.

**Formats d'échange** :
| Format | Statut |
|---|---|
| STEP | **Lecture et écriture dans le noyau** (`solidcore-step`) [V], maturité à mesurer |
| STL, OBJ, 3MF, glTF | Dérivables du maillage de `solidcore-tess` ; écritures simples (glTF/OBJ/STL), 3MF = zip (crate à présenter) |
| IFC | Existant : prismes extrudés. Phase 8 : maillage ou prismes avec ouvertures découpées. Pas de crate IFC mature identifiée [E] : on continue d'écrire le texte STEP-physical à la main, comme `ifc.rs` |
| ACIS SAT/SAB | Hors périmètre (cf. plus haut) |
| DXF/DWG 3D | MESH, 3DFACE, POLYFACE en repli ; vérifier `acadrust` |

## 5. Écart avec AutoCAD / AutoCAD Architecture

| Fonction | SolidCraft | À écrire | Priorité |
|---|---|---|---|
| Orbite, panoramique, zoom, vues, perspective/parallèle | Oui (viewport) mais non réutilisable | **Stub** `3dorbit` à remplacer ; `dview` n'a que la torsion ; caméra + contrôles egui à écrire | P1 (phase 2) |
| ViewCube | « view compass » dans `ui-kit` | À dessiner (egui) | P1 |
| Styles visuels (filaire, masqué, ombré, avec arêtes…) | Partiel | Pipelines de rendu simples ; « masqué » = rendu du Z-buffer | P1 (basiques), P3 (le reste) |
| Primitives (box, cylindre, cône, sphère, tore…) | `solidcore-ops` oui | Commandes + interactif | P1 |
| Extrusion, révolution | Oui | Commandes (profil depuis polylignes 2D existantes) | P1 |
| PRESSPULL | Non direct | Face → extrusion + booléen | P2 |
| Balayage, lissage (loft) | Oui (`solidcore-sweep`) | Commandes | P2 |
| Union, soustraction, intersection | Oui | Les ids `union`/`subtract`/`intersect` existent **pour les régions 2D** : les étendre aux solides, sans toucher au cas région | P1 |
| Congé, chanfrein, coque, épaississement | Oui | Commandes + choix d'arêtes en 3D | P2 |
| SOLIDEDIT (faces/arêtes) | Partiel | À concevoir | P3 |
| SCU 3D complet, accrochages 3D, filtres `.xy` | Non | `ucs` et ses UCS nommés **existent dans le plan** ; lever le refus de X/Y/ZAxis/Face ; accrochages : `snap.rs` reprend déjà le Z de l'objet | P1 (SCU de base), P2 |
| Maillages MESH, lissage | Maillages oui, MESH-objet non | Moyen | P3 |
| Surfaces | NURBS oui (noyau) | Commandes limitées (planes, extrudées, de révolution) | P3 |
| Coupes SECTIONPLANE, FLATSHOT | `solidcore-hlr` (lignes cachées) oui | **Coupes et élévations du bâtiment déjà faites** (`sectionadd`, `wallelevation`, en 2D symbolique). Reste : plan de coupe dynamique et vues 2D associatives **des solides** | P2 |
| Présentations avec vues 3D | Dessins SolidCraft, pas réutilisables | Lien avec les `Viewport` de CADCraft | P3 |
| Matériaux, lumières, HDR, ombres | Moteur à tracé de chemins (`gpu`) hors wgpu simple | Pipeline simple (PBR basique) ; pas de tracé de chemins | P3 |
| MEASUREGEOM 3D, MASSPROP | `mass_properties` oui | `massprop` et `measuregeom` **existent (régions, 2D)** : brancher le noyau pour les solides | P1 |
| Interférences | `feature-contact` / noyau | `clash.rs` fait déjà gaines/poutres/poteaux ; interférence solide/solide à ajouter | P3 |
| Murs en 3D, ouvertures découpées | Non | **Déjà : murs multicouches, jonctions, ouvertures avec allège et hauteur.** Reste : en tirer des solides (dérivation) | **P1 (phase 4)** |
| Portes/fenêtres, dalles, toits, escaliers, espaces, poteaux, poutres | Non | **Objets et hauteurs existent** (dalle en pente, toit, `stairadd`, locaux). Reste : leur forme 3D dérivée | P2 |
| Niveaux/étages, grilles | Non | **Pas de table de niveaux avec altitudes** (seulement des noms dans les métrés) : à créer | P2 |
| Réseaux CVC 3D | Non | Gaines/tuyaux/goulottes ont `level_mm`, pente, sections : reste le volume 3D et les raccords | P3 |
| IFC | Non | `ifc.rs` existe (prismes) : l'améliorer | P2 |
| MCP 3D | `mcp` de SolidCraft : référence | `execute`, `list_commands`, `render` (PNG sans fenêtre) **existent** : les commandes 3D s'y exposent seules ; ajouter topologie, capture 3D, export STEP/glTF | P1 dès phase 3 |

L'équivalence complète avec AutoCAD 3D + Architecture est un chantier de plusieurs milliers d'heures. Le plan ci-dessous vise des **étapes utilisables**, pas l'équivalence.

## 6. Architecture proposée (branche `perso-3d`)

- **Nouvelles crates** (répertoires `crates/3d-*`, noms de paquet `cadcraft-3d-*`, car un nom de paquet ne peut pas commencer par un chiffre) :
  `3d-kernel` (enveloppe de `solidcore-ops/-tess/-record`, sans egui ni wgpu), `3d-doc` (solides du dessin, dérivation des murs), `3d-engine` (commandes 3D : une seule implémentation pour CLI, JSON, MCP et interface), `3d-render` (caméra, maillages, pipeline wgpu **et** rastériseur logiciel pour la capture sans GPU), `3d-ui` (panneau, ViewCube, onglet « Modélisation 3D »).
- **Feature Cargo `3d`** qui active tout. Application séparée `apps/cadcraft-3d` (binaire `cadcraft-3d`), identifiant d'application, dossier de configuration et `.desktop` à part [E : mécanisme à lire dans `apps/cadcraft/src/env.rs` et vos scripts, sans les modifier].
- **Points d'accroche dans les crates existantes**, à lister dans `FORK-3D.md` (hypothèse, à confirmer en phase 1) : enregistrement de commandes supplémentaires (`engine`), onglet/espace de travail 3D (`ui-egui`), lecture/écriture de l'objet nommé 3D (`io`), ajout des nouvelles crates à `xtask/src/layers.rs`, outils MCP (`mcp`).
- **Couches** : `3d-kernel`, `3d-doc`, `3d-engine` sans egui ni wgpu (règle `cargo xtask layers`) ; wgpu seulement dans la partie GPU de `3d-render`, rangée au niveau L5 comme `ui-egui`.
- **Rendu** : géométrie en f64, envoyée au GPU en f32 **relative à la caméra** (sinon tremblement en coordonnées Lambert 93) ; pipeline raster classique pour WebGL2 (pas de compute) ; cache de maillage par solide ; sélection par tampon d'identifiants.
- **Sans écran** : rastériseur logiciel (z-buffer) dans `3d-render` pour les captures MCP et la CLI. `tiny-skia` est déjà au workspace mais ne fait pas de 3D ; ce rastériseur est à écrire (quelques centaines de lignes).
- **Annuler/rétablir** : s'appuyer sur l'historique existant (`doc`) ; chaque opération 3D = un enregistrement du B-rep avant/après [E, à valider en phase 3].
- **Web** : WebGPU avec repli WebGL2. Pas de threads : le noyau tourne séquentiellement (calculs longs découpés en tâches courtes, ou plus tard un pool de workers avec COOP/COEP, qui demanderait de changer les en-têtes nginx : **pas nécessaire au début**). Chargement différé du module 3D à envisager si le `.wasm` explose.

## 7. Plan par phases (tailles = ordre de grandeur en heures de travail assisté, hors vos tests)

| Phase | Contenu | Crates / fichiers | Risque | Critère de fin testable | Taille |
|---|---|---|---|---|---|
| **0b. Test de faisabilité** (avant tout) | Projet jetable hors dépôt : compiler `solidcore-ops/-tess/-step` pour bureau et `wasm32`, faire une boîte, un cylindre, un mur avec une porte (booléen), mesurer le `.wasm` | un dossier temporaire, rien dans CADCraft | Noyau trop lourd ou booléens fragiles | Mur + ouverture = solide valide, volume attendu ; taille du `.wasm` chiffrée | 2 à 4 |
| 1. Fondations | Branche, worktree, crates vides, feature `3d`, app « CADCraft 3D », `FORK-3D.md`, `scripts/maj-3d.sh` | `crates/3d-*`, `apps/cadcraft-3d`, `xtask/layers.rs` | Les scripts d'installation et la CI | `cargo xtask ci` vert, bureau + web compilent, les trois applications cohabitent | 10 à 20 |
| 2. Visualiseur | Fenêtre 3D, caméra, ViewCube, styles de base, entités 2D en 3D, sélection | `3d-render`, `3d-ui` | wgpu dans egui (déjà fait pour le canevas 2D), WebGL2 | Orbite fluide, un dessin 2D affiché en 3D, clic = sélection, web OK | 40 à 70 |
| 3. Noyau solide | Primitives, extrusion, booléens, enregistrement DXF/DWG (objet + repli polyface), annuler/rétablir, MCP de base | `3d-kernel`, `3d-doc`, `3d-engine`, `io`, `mcp` | **Fichiers** (§4), robustesse des booléens | Aller-retour DXF/DWG sans perte ; ouverture dans CADCraft officiel sans plantage ; MCP crée un solide | 60 à 100 |
| 4. Murs 3D | Murs de `feat/murs` en 3D : on **extrude les contours par couche déjà calculés** (jonctions nettoyées par `wallcleanup`), puis on découpe les baies avec `height_mm`/`sill_mm` | `3d-doc` + lecture de `wall.rs`, `opening.rs` | Baies sur vrais plans ; ossature bois (montants non modélisés en 2D non plus) | Un plan GTB réel affiché en 3D ; volumes cohérents avec le métré 2D | 30 à 50 |
| 5. Modélisation avancée | Balayage, lissage, congés, coque, coupe, SCU complet, accrochages 3D | `3d-engine`, `3d-ui` | Interaction 3D (accrochages) | Chaque commande testée en script JSON puis en interface | 80 à 150 |
| 6. Documentation | SECTIONPLANE et FLATSHOT **des solides**, vues 2D associatives, vues 3D dans les présentations (coupes/élévations du bâtiment déjà faites, non refaites) | `3d-engine`, `3d-doc` | Association | Coupe d'un mur = lignes 2D cohérentes avec les élévations existantes | 80 à 140 |
| 7. Rendu | Matériaux, lumières, ombres, image exportable | `3d-render` | Performance, WebGL2 | Image de référence avec tolérance | 60 à 100 |
| 8. Architecture + IFC | 3D dérivée des portes/fenêtres, dalles, toits, escaliers, espaces ; table des niveaux ; IFC amélioré (ouvertures découpées) | `3d-doc`, `ifc.rs` | Volume du chantier | IFC ouvert dans un viewer externe | 100 à 200 |

Ces totaux (environ 460 à 830 h) restent des **estimations à ±50 %** [E]. Les 300 à 450 h de `ROADMAP.md` pour « la 3D » ne comptent que le noyau, que nous empruntons.

### Résultat du test 0b (21 déc. 2026) : **réussi**

Projet jetable hors dépôt, dépendances `solidcore-ops` et `solidcore-tess` en git épinglé (`c5ec64ae`), Rust stable 1.99.1, `opt-level="s"`, LTO.

| Contrôle | Attendu | Obtenu |
|---|---|---|
| Mur 4000×200×2500 − porte 900×2100 (bas coplanaire) | 1,622e9 mm³ | 1,622000e9 (bureau et wasm) |
| − fenêtre 1200×1200, allège 900 | 1,334e9 mm³ | 1,334000e9 (bureau et wasm) |
| Maillage d'affichage (corde 1 mm) | 0 face refusée | 14 faces planes, 72 sommets, 48 triangles, 0 refus |
| `wasm32-unknown-unknown` sans `wasm-bindgen` ni threads | s'exécute | 143 ms dans Node, aucun import requis |
| Taille `.wasm` (noyau seul, strip) | à chiffrer | 27,9 Mo brut, **6,5 Mo gzip** |
| Référence : web CADCraft `perso` actuel | — | 69,4 Mo brut, 26,0 Mo gzip → **+25 % compressé** |

Compilation à froid : ~3 min bureau, ~5 min wasm. À surveiller : la taille web (le `.wasm` 3D doit rester une construction séparée, et `wasm-opt` n'a pas encore été passé dessus).

## 8. Décisions à prendre par vous

1. **Point de départ** : recommandé **`origin/perso` (c3f1564df)**. Les murs, les ouvertures, `ifc.rs` et les objets CVC y sont : sans eux la phase 4 n'a pas de base. `main` serait plus propre à rebaser mais n'a pas de murs. Note : `/mnt/Jeux/artcraft/cadcraft-perso-dev` est actuellement sur la branche locale `perso-maj3` (identique à `origin/perso`) ; la branche locale `perso` est en retard (6 déc.), on partira bien de `origin/perso`.
2. **Dépendance** : stratégie A (git épinglée sur le miroir du noyau), exception documentée à la règle « git depuis storytold ».
3. **Dossier de travail** : `/mnt/Jeux/artcraft/cadcraft-3d` est vide, le worktree y sera créé en phase 1. `ETUDE-3D.md` doit en être déplacé le temps de la création (je m'en charge), puis remis sans être commité.
4. **Noyau : `solidcore` (le moteur de SolidCraft)**, décidé par Guillaume le 21 déc. : dépendance épinglée derrière `3d-kernel`. Le test 0b vérifie seulement compilation bureau + wasm, volume d'un mur avec porte, taille du `.wasm`. Truck = plan B s'il échoue.
5. **Aller / ne pas aller** : **GO**, le test 0b est réussi (voir ci-dessus).

## 9. Problèmes à surveiller (rappel des points de votre cahier des charges)

Précision (f64, rendu relatif à la caméra) ; tolérances des booléens (échec = message clair, jamais de solide corrompu enregistré) ; annulation des opérations lourdes ; non-régression 2D (tests dédiés) ; pas de perte silencieuse à l'enregistrement (avertissement quand une entité ne peut pas être sauvée fidèlement, notamment DXF par défaut dans le build web) ; lecteurs robustes et fuzzing des nouveaux lecteurs ; perte de périphérique GPU ; traductions FR dans `fr.tsv` à chaque texte ajouté ; mise à jour de `solidcore` documentée (changer le `rev`, relancer les tests de non-régression de volume) ; mise à jour de l'officiel par `scripts/maj-3d.sh` (jamais de force).

## 10. Ce que je n'ai pas vérifié

- La taille réelle du `.wasm` avec `solidcore`, les temps de compilation, la qualité des booléens sur vos murs.
- Ce que `acadrust` écrit réellement pour `MESH` / `3DSOLID` à l'enregistrement DWG.
- Le mécanisme exact d'installation côte à côte (scripts `cadcraft-maj`, `env.rs`) : à lire en phase 1 sans les modifier.
- `docs/mcp.md` de CADCraft, `docs/architecture.md` de SolidCraft (16 lignes seulement, ce sont `docs/layers.md` et les `Cargo.toml` qui ont servi).
