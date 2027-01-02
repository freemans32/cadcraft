//! The check of the photovoltaic strings against their inverters: the voltage of each string at the coldest under the inverter's highest, its working
//! voltage within the tracking range from the hottest to the coldest, the current of the strings of one input under what it takes, the power of the
//! modules against the inverter's, strings of one input alike, and the voltage drop of each string's cable.
//!
//! The working voltage changes with the temperature as the open-circuit voltage does (the data sheets give only that coefficient). The temperatures and
//! the drop limit are the user's: check them in the guide in force. The software helps the calculation; it does not declare an installation compliant.

use std::collections::BTreeMap;

use cadcraft_hvac as calc;

use super::{CableUsage, DeviceKind, DeviceParams, PvArrayParams, PvInput, cable_of, device_of, pv_array_of};

/// The temperatures and the limit of a check.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PvCheckOptions {
    /// The lowest air temperature of the site, °C: the cells are as cold at dawn.
    pub t_min_c: f64,
    /// The highest temperature of the cells, °C.
    pub t_cell_max_c: f64,
    /// The highest voltage drop of a string's cable, percent of its working voltage.
    pub max_drop_pct: f64,
}

impl Default for PvCheckOptions {
    fn default() -> Self {
        PvCheckOptions { t_min_c: -10.0, t_cell_max_c: 70.0, max_drop_pct: 1.0 }
    }
}

/// The modules' power over the inverter's within which nothing is said.
pub const PV_RATIO_RANGE: (f64, f64) = (0.8, 1.3);

/// A string, worked out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PvStringReport {
    pub field: String,
    pub name: String,
    pub circuit: String,
    pub inverter: String,
    pub mppt: u32,
    pub modules: u32,
    pub wc: f64,
    /// The open-circuit voltage at the coldest, the working voltage at the hottest and at the coldest, V.
    pub voc_cold_v: f64,
    pub vmp_hot_v: f64,
    pub vmp_cold_v: f64,
    /// The short-circuit current of the string at the hottest, A.
    pub isc_hot_a: f64,
    /// The length of its cable's conductors, out and back, m, and its smallest section, mm², when it has one.
    pub cable_m: Option<f64>,
    pub section_mm2: Option<f64>,
    pub drop_pct: Option<f64>,
    /// What is wrong, each a sentence to translate.
    pub problems: Vec<&'static str>,
}

/// An inverter that strings go to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PvInverterReport {
    pub tag: String,
    pub power_w: f64,
    pub wc: f64,
    /// The modules' power over the inverter's.
    pub ratio: Option<f64>,
    pub problems: Vec<&'static str>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PvCheck {
    pub strings: Vec<PvStringReport>,
    pub inverters: Vec<PvInverterReport>,
}

impl PvCheck {
    pub fn problem_count(&self) -> usize {
        self.strings.iter().map(|s| s.problems.len()).sum::<usize>() + self.inverters.iter().map(|i| i.problems.len()).sum::<usize>()
    }
}

fn add(list: &mut Vec<&'static str>, p: &'static str) {
    if !list.contains(&p) {
        list.push(p);
    }
}

impl crate::Drawing {
    /// Every string of model space checked against its inverter.
    pub fn pv_check(&self, o: &PvCheckOptions) -> PvCheck {
        let fields: Vec<PvArrayParams> = self.model.iter().filter_map(|e| pv_array_of(e)).collect();
        let devices: Vec<DeviceParams> = self.model.iter().filter_map(|e| device_of(e)).collect();
        let inverter = |tag: &str| devices.iter().find(|d| d.pv_input().is_some() && d.name.trim().eq_ignore_ascii_case(tag.trim()));
        // The solar cables by circuit: length and smallest section, none when one of them has none.
        let mut cables: BTreeMap<String, (f64, Option<f64>)> = BTreeMap::new();
        for c in self.model.iter().filter_map(|e| cable_of(e)).filter(|c| c.usage == CableUsage::Solar && !c.circuit.trim().is_empty()) {
            let e = cables.entry(c.circuit.trim().to_lowercase()).or_insert((0.0, c.section_mm2));
            e.0 += c.length_m();
            e.1 = e.1.zip(c.section_mm2).map(|(a, b)| a.min(b));
        }
        let mut out = PvCheck::default();
        // For each input, the strings on it and the way their modules face.
        let mut inputs: BTreeMap<(String, u32), Vec<(usize, f64, f64)>> = BTreeMap::new();
        // The modules of a field on micro-inverters are in no string, whatever it still names.
        for f in fields.iter().filter(|f| f.micro_modules == 0) {
            let m = &f.module;
            let present: std::collections::HashSet<(u32, u32)> = f.modules().iter().map(|p| (p.row, p.column)).collect();
            let at = |t: f64, pct: f64| 1.0 + pct / 100.0 * (t - 25.0);
            for st in &f.strings {
                let n = st.modules.iter().filter(|x| present.contains(x)).count() as u32;
                // Racks back to back face both ways: the string is where its modules are.
                let faces = |back: bool| st.modules.iter().any(|x| present.contains(x) && f.faces_back(x.0) == back);
                let (front, back) = (faces(false), faces(true));
                let nf = f64::from(n);
                let mut r = PvStringReport {
                    field: f.name.clone(),
                    name: st.name.clone(),
                    circuit: st.circuit(),
                    inverter: st.inverter.trim().to_string(),
                    mppt: st.mppt,
                    modules: n,
                    wc: nf * m.power_wc,
                    voc_cold_v: nf * m.voc_v * at(o.t_min_c, m.voc_pct_k),
                    vmp_hot_v: nf * m.vmp_v * at(o.t_cell_max_c, m.voc_pct_k),
                    vmp_cold_v: nf * m.vmp_v * at(o.t_min_c, m.voc_pct_k),
                    isc_hot_a: m.isc_a * at(o.t_cell_max_c, m.isc_pct_k),
                    ..Default::default()
                };
                if (n as usize) < st.modules.len() {
                    add(&mut r.problems, "Some of its modules are no longer in the field.");
                }
                if front && back {
                    add(&mut r.problems, "Its modules do not all face the same way.");
                }
                if let Some(&(len, section)) = cables.get(&r.circuit.to_lowercase()) {
                    // Two conductors, out and back: the drop of a single-phase circuit at a power factor of 1.
                    r.cable_m = Some(2.0 * len);
                    r.section_mm2 = section;
                    match section {
                        Some(s) => {
                            let v = nf * m.vmp_v;
                            if let Ok(du) = calc::voltage_drop(calc::Conductor::Copper, s, len, m.imp_a, calc::Phases::Single, 1.0)
                                && v > 0.0
                            {
                                let pct = du / v * 100.0;
                                r.drop_pct = Some(pct);
                                if pct > o.max_drop_pct {
                                    add(&mut r.problems, "Its cable's voltage drop is above the limit.");
                                }
                            }
                        }
                        None => add(&mut r.problems, "Its cable has no section."),
                    }
                }
                match (st.inverter.trim().is_empty(), inverter(&st.inverter).and_then(DeviceParams::pv_input)) {
                    (true, _) => add(&mut r.problems, "It goes to no inverter."),
                    (false, None) => add(&mut r.problems, "Its inverter is not in the drawing."),
                    (false, Some(i)) => {
                        for p in string_problems(&r, &i) {
                            add(&mut r.problems, p);
                        }
                        inputs.entry((st.inverter.trim().to_lowercase(), st.mppt)).or_default().push((
                            out.strings.len(),
                            f.tilt_deg,
                            f.azimuth_deg() + if back && !front { 180.0 } else { 0.0 },
                        ));
                    }
                }
                out.strings.push(r);
            }
        }
        // The strings of one input are in parallel: their currents add up and they must be alike.
        for ((tag, _), list) in &inputs {
            let Some(i) = inverter(tag).and_then(DeviceParams::pv_input) else { continue };
            let current: f64 = list.iter().map(|(k, _, _)| out.strings[*k].isc_hot_a).sum();
            let lengths: std::collections::BTreeSet<u32> = list.iter().map(|(k, _, _)| out.strings[*k].modules).collect();
            let (t0, a0) = (list[0].1, list[0].2);
            let turned = list.iter().any(|(_, t, a)| (t - t0).abs() > 5.0 || ((a - a0 + 180.0).rem_euclid(360.0) - 180.0).abs() > 10.0);
            for (k, _, _) in list {
                let p = &mut out.strings[*k].problems;
                if current > i.isc_max_a {
                    add(p, "The strings of its input give more current than the input takes.");
                }
                if lengths.len() > 1 {
                    add(p, "The strings of its input have different numbers of modules.");
                }
                if turned {
                    add(p, "The strings of its input face different ways.");
                }
            }
        }
        // Each inverter: the power of its modules against its own.
        let mut tags: Vec<String> = out.strings.iter().filter(|s| !s.inverter.is_empty()).map(|s| s.inverter.clone()).collect();
        tags.sort_by_key(|t| t.to_lowercase());
        tags.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        for tag in tags {
            let Some(d) = inverter(&tag) else { continue };
            let wc: f64 = out.strings.iter().filter(|s| s.inverter.eq_ignore_ascii_case(&tag)).map(|s| s.wc).sum();
            let ratio = (d.power_w > 0.0).then(|| wc / d.power_w);
            let mut problems = Vec::new();
            match ratio {
                None => problems.push("The inverter has no power."),
                Some(x) if x < PV_RATIO_RANGE.0 => problems.push("The modules are small for the inverter."),
                Some(x) if x > PV_RATIO_RANGE.1 => problems.push("The modules are large for the inverter."),
                _ => {}
            }
            out.inverters.push(PvInverterReport { tag: d.name.trim().to_string(), power_w: d.power_w, wc, ratio, problems });
        }
        // A field on micro-inverters: each module is alone on an input, and each micro-inverter carries its share of the modules.
        if let Some(i) = DeviceKind::MicroInverter.default_pv_input() {
            for f in fields.iter().filter(|f| f.micro_modules > 0) {
                let m = &f.module;
                let at = |t: f64, pct: f64| 1.0 + pct / 100.0 * (t - 25.0);
                let one = PvStringReport {
                    mppt: 1,
                    voc_cold_v: m.voc_v * at(o.t_min_c, m.voc_pct_k),
                    vmp_hot_v: m.vmp_v * at(o.t_cell_max_c, m.voc_pct_k),
                    vmp_cold_v: m.vmp_v * at(o.t_min_c, m.voc_pct_k),
                    ..Default::default()
                };
                let mut problems = string_problems(&one, &i);
                if m.isc_a * at(o.t_cell_max_c, m.isc_pct_k) > i.isc_max_a {
                    problems.push("A module gives more current than the input takes.");
                }
                // Those that are full, then the last one when it has fewer modules.
                let n = f.modules().len() as u32;
                for (count, on_each) in [(n / f.micro_modules, f.micro_modules), (1, n % f.micro_modules)] {
                    if count == 0 || on_each == 0 {
                        continue;
                    }
                    let mut problems = std::mem::take(&mut problems);
                    let wc = f64::from(on_each) * m.power_wc;
                    let ratio = (f.micro_power_w > 0.0).then(|| wc / f.micro_power_w);
                    match ratio {
                        None => problems.push("The inverter has no power."),
                        Some(x) if x < PV_RATIO_RANGE.0 => problems.push("The modules are small for the inverter."),
                        Some(x) if x > PV_RATIO_RANGE.1 => problems.push("The modules are large for the inverter."),
                        _ => {}
                    }
                    let tag = format!("{} ×{count}", f.name.trim());
                    out.inverters.push(PvInverterReport { tag, power_w: f.micro_power_w, wc, ratio, problems });
                }
            }
        }
        out
    }
}

/// What is wrong with string `r` on an input `i` of its inverter.
fn string_problems(r: &PvStringReport, i: &PvInput) -> Vec<&'static str> {
    let mut p = Vec::new();
    if r.mppt < 1 || r.mppt > i.mppts {
        p.push("Its input is not one of the inverter's.");
    }
    if r.voc_cold_v > i.max_v {
        p.push("Its voltage at the coldest is above the inverter's highest.");
    }
    if r.vmp_hot_v < i.mppt_min_v {
        p.push("Its working voltage at the hottest is under the inverter's tracking range.");
    }
    if r.vmp_cold_v > i.mppt_max_v {
        p.push("Its working voltage at the coldest is above the inverter's tracking range.");
    }
    p
}

#[cfg(test)]
#[path = "pv_check_tests.rs"]
mod tests;
