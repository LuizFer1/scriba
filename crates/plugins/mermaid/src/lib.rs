//! Mermaid: os blocos ` ```mermaid ` viram diagramas em SVG, com as cores do
//! tema.

mod diagram;
mod error;
mod palette;

pub use diagram::{Font, Measure, draw};
pub use error::Failure;
pub use palette::{Palette, Rgb};

#[cfg(test)]
mod tests;
