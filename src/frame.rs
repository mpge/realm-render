use std::{
    ops::{Deref, DerefMut, Range},
    sync::Arc,
};

use bytemuck::{Pod, Zeroable};
use font8x8::{BASIC_FONTS, UnicodeFonts};

use crate::{Camera2d, Texture, Vec2};

/// Linear red, green, blue and straight alpha components in the range zero to one.
pub type Color = [f32; 4];

pub(crate) const ATLAS_WIDTH: u32 = 16 * 8;
pub(crate) const ATLAS_HEIGHT: u32 = 8 * 8;
const WHITE_UV: [f32; 2] = [0.5 / ATLAS_WIDTH as f32, 0.5 / ATLAS_HEIGHT as f32];

pub(crate) fn font_atlas() -> Vec<u8> {
    let mut pixels = vec![0; (ATLAS_WIDTH * ATLAS_HEIGHT * 4) as usize];
    for code in 32_u8..127 {
        let glyph = BASIC_FONTS
            .get(char::from(code))
            .expect("Basic Latin glyph");
        for (row, bits) in glyph.into_iter().enumerate() {
            for col in 0..8 {
                let x = usize::from(code % 16) * 8 + col;
                let y = usize::from(code / 16) * 8 + row;
                let offset = (y * ATLAS_WIDTH as usize + x) * 4;
                let alpha = if bits & (1 << col) == 0 { 0 } else { 255 };
                pixels[offset..offset + 4].copy_from_slice(&[255, 255, 255, alpha]);
            }
        }
    }
    // Shapes sample one opaque white texel in the unused control-character area.
    pixels[..4].fill(255);
    pixels
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Vertex {
    position: [f32; 2],
    uv: [f32; 2],
    color: Color,
}

pub(crate) struct Batch {
    pub vertices: Range<usize>,
    pub texture: Option<Texture>,
}

/// An ordered drawing layer. A [`Frame`] draws into its world layer by default.
#[derive(Default)]
pub struct Layer {
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) batches: Vec<Batch>,
}

impl Layer {
    /// Fills an axis-aligned rectangle starting at its top-left corner.
    pub fn rect(&mut self, pos: impl Into<Vec2>, size: impl Into<Vec2>, color: Color) {
        let start = self.vertices.len();
        self.quad(pos.into(), size.into(), WHITE_UV, WHITE_UV, color);
        self.finish_batch(start, None);
    }

    /// Fills a disk centered at `pos` using a 64-segment triangle fan.
    pub fn circle(&mut self, pos: impl Into<Vec2>, radius: f32, color: Color) {
        if !radius.is_finite() || radius <= 0.0 {
            return;
        }
        let start = self.vertices.len();
        let center = pos.into();
        let mut previous = center + Vec2::X * radius;
        const SEGMENTS: usize = 64;
        for i in 1..=SEGMENTS {
            let angle = std::f32::consts::TAU * i as f32 / SEGMENTS as f32;
            let next = center + Vec2::from_angle(angle) * radius;
            self.solid_vertices([center, previous, next], color);
            previous = next;
        }
        self.finish_batch(start, None);
    }

    /// Draws a centered, flat-ended line. Coincident endpoints produce no geometry.
    pub fn line(&mut self, a: impl Into<Vec2>, b: impl Into<Vec2>, width: f32, color: Color) {
        let (a, b) = (a.into(), b.into());
        let Some(direction) = (b - a).try_normalize() else {
            return;
        };
        if !width.is_finite() || width <= 0.0 {
            return;
        }
        let normal = direction.perp() * (width * 0.5);
        let start = self.vertices.len();
        self.solid_vertices(
            [
                a - normal,
                b - normal,
                b + normal,
                a - normal,
                b + normal,
                a + normal,
            ],
            color,
        );
        self.finish_batch(start, None);
    }

    /// Draws the whole texture into a top-left-anchored rectangle with nearest filtering.
    pub fn sprite(&mut self, texture: &Texture, pos: impl Into<Vec2>, size: impl Into<Vec2>) {
        let start = self.vertices.len();
        self.quad(pos.into(), size.into(), [0.0; 2], [1.0; 2], [1.0; 4]);
        self.finish_batch(start, Some(texture));
    }

    /// Draws 8×8 Basic Latin glyphs from the top-left corner at the given scale.
    /// Newlines advance one row, tabs advance four cells, and unsupported glyphs use `?`.
    pub fn text(&mut self, pos: impl Into<Vec2>, scale: f32, color: Color, text: &str) {
        if !scale.is_finite() || scale <= 0.0 {
            return;
        }
        let origin = pos.into();
        let mut pen = origin;
        let cell = 8.0 * scale;
        let start = self.vertices.len();
        for c in text.chars() {
            match c {
                '\n' => {
                    pen.x = origin.x;
                    pen.y += cell;
                }
                '\t' => pen.x += cell * 4.0,
                '\r' => pen.x = origin.x,
                ' ' => pen.x += cell,
                _ => {
                    let code = if c.is_ascii_graphic() { c as u8 } else { b'?' };
                    let u = f32::from(code % 16) / 16.0;
                    let v = f32::from(code / 16) / 8.0;
                    self.quad(
                        pen,
                        Vec2::splat(cell),
                        [u, v],
                        [u + 1.0 / 16.0, v + 1.0 / 8.0],
                        color,
                    );
                    pen.x += cell;
                }
            }
        }
        self.finish_batch(start, None);
    }

    fn solid_vertices<const N: usize>(&mut self, points: [Vec2; N], color: Color) {
        self.vertices.extend(points.map(|p| Vertex {
            position: p.into(),
            uv: WHITE_UV,
            color,
        }));
    }

    fn quad(&mut self, pos: Vec2, size: Vec2, uv0: [f32; 2], uv1: [f32; 2], color: Color) {
        if !size.cmpgt(Vec2::ZERO).all() {
            return;
        }
        let end = pos + size;
        let tl = Vertex {
            position: pos.into(),
            uv: uv0,
            color,
        };
        let tr = Vertex {
            position: [end.x, pos.y],
            uv: [uv1[0], uv0[1]],
            color,
        };
        let br = Vertex {
            position: end.into(),
            uv: uv1,
            color,
        };
        let bl = Vertex {
            position: [pos.x, end.y],
            uv: [uv0[0], uv1[1]],
            color,
        };
        self.vertices.extend([tl, tr, br, tl, br, bl]);
    }

    fn finish_batch(&mut self, start: usize, texture: Option<&Texture>) {
        let end = self.vertices.len();
        if start == end {
            return;
        }
        if let Some(last) = self.batches.last_mut() {
            let same = match (&last.texture, texture) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(&a.0, &b.0),
                _ => false,
            };
            if same {
                last.vertices.end = end;
                return;
            }
        }
        self.batches.push(Batch {
            vertices: start..end,
            texture: texture.cloned(),
        });
    }
}

/// Commands for a single frame. Drawing methods target the camera-transformed world
/// layer. [`Frame::hud`] exposes the same methods in screen space.
pub struct Frame {
    pub(crate) layers: [Layer; 2],
    pub(crate) background: Color,
    pub(crate) camera: Camera2d,
    size: [u32; 2],
}

impl Frame {
    pub(crate) fn new(width: u32, height: u32) -> Self {
        Self {
            layers: Default::default(),
            background: [0.0, 0.0, 0.0, 1.0],
            camera: Camera2d::default(),
            size: [width, height],
        }
    }

    /// Returns the render target width and height in physical pixels.
    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    pub(crate) fn reset(&mut self, width: u32, height: u32) {
        self.size = [width, height];
        self.background = [0.0, 0.0, 0.0, 1.0];
        self.camera = Camera2d::default();
        for layer in &mut self.layers {
            layer.vertices.clear();
            layer.batches.clear();
        }
    }

    /// Sets the background underneath both layers. The default is opaque black.
    pub fn clear(&mut self, color: Color) {
        self.background = color;
    }

    /// Sets the projection for the entire world layer of this frame.
    pub fn set_camera(&mut self, camera: &Camera2d) {
        self.camera = *camera;
    }

    /// Returns the screen-space layer, composited over all world geometry.
    pub fn hud(&mut self) -> &mut Layer {
        &mut self.layers[1]
    }
}

impl Deref for Frame {
    type Target = Layer;
    fn deref(&self) -> &Layer {
        &self.layers[0]
    }
}

impl DerefMut for Frame {
    fn deref_mut(&mut self) -> &mut Layer {
        &mut self.layers[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_materials_batch_without_reordering_layers_or_sprites() {
        let mut f = Frame::new(80, 60);
        let sprite = Texture::from_rgba(1, 1, [255; 4]).unwrap();
        let other = Texture::from_rgba(1, 1, [0; 4]).unwrap();
        f.rect([0.0; 2], [1.0; 2], [1.0; 4]);
        f.hud().circle([0.0; 2], 1.0, [1.0; 4]);
        f.text([0.0; 2], 1.0, [1.0; 4], "A B");
        for t in [&sprite, &sprite.clone(), &other, &sprite] {
            f.sprite(t, [0.0; 2], [1.0; 2]);
        }
        f.line([0.0; 2], [0.0, 4.0], 2.0, [1.0; 4]);
        let ranges: Vec<_> = f.batches.iter().map(|b| b.vertices.clone()).collect();
        assert_eq!(ranges, [0..18, 18..30, 30..36, 36..42, 42..48]);
        assert_eq!(f.hud().batches[0].vertices, 0..192);
        assert_eq!(f.vertices[42].position, [1.0, 0.0]);
        assert_eq!(f.vertices[44].position, [-1.0, 4.0]);
    }

    #[test]
    fn empty_geometry_adds_no_batches() {
        let mut layer = Layer::default();
        layer.rect([1.0; 2], [0.0, 1.0], [1.0; 4]);
        layer.circle([0.0; 2], -1.0, [1.0; 4]);
        layer.line([1.0; 2], [1.0; 2], 4.0, [1.0; 4]);
        layer.text([1.0; 2], 1.0, [1.0; 4], " \n\t");
        assert!(layer.vertices.is_empty());
        assert!(layer.batches.is_empty());
    }

    #[test]
    fn text_layout_handles_newlines_scaling_and_fallback() {
        let mut layer = Layer::default();
        layer.text([2.0, 4.0], 2.0, [1.0; 4], "A\n\t☕?");
        assert_eq!(layer.vertices.len(), 18);
        assert_eq!(layer.vertices[2].position, [18.0, 20.0]);
        assert_eq!(layer.vertices[6].position, [66.0, 20.0]);
        assert_eq!(layer.vertices[6].uv, layer.vertices[12].uv);
    }

    #[test]
    fn reused_frame_starts_with_empty_layers_and_default_camera() {
        let mut f = Frame::new(2, 1);
        f.rect([0.0; 2], [1.0; 2], [1.0; 4]);
        f.hud().text([0.0; 2], 1.0, [1.0; 4], "x");
        f.camera.pan([1.0; 2]);
        f.clear([1.0; 4]);
        f.reset(30, 40);
        assert_eq!(f.size(), [30, 40]);
        assert_eq!(f.camera, Camera2d::default());
        assert_eq!(f.background, [0.0, 0.0, 0.0, 1.0]);
        assert!(
            f.layers
                .iter()
                .all(|l| l.vertices.is_empty() && l.batches.is_empty())
        );
    }
}
