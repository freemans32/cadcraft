//! PROJECTSTEPS: how far the study of a building is, step by step: the plan, its rooms, their heating load, the networks. Each says what is there
//! and how much of it is worked out.

use cadcraft_doc::{Drawing, ahu_of, duct_of, pipe_of, space_of, wall_of};
use serde_json::{Value, json};

use super::{CommandSpec, reject_unknown_params};
use crate::{Result, Session};

const CMD: &str = "projectsteps";

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Project Steps", run)
            .params(
                "{} → {plan: {done, total} (the walls), rooms: {done, total} (the rooms drawn), ventilation: {done, total} (the air handling units and fans, done once a double-flow one has its heat recovery), load: {done, total} (the heated rooms whose heating load is worked out), \
                 network: {done, total} (the ducts and pipes that have their flow)}: how far the study is; a step with nothing to work on has a total of 0",
            )
            .noundo(),
    ]
}

/// How much of a step is done, out of what there is to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StepCount {
    pub done: usize,
    pub total: usize,
}

impl StepCount {
    fn add(&mut self, done: bool) {
        self.total += 1;
        self.done += usize::from(done);
    }

    fn json(self) -> Value {
        json!({ "done": self.done, "total": self.total })
    }
}

/// How far the study of a drawing is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProjectSteps {
    pub plan: StepCount,
    pub rooms: StepCount,
    /// The air handling units and fans: the heating load counts the heat a double-flow one recovers.
    pub air: StepCount,
    pub load: StepCount,
    pub network: StepCount,
}

pub fn project_steps(d: &Drawing) -> ProjectSteps {
    let mut s = ProjectSteps::default();
    for e in d.model.iter().filter(|e| matches!(e.kind, cadcraft_doc::EntityKind::Insert(_))) {
        if wall_of(e).is_some() {
            s.plan.add(true);
        } else if let Some(r) = space_of(e) {
            s.rooms.add(true);
            if r.options.heated {
                s.load.add(r.options.heat_w.is_some());
            }
        } else if let Some(u) = ahu_of(e) {
            s.air.add(!u.kind.recovers() || u.recovery.is_some());
        } else if let Some(p) = duct_of(e) {
            s.network.add(p.flow_m3h.is_some());
        } else if let Some(p) = pipe_of(e) {
            s.network.add(p.flow_m3h.is_some());
        }
    }
    s
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(CMD, p, &[])?;
    let st = project_steps(s.doc()?);
    Ok(json!({ "plan": st.plan.json(), "rooms": st.rooms.json(), "ventilation": st.air.json(), "load": st.load.json(), "network": st.network.json() }))
}
