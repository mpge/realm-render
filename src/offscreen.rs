use std::{io::BufWriter, path::Path, sync::mpsc};

use crate::{
    Error, Frame,
    gpu::{Gpu, IMAGE_FORMAT, Renderer},
};

/// Draws one frame without opening a window and writes an sRGB, straight-alpha PNG.
///
/// Dimensions are physical pixels. [`Error::Adapter`] indicates that adapter
/// selection failed. The output file is replaced only after the PNG is complete.
pub fn render_to_png(
    width: u32,
    height: u32,
    draw: impl FnOnce(&mut Frame),
    path: impl AsRef<Path>,
) -> Result<(), Error> {
    if width == 0 || height == 0 {
        return Err(Error::InvalidDimensions);
    }
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let gpu = Gpu::new(&instance, None)?;
    gpu.check_extent(width, height)?;

    let row_bytes = width * 4;
    let stride = row_bytes.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let bytes = u64::from(stride) * u64::from(height);
    if bytes > gpu.device.limits().max_buffer_size {
        return Err(Error::BufferTooLarge);
    }
    let target = gpu.image(
        width,
        height,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("PNG readback"),
        size: bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut renderer = Renderer::new(&gpu, IMAGE_FORMAT);
    let mut frame = Frame::new(width, height);
    draw(&mut frame);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    renderer.draw(
        &gpu,
        &frame,
        &mut encoder,
        &target.create_view(&Default::default()),
    )?;
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                bytes_per_row: Some(stride),
                ..Default::default()
            },
        },
        target.size(),
    );
    gpu.queue.submit([encoder.finish()]);

    let slice = readback.slice(..);
    let (tx, rx) = mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
    rx.recv()
        .map_err(|_| Error::Readback)?
        .map_err(|_| Error::Readback)?;
    let mapped = slice.get_mapped_range().map_err(|_| Error::Readback)?;
    let mut pixels = Vec::with_capacity(row_bytes as usize * height as usize);
    for row in mapped.chunks_exact(stride as usize) {
        pixels.extend_from_slice(&row[..row_bytes as usize]);
    }
    drop(mapped);
    readback.unmap();
    straighten_alpha(&mut pixels);

    let path = path.as_ref();
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    let mut encoder = png::Encoder::new(BufWriter::new(file.as_file_mut()), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&pixels)?;
    writer.finish()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

// Blending accumulates premultiplied linear light. PNG stores unassociated sRGB.
fn straighten_alpha(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        if matches!(pixel[3], 0 | 255) {
            continue;
        }
        let alpha = f32::from(pixel[3]) / 255.0;
        for channel in &mut pixel[..3] {
            let encoded = f32::from(*channel) / 255.0;
            let linear = if encoded <= 0.04045 {
                encoded / 12.92
            } else {
                ((encoded + 0.055) / 1.055).powf(2.4)
            };
            let straight = linear / alpha;
            let srgb = if straight <= 0.0031308 {
                12.92 * straight
            } else {
                1.055 * straight.powf(1.0 / 2.4) - 0.055
            };
            *channel = (srgb * 255.0).round() as u8;
        }
    }
}
