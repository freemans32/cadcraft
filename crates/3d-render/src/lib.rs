//! perso-3d (FORK-3D.md): the drawing seen in 3D. [`Scene::of_model`] turns the model space into
//! triangles and segments; [`render`] draws them from a [`Camera`] without a GPU.

mod facade;
mod scene;
mod view;

pub use facade::{Facade, Facades, facades};
pub use scene::{MAX_ITEMS, Scene, Seg, Tri, block_drawing, floor_of, tilted};
pub use view::{Camera, Frame, MAX_SIDE, PERSPECTIVE_FOV, Style, render, render_styled, visible_segments};

#[cfg(test)]
mod tests;
