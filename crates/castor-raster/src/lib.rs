//! The part of CASTOR's painting and printing that needs only egui and a font parser (#489): the page as layers of egui shapes
//! ([`scene`]), the CPU rasteriser that draws it ([`raster`]) and the walker that turns it into vector drawing calls
//! ([`vector`]). Nothing here knows the program: it cannot name it, and the compiler holds that.
//!
//! A crate of its own also so that debug and test builds can optimise it (the root `Cargo.toml`).

pub mod raster;
pub mod scene;
pub mod vector;
