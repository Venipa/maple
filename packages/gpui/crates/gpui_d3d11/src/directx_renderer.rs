use std::{
    ops::Range,
    slice,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use gpui::{
    AtlasTextureId, Backdrop, BlurPasses, Bounds, DevicePixels, GAUSSIAN_REACH, GpuSpecs,
    KAWASE_LEVELS, Kawase, LayerEffect, MonochromeSprite, PaintSurface, PaintedPath, PathCurve,
    PathPaint, PathTile, PlatformAtlas, PolychromeSprite, PrimitiveBatch, Quad, ScaledPixels,
    Scene, ShaderId, ShaderQuad, Shadow, Size, SubpixelSprite, Underline,
    WindowBackgroundAppearance, point, quad_depth, quad_depth_scale, size,
};
use gpui_util::{ResultExt, collections::FxHashMap};
#[cfg(feature = "test-support")]
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_USAGE_STAGING,
};
#[cfg(debug_assertions)]
use windows::Win32::Graphics::Direct3D11::{D3D11_RLDO_DETAIL, ID3D11Debug};
use windows::Win32::{
    Foundation::RECT,
    Graphics::{
        Direct3D::{D3D_FEATURE_LEVEL_11_0, D3D11_SRV_DIMENSION_BUFFEREX},
        Direct3D11::{
            D3D11_BIND_RENDER_TARGET, D3D11_BUFFEREX_SRV, D3D11_BUFFEREX_SRV_FLAG_RAW,
            D3D11_RESOURCE_MISC_BUFFER_ALLOW_RAW_VIEWS, D3D11_SHADER_RESOURCE_VIEW_DESC,
            D3D11_SHADER_RESOURCE_VIEW_DESC_0, ID3D11RasterizerState,
        },
        Dxgi::Common::DXGI_FORMAT_R32_TYPELESS,
    },
};
use windows::{
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct3D::{D3D_PRIMITIVE_TOPOLOGY, D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP},
            Direct3D11::{
                D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_DEPTH_STENCIL, D3D11_BIND_SHADER_RESOURCE,
                D3D11_BLEND_DESC, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_INV_SRC1_COLOR,
                D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD, D3D11_BLEND_SRC_ALPHA, D3D11_BLEND_SRC1_COLOR,
                D3D11_BLEND_ZERO, D3D11_BUFFER_DESC, D3D11_CLEAR_DEPTH,
                D3D11_COLOR_WRITE_ENABLE_ALL, D3D11_COLOR_WRITE_ENABLE_ALPHA,
                D3D11_COMPARISON_ALWAYS, D3D11_COMPARISON_GREATER, D3D11_CPU_ACCESS_WRITE,
                D3D11_CULL_NONE, D3D11_DEFAULT_STENCIL_READ_MASK, D3D11_DEFAULT_STENCIL_WRITE_MASK,
                D3D11_DEPTH_STENCIL_DESC, D3D11_DEPTH_STENCILOP_DESC, D3D11_DEPTH_WRITE_MASK,
                D3D11_DEPTH_WRITE_MASK_ALL, D3D11_DEPTH_WRITE_MASK_ZERO, D3D11_FILL_SOLID,
                D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_FLOAT32_MAX, D3D11_MAP_WRITE_DISCARD,
                D3D11_RASTERIZER_DESC, D3D11_RESOURCE_MISC_BUFFER_STRUCTURED, D3D11_SAMPLER_DESC,
                D3D11_STENCIL_OP_KEEP, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE2D_DESC,
                D3D11_USAGE_DEFAULT, D3D11_USAGE_DYNAMIC, D3D11_VIEWPORT, ID3D11BlendState,
                ID3D11Buffer, ID3D11DepthStencilState, ID3D11DepthStencilView, ID3D11Device,
                ID3D11DeviceContext, ID3D11DeviceContext1, ID3D11PixelShader,
                ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView,
                ID3D11Texture2D, ID3D11VertexShader, ID3DUserDefinedAnnotation,
            },
            DirectComposition::{
                DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget,
                IDCompositionVisual,
            },
            Dxgi::{
                Common::{
                    DXGI_ALPHA_MODE_IGNORE, DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT,
                    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_D32_FLOAT, DXGI_SAMPLE_DESC,
                },
                DXGI_PRESENT, DXGI_SCALING_NONE, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
                DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter1, IDXGIDevice, IDXGIFactory6,
                IDXGISwapChain1,
            },
        },
    },
    core::{HSTRING, Interface},
};

use crate::FontRenderingParams;
use crate::directx_atlas::DirectXAtlas;
use crate::directx_devices::{DirectXDevices, try_to_recover_from_device_lost};
use crate::directx_renderer::shader_resources::{ShaderModule, ShaderStage, shader_bytes};

pub(crate) const RENDER_TARGET_FORMAT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;
const MAX_INSTANCE_BUFFER_SIZE: usize = 256 * 1024 * 1024;
// The instance layouts `shaders.hlsl` reads these as.
const _: () = {
    assert!(std::mem::size_of::<Shadow>() == 28 * 4);
    assert!(std::mem::size_of::<Backdrop>() == 16 * 4);
};
/// How deeply filtered layers can nest before the innermost ones stop being filtered.
const LAYER_DEPTH: usize = 4;
/// How long an offscreen target may go unused before its memory is given back. A frame with a
/// blur or layer on screen touches its targets every time, so only targets that nothing on
/// screen draws through are released.
const IDLE_RELEASE: Duration = Duration::from_secs(2);

/// Renders GPUI scenes into a window using Direct3D 11.
pub struct D3D11Renderer {
    hwnd: HWND,
    pub(crate) atlas: Arc<DirectXAtlas>,
    pub(crate) devices: Option<DirectXRendererDevices>,
    pub(crate) resources: Option<DirectXResources>,
    pub(crate) globals: DirectXGlobalElements,
    pub(crate) pipelines: DirectXRenderPipelines,
    pub(crate) direct_composition: Option<DirectComposition>,
    pub(crate) font_rendering_params: FontRenderingParams,
    pub(crate) invalidate_devices: Arc<AtomicBool>,

    pub(crate) width: u32,
    pub(crate) height: u32,

    /// Whether we want to skip drwaing due to device lost events.
    ///
    /// In that case we want to discard the first frame that we draw as we got reset in the middle of a frame
    /// meaning we lost all the allocated gpu textures and scene resources.
    pub(crate) skip_draws: bool,
    pub(crate) fast_frame: crate::fast::frame::FrameState,
    pub(crate) fast_composition: crate::fast::composition::DirectXComposition,
    pub(crate) fast_recovery: crate::fast::device_recovery::RecoveryState,
    pub(crate) fast_partial: crate::fast::partial::Partial,

    /// When the frame being drawn started, which stamps every offscreen target it touches.
    frame_time: Instant,
}

/// Direct3D objects
#[derive(Clone)]
pub(crate) struct DirectXRendererDevices {
    pub(crate) adapter: IDXGIAdapter1,
    pub(crate) dxgi_factory: IDXGIFactory6,
    pub(crate) device: ID3D11Device,
    pub(crate) device_context: ID3D11DeviceContext,
    pub(crate) device_context1: Option<ID3D11DeviceContext1>,
    pub(crate) dxgi_device: Option<IDXGIDevice>,
    pub(crate) annotation: Option<ID3DUserDefinedAnnotation>,
}

pub(crate) struct DirectXResources {
    // Direct3D rendering objects
    pub(crate) swap_chain: IDXGISwapChain1,
    pub(crate) render_target: Option<ID3D11Texture2D>,
    pub(crate) render_target_view: Option<ID3D11RenderTargetView>,
    pub(crate) depth_stencil_texture: ID3D11Texture2D,
    pub(crate) depth_stencil_view: Option<ID3D11DepthStencilView>,

    // Offscreen targets the frame blurs and masks through
    filters: FilterTargets,
    /// What the rasterizer is set to outside filtered frames, and the scissored state those
    /// frames clip their passes with.
    rasterizer: ID3D11RasterizerState,
    scissored_rasterizer: ID3D11RasterizerState,

    // Cached viewport
    pub(crate) viewport: D3D11_VIEWPORT,
}

/// A texture the renderer can both draw into and sample from.
#[derive(Clone)]
struct RenderTexture {
    _texture: ID3D11Texture2D,
    view: Option<ID3D11RenderTargetView>,
    source: Option<ID3D11ShaderResourceView>,
}

/// An offscreen target created the first time a frame needs it and released once it has gone
/// `IDLE_RELEASE` without use.
struct Scratch {
    texture: RenderTexture,
    used: Instant,
}

/// One of the offscreen targets filters draw through.
#[derive(Clone, Copy)]
enum FilterTarget {
    /// The accumulated background of all open layers before a backdrop samples it.
    Backdrop,
    /// The frame itself, drawn offscreen so a backdrop can sample what lies under it.
    Frame,
    /// The target a filtered layer is drawn into, by nesting depth.
    Layer(usize),
    /// One blur level, the frame's size halved as many times as its index. Level zero holds a
    /// finished gaussian.
    Level(usize),
    /// Where a gaussian keeps its pass across before the pass down.
    Scratch,
}

impl FilterTarget {
    /// How many times smaller than the frame the target is on each side.
    fn shrink(self) -> u32 {
        match self {
            Self::Level(level) => 1 << level,
            Self::Frame | Self::Layer(_) | Self::Scratch | Self::Backdrop => 1,
        }
    }
}

/// Offscreen targets a frame needs to blur and mask what it has drawn, all made for one swap
/// chain size. Each one is allocated the first time a frame draws through it, so a frame with
/// one shallow blur pays for the targets it touches rather than for every depth and level.
struct FilterTargets {
    width: u32,
    height: u32,
    frame: Option<Scratch>,
    backdrop: Option<Scratch>,
    layers: [Option<Scratch>; LAYER_DEPTH],
    levels: [Option<Scratch>; KAWASE_LEVELS + 1],
    scratch: Option<Scratch>,
}

impl FilterTargets {
    fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            frame: None,
            backdrop: None,
            layers: std::array::from_fn(|_| None),
            levels: std::array::from_fn(|_| None),
            scratch: None,
        }
    }

    fn slot(&mut self, target: FilterTarget) -> &mut Option<Scratch> {
        match target {
            FilterTarget::Backdrop => &mut self.backdrop,
            FilterTarget::Frame => &mut self.frame,
            FilterTarget::Layer(depth) => &mut self.layers[depth.min(LAYER_DEPTH - 1)],
            FilterTarget::Level(level) => &mut self.levels[level],
            FilterTarget::Scratch => &mut self.scratch,
        }
    }

    /// A target this frame has already drawn through, which every target but the one being
    /// opened is by the time it is read.
    fn get(&self, target: FilterTarget) -> Result<&RenderTexture> {
        let slot = match target {
            FilterTarget::Backdrop => &self.backdrop,
            FilterTarget::Frame => &self.frame,
            FilterTarget::Layer(depth) => &self.layers[depth.min(LAYER_DEPTH - 1)],
            FilterTarget::Level(level) => &self.levels[level],
            FilterTarget::Scratch => &self.scratch,
        };
        slot.as_ref()
            .map(|scratch| &scratch.texture)
            .context("missing filter target")
    }

    /// The target, created at the swap chain's size (shrunk for a blur level) if no frame has
    /// drawn through it since it was last released, and marked as used by the frame at `now`.
    fn touch(
        &mut self,
        device: &ID3D11Device,
        target: FilterTarget,
        now: Instant,
    ) -> Result<RenderTexture> {
        let shrink = target.shrink();
        let (width, height) = (self.width / shrink, self.height / shrink);
        let slot = self.slot(target);
        if slot.is_none() {
            *slot = Some(Scratch {
                texture: create_render_texture(device, width, height)?,
                used: now,
            });
        }
        let scratch = slot.as_mut().context("missing filter target")?;
        scratch.used = now;
        Ok(scratch.texture.clone())
    }

    /// Drops every target no frame has drawn through within `IDLE_RELEASE` of `now`.
    fn release_idle(&mut self, now: Instant) {
        let slots = std::iter::once(&mut self.frame)
            .chain(std::iter::once(&mut self.backdrop))
            .chain(self.layers.iter_mut())
            .chain(self.levels.iter_mut())
            .chain(std::iter::once(&mut self.scratch));
        for slot in slots {
            if slot
                .as_ref()
                .is_some_and(|scratch| now.duration_since(scratch.used) >= IDLE_RELEASE)
            {
                *slot = None;
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
struct FilterParams {
    source_bounds: Bounds<ScaledPixels>,
    fade_bounds: Bounds<ScaledPixels>,
    direction: [f32; 2],
    transform_origin: [f32; 2],
    radius: f32,
    scale: f32,
    fade_top: f32,
    fade_bottom: f32,
    fade_left: f32,
    fade_right: f32,
    translation: [f32; 2],
}

const _: () = {
    assert!(std::mem::size_of::<FilterParams>() == 20 * std::mem::size_of::<f32>());
    assert!(std::mem::offset_of!(FilterParams, source_bounds) == 0);
    assert!(std::mem::offset_of!(FilterParams, fade_bounds) == 16);
    assert!(std::mem::offset_of!(FilterParams, direction) == 32);
    assert!(std::mem::offset_of!(FilterParams, transform_origin) == 40);
    assert!(std::mem::offset_of!(FilterParams, radius) == 48);
    assert!(std::mem::offset_of!(FilterParams, scale) == 52);
    assert!(std::mem::offset_of!(FilterParams, fade_top) == 56);
    assert!(std::mem::offset_of!(FilterParams, fade_bottom) == 60);
    assert!(std::mem::offset_of!(FilterParams, fade_left) == 64);
    assert!(std::mem::offset_of!(FilterParams, fade_right) == 68);
    assert!(std::mem::offset_of!(FilterParams, translation) == 72);
};

#[derive(Clone, Copy)]
enum Pass {
    Gaussian,
    KawaseDown,
    KawaseUp,
}

pub(crate) struct DirectXRenderPipelines {
    pub(crate) backdrop_pipeline: PipelineState<Backdrop>,
    backdrop_punch: Shading,
    gaussian_pipeline: PipelineState<FilterParams>,
    kawase_down_pipeline: PipelineState<FilterParams>,
    kawase_up_pipeline: PipelineState<FilterParams>,
    blit_pipeline: PipelineState<FilterParams>,
    composite_pipeline: PipelineState<FilterParams>,
    mask_pipeline: PipelineState<FilterParams>,
    pub(crate) shadow_pipeline: PipelineState<Shadow>,
    pub(crate) quad_pipeline: PipelineState<Quad>,
    pub(crate) opaque_quad_pipeline: OpaqueQuadPipeline,
    pub(crate) path_tile_pipeline: PipelineState<PathTile>,
    pub(crate) path_curves: StructuredBuffer<PathCurve>,
    pub(crate) path_paints: StructuredBuffer<PathPaint>,
    pub(crate) underline_pipeline: PipelineState<Underline>,
    pub(crate) mono_sprites: PipelineState<MonochromeSprite>,
    pub(crate) subpixel_sprites: PipelineState<SubpixelSprite>,
    subpixel_sprites_layered: Shading,
    pub(crate) poly_sprites: PipelineState<PolychromeSprite>,
    pub(crate) custom_shaders: CustomShaders,
}

pub(crate) struct DirectXGlobalElements {
    pub(crate) global_params_buffer: Option<ID3D11Buffer>,
    pub(crate) batch_params_buffer: Option<ID3D11Buffer>,
    pub(crate) sampler: Option<ID3D11SamplerState>,
    pub(crate) fast_uploaded: crate::fast::globals::UploadedGlobals,
}

struct Annotation<'a>(&'a ID3DUserDefinedAnnotation);

impl<'a> Annotation<'a> {
    fn new(annotation: &'a ID3DUserDefinedAnnotation, label: HSTRING) -> Self {
        unsafe { annotation.BeginEvent(&label) };
        Self(annotation)
    }
}

impl Drop for Annotation<'_> {
    fn drop(&mut self) {
        unsafe { self.0.EndEvent() };
    }
}

pub(crate) struct DirectComposition {
    pub(crate) comp_device: IDCompositionDevice,
    pub(crate) comp_target: IDCompositionTarget,
    pub(crate) comp_visual: IDCompositionVisual,
}

impl DirectXRendererDevices {
    pub(crate) fn new(
        directx_devices: &DirectXDevices,
        disable_direct_composition: bool,
    ) -> Result<Self> {
        let DirectXDevices {
            adapter,
            dxgi_factory,
            device,
            device_context,
        } = directx_devices;
        let dxgi_device = if disable_direct_composition {
            None
        } else {
            Some(device.cast().context("Creating DXGI device")?)
        };
        let annotation = device_context.cast().ok();
        let device_context1 = device_context.cast().ok();

        Ok(Self {
            adapter: adapter.clone(),
            dxgi_factory: dxgi_factory.clone(),
            device: device.clone(),
            device_context: device_context.clone(),
            device_context1,
            dxgi_device,
            annotation,
        })
    }
}

impl D3D11Renderer {
    pub(crate) fn new(
        hwnd: HWND,
        directx_devices: &DirectXDevices,
        disable_direct_composition: bool,
        font_rendering_params: FontRenderingParams,
        invalidate_devices: Arc<AtomicBool>,
    ) -> Result<Self> {
        if disable_direct_composition {
            log::info!("Direct Composition is disabled.");
        }

        let devices = DirectXRendererDevices::new(directx_devices, disable_direct_composition)
            .context("Creating DirectX devices")?;
        let atlas = Arc::new(DirectXAtlas::new(&devices.device, &devices.device_context));
        crate::fast::dynamic_textures::init(&devices.device, &devices.device_context);
        crate::fast::frame::set_font_params(font_rendering_params);

        let resources = DirectXResources::new(&devices, 1, 1, hwnd, disable_direct_composition)
            .context("Creating DirectX resources")?;
        let globals = DirectXGlobalElements::new(&devices.device)
            .context("Creating DirectX global elements")?;
        let pipelines = DirectXRenderPipelines::new(&devices.device)
            .context("Creating DirectX render pipelines")?;
        let fast_frame = crate::fast::frame::FrameState::for_adapter(&atlas, &devices.adapter);
        let fast_partial = crate::fast::partial::Partial::for_adapter(&devices.adapter);

        let direct_composition = if disable_direct_composition {
            None
        } else {
            let composition = DirectComposition::new(devices.dxgi_device.as_ref().unwrap(), hwnd)
                .context("Creating DirectComposition")?;
            composition
                .set_swap_chain(&resources.swap_chain)
                .context("Setting swap chain for DirectComposition")?;
            Some(composition)
        };

        Ok(Self {
            hwnd,
            atlas,
            devices: Some(devices),
            resources: Some(resources),
            globals,
            pipelines,
            direct_composition,
            font_rendering_params,
            invalidate_devices,
            width: 1,
            height: 1,
            skip_draws: false,
            fast_frame,
            fast_composition: crate::fast::composition::DirectXComposition::default(),
            fast_recovery: crate::fast::device_recovery::RecoveryState::default(),
            fast_partial,
            frame_time: Instant::now(),
        })
    }

    /// Returns the atlas used to store sprites for this renderer.
    pub fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.atlas.clone()
    }

    /// `draws_opaque`: the frame has no opaque pre-pass, so its quad pass draws opaque
    /// rectangles too.
    pub(crate) fn pre_draw(
        &self,
        clear_color: &[f32; 4],
        depth_scale: f32,
        draws_opaque: bool,
    ) -> Result<()> {
        let resources = self.resources.as_ref().expect("resources missing");
        let device_context = &self
            .devices
            .as_ref()
            .expect("devices missing")
            .device_context;
        let FontRenderingParams {
            gamma_ratios,
            grayscale_enhanced_contrast,
            subpixel_enhanced_contrast,
            is_bgr,
        } = self.font_rendering_params;
        crate::fast::globals::write_globals(
            &self.globals,
            device_context,
            &[GlobalParams {
                gamma_ratios,
                viewport_size: [resources.viewport.Width, resources.viewport.Height],
                grayscale_enhanced_contrast,
                subpixel_enhanced_contrast,
                is_bgr: is_bgr as u32,
                depth_scale,
                _pad: [draws_opaque as u32, 0],
            }],
        )?;
        unsafe {
            device_context.ClearRenderTargetView(
                resources
                    .render_target_view
                    .as_ref()
                    .context("missing render target view")?,
                clear_color,
            );
            device_context.ClearDepthStencilView(
                resources
                    .depth_stencil_view
                    .as_ref()
                    .context("missing depth stencil view")?,
                D3D11_CLEAR_DEPTH.0,
                0.0,
                0,
            );
            device_context.OMSetRenderTargets(
                Some(slice::from_ref(&resources.render_target_view)),
                resources.depth_stencil_view.as_ref(),
            );
            device_context.RSSetViewports(Some(slice::from_ref(&resources.viewport)));
            device_context
                .VSSetConstantBuffers(0, Some(slice::from_ref(&self.globals.global_params_buffer)));
            device_context
                .VSSetConstantBuffers(1, Some(slice::from_ref(&self.globals.batch_params_buffer)));
            device_context
                .PSSetConstantBuffers(0, Some(slice::from_ref(&self.globals.global_params_buffer)));
        }
        Ok(())
    }

    /// The handles a filter pass needs, cloned so the pipelines can be borrowed alongside them.
    fn pipeline_handles(
        &self,
    ) -> Result<(
        ID3D11Device,
        ID3D11DeviceContext,
        ID3D11SamplerState,
        ID3D11Buffer,
    )> {
        let devices = self.devices.as_ref().context("devices missing")?;

        Ok((
            devices.device.clone(),
            devices.device_context.clone(),
            self.globals
                .sampler
                .as_ref()
                .context("missing sampler")?
                .clone(),
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("missing batch params")?
                .clone(),
        ))
    }

    /// Points the pipeline at one of the offscreen targets, or at the frame when `depth` is none.
    fn open_target(&self, depth: Option<usize>) -> Result<()> {
        let resources = self.resources.as_ref().context("resources missing")?;
        let devices = self.devices.as_ref().context("devices missing")?;
        let view = match depth {
            Some(depth) => &resources.filters.get(FilterTarget::Layer(depth))?.view,
            None => &resources.filters.get(FilterTarget::Frame)?.view,
        };
        unsafe {
            devices
                .device_context
                .OMSetRenderTargets(Some(slice::from_ref(view)), None);
            devices
                .device_context
                .RSSetViewports(Some(slice::from_ref(&resources.viewport)));
        }
        self.reset_scissor()?;

        Ok(())
    }

    /// Points the pipeline back at what the batch in hand is drawing into: the innermost open
    /// layer, or the frame when none is open. Anything that binds a target of its own has to come
    /// back through here, or the primitives after it land in the window while the rest of the
    /// frame is still being assembled somewhere else.
    fn resume_target(&self, stack: &[usize], mirrored: bool) -> Result<()> {
        match stack.len().checked_sub(1) {
            Some(depth) => self.open_target(Some(depth)),
            None => self.restore_frame(mirrored),
        }
    }

    /// Clears one of the offscreen layer targets, creating it if it was released, and points the
    /// pipeline at it.
    fn open_layer(&mut self, depth: usize) -> Result<()> {
        let target = self.filter_target(FilterTarget::Layer(depth))?;
        let devices = self.devices.as_ref().context("devices missing")?;
        let view = target.view.as_ref().context("missing layer target")?;
        unsafe {
            devices
                .device_context
                .ClearRenderTargetView(view, &[0.0f32; 4]);
        }

        self.open_target(Some(depth))
    }

    /// Draws a filtered layer back into its parent, clipped to the layer's bounds.
    fn close_layer(
        &mut self,
        stack: &[usize],
        layer: LayerEffect,
        clip: Bounds<ScaledPixels>,
        mirrored: bool,
    ) -> Result<()> {
        let depth = stack.len();
        let source = {
            let resources = self.resources.as_ref().context("resources missing")?;
            resources
                .filters
                .get(FilterTarget::Layer(depth))?
                .source
                .clone()
        };
        let blurred = match layer.filter.blurs() {
            true => self.blur_source(
                source,
                Some(depth),
                layer.filter.blur,
                Some(layer.blur_bounds(clip)),
            )?,
            false => source,
        };

        match depth.checked_sub(1) {
            Some(onto) => self.open_target(Some(onto))?,
            None => self.restore_frame(mirrored)?,
        }
        let Some(within) = self.scissor(layer.destination_scissor_bounds(clip), 1)? else {
            return Ok(());
        };

        let (device, device_context, sampler, batch_params) = self.pipeline_handles()?;
        let params = [FilterParams {
            source_bounds: if layer.filter.transforms() {
                layer.source_bounds
            } else {
                clip
            },
            // Preserve the existing DirectX fade clip for unscaled layers. A scaled layer applies
            // the fade in source coordinates before the final transform.
            fade_bounds: if layer.filter.transforms() {
                layer.source_bounds
            } else {
                clip
            },
            transform_origin: [layer.transform_origin.x.0, layer.transform_origin.y.0],
            translation: [layer.filter.translate.x.0, layer.filter.translate.y.0],
            scale: layer.filter.scale,
            fade_top: layer.filter.fade_top,
            fade_bottom: layer.filter.fade_bottom,
            fade_left: layer.filter.fade_left,
            fade_right: layer.filter.fade_right,
            ..Default::default()
        }];

        self.set_scissor(within);
        let pipeline = match layer.filter.fades() {
            true => &mut self.pipelines.mask_pipeline,
            false => &mut self.pipelines.composite_pipeline,
        };
        pipeline.update_buffer(&device, &device_context, &params)?;
        pipeline.draw_range_with_texture(
            &device_context,
            slice::from_ref(&blurred),
            &batch_params,
            slice::from_ref(&Some(sampler)),
            0,
            1,
        )?;
        self.reset_scissor()?;

        Ok(())
    }

    /// Blurs a source and returns the target holding the result. A narrow blur comes back at
    /// full size, a wide one at the level [`Kawase::settled`] names, and whatever samples it
    /// stretches it back up. A source that is the layer at depth `spare` is read by nothing
    /// else, so a gaussian writes its result back into it rather than into a full-size target of
    /// its own.
    fn blur_source(
        &mut self,
        source: Option<ID3D11ShaderResourceView>,
        spare: Option<usize>,
        sigma: f32,
        clip: Option<Bounds<ScaledPixels>>,
    ) -> Result<Option<ID3D11ShaderResourceView>> {
        match BlurPasses::for_sigma(sigma) {
            BlurPasses::Gaussian(sigma) => self.gaussian_blur(source, spare, sigma, clip),
            BlurPasses::Kawase(kawase) => self.kawase_blur(source, kawase, clip),
        }
    }

    /// Blurs a source across into the scratch target and down into level zero, or back into the
    /// `spare` layer it came from, both at full size. The pass across covers the clip grown by
    /// the kernel, since the pass down reads that far above and below it.
    fn gaussian_blur(
        &mut self,
        source: Option<ID3D11ShaderResourceView>,
        spare: Option<usize>,
        sigma: f32,
        clip: Option<Bounds<ScaledPixels>>,
    ) -> Result<Option<ID3D11ShaderResourceView>> {
        let across = FilterParams {
            direction: [1., 0.],
            radius: sigma,
            ..Default::default()
        };
        let down = FilterParams {
            direction: [0., 1.],
            radius: sigma,
            ..Default::default()
        };
        let region = |renderer: &Self, margin: f32| match clip {
            Some(clip) => renderer.scissor(clip.dilate(ScaledPixels(margin)), 1),
            None => Ok(None),
        };
        let reach = (sigma * GAUSSIAN_REACH).ceil() + 1.;

        let within = region(self, reach)?;
        let scratch = self.filter_pass(
            Pass::Gaussian,
            source,
            FilterTarget::Scratch,
            Some(across),
            within,
        )?;
        let within = region(self, 1.)?;
        self.filter_pass(
            Pass::Gaussian,
            scratch,
            spare.map_or(FilterTarget::Level(0), FilterTarget::Layer),
            Some(down),
            within,
        )
    }

    /// Blurs a source with a dual Kawase blur and returns the level it settled at.
    fn kawase_blur(
        &mut self,
        source: Option<ID3D11ShaderResourceView>,
        kawase: Kawase,
        clip: Option<Bounds<ScaledPixels>>,
    ) -> Result<Option<ID3D11ShaderResourceView>> {
        let params = FilterParams {
            radius: kawase.offset,
            ..Default::default()
        };
        // Every pass covers the clip grown by what all the passes together read. The targets are
        // never cleared, so a pass reads stale texels past the edge of what the one before it
        // wrote, but they only creep inwards by what the later passes read, which this margin
        // already holds. A texel more keeps the final bilinear sample on the clip's edge clean.
        let reach = kawase.reach();
        let region = |renderer: &Self, level: usize| match clip {
            Some(clip) => {
                let shrink = 1u32 << level;
                renderer.scissor(clip.dilate(ScaledPixels(reach + shrink as f32)), shrink)
            }
            None => Ok(None),
        };

        let mut from = source;
        for level in 1..=kawase.levels {
            let within = region(self, level)?;
            from = self.filter_pass(
                Pass::KawaseDown,
                from,
                FilterTarget::Level(level),
                Some(params),
                within,
            )?;
        }
        let within = region(self, kawase.settled)?;
        self.filter_pass(
            Pass::KawaseUp,
            from,
            FilterTarget::Level(kawase.settled),
            Some(params),
            within,
        )
    }

    /// Draws one full-screen pass of a filter into a blur target, returning what it wrote. The
    /// target is not cleared first, since the pass writes every texel it covers.
    fn filter_pass(
        &mut self,
        pass: Pass,
        source: Option<ID3D11ShaderResourceView>,
        target: FilterTarget,
        params: Option<FilterParams>,
        within: Option<[u32; 4]>,
    ) -> Result<Option<ID3D11ShaderResourceView>> {
        let shrink = target.shrink();
        let target = self.filter_target(target)?;
        let (view, held, viewport) = {
            let resources = self.resources.as_ref().context("resources missing")?;
            let (width, height) = level_size(&resources.viewport, shrink);
            (
                target.view,
                target.source,
                D3D11_VIEWPORT {
                    TopLeftX: 0.,
                    TopLeftY: 0.,
                    Width: width as f32,
                    Height: height as f32,
                    MinDepth: 0.,
                    MaxDepth: 1.,
                },
            )
        };
        let (device, device_context, sampler, batch_params) = self.pipeline_handles()?;

        unsafe {
            device_context.OMSetRenderTargets(Some(slice::from_ref(&view)), None);
            device_context.RSSetViewports(Some(slice::from_ref(&viewport)));
        }
        match within {
            Some(within) => self.set_scissor(within),
            None => self.set_scissor([0, 0, viewport.Width as u32, viewport.Height as u32]),
        }

        let pipeline = match pass {
            Pass::Gaussian => &mut self.pipelines.gaussian_pipeline,
            Pass::KawaseDown => &mut self.pipelines.kawase_down_pipeline,
            Pass::KawaseUp => &mut self.pipelines.kawase_up_pipeline,
        };
        pipeline.update_buffer(&device, &device_context, &[params.unwrap_or_default()])?;
        pipeline.draw_range_with_texture(
            &device_context,
            slice::from_ref(&source),
            &batch_params,
            slice::from_ref(&Some(sampler)),
            0,
            1,
        )?;

        Ok(held)
    }

    /// Flattens open layers in source coordinates without changing their eventual composites.
    fn backdrop_source(
        &mut self,
        depth: usize,
        clip: Option<Bounds<ScaledPixels>>,
    ) -> Result<Option<ID3D11ShaderResourceView>> {
        let frame = self.filter_target(FilterTarget::Frame)?;
        if depth == 0 {
            return Ok(frame.source);
        }
        let target = self.filter_target(FilterTarget::Backdrop)?;
        let mut sources = vec![frame.source];
        for level in 0..depth {
            sources.push(self.filter_target(FilterTarget::Layer(level))?.source);
        }
        let (device, context, sampler, batch_params) = self.pipeline_handles()?;
        let viewport = self
            .resources
            .as_ref()
            .context("resources missing")?
            .viewport;
        let bounds = Bounds::new(
            point(ScaledPixels(0.), ScaledPixels(0.)),
            size(ScaledPixels(viewport.Width), ScaledPixels(viewport.Height)),
        );
        let params = [FilterParams {
            source_bounds: bounds,
            fade_bounds: bounds,
            scale: 1.,
            ..Default::default()
        }];
        unsafe {
            context.OMSetRenderTargets(Some(slice::from_ref(&target.view)), None);
            context.ClearRenderTargetView(
                target.view.as_ref().context("missing backdrop target")?,
                &[0.; 4],
            );
            context.RSSetViewports(Some(slice::from_ref(&viewport)));
        }
        match clip
            .map(|clip| self.scissor(clip, 1))
            .transpose()?
            .flatten()
        {
            Some(within) => self.set_scissor(within),
            None => self.reset_scissor()?,
        }
        self.pipelines
            .composite_pipeline
            .update_buffer(&device, &context, &params)?;
        for source in sources {
            self.pipelines.composite_pipeline.draw_range_with_texture(
                &context,
                slice::from_ref(&source),
                &batch_params,
                slice::from_ref(&Some(sampler.clone())),
                0,
                1,
            )?;
        }
        Ok(target.source)
    }

    /// Blurs the frame within `clip`, the union of the batch's backdrops grown by the kernel
    /// inside `blur_source`, and draws the batch over it. A backdrop samples only within its
    /// own bounds, so nothing outside the union is worth blurring.
    fn draw_backdrops(
        &mut self,
        first: usize,
        count: usize,
        sigma: f32,
        clip: Option<Bounds<ScaledPixels>>,
        mirrored: bool,
        stack: &[usize],
    ) -> Result<()> {
        let frame = self.backdrop_source(
            stack.len(),
            clip.map(|clip| clip.dilate(BlurPasses::for_sigma(sigma).source_margin())),
        )?;
        let blurred = self.blur_source(frame, None, sigma, clip)?;
        self.resume_target(stack, mirrored)?;

        let (_, device_context, sampler, batch_params) = self.pipeline_handles()?;

        // The hole first, the blurred copy into it second: together they are
        // `dst = mix(dst, blurred, k)`, which leaves a see-through window as clear as it was.
        self.pipelines.backdrop_pipeline.draw_range_shaded(
            &device_context,
            &self.pipelines.backdrop_punch,
            slice::from_ref(&blurred),
            &batch_params,
            slice::from_ref(&Some(sampler.clone())),
            first as u32,
            count as u32,
        )?;
        self.pipelines.backdrop_pipeline.draw_range_with_texture(
            &device_context,
            slice::from_ref(&blurred),
            &batch_params,
            slice::from_ref(&Some(sampler)),
            first as u32,
            count as u32,
        )
    }

    /// Points the pipeline back at what the frame is drawn into, offscreen or not.
    fn restore_frame(&self, mirrored: bool) -> Result<()> {
        if mirrored {
            return self.open_target(None);
        }

        let resources = self.resources.as_ref().context("resources missing")?;
        let devices = self.devices.as_ref().context("devices missing")?;
        unsafe {
            devices
                .device_context
                .OMSetRenderTargets(Some(slice::from_ref(&resources.render_target_view)), None);
            devices
                .device_context
                .RSSetViewports(Some(slice::from_ref(&resources.viewport)));
        }
        self.reset_scissor()?;

        Ok(())
    }

    /// Copies the offscreen frame onto the swap chain.
    fn blit_frame(&mut self) -> Result<()> {
        let source = {
            let resources = self.resources.as_ref().context("resources missing")?;
            resources.filters.get(FilterTarget::Frame)?.source.clone()
        };
        self.restore_frame(false)?;

        let (device, device_context, sampler, batch_params) = self.pipeline_handles()?;

        self.pipelines.blit_pipeline.update_buffer(
            &device,
            &device_context,
            &[FilterParams::default()],
        )?;
        self.pipelines.blit_pipeline.draw_range_with_texture(
            &device_context,
            slice::from_ref(&source),
            &batch_params,
            slice::from_ref(&Some(sampler)),
            0,
            1,
        )
    }

    /// Clamps a region to the target it is drawn into, shrunk to the blur step it runs at. Every
    /// texel the region touches is covered, so a blur level is written out to the frame's edge
    /// even where the region starts part way into a texel.
    fn scissor(&self, bounds: Bounds<ScaledPixels>, shrink: u32) -> Result<Option<[u32; 4]>> {
        let resources = self.resources.as_ref().context("resources missing")?;
        let (width, height) = level_size(&resources.viewport, shrink);
        let shrink = shrink as f32;
        let edge = |at: f32, round: fn(f32) -> f32, limit: u32| {
            (round(at / shrink).max(0.) as u32).min(limit)
        };
        let left = edge(bounds.origin.x.0, f32::floor, width);
        let top = edge(bounds.origin.y.0, f32::floor, height);
        let right = edge(bounds.origin.x.0 + bounds.size.width.0, f32::ceil, width);
        let bottom = edge(bounds.origin.y.0 + bounds.size.height.0, f32::ceil, height);
        if right <= left || bottom <= top {
            return Ok(None);
        }

        Ok(Some([left, top, right - left, bottom - top]))
    }

    fn set_scissor(&self, within: [u32; 4]) {
        let Some(devices) = self.devices.as_ref() else {
            return;
        };
        let [left, top, width, height] = within;
        unsafe {
            devices.device_context.RSSetScissorRects(Some(&[RECT {
                left: left as i32,
                top: top as i32,
                right: (left + width) as i32,
                bottom: (top + height) as i32,
            }]));
        }
    }

    fn reset_scissor(&self) -> Result<()> {
        let resources = self.resources.as_ref().context("resources missing")?;
        self.set_scissor([
            0,
            0,
            resources.viewport.Width as u32,
            resources.viewport.Height as u32,
        ]);

        Ok(())
    }

    fn discard_depth_buffer(&self) -> Option<()> {
        let context1 = self.devices.as_ref()?.device_context1.as_ref()?;
        let depth_stencil_view = self.resources.as_ref()?.depth_stencil_view.as_ref()?;
        unsafe { context1.DiscardView(depth_stencil_view) };
        Some(())
    }

    #[inline]
    pub(crate) fn present(&mut self) -> Result<()> {
        let result = unsafe {
            self.resources
                .as_ref()
                .expect("resources missing")
                .swap_chain
                .Present(0, DXGI_PRESENT(0))
        };
        crate::fast::on_present(self.hwnd, self.direct_composition.is_some(), result.0);
        result.ok().context("Presenting swap chain failed")
    }

    pub(crate) fn handle_device_lost(&mut self, directx_devices: &DirectXDevices) -> Result<()> {
        try_to_recover_from_device_lost(|| {
            self.handle_device_lost_impl(directx_devices)
                .context("D3D11Renderer handling device lost")
        })
    }

    fn handle_device_lost_impl(&mut self, directx_devices: &DirectXDevices) -> Result<()> {
        crate::fast::layers::release_tiles(self);
        crate::fast::composition::release(self);
        let disable_direct_composition = self.direct_composition.is_none();

        unsafe {
            #[cfg(debug_assertions)]
            if let Some(devices) = &self.devices {
                report_live_objects(&devices.device)
                    .context("Failed to report live objects after device lost")
                    .log_err();
            }

            self.resources.take();
            if let Some(devices) = &self.devices {
                devices.device_context.OMSetRenderTargets(None, None);
                devices.device_context.ClearState();
                devices.device_context.Flush();
                #[cfg(debug_assertions)]
                report_live_objects(&devices.device)
                    .context("Failed to report live objects after device lost")
                    .log_err();
            }

            self.direct_composition.take();
            self.devices.take();
        }

        let devices = DirectXRendererDevices::new(directx_devices, disable_direct_composition)
            .context("Recreating DirectX devices")?;
        crate::fast::frame::FrameState::adapter_changed(
            &mut self.fast_frame,
            &self.atlas,
            &devices.adapter,
        );
        self.fast_partial = crate::fast::partial::Partial::for_adapter(&devices.adapter);
        let resources = DirectXResources::new(
            &devices,
            self.width,
            self.height,
            self.hwnd,
            disable_direct_composition,
        )
        .context("Creating DirectX resources")?;
        let globals = DirectXGlobalElements::new(&devices.device)
            .context("Creating DirectXGlobalElements")?;
        let pipelines = DirectXRenderPipelines::new(&devices.device)
            .context("Creating DirectXRenderPipelines")?;

        let direct_composition = if disable_direct_composition {
            None
        } else {
            let composition =
                DirectComposition::new(devices.dxgi_device.as_ref().unwrap(), self.hwnd)?;
            composition.set_swap_chain(&resources.swap_chain)?;
            Some(composition)
        };

        self.atlas
            .handle_device_lost(&devices.device, &devices.device_context);

        unsafe {
            devices.device_context.OMSetRenderTargets(
                Some(slice::from_ref(&resources.render_target_view)),
                resources.depth_stencil_view.as_ref(),
            );
        }
        self.devices = Some(devices);
        self.resources = Some(resources);
        self.globals = globals;
        self.pipelines = pipelines;
        self.direct_composition = direct_composition;
        crate::fast::composition::recreate(self)?;
        self.skip_draws = true;
        Ok(())
    }

    /// Renders and presents a scene unless drawing is paused after device recovery.
    pub fn draw(
        &mut self,
        scene: &Scene,
        background_appearance: WindowBackgroundAppearance,
    ) -> Result<()> {
        if self.skip_draws || !crate::fast::device_recovery::can_draw(self) {
            // skip drawing this frame, we just recovered from a device lost event
            // and so likely do not have the textures anymore that are required for drawing
            return Ok(());
        }
        if !crate::fast::partial::draw(self, scene, background_appearance)? {
            self.render(scene, background_appearance)?;
        }
        self.present()
    }

    /// Clear the render target for `background_appearance` and encode every
    /// primitive batch of `scene` into it, without presenting. Shared by
    /// [`draw`](Self::draw) (which then presents) and
    /// [`render_to_image`](Self::render_to_image) (which reads the target back
    /// instead), so the two cannot drift.
    pub(crate) fn render(
        &mut self,
        scene: &Scene,
        background_appearance: WindowBackgroundAppearance,
    ) -> Result<()> {
        self.frame_time = Instant::now();
        crate::fast::layers::raster::rasterize_tiles(self, scene)?;
        // Filtered layers and backdrops draw offscreen, where the depth buffer and the opaque
        // pre-pass cannot follow, so such a frame goes without them.
        let filtered = !scene.effects.is_empty() || !scene.backdrops.is_empty();
        let depth_scale = quad_depth_scale(scene.quads.len());
        let clear = match background_appearance {
            WindowBackgroundAppearance::Opaque => [1.0f32; 4],
            _ => [0.0f32; 4],
        };
        self.pre_draw(&clear, depth_scale, filtered)?;
        self.upload_scene_buffers(scene)?;
        if filtered {
            let drawn = self.with_scissor(|renderer| renderer.render_filtered(scene, clear));
            self.release_targets_idle_at(self.frame_time);
            return drawn;
        }
        let drawn = crate::fast::frame::draw_batches(self, scene)?;
        self.release_targets_idle_at(self.frame_time);
        if drawn {
            return Ok(());
        }

        let annotation = self
            .devices
            .as_ref()
            .and_then(|devices| devices.annotation.clone())
            .filter(|annotation| unsafe { annotation.GetStatus().as_bool() });

        if !scene.quads.is_empty() {
            let _annotation = annotation.as_ref().map(|annotation| {
                Annotation::new(
                    annotation,
                    HSTRING::from(format!("opaque quads ({})", scene.quads.len())),
                )
            });
            self.draw_opaque_quads(scene.quads.len())?;
        }

        let mut quad_cursor: u32 = 0;
        let mut path_tile_cursor = 0;
        for batch in scene.batches() {
            let _annotation = annotation
                .as_ref()
                .map(|annotation| Annotation::new(annotation, HSTRING::from(batch.label())));

            // Quad shaders assign each quad its own depth.
            // In every other batch type, the depth is fixed to the position of the quad cursor.
            if matches!(&batch, PrimitiveBatch::Quads(_)) {
                self.set_viewport_depth_range(0.0, 1.0)?;
            } else {
                let depth = quad_depth(quad_cursor, depth_scale);
                self.set_viewport_depth_range(depth, depth)?;
            }

            match batch {
                PrimitiveBatch::Shadows(range) => self.draw_shadows(range.start, range.len()),
                PrimitiveBatch::Quads(range) => {
                    quad_cursor += range.len() as u32;
                    self.draw_quads(range.start, range.len())
                }
                PrimitiveBatch::Paths(range) => {
                    let tiles_start = path_tile_cursor;
                    path_tile_cursor += scene.paths[range]
                        .iter()
                        .map(PaintedPath::tile_count)
                        .sum::<usize>();
                    self.draw_paths(tiles_start..path_tile_cursor)
                }
                PrimitiveBatch::Underlines(range) => self.draw_underlines(range.start, range.len()),
                PrimitiveBatch::MonochromeSprites { texture_id, range } => {
                    self.draw_monochrome_sprites(texture_id, range.start, range.len())
                }
                PrimitiveBatch::SubpixelSprites { texture_id, range } => {
                    self.draw_subpixel_sprites(texture_id, range.start, range.len())
                }
                PrimitiveBatch::PolychromeSprites { texture_id, range } => {
                    self.draw_polychrome_sprites(texture_id, range.start, range.len())
                }
                PrimitiveBatch::Surfaces(range) => self.draw_surfaces(&scene.surfaces[range]),
                // Native views are only composited on macOS.
                PrimitiveBatch::NativeViews(_) => Ok(()),
                PrimitiveBatch::Shaders { shader, range } => {
                    self.draw_custom_shaders(shader, range.start, range.len())
                }
                // A frame with backdrops is drawn by `render_filtered`.
                PrimitiveBatch::Backdrops(_) => Ok(()),
            }
            .with_context(|| {
                format!(
                    "scene too large:\
                    {} paths, {} shadows, {} quads, {} underlines, {} mono, {} subpixel, {} poly, {} surfaces",
                    scene.paths.len(),
                    scene.shadows.len(),
                    scene.quads.len(),
                    scene.underlines.len(),
                    scene.monochrome_sprites.len(),
                    scene.subpixel_sprites.len(),
                    scene.polychrome_sprites.len(),
                    scene.surfaces.len(),
                )
            })?;
        }
        self.discard_depth_buffer();
        Ok(())
    }

    /// Draws a frame that has filtered layers or backdrops: each layer is drawn into an
    /// offscreen target and composited back through its filter, and a frame with backdrops is
    /// itself drawn offscreen so they can sample what lies under them. Every other batch draws as
    /// `fast::frame::draw_batch` draws it, into whichever target is open.
    fn render_filtered(&mut self, scene: &Scene, clear: [f32; 4]) -> Result<()> {
        // Popup and composition surfaces lend the renderer their own viewport, so the targets
        // follow whichever surface is being drawn.
        if let Some(resources) = self.resources.as_mut() {
            let (width, height) = (
                resources.viewport.Width as u32,
                resources.viewport.Height as u32,
            );
            if (resources.filters.width, resources.filters.height) != (width, height) {
                resources.filters = FilterTargets::new(width, height);
            }
        }
        // Backdrops read what the frame has drawn so far, which the swap chain cannot be sampled
        // from, so a frame carrying them is drawn offscreen and blitted back at the end. The copy
        // starts as the swap chain does, or what nothing covers turns see-through only while a
        // backdrop is on screen.
        let mirrored = !scene.backdrops.is_empty();
        if mirrored {
            let cleared = self.filter_target(FilterTarget::Frame)?.view;
            let devices = self.devices.as_ref().context("devices missing")?;
            if let Some(cleared) = cleared.as_ref() {
                unsafe {
                    devices
                        .device_context
                        .ClearRenderTargetView(cleared, &clear)
                };
            }
        }
        // No depth buffer from here on: `pre_draw` bound it.
        self.restore_frame(mirrored)?;

        let mut stack: Vec<usize> = Vec::new();
        // What each open layer will be composited through: neighbours that ask for the same filter
        // share one target, so a list of separately blurred rows costs one pass, not one per row.
        let mut spans: Vec<Bounds<ScaledPixels>> = Vec::new();
        let mut cursor = crate::fast::frame::BatchCursor::default();
        let occlusion = crate::fast::occlusion::Occlusion::default();

        for batch in scene.batches() {
            let wanted = scene
                .filtered(scene.batch_order(&batch))
                .map(|index| scene.filter_chain(index))
                .unwrap_or_default();
            let shared = stack
                .iter()
                .zip(wanted.iter())
                .take_while(|(open, next)| open == next)
                .count();

            let mut merged = false;
            while stack.len() > shared {
                if stack.len() == shared + 1
                    && wanted.len() == stack.len()
                    && let Some(open) = stack.last_mut()
                    && let Some(span) = spans.last_mut()
                {
                    let next = scene.effects[wanted[shared]];
                    let layer = scene.effects[*open];
                    if layer.can_merge_with(&next) {
                        *open = wanted[shared];
                        *span = span.union(&next.destination_clip());
                        merged = true;
                        break;
                    }
                }

                let index = stack.pop().expect("the stack is not empty");
                let layer = scene.effects[index];
                let clip = spans.pop().unwrap_or_else(|| layer.destination_clip());
                self.close_layer(&stack, layer, clip, mirrored)?;
            }

            for index in wanted.iter().skip(shared + usize::from(merged)) {
                if stack.len() >= LAYER_DEPTH {
                    break;
                }
                let layer = scene.effects[*index];
                self.open_layer(stack.len())?;
                stack.push(*index);
                spans.push(layer.destination_clip());
            }
            // The filter passes bind behind the draw state's back.
            self.fast_frame.state.forget();
            if matches!(
                batch,
                PrimitiveBatch::Backdrops(_) | PrimitiveBatch::SubpixelSprites { .. }
            ) {
                if cursor.restore_upload {
                    // A rounded clip group put its child scene's instances in the buffers. The
                    // flag stays set so the next fast batch restores the path buffers too.
                    self.upload_scene_buffers(scene)?;
                }
                // These fragments read the rounded clip's flags at b2, where a custom shader
                // leaves its globals.
                let devices = self.devices.as_ref().context("devices missing")?;
                let target = crate::fast::frame::Target {
                    device: &devices.device,
                    device_context: &devices.device_context,
                    atlas: &self.atlas,
                    globals: &self.globals,
                    depth_scale: None,
                };
                crate::fast::rounded_clip::bind(&target, &mut self.fast_frame.rounded_masks, None)?;
            }

            match batch {
                PrimitiveBatch::Backdrops(range) => {
                    let backdrops = &scene.backdrops[range.clone()];
                    let sigma = backdrops
                        .iter()
                        .fold(0., |widest: f32, backdrop| widest.max(backdrop.blur));
                    let clip = backdrops
                        .iter()
                        .map(|backdrop| backdrop.bounds)
                        .reduce(|union, bounds| union.union(&bounds));
                    self.draw_backdrops(range.start, range.len(), sigma, clip, mirrored, &stack)
                }
                PrimitiveBatch::SubpixelSprites { texture_id, range } if !stack.is_empty() => {
                    self.draw_subpixel_sprites_layered(texture_id, range.start, range.len())
                }
                batch => {
                    let devices = self.devices.as_ref().context("devices missing")?;
                    let target = crate::fast::frame::Target {
                        device: &devices.device,
                        device_context: &devices.device_context,
                        atlas: &self.atlas,
                        globals: &self.globals,
                        depth_scale: None,
                    };
                    crate::fast::frame::draw_batch(
                        &target,
                        &mut self.pipelines,
                        &mut self.fast_frame,
                        scene,
                        batch,
                        &mut cursor,
                        &occlusion,
                        None,
                        None,
                    )
                }
            }?;
        }

        while let Some(index) = stack.pop() {
            let layer = scene.effects[index];
            let clip = spans.pop().unwrap_or_else(|| layer.destination_clip());
            self.close_layer(&stack, layer, clip, mirrored)?;
        }

        if mirrored {
            self.blit_frame()?;
        }
        self.fast_frame.state.forget();

        Ok(())
    }

    /// Runs `draw` with the rasterizer clipping to the scissor rect, which starts out as the
    /// whole viewport, and puts the unscissored state back after it.
    fn with_scissor(&mut self, draw: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let (scissored, rasterizer) = {
            let resources = self.resources.as_ref().context("resources missing")?;
            (
                resources.scissored_rasterizer.clone(),
                resources.rasterizer.clone(),
            )
        };
        let context = self
            .devices
            .as_ref()
            .context("devices missing")?
            .device_context
            .clone();
        unsafe { context.RSSetState(&scissored) };
        self.reset_scissor()?;
        let drawn = draw(self);
        unsafe { context.RSSetState(&rasterizer) };
        drawn
    }

    /// Frees offscreen targets that no frame has drawn through for `IDLE_RELEASE`. Every frame
    /// checks this itself, so a caller only needs it for a window that has stopped drawing.
    pub fn release_idle_targets(&mut self) {
        self.release_targets_idle_at(Instant::now());
    }

    /// Drops every offscreen target that no frame has drawn through within `IDLE_RELEASE` of
    /// `now`. The device context keeps a texture alive until the work that uses it is done, so
    /// this is safe while earlier frames are still in flight.
    fn release_targets_idle_at(&mut self, now: Instant) {
        let Some(resources) = self.resources.as_mut() else {
            return;
        };
        resources.filters.release_idle(now);
    }

    /// One filter target, created if no frame has drawn through it since it was last released.
    fn filter_target(&mut self, target: FilterTarget) -> Result<RenderTexture> {
        let now = self.frame_time;
        let device = &self.devices.as_ref().context("devices missing")?.device;
        self.resources
            .as_mut()
            .context("resources missing")?
            .filters
            .touch(device, target, now)
    }

    /// Render `scene` to an offscreen CPU image **without presenting** so
    /// the window need never be shown or visible (the macOS headless path
    /// goes through MetalRenderer; this is the Windows analogue). Draws into
    /// the existing render target, copies it into a `D3D11_USAGE_STAGING`
    /// texture, maps it, and converts BGRA to RGBA.
    #[cfg(feature = "test-support")]
    pub fn render_to_image(
        &mut self,
        scene: &Scene,
        background_appearance: WindowBackgroundAppearance,
    ) -> Result<image::RgbaImage> {
        // A pending device-lost recovery (`skip_draws`) leaves the atlas holding
        // tile references from the previous device; drawing before the forced
        // re-render rebuilds them panics in `DirectXAtlasTextures::texture`.
        anyhow::ensure!(
            !self.skip_draws,
            "render_to_image unavailable while recovering from a lost device"
        );
        self.render(scene, background_appearance)?;

        let devices = self.devices.as_ref().context("devices missing")?;
        let device = &devices.device;
        let context = &devices.device_context;
        let resources = self.resources.as_ref().context("resources missing")?;
        let render_target = resources
            .render_target
            .as_ref()
            .context("render target missing")?;

        // A CPU-readable copy of the render target.
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { render_target.GetDesc(&mut desc) };
        let width = desc.Width;
        let height = desc.Height;
        let staging_desc = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
            MipLevels: 1,
            ArraySize: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            ..desc
        };
        let mut staging: Option<ID3D11Texture2D> = None;
        unsafe { device.CreateTexture2D(&staging_desc, None, Some(&mut staging))? };
        let staging = staging.context("creating staging texture")?;
        unsafe { context.CopyResource(&staging, render_target) };

        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe { context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))? };
        let row_bytes = (width as usize) * 4;
        let mut pixels = vec![0u8; row_bytes * height as usize];
        // SAFETY: `Map` succeeded, so `pData` points at `RowPitch * height`
        // readable bytes for as long as the mapping is held, and `RowPitch >=
        // row_bytes` (it only ever adds trailing padding). `pixels` is sized
        // `row_bytes * height`, so every copy stays in bounds on both sides,
        // and the regions cannot overlap (`pixels` is a fresh allocation).
        unsafe {
            let src = mapped.pData as *const u8;
            for row in 0..height as usize {
                let s = src.add(row * mapped.RowPitch as usize);
                let d = pixels.as_mut_ptr().add(row * row_bytes);
                std::ptr::copy_nonoverlapping(s, d, row_bytes);
            }
            context.Unmap(&staging, 0);
        }
        // The render target is BGRA; image::RgbaImage expects RGBA.
        for px in pixels.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        image::RgbaImage::from_raw(width, height, pixels)
            .context("Failed to build RgbaImage from staging readback")
    }

    fn set_viewport_depth_range(&self, minimum_depth: f32, maximum_depth: f32) -> Result<()> {
        let devices = self.devices.as_ref().context("devices missing")?;
        let resources = self.resources.as_ref().context("resources missing")?;
        // Equal endpoints collapse every shader depth to the same value.
        let viewport = D3D11_VIEWPORT {
            MinDepth: minimum_depth,
            MaxDepth: maximum_depth,
            ..resources.viewport
        };
        unsafe {
            devices
                .device_context
                .RSSetViewports(Some(slice::from_ref(&viewport)))
        };
        Ok(())
    }

    fn draw_opaque_quads(&self, quad_count: usize) -> Result<()> {
        let devices = self.devices.as_ref().context("devices missing")?;
        self.pipelines.opaque_quad_pipeline.draw(
            &devices.device_context,
            &self.pipelines.quad_pipeline,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            quad_count as u32,
        )
    }

    /// Resizes the render target, requesting device recovery if the resize fails.
    pub fn resize(&mut self, new_size: Size<DevicePixels>) {
        crate::fast::device_recovery::resize(self, new_size);
    }

    pub(crate) fn try_resize(&mut self, new_size: Size<DevicePixels>) -> Result<()> {
        let width = new_size.width.0.max(1) as u32;
        let height = new_size.height.0.max(1) as u32;
        if self.width == width && self.height == height {
            return Ok(());
        }
        self.width = width;
        self.height = height;
        crate::fast::layers::release_tiles(self);

        // Clear the render target before resizing
        let devices = self.devices.as_ref().context("devices missing")?;
        unsafe { devices.device_context.OMSetRenderTargets(None, None) };
        let resources = self.resources.as_mut().context("resources missing")?;
        resources.render_target.take();
        resources.render_target_view.take();

        // Resizing the swap chain requires a call to the underlying DXGI adapter, which can return the device removed error.
        // The app might have moved to a monitor that's attached to a different graphics device.
        // When a graphics device is removed or reset, the desktop resolution often changes, resulting in a window size change.
        // But here we just return the error, because we are handling device lost scenarios elsewhere.
        unsafe {
            resources
                .swap_chain
                .ResizeBuffers(
                    BUFFER_COUNT as u32,
                    width,
                    height,
                    RENDER_TARGET_FORMAT,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )
                .context("Failed to resize swap chain")?;
        }

        resources.recreate_resources(devices, width, height)?;

        unsafe {
            devices.device_context.OMSetRenderTargets(
                Some(slice::from_ref(&resources.render_target_view)),
                resources.depth_stencil_view.as_ref(),
            );
        }
        crate::fast::composition::resize(self)?;

        Ok(())
    }

    pub(crate) fn upload_scene_buffers(&mut self, scene: &Scene) -> Result<()> {
        let devices = self.devices.as_ref().context("devices missing")?;

        if !scene.shadows.is_empty() {
            self.pipelines.shadow_pipeline.update_buffer(
                &devices.device,
                &devices.device_context,
                &scene.shadows,
            )?;
        }

        if !scene.backdrops.is_empty() {
            self.pipelines.backdrop_pipeline.update_buffer(
                &devices.device,
                &devices.device_context,
                &scene.backdrops,
            )?;
        }

        if !scene.quads.is_empty() {
            self.pipelines.quad_pipeline.update_buffer(
                &devices.device,
                &devices.device_context,
                &scene.quads,
            )?;
        }

        if !scene.shaders.is_empty() {
            self.pipelines.custom_shaders.update_buffer(
                &devices.device,
                &devices.device_context,
                &scene.shaders,
            )?;
        }

        if !scene.paths.is_empty() {
            let mut paints = Vec::with_capacity(scene.paths.len());
            let mut curves = Vec::new();
            let mut tiles = Vec::new();
            for path in &scene.paths {
                path.append_to(&mut paints, &mut curves, &mut tiles);
            }

            self.pipelines.path_tile_pipeline.update_buffer(
                &devices.device,
                &devices.device_context,
                &tiles,
            )?;
            self.pipelines
                .path_curves
                .write(&devices.device, &devices.device_context, &curves)?;
            self.pipelines
                .path_paints
                .write(&devices.device, &devices.device_context, &paints)?;
            let buffers = [
                self.pipelines.path_curves.view.clone(),
                self.pipelines.path_paints.view.clone(),
            ];
            unsafe {
                devices
                    .device_context
                    .VSSetShaderResources(2, Some(&buffers));
                devices
                    .device_context
                    .PSSetShaderResources(2, Some(&buffers));
            }
        }

        if !scene.underlines.is_empty() {
            self.pipelines.underline_pipeline.update_buffer(
                &devices.device,
                &devices.device_context,
                &scene.underlines,
            )?;
        }

        if !scene.monochrome_sprites.is_empty() {
            self.pipelines.mono_sprites.update_buffer(
                &devices.device,
                &devices.device_context,
                &scene.monochrome_sprites,
            )?;
        }

        if !scene.subpixel_sprites.is_empty() {
            self.pipelines.subpixel_sprites.update_buffer(
                &devices.device,
                &devices.device_context,
                &scene.subpixel_sprites,
            )?;
        }

        if !scene.polychrome_sprites.is_empty() {
            self.pipelines.poly_sprites.update_buffer(
                &devices.device,
                &devices.device_context,
                &scene.polychrome_sprites,
            )?;
        }

        Ok(())
    }

    fn draw_shadows(&mut self, start: usize, len: usize) -> Result<()> {
        if len == 0 {
            return Ok(());
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        self.pipelines.shadow_pipeline.draw_range(
            &devices.device_context,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            start as u32,
            len as u32,
        )
    }

    fn draw_quads(&mut self, start: usize, len: usize) -> Result<()> {
        if len == 0 {
            return Ok(());
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        self.pipelines.quad_pipeline.draw_range(
            &devices.device_context,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            start as u32,
            len as u32,
        )
    }

    fn draw_custom_shaders(&mut self, shader: ShaderId, start: usize, len: usize) -> Result<()> {
        if len == 0 {
            return Ok(());
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        let viewport = self
            .resources
            .as_ref()
            .context("resources missing")?
            .viewport;
        let drawn = self.pipelines.custom_shaders.draw(
            &devices.device,
            &devices.device_context,
            shader,
            [viewport.Width, viewport.Height],
            start as u32,
            len as u32,
        );
        // A custom shader reads its instances from the register the path buffers sit in.
        let buffers = [
            self.pipelines.path_curves.view.clone(),
            self.pipelines.path_paints.view.clone(),
        ];
        unsafe {
            devices
                .device_context
                .VSSetShaderResources(2, Some(&buffers));
            devices
                .device_context
                .PSSetShaderResources(2, Some(&buffers));
        }
        drawn
    }

    /// Draws ClearType glyphs into an offscreen layer; see `subpixel_sprite_layered_fragment`
    /// for why a layer needs a different blend.
    fn draw_subpixel_sprites_layered(
        &mut self,
        texture_id: AtlasTextureId,
        start: usize,
        len: usize,
    ) -> Result<()> {
        if len == 0 {
            return Ok(());
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        let Some(texture_view) = self.atlas.get_texture_view(texture_id) else {
            return Ok(());
        };
        self.pipelines.subpixel_sprites.draw_range_shaded(
            &devices.device_context,
            &self.pipelines.subpixel_sprites_layered,
            &texture_view,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            slice::from_ref(&self.globals.sampler),
            start as u32,
            len as u32,
        )
    }

    fn draw_paths(&mut self, tile_range: Range<usize>) -> Result<()> {
        if tile_range.is_empty() {
            return Ok(());
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        self.pipelines.path_tile_pipeline.draw_range(
            &devices.device_context,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            tile_range.start as u32,
            tile_range.len() as u32,
        )
    }

    fn draw_underlines(&mut self, start: usize, len: usize) -> Result<()> {
        if len == 0 {
            return Ok(());
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        self.pipelines.underline_pipeline.draw_range(
            &devices.device_context,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            start as u32,
            len as u32,
        )
    }

    fn draw_monochrome_sprites(
        &mut self,
        texture_id: AtlasTextureId,
        start: usize,
        len: usize,
    ) -> Result<()> {
        if len == 0 {
            return Ok(());
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        let Some(texture_view) = self.atlas.get_texture_view(texture_id) else {
            return Ok(());
        };
        self.pipelines.mono_sprites.draw_range_with_texture(
            &devices.device_context,
            &texture_view,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            slice::from_ref(&self.globals.sampler),
            start as u32,
            len as u32,
        )
    }

    fn draw_subpixel_sprites(
        &mut self,
        texture_id: AtlasTextureId,
        start: usize,
        len: usize,
    ) -> Result<()> {
        if len == 0 {
            return Ok(());
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        let Some(texture_view) = self.atlas.get_texture_view(texture_id) else {
            return Ok(());
        };
        self.pipelines.subpixel_sprites.draw_range_with_texture(
            &devices.device_context,
            &texture_view,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            slice::from_ref(&self.globals.sampler),
            start as u32,
            len as u32,
        )
    }

    fn draw_polychrome_sprites(
        &mut self,
        texture_id: AtlasTextureId,
        start: usize,
        len: usize,
    ) -> Result<()> {
        if len == 0 {
            return Ok(());
        }
        let devices = self.devices.as_ref().context("devices missing")?;
        let Some(texture_view) = self.atlas.get_texture_view(texture_id) else {
            return Ok(());
        };
        self.pipelines.poly_sprites.draw_range_with_texture(
            &devices.device_context,
            &texture_view,
            self.globals
                .batch_params_buffer
                .as_ref()
                .context("batch params buffer missing")?,
            slice::from_ref(&self.globals.sampler),
            start as u32,
            len as u32,
        )
    }

    fn draw_surfaces(&mut self, surfaces: &[PaintSurface]) -> Result<()> {
        if surfaces.is_empty() {
            return Ok(());
        }
        Ok(())
    }

    /// Returns the specifications of the GPU used by this renderer.
    pub fn gpu_specs(&self) -> Result<GpuSpecs> {
        let devices = self.devices.as_ref().context("devices missing")?;
        let desc = unsafe { devices.adapter.GetDesc1() }?;
        let is_software_emulated = crate::fast::occlusion::is_software_adapter(&desc);
        let device_name = String::from_utf16_lossy(&desc.Description)
            .trim_matches(char::from(0))
            .to_string();
        let driver_name = match desc.VendorId {
            0x10DE => "NVIDIA Corporation".to_string(),
            0x1002 => "AMD Corporation".to_string(),
            0x8086 => "Intel Corporation".to_string(),
            id => format!("Unknown Vendor (ID: {:#X})", id),
        };
        let driver_version = unsafe { devices.adapter.CheckInterfaceSupport(&IDXGIDevice::IID) }
            .map(|version| {
                format!(
                    "{}.{}.{}.{}",
                    version >> 48,
                    (version >> 32) & 0xFFFF,
                    (version >> 16) & 0xFFFF,
                    version & 0xFFFF
                )
            })
            .context("Failed to get gpu driver info")
            .log_err()
            .unwrap_or("Unknown Driver".to_string());
        Ok(GpuSpecs {
            is_software_emulated,
            device_name,
            driver_name,
            driver_info: driver_version,
        })
    }

    /// Resumes drawing after the scene has been rebuilt with the recovered device.
    pub fn mark_drawable(&mut self) {
        self.skip_draws = false;
    }
}

impl DirectXResources {
    pub fn new(
        devices: &DirectXRendererDevices,
        width: u32,
        height: u32,
        hwnd: HWND,
        disable_direct_composition: bool,
    ) -> Result<Self> {
        let swap_chain = if disable_direct_composition {
            create_swap_chain(&devices.dxgi_factory, &devices.device, hwnd, width, height)?
        } else {
            create_swap_chain_for_composition(
                &devices.dxgi_factory,
                &devices.device,
                width,
                height,
            )?
        };

        let (
            render_target,
            render_target_view,
            depth_stencil_texture,
            depth_stencil_view,
            viewport,
        ) = create_resources(devices, &swap_chain, width, height)?;
        let (rasterizer, scissored_rasterizer) =
            set_rasterizer_state(&devices.device, &devices.device_context)?;

        Ok(Self {
            swap_chain,
            render_target: Some(render_target),
            render_target_view,
            depth_stencil_texture,
            depth_stencil_view,
            filters: FilterTargets::new(width, height),
            rasterizer,
            scissored_rasterizer,
            viewport,
        })
    }

    #[inline]
    fn recreate_resources(
        &mut self,
        devices: &DirectXRendererDevices,
        width: u32,
        height: u32,
    ) -> Result<()> {
        let (
            render_target,
            render_target_view,
            depth_stencil_texture,
            depth_stencil_view,
            viewport,
        ) = create_resources(devices, &self.swap_chain, width, height)?;
        // The offscreen targets are rebuilt at the new size by the first frame that needs them.
        self.filters = FilterTargets::new(width, height);
        self.render_target = Some(render_target);
        self.render_target_view = render_target_view;
        self.depth_stencil_texture = depth_stencil_texture;
        self.depth_stencil_view = depth_stencil_view;
        self.viewport = viewport;
        Ok(())
    }
}

impl DirectXRenderPipelines {
    pub fn new(device: &ID3D11Device) -> Result<Self> {
        // A backdrop mixes the blurred copy into what it covers instead of laying it over:
        // the punch scales the destination by `1 - k`, the additive draw after it adds
        // `blurred * k`. Laying it over cost a see-through window its transparency.
        let backdrop_pipeline = PipelineState::new(
            device,
            "backdrop_pipeline",
            ShaderModule::Backdrop,
            16,
            create_blend_state_additive(device)?,
        )?;
        let backdrop_punch = Shading::new(
            device,
            ShaderModule::BackdropPunch,
            create_blend_state_punch(device)?,
        )?;
        let filter_pass = |label, module| {
            PipelineState::new(device, label, module, 1, create_opaque_blend_state(device)?)
        };
        let gaussian_pipeline = filter_pass("gaussian_pipeline", ShaderModule::Gaussian)?;
        let kawase_down_pipeline = filter_pass("kawase_down_pipeline", ShaderModule::KawaseDown)?;
        let kawase_up_pipeline = filter_pass("kawase_up_pipeline", ShaderModule::KawaseUp)?;
        let blit_pipeline = filter_pass("blit_pipeline", ShaderModule::Blit)?;
        let composite_pipeline = PipelineState::new(
            device,
            "composite_pipeline",
            ShaderModule::Mask,
            1,
            create_blend_state_premultiplied(device)?,
        )?;
        let mask_pipeline = PipelineState::new(
            device,
            "mask_pipeline",
            ShaderModule::Mask,
            1,
            create_blend_state_premultiplied(device)?,
        )?;
        let shadow_pipeline = PipelineState::new(
            device,
            "shadow_pipeline",
            ShaderModule::Shadow,
            4,
            create_blend_state(device)?,
        )?;
        let quad_pipeline = PipelineState::new(
            device,
            "quad_pipeline",
            ShaderModule::Quad,
            64,
            create_blend_state(device)?,
        )?;
        let path_tile_pipeline = PipelineState::new(
            device,
            "path_tile_pipeline",
            ShaderModule::PathTile,
            64,
            create_blend_state(device)?,
        )?;
        let path_curves = StructuredBuffer::new(device, "path_curves", 256)?;
        let path_paints = StructuredBuffer::new(device, "path_paints", 64)?;
        let underline_pipeline = PipelineState::new(
            device,
            "underline_pipeline",
            ShaderModule::Underline,
            4,
            create_blend_state(device)?,
        )?;
        let mono_sprites = PipelineState::new(
            device,
            "monochrome_sprite_pipeline",
            ShaderModule::MonochromeSprite,
            512,
            create_blend_state(device)?,
        )?;
        let subpixel_sprites = PipelineState::new(
            device,
            "subpixel_sprite_pipeline",
            ShaderModule::SubpixelSprite,
            512,
            create_blend_state_for_subpixel_rendering(device)?,
        )?;
        // The same glyphs, for when they land in an offscreen layer instead of the frame;
        // see `subpixel_sprite_layered_fragment`.
        let subpixel_sprites_layered = Shading::new(
            device,
            ShaderModule::SubpixelSpriteLayered,
            create_blend_state_premultiplied(device)?,
        )?;
        let poly_sprites = PipelineState::new(
            device,
            "polychrome_sprite_pipeline",
            ShaderModule::PolychromeSprite,
            16,
            create_blend_state(device)?,
        )?;
        let opaque_quad_pipeline = OpaqueQuadPipeline::new(device)?;

        Ok(Self {
            backdrop_pipeline,
            backdrop_punch,
            gaussian_pipeline,
            kawase_down_pipeline,
            kawase_up_pipeline,
            blit_pipeline,
            composite_pipeline,
            mask_pipeline,
            shadow_pipeline,
            quad_pipeline,
            opaque_quad_pipeline,
            path_tile_pipeline,
            path_curves,
            path_paints,
            underline_pipeline,
            mono_sprites,
            subpixel_sprites,
            subpixel_sprites_layered,
            poly_sprites,
            custom_shaders: CustomShaders::new(device)?,
        })
    }
}

impl DirectComposition {
    pub fn new(dxgi_device: &IDXGIDevice, hwnd: HWND) -> Result<Self> {
        let comp_device = get_comp_device(dxgi_device)?;
        let comp_target = unsafe { comp_device.CreateTargetForHwnd(hwnd, false) }?;
        let comp_visual = unsafe { comp_device.CreateVisual() }?;

        Ok(Self {
            comp_device,
            comp_target,
            comp_visual,
        })
    }

    pub fn set_swap_chain(&self, swap_chain: &IDXGISwapChain1) -> Result<()> {
        unsafe {
            self.comp_visual.SetContent(swap_chain)?;
            self.comp_target.SetRoot(&self.comp_visual)?;
            self.comp_device.Commit()?;
        }
        Ok(())
    }
}

impl DirectXGlobalElements {
    pub fn new(device: &ID3D11Device) -> Result<Self> {
        let global_params_buffer = create_constant_buffer::<GlobalParams>(device)?;
        let batch_params_buffer = create_constant_buffer::<BatchParams>(device)?;

        let sampler = unsafe {
            let desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MipLODBias: 0.0,
                MaxAnisotropy: 1,
                ComparisonFunc: D3D11_COMPARISON_ALWAYS,
                BorderColor: [0.0; 4],
                MinLOD: 0.0,
                MaxLOD: D3D11_FLOAT32_MAX,
            };
            let mut output = None;
            device.CreateSamplerState(&desc, Some(&mut output))?;
            output
        };

        Ok(Self {
            global_params_buffer,
            batch_params_buffer,
            sampler,
            fast_uploaded: crate::fast::globals::UploadedGlobals::default(),
        })
    }
}

#[derive(Debug, Default)]
#[repr(C)]
pub(crate) struct GlobalParams {
    pub(crate) gamma_ratios: [f32; 4],
    pub(crate) viewport_size: [f32; 2],
    pub(crate) grayscale_enhanced_contrast: f32,
    pub(crate) subpixel_enhanced_contrast: f32,
    pub(crate) is_bgr: u32,
    pub(crate) depth_scale: f32,
    pub(crate) _pad: [u32; 2],
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C, align(16))]
struct BatchParams {
    start_index: u32,
    _padding: [u32; 3],
}

pub(crate) struct StructuredBuffer<T> {
    pub(crate) label: &'static str,
    pub(crate) buffer: ID3D11Buffer,
    pub(crate) capacity: usize,
    pub(crate) view: Option<ID3D11ShaderResourceView>,
    pub(crate) _marker: std::marker::PhantomData<T>,
}

impl<T> StructuredBuffer<T> {
    fn new(device: &ID3D11Device, label: &'static str, capacity: usize) -> Result<Self> {
        let buffer = create_buffer(device, std::mem::size_of::<T>(), capacity)?;
        let view = create_buffer_view(device, &buffer)?;
        Ok(StructuredBuffer {
            label,
            buffer,
            capacity,
            view,
            _marker: std::marker::PhantomData,
        })
    }

    pub(crate) fn write(
        &mut self,
        device: &ID3D11Device,
        device_context: &ID3D11DeviceContext,
        data: &[T],
    ) -> Result<()> {
        self.ensure_capacity(device, data.len())?;
        update_buffer(device_context, &self.buffer, data)
    }

    pub(crate) fn ensure_capacity(&mut self, device: &ID3D11Device, len: usize) -> Result<()> {
        if self.capacity < len {
            let element_size = std::mem::size_of::<T>().max(1);
            let required_size = len.checked_mul(element_size);
            anyhow::ensure!(
                required_size.is_some_and(|size| size <= MAX_INSTANCE_BUFFER_SIZE),
                "{} buffer needs {len} elements of {element_size} bytes, above the maximum of {MAX_INSTANCE_BUFFER_SIZE} bytes",
                self.label
            );
            let new_capacity = len
                .next_power_of_two()
                .min(MAX_INSTANCE_BUFFER_SIZE / element_size);
            log::debug!(
                "Updating {} buffer size from {} to {}",
                self.label,
                self.capacity,
                new_capacity
            );
            let buffer = create_buffer(device, std::mem::size_of::<T>(), new_capacity)?;
            let view = create_buffer_view(device, &buffer)?;
            self.buffer = buffer;
            self.view = view;
            self.capacity = new_capacity;
        }
        Ok(())
    }
}

pub(crate) struct PipelineState<T> {
    pub(crate) vertex: ID3D11VertexShader,
    pub(crate) fragment: ID3D11PixelShader,
    pub(crate) instances: StructuredBuffer<T>,
    pub(crate) blend_state: ID3D11BlendState,
    pub(crate) depth_stencil_state: ID3D11DepthStencilState,
}

impl<T> PipelineState<T> {
    fn new(
        device: &ID3D11Device,
        label: &'static str,
        shader_module: ShaderModule,
        buffer_size: usize,
        blend_state: ID3D11BlendState,
    ) -> Result<Self> {
        let vertex =
            create_vertex_shader(device, shader_bytes(shader_module, ShaderStage::Vertex)?)?;
        let fragment =
            create_fragment_shader(device, shader_bytes(shader_module, ShaderStage::Fragment)?)?;

        Ok(PipelineState {
            vertex,
            fragment,
            instances: StructuredBuffer::new(device, label, buffer_size)?,
            blend_state,
            depth_stencil_state: create_depth_stencil_state(device, D3D11_DEPTH_WRITE_MASK_ZERO)?,
        })
    }

    pub(crate) fn update_buffer(
        &mut self,
        device: &ID3D11Device,
        device_context: &ID3D11DeviceContext,
        data: &[T],
    ) -> Result<()> {
        self.instances.write(device, device_context, data)
    }

    pub(crate) fn draw_range(
        &self,
        device_context: &ID3D11DeviceContext,
        batch_params_buffer: &ID3D11Buffer,
        first_instance: u32,
        instance_count: u32,
    ) -> Result<()> {
        self.ensure_range(first_instance, instance_count)?;
        update_batch_start(device_context, batch_params_buffer, first_instance)?;
        set_pipeline_state(
            device_context,
            slice::from_ref(&self.instances.view),
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
            &self.vertex,
            &self.fragment,
            &self.blend_state,
            &self.depth_stencil_state,
        );
        unsafe {
            device_context.DrawInstanced(4, instance_count, 0, 0);
        }
        Ok(())
    }

    pub(crate) fn draw_range_with_texture(
        &self,
        device_context: &ID3D11DeviceContext,
        texture: &[Option<ID3D11ShaderResourceView>],
        batch_params_buffer: &ID3D11Buffer,
        sampler: &[Option<ID3D11SamplerState>],
        first_instance: u32,
        instance_count: u32,
    ) -> Result<()> {
        self.ensure_range(first_instance, instance_count)?;
        update_batch_start(device_context, batch_params_buffer, first_instance)?;
        set_pipeline_state(
            device_context,
            slice::from_ref(&self.instances.view),
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
            &self.vertex,
            &self.fragment,
            &self.blend_state,
            &self.depth_stencil_state,
        );
        unsafe {
            device_context.PSSetSamplers(0, Some(sampler));
            device_context.VSSetShaderResources(0, Some(texture));
            device_context.PSSetShaderResources(0, Some(texture));
            device_context.DrawInstanced(4, instance_count, 0, 0);
            let unbound = [None];
            device_context.VSSetShaderResources(0, Some(&unbound));
            device_context.PSSetShaderResources(0, Some(&unbound));
        }
        Ok(())
    }

    /// Draws a range of this pipeline's instances with `shading`'s fragment stage and blend in
    /// place of its own, which is how one batch of instances is drawn two ways without a second
    /// copy of it on the GPU.
    #[allow(clippy::too_many_arguments)]
    fn draw_range_shaded(
        &self,
        device_context: &ID3D11DeviceContext,
        shading: &Shading,
        texture: &[Option<ID3D11ShaderResourceView>],
        batch_params_buffer: &ID3D11Buffer,
        sampler: &[Option<ID3D11SamplerState>],
        first_instance: u32,
        instance_count: u32,
    ) -> Result<()> {
        self.ensure_range(first_instance, instance_count)?;
        update_batch_start(device_context, batch_params_buffer, first_instance)?;
        set_pipeline_state(
            device_context,
            slice::from_ref(&self.instances.view),
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
            &self.vertex,
            &shading.fragment,
            &shading.blend_state,
            &self.depth_stencil_state,
        );
        unsafe {
            device_context.PSSetSamplers(0, Some(sampler));
            device_context.VSSetShaderResources(0, Some(texture));
            device_context.PSSetShaderResources(0, Some(texture));
            device_context.DrawInstanced(4, instance_count, 0, 0);
            let unbound = [None];
            device_context.VSSetShaderResources(0, Some(&unbound));
            device_context.PSSetShaderResources(0, Some(&unbound));
        }
        Ok(())
    }

    pub(crate) fn ensure_range(&self, first_instance: u32, instance_count: u32) -> Result<()> {
        anyhow::ensure!(
            first_instance as usize + instance_count as usize <= self.instances.capacity,
            "DirectX instance range exceeds the {} buffer",
            self.instances.label
        );
        Ok(())
    }
}

/// A second way to shade a pipeline's instances: its own fragment stage and blend over the
/// vertex stage and the instance buffer of the pipeline it is handed to.
struct Shading {
    fragment: ID3D11PixelShader,
    blend_state: ID3D11BlendState,
}

impl Shading {
    /// Takes the fragment stage of `shader_module`. The module needs no vertex entry point of
    /// its own, since the draw keeps the pipeline's.
    fn new(
        device: &ID3D11Device,
        shader_module: ShaderModule,
        blend_state: ID3D11BlendState,
    ) -> Result<Self> {
        let fragment =
            create_fragment_shader(device, shader_bytes(shader_module, ShaderStage::Fragment)?)?;
        Ok(Shading {
            fragment,
            blend_state,
        })
    }
}

/// Draws opaque rectangles ahead of everything else, writing depth so that
/// later passes skip the pixels they cover.
pub(crate) struct OpaqueQuadPipeline {
    pub(crate) vertex: ID3D11VertexShader,
    pub(crate) fragment: ID3D11PixelShader,
    pub(crate) blend_state: ID3D11BlendState,
    pub(crate) depth_stencil_state: ID3D11DepthStencilState,
}

impl OpaqueQuadPipeline {
    fn new(device: &ID3D11Device) -> Result<Self> {
        let vertex = create_vertex_shader(
            device,
            shader_bytes(ShaderModule::OpaqueQuad, ShaderStage::Vertex)?,
        )?;
        let fragment = create_fragment_shader(
            device,
            shader_bytes(ShaderModule::OpaqueQuad, ShaderStage::Fragment)?,
        )?;
        Ok(OpaqueQuadPipeline {
            vertex,
            fragment,
            blend_state: create_opaque_blend_state(device)?,
            depth_stencil_state: create_depth_stencil_state(device, D3D11_DEPTH_WRITE_MASK_ALL)?,
        })
    }

    /// Draws every quad, last first. The vertex shader drops all but opaque
    /// rectangles.
    pub(crate) fn draw(
        &self,
        device_context: &ID3D11DeviceContext,
        quad_pipeline: &PipelineState<Quad>,
        batch_params_buffer: &ID3D11Buffer,
        quad_count: u32,
    ) -> Result<()> {
        if quad_count == 0 {
            return Ok(());
        }
        quad_pipeline.ensure_range(0, quad_count)?;
        // Drawing front to back lets the depth test skip pixels that a later
        // quad already covers.
        update_batch_start(device_context, batch_params_buffer, quad_count - 1)?;
        set_pipeline_state(
            device_context,
            slice::from_ref(&quad_pipeline.instances.view),
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
            &self.vertex,
            &self.fragment,
            &self.blend_state,
            &self.depth_stencil_state,
        );
        unsafe { device_context.DrawInstanced(4, quad_count, 0, 0) };
        Ok(())
    }
}

/// The globals the custom shader prelude reads, laid out as its `GpuiShaderGlobals`.
#[derive(Clone, Copy)]
#[repr(C)]
struct CustomShaderGlobals {
    viewport_size: [f32; 2],
    premultiplied_alpha: u32,
    pad: u32,
}

/// The constants naga adds to `SV_VertexID` and `SV_InstanceID`, which Direct3D 11 counts from
/// zero in every draw, so the shader indexes the instances of its batch.
#[derive(Clone, Copy)]
#[repr(C)]
struct NagaConstants {
    first_vertex: i32,
    first_instance: i32,
    other: u32,
    pad: u32,
}

/// The stages of one custom shader, compiled from its HLSL translation.
struct CustomPipeline {
    vertex: ID3D11VertexShader,
    fragment: ID3D11PixelShader,
}

/// Everything custom shaders draw with: a raw buffer of the frame's instances, since naga reads
/// storage buffers as `ByteAddressBuffer`, the two constant buffers the prelude reads, and a
/// pipeline per shader, compiled the first time a frame draws it.
pub(crate) struct CustomShaders {
    buffer: Option<ID3D11Buffer>,
    view: Option<ID3D11ShaderResourceView>,
    /// How many instances the buffer holds.
    capacity: usize,
    globals: Option<ID3D11Buffer>,
    constants: Option<ID3D11Buffer>,
    blend_state: ID3D11BlendState,
    /// The depth test every batch but the opaque pass draws with.
    depth_stencil_state: ID3D11DepthStencilState,
    /// A shader that failed to compile is kept as `None`, so it is not compiled again every
    /// frame.
    pipelines: FxHashMap<ShaderId, Option<CustomPipeline>>,
}

impl CustomShaders {
    fn new(device: &ID3D11Device) -> Result<Self> {
        Ok(Self {
            buffer: None,
            view: None,
            capacity: 0,
            globals: create_constant_buffer::<CustomShaderGlobals>(device)?,
            constants: create_constant_buffer::<NagaConstants>(device)?,
            blend_state: create_blend_state(device)?,
            depth_stencil_state: create_depth_stencil_state(device, D3D11_DEPTH_WRITE_MASK_ZERO)?,
            pipelines: FxHashMap::default(),
        })
    }

    pub(crate) fn update_buffer(
        &mut self,
        device: &ID3D11Device,
        device_context: &ID3D11DeviceContext,
        data: &[ShaderQuad],
    ) -> Result<()> {
        if self.capacity < data.len() || self.buffer.is_none() {
            let element_size = std::mem::size_of::<ShaderQuad>();
            let required_size = std::mem::size_of_val(data);
            anyhow::ensure!(
                required_size <= MAX_INSTANCE_BUFFER_SIZE,
                "custom shader buffer needs {required_size} bytes, above the maximum of {MAX_INSTANCE_BUFFER_SIZE}"
            );
            let capacity = data
                .len()
                .next_power_of_two()
                .max(16)
                .min(MAX_INSTANCE_BUFFER_SIZE / element_size);
            let buffer = create_raw_buffer(device, element_size * capacity)?;
            self.view = create_raw_buffer_view(device, &buffer, element_size * capacity)?;
            self.buffer = Some(buffer);
            self.capacity = capacity;
        }
        let buffer = self
            .buffer
            .as_ref()
            .context("custom shader buffer missing")?;
        update_buffer(device_context, buffer, data)
    }

    /// Draws `count` instances of `shader` from `first` on, or nothing when the shader does not
    /// compile on this device.
    pub(crate) fn draw(
        &mut self,
        device: &ID3D11Device,
        device_context: &ID3D11DeviceContext,
        shader: ShaderId,
        viewport_size: [f32; 2],
        first: u32,
        count: u32,
    ) -> Result<()> {
        anyhow::ensure!(
            (first + count) as usize <= self.capacity,
            "DirectX instance range exceeds the custom shader buffer"
        );
        let pipeline = self.pipelines.entry(shader).or_insert_with(|| {
            compile_custom_pipeline(device, shader)
                .inspect_err(|error| log::error!("{error:#}"))
                .ok()
        });
        let Some(pipeline) = pipeline else {
            return Ok(());
        };

        // Quads blend straight alpha here, so the prelude leaves its colour unpremultiplied.
        let globals = self
            .globals
            .as_ref()
            .context("custom shader globals missing")?;
        update_buffer(
            device_context,
            globals,
            &[CustomShaderGlobals {
                viewport_size,
                premultiplied_alpha: 0,
                pad: 0,
            }],
        )?;
        let constants = self
            .constants
            .as_ref()
            .context("custom shader constants missing")?;
        update_buffer(
            device_context,
            constants,
            &[NagaConstants {
                first_vertex: 0,
                first_instance: first as i32,
                other: 0,
                pad: 0,
            }],
        )?;

        let globals_slot = gpui::HlslShader::GLOBALS_REGISTER;
        let constants_slot = gpui::HlslShader::CONSTANTS_REGISTER;
        let instances_slot = gpui::HlslShader::INSTANCES_REGISTER;
        unsafe {
            device_context.VSSetConstantBuffers(globals_slot, Some(slice::from_ref(&self.globals)));
            device_context.PSSetConstantBuffers(globals_slot, Some(slice::from_ref(&self.globals)));
            device_context
                .VSSetConstantBuffers(constants_slot, Some(slice::from_ref(&self.constants)));
            device_context
                .PSSetConstantBuffers(constants_slot, Some(slice::from_ref(&self.constants)));
            device_context.VSSetShaderResources(instances_slot, Some(slice::from_ref(&self.view)));
            device_context.PSSetShaderResources(instances_slot, Some(slice::from_ref(&self.view)));
            device_context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            device_context.VSSetShader(&pipeline.vertex, None);
            device_context.PSSetShader(&pipeline.fragment, None);
            device_context.OMSetBlendState(&self.blend_state, None, 0xFFFFFFFF);
            device_context.OMSetDepthStencilState(&self.depth_stencil_state, 0);
            device_context.DrawInstanced(4, count, 0, 0);
        }
        Ok(())
    }
}

/// Translates a custom shader to HLSL and compiles both of its stages for shader model 5.0,
/// which needs a device of feature level 11 or above.
fn compile_custom_pipeline(device: &ID3D11Device, shader: ShaderId) -> Result<CustomPipeline> {
    let program = gpui::shader_program(shader)
        .with_context(|| format!("custom shader {} was never registered", shader.0))?;
    anyhow::ensure!(
        unsafe { device.GetFeatureLevel() }.0 >= D3D_FEATURE_LEVEL_11_0.0,
        "custom shader `{}` needs Direct3D feature level 11",
        program.label
    );
    let hlsl = program.to_hlsl()?;
    let vertex = compile_hlsl(&hlsl.source, &hlsl.vertex_entry, "vs_5_0", &program.label)?;
    let fragment = compile_hlsl(&hlsl.source, &hlsl.fragment_entry, "ps_5_0", &program.label)?;
    Ok(CustomPipeline {
        vertex: create_vertex_shader(device, blob_bytes(&vertex))?,
        fragment: create_fragment_shader(device, blob_bytes(&fragment))?,
    })
}

/// Compiles one entry point of HLSL source with the system's `d3dcompiler_47.dll`.
fn compile_hlsl(
    source: &str,
    entry: &str,
    target: &str,
    label: &str,
) -> Result<windows::Win32::Graphics::Direct3D::ID3DBlob> {
    use windows::Win32::Graphics::Direct3D::{
        Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile},
        ID3DInclude,
    };
    use windows::core::PCSTR;

    let entry = std::ffi::CString::new(entry)?;
    let target = std::ffi::CString::new(target)?;
    let name = std::ffi::CString::new(label)?;
    let mut code = None;
    let mut errors = None;
    let result = unsafe {
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            PCSTR::from_raw(name.as_ptr().cast()),
            None,
            None::<&ID3DInclude>,
            PCSTR::from_raw(entry.as_ptr().cast()),
            PCSTR::from_raw(target.as_ptr().cast()),
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(error) = result {
        let message = errors
            .as_ref()
            .map(|errors| String::from_utf8_lossy(blob_bytes(errors)).into_owned())
            .unwrap_or_else(|| error.to_string());
        anyhow::bail!("custom shader `{label}` failed to compile: {message}");
    }
    code.context("the shader compiler returned no bytecode")
}

fn blob_bytes(blob: &windows::Win32::Graphics::Direct3D::ID3DBlob) -> &[u8] {
    unsafe { slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize()) }
}

impl Drop for D3D11Renderer {
    fn drop(&mut self) {
        #[cfg(debug_assertions)]
        if let Some(devices) = &self.devices {
            report_live_objects(&devices.device).ok();
        }
    }
}

#[inline]
fn get_comp_device(dxgi_device: &IDXGIDevice) -> Result<IDCompositionDevice> {
    Ok(unsafe { DCompositionCreateDevice(dxgi_device)? })
}

pub(crate) fn create_swap_chain_for_composition(
    dxgi_factory: &IDXGIFactory6,
    device: &ID3D11Device,
    width: u32,
    height: u32,
) -> Result<IDXGISwapChain1> {
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: width,
        Height: height,
        Format: RENDER_TARGET_FORMAT,
        Stereo: false.into(),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: BUFFER_COUNT as u32,
        // Composition SwapChains only support the DXGI_SCALING_STRETCH Scaling.
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        Flags: 0,
    };
    Ok(unsafe { dxgi_factory.CreateSwapChainForComposition(device, &desc, None)? })
}

fn create_swap_chain(
    dxgi_factory: &IDXGIFactory6,
    device: &ID3D11Device,
    hwnd: HWND,
    width: u32,
    height: u32,
) -> Result<IDXGISwapChain1> {
    use windows::Win32::Graphics::Dxgi::DXGI_MWA_NO_ALT_ENTER;

    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: width,
        Height: height,
        Format: RENDER_TARGET_FORMAT,
        Stereo: false.into(),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: BUFFER_COUNT as u32,
        Scaling: DXGI_SCALING_NONE,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
        Flags: 0,
    };
    let swap_chain =
        unsafe { dxgi_factory.CreateSwapChainForHwnd(device, hwnd, &desc, None, None) }?;
    unsafe { dxgi_factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER) }?;
    Ok(swap_chain)
}

#[inline]
fn create_resources(
    devices: &DirectXRendererDevices,
    swap_chain: &IDXGISwapChain1,
    width: u32,
    height: u32,
) -> Result<(
    ID3D11Texture2D,
    Option<ID3D11RenderTargetView>,
    ID3D11Texture2D,
    Option<ID3D11DepthStencilView>,
    D3D11_VIEWPORT,
)> {
    let (render_target, render_target_view) =
        create_render_target_and_its_view(swap_chain, &devices.device)?;
    let (depth_stencil_texture, depth_stencil_view) =
        create_depth_stencil_texture_and_view(&devices.device, width, height)?;
    let viewport = set_viewport(&devices.device_context, width as f32, height as f32);
    Ok((
        render_target,
        render_target_view,
        depth_stencil_texture,
        depth_stencil_view,
        viewport,
    ))
}

#[inline]
pub(crate) fn create_render_target_and_its_view(
    swap_chain: &IDXGISwapChain1,
    device: &ID3D11Device,
) -> Result<(ID3D11Texture2D, Option<ID3D11RenderTargetView>)> {
    let render_target: ID3D11Texture2D = unsafe { swap_chain.GetBuffer(0) }?;
    let mut render_target_view = None;
    unsafe { device.CreateRenderTargetView(&render_target, None, Some(&mut render_target_view))? };
    Ok((render_target, render_target_view))
}

#[inline]
fn set_viewport(device_context: &ID3D11DeviceContext, width: f32, height: f32) -> D3D11_VIEWPORT {
    let viewport = [D3D11_VIEWPORT {
        TopLeftX: 0.0,
        TopLeftY: 0.0,
        Width: width,
        Height: height,
        MinDepth: 0.0,
        MaxDepth: 1.0,
    }];
    unsafe { device_context.RSSetViewports(Some(&viewport)) };
    viewport[0]
}

#[inline]
pub(crate) fn create_depth_stencil_texture_and_view(
    device: &ID3D11Device,
    width: u32,
    height: u32,
) -> Result<(ID3D11Texture2D, Option<ID3D11DepthStencilView>)> {
    let texture = unsafe {
        let mut output = None;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_D32_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_DEPTH_STENCIL.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        device.CreateTexture2D(&desc, None, Some(&mut output))?;
        output.unwrap()
    };
    let mut view = None;
    unsafe { device.CreateDepthStencilView(&texture, None, Some(&mut view))? };
    Ok((texture, view))
}

/// Sets the unscissored rasterizer state, and returns it with its scissored twin, which filtered
/// frames clip their passes with.
#[inline]
fn set_rasterizer_state(
    device: &ID3D11Device,
    device_context: &ID3D11DeviceContext,
) -> Result<(ID3D11RasterizerState, ID3D11RasterizerState)> {
    let desc = D3D11_RASTERIZER_DESC {
        FillMode: D3D11_FILL_SOLID,
        CullMode: D3D11_CULL_NONE,
        FrontCounterClockwise: false.into(),
        DepthBias: 0,
        DepthBiasClamp: 0.0,
        SlopeScaledDepthBias: 0.0,
        DepthClipEnable: true.into(),
        ScissorEnable: false.into(),
        MultisampleEnable: true.into(),
        AntialiasedLineEnable: false.into(),
    };
    let create = |desc: &D3D11_RASTERIZER_DESC| -> Result<ID3D11RasterizerState> {
        let mut state = None;
        unsafe { device.CreateRasterizerState(desc, Some(&mut state))? };
        state.context("the device returned no rasterizer state")
    };
    let rasterizer_state = create(&desc)?;
    let scissored = create(&D3D11_RASTERIZER_DESC {
        ScissorEnable: true.into(),
        ..desc
    })?;
    unsafe { device_context.RSSetState(&rasterizer_state) };
    Ok((rasterizer_state, scissored))
}

// https://learn.microsoft.com/en-us/windows/win32/api/d3d11/ns-d3d11-d3d11_blend_desc
#[inline]
fn create_blend_state(device: &ID3D11Device) -> Result<ID3D11BlendState> {
    let mut desc = D3D11_BLEND_DESC::default();
    desc.RenderTarget[0].BlendEnable = true.into();
    desc.RenderTarget[0].BlendOp = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].BlendOpAlpha = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].SrcBlend = D3D11_BLEND_SRC_ALPHA;
    desc.RenderTarget[0].SrcBlendAlpha = D3D11_BLEND_ONE;
    desc.RenderTarget[0].DestBlend = D3D11_BLEND_INV_SRC_ALPHA;
    desc.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_INV_SRC_ALPHA;
    desc.RenderTarget[0].RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8;
    unsafe {
        let mut state = None;
        device.CreateBlendState(&desc, Some(&mut state))?;
        Ok(state.unwrap())
    }
}

#[inline]
fn create_opaque_blend_state(device: &ID3D11Device) -> Result<ID3D11BlendState> {
    let mut desc = D3D11_BLEND_DESC::default();
    desc.RenderTarget[0].BlendEnable = false.into();
    desc.RenderTarget[0].BlendOp = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].BlendOpAlpha = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].SrcBlend = D3D11_BLEND_ONE;
    desc.RenderTarget[0].SrcBlendAlpha = D3D11_BLEND_ONE;
    desc.RenderTarget[0].DestBlend = D3D11_BLEND_ZERO;
    desc.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_ZERO;
    desc.RenderTarget[0].RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8;
    unsafe {
        let mut state = None;
        device.CreateBlendState(&desc, Some(&mut state))?;
        Ok(state.unwrap())
    }
}

/// Layers arrive already multiplied by their own alpha, so their colour must not be scaled again.
#[inline]
fn create_blend_state_premultiplied(device: &ID3D11Device) -> Result<ID3D11BlendState> {
    let mut desc = D3D11_BLEND_DESC::default();
    desc.RenderTarget[0].BlendEnable = true.into();
    desc.RenderTarget[0].BlendOp = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].BlendOpAlpha = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].SrcBlend = D3D11_BLEND_ONE;
    desc.RenderTarget[0].SrcBlendAlpha = D3D11_BLEND_ONE;
    desc.RenderTarget[0].DestBlend = D3D11_BLEND_INV_SRC_ALPHA;
    desc.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_INV_SRC_ALPHA;
    desc.RenderTarget[0].RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8;
    unsafe {
        let mut state = None;
        device.CreateBlendState(&desc, Some(&mut state))?;
        Ok(state.unwrap())
    }
}

/// The first half of a backdrop's mix: the source contributes nothing of its own and the
/// destination keeps `1 - src.a` of itself, colour and alpha together, so the blurred copy
/// drawn after it lands in a hole rather than on top of what it replaces.
#[inline]
fn create_blend_state_punch(device: &ID3D11Device) -> Result<ID3D11BlendState> {
    let mut desc = D3D11_BLEND_DESC::default();
    desc.RenderTarget[0].BlendEnable = true.into();
    desc.RenderTarget[0].BlendOp = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].BlendOpAlpha = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].SrcBlend = D3D11_BLEND_ZERO;
    desc.RenderTarget[0].SrcBlendAlpha = D3D11_BLEND_ZERO;
    desc.RenderTarget[0].DestBlend = D3D11_BLEND_INV_SRC_ALPHA;
    desc.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_INV_SRC_ALPHA;
    desc.RenderTarget[0].RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8;
    unsafe {
        let mut state = None;
        device.CreateBlendState(&desc, Some(&mut state))?;
        Ok(state.unwrap())
    }
}

/// The second half: the blurred copy is added into the hole the punch left.
#[inline]
fn create_blend_state_additive(device: &ID3D11Device) -> Result<ID3D11BlendState> {
    let mut desc = D3D11_BLEND_DESC::default();
    desc.RenderTarget[0].BlendEnable = true.into();
    desc.RenderTarget[0].BlendOp = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].BlendOpAlpha = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].SrcBlend = D3D11_BLEND_ONE;
    desc.RenderTarget[0].SrcBlendAlpha = D3D11_BLEND_ONE;
    desc.RenderTarget[0].DestBlend = D3D11_BLEND_ONE;
    desc.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_ONE;
    desc.RenderTarget[0].RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8;
    unsafe {
        let mut state = None;
        device.CreateBlendState(&desc, Some(&mut state))?;
        Ok(state.unwrap())
    }
}

#[inline]
fn create_render_texture(device: &ID3D11Device, width: u32, height: u32) -> Result<RenderTexture> {
    let texture = unsafe {
        let mut output = None;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width.max(1),
            Height: height.max(1),
            MipLevels: 1,
            ArraySize: 1,
            Format: RENDER_TARGET_FORMAT,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        device.CreateTexture2D(&desc, None, Some(&mut output))?;
        output.unwrap()
    };
    let mut view = None;
    let mut source = None;
    unsafe {
        device.CreateRenderTargetView(&texture, None, Some(&mut view))?;
        device.CreateShaderResourceView(&texture, None, Some(&mut source))?;
    }

    Ok(RenderTexture {
        _texture: texture,
        view,
        source,
    })
}

/// A buffer shaders read as a `ByteAddressBuffer`, written from the CPU every frame.
fn create_raw_buffer(device: &ID3D11Device, size: usize) -> Result<ID3D11Buffer> {
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: size as u32,
        Usage: D3D11_USAGE_DYNAMIC,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
        MiscFlags: D3D11_RESOURCE_MISC_BUFFER_ALLOW_RAW_VIEWS.0 as u32,
        StructureByteStride: 0,
    };
    let mut buffer = None;
    unsafe { device.CreateBuffer(&desc, None, Some(&mut buffer)) }?;
    buffer.context("the device returned no buffer")
}

fn create_raw_buffer_view(
    device: &ID3D11Device,
    buffer: &ID3D11Buffer,
    size: usize,
) -> Result<Option<ID3D11ShaderResourceView>> {
    let desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
        Format: DXGI_FORMAT_R32_TYPELESS,
        ViewDimension: D3D11_SRV_DIMENSION_BUFFEREX,
        Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
            BufferEx: D3D11_BUFFEREX_SRV {
                FirstElement: 0,
                NumElements: (size / 4) as u32,
                Flags: D3D11_BUFFEREX_SRV_FLAG_RAW.0 as u32,
            },
        },
    };
    let mut view = None;
    unsafe { device.CreateShaderResourceView(buffer, Some(&desc), Some(&mut view)) }?;
    Ok(view)
}

/// The size in texels of a target `shrink` times smaller than the frame. Blur levels are made at
/// exactly this size, so every pass draws over the whole texture and no row or column is left
/// unwritten at the frame's edge.
fn level_size(viewport: &D3D11_VIEWPORT, shrink: u32) -> (u32, u32) {
    (
        viewport.Width as u32 / shrink,
        viewport.Height as u32 / shrink,
    )
}

#[inline]
fn create_depth_stencil_state(
    device: &ID3D11Device,
    write_mask: D3D11_DEPTH_WRITE_MASK,
) -> Result<ID3D11DepthStencilState> {
    let stencil_op = D3D11_DEPTH_STENCILOP_DESC {
        StencilFailOp: D3D11_STENCIL_OP_KEEP,
        StencilDepthFailOp: D3D11_STENCIL_OP_KEEP,
        StencilPassOp: D3D11_STENCIL_OP_KEEP,
        StencilFunc: D3D11_COMPARISON_ALWAYS,
    };
    let desc = D3D11_DEPTH_STENCIL_DESC {
        DepthEnable: true.into(),
        DepthWriteMask: write_mask,
        DepthFunc: D3D11_COMPARISON_GREATER,
        StencilEnable: false.into(),
        StencilReadMask: D3D11_DEFAULT_STENCIL_READ_MASK as u8,
        StencilWriteMask: D3D11_DEFAULT_STENCIL_WRITE_MASK as u8,
        FrontFace: stencil_op,
        BackFace: stencil_op,
    };
    unsafe {
        let mut state = None;
        device.CreateDepthStencilState(&desc, Some(&mut state))?;
        Ok(state.unwrap())
    }
}

#[inline]
fn create_blend_state_for_subpixel_rendering(device: &ID3D11Device) -> Result<ID3D11BlendState> {
    let mut desc = D3D11_BLEND_DESC::default();
    desc.RenderTarget[0].BlendEnable = true.into();
    desc.RenderTarget[0].BlendOp = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].BlendOpAlpha = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].SrcBlend = D3D11_BLEND_SRC1_COLOR;
    desc.RenderTarget[0].DestBlend = D3D11_BLEND_INV_SRC1_COLOR;
    // It does not make sense to draw transparent subpixel-rendered text, since it cannot be meaningfully alpha-blended onto anything else.
    desc.RenderTarget[0].SrcBlendAlpha = D3D11_BLEND_ONE;
    desc.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_ZERO;
    desc.RenderTarget[0].RenderTargetWriteMask =
        D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8 & !D3D11_COLOR_WRITE_ENABLE_ALPHA.0 as u8;

    unsafe {
        let mut state = None;
        device.CreateBlendState(&desc, Some(&mut state))?;
        Ok(state.unwrap())
    }
}

#[inline]
fn create_vertex_shader(device: &ID3D11Device, bytes: &[u8]) -> Result<ID3D11VertexShader> {
    unsafe {
        let mut shader = None;
        device.CreateVertexShader(bytes, None, Some(&mut shader))?;
        Ok(shader.unwrap())
    }
}

#[inline]
fn create_fragment_shader(device: &ID3D11Device, bytes: &[u8]) -> Result<ID3D11PixelShader> {
    unsafe {
        let mut shader = None;
        device.CreatePixelShader(bytes, None, Some(&mut shader))?;
        Ok(shader.unwrap())
    }
}

#[inline]
fn create_constant_buffer<T>(device: &ID3D11Device) -> Result<Option<ID3D11Buffer>> {
    const { assert!(std::mem::size_of::<T>() != 0 && std::mem::size_of::<T>().is_multiple_of(16)) };
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: std::mem::size_of::<T>() as u32,
        Usage: D3D11_USAGE_DYNAMIC,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
        MiscFlags: 0,
        StructureByteStride: 0,
    };
    let mut buffer = None;
    unsafe { device.CreateBuffer(&desc, None, Some(&mut buffer)) }?;
    Ok(buffer)
}

#[inline]
fn create_buffer(
    device: &ID3D11Device,
    element_size: usize,
    buffer_size: usize,
) -> Result<ID3D11Buffer> {
    let byte_width = element_size
        .checked_mul(buffer_size)
        .and_then(|size| u32::try_from(size).ok())
        .context("structured buffer size overflows u32")?;
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: byte_width,
        Usage: D3D11_USAGE_DYNAMIC,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
        MiscFlags: D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32,
        StructureByteStride: u32::try_from(element_size)
            .context("structured buffer stride overflows u32")?,
    };
    let mut buffer = None;
    unsafe { device.CreateBuffer(&desc, None, Some(&mut buffer)) }?;
    Ok(buffer.unwrap())
}

#[inline]
fn create_buffer_view(
    device: &ID3D11Device,
    buffer: &ID3D11Buffer,
) -> Result<Option<ID3D11ShaderResourceView>> {
    let mut view = None;
    unsafe { device.CreateShaderResourceView(buffer, None, Some(&mut view)) }?;
    Ok(view)
}

#[inline]
fn update_buffer<T>(
    device_context: &ID3D11DeviceContext,
    buffer: &ID3D11Buffer,
    data: &[T],
) -> Result<()> {
    unsafe {
        let mut dest = std::mem::zeroed();
        device_context.Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut dest))?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), dest.pData as _, data.len());
        device_context.Unmap(buffer, 0);
    }
    Ok(())
}

#[inline]
pub(crate) fn update_batch_start(
    device_context: &ID3D11DeviceContext,
    buffer: &ID3D11Buffer,
    first_instance: u32,
) -> Result<()> {
    update_buffer(
        device_context,
        buffer,
        &[BatchParams {
            start_index: first_instance,
            _padding: [0; 3],
        }],
    )
}

#[inline]
fn set_pipeline_state(
    device_context: &ID3D11DeviceContext,
    buffer_view: &[Option<ID3D11ShaderResourceView>],
    topology: D3D_PRIMITIVE_TOPOLOGY,
    vertex_shader: &ID3D11VertexShader,
    fragment_shader: &ID3D11PixelShader,
    blend_state: &ID3D11BlendState,
    depth_stencil_state: &ID3D11DepthStencilState,
) {
    unsafe {
        device_context.VSSetShaderResources(1, Some(buffer_view));
        device_context.PSSetShaderResources(1, Some(buffer_view));
        device_context.IASetPrimitiveTopology(topology);
        device_context.VSSetShader(vertex_shader, None);
        device_context.PSSetShader(fragment_shader, None);
        device_context.OMSetBlendState(blend_state, None, 0xFFFFFFFF);
        device_context.OMSetDepthStencilState(depth_stencil_state, 0);
    }
}

#[cfg(debug_assertions)]
fn report_live_objects(device: &ID3D11Device) -> Result<()> {
    let debug_device: ID3D11Debug = device.cast()?;
    unsafe {
        debug_device.ReportLiveDeviceObjects(D3D11_RLDO_DETAIL)?;
    }
    Ok(())
}

pub(crate) const BUFFER_COUNT: usize = 3;

pub(crate) mod shader_resources {
    use anyhow::Result;

    #[derive(Copy, Clone, Debug, Eq, PartialEq)]
    pub(crate) enum ShaderModule {
        Backdrop,
        /// Fragment only, drawn with `Backdrop`'s vertex stage.
        BackdropPunch,
        Gaussian,
        KawaseDown,
        /// Fragment only, drawn with `KawaseDown`'s vertex stage.
        KawaseUp,
        Blit,
        Mask,
        Quad,
        OpaqueQuad,
        Shadow,
        Underline,
        PathTile,
        MonochromeSprite,
        SubpixelSprite,
        /// Fragment only, drawn with `SubpixelSprite`'s vertex stage.
        SubpixelSpriteLayered,
        PolychromeSprite,
    }

    #[derive(Copy, Clone, Debug, Eq, PartialEq)]
    pub(crate) enum ShaderStage {
        Vertex,
        Fragment,
    }

    macro_rules! compiled_shader {
        ($name:literal) => {
            include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".cso"))
        };
    }

    pub(crate) fn shader_bytes(module: ShaderModule, stage: ShaderStage) -> Result<&'static [u8]> {
        // A fragment-only module is drawn with another's vertex stage.
        let module = match (module, stage) {
            (ShaderModule::BackdropPunch, ShaderStage::Vertex) => ShaderModule::Backdrop,
            (ShaderModule::KawaseUp, ShaderStage::Vertex) => ShaderModule::KawaseDown,
            (ShaderModule::SubpixelSpriteLayered, ShaderStage::Vertex) => {
                ShaderModule::SubpixelSprite
            }
            (module, _) => module,
        };
        let bytes: &'static [u8] = match (module, stage) {
            (ShaderModule::Backdrop, ShaderStage::Vertex) => compiled_shader!("backdrop_vs"),
            (ShaderModule::Backdrop, ShaderStage::Fragment) => compiled_shader!("backdrop_ps"),
            (ShaderModule::BackdropPunch, ShaderStage::Fragment) => {
                compiled_shader!("backdrop_punch_ps")
            }
            (ShaderModule::Gaussian, ShaderStage::Vertex) => compiled_shader!("gaussian_vs"),
            (ShaderModule::Gaussian, ShaderStage::Fragment) => compiled_shader!("gaussian_ps"),
            (ShaderModule::KawaseDown, ShaderStage::Vertex) => compiled_shader!("kawase_down_vs"),
            (ShaderModule::KawaseDown, ShaderStage::Fragment) => {
                compiled_shader!("kawase_down_ps")
            }
            (ShaderModule::KawaseUp, ShaderStage::Fragment) => compiled_shader!("kawase_up_ps"),
            (ShaderModule::Blit, ShaderStage::Vertex) => compiled_shader!("blit_vs"),
            (ShaderModule::Blit, ShaderStage::Fragment) => compiled_shader!("blit_ps"),
            (ShaderModule::Mask, ShaderStage::Vertex) => compiled_shader!("mask_vs"),
            (ShaderModule::Mask, ShaderStage::Fragment) => compiled_shader!("mask_ps"),
            (ShaderModule::SubpixelSpriteLayered, ShaderStage::Fragment) => {
                compiled_shader!("subpixel_sprite_layered_ps")
            }
            (
                ShaderModule::BackdropPunch
                | ShaderModule::KawaseUp
                | ShaderModule::SubpixelSpriteLayered,
                ShaderStage::Vertex,
            ) => unreachable!("fragment-only modules borrow a vertex stage above"),
            (ShaderModule::Quad, ShaderStage::Vertex) => compiled_shader!("quad_vs"),
            (ShaderModule::Quad, ShaderStage::Fragment) => compiled_shader!("quad_ps"),
            (ShaderModule::OpaqueQuad, ShaderStage::Vertex) => compiled_shader!("opaque_quad_vs"),
            (ShaderModule::OpaqueQuad, ShaderStage::Fragment) => compiled_shader!("opaque_quad_ps"),
            (ShaderModule::Shadow, ShaderStage::Vertex) => compiled_shader!("shadow_vs"),
            (ShaderModule::Shadow, ShaderStage::Fragment) => compiled_shader!("shadow_ps"),
            (ShaderModule::Underline, ShaderStage::Vertex) => compiled_shader!("underline_vs"),
            (ShaderModule::Underline, ShaderStage::Fragment) => compiled_shader!("underline_ps"),
            (ShaderModule::PathTile, ShaderStage::Vertex) => compiled_shader!("path_tile_vs"),
            (ShaderModule::PathTile, ShaderStage::Fragment) => compiled_shader!("path_tile_ps"),
            (ShaderModule::MonochromeSprite, ShaderStage::Vertex) => {
                compiled_shader!("monochrome_sprite_vs")
            }
            (ShaderModule::MonochromeSprite, ShaderStage::Fragment) => {
                compiled_shader!("monochrome_sprite_ps")
            }
            (ShaderModule::SubpixelSprite, ShaderStage::Vertex) => {
                compiled_shader!("subpixel_sprite_vs")
            }
            (ShaderModule::SubpixelSprite, ShaderStage::Fragment) => {
                compiled_shader!("subpixel_sprite_ps")
            }
            (ShaderModule::PolychromeSprite, ShaderStage::Vertex) => {
                compiled_shader!("polychrome_sprite_vs")
            }
            (ShaderModule::PolychromeSprite, ShaderStage::Fragment) => {
                compiled_shader!("polychrome_sprite_ps")
            }
        };
        // The build script emits empty placeholders when it cannot run fxc.exe.
        anyhow::ensure!(
            !bytes.is_empty(),
            "gpui_d3d11 was built without compiled shaders; see build.rs"
        );
        Ok(bytes)
    }
}

/// A renderer for the backdrop tests, drawing straight into its window's swap chain.
#[cfg(all(test, feature = "test-support"))]
fn test_renderer(hwnd: HWND, devices: &DirectXDevices) -> Result<D3D11Renderer> {
    let font_params = FontRenderingParams {
        gamma_ratios: [0.0; 4],
        grayscale_enhanced_contrast: 0.0,
        subpixel_enhanced_contrast: 0.0,
        is_bgr: false,
    };
    D3D11Renderer::new(hwnd, devices, true, font_params, Default::default())
}

#[cfg(all(test, feature = "test-support"))]
#[path = "../../gpui/src/backdrop_test_fixture.rs"]
mod backdrop_fixture;

#[cfg(all(test, feature = "test-support"))]
#[::core::prelude::v1::test]
fn nested_backdrops_sample_ancestor_layers() -> anyhow::Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("backdrop regression"),
            WS_POPUP,
            0,
            0,
            64,
            64,
            None,
            None,
            None,
            None,
        )?
    };
    let result = (|| {
        let devices = DirectXDevices::new()?;
        let mut renderer = test_renderer(hwnd, &devices)?;
        renderer.try_resize(size(DevicePixels(64), DevicePixels(64)))?;
        for blur in [3., 12.] {
            for depth in [0, 1, 2] {
                for inside in [false, true] {
                    let scene = backdrop_fixture::scene(depth, blur, inside);
                    let image =
                        renderer.render_to_image(&scene, WindowBackgroundAppearance::Opaque)?;
                    backdrop_fixture::check(&image);
                }
            }
        }
        Ok(())
    })();
    unsafe {
        DestroyWindow(hwnd)?;
    }
    result
}

/// Stacked backdrops, as a progressive blur draws them, each blend the blurred frame in once,
/// and a separate glass button under their edge leaves them as they were.
#[cfg(all(test, feature = "test-support"))]
#[::core::prelude::v1::test]
fn stacked_backdrops_blend_once() -> anyhow::Result<()> {
    use gpui::{Backdrop, BorderStyle, ContentMask, Corners, Edges, Quad, Scene, point};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;
    let px = |x: f32, y: f32, w: f32, h: f32| {
        Bounds::new(
            point(ScaledPixels(x), ScaledPixels(y)),
            size(ScaledPixels(w), ScaledPixels(h)),
        )
    };
    let full = px(0., 0., 64., 128.);
    let quad = |scene: &mut Scene, bounds: Bounds<ScaledPixels>, color: gpui::Hsla| {
        scene.insert_primitive(Quad {
            order: 0,
            border_style: BorderStyle::Solid,
            bounds,
            content_mask: ContentMask { bounds: full },
            background: color.into(),
            border_color: color,
            corner_radii: Corners::default(),
            border_widths: Edges::default(),
            corner_smoothing: 0.,
            pad: 0,
        })
    };
    let backdrop = |scene: &mut Scene, bounds: Bounds<ScaledPixels>, blur: f32, opacity: f32| {
        scene.insert_primitive(Backdrop {
            order: 0,
            corner_smoothing: 0.,
            blur,
            opacity,
            bounds,
            content_mask: ContentMask { bounds: full },
            corner_radii: Corners::default(),
        })
    };
    let build = |button: bool| {
        let mut scene = Scene::default();
        quad(&mut scene, px(0., 0., 32., 128.), gpui::red());
        quad(&mut scene, px(32., 0., 32., 128.), gpui::blue());
        if button {
            backdrop(&mut scene, px(40., 40., 16., 16.), 8., 1.);
            quad(
                &mut scene,
                px(40., 40., 16., 16.),
                gpui::white().opacity(0.3),
            );
        }
        for (blur, reach) in [(18., 40.), (10., 48.), (5., 56.), (2., 60.)] {
            let strips = 16;
            for strip in 0..strips {
                let top = reach * strip as f32 / strips as f32;
                let bottom = reach * (strip + 1) as f32 / strips as f32;
                let opacity = 1. - strip as f32 / strips as f32 * 0.5;
                backdrop(&mut scene, px(0., top, 64., bottom - top), blur, opacity);
            }
        }
        scene.finish();
        scene
    };
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("stacked backdrops"),
            WS_POPUP,
            0,
            0,
            64,
            128,
            None,
            None,
            None,
            None,
        )?
    };
    let result = (|| {
        let devices = DirectXDevices::new()?;
        let mut renderer = test_renderer(hwnd, &devices)?;
        renderer.try_resize(size(DevicePixels(64), DevicePixels(128)))?;
        let bare = renderer.render_to_image(&build(false), WindowBackgroundAppearance::Opaque)?;
        let pressed = renderer.render_to_image(&build(true), WindowBackgroundAppearance::Opaque)?;
        let pixel = bare.get_pixel(30, 4).0;
        // Red and blue blurred together: neither at full, as they are when the copy adds up.
        assert!(
            pixel[0] < 200 && pixel[2] < 200 && pixel[0] > 60 && pixel[2] > 60,
            "stacked backdrops did not blend once: {pixel:?}"
        );
        for y in [4, 20] {
            let (a, b) = (bare.get_pixel(30, y).0, pressed.get_pixel(30, y).0);
            assert!(
                a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 8),
                "a backdrop elsewhere changed the band at y={y}: {a:?} vs {b:?}"
            );
        }
        Ok(())
    })();
    unsafe {
        DestroyWindow(hwnd)?;
    }
    result
}

/// A frame with a small backdrop (a card's glass button) and a later one over the whole window
/// with a dim over it (a modal's scrim) leaves nothing undimmed, wherever the content sits in a
/// filtered layer.
#[cfg(all(test, feature = "test-support"))]
#[::core::prelude::v1::test]
fn a_later_backdrop_covers_an_earlier_one() -> anyhow::Result<()> {
    use gpui::{Backdrop, BorderStyle, ContentMask, Corners, Edges, Filter, Quad, Scene, point};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;
    let px = |x: f32, y: f32, w: f32, h: f32| {
        Bounds::new(
            point(ScaledPixels(x), ScaledPixels(y)),
            size(ScaledPixels(w), ScaledPixels(h)),
        )
    };
    let full = px(0., 0., 128., 128.);
    let quad = |scene: &mut Scene, bounds: Bounds<ScaledPixels>, color: gpui::Hsla| {
        scene.insert_primitive(Quad {
            order: 0,
            border_style: BorderStyle::Solid,
            bounds,
            content_mask: ContentMask { bounds: full },
            background: color.into(),
            border_color: color,
            corner_radii: Corners::default(),
            border_widths: Edges::default(),
            corner_smoothing: 0.,
            pad: 0,
        })
    };
    let backdrop = |scene: &mut Scene, bounds: Bounds<ScaledPixels>, blur: f32| {
        scene.insert_primitive(Backdrop {
            order: 0,
            corner_smoothing: 0.,
            blur,
            opacity: 1.,
            bounds,
            content_mask: ContentMask { bounds: full },
            corner_radii: Corners::default(),
        })
    };
    // (content in a fading layer, scrim in a layer)
    let build = |faded: bool, lingering: bool| {
        let mut scene = Scene::default();
        if faded {
            let fade = Filter {
                fade_top: 8.,
                ..Filter::default()
            };
            scene.push_filter(full, full.center(), full, fade);
        }
        for y in 0..16 {
            for x in 0..16 {
                let color = if (x + y) % 2 == 0 {
                    gpui::red()
                } else {
                    gpui::white()
                };
                quad(&mut scene, px(x as f32 * 8., y as f32 * 8., 8., 8.), color);
            }
        }
        backdrop(&mut scene, px(80., 40., 24., 24.), 6.);
        quad(
            &mut scene,
            px(80., 40., 24., 24.),
            gpui::white().opacity(0.3),
        );
        if faded {
            scene.pop_filter();
        }
        if lingering {
            let filter = Filter {
                scale: 0.98,
                ..Filter::default()
            };
            scene.push_filter(full, full.center(), full, filter);
        }
        backdrop(&mut scene, full, 16.);
        quad(&mut scene, full, gpui::black().opacity(0.5));
        if lingering {
            scene.pop_filter();
        }
        scene.finish();
        scene
    };
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("covered backdrop"),
            WS_POPUP,
            0,
            0,
            128,
            128,
            None,
            None,
            None,
            None,
        )?
    };
    let result = (|| {
        let devices = DirectXDevices::new()?;
        let mut renderer = test_renderer(hwnd, &devices)?;
        renderer.try_resize(size(DevicePixels(128), DevicePixels(128)))?;
        for (faded, lingering) in [(false, false), (true, false), (false, true), (true, true)] {
            let image = renderer
                .render_to_image(&build(faded, lingering), WindowBackgroundAppearance::Opaque)?;
            // Inside the lingering scrim's edge (it is scaled down by 2%).
            for y in 4..124 {
                for x in 4..124 {
                    let pixel = image.get_pixel(x, y).0;
                    assert_eq!(
                        pixel[3], 255,
                        "faded {faded}, lingering {lingering}: ({x}, {y}) is see-through"
                    );
                    assert!(
                        pixel[..3].iter().all(|channel| *channel < 160),
                        "faded {faded}, lingering {lingering}: ({x}, {y}) is not under the dim: {pixel:?}"
                    );
                }
            }
        }
        Ok(())
    })();
    unsafe {
        DestroyWindow(hwnd)?;
    }
    result
}

/// A page like Maple's home: a fading vertical scroller holding a sideways rail of rounded
/// covers, maybe lit as frosted cards with a glass button, under a modal's scrim (a backdrop
/// blur with a dim). Everything ends up under the dim, and nothing see-through.
#[cfg(all(test, feature = "test-support"))]
#[gpui::test]
fn a_scrim_covers_a_rail_of_frosted_cards(cx: &mut gpui::TestAppContext) {
    use gpui::{
        InteractiveElement as _, IntoElement, ParentElement as _, Render,
        StatefulInteractiveElement as _, Styled as _, anchored, deferred, div, point,
        prelude::FluentBuilder as _, px, rgb,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;

    const W: f32 = 320.;
    const H: f32 = 200.;
    struct Home {
        glass: bool,
        veil: bool,
    }
    impl Render for Home {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            let card = |index: usize, glass: bool| {
                let cover = div()
                    .flex_none()
                    .relative()
                    .w(px(48.))
                    .h(px(48.))
                    .rounded(px(6.))
                    .overflow_hidden()
                    .children((0..4).map(move |row| {
                        div().flex().children((0..4).map(move |column| {
                            let on = (row + column + index) % 2 == 0;
                            div().w(px(12.)).h(px(12.)).bg(if on {
                                rgb(0xff0000)
                            } else {
                                rgb(0xffffff)
                            })
                        }))
                    }))
                    .when(glass, |card| {
                        card.child(
                            div()
                                .absolute()
                                .right(px(4.))
                                .bottom(px(4.))
                                .size(px(16.))
                                .rounded_full()
                                .backdrop_blur(px(8.))
                                .bg(gpui::rgba(0xffffff4c)),
                        )
                    });
                div()
                    .flex_none()
                    .p(px(2.5))
                    .rounded(px(7.))
                    .when(glass, |frost| {
                        frost.backdrop_blur(px(8.)).bg(gpui::rgba(0xffffff1a))
                    })
                    .child(cover)
            };
            let rail = div()
                .id("rail")
                .w_full()
                .h(px(56.))
                .overflow_x_scroll()
                .restrict_scroll_to_axis()
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .children((0..10).map(|index| card(index, self.glass && index >= 4))),
                );
            let page = div()
                .id("page")
                .w(px(W))
                .h(px(H))
                .overflow_y_scroll()
                .fade_edges(px(16.), px(0.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(div().h(px(24.)))
                        .child(rail)
                        .children((0..12).map(|index| {
                            div().h(px(40.)).bg(if index % 2 == 0 {
                                rgb(0xffffff)
                            } else {
                                rgb(0xff0000)
                            })
                        })),
                );
            let root = div().size_full().bg(rgb(0xffffff)).child(page);
            if !self.veil {
                return root;
            }
            root.child(deferred(
                anchored().position(point(px(0.), px(0.))).child(
                    div()
                        .w(px(W))
                        .h(px(H))
                        .backdrop_blur(px(16.))
                        .bg(gpui::rgba(0x00000080)),
                ),
            ))
        }
    }

    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("scrim over rail"),
            WS_POPUP,
            0,
            0,
            64,
            64,
            None,
            None,
            None,
            None,
        )
    }
    .expect("a window to draw into");
    let devices = DirectXDevices::new().expect("a Direct3D device");
    let mut renderer = test_renderer(hwnd, &devices).expect("a renderer");

    for glass in [false, true] {
        let window = cx.add_window(|_, _| Home { glass, veil: false });
        let draw = |cx: &mut gpui::TestAppContext| {
            window
                .update(cx, |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
        };
        draw(cx);
        draw(cx);
        window
            .update(cx, |home, _, cx| {
                home.veil = true;
                cx.notify();
            })
            .unwrap();
        draw(cx);
        // The first frame under the scrim, and one replayed from it.
        for step in 0..2 {
            window
                .update(cx, |_, window, _| {
                    let scale = window.scale_factor();
                    let side = |logical: f32| DevicePixels((logical * scale) as i32);
                    renderer.try_resize(size(side(W), side(H))).expect("resize");
                    let image = renderer
                        .render_to_image(window.painted_scene(), WindowBackgroundAppearance::Opaque)
                        .expect("render");
                    for (x, y, pixel) in image.enumerate_pixels() {
                        assert_eq!(
                            pixel.0[3], 255,
                            "glass {glass}, step {step}: ({x}, {y}) is see-through"
                        );
                        assert!(
                            pixel.0[..3].iter().all(|channel| *channel < 160),
                            "glass {glass}, step {step}: ({x}, {y}) is not under the dim: {:?}",
                            pixel.0
                        );
                    }
                })
                .unwrap();
            draw(cx);
        }
    }
    unsafe { DestroyWindow(hwnd) }.ok();
}

/// Backdrops of any radius and opacity, rounded and off the pixel grid, leave an opaque frame
/// opaque: the hole each punches is filled by its blurred copy.
#[cfg(all(test, feature = "test-support"))]
#[::core::prelude::v1::test]
fn backdrops_keep_an_opaque_frame_opaque() -> anyhow::Result<()> {
    use gpui::{Backdrop, BorderStyle, ContentMask, Corners, Edges, Quad, Scene, point};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;
    let px = |x: f32, y: f32, w: f32, h: f32| {
        Bounds::new(
            point(ScaledPixels(x), ScaledPixels(y)),
            size(ScaledPixels(w), ScaledPixels(h)),
        )
    };
    let full = px(0., 0., 128., 128.);
    let quad = |scene: &mut Scene, bounds: Bounds<ScaledPixels>, color: gpui::Hsla| {
        scene.insert_primitive(Quad {
            order: 0,
            border_style: BorderStyle::Solid,
            bounds,
            content_mask: ContentMask { bounds: full },
            background: color.into(),
            border_color: color,
            corner_radii: Corners::default(),
            border_widths: Edges::default(),
            corner_smoothing: 0.,
            pad: 0,
        })
    };
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("opaque backdrops"),
            WS_POPUP,
            0,
            0,
            128,
            128,
            None,
            None,
            None,
            None,
        )?
    };
    let result = (|| {
        let devices = DirectXDevices::new()?;
        let mut renderer = test_renderer(hwnd, &devices)?;
        renderer.try_resize(size(DevicePixels(128), DevicePixels(128)))?;
        for blur in [0., 3., 8.] {
            for opacity in [1., 0.4, 0.05] {
                for scrim in [false, true] {
                    let mut scene = Scene::default();
                    for y in 0..16 {
                        for x in 0..16 {
                            let color = if (x + y) % 2 == 0 {
                                gpui::red()
                            } else {
                                gpui::white()
                            };
                            quad(&mut scene, px(x as f32 * 8., y as f32 * 8., 8., 8.), color);
                        }
                    }
                    scene.insert_primitive(Backdrop {
                        order: 0,
                        corner_smoothing: 0.6,
                        blur,
                        opacity,
                        bounds: px(20.4, 18.6, 70.3, 75.2),
                        content_mask: ContentMask { bounds: full },
                        corner_radii: Corners::all(ScaledPixels(14.)),
                    });
                    if scrim {
                        scene.insert_primitive(Backdrop {
                            order: 0,
                            corner_smoothing: 0.,
                            blur: 6.,
                            opacity: 1.,
                            bounds: full,
                            content_mask: ContentMask { bounds: full },
                            corner_radii: Corners::default(),
                        });
                        quad(&mut scene, full, gpui::black().opacity(0.5));
                    }
                    scene.finish();
                    let image =
                        renderer.render_to_image(&scene, WindowBackgroundAppearance::Opaque)?;
                    for (x, y, pixel) in image.enumerate_pixels() {
                        assert_eq!(
                            pixel.0[3], 255,
                            "blur {blur}, opacity {opacity}, scrim {scrim}: ({x}, {y}) is see-through: {:?}",
                            pixel.0
                        );
                    }
                }
            }
        }
        Ok(())
    })();
    unsafe {
        DestroyWindow(hwnd)?;
    }
    result
}

/// A modal's panel with its drop shadows over a scrim, at the size of a real window, leaves no
/// pixel see-through.
#[cfg(all(test, feature = "test-support"))]
#[::core::prelude::v1::test]
fn a_modal_shadow_keeps_the_frame_opaque() -> anyhow::Result<()> {
    use gpui::{Backdrop, BorderStyle, ContentMask, Corners, Edges, Quad, Scene, Shadow, point};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;
    let (width, height) = (1701u32, 1003u32);
    let px = |x: f32, y: f32, w: f32, h: f32| {
        Bounds::new(
            point(ScaledPixels(x), ScaledPixels(y)),
            size(ScaledPixels(w), ScaledPixels(h)),
        )
    };
    let full = px(0., 0., width as f32, height as f32);
    let quad = |scene: &mut Scene, bounds: Bounds<ScaledPixels>, color: gpui::Hsla, radius: f32| {
        scene.insert_primitive(Quad {
            order: 0,
            border_style: BorderStyle::Solid,
            bounds,
            content_mask: ContentMask { bounds: full },
            background: color.into(),
            border_color: color,
            corner_radii: Corners::all(ScaledPixels(radius)),
            border_widths: Edges::default(),
            corner_smoothing: 0.6,
            pad: 0,
        })
    };
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("modal shadow"),
            WS_POPUP,
            0,
            0,
            width as i32,
            height as i32,
            None,
            None,
            None,
            None,
        )?
    };
    let result = (|| {
        let devices = DirectXDevices::new()?;
        let mut renderer = test_renderer(hwnd, &devices)?;
        renderer.try_resize(size(
            DevicePixels(width as i32),
            DevicePixels(height as i32),
        ))?;
        for scrim in [false, true] {
            let mut scene = Scene::default();
            quad(&mut scene, full, gpui::hsla(0., 0., 0.05, 1.), 0.);
            if scrim {
                scene.insert_primitive(Backdrop {
                    order: 0,
                    corner_smoothing: 0.,
                    blur: 6.,
                    opacity: 1.,
                    bounds: full,
                    content_mask: ContentMask { bounds: full },
                    corner_radii: Corners::default(),
                });
                quad(&mut scene, full, gpui::black().opacity(0.6), 0.);
            }
            let panel = px(376., 162., 957., 678.);
            for (dy, blur, spread) in [(10., 15., -3.), (4., 6., -4.)] {
                let shape = Bounds::new(
                    point(panel.origin.x, panel.origin.y + ScaledPixels(dy)),
                    panel.size,
                )
                .dilate(ScaledPixels(spread));
                scene.insert_primitive(Shadow {
                    order: 0,
                    blur_radius: ScaledPixels(blur),
                    bounds: shape,
                    corner_radii: Corners::all(ScaledPixels(16. + spread)),
                    content_mask: ContentMask { bounds: full },
                    color: gpui::black().opacity(0.1),
                    element_bounds: panel,
                    element_corner_radii: Corners::all(ScaledPixels(16.)),
                    inset: 0,
                    element_corner_smoothing: 0.6,
                });
            }
            quad(&mut scene, panel, gpui::hsla(0., 0., 0.1, 1.), 16.);
            scene.finish();
            let image = renderer.render_to_image(&scene, WindowBackgroundAppearance::Opaque)?;
            let holes: Vec<_> = image
                .enumerate_pixels()
                .filter(|(_, _, pixel)| pixel.0[3] != 255)
                .map(|(x, y, pixel)| (x, y, pixel.0))
                .take(20)
                .collect();
            assert!(
                holes.is_empty(),
                "scrim {scrim}: see-through pixels {holes:?}"
            );
        }
        Ok(())
    })();
    unsafe {
        DestroyWindow(hwnd)?;
    }
    result
}
