# FORK-3D : la branche `perso-3d` (CADCraft 3D)

`perso-3d` = `perso` + la 3D. Elle n'est **jamais** fusionnée dans `perso` ni proposée upstream sans l'accord explicite de Guillaume. Les règles de `FORK.md` s'appliquent ; ce fichier ajoute celles de la 3D. L'étude et les décisions : `ETUDE-3D.md`.

## Principe : deux sources mises à jour séparément, sans conflit

- **CADCraft** arrive par `perso` : `scripts/maj-3d.sh` fusionne `origin/perso` dans `perso-3d` (fusion ordinaire, jamais de force ni de réécriture d'historique). Toute la 3D est dans des fichiers **nouveaux**, que `perso` ne touche pas ; les fichiers existants n'ont que les points d'accroche ci-dessous.
- **Le noyau** (`solidcore`, de SolidCraft, Apache-2.0) est une dépendance git épinglée, nommée **uniquement** dans `crates/3d-kernel`. Le changer : `scripts/maj-3d.sh --noyau <commit>` (lance ses tests, ne commite rien). Aucun code de SolidCraft n'est copié ; son nom, son logo et ses icônes (LICENSE-BRAND) ne sont jamais repris.

## Points d'accroche dans les fichiers existants (à garder minimaux)

| Fichier | Ajout | Si conflit à la fusion |
|---|---|---|
| `crates/engine/src/cmd.rs` | `#[cfg(feature = "3d")] mod solid3d;` et `pub mod workplane;` après `mod section;`, `v.extend(solid3d::specs());` et `v.extend(workplane::specs());` après `lisp::specs()` | Reprendre la version de `perso`, remettre les 8 lignes |
| `crates/engine/src/lib.rs` | champs `plane_draw` et `facade_z` de `Session` (et leurs valeurs `false`/`None` dans `Session::empty`), sous `#[cfg(feature = "3d")]`, après `plot_window` | Idem |
| `crates/engine/src/session/execute.rs`, `session/interactive.rs` | `workplane::place_new` (sous `#[cfg(feature = "3d")]`) juste avant les passes d'après commande, et après chaque saisie d'une commande interactive qui continue : ce qu'une commande de dessin a tracé se pose sur le plan de travail, dans son étape d'annulation | Reprendre la version de `perso`, remettre les trois appels |
| `crates/engine/src/cmd/ucs.rs` | options `x`, `y`, `zaxis`, `face` du JSON vers `workplane::tilt` en version 3D (refus d'origine gardé sinon) ; `set_by_points` n'y refuse plus les axes inclinés ; `point3_param` passe `pub(super)` ; texte des paramètres | Reprendre la version de `perso`, refaire ces quatre retouches |
| `crates/engine/tests/it/ucs.rs` | deux tests vérifient le refus des SCU inclinés sans `3d` et le nouveau comportement avec (`cfg!(feature = "3d")`) | Idem |
| `crates/engine/Cargo.toml` | dépendance optionnelle `cadcraft-3d-kernel`, section `[features]` avec `3d` | Idem |
| `apps/cadcraft/Cargo.toml`, `apps/cadcraft-cli/Cargo.toml`, `apps/cadcraft-web/Cargo.toml` | `[features] 3d = ["cadcraft-engine/3d"]` en fin de fichier | Idem (si l'upstream crée un jour sa propre section `[features]`, y ajouter la ligne `3d`) |
| `xtask/src/layers.rs` | `("3d-kernel", Class::Layer(0))` dans `TABLE` | Idem |
| `crates/engine/src/file_access/commands.rs` | `box`, `view3d`, `cylinder`, `cone`, `sphere`, `extrude`, `revolve`, `workplane` en fin de `NO_FILES`, sous `#[cfg(feature = "3d")]` (commandes autorisées aux agents) | Idem |
| `crates/engine/src/cmd/inquiry/regions.rs` | au début de `fold`, de `subtract` et de `run_massprop` : 4 lignes sous `#[cfg(feature = "3d")]` qui passent la main à `solid3d` quand la sélection contient des solides (UNION, SUBTRACT, INTERSECT, MASSPROP comme dans AutoCAD) | Reprendre la version de `perso`, remettre les trois blocs |
| `crates/ui-egui/src/lib.rs`, `menus.rs`, `dialogs.rs` | `mod view3d;` et `mod main3d;`, les entrées `ui.view3d` (Vue › Vue 3D) et `ui.view3d.look` (sans menu) dans `UI_COMMANDS`, son aiguillage dans `route_ui_subsystems`, le dialogue `"view3d"` : chacun sous `#[cfg(feature = "3d")]`, à côté de `spacemouse` | Idem |
| `crates/ui-egui/src/canvas.rs` | au début de `show`, après `app.canvas.rect = Some(rect);` : 4 lignes sous `#[cfg(feature = "3d")]` ; quand la vue 3D est active, `main3d::show` dessine la zone de dessin et la fonction s'arrête là; plus bas, à la place de `viewport_label(painter, rect)` : les menus de vue et de style (`main3d::viewport_controls`), le libellé fixe restant sans `3d` | Reprendre la version de `perso`, remettre les deux blocs |
| `crates/ui-egui/src/viewcube.rs` | dans `show`, juste avant la pastille SCU : 2 lignes sous `#[cfg(feature = "3d")]` qui dessinent par-dessus le cube d'origine les flèches et les coins (`main3d::plan_arrows`) | Idem |
| `crates/ui-egui/Cargo.toml` | dépendance optionnelle `cadcraft-3d-render`, `[features] 3d` | Idem |
| `crates/mcp/src/tools.rs` | l'outil `execute` rend une image quand la commande répond `pngBase64` (VIEW3D) | Idem |
| `crates/ui-egui/src/i18n/zh.tsv` | « 3D View », « Look From » et « Work Plane » (le test des menus chinois l'exige) | Garder les deux côtés |
| `crates/ui-egui/src/i18n/fr.tsv` | les messages des commandes 3D, en fin de fichier | Garder les deux côtés |
| `Cargo.lock` | les paquets de solidcore (ajouts seulement) | `cargo update -p cadcraft-3d-kernel` régénère |

## Fichiers propres à la 3D (nouveaux, sans conflit possible)

- `crates/3d-kernel/` : l'enveloppe du noyau (`Solid` : boîte, cylindre, cône, sphère, extrusion et révolution d'un contour à arcs, transformation affine, booléens, volume, maillage). Couche L0, sans egui ni wgpu. Dépend de `solidcore-ops`, `solidcore-tess` et `solidcore-record` (même dépôt, même révision ; `solidcore-record` était déjà compilé par `solidcore-ops`, il fournit les types de profil de l'extrusion).
- `crates/engine/src/cmd/workplane.rs` : le plan de travail. SCU X, Y, ZAxis et Face (`tilt`) ; commande `workplane` ; `place_new` pose sur le plan ce qu'ont tracé LINE, PLINE, CIRCLE, ARC, RECTANG, POLYGON, ELLIPSE, POINT, DONUT, SPLINE, 3DPOLY, REVCLOUD : sur un plan horizontal (dessus d'un mur ou d'un solide) les objets gardent leur type et prennent sa hauteur ; sur un plan incliné les lignes restent des lignes, les autres courbes deviennent des polylignes 3D (justes en plan, en DXF et en 3D), qu'EXTRUDE prend comme profil (perpendiculaire à leur plan). `plane_of` retrouve le plan d'une polyligne 3D fermée.
- `crates/ui-egui/src/main3d.rs` : la 3D dans la zone de dessin, à la manière des logiciels de DAO. En haut à gauche, « + | Dessus | Filaire 2D » sont des menus : « + » (perspective), la vue (Dessus, Dessous, Gauche, Droite, Face, Arrière, quatre isométriques ; « Vue personnalisée » après une orbite) et le style visuel (Filaire 2D, Ombré avec arêtes, Ombré, Lignes cachées, Filaire). Dessus en Filaire 2D est le plan, où l'on dessine comme avant. Une vue de côté en Filaire 2D est le dessin de cette façade (traits, lignes cachées retirées, projection parallèle) : le plan de travail se met tout seul dans le plan de la façade, et le premier point de chaque commande le pose sur le mur cliqué ; les commandes de dessin y tracent (position le long du mur, hauteur). Les autres vues et styles sont la 3D d'observation (points au sol). Le cube en haut à droite change aussi de vue (en plan : flèches et coins ajoutés au cube d'origine) ; glisser le cube ou Maj + bouton du milieu pour tourner, bouton du milieu pour déplacer, molette pour zoomer. Un clic sélectionne (Maj + clic retire) ou répond à la commande ; aperçu de la commande en bleu et accrochage Extrémité/Milieu (carré vert) ; clic droit = Entrée. Les présentations restent en 2D. Commande d'interface `ui.view3d.look` : `{"plan": true}`, `{"home": true}`, `{"yaw", "pitch"}`, `style` (2dWireframe, shadedEdges, shaded, hidden, wireframe), `perspective`.
- `crates/3d-render/` (couche L3, sans egui ni wgpu) : la scène 3D du dessin et son rendu logiciel (tampon de profondeur, image de sélection). Objets 3D tels quels ; objets 2D à leur élévation, leur épaisseur extrudée ; objets métier en volumes, aux dimensions de l'export IFC (murs percés de leurs ouvertures, dalles, poteaux, poutres, gaines, tuyaux, équipements, CTA, bouches, mobilier, sanitaires), en lisant seulement les accesseurs publics de `doc`.
- `crates/ui-egui/src/view3d.rs` : la fenêtre Vue › Vue 3D (vues prédéfinies, style visuel, perspective, cube de navigation cliquable).
- `crates/engine/src/cmd/solid3d.rs` : les commandes 3D. Elles sont dans `engine` (fichier nouveau) plutôt que dans une crate `3d-engine` : une crate au-dessus d'`engine` demanderait un mécanisme d'enregistrement dans le cœur, donc plus de points d'accroche. Toute commande est disponible en ligne de commande, en script et par MCP (`execute`, `list_commands`).
- `licenses/solidcore/NOTICE` : la mention de solidcore et de NVIDIA (USD BRep / SMLib), obligatoire avec les binaires.
- `scripts/maj-3d.sh`, `FORK-3D.md`, `ETUDE-3D.md`.

## Comment un solide est enregistré

Un solide est un **polyface** (lu par DXF, DWG et tous les logiciels de CAO, arêtes internes masquées) qui porte dans ses xdata (`CADCRAFT_SOLID`, format `recipe1`) la **recette** qui le fait : primitives, extrusions et booléens, en JSON. Le noyau reconstruit le solide exact chaque fois qu'une opération en a besoin.

- **Écart avec l'étude (§4)** : elle prévoyait d'enregistrer le B-rep lui-même. Un B-rep dépasse vite les 12 Ko que les xdata d'un objet peuvent porter (16 Ko chez les autres logiciels), alors qu'une recette tient en quelques centaines d'octets et donne un historique. Si une recette dépasse quand même 12 Ko, le solide est enregistré comme simple maillage et la commande le dit (`editable: false` et un message).
- Un polyface **déplacé, tourné, mis à l'échelle ou en miroir** depuis (dans CADCraft ou ailleurs) garde sa recette : la transformation est retrouvée à partir de quatre sommets de référence non coplanaires, et vérifiée par la moyenne de tous les sommets. Un polyface **changé autrement** (un sommet déplacé, étiré, modifié dans un autre logiciel) reste un maillage : une opération dessus est refusée avec la raison.
- Vérifié par le test `solids_come_back_from_dxf_and_dwg_and_combine` : un pavé et un cylindre déplacé, écrits en DXF puis en DWG, relus, puis soustraits : volume exact.

## Construire et installer

- Bureau : `scripts/maj-3d.sh` installe `~/.local/bin/cadcraft-3d` et le lanceur « CADCraft 3D », avec ses réglages dans `~/.config/cadcraft-3d` (`CADCRAFT_CONFIG_DIR`), à côté de l'officiel et de CADCraft Perso.
- À la main : `CARGO_TARGET_DIR=~/.cache/cadcraft-3d-target cargo build --release -p cadcraft --features 3d`.
- Web : `CARGO_TARGET_DIR=~/.cache/cadcraft-3d-web-target`, `trunk build --release --features 3d` dans `apps/cadcraft-web` (pas encore publié : `cadcraft-web-maj` reste sur `perso`).
- Sans `--features 3d`, la branche compile exactement le CADCraft de `perso` (le noyau n'est pas compilé).

## Commandes 3D

| Commande | Paramètres | État |
|---|---|---|
| `view3d` | `yaw`, `pitch` (degrés), `width`, `height` (pixels), `background` : dark/white, `style` : shadedEdges/shaded/hidden/wireframe, `perspective` : booléen | Phase 2 : le modèle en 3D en PNG ; par MCP, `execute` le rend comme image. |
| `box` (Dessin › Modélisation › Pavé, palette Modélisation) | `corner [x,y,z]`, `length`, `width`, `height` (mm, > 0) ; en ligne de commande : premier coin, autre coin, hauteur | Phase 1 : le solide est calculé par le noyau et posé comme **maillage polyface** (lu par DXF, DWG et les autres logiciels). Le B-rep lui-même sera enregistré en phase 3. |

| `cylinder` (alias CYL), `cone`, `sphere` (Dessin › Modélisation) | `center [x,y,z]`, `radius`, `height` (cône : `top`, rayon du haut, défaut 0) ; en ligne de commande : centre, rayon (nombre ou point), hauteur | Phase 3 : solides du noyau, recette enregistrée. Hauteur négative : vers le bas. |
| `extrude` (alias EXT, Dessin › Modélisation) | `handle`/`handles` (polylignes fermées, arcs compris, cercles), `height` (≠ 0) ; en ligne de commande : sélection, hauteur | Phase 3 : un solide par profil, depuis son élévation ; les profils sont effacés (comme DELOBJ par défaut). Les arcs des polylignes restent des arcs exacts. |
| `revolve` (alias REV, Dessin › Modélisation) | `handle`/`handles` (polylignes fermées, cercles), `axis [[x,y],[x,y]]` (dans le plan du profil, sans le traverser), `angle` (degrés, défaut 360, négatif : l'autre sens) ; en ligne de commande : sélection, deux points de l'axe, angle (Entrée : 360) | Phase 3 : révolution exacte du noyau ; les profils sont effacés. |
| `union`, `subtract`, `intersect` | ceux des régions (`handles` ; `from`, `remove`) | Phase 3 : sur des solides, booléen exact du noyau ; le résultat garde les propriétés du premier. Les régions sont traitées comme avant. Une intersection vide est refusée et laisse les solides. |

| `devicefit` | `{handle, to?: [x, y], height?: mm}` : déplace un appareil électrique et règle sa hauteur en une étape (poignée en façade) ; non destructif, annulable |
| `ucs` (options 3D) | `x`/`y` : `angle` (degrés, défaut 90) ; `zaxis` : `origin`, `zPoint` ; `face` : `origin`, `xPoint`, `xyPoint` (trois points de la face) | Étape B : en JSON seulement (en ligne de commande, ces options répondent encore « pas encore disponible » ; dans une façade en Filaire 2D, la vue s'en charge). |
| `workplane` | `on` : booléen | Étape B : les points des commandes de dessin sont des coordonnées du plan XY du SCU courant, et ce qu'elles tracent s'y pose. La vue 3D l'allume, le retour au plan l'éteint. Les agents MCP font `ucs` face puis `workplane {on:true}`. |
| `massprop` | celui des régions (`handles`) | Sur des solides : volume (exact, du noyau), encombrement et centre de gravité (du maillage d'affichage, à 0,5 mm près pour les faces courbes), masse à densité 1. |

## Où nous en sommes

- 21 déc. 2026 : étude validée (go), test du noyau réussi (bureau et wasm). Phase 1 : `3d-kernel`, option `3d`, commande `box`, script, ce fichier. Tests verts : noyau, `box`, traductions françaises ; clippy sans avertissement ; couches OK ; le web compile avec `--features 3d`. Rien n'est poussé.
- 21 déc. 2026 : BOX corrigé (retour de Guillaume : erreur à la hauteur). Le deuxième coin est un coin de fenêtre, Ortho ne s'y applique plus (comme RECTANG), et un coin aligné avec le premier est refusé tout de suite.
- 21 déc. 2026 (nuit) : phase 2, premier jet. Vue › Vue 3D (orbite au glisser, panoramique bouton droit ou milieu, molette, Dessus/Face/Droite/Isométrique SE, Zoom étendu, clic = sélection par la commande `select`), commande `view3d` (PNG, image MCP). Vérifié sur captures réelles de l'application et du serveur MCP sans fenêtre. Rendu sur le processeur : rapide jusqu'à quelques centaines de milliers de triangles ; le GPU viendra si besoin.
- 21 déc. 2026 (nuit, suite) : toits en 3D (pans coupés là où ils se rencontrent, pignons fermés), escaliers (volée pleine), garde-corps (poteaux et main courante). Vue 3D 2,2× plus rapide, demi-résolution pendant le mouvement.
- 21 déc. 2026 (nuit, suite) : phase 3, premier jet. CYLINDER, CONE, SPHERE, EXTRUDE ; UNION, SUBTRACT, INTERSECT sur les solides ; BOX enregistre aussi sa recette. Aller-retour DXF et DWG vérifié par un test. Coutures des surfaces rondes masquées. Vérifié visuellement (rendu CLI et application, commandes tapées à la ligne de commande).
- 22 déc. 2026 (nuit) : les solides tournés, mis à l'échelle ou en miroir restent exacts (transformation du noyau). Vérifié par test et visuellement.
- 22 déc. 2026 (nuit) : EXTRUDE prend les polylignes à arcs (arcs exacts dans le noyau).
- 22 déc. 2026 (nuit) : REVOLVE.
- 22 déc. 2026 (nuit) : fin de phase 2 : styles visuels (ombré avec arêtes, ombré, lignes cachées, filaire avec silhouettes des faces courbes) dans la fenêtre et dans `view3d` ; cube de navigation (un clic sur une face regarde ce côté). Vérifié visuellement.
- 22 déc. 2026 (nuit) : phase 4 commencée : les angles des murs sont à onglet en 3D (plus de chevauchement ni de coin vide).
- 22 déc. 2026 (nuit) : MASSPROP sur les solides.
- 22 déc. 2026 (nuit) : vue en perspective (case à cocher, paramètre `perspective` de `view3d`).
- 22 déc. 2026 : étape A de la 3D dans la fenêtre principale (demande du 22 déc. : voir le résultat en 3D directement dans la vue, comme dans les logiciels de CAO 3D). Vérifié dans l'application : passage en 3D par un coin du cube, sélection d'un mur, ligne tracée au sol en 3D et retrouvée en plan, retour au plan par la face Dessus. Limites : en 3D, pas encore d'aperçu élastique des commandes ni d'accrochage aux objets ; les points se posent sur le sol.
- 22 déc. 2026 : étape B, dessiner sur une face. Vérifié dans l'application : rectangle sur la face de côté d'une boîte puis EXTRUDE (le bloc sort perpendiculairement à la face), cercle sur le dessus puis EXTRUDE (cylindre posé dessus), LIGNE avec Clore sur la face avant (segments posés au fur et à mesure, une seule annulation pour le tout), bouton Sol, retour au plan. Limites : courbes sur un plan incliné en facettes (1/500 de leur taille) ; les commandes de modification (DÉPLACER, COPIER…) prennent en 3D des points du plan projetés au sol ; textes, cotes et hachures ne se posent pas encore sur un plan incliné (message).
- 22 déc. 2026 : aperçu en 3D : pendant une commande, ce qu'elle tracerait (élastique, rectangle, cercle…) se dessine en bleu sur le plan de travail, avec une croix au point visé. Vérifié dans l'application (CERCLE et RECTANG sur une face).
- 22 déc. 2026 : accrochage en 3D aux extrémités (coins des faces, bouts des segments) et aux milieux (des segments), selon OSMODE (F3 les coupe) ; le point accroché est ramené sur le plan de travail, un carré le signale. Vérifié : rectangle accroché aux coins exacts d'une face.
- 22 déc. 2026 : réorientation demandée : faire comme AutoCAD Architecture, pas comme SolidCraft. Le bouton « Dessiner sur une face » est retiré ; à sa place, les menus de vue et de style en haut à gauche, et la façade en Filaire 2D comme dessin 2D. Vérifié dans l'application : plan → Face → rectangles tracés sur deux murs à des profondeurs différentes (chacun posé sur le mur cliqué), Ombré avec arêtes + Isométrique SE pour observer, Dessus en ombré (vue de dessus 3D), Filaire 2D → retour au plan et au SCU général.
- 22 déc. 2026 : portes et fenêtres dessinées en 3D (cadre, vitrage, vantaux fermés), appareils électriques à leur hauteur (prises, interrupteurs, appliques, plafonniers, tableau…) ; les bandes du mur autour d'une ouverture ne tracent plus de traits sur toute la hauteur. En façade (Filaire 2D), ELECDEVICEADD et OPENINGADD posent l'objet sur le mur cliqué, à la hauteur du clic (appareil fixé à cette hauteur, fenêtre centrée dessus, porte au sol) ; le symbole en plan suit (`workplane::PLACERS`, `Session::facade_z`). Vérifié dans l'application sur un local de 8 × 6 m : façade sud lisible, applique et fenêtre posées d'un clic, vue isométrique ombrée.
- 22 déc. 2026 : poignées en façade. Une porte ou une fenêtre sélectionnée montre cinq poignées : milieu (glisse le long du mur, `grip.move`), côtés (largeur, autour du milieu), haut (hauteur, allège gardée), bas d'une fenêtre (allège, hauteur gardée) (`openingedit`) ; un appareil, une poignée (position le long du mur et hauteur, en une étape d'annulation : commande `devicefit`). Vérifié dans l'application : largeur, hauteur, glissement d'une fenêtre, déplacement d'une prise.
- 22 déc. 2026 : faux plafonds (plaque à leur hauteur), murs-rideaux (vitrage, meneaux, traverses) et chemins de câbles (à leur niveau) en 3D. Vérifié dans l'application.
- Suite : aperçu de l'objet sous le pointeur en façade ; autres accrochages ; phase 4 (vérifier sur un vrai plan, jonctions entre murs différents, métré 3D) ; accrochages 3D.
