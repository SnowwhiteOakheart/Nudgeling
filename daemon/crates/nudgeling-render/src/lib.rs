//! Draws the figure and its props with wgpu.
//!
//! [`Renderer`] draws into any texture view of a device that others may use
//! as well; [`gpu::Gpu`] opens that device and the window's surface.
//! What comes out is premultiplied: `encode(color) * alpha` in sRGB.

pub mod backdrop;
mod buffer;
mod figure;
pub mod gpu;
mod holes;
pub mod offscreen;
mod pipelines;
mod props;
mod renderer;
mod scene;
mod targets;
mod textures;

pub use renderer::Renderer;
pub use scene::{Camera, Cover, Light, Lights, Over};
