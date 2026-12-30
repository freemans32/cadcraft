<p align="center"><img src="assets/app-icon-3d/hicolor/128.png" width="112" alt="Icon of CADCraft 3D: a small building over its plan"></p>

<h1 align="center">CADCraft 3D</h1>

<p align="center">
  <b>From the plan you receive to the building and its services, in 2D and 3D.</b><br>
  Free, in Rust, on Windows, macOS, Linux and in the browser. <a href="#en-français">En français plus bas.</a>
</p>

![A small office building seen in 3D with its roof off: walls, windows, air handling unit, blue supply ducts, pink extract ducts and ceiling units](docs/images-3d/building.png)

<p align="center">
  <a href="docs/video-3d/cadcraft-3d-en.mp4"><img src="docs/images-3d/video-en.jpg" width="640" alt="Watch the 90-second film: an office building from its plan to 3D"></a><br>
  <a href="docs/video-3d/cadcraft-3d-en.mp4">Watch the film (90 s, English)</a> · <a href="docs/video-3d/cadcraft-3d-fr.mp4">en français</a>
</p>

| | |
|---|---|
| ![The whole office building in 3D, stairs and car park](docs/images-3d/building-3d.jpg) | ![The roof: air handling unit, ducts, outdoor units and solar panels](docs/images-3d/roof.jpg) |
| ![A section through both floors, with the risers](docs/images-3d/section.jpg) | ![A house with its pergola, solar panels and outdoor units](docs/images-3d/house.jpg) |
| ![The plan of the same house](docs/images-3d/house-plan.jpg) | |

> [!NOTE]
> **An independent fork.** CADCraft 3D is based on [CADCraft](https://github.com/storytold/cadcraft) by the ArtCraft team, whose work is the foundation of
> everything here. It is not made, supported or endorsed by them: please [report problems of this version here](https://github.com/freemans32/cadcraft/issues), not there.

## What it adds to CADCraft

- **3D in the drawing window.** Walls, openings, slabs, roofs, furniture, equipment, ducts, pipes, cable trays and their supports show where the plan puts
  them. Turn, cut, look from a side, draw on a façade.
- **Plan conversion (beta).** It is still far from complete: check and correct its result. A received DWG or DXF made of plain lines becomes walls with their layers, doors, windows, rooms, equipment and networks.
- **Architecture**: walls by composition, openings, slabs, roofs, stairs, storeys, room schedules.
- **Building services**: heating, ventilation and air conditioning, plumbing, electricity, control, photovoltaics; heating and cooling loads, duct and pipe
  sizing, noise, clash detection, quantities.
- **IFC export**, on top of CADCraft's own DWG, DXF, PDF, SVG and PNG.
- **Driven by agents** over MCP and from the command line, 3D included.

Calculations help you design; they replace neither an engineer's study nor the standards that apply to your project.

## Tutorials

Two step-by-step pages, in English and French, that work offline: [a project from scratch](docs/tutoriels-3d/tuto-projet-de-zero.html) and
[converting a received plan](docs/tutoriels-3d/tuto-convertir-un-plan.html), with [its practice drawing](docs/tutoriels-3d/plan-a-convertir.dwg). Download the
folder and open a page in your browser.

The building rules, sizing methods and drawing habits followed here are mostly French ones: check them against your own.

## Install

The packages are on the [releases page](https://github.com/freemans32/cadcraft/releases). They are not signed with a paid certificate, so Windows and macOS
ask for a confirmation the first time. The current release holds the Linux, Windows and macOS (Intel) packages; the one for Apple chips will follow.

| System | File | How |
|---|---|---|
| Windows 10, 11 | `…-windows-x64.msi` or `…-portable.zip` | Open the `.msi` (no administrator needed), or unzip and start `cadcraft.exe`. SmartScreen: *More info*, then *Run anyway*. |
| macOS 11 and later | `…-macos-aarch64.dmg` (Apple chips) or `…-macos-x86_64.dmg` (Intel) | Drag to Applications. The first start is refused: *System Settings › Privacy & Security › Open Anyway*. |
| Any Linux | `….AppImage` | `chmod +x`, then start it. |
| Any Linux, sandboxed | `….flatpak` | `flatpak install --user ./cadcraft-3d-….flatpak` |
| Debian, Ubuntu, Mint | `….deb` | `sudo apt install ./cadcraft-3d-….deb` |
| Fedora, openSUSE | `….rpm` | `sudo dnf install ./cadcraft-3d-….rpm` |
| Arch, Manjaro, CachyOS | `….pkg.tar.zst` | `sudo pacman -U cadcraft-3d-….pkg.tar.zst` |

It installs beside the official CADCraft, with its own settings.

From source, with a recent stable Rust: `cargo run --release -p cadcraft --features 3d`.

## En français

**Du plan reçu au bâtiment et à ses lots techniques, en 2D et en 3D.** CADCraft 3D est un fork indépendant de
[CADCraft](https://github.com/storytold/cadcraft), réalisé par l'équipe ArtCraft, dont le travail est la base de tout ce qui est ici. Il n'est ni réalisé, ni
assisté, ni approuvé par elle : [signalez les problèmes de cette version ici](https://github.com/freemans32/cadcraft/issues), pas là-bas.

[Voir le film (90 s, en français)](docs/video-3d/cadcraft-3d-fr.mp4).

- **La 3D dans la fenêtre de dessin** : murs, ouvertures, dalles, toits, mobilier, appareils, gaines, tuyaux, chemins de câbles et leurs supports, à leur place.
- **La conversion de plan (bêta)** : elle a encore une grande marge de progression, relisez et corrigez son résultat. Un DWG ou un DXF reçu, fait de simples traits, devient des murs avec leurs couches, des portes, des fenêtres, des locaux, des
  appareils et des réseaux.
- **L'architecture** : murs par composition, menuiseries, dalles, toits, escaliers, niveaux, tableaux des locaux.
- **Les lots techniques** : CVC, plomberie, électricité, régulation, photovoltaïque ; bilans thermiques, dimensionnement des gaines et des tuyaux, bruit,
  conflits, métré.
- **L'export IFC**, en plus des DWG, DXF, PDF, SVG et PNG de CADCraft.

Deux [tutoriels](docs/tutoriels-3d) pas à pas, en français et en anglais : un projet de zéro, et la conversion d'un plan reçu. Les règles, les méthodes de
dimensionnement et les habitudes de dessin suivies ici sont surtout françaises.

Les calculs aident à concevoir ; ils ne remplacent ni l'étude d'un bureau d'études ni les normes applicables à votre projet.

Les paquets sont sur la [page des versions](https://github.com/freemans32/cadcraft/releases) ; le tableau ci-dessus dit lequel prendre. Ils ne sont pas signés
par un certificat payant : Windows (*Informations complémentaires*, puis *Exécuter quand même*) et macOS (*Réglages Système › Confidentialité et sécurité ›
Ouvrir quand même*) demandent une confirmation la première fois. La version actuelle contient les paquets Linux, Windows et macOS (Intel) ; celui des puces Apple suivra.

## Thanks

To the ArtCraft team, and to the authors of the 187 pull requests of CADCraft that this fork carries ahead of the original: the list is in
[`perso/pr-integrees.tsv`](perso/pr-integrees.tsv).

## Under the hood

The 3D kernel is [solidcore](https://github.com/tangency-labs/solidcore) (Apache-2.0). Everything 3D is behind the Cargo feature `3d`;
[`FORK-3D.md`](FORK-3D.md) lists what differs from CADCraft and why, [`FORK.md`](FORK.md) the rest of the fork (both in French), and
[`docs/`](docs) is CADCraft's own documentation.

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option, like CADCraft; third-party notices are in [`NOTICE`](NOTICE). The ArtCraft name and logos
are trademarks of the ArtCraft team and are not part of this fork. Not affiliated with Autodesk, Inc.
