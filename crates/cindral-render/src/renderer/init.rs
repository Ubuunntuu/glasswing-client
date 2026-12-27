// SPDX-License-Identifier: MIT OR Apache-2.0

//! Building the renderer: the device, the surface and every pass.

use std::sync::Arc;

use cindral_mesh::item::ItemMesh;
use cindral_world::ChunkMap;
use winit::window::Window;

use super::next_frame::FramePlaces;
use super::pipelines::{
    create_overlay_pipeline_with_entry, create_placed_item_pipeline, create_terrain_pipeline,
    ChunkPipelines, TerrainPipelineState, TERRAIN_WGSL,
};
use super::resources;
use super::surface::{
    create_depth, create_offscreen, present_mode, request_adapter, request_device,
    FRAME_LATENCY_UNCONSTRAINED,
};
use super::textures::{create_font_bind_group, create_terrain_bind_group};
use super::Renderer;
use super::{indirect, submit};
use super::{DEFAULT_MIPMAP_LEVELS, OVERLAY_MIN_BYTES};
use crate::adapter::AdapterSummary;
use crate::batch_buffer::BatchBuffer;
use crate::border::BorderRenderer;
use crate::cave_graph::CaveGraph;
use crate::chunk_pass::{cutout_layers, QuadIndices};
use crate::clouds::CloudRenderer;
use crate::dynamic_blocks::MovingBlocksPass;
use crate::dynamic_lights::DynamicLightSet;
use crate::entity_pass::EntityRenderer;
use crate::environment::RenderEnvironment;
use crate::error::RenderError;
use crate::frame_pacing::FramePacingTracker;
use crate::gpu_timer::{DrawCallStats, GpuTimer};
use crate::hires_blocks::HiresBlocks;
use crate::items::{DynamicMesh, GlintPass, IconAtlas, PlacedItemPass, WorldGlint};
use crate::layer_set::LayerSet;
use crate::lightmap::TorchFlicker;
use crate::motion_blur::MotionBlur;
use crate::nametag::NametagRenderer;
use crate::outline::{LineRenderer, MAX_DEBUG_LINES, SELECTION_EDGES};
use crate::overlays::{ScreenOverlays, ScreenRenderer};
use crate::panorama::PanoramaRenderer;
use crate::particles::ParticleRenderer;
use crate::render_scale::RenderScale;
use crate::scene_blur::SceneBlur;
use crate::side_by_side::{finish, side_by_side};
use crate::sky::SkyRenderer;
use crate::texture::{fallback_texture_data, TEXTURE_SIZE};
use crate::ui_pass::{self, UiPass};
use crate::weather::WeatherRenderer;

/// Bytes of one page of the chunk vertex arena: about 1.5 M vertices, the
/// opaque geometry of a few hundred columns (perf 3, P3-2b).
const ARENA_PAGE_BYTES: u64 = 64 << 20;

/// The passes built side by side.
struct Passes {
    terrain: [wgpu::RenderPipeline; 4],
    chunks: ChunkPipelines,
    placed: wgpu::RenderPipeline,
    flat: (wgpu::RenderPipeline, wgpu::RenderPipeline, NametagRenderer),
    gui: (wgpu::RenderPipeline, wgpu::RenderPipeline, GlintPass),
    outside: (SkyRenderer, CloudRenderer),
    border: BorderRenderer,
    panorama: PanoramaRenderer,
    entities: EntityRenderer,
    lines: (LineRenderer, LineRenderer),
    weather: WeatherRenderer,
    particles: ParticleRenderer,
    screen: ScreenRenderer,
    blur: SceneBlur,
    scale: RenderScale,
    world_glint: WorldGlint,
}

impl Renderer {
    /// Creates a renderer that presents to `window`.
    ///
    /// `instance` must be created with the window's display handle, e.g.
    /// `InstanceDescriptor::new_with_display_handle_from_env`. The surface is
    /// configured with the adapter's preferred format and vsync behaviour.
    pub fn new_windowed(
        instance: wgpu::Instance,
        window: Arc<Window>,
    ) -> Result<Self, RenderError> {
        let size = window.inner_size();
        let width = size.width.max(1);
        let height = size.height.max(1);
        let surface = instance
            .create_surface(window.clone())
            .map_err(|error| RenderError::Surface(format!("{error:?}")))?;
        let adapter = request_adapter(&instance, Some(&surface))?;
        let (device, queue) = request_device(&adapter)?;
        let mut config = surface
            .get_default_config(&adapter, width, height)
            .ok_or(RenderError::NoSurfaceConfig)?;
        // The 1.8 client does all its colour arithmetic on the stored 8-bit
        // values (texel x biome tint x light, fog mixes, blending) and never
        // asks for an sRGB framebuffer. An sRGB surface would encode those
        // products a second time and wash every colour out, so the surface
        // keeps the plain format and the textures are sampled as stored.
        config.format = config.format.remove_srgb_suffix();
        // The F2 screenshot copies the presented frame, when the surface
        // allows it.
        if surface
            .get_capabilities(&adapter)
            .usages
            .contains(wgpu::TextureUsages::COPY_SRC)
        {
            config.usage |= wgpu::TextureUsages::COPY_SRC;
        }
        // The "Max Framerate" option paces the frames; the "Use VSync" option
        // decides whether the display refresh does too (`set_vsync`). Start
        // without, as the first frame has not read the options yet.
        config.present_mode = present_mode(false);
        config.desired_maximum_frame_latency = FRAME_LATENCY_UNCONSTRAINED;
        let format = config.format;
        surface.configure(&device, &config);

        let info = adapter.get_info();
        tracing::info!(
            backend = ?info.backend,
            adapter = %info.name,
            vendor = info.vendor,
            device_type = ?info.device_type,
            driver = %info.driver,
            driver_info = %info.driver_info,
            format = ?config.format,
            present_mode = ?config.present_mode,
            desired_maximum_frame_latency = config.desired_maximum_frame_latency,
            width = config.width,
            height = config.height,
            usages = ?config.usage,
            "WGPU presentation surface initialized"
        );

        Self::create(
            instance,
            Some(window),
            Some(surface),
            Some(config),
            device,
            queue,
            width,
            height,
            format,
            AdapterSummary::of(&adapter),
        )
    }

    /// Creates an offscreen renderer of `width`×`height`.
    ///
    /// The colour target is `Rgba8Unorm`, matching the PNG written by the
    /// client. [`Renderer::read_pixels`] is only available in this mode.
    pub fn new_offscreen(width: u32, height: u32) -> Result<Self, RenderError> {
        let width = width.max(1);
        let height = height.max(1);
        // Direct3D 12 on Windows, as the window uses: the Vulkan driver of
        // Intel's integrated GPUs crashes on the official textures. The
        // environment still wins, so `WGPU_BACKEND` picks the backend here as
        // it does for the window.
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        descriptor.flags = crate::adapter::instance_flags();
        let instance = wgpu::Instance::new(descriptor.with_env());
        let adapter = request_adapter(&instance, None)?;
        let (device, queue) = request_device(&adapter)?;
        Self::create(
            instance,
            None,
            None,
            None,
            device,
            queue,
            width,
            height,
            wgpu::TextureFormat::Rgba8Unorm,
            AdapterSummary::of(&adapter),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn create(
        instance: wgpu::Instance,
        window: Option<Arc<Window>>,
        surface: Option<wgpu::Surface<'static>>,
        surface_config: Option<wgpu::SurfaceConfiguration>,
        device: wgpu::Device,
        queue: wgpu::Queue,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
        adapter: AdapterSummary,
    ) -> Result<Self, RenderError> {
        let camera_buffer = resources::camera_buffer(&device, "camera uniform");
        let block_data = fallback_texture_data();
        let block_view = resources::block_texture(&device, &queue, &block_data);

        // The HUD and the UI start on the original 3×5 fallback atlas. A
        // user-installed 1.8 atlas replaces the UI binding only, so the M3
        // overlay keeps the metrics it was built with.
        let ui_atlas = ui_pass::fallback_atlas();
        let font_view = resources::font_texture(&device, &queue, &ui_atlas);
        let font_sampler = resources::font_sampler(&device);
        let block_sampler = resources::block_sampler(&device);
        let mip_sampler = resources::mip_sampler(&device);

        let terrain_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("terrain shader"),
            source: wgpu::ShaderSource::Wgsl(TERRAIN_WGSL.into()),
        });
        let overlay_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("overlay shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../overlay.wgsl").into()),
        });

        let terrain_layout = resources::terrain_layout(&device);
        let overlay_layout = resources::texture_layout(&device, "overlay bind group layout");

        let hires = HiresBlocks::none(&device, &queue);
        let terrain_bind_group = create_terrain_bind_group(
            &device,
            &terrain_layout,
            &camera_buffer,
            &block_sampler,
            &block_view,
            &hires,
        );
        let local_camera_buffer = resources::camera_buffer(&device, "local camera uniform");
        let local_terrain_bind_group = create_terrain_bind_group(
            &device,
            &terrain_layout,
            &local_camera_buffer,
            &block_sampler,
            &block_view,
            &hires,
        );
        let chunk_bind_group = create_terrain_bind_group(
            &device,
            &terrain_layout,
            &camera_buffer,
            &mip_sampler,
            &block_view,
            &hires,
        );
        let overlay_bind_group =
            create_font_bind_group(&device, &overlay_layout, &font_sampler, &font_view);
        let ui_bind_group =
            create_font_bind_group(&device, &overlay_layout, &font_sampler, &font_view);

        let quad_indices = QuadIndices::new(&device);
        let brand_sampler = resources::brand_sampler(&device);
        let gui_overlay_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gui overlay shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../gui_overlay.wgsl").into()),
        });
        let gui_overlay_layout =
            resources::texture_layout(&device, "gui overlay bind group layout");

        let camera_layout = resources::camera_layout(&device);
        let camera_bind_group = resources::camera_bind_group(
            &device,
            &camera_layout,
            &camera_buffer,
            "entity camera bind group",
        );
        let local_camera_bind_group = resources::camera_bind_group(
            &device,
            &camera_layout,
            &local_camera_buffer,
            "local entity camera bind group",
        );
        let hand_camera_buffer = resources::camera_buffer(&device, "hand camera uniform");
        let hand_camera_bind_group = resources::camera_bind_group(
            &device,
            &camera_layout,
            &hand_camera_buffer,
            "hand camera bind group",
        );
        let boxes = crate::box_pass::BoxPass::new(&device, adapter.vertex_storage);
        let box_layout = boxes.as_ref().map(crate::box_pass::BoxPass::layout);
        let color_enhancement = crate::color_enhancement::ColorEnhancement::new(&device);
        let grade_layout = &color_enhancement.layout;

        // Every pass compiles its own shaders, most of the time this function
        // takes, so they are built side by side.
        let (gpu, writer) = (&device, &queue);
        let terrain = |state| {
            create_terrain_pipeline(gpu, &terrain_shader, &terrain_layout, format, state, None)
        };
        let overlay = |blend, entry| {
            create_overlay_pipeline_with_entry(
                gpu,
                &overlay_shader,
                &overlay_layout,
                format,
                blend,
                entry,
            )
        };
        let gui = |blend, entry| {
            create_overlay_pipeline_with_entry(
                gpu,
                &gui_overlay_shader,
                &gui_overlay_layout,
                format,
                blend,
                entry,
            )
        };
        let alpha = wgpu::BlendState::ALPHA_BLENDING;
        let size = (width, height);
        let built = std::thread::scope(|scope| {
            let terrain = scope.spawn(|| {
                let states = [
                    TerrainPipelineState::opaque(),
                    TerrainPipelineState::transparent(),
                    TerrainPipelineState::cracks(),
                    TerrainPipelineState::icon(),
                ];
                side_by_side(&states, |state| terrain(*state))
            });
            let chunks = scope.spawn(|| {
                ChunkPipelines::new(gpu, &terrain_shader, &terrain_layout, format, false)
            });
            let placed = scope.spawn(|| {
                create_placed_item_pipeline(gpu, &terrain_shader, &terrain_layout, format)
            });
            let flat = scope.spawn(|| {
                (
                    overlay(alpha, "fs_main"),
                    overlay(alpha, "fs_smooth"),
                    NametagRenderer::new(gpu, &overlay_shader, &overlay_layout, format),
                )
            });
            let gui = scope.spawn(|| {
                (
                    gui(alpha, "fs_main"),
                    gui(resources::inverted_blend(), "fs_alpha_test"),
                    GlintPass::new(gpu, format),
                )
            });
            let outside = scope.spawn(|| {
                (
                    SkyRenderer::new(gpu, writer, format),
                    CloudRenderer::new(gpu, writer, format),
                )
            });
            let border = scope.spawn(|| BorderRenderer::new(gpu, writer, format));
            let panorama = scope.spawn(|| PanoramaRenderer::new(gpu, format));
            let entities =
                scope.spawn(|| EntityRenderer::new(gpu, &camera_layout, box_layout, format));
            let lines = scope.spawn(|| {
                (
                    LineRenderer::new(gpu, &camera_layout, format, SELECTION_EDGES),
                    LineRenderer::new(gpu, &camera_layout, format, MAX_DEBUG_LINES),
                )
            });
            let weather = scope.spawn(|| WeatherRenderer::new(gpu, writer, &camera_layout, format));
            let particles =
                scope.spawn(|| ParticleRenderer::new(gpu, writer, &terrain_layout, format));
            let screen = scope.spawn(|| ScreenRenderer::new(gpu, writer, &terrain_layout, format));
            let blur = scope.spawn(|| SceneBlur::new(gpu, writer, size, format, grade_layout));
            let scale = scope.spawn(|| RenderScale::new(gpu, format, size, grade_layout));
            let world_glint = WorldGlint::new(gpu, &terrain_layout, format);
            Passes {
                terrain: finish(terrain),
                chunks: finish(chunks),
                placed: finish(placed),
                flat: finish(flat),
                gui: finish(gui),
                outside: finish(outside),
                border: finish(border),
                panorama: finish(panorama),
                entities: finish(entities),
                lines: finish(lines),
                weather: finish(weather),
                particles: finish(particles),
                screen: finish(screen),
                blur: finish(blur),
                scale: finish(scale),
                world_glint,
            }
        });
        let [terrain_pipeline, terrain_transparent_pipeline, crack_pipeline, icon_pipeline] =
            built.terrain;
        let (overlay_pipeline, brand_pipeline, nametags) = built.flat;
        let (gui_overlay_pipeline, gui_inverted_pipeline, glint) = built.gui;
        let (sky, clouds) = built.outside;
        let (outline, debug_lines) = built.lines;

        let overlay_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("overlay vertices"),
            size: OVERLAY_MIN_BYTES,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let offscreen = if surface.is_none() {
            Some(create_offscreen(&device, width, height))
        } else {
            None
        };
        let depth_view = create_depth(&device, width, height);

        let icon_atlas = IconAtlas::new(&device, &queue, format);
        let icon_bind_group = create_terrain_bind_group(
            &device,
            &terrain_layout,
            icon_atlas.camera_buffer(),
            &block_sampler,
            &block_view,
            &hires,
        );
        let icon_entity_bind_group = resources::camera_bind_group(
            &device,
            &camera_layout,
            icon_atlas.camera_buffer(),
            "icon entity camera bind group",
        );
        let world_items = DynamicMesh::new(&device, "world items");
        let moving_blocks = MovingBlocksPass::new(&device);
        let hand_items = DynamicMesh::new(&device, "hand items");
        let hand_item_bind_group = create_terrain_bind_group(
            &device,
            &terrain_layout,
            &hand_camera_buffer,
            &block_sampler,
            &block_view,
            &hires,
        );
        let icon_gui_bind_group = create_font_bind_group(
            &device,
            &gui_overlay_layout,
            &font_sampler,
            icon_atlas.view(),
        );

        let gpu_timer = GpuTimer::new(&device, &queue);
        let writes = crate::frame_writes::FrameWrites::new(&device);
        let places = surface_config
            .as_ref()
            .filter(|_| adapter.backend_type == Some(wgpu::Backend::Dx12))
            .map(|config| FramePlaces::new(config.desired_maximum_frame_latency));
        let arena = crate::arena::VertexArena::new(&device, ARENA_PAGE_BYTES);
        let translucent_arena = crate::arena::VertexArena::new(&device, ARENA_PAGE_BYTES);
        Ok(Self {
            adapter,
            gpu_timer,
            instance,
            window,
            surface: surface.map(Arc::new),
            waiter: None,
            early_wait: false,
            places,
            look_read: None,
            look_in_flight: None,
            surface_config,
            capture_requested: false,
            captured: None,
            device,
            queue: submit::SubmitQueue::new(queue, submit::SubmitQueue::threaded_from_env()),
            width,
            height,
            depth_view,
            camera_buffer,
            local_camera_buffer,
            local_camera_bind_group,
            local_terrain_bind_group,
            terrain_pipeline,
            chunk_pipelines: built.chunks,
            terrain_shader,
            quad_indices,
            procedural_cutout: cutout_layers(
                &block_data,
                (TEXTURE_SIZE * TEXTURE_SIZE * 4) as usize,
            ),
            cutout: cutout_layers(&block_data, (TEXTURE_SIZE * TEXTURE_SIZE * 4) as usize),
            atlas_cutout: cutout_layers(&block_data, (TEXTURE_SIZE * TEXTURE_SIZE * 4) as usize),
            opaque_layers: Vec::new(),
            cutout_epoch: 0,
            cave_graph: CaveGraph::default(),
            cave_culling: true,
            face_culling: true,
            cave_changed: Vec::new(),
            writes,
            arena,
            translucent_arena,
            indirect: Default::default(),
            multi_draw: indirect::multi_draw_from_env(),
            chunks_version: 0,
            visible_key: None,
            visible_layers: LayerSet::default(),
            chunk_scratch: Vec::new(),
            terrain_transparent_pipeline,
            crack_pipeline,
            crack_mesh: None,
            moving_blocks,
            hand_camera_buffer,
            hand_camera_bind_group,
            hand: BatchBuffer::default(),
            terrain_bind_group,
            chunk_bind_group,
            mip_sampler,
            mipmap_levels: DEFAULT_MIPMAP_LEVELS,
            terrain_layout,
            visible_solid: Vec::with_capacity(256),
            visible_cutout: Vec::with_capacity(128),
            visible_transparent: Vec::with_capacity(64),
            opaque_candidates: Vec::with_capacity(256),
            transparent_candidates: Vec::with_capacity(64),
            sky,
            clouds,
            cloud_ticks: 0.0,
            torch_flicker: TorchFlicker::new(),
            custom_lightmaps: None,
            dynamic_lights: DynamicLightSet::default(),
            weather: built.weather,
            particles: built.particles,
            particle_sprites: Vec::new(),
            screen: built.screen,
            screen_overlays: ScreenOverlays::default(),
            border: built.border,
            panorama: built.panorama,
            environment: RenderEnvironment::default(),
            block_sampler,
            procedural_blocks: block_view,
            hires,
            official_blocks: None,
            overlay_pipeline,
            nametags,
            brand_pipeline,
            gui_overlay_pipeline,
            gui_inverted_pipeline,
            overlay_layout,
            gui_overlay_layout,
            font_sampler,
            brand_sampler,
            brand_bind_group: None,
            overlay_bind_group,
            ui_bind_group,
            gui_bind_group: None,
            ui_atlas,
            ui_pass: UiPass::new(width, height),
            ui_built: None,
            icon_atlas,
            icon_pipeline,
            icon_bind_group,
            icon_entity_bind_group,
            icon_gui_bind_group,
            glint,
            world_glint: built.world_glint,
            icon_mesh: ItemMesh::default(),
            world_items,
            placed_items: PlacedItemPass::default(),
            placed_item_pipeline: built.placed,
            hand_items,
            hand_item_bind_group,
            overlay_buffer,
            overlay_capacity: OVERLAY_MIN_BYTES,
            offscreen,
            chunks: ChunkMap::default(),
            mesh_slots: Vec::with_capacity(512),
            free_mesh_slots: Vec::new(),
            camera_bind_group,
            entity_renderer: built.entities,
            outline,
            debug_lines,
            scene_blur: built.blur,
            color_enhancement,
            motion_blur: MotionBlur::new(format),
            render_scale: built.scale,
            background_blur: false,
            fullbright: false,
            hurt_color: super::VANILLA_HURT_COLOR,
            glint_enabled: true,
            entity_batches: BatchBuffer::default(),
            entity_quads: BatchBuffer::default(),
            boxes,
            additive_batches: BatchBuffer::default(),
            glint_batches: BatchBuffer::default(),
            ghost_batches: BatchBuffer::default(),
            apparition_batches: BatchBuffer::default(),
            tinted_batches: BatchBuffer::default(),
            shadow_batches: BatchBuffer::default(),
            last_camera_uniform: None,
            last_local_uniform: None,
            last_hand_uniform: None,
            last_draw_calls: std::cell::Cell::new(DrawCallStats::default()),
            last_present_us: std::cell::Cell::new(0),
            frame_pacing: FramePacingTracker::new(),
            timer_awaits_submit: false,
            pending_present: None,
            previous_submission: None,
        })
    }
}
