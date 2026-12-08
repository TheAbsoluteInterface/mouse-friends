//! Desktop-independent companion behavior, shared by renderer, UI, and tests.
pub const EDITION_NAME: &str = "Public preview";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod detection;
mod ffi;
pub mod gait;
pub mod geometry;
pub mod image;
pub mod motion;
pub mod paths;
pub mod rest;
pub mod settings;
