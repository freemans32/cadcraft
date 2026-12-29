//! ETRANSMIT: the drawing and the files it needs in one zip, to be sent: the drawings and pictures it refers to, its PDF underlays, its plot style
//! tables and, when asked, its fonts, with a text that says what is inside and what is missing.
//!
//! Every file goes in one flat folder: the references of the drawing are written as file names, and those of a referenced drawing are found by their name in
//! its folder, as other programs do. The drawing itself is never changed.

use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;

use cadcraft_doc::{Drawing, EntityKind, EntityStore, TITLEBLOCK_IMAGE_PREFIX};
use serde_json::{Value, json};

use super::blocks::xref::{find_file, load::read_file};
use super::file::{io, write_noted};
use super::{CommandSpec, bad, bool_or, reject_unknown_params, str_param};
use crate::{Result, Session};

const CMD: &str = "etransmit";
/// Most files packed, and most bytes of one and of all.
const MAX_FILES: usize = 1000;
const MAX_FILE: usize = 256 << 20;
const MAX_TOTAL: usize = 1 << 30;

pub fn spec() -> CommandSpec {
    CommandSpec::new(CMD, "Package Drawing...", run)
        .menu(&["File", "Package Drawing..."])
        .params(
            "{path?: the .zip to write (without it nothing is written: the list only), format?: dwg|dxf (default: that of the file, dwg for a drawing never saved), \
             fonts?: bool (default false: put the font files in too), lang?: fr|en (the text that lists the files)} \
             → {files: [{name, kind: drawing|reference|image|pdf|plotStyle|font, bytes}], missing: [{name, why}], fonts: [name] (those the receiver needs), bytes, path?}",
        )
        .noundo()
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Drawing,
    Reference,
    Image,
    Pdf,
    PlotStyle,
    Font,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Drawing => "drawing",
            Kind::Reference => "reference",
            Kind::Image => "image",
            Kind::Pdf => "pdf",
            Kind::PlotStyle => "plotStyle",
            Kind::Font => "font",
        }
    }

    /// Whether `bytes` are a file of this kind. A drawing received from someone else can name any file of this computer as its picture: what is not
    /// one is not sent.
    fn holds(self, bytes: &[u8]) -> bool {
        match self {
            // Read as a drawing before it gets here.
            Kind::Drawing | Kind::Reference | Kind::PlotStyle => true,
            Kind::Image => super::file::image_decoder().is_some_and(|decode| std::panic::catch_unwind(|| decode(bytes).is_ok()).unwrap_or(false)),
            Kind::Pdf => bytes.get(..1024.min(bytes.len())).is_some_and(|head| head.windows(5).any(|w| w == b"%PDF-")),
            Kind::Font => bytes.starts_with(b"AutoCAD-86 "),
        }
    }
}

struct Packed {
    name: String,
    kind: Kind,
    bytes: Vec<u8>,
}

#[derive(Default)]
struct Package {
    files: Vec<Packed>,
    /// The files read, with the name each has in the zip.
    read: Vec<(PathBuf, String)>,
    missing: Vec<(String, &'static str)>,
    fonts: BTreeSet<String>,
    total: usize,
}

fn file_name(path: &str) -> &str {
    path.trim().rsplit(['/', '\\']).next().unwrap_or(path)
}

#[cfg(not(target_arch = "wasm32"))]
fn read_bytes(file: &std::path::Path) -> std::io::Result<Vec<u8>> {
    crate::capped_read::read_capped(file, MAX_FILE)
}
/// The web has no file system: `find_file` finds nothing there, so this is not reached.
#[cfg(target_arch = "wasm32")]
fn read_bytes(_file: &std::path::Path) -> std::io::Result<Vec<u8>> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// The files a drawing names: how it names them and what they are.
fn needs(d: &Drawing) -> Vec<(String, Kind)> {
    let mut out: Vec<(String, Kind)> = Vec::new();
    let mut add = |path: &str, kind: Kind| {
        if !path.trim().is_empty() && !path.starts_with(TITLEBLOCK_IMAGE_PREFIX) && !out.iter().any(|(p, k)| p == path && *k == kind) {
            out.push((path.to_string(), kind));
        }
    };
    for b in own_blocks(d) {
        if let Some(p) = &b.xref_path {
            add(p, Kind::Reference);
        }
    }
    let blocks = own_blocks(d).filter(|b| b.xref_path.is_none()).map(|b| &b.entities);
    for e in std::iter::once(&d.model).chain(d.layouts.iter().map(|l| &l.entities)).chain(blocks).flat_map(EntityStore::iter) {
        match &e.kind {
            EntityKind::Image(i) => add(&i.path, Kind::Image),
            EntityKind::PdfUnderlay(u) => add(&u.path, Kind::Pdf),
            _ => {}
        }
    }
    out
}

/// The blocks of the drawing itself, not those that came with a reference.
fn own_blocks(d: &Drawing) -> impl Iterator<Item = &std::sync::Arc<cadcraft_doc::Block>> {
    d.blocks.values().filter(|b| !b.name.contains('|'))
}

impl Package {
    fn miss(&mut self, name: &str, why: &'static str) {
        let name = file_name(name).to_string();
        if !self.missing.iter().any(|m| m.0 == name && m.1 == why) {
            self.missing.push((name, why));
        }
    }

    /// `name`, or `name-2` when another file has it, letters' case apart.
    fn free_name(&self, name: &str) -> String {
        let taken = |n: &str| self.files.iter().any(|f| f.name.to_lowercase() == n.to_lowercase());
        let (stem, ext) = name.rsplit_once('.').map_or((name, String::new()), |(s, e)| (s, format!(".{e}")));
        std::iter::once(name.to_string()).chain((2..).map(|k| format!("{stem}-{k}{ext}"))).find(|n| !taken(n)).unwrap_or_default()
    }

    fn put(&mut self, name: &str, kind: Kind, bytes: Vec<u8>) -> Option<String> {
        if self.files.len() >= MAX_FILES || bytes.len() > MAX_FILE || self.total + bytes.len() > MAX_TOTAL {
            self.miss(name, "it is too large to be packed");
            return None;
        }
        let name = self.free_name(name);
        self.total += bytes.len();
        self.files.push(Packed { name: name.clone(), kind, bytes });
        Some(name)
    }

    /// Packs the file a drawing at `host` names `path`; its name in the zip, and the drawing to look into when it is one.
    fn take(&mut self, path: &str, kind: Kind, host: Option<&str>) -> Option<(String, Option<(Drawing, PathBuf)>)> {
        let Some(file) = find_file(path, host) else {
            self.miss(path, "the file was not found");
            return None;
        };
        if let Some((_, name)) = self.read.iter().find(|r| r.0 == file) {
            return Some((name.clone(), None));
        }
        let inside = if kind == Kind::Reference {
            match read_file(&file) {
                Ok((d, ..)) => Some((d, file.clone())),
                Err(_) => {
                    self.miss(path, "it could not be read as a drawing");
                    return None;
                }
            }
        } else {
            None
        };
        let bytes = match read_bytes(&file) {
            Ok(b) => b,
            Err(_) => {
                self.miss(path, "the file could not be read");
                return None;
            }
        };
        if !kind.holds(&bytes) {
            self.miss(path, "it is not a file of the kind the drawing says");
            return None;
        }
        let name = self.put(&file.file_name().map_or_else(|| file_name(path).to_string(), |n| n.to_string_lossy().into_owned()), kind, bytes)?;
        self.read.push((file, name.clone()));
        Some((name, inside))
    }

    /// The fonts of the text styles of `d`; their files too when `pack`.
    fn take_fonts(&mut self, d: &Drawing, host: Option<&str>, pack: bool) {
        for style in d.text_styles.iter().filter(|s| !s.name.contains('|')) {
            for font in [&style.font, &style.big_font] {
                let font = font.trim();
                let own = font.is_empty() || font.eq_ignore_ascii_case(cadcraft_fonts::BUILTIN_FONT);
                if own || !self.fonts.insert(font.to_string()) || !pack {
                    continue;
                }
                if let Some(face) = cadcraft_fonts::ttf::find(font) {
                    let bytes = face.data().0;
                    let ext = match bytes.get(..4) {
                        Some(b"OTTO") => "otf",
                        Some(b"ttcf") => "ttc",
                        _ => "ttf",
                    };
                    let stem = file_name(font).rsplit_once('.').map_or(file_name(font), |s| s.0);
                    self.put(&format!("{stem}.{ext}"), Kind::Font, bytes.to_vec());
                } else {
                    // A stroke font is packed when its file is beside the drawing.
                    let named = if font.contains('.') { font.to_string() } else { format!("{font}.shx") };
                    self.take(&named, Kind::Font, host);
                }
            }
        }
    }

    /// The plot style tables the pages of `d` print with. The built-in ones are in the program.
    fn take_plot_styles(&mut self, d: &Drawing) {
        let named: BTreeSet<&str> = d.model_page.iter().chain(d.layouts.iter().map(|l| &l.page)).map(|p| p.plot_style_table.trim()).collect();
        for name in named.into_iter().filter(|n| !n.is_empty() && !n.eq_ignore_ascii_case("none")) {
            match cadcraft_doc::plot_style_table(d, name) {
                Some(t) if d.plot_style_tables.iter().any(|own| own.name.eq_ignore_ascii_case(&t.name)) => {
                    self.put(&format!("{}.json", file_name(name)), Kind::PlotStyle, t.to_file_text().into_bytes());
                }
                Some(_) => {}
                None => self.miss(name, "the drawing does not hold this plot style table"),
            }
        }
    }
}

/// `d` with its references named as in the zip.
fn renamed(d: &Drawing, names: &[(String, Kind, String)]) -> Drawing {
    let mut d = d.clone();
    let new = |path: &str, kind: Kind| names.iter().find(|n| n.0 == path && n.1 == kind).map(|n| n.2.clone());
    let change = |st: &mut EntityStore| {
        st.modify_each(
            |e| match &e.kind {
                EntityKind::Image(i) => new(&i.path, Kind::Image),
                EntityKind::PdfUnderlay(u) => new(&u.path, Kind::Pdf),
                _ => None,
            },
            |e, name| match &mut e.kind {
                EntityKind::Image(i) => i.path = name,
                EntityKind::PdfUnderlay(u) => u.path = name,
                _ => {}
            },
        );
    };
    change(&mut d.model);
    d.layouts.iter_mut().for_each(|l| change(&mut l.entities));
    for b in d.blocks.values_mut().filter(|b| !b.name.contains('|')) {
        let b = std::sync::Arc::make_mut(b);
        if let Some(n) = b.xref_path.as_deref().and_then(|p| new(p, Kind::Reference)) {
            b.xref_path = Some(n);
        } else if b.xref_path.is_none() {
            change(&mut b.entities);
        }
    }
    d
}

/// The text packed with the files. File names only: where they were on this computer is not the receiver's business.
fn contents(pack: &Package, french: bool) -> String {
    let say = |en: &'static str, fr: &'static str| if french { fr } else { en };
    let kind = |k: Kind| match k {
        Kind::Drawing => say("drawing", "dessin"),
        Kind::Reference => say("referenced drawing", "dessin en référence"),
        Kind::Image => say("picture", "image"),
        Kind::Pdf => say("PDF underlay", "fond de plan PDF"),
        Kind::PlotStyle => say("plot style table", "table de styles de tracé"),
        Kind::Font => say("font", "police"),
    };
    let mut t = format!(
        "{}\r\n",
        say(
            "Extract every file into the same folder, then open the drawing.",
            "Extraire tous les fichiers dans un même dossier, puis ouvrir le dessin."
        )
    );
    t.push_str(&format!("\r\n{}\r\n", say("Files", "Fichiers")));
    for f in &pack.files {
        t.push_str(&format!("- {} ({}, {} Ko)\r\n", f.name, kind(f.kind), f.bytes.len().div_ceil(1024)));
    }
    if !pack.missing.is_empty() {
        t.push_str(&format!("\r\n{}\r\n", say("Missing", "Manquants")));
        for (name, _) in &pack.missing {
            t.push_str(&format!("- {name}\r\n"));
        }
    }
    if !pack.fonts.is_empty() {
        t.push_str(&format!("\r\n{}\r\n", say("Fonts used", "Polices utilisées")));
        for f in &pack.fonts {
            t.push_str(&format!("- {f}\r\n"));
        }
    }
    if french { t } else { t.replace(" Ko)", " KB)") }
}

/// The name of the drawing in the zip.
fn drawing_name(s: &Session, p: &Value) -> Result<String> {
    let st = s.state()?;
    let given = st.path.as_deref().map_or(st.title.as_str(), file_name);
    let (stem, ext) = given.rsplit_once('.').filter(|(a, _)| !a.is_empty()).unwrap_or((given, ""));
    let format = match str_param(p, "format").map(|f| f.trim().trim_start_matches('.').to_ascii_lowercase()) {
        Some(f) if f == "dwg" || f == "dxf" => f,
        Some(_) => return Err(bad(CMD, "`format` is dwg or dxf")),
        None if ext.eq_ignore_ascii_case("dxf") => "dxf".into(),
        None => "dwg".into(),
    };
    Ok(format!("{stem}.{format}"))
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(CMD, p, &["path", "format", "fonts", "lang"])?;
    let (name, fonts) = (drawing_name(s, p)?, bool_or(p, "fonts", false));
    let host = s.state()?.path.clone();
    let d = s.doc()?.clone();
    // The drawing keeps the first place and its own name.
    let mut pack = Package { files: vec![Packed { name: name.clone(), kind: Kind::Drawing, bytes: Vec::new() }], ..Package::default() };
    let mut names = Vec::new();
    let mut inside = VecDeque::new();
    for (path, kind) in needs(&d) {
        if let Some((n, more)) = pack.take(&path, kind, host.as_deref()) {
            names.push((path, kind, n));
            inside.extend(more);
        }
    }
    pack.take_plot_styles(&d);
    pack.take_fonts(&d, host.as_deref(), fonts);
    // What the referenced drawings refer to in turn: their files are packed as they are, so a file must keep its name to be found.
    while let Some((d, file)) = inside.pop_front() {
        let host = file.to_string_lossy().into_owned();
        for (path, kind) in needs(&d) {
            if let Some((n, more)) = pack.take(&path, kind, Some(&host)) {
                if !n.eq_ignore_ascii_case(file_name(&path)) {
                    pack.miss(&path, "another file has its name: the referenced drawing will not find it");
                }
                inside.extend(more);
            }
        }
        pack.take_fonts(&d, Some(&host), fonts);
    }
    let hooks = io().ok_or_else(|| bad(CMD, "this build cannot write drawings"))?;
    let (bytes, notes) = write_noted(hooks, &renamed(&d, &names), &name, super::file::ImageOptions::default()).map_err(|e| bad(CMD, e))?;
    if let Some(first) = pack.files.first_mut() {
        first.bytes = bytes;
    }
    let french = str_param(p, "lang").is_some_and(|l| l.eq_ignore_ascii_case("fr"));
    let files: Vec<Value> = pack.files.iter().map(|f| json!({ "name": f.name, "kind": f.kind.name(), "bytes": f.bytes.len() })).collect();
    let missing: Vec<Value> = pack.missing.iter().map(|(name, why)| json!({ "name": name, "why": why })).collect();
    let mut out = json!({ "files": files, "missing": missing, "fonts": pack.fonts });
    if let Some(path) = str_param(p, "path").map(str::trim).filter(|x| !x.is_empty()) {
        let text = contents(&pack, french);
        let list = pack.free_name(if french { "contenu.txt" } else { "contents.txt" });
        let mut parts: Vec<(String, Vec<u8>)> = pack.files.into_iter().map(|f| (f.name, f.bytes)).collect();
        parts.push((list, text.into_bytes()));
        let zip = cadcraft_doc::stored_zip(&parts).map_err(|e| bad(CMD, e.to_string()))?;
        let path = if path.to_lowercase().ends_with(".zip") { path.to_string() } else { format!("{path}.zip") };
        super::exchange::write_file(CMD, &path, &zip)?;
        out["bytes"] = json!(zip.len());
        out["path"] = json!(path);
    }
    super::file::report_notes(s, &mut out, notes);
    Ok(out)
}
