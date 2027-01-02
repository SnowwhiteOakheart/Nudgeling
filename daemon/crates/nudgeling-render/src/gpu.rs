//! Opens the graphics card and the window's transparent surface.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use wgpu::{
    Adapter, Backends, CompositeAlphaMode, CurrentSurfaceTexture, Device, DeviceDescriptor,
    Dx12SwapchainKind, Features, Instance, InstanceDescriptor, Limits, MemoryHints,
    PowerPreference, PresentMode, Queue, RequestAdapterOptions, Surface, SurfaceConfiguration,
    SurfaceTarget, SurfaceTexture, TextureFormat, TextureUsages, TextureView,
};

#[derive(Debug, thiserror::Error)]
pub enum GpuError {
    #[error("cannot draw into the window: {0}")]
    Surface(#[from] wgpu::CreateSurfaceError),
    #[error("no suitable graphics card: {0}")]
    Adapter(#[from] wgpu::RequestAdapterError),
    #[error("the graphics card does not open: {0}")]
    Device(#[from] wgpu::RequestDeviceError),
    #[error("the graphics card cannot draw into this window")]
    Unsupported,
    /// Driver update, reset, card removed: build a new [`Gpu`] and a new renderer.
    #[error("the graphics card is gone")]
    DeviceLost,
    /// Build a new [`Gpu`] for the window.
    #[error("the window's surface is gone")]
    SurfaceLost,
}

/// Device and queue, without a window.
#[derive(Debug, Clone)]
pub struct Card {
    pub adapter: Adapter,
    pub device: Device,
    pub queue: Queue,
    lost: Arc<AtomicBool>,
}

impl Card {
    /// For pictures without a window.
    pub fn headless(power: PowerPreference) -> Result<Self, GpuError> {
        Self::open(&instance(), None, power)
    }

    fn open(
        instance: &Instance,
        surface: Option<&Surface<'_>>,
        power: PowerPreference,
    ) -> Result<Self, GpuError> {
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            power_preference: power,
            compatible_surface: surface,
            ..RequestAdapterOptions::default()
        }))?;
        // Modest, so that old cards do too, but textures as large as possible.
        let limits = Limits::downlevel_defaults()
            .using_resolution(adapter.limits())
            .using_alignment(adapter.limits());
        let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
            label: Some("nudgeling"),
            required_features: Features::empty(),
            required_limits: limits,
            memory_hints: MemoryHints::MemoryUsage,
            ..DeviceDescriptor::default()
        }))?;
        let info = adapter.get_info();
        tracing::info!(card = %info.name, backend = ?info.backend, "graphics card opened");

        let lost = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&lost);
        device.set_device_lost_callback(move |reason, message| {
            // Also called when the device is dropped in good order.
            if reason != wgpu::DeviceLostReason::Destroyed {
                tracing::warn!(?reason, %message, "the graphics card is gone");
            }
            flag.store(true, Ordering::Relaxed);
        });
        // The default would end the program.
        device.on_uncaptured_error(Arc::new(
            |error: wgpu::Error| tracing::error!(%error, "drawing failed"),
        ));
        Ok(Self {
            adapter,
            device,
            queue,
            lost,
        })
    }

    /// Whether everything made with this device is useless now.
    #[must_use]
    pub fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }
}

/// A window to draw into.
#[derive(Debug)]
pub struct Gpu {
    pub card: Card,
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    stale: bool,
}

/// One picture on its way to the screen; hand it to [`Gpu::present`].
#[derive(Debug)]
pub struct Target {
    pub view: TextureView,
    texture: SurfaceTexture,
}

impl Gpu {
    /// Uses the card that needs less power.
    ///
    /// On Windows the window needs `WS_EX_NOREDIRECTIONBITMAP` (winit:
    /// `with_no_redirection_bitmap`), or the desktop does not shine through.
    pub fn new(
        window: impl Into<SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<Self, GpuError> {
        Self::with_power(window, width, height, PowerPreference::LowPower)
    }

    pub fn with_power(
        window: impl Into<SurfaceTarget<'static>>,
        width: u32,
        height: u32,
        power: PowerPreference,
    ) -> Result<Self, GpuError> {
        let instance = instance();
        let surface = instance.create_surface(window)?;
        let card = Card::open(&instance, Some(&surface), power)?;
        let caps = surface.get_capabilities(&card.adapter);
        let config = SurfaceConfiguration {
            usage: TextureUsages::RENDER_ATTACHMENT,
            format: choose_format(&caps.formats).ok_or(GpuError::Unsupported)?,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: width.max(1),
            height: height.max(1),
            present_mode: PresentMode::AutoVsync,
            desired_maximum_frame_latency: 1,
            alpha_mode: choose_alpha(&caps.alpha_modes),
            view_formats: Vec::new(),
        };
        if config.alpha_mode == CompositeAlphaMode::Opaque {
            tracing::warn!(modes = ?caps.alpha_modes, "the window cannot be transparent");
        }
        let mut gpu = Self {
            card,
            surface,
            config,
            stale: false,
        };
        gpu.configure();
        Ok(gpu)
    }

    /// Format for the renderer and for egui.
    #[must_use]
    pub fn format(&self) -> TextureFormat {
        self.config.format
    }

    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// Whether the desktop shows through.
    #[must_use]
    pub fn is_transparent(&self) -> bool {
        self.config.alpha_mode != CompositeAlphaMode::Opaque
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let limit = self.card.device.limits().max_texture_dimension_2d;
        let size = (width.clamp(1, limit), height.clamp(1, limit));
        if size != self.size() {
            (self.config.width, self.config.height) = size;
            self.stale = true;
        }
    }

    /// The next picture; `None` = leave this frame out (minimized, covered, busy).
    /// After an error everything has to be built anew.
    pub fn acquire(&mut self) -> Result<Option<Target>, GpuError> {
        if self.stale {
            self.configure();
        }
        for attempt in 0..2 {
            if self.card.is_lost() {
                return Err(GpuError::DeviceLost);
            }
            match self.surface.get_current_texture() {
                CurrentSurfaceTexture::Success(texture) => return Ok(Some(Target::new(texture))),
                CurrentSurfaceTexture::Suboptimal(texture) => {
                    self.stale = true;
                    return Ok(Some(Target::new(texture)));
                }
                CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => {
                    return Ok(None);
                }
                CurrentSurfaceTexture::Lost if attempt > 0 => return Err(GpuError::SurfaceLost),
                CurrentSurfaceTexture::Outdated | CurrentSurfaceTexture::Lost => self.configure(),
                CurrentSurfaceTexture::Validation => {
                    self.stale = true;
                    return Ok(None);
                }
            }
        }
        Ok(None)
    }

    /// Waits until everything that was submitted is drawn.
    pub fn finish(&self) {
        let done = (self.card.device).poll(wgpu::PollType::wait_indefinitely());
        if let Err(error) = done {
            tracing::debug!(%error, "the picture is not finished");
        }
    }

    /// Shows the picture; its commands have to be submitted before.
    pub fn present(&self, target: Target) {
        drop(target.view);
        self.card.queue.present(target.texture);
    }

    fn configure(&mut self) {
        self.surface.configure(&self.card.device, &self.config);
        self.stale = false;
    }
}

impl Target {
    fn new(texture: SurfaceTexture) -> Self {
        Self {
            view: texture
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default()),
            texture,
        }
    }
}

fn instance() -> Instance {
    let mut descriptor = InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = Backends::DX12;
        // Only a swapchain for DirectComposition can be transparent.
        descriptor.backend_options.dx12.presentation_system = Dx12SwapchainKind::DxgiFromVisual;
    } else {
        descriptor.backends = Backends::VULKAN | Backends::METAL;
    }
    Instance::new(descriptor)
}

/// Without sRGB, as the finished values are written as they are.
fn choose_format(offered: &[TextureFormat]) -> Option<TextureFormat> {
    [TextureFormat::Bgra8Unorm, TextureFormat::Rgba8Unorm]
        .into_iter()
        .find(|f| offered.contains(f))
        .or_else(|| offered.first().copied())
}

fn choose_alpha(offered: &[CompositeAlphaMode]) -> CompositeAlphaMode {
    // `Inherit` leaves it to the window system, which on X11 and Wayland means
    // premultiplied, too.
    [
        CompositeAlphaMode::PreMultiplied,
        CompositeAlphaMode::Inherit,
        CompositeAlphaMode::PostMultiplied,
    ]
    .into_iter()
    .find(|m| offered.contains(m))
    .unwrap_or(CompositeAlphaMode::Opaque)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_plain_formats_and_transparency() {
        use {CompositeAlphaMode as A, TextureFormat as F};
        assert_eq!(
            choose_format(&[F::Bgra8UnormSrgb, F::Rgba8Unorm]),
            Some(F::Rgba8Unorm)
        );
        assert_eq!(choose_format(&[F::Bgra8UnormSrgb]), Some(F::Bgra8UnormSrgb));
        assert_eq!(choose_format(&[]), None);
        assert_eq!(
            choose_alpha(&[A::Opaque, A::Inherit, A::PreMultiplied]),
            A::PreMultiplied
        );
        assert_eq!(choose_alpha(&[A::Opaque, A::Inherit]), A::Inherit);
        assert_eq!(choose_alpha(&[A::Opaque]), A::Opaque);
    }
}
