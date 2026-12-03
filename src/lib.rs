//! Windowed and offscreen 2D drawing with batched world and HUD layers.
//!
//! Coordinates increase right and down. The default camera maps one world unit to
//! one physical pixel. Draw calls preserve their order within each layer. The HUD
//! is always drawn last.
//!
//! ```no_run
//! use realm_render::{Frame, Game2d, Input, KeyCode, Vec2, WindowConfig, run};
//! use std::time::Duration;
//!
//! struct Game { pos: Vec2 }
//! impl Game2d for Game {
//!     fn update(&mut self, input: &Input, dt: Duration) {
//!         if input.key_down(KeyCode::ArrowRight) {
//!             self.pos.x += 120.0 * dt.as_secs_f32();
//!         }
//!     }
//!     fn draw(&mut self, frame: &mut Frame) {
//!         frame.circle(self.pos, 12.0, [1.0, 0.5, 0.0, 1.0]);
//!         frame.hud().text([8.0, 8.0], 2.0, [1.0; 4], "Arrow keys");
//!     }
//! }
//! run(WindowConfig::default(), Game { pos: Vec2::splat(80.0) })?;
//! # Ok::<(), realm_render::Error>(())
//! ```
//!
//! # Not yet
//!
//! The built-in bitmap font covers printable Basic Latin. Font shaping and
//! additional scripts are outside this first 2D renderer.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod camera;
mod frame;
mod gpu;
mod input;
mod offscreen;
mod texture;
mod window;

pub use camera::Camera2d;
pub use frame::{Color, Frame, Layer};
pub use glam::Vec2;
pub use input::{Click, Input};
pub use offscreen::render_to_png;
pub use texture::Texture;
pub use window::{Game2d, WindowConfig, run};
pub use winit::{event::MouseButton, keyboard::KeyCode};

/// Errors returned when loading an image, opening a window, or rendering a frame.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The window event loop could not be created or run.
    #[error(transparent)]
    EventLoop(#[from] winit::error::EventLoopError),
    /// The operating system could not create the window.
    #[error(transparent)]
    Window(#[from] winit::error::OsError),
    /// The window could not be attached to a graphics surface.
    #[error(transparent)]
    Surface(#[from] wgpu::CreateSurfaceError),
    /// No compatible adapter was found.
    #[error(transparent)]
    Adapter(#[from] wgpu::RequestAdapterError),
    /// The adapter could not create the requested device.
    #[error(transparent)]
    Device(#[from] wgpu::RequestDeviceError),
    /// The surface could not be configured or acquired.
    #[error("the window surface is unavailable")]
    SurfaceUnavailable,
    /// Image or window dimensions were zero, too large, or inconsistent with the pixels.
    #[error("invalid image or window dimensions, or incorrect RGBA byte count")]
    InvalidDimensions,
    /// The requested vertex data or readback exceeds the device's buffer limits.
    #[error("frame data exceeds the device buffer limit")]
    BufferTooLarge,
    /// Waiting for submitted GPU work failed.
    #[error(transparent)]
    Poll(#[from] wgpu::PollError),
    /// The rendered pixels could not be mapped for reading.
    #[error("could not read the rendered pixels")]
    Readback,
    /// A PNG could not be decoded.
    #[error(transparent)]
    Decode(#[from] png::DecodingError),
    /// A PNG could not be encoded.
    #[error(transparent)]
    Encode(#[from] png::EncodingError),
    /// The output file could not be created or written.
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
