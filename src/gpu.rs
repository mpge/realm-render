use std::{
    collections::{HashMap, hash_map::Entry},
    sync::{Arc, Weak},
};

use crate::{
    Camera2d, Error, Frame, Vec2,
    frame::{self, Layer, Vertex},
    texture::Image,
};

pub(crate) const IMAGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub(crate) struct Gpu {
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl Gpu {
    pub fn new(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Self, Error> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: surface,
            ..Default::default()
        }))?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                required_limits:
                    wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
                ..Default::default()
            }))?;
        Ok(Self {
            adapter,
            device,
            queue,
        })
    }

    pub fn check_extent(&self, width: u32, height: u32) -> Result<(), Error> {
        let limit = self.device.limits().max_texture_dimension_2d;
        if (1..=limit).contains(&width) && (1..=limit).contains(&height) {
            Ok(())
        } else {
            Err(Error::InvalidDimensions)
        }
    }

    pub fn image(&self, width: u32, height: u32, usage: wgpu::TextureUsages) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("2D image"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: IMAGE_FORMAT,
            usage,
            view_formats: &[],
        })
    }
}

fn upload_image(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    width: u32,
    height: u32,
    pixels: &[u8],
) -> wgpu::BindGroup {
    let image = gpu.image(
        width,
        height,
        wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
    );
    gpu.queue.write_texture(
        image.as_image_copy(),
        pixels,
        wgpu::TexelCopyBufferLayout {
            bytes_per_row: Some(width * 4),
            ..Default::default()
        },
        image.size(),
    );
    let view = image.create_view(&Default::default());
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("image and nearest sampler"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

struct GpuLayer {
    projection: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    vertices: Option<wgpu::Buffer>,
}

impl GpuLayer {
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> Self {
        let projection = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("layer projection"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("layer"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: projection.as_entire_binding(),
            }],
        });
        Self {
            projection,
            bind_group,
            vertices: None,
        }
    }

    fn prepare(
        &mut self,
        gpu: &Gpu,
        layer: &Layer,
        size: [u32; 2],
        camera: Camera2d,
    ) -> Result<(), Error> {
        if layer.vertices.is_empty() {
            return Ok(());
        }
        let data = bytemuck::cast_slice(&layer.vertices);
        let bytes = data.len() as u64;
        let limit = gpu.device.limits().max_buffer_size;
        if bytes > limit || layer.vertices.len() > u32::MAX as usize {
            return Err(Error::BufferTooLarge);
        }
        if self.vertices.as_ref().is_none_or(|b| b.size() < bytes) {
            self.vertices = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("batched layer vertices"),
                size: bytes.next_power_of_two().min(limit),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        gpu.queue
            .write_buffer(self.vertices.as_ref().unwrap(), 0, data);
        let scale = Vec2::new(2.0 / size[0] as f32, -2.0 / size[1] as f32) * camera.zoom();
        let offset = Vec2::new(-1.0, 1.0) - camera.origin() * scale;
        gpu.queue.write_buffer(
            &self.projection,
            0,
            bytemuck::bytes_of(&[scale.x, scale.y, offset.x, offset.y]),
        );
        Ok(())
    }
}

struct CachedImage {
    // Holding the weak reference also reserves the Arc's allocation identity.
    source: Weak<Image>,
    binding: wgpu::BindGroup,
}

pub(crate) struct Renderer {
    pipeline: wgpu::RenderPipeline,
    layers: [GpuLayer; 2],
    image_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    atlas: wgpu::BindGroup,
    sprites: HashMap<*const Image, CachedImage>,
}

impl Renderer {
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat) -> Self {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/draw.wgsl"));
        const ATTRIBUTES: [wgpu::VertexAttribute; 3] =
            wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("world and HUD"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &ATTRIBUTES,
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let image_layout = pipeline.get_bind_group_layout(1);
        let sampler = device.create_sampler(&Default::default());
        let atlas = upload_image(
            gpu,
            &image_layout,
            &sampler,
            frame::ATLAS_WIDTH,
            frame::ATLAS_HEIGHT,
            &frame::font_atlas(),
        );
        let layer_layout = pipeline.get_bind_group_layout(0);
        let layers = std::array::from_fn(|_| GpuLayer::new(device, &layer_layout));
        Self {
            pipeline,
            layers,
            image_layout,
            sampler,
            atlas,
            sprites: HashMap::new(),
        }
    }

    pub fn draw(
        &mut self,
        gpu: &Gpu,
        frame: &Frame,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
    ) -> Result<(), Error> {
        self.sprites
            .retain(|_, image| image.source.strong_count() != 0);
        for ((layer, buffers), camera) in frame
            .layers
            .iter()
            .zip(&mut self.layers)
            .zip([frame.camera, Camera2d::default()])
        {
            buffers.prepare(gpu, layer, frame.size(), camera)?;
            for texture in layer.batches.iter().filter_map(|b| b.texture.as_ref()) {
                if let Entry::Vacant(entry) = self.sprites.entry(Arc::as_ptr(&texture.0)) {
                    gpu.check_extent(texture.width(), texture.height())?;
                    let binding = upload_image(
                        gpu,
                        &self.image_layout,
                        &self.sampler,
                        texture.width(),
                        texture.height(),
                        &texture.0.pixels,
                    );
                    entry.insert(CachedImage {
                        source: Arc::downgrade(&texture.0),
                        binding,
                    });
                }
            }
        }

        let [r, g, b, a] = frame.background.map(f64::from);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("2D frame"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: r * a,
                        g: g * a,
                        b: b * a,
                        a,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        for (layer, buffers) in frame.layers.iter().zip(&self.layers) {
            if layer.vertices.is_empty() {
                continue;
            }
            pass.set_vertex_buffer(0, buffers.vertices.as_ref().unwrap().slice(..));
            pass.set_bind_group(0, &buffers.bind_group, &[]);
            for batch in &layer.batches {
                let image = batch
                    .texture
                    .as_ref()
                    .map_or(&self.atlas, |t| &self.sprites[&Arc::as_ptr(&t.0)].binding);
                pass.set_bind_group(1, image, &[]);
                pass.draw(batch.vertices.start as u32..batch.vertices.end as u32, 0..1);
            }
        }
        Ok(())
    }
}
