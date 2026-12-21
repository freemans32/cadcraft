# FORK-3D : la branche `perso-3d` (CADCraft 3D)

`perso-3d` = `perso` + la 3D. Elle n'est **jamais** fusionnée dans `perso` ni proposée upstream sans l'accord explicite de Guillaume. Les règles de `FORK.md` s'appliquent ; ce fichier ajoute celles de la 3D. L'étude et les décisions : `ETUDE-3D.md`.

## Principe : deux sources mises à jour séparément, sans conflit

- **CADCraft** arrive par `perso` : `scripts/maj-3d.sh` fusionne `origin/perso` dans `perso-3d` (fusion ordinaire, jamais de force ni de réécriture d'historique). Toute la 3D est dans des fichiers **nouveaux**, que `perso` ne touche pas ; les fichiers existants n'ont que les points d'accroche ci-dessous.
- **Le noyau** (`solidcore`, de SolidCraft, Apache-2.0) est une dépendance git épinglée, nommée **uniquement** dans `crates/3d-kernel`. Le changer : `scripts/maj-3d.sh --noyau <commit>` (lance ses tests, ne commite rien). Aucun code de SolidCraft n'est copié ; son nom, son logo et ses icônes (LICENSE-BRAND) ne sont jamais repris.

## Points d'accroche dans les fichiers existants (à garder minimaux)

| Fichier | Ajout | Si conflit à la fusion |
|---|---|---|
| `crates/engine/src/cmd.rs` | `#[cfg(feature = "3d")] mod solid3d;` après `mod section;` et `v.extend(solid3d::specs());` après `lisp::specs()` | Reprendre la version de `perso`, remettre les 4 lignes |
| `crates/engine/Cargo.toml` | dépendance optionnelle `cadcraft-3d-kernel`, section `[features]` avec `3d` | Idem |
| `apps/cadcraft/Cargo.toml`, `apps/cadcraft-cli/Cargo.toml`, `apps/cadcraft-web/Cargo.toml` | `[features] 3d = ["cadcraft-engine/3d"]` en fin de fichier | Idem (si l'upstream crée un jour sa propre section `[features]`, y ajouter la ligne `3d`) |
| `xtask/src/layers.rs` | `("3d-kernel", Class::Layer(0))` dans `TABLE` | Idem |
| `crates/engine/src/file_access/commands.rs` | `box`, `view3d` en fin de `NO_FILES`, sous `#[cfg(feature = "3d")]` (commandes autorisées aux agents) | Idem |
| `crates/ui-egui/src/lib.rs`, `menus.rs`, `dialogs.rs` | `mod view3d;`, l'entrée `ui.view3d` (Vue › Vue 3D) dans `UI_COMMANDS`, son aiguillage dans `route_ui_subsystems`, le dialogue `"view3d"` : chacun sous `#[cfg(feature = "3d")]`, à côté de `spacemouse` | Idem |
| `crates/ui-egui/Cargo.toml` | dépendance optionnelle `cadcraft-3d-render`, `[features] 3d` | Idem |
| `crates/mcp/src/tools.rs` | l'outil `execute` rend une image quand la commande répond `pngBase64` (VIEW3D) | Idem |
| `crates/ui-egui/src/i18n/zh.tsv` | « 3D View » (le test des menus chinois l'exige) | Garder les deux côtés |
| `crates/ui-egui/src/i18n/fr.tsv` | les messages des commandes 3D, en fin de fichier | Garder les deux côtés |
| `Cargo.lock` | les paquets de solidcore (ajouts seulement) | `cargo update -p cadcraft-3d-kernel` régénère |

## Fichiers propres à la 3D (nouveaux, sans conflit possible)

- `crates/3d-kernel/` : l'enveloppe du noyau (`Solid` : boîte, booléens, volume, maillage). Couche L0, sans egui ni wgpu.
- `crates/3d-render/` (couche L3, sans egui ni wgpu) : la scène 3D du dessin et son rendu logiciel (tampon de profondeur, image de sélection). Objets 3D tels quels ; objets 2D à leur élévation, leur épaisseur extrudée ; objets métier en volumes, aux dimensions de l'export IFC (murs percés de leurs ouvertures, dalles, poteaux, poutres, gaines, tuyaux, équipements, CTA, bouches, mobilier, sanitaires), en lisant seulement les accesseurs publics de `doc`.
- `crates/ui-egui/src/view3d.rs` : la fenêtre Vue › Vue 3D.
- `crates/engine/src/cmd/solid3d.rs` : les commandes 3D. Elles sont dans `engine` (fichier nouveau) plutôt que dans une crate `3d-engine` : une crate au-dessus d'`engine` demanderait un mécanisme d'enregistrement dans le cœur, donc plus de points d'accroche. Toute commande est disponible en ligne de commande, en script et par MCP (`execute`, `list_commands`).
- `licenses/solidcore/NOTICE` : la mention de solidcore et de NVIDIA (USD BRep / SMLib), obligatoire avec les binaires.
- `scripts/maj-3d.sh`, `FORK-3D.md`, `ETUDE-3D.md`.

## Construire et installer

- Bureau : `scripts/maj-3d.sh` installe `~/.local/bin/cadcraft-3d` et le lanceur « CADCraft 3D », avec ses réglages dans `~/.config/cadcraft-3d` (`CADCRAFT_CONFIG_DIR`), à côté de l'officiel et de CADCraft Perso.
- À la main : `CARGO_TARGET_DIR=~/.cache/cadcraft-3d-target cargo build --release -p cadcraft --features 3d`.
- Web : `CARGO_TARGET_DIR=~/.cache/cadcraft-3d-web-target`, `trunk build --release --features 3d` dans `apps/cadcraft-web` (pas encore publié : `cadcraft-web-maj` reste sur `perso`).
- Sans `--features 3d`, la branche compile exactement le CADCraft de `perso` (le noyau n'est pas compilé).

## Commandes 3D

| Commande | Paramètres | État |
|---|---|---|
| `view3d` | `yaw`, `pitch` (degrés), `width`, `height` (pixels), `background` : dark/white | Phase 2 : le modèle en 3D en PNG ; par MCP, `execute` le rend comme image. |
| `box` (Dessin › Modélisation › Pavé, palette Modélisation) | `corner [x,y,z]`, `length`, `width`, `height` (mm, > 0) ; en ligne de commande : premier coin, autre coin, hauteur | Phase 1 : le solide est calculé par le noyau et posé comme **maillage polyface** (lu par DXF, DWG et les autres logiciels). Le B-rep lui-même sera enregistré en phase 3. |

## Où nous en sommes

- 21 déc. 2026 : étude validée (go), test du noyau réussi (bureau et wasm). Phase 1 : `3d-kernel`, option `3d`, commande `box`, script, ce fichier. Tests verts : noyau, `box`, traductions françaises ; clippy sans avertissement ; couches OK ; le web compile avec `--features 3d`. Rien n'est poussé.
- 21 déc. 2026 : BOX corrigé (retour de Guillaume : erreur à la hauteur). Le deuxième coin est un coin de fenêtre, Ortho ne s'y applique plus (comme RECTANG), et un coin aligné avec le premier est refusé tout de suite.
- 21 déc. 2026 (nuit) : phase 2, premier jet. Vue › Vue 3D (orbite au glisser, panoramique bouton droit ou milieu, molette, Dessus/Face/Droite/Isométrique SE, Zoom étendu, clic = sélection par la commande `select`), commande `view3d` (PNG, image MCP). Vérifié sur captures réelles de l'application et du serveur MCP sans fenêtre. Rendu sur le processeur : rapide jusqu'à quelques centaines de milliers de triangles ; le GPU viendra si besoin.
- 21 déc. 2026 (nuit, suite) : toits en 3D (pans coupés là où ils se rencontrent, pignons fermés), escaliers (volée pleine), garde-corps (poteaux et main courante). Vue 3D 2,2× plus rapide, demi-résolution pendant le mouvement.
- Suite : fin de phase 2 (ViewCube, styles filaire/ombré), puis phase 3 (solides enregistrés dans le DXF/DWG).
