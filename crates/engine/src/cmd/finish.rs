//! perso-3d (FORK-3D.md): FINISH, what the surfaces of a building are made of in the realistic 3D
//! view (`cadcraft_3d_render::finish`): for some objects, or for the whole drawing.

use cadcraft_3d_render::finish::{FINISHES, Place, defaults, finish, of, set_sun, sun, with_finish};
use serde_json::{Map, Value, json};

use super::arch::handles_param;
use super::{CommandSpec, bad, reject_unknown_params, str_param};
use crate::{Result, Session};

const CMD: &str = "finish";

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(CMD, "Finishes...", run).menu(&["Format", "Finishes..."]).params(
        "{place: exteriorWall|interiorWall|roof|flatRoof|floor|exteriorFloor|solid, finish: a name listed for that place (empty: back to the usual one), \
         handles?: [objects] (default: the whole drawing, whose objects then keep none of their own)} → {finishes: {place: name}, changed}; \
         {sun: {month: 1..12, hour: 0..24, solar time} or null: the usual one} → {finishes, sun, changed}; \
         {} → {finishes, sun, choices: {place: [names]}}: what the building's surfaces are made of in the `realistic` 3D style, and its sun",
    )]
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    reject_unknown_params(CMD, p, &["place", "finish", "handles", "sun"])?;
    let names = |s: &Session| -> Result<Map<String, Value>> {
        let all = defaults(s.doc()?);
        Ok(Place::ALL.iter().zip(all).filter_map(|(p, k)| Some((p.name().to_string(), json!(finish(k)?.name)))).collect())
    };
    let sun_json = |s: &Session| -> Result<Value> { Ok(sun(s.doc()?).map_or(Value::Null, |(month, hour)| json!({"month": month, "hour": hour}))) };
    if let Some(v) = p.get("sun") {
        if p.get("place").is_some() {
            return Err(bad(CMD, "`sun` is set on its own, without `place`"));
        }
        let new = if v.is_null() {
            None
        } else {
            let month = v.get("month").and_then(Value::as_u64).filter(|m| (1..=12).contains(m));
            let hour = v.get("hour").and_then(Value::as_f64).filter(|h| (0.0..=24.0).contains(h));
            let (Some(month), Some(hour)) = (month, hour) else {
                return Err(bad(CMD, "`sun` needs `month`, from 1 to 12, and `hour`, from 0 to 24"));
            };
            Some((month as u32, hour))
        };
        set_sun(s.doc_mut()?, new);
        return Ok(json!({ "finishes": names(s)?, "sun": sun_json(s)?, "changed": 0 }));
    }
    let Some(place) = str_param(p, "place") else {
        if str_param(p, "finish").is_some() {
            return Err(bad(CMD, "`place` is required with `finish`"));
        }
        let choices: Map<String, Value> = Place::ALL
            .iter()
            .map(|p| (p.name().to_string(), FINISHES.iter().filter(|f| f.offered(*p)).map(|f| json!(f.name)).collect()))
            .collect();
        return Ok(json!({ "finishes": names(s)?, "sun": sun_json(s)?, "choices": choices }));
    };
    let place = Place::parse(place)
        .ok_or_else(|| bad(CMD, format!("unknown place `{place}`: exteriorWall, interiorWall, roof, flatRoof, floor, exteriorFloor or solid")))?;
    let name = str_param(p, "finish").map(str::trim).ok_or_else(|| bad(CMD, "`finish` is required (empty: back to the usual one)"))?;
    let chosen = if name.is_empty() {
        None
    } else {
        let known = finish(of(name)).filter(|f| f.offered(place));
        Some(known.ok_or_else(|| bad(CMD, format!("no finish `{name}` for {}", place.name())))?.name)
    };
    let some = p.get("handles").is_some_and(|h| !h.is_null());
    let d = s.doc_mut()?;
    let objects = if some {
        let hs = handles_param(CMD, p)?;
        if let Some(h) = hs.iter().find(|h| d.entity(**h).is_none()) {
            return Err(bad(CMD, format!("no object {}", h.hex())));
        }
        hs
    } else {
        d.finishes.retain(|(k, _)| Place::parse(k) != Some(place));
        d.finishes.extend(chosen.map(|n| (place.name().to_string(), n.to_string())));
        d.model.iter().filter(|e| cadcraft_3d_render::finish::chosen(&e.common.xdata, place).is_some()).map(|e| e.handle).collect()
    };
    let own = chosen.filter(|_| some);
    for h in &objects {
        d.modify_entity(*h, |e| e.common.xdata = with_finish(&e.common.xdata, place, own))?;
    }
    Ok(json!({ "finishes": names(s)?, "changed": objects.len() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A finish chosen for the drawing and one for a wall are kept by a file; the drawing's takes back
    /// the wall's, and undo gives it again.
    #[test]
    fn finishes_are_kept_and_undone() {
        cadcraft_io::dwg_worker::allow_in_process();
        let mut s = Session::new();
        s.execute("new", &json!({})).unwrap();
        s.execute("walladd", &json!({"points": [[0, 0], [5000, 0]]})).unwrap();
        let wall = s.doc().unwrap().model.iter().find(|e| cadcraft_doc::wall_of(e).is_some()).unwrap().handle;
        let on = |s: &Session| cadcraft_3d_render::finish::chosen(&s.doc().unwrap().entity(wall).unwrap().common.xdata, Place::ExteriorWall);
        s.execute("finish", &json!({"place": "roof", "finish": "slate"})).unwrap();
        s.execute("finish", &json!({"place": "exteriorWall", "finish": "brick", "handles": [wall.hex()]})).unwrap();
        assert!(s.execute("finish", &json!({"place": "roof", "finish": "carpet"})).is_err());
        // A floor takes any texture: a flat roof drawn as a floor still gets its felt.
        s.execute("finish", &json!({"place": "floor", "finish": "bitumen", "handles": [wall.hex()]})).unwrap();
        s.execute("finish", &json!({"sun": {"month": 12, "hour": 9.25}})).unwrap();
        assert!(s.execute("finish", &json!({"sun": {"month": 13, "hour": 9}})).is_err());
        for format in ["dxf", "dwg"] {
            let file = cadcraft_io::write(s.doc().unwrap(), format!("a.{format}")).unwrap();
            let back = cadcraft_io::read(&file, format!("a.{format}")).unwrap();
            assert_eq!((defaults(&back)[2], sun(&back)), (of("slate"), Some((12, 9.25))), "{format}");
            assert!(
                back.model.iter().any(|e| cadcraft_3d_render::finish::chosen(&e.common.xdata, Place::ExteriorWall) == Some(of("brick"))),
                "{format}"
            );
        }
        let r = s.execute("finish", &json!({"place": "exteriorWall", "finish": "stone"})).unwrap();
        assert_eq!((r["changed"].as_u64(), on(&s)), (Some(1), None));
        s.execute("undo", &json!({})).unwrap();
        assert_eq!(on(&s), Some(of("brick")));
        let solid = s.execute("box", &json!({"corner": [0, 0, 0], "length": 500, "width": 300, "height": 200})).unwrap();
        s.execute("finish", &json!({"place": "solid", "finish": "galvanised", "handles": solid["handles"]})).unwrap();
    }
}
