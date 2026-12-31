//! How much of the picture is drawn, as chosen in the options: shadows, how fine they are, and the shape of the coverings.

use std::sync::atomic::{AtomicU8, Ordering};

/// No shadows, coverings flat.
pub const LOW: u8 = 0;
/// Shadows, coverings with their shape.
pub const BALANCED: u8 = 1;
/// The same, with shadows twice as fine.
pub const BEST: u8 = 2;

static LEVEL: AtomicU8 = AtomicU8::new(BALANCED);

/// Takes effect on the next scene built: whoever keeps scenes counts the level in what tells them apart.
pub fn set(level: u8) {
    LEVEL.store(level.min(BEST), Ordering::Relaxed);
}

pub fn level() -> u8 {
    LEVEL.load(Ordering::Relaxed)
}

/// The side of the picture of the sun's view, texels.
pub fn shadow_side() -> u32 {
    if level() == BEST { 4096 } else { 2048 }
}
