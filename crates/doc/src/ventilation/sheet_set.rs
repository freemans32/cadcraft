//! The set of sheets of a drawing: its layouts in tab order, each with what its title block says. Nothing is kept beside the title blocks: the number, the
//! revision, the date and the scale of a sheet are cells of its code, its title is the block's.

use serde::Serialize;

use super::titleblock::{PAPERS, TitleBlockParams, titleblock_of};
use crate::{EntityKind, Handle, Layout, PageSetup};

/// A cell of the code of a sheet that says something of that sheet alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeCell {
    Number,
    Index,
    Date,
    Scale,
}

impl CodeCell {
    /// Whether `label` is the label of this cell, in French or in English.
    fn is(self, label: &str) -> bool {
        let l = label.trim().trim_end_matches(['.', ':', ' ']).to_lowercase();
        let known: &[&str] = match self {
            CodeCell::Number => {
                &["n° plan", "n° de plan", "n° du plan", "no plan", "n° feuille", "numéro", "n°", "sheet", "sheet no", "sheet number", "number"]
            }
            CodeCell::Index => &["ind", "indice", "révision", "revision", "rev"],
            CodeCell::Date => &["date"],
            CodeCell::Scale => &["échelle", "echelle", "éch", "ech", "scale"],
        };
        known.contains(&l.as_str())
    }
}

/// Other cells that change from one sheet to the next: they are not given to the others.
const OWN_LABELS: [&str; 5] = ["type", "zone", "niveau", "level", "area"];

/// Whether the cell `label` says the same on every sheet of a set (the company, the package, the phase…).
pub fn is_common_cell(label: &str) -> bool {
    let own = [CodeCell::Number, CodeCell::Index, CodeCell::Date, CodeCell::Scale].iter().any(|c| c.is(label));
    !own && !OWN_LABELS.contains(&label.trim().to_lowercase().as_str())
}

impl TitleBlockParams {
    pub fn cell(&self, cell: CodeCell) -> &str {
        self.codes.iter().find(|c| cell.is(&c.label)).map_or("", |c| c.value.trim())
    }

    /// Writes a cell; `false` when the block has none for it.
    pub fn set_cell(&mut self, cell: CodeCell, value: &str) -> bool {
        self.codes.iter_mut().find(|c| cell.is(&c.label)).map(|c| c.value = value.trim().to_string()).is_some()
    }

    /// The revision the sheet is at: its cell, else the last line of its table.
    fn revision(&self) -> &str {
        let cell = self.cell(CodeCell::Index);
        if cell.is_empty() { self.revisions.last().map_or("", |r| r.index.trim()) } else { cell }
    }

    /// Takes from `from` what the sheets of a set share; what is this sheet's stays.
    pub fn take_common(&mut self, from: &TitleBlockParams) {
        self.project.clone_from(&from.project);
        self.description.clone_from(&from.description);
        self.address.clone_from(&from.address);
        self.parties.clone_from(&from.parties);
        self.image.clone_from(&from.image);
        self.lang.clone_from(&from.lang);
        for c in self.codes.iter_mut().filter(|c| is_common_cell(&c.label)) {
            if let Some(same) = from.codes.iter().find(|f| f.label.trim().to_lowercase() == c.label.trim().to_lowercase()) {
                c.value.clone_from(&same.value);
            }
        }
    }
}

/// One sheet of the set.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sheet {
    pub layout: String,
    /// Its title block; `None`: the sheet has none, and nothing below is known but the paper and the scale of its views.
    pub title_block: Option<Handle>,
    pub number: String,
    pub title: String,
    pub index: String,
    pub date: String,
    /// The scale the title block says.
    pub scale: String,
    /// The scale of its views, the largest view first; empty when it has none or the units of the paper are not known.
    pub view_scale: String,
    /// "A3", or its sides in millimetres.
    pub paper: String,
    pub landscape: bool,
}

/// The name of the paper of `page`, or its sides.
fn paper_name(page: &PageSetup) -> String {
    let (short, long) = (page.width_mm.min(page.height_mm), page.width_mm.max(page.height_mm));
    PAPERS
        .iter()
        .find(|(_, w, h)| (w - short).abs() <= 2.0 && (h - long).abs() <= 2.0)
        .map_or_else(|| format!("{short:.0} x {long:.0} mm"), |(n, ..)| (*n).to_string())
}

/// `1:50` for a paper that shows `ratio` mm of the drawing on 1 mm.
fn scale_text(ratio: f64) -> String {
    let n = |x: f64| format!("{:.2}", x).trim_end_matches('0').trim_end_matches('.').to_string();
    if ratio < 1.0 { format!("{}:1", n(1.0 / ratio)) } else { format!("1:{}", n(ratio)) }
}

impl crate::Drawing {
    /// The sheets of the drawing, in the order of their tabs.
    pub fn sheets(&self) -> Vec<Sheet> {
        let mut layouts: Vec<&Layout> = self.layouts.iter().collect();
        layouts.sort_by_key(|l| l.tab_order);
        layouts.into_iter().map(|l| self.sheet(l)).collect()
    }

    fn sheet(&self, l: &Layout) -> Sheet {
        let found = l.entities.iter().find_map(|e| Some((e.handle, titleblock_of(e)?)));
        let paper_mm = found.as_ref().map(|(_, t)| t.units.mm_per_unit).or(l.page.paper_mm.map(|mm| if mm { 1.0 } else { 25.4 }));
        let mut sheet = Sheet {
            layout: l.name.clone(),
            view_scale: paper_mm.map_or(String::new(), |mm| self.view_scales(l, mm)),
            paper: paper_name(&l.page),
            landscape: l.page.landscape,
            ..Sheet::default()
        };
        if let Some((h, t)) = found {
            sheet.title_block = Some(h);
            sheet.number = t.cell(CodeCell::Number).to_string();
            sheet.title = t.title.trim().to_string();
            sheet.index = t.revision().to_string();
            sheet.date = t.cell(CodeCell::Date).to_string();
            sheet.scale = t.cell(CodeCell::Scale).to_string();
        }
        sheet
    }

    /// The scales of the views of `l`, once each, the largest view first; `paper_mm`: the millimetres of one unit of the paper.
    fn view_scales(&self, l: &Layout, paper_mm: f64) -> String {
        let drawing_mm = super::HvacUnits::of(self).mm_per_unit;
        let mut views: Vec<(f64, String)> = l
            .entities
            .iter()
            .filter_map(|e| match &e.kind {
                // Viewport 1 is the sheet itself.
                EntityKind::Viewport(v) if v.id != 1 && v.on => {
                    let ratio = drawing_mm / (v.scale() * paper_mm);
                    (ratio.is_finite() && ratio > 0.0).then(|| (v.width * v.height, scale_text(ratio)))
                }
                _ => None,
            })
            .collect();
        views.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut said: Vec<String> = Vec::new();
        for (_, s) in views {
            if !said.contains(&s) {
                said.push(s);
            }
        }
        // More than three scales would not be read in a cell.
        said.truncate(3);
        said.join(", ")
    }
}
