//! perso-3d (FORK-3D.md): the drawing seen in 3D. [`Scene::of_model`] turns the model space into
//! triangles and segments; [`render`] draws them from a [`Camera`] without a GPU.

pub mod card;
pub mod quality;
mod ceilings;
mod conflicts;
mod devices;
mod doors;
mod edges;
mod energy;
mod facade;
mod fences;
pub mod finish;
mod fixtures;
mod glazing;
mod heaters;
mod holes;
mod lift;
mod metalwork;
mod tiles;
mod light;
mod mounts;
mod runs;
mod scene;
mod shapes;
mod solar;
mod supports;
mod underfloor;
mod view;
mod water;

pub use conflicts::{Body, Conflict, conflicts};
pub use facade::{Facade, Facades, facades};
pub use holes::{Hole, holes};
pub use scene::{DEFAULT_ALTITUDE_MM, MAX_ITEMS, Scene, Seg, Tri, VIEW_APP, block_drawing, floor_of, strokes, tilted};
pub use view::{Camera, Frame, MAX_SIDE, PERSPECTIVE_FOV, Style, render, render_styled, visible_segments};

#[cfg(test)]
mod tests;
mod trays;
mod turns;
