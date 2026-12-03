use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

use crate::{
    Error, Frame, Input,
    gpu::{Gpu, Renderer},
};

/// Initial title and client area of the game window.
#[derive(Clone, Debug)]
pub struct WindowConfig {
    /// Window title.
    pub title: String,
    /// Initial client width in physical pixels.
    pub width: u32,
    /// Initial client height in physical pixels.
    pub height: u32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: "Realm".into(),
            width: 960,
            height: 540,
        }
    }
}

/// Game callbacks executed on the event-loop thread for each drawable frame.
pub trait Game2d {
    /// Advances game state with accumulated input and wall time since the previous
    /// update. The first update and the first after resuming have a zero delta.
    fn update(&mut self, input: &Input, dt: Duration);
    /// Records the frame's world and HUD drawing commands.
    fn draw(&mut self, frame: &mut Frame);
}

/// Opens a native window on the main thread and runs until it closes or rendering fails.
pub fn run(config: WindowConfig, game: impl Game2d) -> Result<(), Error> {
    if config.width == 0 || config.height == 0 {
        return Err(Error::InvalidDimensions);
    }
    let event_loop = EventLoop::new()?;
    let mut app = App {
        game,
        config,
        active: None,
        input: Input::default(),
        error: None,
    };
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

struct ActiveWindow {
    window: Arc<Window>,
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    gpu: Gpu,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    frame: Frame,
    last_update: Option<Instant>,
    retry_at: Option<Instant>,
    occluded: bool,
}

fn surface_config(
    surface: &wgpu::Surface<'_>,
    gpu: &Gpu,
    size: PhysicalSize<u32>,
) -> Result<wgpu::SurfaceConfiguration, Error> {
    let mut config = surface
        .get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1))
        .ok_or(Error::SurfaceUnavailable)?;
    if let Some(format) = surface
        .get_capabilities(&gpu.adapter)
        .formats
        .into_iter()
        .find(wgpu::TextureFormat::is_srgb)
    {
        config.format = format;
    }
    config.present_mode = wgpu::PresentMode::Fifo;
    Ok(config)
}

impl ActiveWindow {
    fn new(event_loop: &ActiveEventLoop, settings: &WindowConfig) -> Result<Self, Error> {
        let attributes = Window::default_attributes()
            .with_title(&settings.title)
            .with_inner_size(PhysicalSize::new(settings.width, settings.height));
        let window = Arc::new(event_loop.create_window(attributes)?);
        window.set_ime_allowed(true);
        let size = window.inner_size();
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle_from_env(
                Box::new(event_loop.owned_display_handle()),
            ));
        let surface = instance.create_surface(window.clone())?;
        let gpu = Gpu::new(&instance, Some(&surface))?;
        let config = surface_config(&surface, &gpu, size)?;
        let renderer = Renderer::new(&gpu, config.format);
        let mut active = Self {
            window,
            instance,
            surface,
            gpu,
            config,
            renderer,
            frame: Frame::new(size.width, size.height),
            last_update: None,
            retry_at: None,
            occluded: false,
        };
        active.resize(size)?;
        Ok(active)
    }

    fn resize(&mut self, size: PhysicalSize<u32>) -> Result<(), Error> {
        self.config.width = size.width;
        self.config.height = size.height;
        if size.width == 0 || size.height == 0 {
            self.last_update = None;
        } else {
            self.gpu.check_extent(size.width, size.height)?;
            self.surface.configure(&self.gpu.device, &self.config);
        }
        Ok(())
    }

    fn drawable(&self) -> bool {
        !self.occluded && self.config.width > 0 && self.config.height > 0
    }

    fn redraw(&mut self, game: &mut impl Game2d, input: &mut Input) -> Result<(), Error> {
        if !self.drawable() {
            return Ok(());
        }
        use wgpu::CurrentSurfaceTexture as Surface;
        let (output, suboptimal) = match self.surface.get_current_texture() {
            Surface::Success(output) => (output, false),
            Surface::Suboptimal(output) => (output, true),
            Surface::Timeout | Surface::Occluded => {
                self.retry_at = Some(Instant::now() + Duration::from_millis(100));
                self.last_update = None;
                return Ok(());
            }
            Surface::Outdated => return self.resize(self.window.inner_size()),
            Surface::Lost => {
                self.surface = self.instance.create_surface(self.window.clone())?;
                let config = surface_config(&self.surface, &self.gpu, self.window.inner_size())?;
                if config.format != self.config.format {
                    self.renderer = Renderer::new(&self.gpu, config.format);
                }
                self.config = config;
                return self.resize(self.window.inner_size());
            }
            Surface::Validation => return Err(Error::SurfaceUnavailable),
        };
        let now = Instant::now();
        let dt = self
            .last_update
            .replace(now)
            .map_or(Duration::ZERO, |previous| now - previous);
        game.update(input, dt);
        input.end_update();
        self.frame.reset(self.config.width, self.config.height);
        game.draw(&mut self.frame);
        let view = output.texture.create_view(&Default::default());
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        self.renderer
            .draw(&self.gpu, &self.frame, &mut encoder, &view)?;
        self.gpu.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        self.gpu.queue.present(output);
        if suboptimal {
            self.resize(self.window.inner_size())?;
        }
        Ok(())
    }
}

struct App<G> {
    game: G,
    config: WindowConfig,
    active: Option<ActiveWindow>,
    input: Input,
    error: Option<Error>,
}

impl<G: Game2d> ApplicationHandler for App<G> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.active.is_none() {
            match ActiveWindow::new(event_loop, &self.config) {
                Ok(active) => self.active = Some(active),
                Err(error) => {
                    self.error = Some(error);
                    event_loop.exit();
                }
            }
        }
    }

    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.active = None;
        self.input.release_all();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(active) = &mut self.active else {
            return;
        };
        if active.window.id() != id {
            return;
        }
        self.input.handle(&event);
        let result = match event {
            WindowEvent::CloseRequested | WindowEvent::Destroyed => {
                event_loop.exit();
                Ok(())
            }
            WindowEvent::Resized(size) => active.resize(size),
            WindowEvent::RedrawRequested => active.redraw(&mut self.game, &mut self.input),
            WindowEvent::Occluded(value) => {
                active.occluded = value;
                active.last_update = None;
                Ok(())
            }
            _ => Ok(()),
        };
        if let Err(error) = result {
            self.error = Some(error);
            event_loop.exit();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(ControlFlow::Wait);
        let Some(active) = &mut self.active else {
            return;
        };
        if active.drawable() {
            if let Some(at) = active.retry_at
                && at > Instant::now()
            {
                event_loop.set_control_flow(ControlFlow::WaitUntil(at));
            } else {
                active.retry_at = None;
                active.window.request_redraw();
            }
        }
    }
}
