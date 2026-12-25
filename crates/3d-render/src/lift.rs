//! A lift: its car at the lowest floor, the counterweight that is then at the top, their guides and cables from the pit to the slab over the shaft,
//! and a landing door at every floor served. The walls of the shaft are the plan's own.

use cadcraft_doc::{Drawing, ElevatorParams, Entity, LiftDoor};
use cadcraft_geom::Vec2;

use crate::scene::{Ink, Scene};
use crate::shapes::{Axis, Kit, Of, Span};

/// The sheet of the car, a leaf of a door, and what frames a landing door, mm.
const SHELL_MM: f64 = 30.0;
const LEAF_MM: f64 = 40.0;
const FRAME_MM: f64 = 60.0;
/// The least room beside the car the plan draws the counterweight in, mm.
const WEIGHT_ROOM_MM: f64 = 200.0;

/// The floors served, mm over the lowest: the levels of the drawing when they are as many as the lift says, else at equal heights.
fn landings(d: &Drawing, e: &Entity, p: &ElevatorParams) -> Vec<f64> {
    let foot = d.level_elevation_mm(e) + p.elevation_mm;
    let mut z: Vec<f64> = d.levels.iter().map(|l| l.elevation_mm - foot).filter(|z| (-1.0..=p.travel_mm + 1.0).contains(z)).collect();
    if z.len() == p.stops {
        z.sort_by(f64::total_cmp);
        return z;
    }
    let step = p.travel_mm / p.stops.saturating_sub(1).max(1) as f64;
    (0..p.stops).map(|k| step * k as f64).collect()
}

impl Kit<'_> {
    /// The leaves of a door shut, `x` across them, `foot` its sill.
    fn lift_door(&mut self, p: &ElevatorParams, x: Span, foot: f64) {
        let (half, z) = (p.door_mm / 2.0, (foot, foot + p.door_height_mm));
        // Two leaves that meet in the middle, or two that slide one behind the other.
        let gap = if p.door == LiftDoor::Centre { 2.0 } else { 1.0 };
        self.block(x, (-half, -gap), z, Of::Chrome);
        self.block(x, (gap, half), z, Of::Chrome);
    }

    /// The door of a floor in its frame, `x` from the inner face of the shaft.
    fn landing(&mut self, p: &ElevatorParams, x: Span, foot: f64) {
        let (half, top) = (p.door_mm / 2.0, foot + p.door_height_mm);
        self.block(x, (-half - FRAME_MM, -half), (foot, top + FRAME_MM), Of::Steel);
        self.block(x, (half, half + FRAME_MM), (foot, top + FRAME_MM), Of::Steel);
        self.block(x, (-half, half), (top, top + FRAME_MM), Of::Steel);
        self.lift_door(p, x, foot);
    }

    fn car(&mut self, p: &ElevatorParams, (a, b): (Vec2, Vec2)) {
        let (x, y, z, s) = ((a.x, b.x), (a.y, b.y), (0.0, p.car_height_mm), SHELL_MM);
        let wide = (y.0 - s, y.1 + s);
        self.block(x, wide, (-2.0 * s, 0.0), Of::Dark);
        self.block(x, wide, (z.1, z.1 + 2.0 * s), Of::Panel);
        for side in [(y.0 - s, y.0), (y.1, y.1 + s)] {
            self.block(x, side, z, Of::Panel);
        }
        let half = p.door_mm / 2.0;
        // The front, and the back when one goes through: a door between two returns.
        let ends: &[Span] = if p.through { &[(x.0 - LEAF_MM, x.0), (x.1, x.1 + LEAF_MM)] } else { &[(x.0 - LEAF_MM, x.0)] };
        for &end in ends {
            for side in [(wide.0, -half), (half, wide.1)] {
                self.block(end, side, z, Of::Panel);
            }
            self.block(end, (-half, half), (p.door_height_mm.min(z.1 - 1.0), z.1), Of::Panel);
            self.lift_door(p, end, 0.0);
        }
        if !p.through {
            self.block((x.1, x.1 + s), wide, z, Of::Panel);
        }
    }

    fn lift(&mut self, p: &ElevatorParams, floors: &[f64]) {
        let [shaft, car] = p.plan_mm();
        let (low, high) = (-p.pit_mm, p.travel_mm + p.headroom_mm);
        self.car(p, car);
        // The guides of the car, one each side.
        let mid = (car.0.x + car.1.x) / 2.0;
        for (y, out) in [(car.0.y - SHELL_MM, -1.0), (car.1.y + SHELL_MM, 1.0)] {
            let far = y + out * FRAME_MM;
            self.block((mid - 8.0, mid + 8.0), (y.min(far), y.max(far)), (low, high), Of::Steel);
        }
        let roof = p.car_height_mm + 2.0 * SHELL_MM;
        for x in [mid - 60.0, mid + 60.0] {
            self.rod((x, 0.0, 0.0), Axis::Z, (roof, high), 6.0, Of::Dark);
        }
        // The counterweight where the plan has it, at the top while the car is at the bottom.
        let room = if p.weight_right { (shaft.0.y, car.0.y) } else { (car.1.y, shaft.1.y) };
        if room.1 - room.0 >= WEIGHT_ROOM_MM {
            let (y, thick) = ((room.0 + room.1) / 2.0, (room.1 - room.0 - 100.0).min(250.0) / 2.0);
            let long = (p.car_depth_mm * 0.3).min(600.0);
            self.block((mid - long, mid + long), (y - thick, y + thick), (p.travel_mm, p.travel_mm + 0.8 * p.car_height_mm), Of::Dark);
            for x in [mid - long - 30.0, mid + long + 14.0] {
                self.block((x, x + 16.0), (y - 25.0, y + 25.0), (low, high), Of::Steel);
            }
        }
        for &z in floors {
            self.landing(p, (0.0, LEAF_MM), z);
            if p.through {
                self.landing(p, (shaft.1.x - LEAF_MM, shaft.1.x), z);
            }
        }
    }
}

impl Scene {
    pub(crate) fn elevator(&mut self, d: &Drawing, e: &Entity, p: &ElevatorParams, place: &dyn Fn(Vec2) -> Vec2, ink: Ink) {
        let floors = landings(d, e, p);
        Kit { scene: self, place, z0: p.elevation_mm, mm: p.units.mm_per_unit, ink, handle: e.handle }.lift(p, &floors);
    }
}
