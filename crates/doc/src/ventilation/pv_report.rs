//! What a photovoltaic installation adds up to: each field's peak power, area, load on what holds it and estimated yearly production, and the
//! materials (modules, rails, fixings, connectors, devices, solar cable) with their prices, as a table and an Excel workbook.

use serde::{Deserialize, Serialize};

use super::xlsx::{SheetCell, Workbook};
use super::{
    CableQuantity, CableUsage, CostLine, Costing, CountQuantity, DeviceQuantity, PvSupport, TakeoffSettings, cable_of, device_of, pv_array_of,
    usable_price,
};
use crate::Result;

/// The most a yearly yield may be, kWh per kWc (the sunniest places give about 2 000).
pub const MAX_PV_YIELD: f64 = 3000.0;
/// The hooks of a rail on a pitched roof are this far apart at most, m (an estimate: the fixing system's own rule decides).
const HOOK_SPACING_M: f64 = 1.2;

/// One field.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PvFieldQuantity {
    pub name: String,
    pub support: String,
    pub model: String,
    pub modules: u32,
    pub kwc: f64,
    /// The area of the modules, m².
    pub module_m2: f64,
    /// The area in plan the field takes up, m².
    pub plan_m2: f64,
    pub weight_kg: f64,
    pub kg_per_m2: f64,
    pub tilt_deg: f64,
    pub strings: usize,
    /// The production of a year, kWh: the peak power times the yield given; `None` without one.
    pub yearly_kwh: Option<f64>,
}

/// The quantities of the photovoltaic installation of a drawing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PvTakeoff {
    pub fields: Vec<PvFieldQuantity>,
    /// The modules by model; `power` is their peak power, kWc.
    pub modules: Vec<CountQuantity>,
    /// The length of the rails, m.
    pub rails_m: f64,
    /// Hooks, trays, mounting kits: estimated from the support, to check with the fixing system chosen.
    pub fixings: Vec<CountQuantity>,
    /// Pairs of connectors: one at each end of each string.
    pub connector_pairs: usize,
    pub devices: Vec<DeviceQuantity>,
    /// The solar (direct current) cables.
    pub cables: Vec<CableQuantity>,
    pub kwc: f64,
    pub module_m2: f64,
    pub weight_kg: f64,
    /// The yield used for the production, kWh per kWc and per year.
    pub yield_kwh_per_kwc: Option<f64>,
    pub yearly_kwh: Option<f64>,
    #[serde(default)]
    pub costing: Option<Costing>,
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn add(list: &mut Vec<CountQuantity>, name: &str, size: &str, count: usize, power: Option<f64>) {
    if count == 0 {
        return;
    }
    match list.iter_mut().find(|c| c.name == name && c.size == size) {
        Some(c) => {
            c.count += count;
            c.power = match (c.power, power) {
                (Some(a), Some(b)) => Some(a + b),
                (a, b) => a.or(b),
            };
        }
        None => list.push(CountQuantity { name: name.into(), size: size.into(), count, power, weight_kg: None }),
    }
}

impl crate::Drawing {
    /// The photovoltaic quantities of model space; `yield_kwh_per_kwc` (what a kWc gives in a year where the installation stands, from a local
    /// source the user trusts) gives the production. Nothing is fetched.
    pub fn pv_takeoff(&self, yield_kwh_per_kwc: Option<f64>) -> PvTakeoff {
        let yield_kwh_per_kwc = yield_kwh_per_kwc.filter(|y| y.is_finite() && *y > 0.0).map(|y| y.min(MAX_PV_YIELD));
        let mut t = PvTakeoff { yield_kwh_per_kwc, ..PvTakeoff::default() };
        // The micro-inverters the fields call for (they need not be drawn one by one).
        let mut micro = 0usize;
        for e in self.model.iter() {
            if let Some(p) = pv_array_of(e) {
                let c = p.count();
                t.kwc += c.kwc;
                t.module_m2 += c.module_m2;
                t.weight_kg += c.weight_kg;
                let k = p.units.mm_per_unit;
                let rails: Vec<f64> = p.rail_lines().iter().map(|r| r.a.dist(r.b) * k / 1000.0).collect();
                let rails_m: f64 = rails.iter().sum();
                t.rails_m += rails_m;
                add(&mut t.modules, &p.module.name, &format!("{:.0} Wc", p.module.power_wc), c.modules as usize, Some(c.kwc));
                let n = c.modules as usize;
                match p.support {
                    PvSupport::OnRoof => {
                        let hooks: usize = rails.iter().map(|l| (l / HOOK_SPACING_M).ceil() as usize + 1).sum();
                        add(&mut t.fixings, "Roof hook", "", hooks, None);
                    }
                    PvSupport::Ballast => add(&mut t.fixings, "Ballasted tray", "", n, None),
                    PvSupport::Integrated => add(&mut t.fixings, "Integration kit", "per module", n, None),
                    PvSupport::Ground | PvSupport::Canopy | PvSupport::Facade => add(&mut t.fixings, "Mounting structure", "per module", n, None),
                }
                if p.micro_modules > 0 {
                    // The modules plug into their micro-inverter; the micro-inverters into the trunk cable, closed at the end of each row.
                    let micros = p.micro_count();
                    micro += micros;
                    add(&mut t.fixings, "Trunk cable connector", "", micros, None);
                    add(
                        &mut t.fixings,
                        "Trunk cable end cap",
                        "",
                        p.modules().iter().map(|m| m.row).collect::<std::collections::BTreeSet<_>>().len(),
                        None,
                    );
                } else {
                    t.connector_pairs += 2 * p.strings.iter().filter(|s| !s.modules.is_empty()).count();
                }
                t.fields.push(PvFieldQuantity {
                    name: p.name.clone(),
                    support: p.support.name().to_string(),
                    model: p.module.name.clone(),
                    modules: c.modules,
                    kwc: round2(c.kwc),
                    module_m2: round2(c.module_m2),
                    plan_m2: round2(c.plan_m2),
                    weight_kg: round2(c.weight_kg),
                    kg_per_m2: round2(c.kg_per_m2),
                    tilt_deg: p.tilt_deg,
                    strings: p.strings.len(),
                    yearly_kwh: yield_kwh_per_kwc.map(|y| (c.kwc * y).round()),
                });
            } else if let Some(d) = device_of(e).filter(|d| d.kind.is_pv()) {
                let name = d.kind.name().to_string();
                match t.devices.iter_mut().find(|q| q.name == name) {
                    Some(q) => {
                        q.count += 1;
                        q.power_w += d.power_w;
                    }
                    None => t.devices.push(DeviceQuantity { name, count: 1, power_w: d.power_w, flux_lm: 0.0, outlets: 0, data_outlets: 0 }),
                }
            } else if let Some(c) = cable_of(e).filter(|c| c.usage == CableUsage::Solar) {
                let size = if c.section_mm2.is_some() { c.size_text() } else { "to size".to_string() };
                match t.cables.iter_mut().find(|q| q.size == size) {
                    Some(q) => {
                        q.count += 1;
                        q.length_m += c.length_m();
                    }
                    None => t.cables.push(CableQuantity { size, usage: c.usage.name().to_string(), count: 1, length_m: c.length_m() }),
                }
            }
        }
        // Micro-inverters drawn and micro-inverters the fields call for are the same ones: the larger count stands.
        let name = super::DeviceKind::MicroInverter.name().to_string();
        match t.devices.iter_mut().find(|q| q.name == name) {
            Some(q) => q.count = q.count.max(micro),
            None if micro > 0 => t.devices.push(DeviceQuantity { name, count: micro, power_w: 0.0, flux_lm: 0.0, outlets: 0, data_outlets: 0 }),
            None => {}
        }
        for q in &mut t.cables {
            q.length_m = round2(q.length_m);
        }
        t.fields.sort_by(|a, b| a.name.cmp(&b.name));
        t.modules.sort_by(|a, b| a.name.cmp(&b.name));
        t.devices.sort_by(|a, b| a.name.cmp(&b.name));
        t.cables.sort_by(|a, b| a.size.cmp(&b.size));
        for m in &mut t.modules {
            m.power = m.power.map(round2);
        }
        t.rails_m = round2(t.rails_m);
        t.yearly_kwh = yield_kwh_per_kwc.map(|y| (t.kwc * y).round());
        (t.kwc, t.module_m2, t.weight_kg) = (round2(t.kwc), round2(t.module_m2), round2(t.weight_kg));
        t
    }
}

impl PvTakeoff {
    /// The lines that have a price (or could have one) and what they come to. Devices and cables have the keys of the electrical quantities, so one price
    /// serves both.
    pub fn priced(&self, settings: &TakeoffSettings) -> Costing {
        let mut lines: Vec<CostLine> = Vec::new();
        let mut push = |group: &str, label: String, unit: &str, quantity: f64, key: String| {
            if quantity <= 0.0 {
                return;
            }
            let unit_price = settings.prices.get(&key).copied().and_then(usable_price);
            lines.push(CostLine {
                group: group.into(),
                label,
                unit: unit.into(),
                quantity: round2(quantity),
                key,
                unit_price,
                total: unit_price.map(|p| round2(p * quantity)),
            });
        };
        for m in &self.modules {
            let label = if m.name.contains(&m.size) { m.name.clone() } else { format!("{} {}", m.name, m.size) };
            push("PV module", label, "each", m.count as f64, format!("PV module|{}|{}", m.name, m.size));
        }
        push("PV mounting", "Rail".into(), "m", self.rails_m, "PV mounting|Rail".into());
        for f in &self.fixings {
            push("PV mounting", f.name.clone(), "each", f.count as f64, format!("PV mounting|{}", f.name));
        }
        push("PV mounting", "Connector pair".into(), "each", self.connector_pairs as f64, "PV mounting|Connector pair".into());
        for q in &self.devices {
            push("Device", q.name.clone(), "each", q.count as f64, format!("Device|{}", q.name));
        }
        for q in &self.cables {
            push("Cable", q.size.clone(), "m", q.length_m, format!("Cable|{}", q.size));
        }
        let total = round2(lines.iter().filter_map(|l| l.total).sum());
        let unpriced = lines.iter().filter(|l| l.unit_price.is_none()).count();
        Costing { lines, total, unpriced }
    }

    /// The quantities as an Excel workbook: the summary, the fields, the materials and, when there is a cost, the cost.
    pub fn to_xlsx(&self, words: super::Words) -> Result<Vec<u8>> {
        use SheetCell as C;
        let head = |cols: &[&str]| cols.iter().map(|c| C::head(*c)).collect::<Vec<_>>();
        let num = |v: f64| C::Num(round2(v));
        let mut wb = Workbook::said_by(words);
        wb.sheet(
            "Summary",
            vec![
                vec![C::head("Peak power (kWc)"), num(self.kwc)],
                vec![C::head("Module area (m²)"), num(self.module_m2)],
                vec![C::head("Weight (kg)"), num(self.weight_kg)],
                vec![C::head("Yield (kWh/kWc per year)"), C::opt(self.yield_kwh_per_kwc)],
                vec![C::head("Estimated production (kWh per year)"), C::opt(self.yearly_kwh)],
            ],
        )?;
        let mut rows = vec![head(&[
            "Field",
            "Support",
            "Module",
            "Modules",
            "Peak power (kWc)",
            "Module area (m²)",
            "Area in plan (m²)",
            "Weight (kg)",
            "Load (kg/m²)",
            "Tilt (°)",
            "Strings",
            "Estimated production (kWh per year)",
        ])];
        rows.extend(self.fields.iter().map(|f| {
            vec![
                C::text(f.name.clone()),
                C::word(f.support.clone()),
                C::text(f.model.clone()),
                C::Num(f64::from(f.modules)),
                num(f.kwc),
                num(f.module_m2),
                num(f.plan_m2),
                num(f.weight_kg),
                num(f.kg_per_m2),
                num(f.tilt_deg),
                C::Num(f.strings as f64),
                C::opt(f.yearly_kwh),
            ]
        }));
        wb.sheet("Fields", rows)?;
        let mut rows = vec![head(&["Item", "Size", "Quantity", "Unit"])];
        rows.extend(self.modules.iter().map(|m| vec![C::word(m.name.clone()), C::text(m.size.clone()), C::Num(m.count as f64), C::word("each")]));
        rows.push(vec![C::word("Rail"), C::Empty, num(self.rails_m), C::text("m")]);
        rows.extend(self.fixings.iter().map(|f| vec![C::word(f.name.clone()), C::text(f.size.clone()), C::Num(f.count as f64), C::word("each")]));
        rows.push(vec![C::word("Connector pair"), C::Empty, C::Num(self.connector_pairs as f64), C::word("each")]);
        rows.extend(self.devices.iter().map(|q| vec![C::word(q.name.clone()), C::Empty, C::Num(q.count as f64), C::word("each")]));
        rows.extend(self.cables.iter().map(|q| vec![C::word("Solar cable"), C::text(q.size.clone()), num(q.length_m), C::text("m")]));
        wb.sheet("Materials", rows)?;
        if let Some(c) = &self.costing {
            let mut rows = vec![head(&["Group", "Label", "Unit", "Quantity", "Unit price", "Total"])];
            rows.extend(c.lines.iter().map(|l| {
                vec![
                    C::word(l.group.clone()),
                    C::word(l.label.clone()),
                    C::word(l.unit.clone()),
                    num(l.quantity),
                    C::opt(l.unit_price),
                    C::opt(l.total),
                ]
            }));
            rows.push(vec![C::head("Total"), C::Empty, C::Empty, C::Empty, C::Empty, num(c.total)]);
            wb.sheet("Cost", rows)?;
        }
        wb.to_bytes()
    }
}
