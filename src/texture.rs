use std::{io::Cursor, sync::Arc};

use crate::Error;

pub(crate) struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Immutable, cheaply cloned sRGB image with straight alpha, uploaded on first use.
#[derive(Clone)]
pub struct Texture(pub(crate) Arc<Image>);

impl Texture {
    /// Creates a texture from tightly packed, top-to-bottom RGBA8 rows.
    pub fn from_rgba(width: u32, height: u32, pixels: impl Into<Vec<u8>>) -> Result<Self, Error> {
        let pixels = pixels.into();
        if pixels.len() != rgba_len(width, height)? {
            return Err(Error::InvalidDimensions);
        }
        Ok(Self(Arc::new(Image {
            width,
            height,
            pixels,
        })))
    }

    /// Decodes the first PNG frame, expanding grayscale, palette and transparency to RGBA8.
    /// Decoded image data is subject to the PNG decoder's default memory budget.
    pub fn from_png_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let mut decoder = png::Decoder::new(Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info()?;
        let (width, height) = reader.info().size();
        if rgba_len(width, height)? > png::Limits::default().bytes {
            return Err(png::DecodingError::LimitsExceeded.into());
        }
        let bytes = reader
            .output_buffer_size()
            .ok_or(Error::InvalidDimensions)?;
        let mut data = vec![0; bytes];
        let info = reader.next_frame(&mut data)?;
        reader.finish()?;
        data.truncate(info.buffer_size());
        let pixels = match info.color_type {
            png::ColorType::Rgba => data,
            png::ColorType::Rgb => data
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|&[r, g, b]| [r, g, b, 255])
                .collect(),
            png::ColorType::Grayscale => data.into_iter().flat_map(|g| [g, g, g, 255]).collect(),
            png::ColorType::GrayscaleAlpha => data
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|&[g, a]| [g, g, g, a])
                .collect(),
            png::ColorType::Indexed => unreachable!("normalize_to_color8 expands palettes"),
        };
        Self::from_rgba(info.width, info.height, pixels)
    }

    /// Returns the width in texels.
    pub fn width(&self) -> u32 {
        self.0.width
    }

    /// Returns the height in texels.
    pub fn height(&self) -> u32 {
        self.0.height
    }
}

fn rgba_len(width: u32, height: u32) -> Result<usize, Error> {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .filter(|&n| n > 0 && n <= isize::MAX as usize)
        .ok_or(Error::InvalidDimensions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_mismatched_empty_and_overflowing_images() {
        for (w, h) in [(0, 0), (2, 3), (u32::MAX, u32::MAX)] {
            assert!(matches!(
                Texture::from_rgba(w, h, []),
                Err(Error::InvalidDimensions)
            ));
        }
        assert!(matches!(
            Texture::from_png_bytes(b"invalid"),
            Err(Error::Decode(_))
        ));
    }

    #[test]
    fn png_channels_expand_to_rgba() {
        for (color, data, rgba) in [
            (png::ColorType::Rgb, &[1, 2, 3][..], [1, 2, 3, 255]),
            (png::ColorType::Grayscale, &[42], [42, 42, 42, 255]),
            (png::ColorType::GrayscaleAlpha, &[7, 80], [7, 7, 7, 80]),
            (png::ColorType::Rgba, &[1, 2, 3, 4], [1, 2, 3, 4]),
            (png::ColorType::Indexed, &[0], [5, 6, 7, 128]),
        ] {
            let mut bytes = Vec::new();
            let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
            encoder.set_color(color);
            if color == png::ColorType::Indexed {
                encoder.set_palette([5, 6, 7].as_slice());
                encoder.set_trns([128].as_slice());
            }
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(data).unwrap();
            writer.finish().unwrap();
            let t = Texture::from_png_bytes(&bytes).unwrap();
            assert_eq!((t.width(), t.height()), (1, 1));
            assert_eq!(t.0.pixels, rgba);
            assert!(Texture::from_png_bytes(&bytes[..bytes.len() - 4]).is_err());
        }
    }
}
