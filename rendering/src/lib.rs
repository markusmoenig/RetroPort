use anyhow::{Context, Result, bail};
use retroport_emulation::Frame;
use wgpu::{self as gpu, CurrentSurfaceTexture};

#[derive(Default)]
pub struct UiFrame {
    pub shapes: Vec<egui::ClippedPrimitive>,
    pub textures: egui::TexturesDelta,
    pub pixels_per_point: f32,
    pub toolbar_height: f32,
}

pub struct Renderer {
    surface: gpu::Surface<'static>,
    device: gpu::Device,
    queue: gpu::Queue,
    config: gpu::SurfaceConfiguration,
    size: [u32; 2],
    pipeline: gpu::RenderPipeline,
    sampler: gpu::Sampler,
    screen: Option<Screen>,
    ui: egui_wgpu::Renderer,
}

struct Screen {
    texture: gpu::Texture,
    bindings: gpu::BindGroup,
}

pub fn metal_instance() -> gpu::Instance {
    gpu::Instance::new(gpu::InstanceDescriptor {
        backends: gpu::Backends::METAL,
        ..gpu::InstanceDescriptor::new_without_display_handle()
    })
}

impl Renderer {
    pub async fn new(
        instance: &gpu::Instance,
        surface: gpu::Surface<'static>,
        size: [u32; 2],
    ) -> Result<Self> {
        let adapter = instance
            .request_adapter(&gpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .context("Find a Metal adapter")?;
        let adapter_limits = adapter.limits();
        let mut limits = gpu::Limits::default().using_resolution(adapter_limits.clone());
        limits.max_inter_stage_shader_variables = limits
            .max_inter_stage_shader_variables
            .min(adapter_limits.max_inter_stage_shader_variables);
        let (device, queue) = adapter
            .request_device(&gpu::DeviceDescriptor {
                required_limits: limits,
                ..Default::default()
            })
            .await?;
        let mut config = surface
            .get_default_config(&adapter, size[0].max(1), size[1].max(1))
            .context("Configure the window surface")?;
        if let Some(format) = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(gpu::TextureFormat::is_srgb)
        {
            config.format = format;
        }
        config.present_mode = gpu::PresentMode::Fifo;
        surface.configure(&device, &config);

        let shader = device.create_shader_module(gpu::include_wgsl!("frame.wgsl"));
        let pipeline = device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
            label: Some("Game Boy framebuffer"),
            layout: None,
            vertex: gpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(gpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(config.format.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&gpu::SamplerDescriptor::default());
        let ui = egui_wgpu::Renderer::new(&device, config.format, Default::default());

        Ok(Self {
            surface,
            device,
            queue,
            config,
            size,
            pipeline,
            sampler,
            screen: None,
            ui,
        })
    }

    pub fn resize(&mut self, size: [u32; 2]) {
        self.size = size;
        if size[0] > 0 && size[1] > 0 {
            self.config.width = size[0];
            self.config.height = size[1];
            self.surface.configure(&self.device, &self.config);
        }
    }

    pub fn draw(&mut self, frame: Option<&Frame>, ui_frame: UiFrame) -> Result<()> {
        for (id, deltas) in &ui_frame.textures.set {
            for delta in deltas {
                self.ui
                    .update_texture(&self.device, &self.queue, *id, delta);
            }
        }
        let result = self.present(frame.filter(|frame| !frame.pixels.is_empty()), &ui_frame);
        for id in &ui_frame.textures.free {
            self.ui.free_texture(id);
        }
        result
    }

    fn present(&mut self, frame: Option<&Frame>, ui_frame: &UiFrame) -> Result<()> {
        if self.size[0] == 0 || self.size[1] == 0 {
            return Ok(());
        }
        let (output, suboptimal) = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(texture) => (texture, false),
            CurrentSurfaceTexture::Suboptimal(texture) => (texture, true),
            CurrentSurfaceTexture::Outdated => {
                self.resize(self.size);
                return Ok(());
            }
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => return Ok(()),
            CurrentSurfaceTexture::Lost => bail!("The Metal surface was lost"),
            CurrentSurfaceTexture::Validation => bail!("The Metal surface failed validation"),
        };

        let view = output
            .texture
            .create_view(&gpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&gpu::CommandEncoderDescriptor::default());
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.size[0], self.size[1]],
            pixels_per_point: ui_frame.pixels_per_point,
        };
        let callbacks = self.ui.update_buffers(
            &self.device,
            &self.queue,
            &mut encoder,
            &ui_frame.shapes,
            &screen,
        );
        if let Some(frame) = frame {
            self.upload(frame);
            let mut pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                color_attachments: &[Some(gpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: gpu::Operations {
                        load: gpu::LoadOp::Clear(gpu::Color::BLACK),
                        store: gpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            let top = ((ui_frame.toolbar_height * ui_frame.pixels_per_point).ceil() as u32)
                .min(self.size[1] - 1);
            let area = [self.size[0], self.size[1] - top];
            let (x, y, width, height) = viewport(area, frame);
            pass.set_viewport(x, y + top as f32, width, height, 0.0, 1.0);
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.screen.as_ref().unwrap().bindings, &[]);
            pass.draw(0..3, 0..1);
        }
        let load = if frame.is_some() {
            gpu::LoadOp::Load
        } else {
            gpu::LoadOp::Clear(gpu::Color::BLACK)
        };
        let pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
            color_attachments: &[Some(gpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: gpu::Operations {
                    load,
                    store: gpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        self.ui
            .render(&mut pass.forget_lifetime(), &ui_frame.shapes, &screen);
        self.queue
            .submit(callbacks.into_iter().chain([encoder.finish()]));
        self.queue.present(output);
        if suboptimal {
            self.resize(self.size);
        }
        Ok(())
    }

    fn upload(&mut self, frame: &Frame) {
        let extent = gpu::Extent3d {
            width: frame.width,
            height: frame.height,
            depth_or_array_layers: 1,
        };
        if self
            .screen
            .as_ref()
            .is_none_or(|screen| screen.texture.size() != extent)
        {
            self.screen = Some(self.create_screen(extent));
        }
        self.queue.write_texture(
            self.screen.as_ref().unwrap().texture.as_image_copy(),
            &frame.pixels,
            gpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(frame.width * 4),
                rows_per_image: None,
            },
            extent,
        );
    }

    fn create_screen(&self, extent: gpu::Extent3d) -> Screen {
        let texture = self.device.create_texture(&gpu::TextureDescriptor {
            label: Some("Game frame"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: gpu::TextureDimension::D2,
            format: gpu::TextureFormat::Bgra8UnormSrgb,
            usage: gpu::TextureUsages::COPY_DST | gpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&gpu::TextureViewDescriptor::default());
        let bindings = self.device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("Game texture and nearest sampler"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                gpu::BindGroupEntry {
                    binding: 0,
                    resource: gpu::BindingResource::TextureView(&view),
                },
                gpu::BindGroupEntry {
                    binding: 1,
                    resource: gpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        Screen { texture, bindings }
    }
}

fn viewport(size: [u32; 2], frame: &Frame) -> (f32, f32, f32, f32) {
    let window_width = size[0] as f32;
    let window_height = size[1] as f32;
    let nominal_height = frame.height as f32;
    let nominal_width = if frame.aspect.is_finite() && frame.aspect > 0.0 {
        nominal_height * frame.aspect
    } else {
        frame.width as f32
    };
    let fit = (window_width / nominal_width).min(window_height / nominal_height);
    let scale = if fit >= 1.0 { fit.floor() } else { fit };
    let width = (nominal_width * scale).round().clamp(1.0, window_width);
    let height = (nominal_height * scale).round().clamp(1.0, window_height);
    (
        ((window_width - width) / 2.0).floor(),
        ((window_height - height) / 2.0).floor(),
        width,
        height,
    )
}
