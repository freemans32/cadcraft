//! The small pictures of the Architecture and HVAC tabs, drawn in code in the colours of the
//! Drafting and Modeling icons (`Tokens::icon`, `icon_accent`, `icon_point`). Openings are their
//! own plan symbol, scaled down; the rest are plan or elevation sketches on a 24 x 24 grid.

use cadcraft_doc::{
    AccessoryKind, AhuKind, EntityKind, EquipmentKind, OpeningKind, OpeningParams, OpeningStyle, PipeLeg, PipeService, ShutterKind, WallUnits,
};
use egui::{Color32, Painter, Pos2, Rect, Stroke, pos2, vec2};

use crate::theme::Tokens;

/// The square the picture goes in, centred on `r` (the tab's thumbnail slot).
fn square(r: Rect) -> Rect {
    Rect::from_center_size(r.center(), vec2(26.0, 26.0))
}

/// A pen on a 24 x 24 grid.
struct Th<'a> {
    p: &'a Painter,
    r: Rect,
    base: Color32,
    acc: Color32,
    pt: Color32,
}

impl<'a> Th<'a> {
    fn new(p: &'a Painter, r: Rect) -> Self {
        let t = Tokens::get();
        Th { p, r: square(r), base: t.icon, acc: t.icon_accent, pt: t.icon_point }
    }
    fn at(&self, x: f32, y: f32) -> Pos2 {
        let s = self.r.width() / 24.0;
        pos2(self.r.min.x + x * s, self.r.min.y + y * s)
    }
    fn st(&self, c: Color32) -> Stroke {
        Stroke::new(1.3, c)
    }
    fn l(&self, a: (f32, f32), b: (f32, f32), c: Color32) {
        self.p.line_segment([self.at(a.0, a.1), self.at(b.0, b.1)], self.st(c));
    }
    fn poly(&self, pts: &[(f32, f32)], closed: bool, c: Color32) {
        let mut v: Vec<Pos2> = pts.iter().map(|(x, y)| self.at(*x, *y)).collect();
        if closed && let Some(f) = v.first().copied() {
            v.push(f);
        }
        self.p.line(v, self.st(c));
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32, c: Color32) {
        self.poly(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true, c);
    }
    fn circle(&self, x: f32, y: f32, r: f32, c: Color32) {
        self.p.circle_stroke(self.at(x, y), r * self.r.width() / 24.0, self.st(c));
    }
    fn dot(&self, x: f32, y: f32) {
        self.p.circle_filled(self.at(x, y), 1.5, self.pt);
    }
    /// A fan: a circle with a cross.
    fn fan(&self, x: f32, y: f32, r: f32, c: Color32) {
        self.circle(x, y, r, c);
        let d = r * 0.7;
        self.l((x - d, y - d), (x + d, y + d), c);
        self.l((x - d, y + d), (x + d, y - d), c);
    }
    /// A dashed line.
    fn dashed(&self, a: (f32, f32), b: (f32, f32), c: Color32) {
        let n = 6;
        for i in 0..n {
            let (t0, t1) = (i as f32 / n as f32, (i as f32 + 0.55) / n as f32);
            let at = |t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            self.l(at(t0), at(t1), c);
        }
    }
    /// Two parallel lines of a duct run from `x0` to `x1`, `y` its middle.
    fn duct(&self, x0: f32, x1: f32, y: f32, c: Color32) {
        self.l((x0, y - 3.0), (x1, y - 3.0), c);
        self.l((x0, y + 3.0), (x1, y + 3.0), c);
    }
    fn arrow(&self, from: (f32, f32), to: (f32, f32), c: Color32) {
        self.l(from, to, c);
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let n = (dx * dx + dy * dy).sqrt().max(1e-3);
        let (ux, uy) = (dx / n, dy / n);
        self.l(to, (to.0 - ux * 3.0 - uy * 2.0, to.1 - uy * 3.0 + ux * 2.0), c);
        self.l(to, (to.0 - ux * 3.0 + uy * 2.0, to.1 - uy * 3.0 - ux * 2.0), c);
    }
    fn pencil(&self) {
        self.l((13.0, 21.0), (21.0, 13.0), self.pt);
        self.l((13.0, 21.0), (12.0, 22.0), self.pt);
    }
}

/// The plan symbol of an opening, as it is drawn in a wall, scaled to the slot.
pub(super) fn paint_opening(p: &Painter, r: Rect, kind: OpeningKind, style: OpeningStyle, size: (f64, f64, f64), shutter: Option<ShutterKind>) {
    let t = Tokens::get();
    let mut o = OpeningParams::new(kind, WallUnits::default());
    (o.style, o.width_mm, o.height_mm, o.sill_mm) = (style, size.0, size.1, size.2);
    // (half open, so that a swinging shutter does not hide against the wall)
    (o.shutter, o.shutter_open) = (shutter, Some(50.0));
    let Ok(pieces) = o.generate() else { return };
    // The wall either side, a quarter of the opening's width long.
    let hw = o.width_mm / 2.0;
    let stub = hw * 0.8;
    let mut pts: Vec<(f64, f64)> = vec![(-hw - stub, -100.0), (hw + stub, 100.0)];
    let mut lines: Vec<([(f64, f64); 2], bool)> = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        let jamb = i < 2;
        match &piece.kind {
            EntityKind::Line(l) => {
                lines.push(([(l.a.x, l.a.y), (l.b.x, l.b.y)], jamb));
                pts.extend([(l.a.x, l.a.y), (l.b.x, l.b.y)]);
            }
            EntityKind::LwPolyline(w) => {
                let v: Vec<(f64, f64)> = w.vertices.iter().map(|q| (q.p.x, q.p.y)).collect();
                for k in 0..v.len() {
                    let (a, b) = (v[k], v[(k + 1) % v.len()]);
                    if w.closed || k + 1 < v.len() {
                        lines.push(([a, b], false));
                    }
                }
                pts.extend(v);
            }
            EntityKind::Arc(a) => {
                let n = 12;
                let arc: Vec<(f64, f64)> = (0..=n)
                    .map(|i| {
                        let ang = a.start + (a.end - a.start) * f64::from(i) / f64::from(n);
                        (a.center.x + a.radius * ang.cos(), a.center.y + a.radius * ang.sin())
                    })
                    .collect();
                for w in arc.windows(2) {
                    lines.push(([w[0], w[1]], false));
                }
                pts.extend(arc);
            }
            EntityKind::Circle(c) => {
                let arc: Vec<(f64, f64)> = (0..=24)
                    .map(|i| {
                        let ang = f64::from(i) * std::f64::consts::TAU / 24.0;
                        (c.center.x + c.radius * ang.cos(), c.center.y + c.radius * ang.sin())
                    })
                    .collect();
                for w in arc.windows(2) {
                    lines.push(([w[0], w[1]], false));
                }
                pts.extend(arc);
            }
            _ => {}
        }
    }
    let (x0, x1) = pts.iter().fold((f64::MAX, f64::MIN), |m, q| (m.0.min(q.0), m.1.max(q.0)));
    let (y0, y1) = pts.iter().fold((f64::MAX, f64::MIN), |m, q| (m.0.min(q.1), m.1.max(q.1)));
    let sq = square(r).shrink(1.5);
    let scale = (f64::from(sq.width()) / (x1 - x0).max(1.0)).min(f64::from(sq.height()) / (y1 - y0).max(1.0));
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    // The plan's y runs up, the screen's down.
    let to = |q: (f64, f64)| pos2(sq.center().x + ((q.0 - cx) * scale) as f32, sq.center().y - ((q.1 - cy) * scale) as f32);
    let (wall, line) = (Stroke::new(1.6, t.icon), Stroke::new(1.2, t.icon_accent));
    // The wall: its two faces, either side of the opening.
    for (a, b) in [(-hw - stub, -hw), (hw, hw + stub)] {
        p.line_segment([to((a, 100.0)), to((b, 100.0))], wall);
        p.line_segment([to((a, -100.0)), to((b, -100.0))], wall);
    }
    for (l, jamb) in lines {
        p.line_segment([to(l[0]), to(l[1])], if jamb { wall } else { line });
    }
}

/// A wall seen in plan, with a pencil: Edit Wall.
pub(super) fn paint_edit_wall(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.rect(2.0, 6.0, 16.0, 5.0, t.base);
    t.l((6.0, 6.0), (6.0, 11.0), t.base);
    t.pencil();
}

/// Layers side by side: the wall styles.
pub(super) fn paint_wall_styles(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.rect(3.0, 5.0, 18.0, 14.0, t.base);
    t.l((8.0, 5.0), (8.0, 19.0), t.acc);
    t.l((13.0, 5.0), (13.0, 19.0), t.acc);
    t.l((16.5, 5.0), (16.5, 19.0), t.acc);
}

/// Two walls meeting in an L: Wall Junctions.
pub(super) fn paint_junctions(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(3.0, 4.0), (8.0, 4.0), (8.0, 16.0), (21.0, 16.0), (21.0, 21.0), (3.0, 21.0)], true, t.base);
    t.dot(8.0, 16.0);
}

/// A space with its points of distribution.
pub(super) fn paint_distribute(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.rect(3.0, 4.0, 18.0, 16.0, t.base);
    for (x, y) in [(8.0, 9.0), (16.0, 9.0), (8.0, 15.0), (16.0, 15.0)] {
        t.circle(x, y, 2.2, t.acc);
    }
}

/// An air terminal with a pencil: Edit Air Terminal.
pub(super) fn paint_edit_terminal(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.rect(2.0, 3.0, 13.0, 13.0, t.base);
    t.circle(8.5, 9.5, 3.5, t.acc);
    t.pencil();
}

/// A space outline with a pencil: Edit Space.
pub(super) fn paint_edit_space(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.rect(2.0, 3.0, 13.0, 13.0, t.base);
    t.l((5.0, 8.0), (12.0, 8.0), t.acc);
    t.l((6.0, 11.0), (11.0, 11.0), t.acc);
    t.pencil();
}

/// An air handling unit.
pub(super) fn paint_ahu(p: &Painter, r: Rect, kind: AhuKind) {
    let t = Th::new(p, r);
    match kind {
        AhuKind::DoubleFlow => {
            t.rect(4.0, 7.0, 16.0, 10.0, t.base);
            t.l((4.0, 7.0), (20.0, 17.0), t.acc);
            t.l((4.0, 17.0), (20.0, 7.0), t.acc);
            for (x, y) in [(2.0, 9.5), (2.0, 14.5), (22.0, 9.5), (22.0, 14.5)] {
                t.l((x, y), (if x < 12.0 { 4.0 } else { 20.0 }, y), t.base);
            }
        }
        AhuKind::SupplyUnit => {
            t.rect(3.0, 7.0, 14.0, 10.0, t.base);
            t.arrow((6.0, 12.0), (14.0, 12.0), t.acc);
            t.duct(17.0, 23.0, 12.0, t.base);
        }
        AhuKind::ExtractUnit => {
            t.rect(7.0, 7.0, 14.0, 10.0, t.base);
            t.arrow((18.0, 12.0), (10.0, 12.0), t.acc);
            t.duct(1.0, 7.0, 12.0, t.base);
        }
        AhuKind::VmcBox => {
            t.rect(5.0, 6.0, 14.0, 12.0, t.base);
            t.fan(12.0, 12.0, 3.5, t.acc);
            t.l((2.0, 9.0), (5.0, 9.0), t.base);
            t.l((19.0, 15.0), (22.0, 15.0), t.base);
        }
        AhuKind::RoofFan => {
            t.rect(6.0, 14.0, 12.0, 7.0, t.base);
            t.fan(12.0, 9.0, 5.0, t.acc);
            t.l((3.0, 21.0), (21.0, 21.0), t.base);
        }
        AhuKind::DuctFan => {
            t.duct(1.0, 6.0, 12.0, t.base);
            t.duct(18.0, 23.0, 12.0, t.base);
            t.circle(12.0, 12.0, 6.0, t.base);
            t.fan(12.0, 12.0, 4.0, t.acc);
        }
        AhuKind::StackedDoubleFlow => {
            t.rect(3.0, 3.0, 18.0, 8.0, t.base);
            t.rect(3.0, 13.0, 18.0, 8.0, t.base);
            t.l((3.0, 3.0), (21.0, 11.0), t.acc);
            t.l((3.0, 21.0), (21.0, 13.0), t.acc);
        }
    }
}

/// A riser: the outline of a shaft with the direction of the air.
pub(super) fn paint_riser(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.rect(5.0, 5.0, 14.0, 14.0, t.base);
    t.l((5.0, 5.0), (19.0, 19.0), t.acc);
    t.l((5.0, 19.0), (19.0, 5.0), t.acc);
    t.dot(12.0, 12.0);
}

/// A duct run with a bend, seen from above.
pub(super) fn paint_duct(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(2.0, 12.0), (15.0, 12.0), (15.0, 2.0)], false, t.base);
    t.poly(&[(2.0, 18.0), (21.0, 18.0), (21.0, 2.0)], false, t.base);
    t.dot(2.0, 15.0);
}

/// A trunking run seen from above: its band, a coupler across it and an end cap.
pub(super) fn paint_trunking(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(2.0, 9.0), (22.0, 9.0), (22.0, 15.0), (2.0, 15.0)], false, t.base);
    t.l((12.0, 7.0), (12.0, 17.0), t.acc);
}

/// A duct on its hangers.
pub(super) fn paint_supports(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.duct(1.0, 23.0, 12.0, t.base);
    for x in [6.0, 18.0] {
        t.l((x, 3.0), (x, 21.0), t.acc);
        for y in [3.0, 21.0] {
            t.l((x - 1.5, y), (x + 1.5, y), t.acc);
        }
    }
}

/// A rail on two rods with a duct and a pipe on it, seen from the front.
pub(super) fn paint_rail_support(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    for y in [9.0, 19.0] {
        t.rect(2.0, y, 20.0, 2.5, t.acc);
    }
    for x in [4.5, 19.5] {
        t.l((x, 2.0), (x, 23.0), t.acc);
    }
    t.l((2.0, 2.0), (22.0, 2.0), t.base);
    t.rect(7.0, 13.0, 9.0, 6.0, t.base);
    t.rect(9.0, 5.5, 3.5, 3.5, t.base);
}

/// A unit on a frame with its feet.
pub(super) fn paint_stand(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    for (a, b) in [((5.0, 3.0), (19.0, 3.0)), ((19.0, 3.0), (19.0, 13.0)), ((19.0, 13.0), (5.0, 13.0)), ((5.0, 13.0), (5.0, 3.0))] {
        t.l(a, b, t.base);
    }
    t.l((2.0, 15.0), (22.0, 15.0), t.acc);
    for x in [5.0, 19.0] {
        t.l((x, 15.0), (x, 21.0), t.acc);
        t.l((x - 3.0, 21.0), (x + 3.0, 21.0), t.acc);
    }
}

/// A way round a thing.
pub(super) fn paint_route(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    for (a, b) in [((9.0, 9.0), (15.0, 9.0)), ((15.0, 9.0), (15.0, 15.0)), ((15.0, 15.0), (9.0, 15.0)), ((9.0, 15.0), (9.0, 9.0))] {
        t.l(a, b, t.base);
    }
    for (a, b) in [((2.0, 20.0), (5.0, 20.0)), ((5.0, 20.0), (5.0, 4.0)), ((5.0, 4.0), (22.0, 4.0))] {
        t.l(a, b, t.acc);
    }
}

/// A duct cut in numbered pieces.
pub(super) fn paint_pieces(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.duct(1.0, 23.0, 9.0, t.base);
    for x in [8.0, 16.0] {
        t.l((x, 4.0), (x, 14.0), t.acc);
    }
    for (x, ticks) in [(4.5, 1), (12.0, 2), (19.5, 3)] {
        for k in 0..ticks {
            let x = x + 1.8 * (f64::from(k) - f64::from(ticks - 1) / 2.0) as f32;
            t.l((x, 17.0), (x, 21.0), t.acc);
        }
    }
}

/// A cable tray: its slots, or its mesh.
pub(super) fn paint_tray(p: &Painter, r: Rect, usage: cadcraft_doc::TrunkingUsage) {
    let t = Th::new(p, r);
    t.l((1.0, 6.0), (23.0, 6.0), t.base);
    t.l((1.0, 18.0), (23.0, 18.0), t.base);
    if usage == cadcraft_doc::TrunkingUsage::WireTray {
        for x in [4.0, 8.0, 12.0, 16.0, 20.0] {
            t.l((x, 6.0), (x, 18.0), t.acc);
        }
        t.l((1.0, 12.0), (23.0, 12.0), t.acc);
    } else {
        for x in [2.0, 9.5, 17.0] {
            t.l((x, 10.0), (x + 5.0, 10.0), t.acc);
            t.l((x, 14.0), (x + 5.0, 14.0), t.acc);
        }
    }
}

/// A zone where ducts have less height: a dashed outline with its height.
pub(super) fn paint_zone(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.dashed((3.0, 5.0), (21.0, 5.0), t.acc);
    t.dashed((21.0, 5.0), (21.0, 19.0), t.acc);
    t.dashed((21.0, 19.0), (3.0, 19.0), t.acc);
    t.dashed((3.0, 19.0), (3.0, 5.0), t.acc);
    t.arrow((12.0, 12.0), (12.0, 6.5), t.base);
    t.arrow((12.0, 12.0), (12.0, 17.5), t.base);
}

/// A terminal joined to a duct by a flexible run.
pub(super) fn paint_connect(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.rect(2.0, 9.0, 6.0, 6.0, t.base);
    t.l((2.0, 9.0), (8.0, 15.0), t.base);
    t.l((2.0, 15.0), (8.0, 9.0), t.base);
    t.poly(&[(8.0, 12.0), (11.0, 9.0), (14.0, 15.0), (17.0, 12.0)], false, t.acc);
    t.l((17.0, 2.0), (17.0, 22.0), t.base);
    t.l((22.0, 2.0), (22.0, 22.0), t.base);
}

/// A duct with its size written on it.
pub(super) fn paint_size(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.duct(1.0, 23.0, 14.0, t.base);
    t.p.text(t.at(12.0, 6.0), egui::Align2::CENTER_CENTER, "Ø", egui::FontId::proportional(10.0), t.acc);
}

/// Two ducts that cross, one broken where it passes under.
pub(super) fn paint_crossing(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.duct(1.0, 23.0, 12.0, t.base);
    for x in [9.0, 15.0] {
        t.l((x, 1.0), (x, 6.0), t.acc);
        t.l((x, 18.0), (x, 23.0), t.acc);
    }
}

/// A damper, fire damper, silencer or flexible connector in a duct.
pub(super) fn paint_accessory(p: &Painter, r: Rect, kind: AccessoryKind) {
    let t = Th::new(p, r);
    match kind {
        AccessoryKind::Damper => {
            t.duct(1.0, 23.0, 12.0, t.base);
            t.l((9.0, 17.0), (15.0, 7.0), t.acc);
        }
        AccessoryKind::MotorDamper => {
            t.duct(1.0, 23.0, 14.0, t.base);
            t.l((9.0, 19.0), (15.0, 9.0), t.acc);
            t.rect(9.5, 2.0, 5.0, 5.0, t.acc);
        }
        AccessoryKind::VavBox => {
            t.l((1.0, 12.0), (5.0, 12.0), t.base);
            t.l((19.0, 12.0), (23.0, 12.0), t.base);
            t.rect(5.0, 7.0, 14.0, 12.0, t.base);
            t.l((10.0, 17.0), (14.0, 9.0), t.acc);
            t.rect(9.5, 2.0, 5.0, 5.0, t.acc);
        }
        AccessoryKind::ConstantFlow => {
            t.duct(1.0, 23.0, 12.0, t.base);
            t.rect(9.0, 6.0, 6.0, 12.0, t.acc);
            t.l((9.0, 18.0), (15.0, 6.0), t.acc);
            t.l((9.0, 6.0), (12.0, 12.0), t.acc);
        }
        // A safety device: all in red.
        AccessoryKind::FireDamper => {
            t.duct(1.0, 23.0, 12.0, SAFETY_RED);
            t.l((9.0, 17.0), (15.0, 7.0), SAFETY_RED);
            t.l((9.0, 7.0), (15.0, 17.0), SAFETY_RED);
        }
        AccessoryKind::Silencer => {
            t.l((1.0, 9.0), (6.0, 9.0), t.base);
            t.l((1.0, 15.0), (6.0, 15.0), t.base);
            t.l((18.0, 9.0), (23.0, 9.0), t.base);
            t.l((18.0, 15.0), (23.0, 15.0), t.base);
            t.rect(6.0, 5.0, 12.0, 14.0, t.base);
            for y in [9.0, 12.0, 15.0] {
                t.l((8.0, y), (16.0, y), t.acc);
            }
        }
        AccessoryKind::FlexConnector => {
            t.l((1.0, 9.0), (7.0, 9.0), t.base);
            t.l((1.0, 15.0), (7.0, 15.0), t.base);
            t.l((17.0, 9.0), (23.0, 9.0), t.base);
            t.l((17.0, 15.0), (23.0, 15.0), t.base);
            t.poly(&[(7.0, 9.0), (9.0, 7.0), (11.0, 11.0), (13.0, 7.0), (15.0, 11.0), (17.0, 9.0)], false, t.acc);
            t.poly(&[(7.0, 15.0), (9.0, 13.0), (11.0, 17.0), (13.0, 13.0), (15.0, 17.0), (17.0, 15.0)], false, t.acc);
        }
        // A duct ending in a hood: the casing, the roof's slope and the mesh on its face.
        AccessoryKind::Hood => {
            t.l((1.0, 9.0), (6.0, 9.0), t.base);
            t.l((1.0, 15.0), (6.0, 15.0), t.base);
            t.rect(6.0, 4.0, 16.0, 16.0, t.base);
            t.l((6.0, 4.0), (17.0, 8.0), t.acc);
            t.l((6.0, 20.0), (17.0, 16.0), t.acc);
            t.l((17.0, 4.0), (17.0, 20.0), t.acc);
            for k in 0..3u8 {
                let (y0, y1) = (4.0 + 5.33 * f32::from(k), 9.33 + 5.33 * f32::from(k));
                t.l((17.0, y0), (22.0, y1), t.acc);
                t.l((17.0, y1), (22.0, y0), t.acc);
            }
        }
    }
}

/// An item of HVAC equipment, in plan or elevation.
/// A fan coil: the unit it is, and the two dots of its water.
pub(super) fn paint_fan_coil(p: &Painter, r: Rect, kind: EquipmentKind) {
    paint_equipment(p, r, kind);
    let t = Th::new(p, r);
    t.dot(19.0, 23.0);
    t.dot(23.0, 23.0);
}

pub(super) fn paint_equipment(p: &Painter, r: Rect, kind: EquipmentKind) {
    let t = Th::new(p, r);
    match kind {
        EquipmentKind::Chiller => {
            t.rect(2.0, 6.0, 20.0, 12.0, t.base);
            t.fan(8.0, 12.0, 3.5, t.acc);
            t.fan(16.0, 12.0, 3.5, t.acc);
        }
        EquipmentKind::HeatPumpMonobloc | EquipmentKind::HeatPumpSplit => {
            paint_front_blowing(&t);
            // Two water pipes on one casing, or a link to a second one.
            if kind == EquipmentKind::HeatPumpMonobloc {
                t.l((21.0, 5.5), (23.5, 5.5), t.acc);
                t.l((21.0, 9.5), (23.5, 9.5), t.acc);
            } else {
                t.l((18.0, 12.0), (18.0, 16.0), t.acc);
                t.rect(15.5, 16.0, 6.0, 6.0, t.base);
            }
        }
        EquipmentKind::VrfOutdoor => {
            t.rect(4.0, 4.0, 16.0, 16.0, t.base);
            t.fan(12.0, 12.0, 6.0, t.acc);
        }
        EquipmentKind::SplitOutdoor => {
            paint_front_blowing(&t);
        }
        EquipmentKind::Cassette => {
            t.rect(4.0, 4.0, 16.0, 16.0, t.base);
            t.rect(8.0, 8.0, 8.0, 8.0, t.acc);
            for (x, y) in [(4.0, 4.0), (20.0, 4.0), (4.0, 20.0), (20.0, 20.0)] {
                t.l((x, y), (12.0 + (x - 12.0) * 0.5, 12.0 + (y - 12.0) * 0.5), t.base);
            }
        }
        EquipmentKind::Ducted => {
            t.rect(2.0, 7.0, 12.0, 10.0, t.base);
            t.fan(8.0, 12.0, 3.0, t.acc);
            t.duct(14.0, 23.0, 12.0, t.base);
        }
        EquipmentKind::WallUnit => {
            t.rect(2.0, 4.0, 20.0, 8.0, t.base);
            for x in [7.0, 12.0, 17.0] {
                t.arrow((x, 14.0), (x, 21.0), t.acc);
            }
        }
        EquipmentKind::CeilingUnit => {
            t.rect(2.0, 9.0, 20.0, 6.0, t.base);
            t.arrow((8.0, 17.0), (8.0, 22.0), t.acc);
            t.arrow((16.0, 17.0), (16.0, 22.0), t.acc);
            t.l((2.0, 5.0), (22.0, 5.0), t.base);
        }
        EquipmentKind::FloorUnit => {
            t.rect(6.0, 2.0, 12.0, 20.0, t.base);
            for y in [14.0, 17.0, 20.0] {
                t.l((8.0, y), (16.0, y), t.acc);
            }
        }
        EquipmentKind::ServerCooler => {
            t.rect(2.0, 5.0, 20.0, 14.0, t.base);
            for y in [14.0, 16.0, 18.0] {
                t.l((4.0, y), (20.0, y), t.base);
            }
            t.arrow((8.0, 7.0), (8.0, 13.0), t.acc);
            t.arrow((16.0, 7.0), (16.0, 13.0), t.acc);
        }
        EquipmentKind::Dehumidifier => {
            t.rect(2.0, 7.0, 16.0, 10.0, t.base);
            t.circle(14.0, 12.0, 3.0, t.acc);
            t.arrow((7.0, 15.0), (7.0, 9.0), t.acc);
            t.duct(8.0, 16.0, 4.0, t.base);
            t.duct(8.0, 16.0, 20.0, t.base);
        }
        EquipmentKind::DehumidifierWall => {
            t.l((2.0, 5.0), (22.0, 5.0), t.base);
            t.rect(5.0, 5.0, 14.0, 6.0, t.base);
            t.arrow((8.0, 20.0), (8.0, 14.0), t.acc);
            t.arrow((16.0, 20.0), (16.0, 14.0), t.acc);
        }
        EquipmentKind::Radiator | EquipmentKind::TowelRail | EquipmentKind::ColumnRadiator => {
            t.rect(3.0, 7.0, 18.0, 11.0, t.base);
            for x in [6.0, 9.0, 12.0, 15.0, 18.0] {
                t.l((x, 9.0), (x, 16.0), t.acc);
            }
        }
        EquipmentKind::RadiantPanel | EquipmentKind::Convector | EquipmentKind::ElectricTowelRail => {
            let (x, y, w, h) = if kind == EquipmentKind::ElectricTowelRail { (7.0, 2.0, 10.0, 20.0) } else { (3.0, 6.0, 18.0, 12.0) };
            t.rect(x, y, w, h, t.base);
            if kind == EquipmentKind::RadiantPanel {
                t.rect(x + 2.0, y + 2.0, w - 4.0, h - 4.0, t.base);
            }
            // The flash of electricity.
            t.l((13.5, 8.0), (10.5, 12.0), t.acc);
            t.l((10.5, 12.0), (13.5, 12.0), t.acc);
            t.l((13.5, 12.0), (10.5, 16.0), t.acc);
        }
        EquipmentKind::UnitHeater => {
            t.rect(4.0, 3.0, 16.0, 13.0, t.base);
            t.fan(12.0, 9.5, 4.0, t.acc);
            t.arrow((8.0, 17.0), (8.0, 22.0), t.acc);
            t.arrow((16.0, 17.0), (16.0, 22.0), t.acc);
        }
        EquipmentKind::CondensingUnit => {
            t.rect(3.0, 6.0, 18.0, 12.0, t.base);
            t.fan(9.0, 12.0, 4.0, t.acc);
            t.l((15.0, 6.0), (15.0, 18.0), t.base);
            t.circle(18.0, 14.0, 2.0, t.base);
        }
        EquipmentKind::UnitCooler => {
            t.l((2.0, 3.0), (22.0, 3.0), t.base);
            t.rect(3.0, 4.0, 18.0, 9.0, t.base);
            t.fan(8.0, 8.5, 3.0, t.acc);
            t.fan(16.0, 8.5, 3.0, t.acc);
            t.arrow((8.0, 14.0), (8.0, 21.0), t.acc);
            t.arrow((16.0, 14.0), (16.0, 21.0), t.acc);
        }
        EquipmentKind::AirCurtain => {
            t.rect(2.0, 3.0, 20.0, 5.0, t.base);
            for x in [5.0, 9.7, 14.3, 19.0] {
                t.arrow((x, 9.0), (x, 21.0), t.acc);
            }
        }
        EquipmentKind::Manifold => {
            t.rect(2.0, 4.0, 20.0, 9.0, t.base);
            for x in [5.0, 9.0, 13.0, 17.0] {
                t.l((x, 7.0), (x, 20.0), t.acc);
                t.l((x + 2.0, 10.0), (x + 2.0, 20.0), t.base);
            }
        }
        EquipmentKind::HydroWall | EquipmentKind::HydroFloor => {
            t.rect(6.0, 3.0, 12.0, 18.0, t.base);
            if kind == EquipmentKind::HydroFloor {
                t.circle(12.0, 14.0, 4.0, t.acc);
                t.rect(8.0, 5.0, 8.0, 3.0, t.acc);
            } else {
                for x in [8.0, 11.0, 14.0, 17.0] {
                    t.l((x, 18.0), (x, 21.0), t.acc);
                }
            }
        }
        EquipmentKind::WallRack | EquipmentKind::FloorRack => {
            t.rect(6.0, 3.0, 12.0, 10.0, t.base);
            t.l((9.0, 5.0), (9.0, 11.0), t.acc);
            t.l((15.0, 5.0), (15.0, 11.0), t.acc);
            t.l((6.0, 13.0), (6.0, 21.0), t.base);
            t.l((6.0, 21.0), (12.0, 19.0), t.base);
            if kind == EquipmentKind::FloorRack {
                t.circle(12.0, 8.0, 2.0, t.acc);
            }
        }
    }
}

/// A quantities table.
pub(super) fn paint_quantities(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.rect(3.0, 4.0, 18.0, 16.0, t.base);
    t.l((3.0, 9.0), (21.0, 9.0), t.acc);
    t.l((3.0, 14.0), (21.0, 14.0), t.acc);
    t.l((10.0, 4.0), (10.0, 20.0), t.acc);
}

/// A wall seen straight on: its outline with a door and a window.
pub(super) fn paint_elevation(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.rect(2.0, 5.0, 20.0, 14.0, t.base);
    t.rect(5.0, 10.0, 5.0, 9.0, t.acc);
    t.rect(13.0, 9.0, 6.0, 5.0, t.acc);
    t.l((16.0, 9.0), (16.0, 14.0), t.acc);
}

/// A block turned into an opening: a door symbol and an arrow to the opening in the wall.
pub(super) fn paint_convert(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.l((2.0, 9.0), (8.0, 9.0), t.base);
    t.l((2.0, 15.0), (8.0, 15.0), t.base);
    t.l((8.0, 15.0), (8.0, 5.0), t.pt);
    t.arrow((11.0, 12.0), (15.0, 12.0), t.acc);
    t.l((16.0, 9.0), (22.0, 9.0), t.base);
    t.l((16.0, 15.0), (22.0, 15.0), t.base);
    t.l((17.0, 15.0), (17.0, 9.0), t.acc);
    t.l((21.0, 15.0), (21.0, 9.0), t.acc);
}

/// The colour of a pipe service as its layer is drawn.
fn pipe_color(layer: &str, fallback: Color32) -> Color32 {
    match cadcraft_doc::pipe_layer_color(layer) {
        Some(cadcraft_color::Color::True(rgb)) => Color32::from_rgb(rgb.0, rgb.1, rgb.2),
        _ => fallback,
    }
}

/// A pipe bend in the colours of its service: the two sides, and the band along the axis for the services that have one.
pub(super) fn paint_pipe(p: &Painter, r: Rect, service: PipeService, leg: PipeLeg) {
    let t = Th::new(p, r);
    let layer = cadcraft_doc::pipe_layer_of(service, leg);
    let side = pipe_color(layer, t.base);
    if service == PipeService::RefrigerantTriple {
        // Liquid, high/low-pressure gas and suction gas together: orange, red and grey.
        let (liquid, gas) =
            (pipe_color(cadcraft_doc::PIPE_REFRIGERANT_LIQUID_LAYER, t.base), pipe_color(cadcraft_doc::PIPE_REFRIGERANT_GAS_LAYER, t.base));
        let hp = pipe_color(cadcraft_doc::PIPE_REFRIGERANT_HPLP_LAYER, t.base);
        t.poly(&[(4.0, 20.0), (4.0, 8.0), (21.0, 8.0)], false, liquid);
        t.poly(&[(8.0, 20.0), (8.0, 12.0), (21.0, 12.0)], false, hp);
        t.poly(&[(12.0, 20.0), (12.0, 16.0), (21.0, 16.0)], false, gas);
        return;
    }
    if service == PipeService::RefrigerantPair {
        // The liquid and the gas tubes together: orange and grey.
        let (liquid, gas) =
            (pipe_color(cadcraft_doc::PIPE_REFRIGERANT_LIQUID_LAYER, t.base), pipe_color(cadcraft_doc::PIPE_REFRIGERANT_GAS_LAYER, t.base));
        t.poly(&[(5.0, 20.0), (5.0, 9.0), (21.0, 9.0)], false, liquid);
        t.poly(&[(9.0, 20.0), (9.0, 13.0), (21.0, 13.0)], false, liquid);
        t.poly(&[(3.0, 20.0), (3.0, 6.0), (21.0, 6.0)], false, gas);
        t.poly(&[(11.0, 20.0), (11.0, 15.0), (21.0, 15.0)], false, gas);
        return;
    }
    t.poly(&[(3.0, 20.0), (3.0, 7.0), (21.0, 7.0)], false, side);
    t.poly(&[(9.0, 20.0), (9.0, 13.0), (21.0, 13.0)], false, side);
    match service {
        PipeService::ChilledWater => t.poly(&[(6.0, 20.0), (6.0, 10.0), (21.0, 10.0)], false, t.base),
        s if s.is_gas() => {
            t.poly(&[(6.0, 20.0), (6.0, 10.0), (21.0, 10.0)], false, pipe_color(cadcraft_doc::pipe_layer_of(s, PipeLeg::Supply), t.pt))
        }
        PipeService::Condensate => t.poly(&[(6.0, 20.0), (6.0, 10.0), (21.0, 10.0)], false, pipe_color("M-PIPE-BAND-YELLOW", t.pt)),
        _ => {}
    }
}

/// A pipe with a pencil: Edit Pipe.
pub(super) fn paint_edit_pipe(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(2.0, 17.0), (2.0, 6.0), (15.0, 6.0)], false, t.acc);
    t.poly(&[(6.0, 17.0), (6.0, 10.0), (15.0, 10.0)], false, t.acc);
    t.pencil();
}

/// A pipe with its size written on it: Size Pipes.
pub(super) fn paint_size_pipes(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.l((2.0, 8.0), (22.0, 8.0), t.acc);
    t.l((2.0, 16.0), (22.0, 16.0), t.acc);
    t.p.text(t.at(12.0, 12.0), egui::Align2::CENTER_CENTER, "DN", egui::FontId::proportional(8.0), t.pt);
}

/// A slab seen in plan, hatched; the roof one slopes, the foundation one sits on a footing line.
pub(super) fn paint_slab(p: &Painter, r: Rect, kind: cadcraft_doc::SlabKind) {
    let t = Th::new(p, r);
    t.poly(&[(3.0, 6.0), (21.0, 6.0), (21.0, 18.0), (3.0, 18.0)], true, t.base);
    for x in [7.0, 11.0, 15.0, 19.0] {
        t.l((x, 18.0), (x + 3.0, 6.0), t.acc);
    }
    match kind {
        cadcraft_doc::SlabKind::Floor => {}
        cadcraft_doc::SlabKind::Roof => t.l((2.0, 5.0), (22.0, 5.0), t.acc),
        cadcraft_doc::SlabKind::Foundation => t.l((2.0, 20.0), (22.0, 20.0), t.base),
    }
}

/// A slab seen in plan with an opening cut through it, crossed: Slab Opening.
pub(super) fn paint_slab_opening(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(3.0, 4.0), (21.0, 4.0), (21.0, 20.0), (3.0, 20.0)], true, t.base);
    t.poly(&[(9.0, 9.0), (15.0, 9.0), (15.0, 15.0), (9.0, 15.0)], true, t.acc);
    t.l((9.0, 9.0), (15.0, 15.0), t.acc);
    t.l((15.0, 9.0), (9.0, 15.0), t.acc);
}

/// A steel section and a table: Structure Takeoff.
pub(super) fn paint_struct_takeoff(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(
        &[
            (3.0, 4.0),
            (11.0, 4.0),
            (11.0, 6.0),
            (8.0, 6.0),
            (8.0, 14.0),
            (11.0, 14.0),
            (11.0, 16.0),
            (3.0, 16.0),
            (3.0, 14.0),
            (6.0, 14.0),
            (6.0, 6.0),
            (3.0, 6.0),
        ],
        true,
        t.base,
    );
    for y in [8.0, 12.0, 16.0, 20.0] {
        t.l((13.0, y), (21.0, y), t.acc);
    }
    t.l((17.0, 6.0), (17.0, 20.0), t.acc);
}

/// A slab with a pencil: Edit Slab.
pub(super) fn paint_edit_slab(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(2.0, 7.0), (16.0, 7.0), (16.0, 16.0), (2.0, 16.0)], true, t.base);
    t.pencil();
}

/// Two walls meeting in an L with a window on each: Corner Window.
pub(super) fn paint_corner_window(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(3.0, 4.0), (8.0, 4.0), (8.0, 16.0), (21.0, 16.0), (21.0, 21.0), (3.0, 21.0)], true, t.base);
    t.l((8.0, 9.0), (8.0, 15.0), t.acc);
    t.l((9.0, 16.0), (16.0, 16.0), t.acc);
    t.dot(8.0, 16.0);
}

/// The red of the safety devices (safety valves, disconnectors, fire dampers).
pub(crate) const SAFETY_RED: Color32 = Color32::from_rgb(0xe0, 0x24, 0x24);

/// A pipework part's own symbol on the 24 x 24 grid of the other pictures: the body in the icon colour, the details (stem,
/// actuator, outlets) in the accent; a safety device all in red. The symbol is the one the drawing will show, without its label.
pub(crate) fn paint_part(p: &Painter, r: Rect, part: &cadcraft_doc::PartParams) {
    // A name is needed to draw the part; the picture shows none.
    let named = cadcraft_doc::PartParams { name: "T".into(), ..part.clone() };
    let Ok(pieces) = named.generate() else { return };
    let t = Th::new(p, r);
    // Every piece as points in the part's own coordinates, with whether it is part of the body.
    let mut strokes: Vec<(Vec<(f64, f64)>, bool)> = Vec::new();
    for piece in &pieces {
        match &piece.kind {
            EntityKind::Line(l) => strokes.push((vec![(l.a.x, l.a.y), (l.b.x, l.b.y)], false)),
            EntityKind::LwPolyline(pl) => {
                let mut v: Vec<(f64, f64)> = pl.vertices.iter().map(|x| (x.p.x, x.p.y)).collect();
                if pl.closed
                    && let Some(first) = v.first().copied()
                {
                    v.push(first);
                }
                strokes.push((v, pl.closed));
            }
            EntityKind::Circle(c) => strokes
                .push(((0..=24).map(|i| arc_point(c.center.x, c.center.y, c.radius, std::f64::consts::TAU * f64::from(i) / 24.0)).collect(), true)),
            EntityKind::Arc(a) => strokes.push((
                (0..=12).map(|i| arc_point(a.center.x, a.center.y, a.radius, a.start + (a.end - a.start) * f64::from(i) / 12.0)).collect(),
                false,
            )),
            _ => {}
        }
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(x, y) in strokes.iter().flat_map(|(v, _)| v.iter()) {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    if x0 > x1 || y0 > y1 {
        return;
    }
    let scale = (20.0 / (x1 - x0).max(1e-9)).min(20.0 / (y1 - y0).max(1e-9));
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let grid = |(x, y): (f64, f64)| (12.0 + ((x - cx) * scale) as f32, 12.0 - ((y - cy) * scale) as f32);
    for (pts, body) in strokes {
        let color = if part.kind.is_safety() {
            SAFETY_RED
        } else if body {
            t.base
        } else {
            t.acc
        };
        let line: Vec<(f32, f32)> = pts.into_iter().map(grid).collect();
        t.poly(&line, false, color);
    }
}

fn arc_point(cx: f64, cy: f64, r: f64, a: f64) -> (f64, f64) {
    (cx + r * a.cos(), cy + r * a.sin())
}

/// The library, as a shelf of symbols: Pipework Part Library.
pub(super) fn paint_library(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    for (x, y) in [(3.0, 5.0), (13.0, 5.0), (3.0, 13.0), (13.0, 13.0)] {
        t.rect(x, y, 8.0, 6.0, t.base);
    }
    t.dot(7.0, 8.0);
    t.dot(17.0, 16.0);
}

/// A part of the pipework with a pencil: Edit Pipework Part.
pub(super) fn paint_edit_part(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(2.0, 8.0), (9.0, 14.0), (9.0, 8.0), (2.0, 14.0)], true, t.base);
    t.pencil();
}

/// A refrigerant branch with a tick: Check Refrigerant.
pub(super) fn paint_check_refrigerant(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.l((2.0, 12.0), (9.0, 12.0), t.base);
    t.l((9.0, 12.0), (15.0, 6.0), t.base);
    t.l((9.0, 12.0), (15.0, 18.0), t.base);
    t.poly(&[(14.0, 13.0), (17.0, 16.0), (22.0, 9.0)], false, t.acc);
}

/// A shaft with the pipes that go through it, in the colours of their services: Pipe Riser.
pub(super) fn paint_pipe_riser(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.rect(3.0, 4.0, 18.0, 16.0, t.base);
    let colour = |service: PipeService, leg: PipeLeg| pipe_color(cadcraft_doc::pipe_layer_of(service, leg), t.acc);
    t.circle(8.0, 9.0, 2.2, colour(PipeService::ChilledWater, PipeLeg::Supply));
    t.circle(16.0, 9.0, 2.2, colour(PipeService::ChilledWater, PipeLeg::Return));
    t.circle(8.0, 15.5, 2.2, colour(PipeService::HotWater, PipeLeg::Supply));
    t.circle(16.0, 15.5, 2.2, colour(PipeService::RefrigerantLiquid, PipeLeg::Supply));
    t.dot(12.0, 12.0);
}

/// A shaft with a pencil: Edit Pipe Riser.
pub(super) fn paint_edit_pipe_riser(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.rect(2.0, 6.0, 13.0, 11.0, t.base);
    t.circle(6.0, 11.5, 2.0, t.acc);
    t.circle(11.0, 11.5, 2.0, t.acc);
    t.pencil();
}

/// Three pipes of one service in three colours: Name Networks.
pub(super) fn paint_name_networks(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    for (y, (_, rgb)) in [6.0, 12.0, 18.0].into_iter().zip(cadcraft_doc::NETWORK_PALETTE.iter()) {
        let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        t.l((3.0, y), (21.0, y), c);
        t.l((3.0, y + 2.0), (21.0, y + 2.0), c);
    }
}

/// A frame with a row for each network, a sample line and a name: Network Legend.
pub(super) fn paint_network_legend(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.rect(2.0, 3.0, 20.0, 18.0, t.base);
    for (y, (_, rgb)) in [8.0, 12.0, 16.0].into_iter().zip(cadcraft_doc::NETWORK_PALETTE.iter().skip(1)) {
        let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        t.l((4.0, y), (11.0, y), c);
        t.l((13.0, y), (19.0, y), t.acc);
    }
}

/// A false ceiling seen in plan: a room crossed by the lines between its tiles.
pub(super) fn paint_ceiling_grid(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(3.0, 4.0), (21.0, 4.0), (21.0, 20.0), (3.0, 20.0)], true, t.base);
    for v in [9.0, 15.0] {
        t.l((v, 4.0), (v, 20.0), t.acc);
        t.l((3.0, v - 1.0), (21.0, v - 1.0), t.acc);
    }
}

/// A flight of stairs seen in plan: its treads and the arrow that goes up.
pub(super) fn paint_stair(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(3.0, 6.0), (21.0, 6.0), (21.0, 18.0), (3.0, 18.0)], true, t.base);
    for x in [7.5, 12.0, 16.5] {
        t.l((x, 6.0), (x, 18.0), t.base);
    }
    t.l((5.0, 12.0), (19.0, 12.0), t.acc);
    t.l((19.0, 12.0), (16.5, 10.0), t.acc);
    t.l((19.0, 12.0), (16.5, 14.0), t.acc);
}

/// A lift in plan: its shaft, its car and its door.
pub(super) fn paint_lift(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(3.0, 3.0), (21.0, 3.0), (21.0, 21.0), (3.0, 21.0)], true, t.base);
    t.poly(&[(5.0, 5.0), (16.0, 5.0), (16.0, 17.0), (5.0, 17.0)], true, t.acc);
    t.l((5.0, 5.0), (16.0, 17.0), t.acc);
    t.l((16.0, 5.0), (5.0, 17.0), t.acc);
    t.l((6.0, 20.0), (15.0, 20.0), t.acc);
}

/// Pipes along the three directions of an isometric view.
pub(super) fn paint_iso_view(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(2.0, 14.0), (9.0, 18.0), (9.0, 8.0), (16.0, 4.0), (22.0, 7.5)], false, t.acc);
    t.l((9.0, 18.0), (16.0, 22.0), t.base);
}

/// A railing seen in plan: a rail on its posts.
pub(super) fn paint_railing(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.l((3.0, 12.0), (21.0, 12.0), t.base);
    t.l((3.0, 13.0), (21.0, 13.0), t.base);
    for x in [4.0, 9.0, 14.0, 20.0] {
        t.poly(&[(x - 1.0, 10.5), (x + 1.0, 10.5), (x + 1.0, 14.5), (x - 1.0, 14.5)], true, t.acc);
    }
}

/// A gate in a railing seen in plan: the railing on both sides and the leaf open.
pub(super) fn paint_railing_opening(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.l((3.0, 16.0), (8.0, 16.0), t.base);
    t.l((17.0, 16.0), (21.0, 16.0), t.base);
    t.poly(&[(8.0, 16.0), (8.0, 7.0), (12.0, 8.0), (15.0, 11.0), (17.0, 16.0)], false, t.acc);
}

/// A crossover seen from the side: two stairs and a floor over a duct.
pub(super) fn paint_crossover(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(2.0, 20.0), (7.0, 12.0), (17.0, 12.0), (22.0, 20.0)], false, t.acc);
    t.poly(&[(2.0, 13.0), (7.0, 5.0), (17.0, 5.0), (22.0, 13.0)], false, t.base);
    for x in [7.0, 12.0, 17.0] {
        t.l((x, 5.0), (x, 12.0), t.base);
    }
    t.rect(9.0, 15.0, 6.0, 5.0, t.base);
}

/// A walkway seen in plan: its floor with its joints, and a turn.
pub(super) fn paint_walkway(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(3.0, 4.0), (21.0, 4.0), (21.0, 21.0), (14.0, 21.0), (14.0, 11.0), (3.0, 11.0)], true, t.acc);
    for x in [6.5, 10.0, 14.0] {
        t.l((x, 4.0), (x, 11.0), t.base);
    }
    for y in [11.0, 14.5, 18.0] {
        t.l((14.0, y), (21.0, y), t.base);
    }
}

/// A platform seen in plan: its floor and a stair up to it.
pub(super) fn paint_platform(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.rect(3.0, 3.0, 18.0, 11.0, t.acc);
    t.l((3.0, 8.5), (21.0, 8.5), t.base);
    t.l((12.0, 3.0), (12.0, 14.0), t.base);
    t.rect(9.0, 14.0, 6.0, 8.0, t.base);
    for y in [16.0, 18.0, 20.0] {
        t.l((9.0, y), (15.0, y), t.base);
    }
}

/// A stair that comes to the edge of a walkway, seen in plan.
pub(super) fn paint_walkway_access(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.l((2.0, 6.0), (8.0, 6.0), t.base);
    t.l((16.0, 6.0), (22.0, 6.0), t.base);
    t.rect(8.0, 6.0, 8.0, 15.0, t.acc);
    for y in [9.0, 12.0, 15.0, 18.0] {
        t.l((8.0, y), (16.0, y), t.acc);
    }
}

/// A title block: a column of cells down the right of a sheet, with a picture and a logo in it.
pub(super) fn paint_title_block(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(4.0, 3.0), (20.0, 3.0), (20.0, 21.0), (4.0, 21.0)], true, t.base);
    for y in [7.0, 11.0, 17.0] {
        t.l((4.0, y), (20.0, y), t.base);
    }
    t.poly(&[(6.0, 12.0), (18.0, 12.0), (18.0, 16.0), (6.0, 16.0)], true, t.acc);
    t.l((9.0, 19.0), (15.0, 19.0), t.acc);
}

/// A curtain wall seen in plan: a thin frame with a mullion across it at each division.
pub(super) fn paint_curtain_wall(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.l((3.0, 12.0), (21.0, 12.0), t.acc);
    t.l((3.0, 13.0), (21.0, 13.0), t.base);
    for x in [3.0, 9.0, 15.0, 21.0] {
        t.l((x, 9.5), (x, 15.5), t.base);
    }
}

/// A fence seen from the front: its posts and its slats.
pub(super) fn paint_fence(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    for x in [3.0, 11.0, 19.0] {
        t.rect(x, 5.0, 2.0, 15.0, t.base);
    }
    for y in [7.0, 10.0, 13.0, 16.0] {
        t.l((5.0, y), (11.0, y), t.acc);
        t.l((13.0, y), (19.0, y), t.acc);
    }
}

/// A gate in a fence seen in plan: the two posts, the leaf open and its way.
pub(super) fn paint_fence_gate(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    for x in [5.0, 17.0] {
        t.rect(x, 16.0, 2.5, 2.5, t.base);
    }
    t.l((1.5, 17.25), (5.0, 17.25), t.base);
    t.l((19.5, 17.25), (22.5, 17.25), t.base);
    t.poly(&[(7.5, 16.0), (7.5, 6.5), (11.5, 7.5), (15.0, 10.5), (17.0, 16.0)], false, t.acc);
}

/// A pergola seen in plan: its frame, a post at each corner and its blades.
pub(super) fn paint_pergola(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.rect(3.0, 5.0, 18.0, 14.0, t.base);
    for (x, y) in [(3.0, 5.0), (18.0, 5.0), (3.0, 16.0), (18.0, 16.0)] {
        t.rect(x, y, 3.0, 3.0, t.base);
    }
    for y in [9.0, 11.0, 13.0, 15.0] {
        t.l((5.0, y), (19.0, y), t.acc);
    }
}

/// An outdoor unit that blows out of its front, seen in plan: the coil at the back, the blades edge on behind the grille, the air's arrow.
fn paint_front_blowing(t: &Th) {
    t.rect(3.0, 3.0, 18.0, 9.0, t.base);
    t.l((4.0, 5.0), (15.0, 5.0), t.base);
    t.l((15.5, 3.0), (15.5, 12.0), t.base);
    t.poly(&[(4.5, 9.5), (9.5, 8.0), (14.5, 9.5), (9.5, 11.0)], true, t.acc);
    t.l((9.5, 13.0), (9.5, 21.0), t.acc);
    t.l((9.5, 21.0), (7.5, 18.0), t.acc);
    t.l((9.5, 21.0), (11.5, 18.0), t.acc);
}

/// A truss seen straight on: the rafters, the tie, the king post and the struts.
pub(super) fn paint_roof_frame(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    for (a, b) in [((2.0, 17.0), (12.0, 6.0)), ((12.0, 6.0), (22.0, 17.0)), ((3.0, 17.0), (21.0, 17.0))] {
        t.l(a, b, t.acc);
    }
    for (a, b) in [((12.0, 6.0), (12.0, 17.0)), ((12.0, 16.0), (7.5, 11.0)), ((12.0, 16.0), (16.5, 11.0))] {
        t.l(a, b, t.base);
    }
}

/// A hip roof seen in plan: the outline, the ridge and the four hips.
pub(super) fn paint_roof(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(3.0, 5.0), (21.0, 5.0), (21.0, 19.0), (3.0, 19.0)], true, t.base);
    t.l((10.0, 12.0), (14.0, 12.0), t.acc);
    for (a, b) in [((3.0, 5.0), (10.0, 12.0)), ((3.0, 19.0), (10.0, 12.0)), ((21.0, 5.0), (14.0, 12.0)), ((21.0, 19.0), (14.0, 12.0))] {
        t.l(a, b, t.acc);
    }
}

/// A ceiling cut through, lower round a duct.
pub(super) fn paint_ceiling_casing(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(2.0, 7.0), (6.0, 7.0), (6.0, 17.0), (18.0, 17.0), (18.0, 7.0), (22.0, 7.0)], false, t.base);
    t.poly(&[(8.5, 8.0), (15.5, 8.0), (15.5, 14.0), (8.5, 14.0)], true, t.acc);
}

/// A hatch in a ceiling: a square with its diagonal in the ceiling.
pub(super) fn paint_ceiling_hatch(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(3.0, 4.0), (21.0, 4.0), (21.0, 20.0), (3.0, 20.0)], true, t.base);
    t.poly(&[(8.0, 8.0), (16.0, 8.0), (16.0, 16.0), (8.0, 16.0)], true, t.acc);
    t.l((8.0, 8.0), (16.0, 16.0), t.acc);
}

/// A soffit seen from below: the wall, the boards under the overhang and the edge with its gutter.
pub(super) fn paint_soffit(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(3.0, 8.0), (21.0, 8.0), (18.0, 16.0), (6.0, 16.0)], true, t.base);
    for (y, x) in [(10.7, 4.0), (13.3, 5.0)] {
        t.l((x, y), (24.0 - x, y), t.acc);
    }
    t.l((3.0, 5.5), (21.0, 5.5), t.acc);
    t.l((6.0, 16.0), (6.0, 21.0), t.base);
    t.l((18.0, 16.0), (18.0, 21.0), t.base);
}

/// A field of modules: a grid of four by three, with its slope arrow.
pub(super) fn paint_pv(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    for row in 0..3 {
        for col in 0..4 {
            let (x, y) = (3.0 + col as f32 * 4.6, 5.0 + row as f32 * 4.6);
            t.poly(&[(x, y), (x + 4.0, y), (x + 4.0, y + 4.0), (x, y + 4.0)], true, t.base);
        }
    }
    t.l((12.0, 20.0), (12.0, 23.0), t.acc);
}

/// A building section: a cut line with its two arrows, and the cut walls and slab below.
pub(super) fn paint_building_section(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.l((3.0, 5.0), (21.0, 5.0), t.acc);
    t.l((3.0, 3.5), (3.0, 6.5), t.acc);
    t.l((21.0, 3.5), (21.0, 6.5), t.acc);
    t.poly(&[(5.0, 9.0), (7.0, 9.0), (7.0, 18.0), (5.0, 18.0)], true, t.base);
    t.poly(&[(17.0, 9.0), (19.0, 9.0), (19.0, 18.0), (17.0, 18.0)], true, t.base);
    t.poly(&[(5.0, 18.0), (19.0, 18.0), (19.0, 20.0), (5.0, 20.0)], true, t.base);
}

/// A column seen in plan: an I section, filled.
pub(super) fn paint_column(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(
        &[
            (5.0, 4.0),
            (19.0, 4.0),
            (19.0, 7.0),
            (13.5, 7.0),
            (13.5, 17.0),
            (19.0, 17.0),
            (19.0, 20.0),
            (5.0, 20.0),
            (5.0, 17.0),
            (10.5, 17.0),
            (10.5, 7.0),
            (5.0, 7.0),
        ],
        true,
        t.base,
    );
    t.dot(12.0, 12.0);
}

/// A beam seen in plan: a band with the lines of its web, ending on two columns.
pub(super) fn paint_beam(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(&[(6.0, 9.0), (18.0, 9.0), (18.0, 15.0), (6.0, 15.0)], true, t.base);
    t.l((6.0, 11.0), (18.0, 11.0), t.acc);
    t.l((6.0, 13.0), (18.0, 13.0), t.acc);
    t.l((3.0, 5.0), (3.0, 19.0), t.base);
    t.l((21.0, 5.0), (21.0, 19.0), t.base);
}

/// A column with a pencil: Edit Structure.
pub(super) fn paint_edit_structure(p: &Painter, r: Rect) {
    let t = Th::new(p, r);
    t.poly(
        &[
            (3.0, 6.0),
            (13.0, 6.0),
            (13.0, 8.0),
            (9.0, 8.0),
            (9.0, 15.0),
            (13.0, 15.0),
            (13.0, 17.0),
            (3.0, 17.0),
            (3.0, 15.0),
            (7.0, 15.0),
            (7.0, 8.0),
            (3.0, 8.0),
        ],
        true,
        t.base,
    );
    t.pencil();
}
