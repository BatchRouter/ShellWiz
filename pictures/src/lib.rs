//! Desktop pictures drawn by code. They stand on their own so that builds for
//! development can draw them at full speed too.
mod land;
mod paint;
pub mod pointer;
mod scene;
mod shapes;
mod silk;
mod sky;

pub use paint::{FIRST_ACCENT, Rgb, Tint};
pub use scene::{Kind, LEFT_DARK, LEFT_LIGHT, luma, render};
pub use silk::painting;
