//! The thread of a study at the top of the windows it goes through: Plan, Rooms, Ventilation, Heating load, Networks, Quantities. Each step says how far it is
//! and leads to its window; the first one with something left to do stands out.

use cadcraft_engine::{ProjectSteps, StepCount, project_steps};
use egui::RichText;

use crate::CadApp;
use crate::theme::Tokens;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Plan,
    Rooms,
    Air,
    Load,
    Network,
    Quantities,
}

impl Step {
    const ALL: [Step; 6] = [Step::Plan, Step::Rooms, Step::Air, Step::Load, Step::Network, Step::Quantities];

    fn count(self, s: &ProjectSteps) -> Option<StepCount> {
        match self {
            Step::Plan => Some(s.plan),
            Step::Rooms => Some(s.rooms),
            Step::Air => Some(s.air),
            Step::Load => Some(s.load),
            Step::Network => Some(s.network),
            Step::Quantities => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Step::Plan => crate::tl!("Plan"),
            Step::Rooms => crate::tl!("Rooms"),
            Step::Air => crate::tl!("Ventilation"),
            Step::Load => crate::tl!("Heating Load"),
            Step::Network => crate::tl!("Networks"),
            Step::Quantities => crate::tl!("Quantities"),
        }
    }

    fn tip(self) -> &'static str {
        match self {
            Step::Plan => crate::tl!("The walls of the drawing. With none, convert the plan."),
            Step::Rooms => crate::tl!("The rooms of the drawing: found by their names in the window of the heating load."),
            Step::Air => crate::tl!("The air handling unit, chosen before the heating load: a double-flow one gives back heat, which the load counts. Its efficiency is in its Properties."),
            Step::Load => crate::tl!("The heated rooms whose heating load is worked out."),
            Step::Network => crate::tl!("The ducts and pipes that have their flow: Size Ducts and Size Pipes give it."),
            Step::Quantities => crate::tl!("The quantities of everything drawn."),
        }
    }
}

/// How far the drawing shown is; counted again only when the drawing changed.
pub fn of(app: &CadApp, ctx: &egui::Context) -> ProjectSteps {
    let Ok(st) = app.session.state() else { return ProjectSteps::default() };
    let (id, key) = (egui::Id::unique("project_steps"), (st.uid, st.revision));
    let kept: Option<((u64, u64), ProjectSteps)> = ctx.data(|d| d.get_temp(id));
    if let Some((_, s)) = kept.filter(|k| k.0 == key) {
        return s;
    }
    let s = project_steps(&st.doc);
    ctx.data_mut(|d| d.insert_temp(id, (key, s)));
    s
}

/// The line; the step clicked, if any. `here`: the step of the window it is in.
pub fn line(ui: &mut egui::Ui, s: &ProjectSteps, here: Step) -> Option<Step> {
    let t = Tokens::get();
    let left = |c: StepCount| c.done < c.total || c.total == 0;
    let next = Step::ALL.into_iter().find(|k| *k != Step::Air && k.count(s).is_some_and(left));
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        for step in Step::ALL {
            if step != Step::Plan {
                ui.label(RichText::new(">").color(t.text_faint));
            }
            let text = match step.count(s) {
                None => step.label().to_string(),
                // A building may have none.
                Some(c) if c.total == 0 && step == Step::Air => crate::tf!("{step}: to choose", step = step.label()),
                Some(c) if c.total == 0 => crate::tf!("{step}: to do", step = step.label()),
                Some(c) if c.done == c.total => format!("{}: {}", step.label(), c.total),
                Some(c) => format!("{}: {}/{}", step.label(), c.done, c.total),
            };
            let text = RichText::new(text).small();
            let text = if next == Some(step) && step != here { text.color(t.warn) } else { text };
            if ui.selectable_label(step == here, text).on_hover_text(step.tip()).clicked() && step != here {
                clicked = Some(step);
            }
        }
    });
    ui.separator();
    clicked
}

/// Opens the window of a step.
pub fn go(app: &mut CadApp, step: Option<Step>) {
    match step {
        None => {}
        Some(Step::Plan) => crate::convertdlg::open(app),
        Some(Step::Rooms | Step::Load) => crate::heatloaddlg::open(app),
        Some(Step::Air) => air(app),
        Some(Step::Network) => crate::quantitiesdlg::show_tab(app, crate::quantitiesdlg::Tab::Losses),
        Some(Step::Quantities) => crate::quantitiesdlg::open(app),
    }
}

/// Goes to the units drawn, those whose recovery is missing first; with none, starts to put one.
fn air(app: &mut CadApp) {
    let units: Vec<_> = app.session.doc().map(|d| d.model.iter().filter_map(|e| Some((e.handle, cadcraft_doc::ahu_of(e)?))).collect()).unwrap_or_default();
    let missing = |u: &cadcraft_doc::AhuParams| u.kind.recovers() && u.recovery.is_none();
    let any = units.iter().any(|(_, u)| missing(u));
    let shown: Vec<_> = units.iter().filter(|(_, u)| !any || missing(u)).map(|(h, _)| serde_json::json!(h.hex())).collect();
    if shown.is_empty() {
        app.start("ahuadd");
    } else if let Err(e) = crate::checksdlg::select_and_go(app, shown) {
        app.session.echo(e);
    }
}
