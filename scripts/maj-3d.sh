#!/usr/bin/env bash
# maj-3d.sh : met à jour, compile et installe « CADCraft 3D » (branche perso-3d : perso + 3D).
#
# Ne force jamais rien : pas de reset, pas de checkout --force, pas de push. La branche perso-3d
# reçoit origin/perso par une fusion ordinaire ; en cas de conflit, la fusion est annulée et la
# liste des fichiers est affichée (voir FORK-3D.md, « Mise à jour »). CADCraft officiel et
# CADCraft Perso ne sont pas touchés.
#
# Usage (depuis le worktree perso-3d) :
#   scripts/maj-3d.sh               fusion d'origin/perso + compilation + installation
#   scripts/maj-3d.sh --sans-maj    compilation + installation, sans fusion
#   scripts/maj-3d.sh --tests       fusion + tests 3D (noyau, commandes, traductions), sans installer
#   scripts/maj-3d.sh --noyau REV   passe solidcore au commit REV et lance ses tests (rien n'est commité)
#   scripts/maj-3d.sh --aide        affiche cette aide

set -euo pipefail

ICI="$(cd "$(dirname "$0")/.." && pwd)"
BRANCHE=perso-3d
# Hors NTFS : rustc y perd ses fichiers temporaires.
export CARGO_TARGET_DIR="$HOME/.cache/cadcraft-3d-target"
export CARGO_INCREMENTAL=0
DEST="$HOME/.local/bin/cadcraft-3d"
LANCEUR="$HOME/.local/share/applications/cadcraft-3d.desktop"
# Réglages, fenêtres et instance unique à part de CADCraft Perso.
REGLAGES="$HOME/.config/cadcraft-3d"
NOYAU_TOML="$ICI/crates/3d-kernel/Cargo.toml"

msg() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
erreur() { printf '\033[1;31mErreur :\033[0m %s\n' "$*" >&2; exit 1; }

MODE=tout
REV=""
case "${1:-}" in
    "") ;;
    --sans-maj) MODE=installer ;;
    --tests) MODE=tests ;;
    --noyau) MODE=noyau; REV="${2:-}"; [[ "$REV" =~ ^[0-9a-f]{40}$ ]] || erreur "--noyau attend un commit complet (40 caractères hexadécimaux)." ;;
    --aide | -h | --help) sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) erreur "option inconnue : $1 (voir --aide)" ;;
esac

cd "$ICI"
[ "$(git branch --show-current)" = "$BRANCHE" ] || erreur "ce dossier n'est pas sur la branche $BRANCHE."
[ -z "$(git status --porcelain --untracked-files=no)" ] || erreur "des modifications ne sont pas commitées : commite-les ou mets-les de côté d'abord."

tests_3d() {
    msg "Tests 3D : noyau, commande BOX, traductions"
    cargo test -p cadcraft-3d-kernel
    cargo test -p cadcraft-engine --features 3d --lib solid3d
    cargo test -p cadcraft-ui-egui --features cadcraft-engine/3d --lib french_
}

if [ "$MODE" = noyau ]; then
    ANCIEN="$(grep -o 'rev = "[0-9a-f]*"' "$NOYAU_TOML" | head -1 | cut -d'"' -f2)"
    msg "solidcore : $ANCIEN -> $REV"
    sed -i "s/rev = \"$ANCIEN\"/rev = \"$REV\"/g" "$NOYAU_TOML"
    if cargo update -p solidcore-ops -p solidcore-tess && cargo test -p cadcraft-3d-kernel && cargo test -p cadcraft-engine --features 3d --lib solid3d; then
        msg "Tests réussis. Relis puis commite : git diff -- crates/3d-kernel/Cargo.toml Cargo.lock"
        exit 0
    fi
    git checkout -- "$NOYAU_TOML" Cargo.lock
    erreur "les tests ont échoué avec $REV : solidcore reste à $ANCIEN."
fi

if [ "$MODE" != installer ]; then
    msg "Récupération d'origin/perso"
    git fetch --quiet origin perso || erreur "impossible de joindre le fork."
    if ! git merge --no-edit origin/perso; then
        CONFLITS="$(git diff --name-only --diff-filter=U)"
        git merge --abort
        erreur "conflit en fusionnant origin/perso dans $BRANCHE, fusion annulée. Fichiers :
$CONFLITS
Voir FORK-3D.md : seuls les points d'accroche listés devraient y figurer."
    fi
fi

if [ "$MODE" = tests ]; then
    tests_3d
    msg "Tests 3D réussis."
    exit 0
fi

msg "Compilation de CADCraft 3D (release)"
export CADCRAFT_COMMIT="3d $(git rev-parse --short HEAD)"
cargo build --release -p cadcraft --features 3d || erreur "la compilation a échoué : rien n'a été installé."

BINAIRE="$CARGO_TARGET_DIR/release/cadcraft"
[ -x "$BINAIRE" ] || erreur "binaire introuvable : $BINAIRE"
mkdir -p "$(dirname "$DEST")" "$(dirname "$LANCEUR")" "$REGLAGES"
cp "$BINAIRE" "$DEST.nouveau"
chmod 755 "$DEST.nouveau"
mv -f "$DEST.nouveau" "$DEST"

cat > "$LANCEUR" <<EOF
[Desktop Entry]
Type=Application
Name=CADCraft 3D
GenericName=Dessin assisté par ordinateur
Comment=CADCraft Perso avec la 3D (branche perso-3d du fork, noyau solidcore)
Exec=env CADCRAFT_CONFIG_DIR=$REGLAGES $DEST %F
TryExec=$DEST
Icon=$ICI/assets/app-icon-3d/hicolor/256.png
Terminal=false
StartupNotify=true
StartupWMClass=io.github.freemans32.cadcraft3d
Categories=Graphics;Engineering;VectorGraphics;
MimeType=image/vnd.dxf;image/vnd.dwg;application/x-dxf;application/acad;
Keywords=cad;dao;dxf;dwg;3d;solide;
EOF
update-desktop-database "$(dirname "$LANCEUR")" 2>/dev/null || true

msg "CADCraft 3D est à jour ($BRANCHE @ $(git rev-parse --short HEAD)). Réglages : $REGLAGES"
