//! The departments of metropolitan France and their winter climatic zone (H1a … H3): annex I of the order of 26 October 2010 on the
//! thermal characteristics of new buildings (Journal officiel of 27 October 2010), whose zones the later regulations kept.
//!
//! The base temperature of a department at an altitude is not here: its table belongs to a standard sold on its own. The user gives theirs
//! ([`base_temperature`]), each department with the letter of its zone, and for each letter the temperature by altitude.

use super::ClimateZone;
use super::france_outlines::DEPARTMENTS;

/// A department: its code (`"01"` … `"95"`, `"2A"`, `"2B"`), its name, its climatic sub-zone (`"H2c"`), and its outline in thousandths of
/// a degree of longitude and latitude (one ring a part: the mainland and its islands).
#[derive(Debug)]
pub struct Department {
    pub code: &'static str,
    pub name: &'static str,
    pub zone: &'static str,
    pub outline: &'static [&'static [[i32; 2]]],
}

impl Department {
    /// The zone of the DPE's tables (H1, H2 or H3) its sub-zone is part of.
    pub fn climate_zone(&self) -> ClimateZone {
        ClimateZone::parse(&self.zone[..2]).unwrap_or_default()
    }

    /// The latitude of its middle, degrees north, to a tenth.
    pub fn latitude(&self) -> f64 {
        let (low, high) = self.outline.iter().flat_map(|r| r.iter()).fold((i32::MAX, i32::MIN), |(a, b), p| (a.min(p[1]), b.max(p[1])));
        (f64::from(low + high) / 200.0).round() / 10.0
    }
}

/// The 96 departments of metropolitan France, by code.
pub fn departments() -> &'static [Department] {
    &DEPARTMENTS
}

/// The department of a code (`"33"`, `"2a"`, `"9"` for `"09"`).
pub fn department(code: &str) -> Option<&'static Department> {
    let c = code.trim().to_uppercase();
    let c = if c.len() == 1 { format!("0{c}") } else { c };
    DEPARTMENTS.iter().find(|d| d.code == c)
}

/// The base temperature of a department at an altitude, °C, from the user's table: lines `department;zone letter` (`33;C`) and
/// `zone letter;altitude up to (m);temperature` (`C;200;-5`), fields apart by `;`, tabs or spaces, `#` starting a comment. The temperature
/// is that of the first band of the department's letter whose altitude reaches the site's. The error says what the table lacks.
pub fn base_temperature(table: &str, code: &str, altitude_m: f64) -> Result<f64, &'static str> {
    let dep = department(code).ok_or("Unknown department.")?;
    let rows: Vec<Vec<&str>> = table
        .lines()
        .map(|l| l.split('#').next().unwrap_or_default())
        .map(|l| l.split([';', '\t', ' ']).map(str::trim).filter(|f| !f.is_empty()).collect::<Vec<_>>())
        .filter(|r| !r.is_empty())
        .collect();
    let letter = rows
        .iter()
        .find(|r| r.len() == 2 && department(r[0]).is_some_and(|d| d.code == dep.code))
        .map(|r| r[1].to_uppercase())
        .ok_or("The department is not in your table of base temperatures.")?;
    let num = |t: &str| t.replace(',', ".").parse::<f64>().ok().filter(|x| x.is_finite());
    let mut bands: Vec<(f64, f64)> =
        rows.iter().filter(|r| r.len() == 3 && r[0].eq_ignore_ascii_case(&letter)).filter_map(|r| Some((num(r[1])?, num(r[2])?))).collect();
    if bands.is_empty() {
        return Err("The department's zone letter has no temperatures in your table.");
    }
    bands.sort_by(|a, b| a.0.total_cmp(&b.0));
    bands.iter().find(|b| b.0 >= altitude_m).map(|b| b.1).ok_or("The site is higher than your table's bands for its zone letter.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_department_further_north_has_a_higher_latitude() {
        let of = |code| department(code).unwrap().latitude();
        assert!(of("59") > of("75") && of("75") > of("33") && of("33") > of("2A"));
        assert!(departments().iter().all(|d| (41.0..52.0).contains(&d.latitude())));
    }

    #[test]
    fn every_department_has_an_outline_and_a_known_zone() {
        assert_eq!(departments().len(), 96);
        for d in departments() {
            assert!(!d.outline.is_empty() && d.outline.iter().all(|r| r.len() >= 3), "{}", d.code);
            assert!(ClimateZone::parse(&d.zone[..2]).is_some(), "{}", d.code);
        }
    }

    #[test]
    fn a_base_temperature_is_read_by_zone_letter_and_altitude_band() {
        let table = "# dép;zone\n33;C\n9\tE\nC;200;-5\nC;400;-6,5\nE;200;-8\n";
        assert_eq!(base_temperature(table, "33", 150.0), Ok(-5.0));
        assert!(base_temperature(table, "33", 300.0).is_ok_and(|t| t < -5.0), "higher is colder");
        assert_eq!(base_temperature(table, "09", 0.0), Ok(-8.0));
        assert!(base_temperature(table, "33", 900.0).is_err(), "above the last band");
        assert!(base_temperature(table, "75", 0.0).is_err(), "not in the table");
    }
}
