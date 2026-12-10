//! Filtered layers and backdrops: the offscreen targets a filtered layer or a backdrop's blur is
//! drawn through, and the passes that blur them and composite them back.
//!
//! The main scene's pass is broken around each of these, so every pass into a target of the
//! frame's size carries the frame's depth attachment, which a filtered frame never writes.

use std::time::Duration;

use gpui::{
    BlurPasses, Bounds, GAUSSIAN_REACH, KAWASE_LEVELS, Kawase, LayerEffect, ScaledPixels, point,
    size,
};
use web_time::Instant;
use wgpu::util::DeviceExt as _;

use crate::fast::bind_groups::BindGroupCache;
use crate::wgpu_renderer::{WgpuBindGroupLayouts, WgpuPipelines};

/// How long an offscreen target is kept after the last frame that drew through it.
const IDLE_RELEASE: Duration = Duration::from_secs(2);

/// How deeply filtered layers can nest before the innermost ones stop being filtered.
pub(crate) const LAYER_DEPTH: usize = 4;

#[repr(C, align(8))]
#[derive(Clone, Copy, Default)]
struct MaskParams {
    source_bounds: [f32; 4],
    fade_bounds: [f32; 4],
    transform_origin: [f32; 2],
    translation: [f32; 2],
    scale: f32,
    fade_top: f32,
    fade_bottom: f32,
    fade_left: f32,
    fade_right: f32,
    pad: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct BlurParams {
    direction: [f32; 2],
    radius: f32,
    pad: u32,
}

/// An offscreen render target that is created the first time a frame needs it and released
/// once it has gone `IDLE_RELEASE` without use.
struct Scratch {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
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

    fn label(self) -> String {
        match self {
            Self::Backdrop => "backdrop_source".into(),
            Self::Frame => "backdrop_frame".into(),
            Self::Layer(depth) => format!("filter_layer_{depth}"),
            Self::Level(level) => format!("blur_{level}"),
            Self::Scratch => "blur_scratch".into(),
        }
    }
}

/// Offscreen targets used to blur and mask what has already been drawn. Each one is allocated
/// the first time a frame draws through it, so a frame with one shallow blur pays for the
/// targets it touches rather than for every depth and level.
#[derive(Default)]
pub(crate) struct FilterTargets {
    frame: Option<Scratch>,
    backdrop: Option<Scratch>,
    layers: [Option<Scratch>; LAYER_DEPTH],
    levels: [Option<Scratch>; KAWASE_LEVELS + 1],
    scratch: Option<Scratch>,
    /// The frame size the targets were made at.
    size: (u32, u32),
}

impl FilterTargets {
    fn slot(&mut self, target: FilterTarget) -> &mut Option<Scratch> {
        match target {
            FilterTarget::Backdrop => &mut self.backdrop,
            FilterTarget::Frame => &mut self.frame,
            FilterTarget::Layer(depth) => &mut self.layers[depth],
            FilterTarget::Level(level) => &mut self.levels[level],
            FilterTarget::Scratch => &mut self.scratch,
        }
    }

    fn slots(&mut self) -> impl Iterator<Item = &mut Option<Scratch>> {
        std::iter::once(&mut self.frame)
            .chain(std::iter::once(&mut self.backdrop))
            .chain(self.layers.iter_mut())
            .chain(self.levels.iter_mut())
            .chain(std::iter::once(&mut self.scratch))
    }

    /// Destroys every target, which the next frame that needs one recreates.
    pub(crate) fn invalidate(&mut self) {
        for slot in self.slots() {
            if let Some(scratch) = slot.take() {
                scratch.texture.destroy();
            }
        }
    }

    /// Drops every target that no frame has drawn through within `IDLE_RELEASE` of `now`.
    /// Called after the frame is submitted, so a target the frame used is never idle.
    pub(crate) fn release_idle_at(&mut self, now: Instant) {
        for slot in self.slots() {
            if slot
                .as_ref()
                .is_some_and(|scratch| now.duration_since(scratch.used) >= IDLE_RELEASE)
            {
                *slot = None;
            }
        }
    }
}

/// Which pipeline draws a closed layer back into what it was opened over.
#[derive(Clone, Copy)]
pub(crate) enum Composite {
    Plain,
    /// The layer fades towards its edges.
    Masked,
    /// The layer has been blurred across only, and the composite blurs it down.
    Blurred,
}

impl Composite {
    fn of(layer: LayerEffect) -> Self {
        match layer.filter.fades() {
            true => Self::Masked,
            false => Self::Plain,
        }
    }
}

fn mask_params(layer: LayerEffect, destination_span: Bounds<ScaledPixels>) -> MaskParams {
    let source_bounds = if layer.filter.transforms() {
        layer.source_bounds
    } else {
        destination_span
    };
    MaskParams {
        source_bounds: [
            source_bounds.origin.x.0,
            source_bounds.origin.y.0,
            source_bounds.size.width.0,
            source_bounds.size.height.0,
        ],
        // WGPU has historically based fade_edges on the blur-expanded layer bounds.
        fade_bounds: [
            layer.source_bounds.origin.x.0,
            layer.source_bounds.origin.y.0,
            layer.source_bounds.size.width.0,
            layer.source_bounds.size.height.0,
        ],
        transform_origin: [layer.transform_origin.x.0, layer.transform_origin.y.0],
        translation: [layer.filter.translate.x.0, layer.filter.translate.y.0],
        scale: layer.filter.scale,
        fade_top: layer.filter.fade_top,
        fade_bottom: layer.filter.fade_bottom,
        fade_left: layer.filter.fade_left,
        fade_right: layer.filter.fade_right,
        pad: 0.0,
    }
}

/// What a closed layer composites through: the target it lands on, the view it is read from,
/// the parameters of the composite and its pipeline.
pub(crate) struct ClosedLayer {
    pub(crate) onto: wgpu::TextureView,
    blurred: wgpu::TextureView,
    params: wgpu::BindGroup,
    composite: Composite,
}

/// The GPU objects one frame's filters are drawn with.
pub(crate) struct Filters<'a> {
    pub(crate) device: &'a wgpu::Device,
    pub(crate) pipelines: &'a WgpuPipelines,
    pub(crate) layouts: &'a WgpuBindGroupLayouts,
    pub(crate) sampler: &'a wgpu::Sampler,
    pub(crate) bind_groups: &'a BindGroupCache,
    /// The main scene's globals, whose viewport is the frame's.
    pub(crate) globals: &'a wgpu::BindGroup,
    /// The frame's depth attachment, which every pass into a frame-sized target carries.
    pub(crate) depth: &'a wgpu::TextureView,
    pub(crate) targets: &'a mut FilterTargets,
    pub(crate) format: wgpu::TextureFormat,
    pub(crate) frame_size: (u32, u32),
    pub(crate) now: Instant,
}

impl Filters<'_> {
    /// Begins a pass into a frame-sized target, the frame's depth cleared and never written.
    pub(crate) fn pass<'e>(
        &self,
        encoder: &'e mut wgpu::CommandEncoder,
        label: &str,
        view: &wgpu::TextureView,
        load: wgpu::LoadOp<wgpu::Color>,
    ) -> wgpu::RenderPass<'e> {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: self.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        })
    }

    /// The view of the frame mirrored offscreen, for a frame with backdrops to sample.
    pub(crate) fn frame_view(&mut self) -> wgpu::TextureView {
        self.view(FilterTarget::Frame)
    }

    /// The view of the target a layer opened at `depth` is drawn into.
    pub(crate) fn layer_view(&mut self, depth: usize) -> wgpu::TextureView {
        self.view(FilterTarget::Layer(depth.min(LAYER_DEPTH - 1)))
    }

    /// The view of one filter target, created at the frame's size (shrunk for a blur level) if
    /// no frame has drawn through it since it was last released.
    fn view(&mut self, target: FilterTarget) -> wgpu::TextureView {
        if self.targets.size != self.frame_size {
            self.targets.invalidate();
            self.targets.size = self.frame_size;
        }
        let size = (
            (self.frame_size.0.max(1) / target.shrink()).max(1),
            (self.frame_size.1.max(1) / target.shrink()).max(1),
        );
        let (device, format, now) = (self.device, self.format, self.now);
        let scratch = self.targets.slot(target).get_or_insert_with(|| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(&target.label()),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            Scratch {
                texture,
                view,
                used: now,
            }
        });
        scratch.used = now;
        scratch.view.clone()
    }

    fn texture(&self, label: &str, view: &wgpu::TextureView) -> wgpu::BindGroup {
        self.bind_groups.texture(
            self.device,
            &self.layouts.texture,
            self.sampler,
            label,
            view,
        )
    }

    /// One record of parameters, bound where a filter shader reads `load_blur(0)` or
    /// `load_mask(0)`.
    fn params<T: Copy>(&self, label: &str, value: &T) -> wgpu::BindGroup {
        // SAFETY: the parameter records are `#[repr(C)]` plain data without padding.
        let bytes = unsafe {
            std::slice::from_raw_parts(value as *const T as *const u8, size_of::<T>())
        };
        let buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytes,
                usage: wgpu::BufferUsages::STORAGE,
            });
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.layouts.instances,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        })
    }

    /// A bounds rectangle as a scissor for a target shrunk by the given factor.
    fn scissor(&self, bounds: Bounds<ScaledPixels>, shrink: u32) -> [u32; 4] {
        let shrink = shrink as f32;
        let width = (self.frame_size.0 as f32 / shrink).floor();
        let height = (self.frame_size.1 as f32 / shrink).floor();
        let left = (bounds.origin.x.0 / shrink).floor().clamp(0., width);
        let top = (bounds.origin.y.0 / shrink).floor().clamp(0., height);
        let right = ((bounds.origin.x.0 + bounds.size.width.0) / shrink)
            .ceil()
            .clamp(left, width);
        let bottom = ((bounds.origin.y.0 + bounds.size.height.0) / shrink)
            .ceil()
            .clamp(top, height);

        [
            left as u32,
            top as u32,
            (right - left) as u32,
            (bottom - top) as u32,
        ]
    }

    /// Draws a filtered layer back into its parent, clipped to the layer's bounds.
    fn composite_layer(
        &self,
        source: &wgpu::TextureView,
        bounds: Bounds<ScaledPixels>,
        composite: Composite,
        params: &wgpu::BindGroup,
        pass: &mut wgpu::RenderPass<'_>,
    ) {
        let width = self.frame_size.0 as f32;
        let height = self.frame_size.1 as f32;
        let left = bounds.origin.x.0.max(0.).min(width);
        let top = bounds.origin.y.0.max(0.).min(height);
        let right = (bounds.origin.x.0 + bounds.size.width.0).max(0.).min(width);
        let bottom = (bounds.origin.y.0 + bounds.size.height.0)
            .max(0.)
            .min(height);
        if right <= left || bottom <= top {
            return;
        }

        let texture = self.texture("layer_bind_group", source);
        pass.set_pipeline(match composite {
            Composite::Plain => &self.pipelines.composite,
            Composite::Masked => &self.pipelines.masked,
            Composite::Blurred => &self.pipelines.blurred,
        });
        pass.set_bind_group(0, self.globals, &[]);
        pass.set_bind_group(1, params, &[]);
        pass.set_bind_group(2, &texture, &[]);
        pass.set_bind_group(3, &self.layouts.fast_rounded_clip.unmasked, &[0]);
        pass.set_scissor_rect(
            left as u32,
            top as u32,
            (right - left) as u32,
            (bottom - top) as u32,
        );
        pass.draw(0..4, 0..1);
        pass.set_scissor_rect(0, 0, self.frame_size.0, self.frame_size.1);
    }

    /// Composites a layer closed by [`Self::close_layer`] into the pass over its parent.
    pub(crate) fn composite(
        &self,
        closed: &ClosedLayer,
        bounds: Bounds<ScaledPixels>,
        pass: &mut wgpu::RenderPass<'_>,
    ) {
        self.composite_layer(
            &closed.blurred,
            bounds,
            closed.composite,
            &closed.params,
            pass,
        );
    }

    /// Flattens open layers in source coordinates so nested backdrops can sample their ancestors.
    /// The original targets stay unchanged for their eventual filtered composites.
    fn backdrop_source(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &wgpu::TextureView,
        depth: usize,
        clip: Option<Bounds<ScaledPixels>>,
    ) -> wgpu::TextureView {
        if depth == 0 {
            return frame.clone();
        }
        let target = self.view(FilterTarget::Backdrop);
        let bounds = [0., 0., self.frame_size.0 as f32, self.frame_size.1 as f32];
        let params = self.params(
            "backdrop_source_params",
            &MaskParams {
                source_bounds: bounds,
                fade_bounds: bounds,
                scale: 1.,
                ..Default::default()
            },
        );
        let mut sources = vec![frame.clone()];
        sources.extend((0..depth).map(|level| self.layer_view(level)));
        let clip = clip.unwrap_or_else(|| {
            Bounds::new(
                point(ScaledPixels(0.), ScaledPixels(0.)),
                size(ScaledPixels(bounds[2]), ScaledPixels(bounds[3])),
            )
        });
        let mut pass = self.pass(
            encoder,
            "backdrop_source",
            &target,
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
        );
        for source in sources {
            self.composite_layer(&source, clip, Composite::Plain, &params, &mut pass);
        }
        drop(pass);
        target
    }

    /// Blurs a source and returns the target holding the result. A narrow blur comes back at
    /// full size, a wide one at the level [`Kawase::settled`] names, and whatever samples it
    /// stretches it back up. A `spare` source is a layer nothing reads again, so a gaussian
    /// writes its result back into it rather than into a full-size target of its own.
    fn blur_source(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::TextureView,
        spare: bool,
        sigma: f32,
        clip: Option<Bounds<ScaledPixels>>,
    ) -> wgpu::TextureView {
        match BlurPasses::for_sigma(sigma) {
            BlurPasses::Gaussian(sigma) => self.gaussian_blur(encoder, source, spare, sigma, clip),
            BlurPasses::Kawase(kawase) => self.kawase_blur(encoder, source, kawase, clip),
        }
    }

    /// Blurs a source across into the scratch target and down into level zero, or back into a
    /// `spare` source, both at full size. The pass across covers the clip grown by the kernel,
    /// since the pass down reads that far above and below it.
    fn gaussian_blur(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::TextureView,
        spare: bool,
        sigma: f32,
        clip: Option<Bounds<ScaledPixels>>,
    ) -> wgpu::TextureView {
        let scratch = self.gaussian_across(encoder, source, sigma, clip);
        let down = self.params(
            "gaussian_down_params",
            &BlurParams {
                direction: [0., 1.],
                radius: sigma,
                pad: 0,
            },
        );
        let settled = match spare {
            true => source.clone(),
            false => self.view(FilterTarget::Level(0)),
        };
        let within = clip.map(|clip| self.scissor(clip.dilate(ScaledPixels(1.)), 1));
        self.fullscreen_pass(
            encoder,
            "gaussian_down",
            &self.pipelines.gaussian,
            &scratch,
            &settled,
            &down,
            within,
        );
        settled
    }

    /// Blurs a source across into the scratch target and returns it. The pass covers the clip
    /// grown by the kernel, since the pass down reads that far above and below it.
    fn gaussian_across(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::TextureView,
        sigma: f32,
        clip: Option<Bounds<ScaledPixels>>,
    ) -> wgpu::TextureView {
        let across = self.params(
            "gaussian_across_params",
            &BlurParams {
                direction: [1., 0.],
                radius: sigma,
                pad: 0,
            },
        );
        let scratch = self.view(FilterTarget::Scratch);
        let reach = (sigma * GAUSSIAN_REACH).ceil() + 1.;
        let within = clip.map(|clip| self.scissor(clip.dilate(ScaledPixels(reach)), 1));
        self.fullscreen_pass(
            encoder,
            "gaussian_across",
            &self.pipelines.gaussian,
            source,
            &scratch,
            &across,
            within,
        );
        scratch
    }

    /// Blurs a source with a dual Kawase blur and returns the level it settled at.
    fn kawase_blur(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::TextureView,
        kawase: Kawase,
        clip: Option<Bounds<ScaledPixels>>,
    ) -> wgpu::TextureView {
        let params = self.params(
            "kawase_params",
            &BlurParams {
                direction: [0., 0.],
                radius: kawase.offset,
                pad: 0,
            },
        );
        let levels: Vec<wgpu::TextureView> = (1..=kawase.levels)
            .map(|level| self.view(FilterTarget::Level(level)))
            .collect();

        // Every pass covers the clip grown by what all the passes together read. The targets are
        // never cleared, so a pass reads stale texels past the edge of what the one before it
        // wrote, but they only creep inwards by what the later passes read, which this margin
        // already holds. A texel more keeps the final bilinear sample on the clip's edge clean.
        let reach = kawase.reach();
        let within = |level: usize| {
            let shrink = 1u32 << level;
            clip.map(|clip| self.scissor(clip.dilate(ScaledPixels(reach + shrink as f32)), shrink))
        };

        let mut from = source;
        for (level, to) in (1..).zip(&levels) {
            self.fullscreen_pass(
                encoder,
                "kawase_down",
                &self.pipelines.kawase_down,
                from,
                to,
                &params,
                within(level),
            );
            from = to;
        }
        let settled = &levels[kawase.settled - 1];
        self.fullscreen_pass(
            encoder,
            "kawase_up",
            &self.pipelines.kawase_up,
            from,
            settled,
            &params,
            within(kawase.settled),
        );
        settled.clone()
    }

    /// Draws one full-screen pass from `source` into `target`, within `within` when it is given.
    /// The target is loaded rather than cleared, since the pass writes every texel it covers.
    #[allow(clippy::too_many_arguments)]
    fn fullscreen_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        label: &str,
        pipeline: &wgpu::RenderPipeline,
        source: &wgpu::TextureView,
        target: &wgpu::TextureView,
        params: &wgpu::BindGroup,
        within: Option<[u32; 4]>,
    ) {
        let texture = self.texture("filter_source_bind_group", source);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            ..Default::default()
        });

        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, self.globals, &[]);
        pass.set_bind_group(1, params, &[]);
        pass.set_bind_group(2, &texture, &[]);
        pass.set_bind_group(3, &self.layouts.fast_rounded_clip.unmasked, &[0]);
        if let Some([left, top, width, height]) = within {
            pass.set_scissor_rect(left, top, width, height);
        }
        pass.draw(0..4, 0..1);
    }

    /// Blurs what lies under a batch of backdrops, the frame and every layer open over it,
    /// and returns the view the backdrops sample.
    pub(crate) fn backdrop_blur(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        main_view: &wgpu::TextureView,
        depth: usize,
        backdrops: &[gpui::Backdrop],
    ) -> wgpu::TextureView {
        let sigma = backdrops
            .iter()
            .fold(0., |widest: f32, backdrop| widest.max(backdrop.blur));
        // A backdrop samples the blur only within its own bounds, so the passes are scissored
        // to the union of the batch's, grown by the kernel inside `blur_source`. Blurring the
        // whole frame for a strip of it made every frame with a backdrop on it cost the full
        // screen.
        let clip = backdrops
            .iter()
            .map(|backdrop| backdrop.bounds)
            .reduce(|union, bounds| union.union(&bounds));
        let source = self.backdrop_source(
            encoder,
            main_view,
            depth,
            clip.map(|clip| clip.dilate(BlurPasses::for_sigma(sigma).source_margin())),
        );
        self.blur_source(encoder, &source, false, sigma, clip)
    }

    /// Draws backdrops sampling `blurred`, from `instances`, the batch's range of them.
    pub(crate) fn draw_backdrops(
        &self,
        instances: &wgpu::BindGroup,
        range: std::ops::Range<u32>,
        blurred: &wgpu::TextureView,
        pass: &mut wgpu::RenderPass<'_>,
    ) {
        if range.is_empty() {
            return;
        }
        let texture = self.texture("backdrop_blurred_bind_group", blurred);
        pass.set_bind_group(0, self.globals, &[]);
        pass.set_bind_group(1, instances, &[]);
        pass.set_bind_group(2, &texture, &[]);
        // The hole first, the blurred copy into it second: together they are
        // `dst = mix(dst, blurred, k)`, which leaves a see-through window as clear as it was.
        pass.set_pipeline(&self.pipelines.backdrop_punch);
        pass.draw(0..4, range.clone());
        pass.set_pipeline(&self.pipelines.backdrops);
        pass.draw(0..4, range);
    }

    /// Blurs a filtered layer that has just closed, when its filter asks for a blur, and
    /// returns what it composites through. `depth` is the layer's own nesting depth.
    pub(crate) fn close_layer(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        layer: LayerEffect,
        clip: Bounds<ScaledPixels>,
        depth: usize,
        main_view: &wgpu::TextureView,
    ) -> ClosedLayer {
        let source = self.layer_view(depth);
        let onto = match depth.checked_sub(1) {
            Some(parent) => self.layer_view(parent),
            None => main_view.clone(),
        };
        let mut mask = mask_params(layer, clip);
        // A narrow blur leaves its pass down to the composite, which saves a pass of its own.
        let folded = match BlurPasses::for_sigma(layer.filter.blur) {
            BlurPasses::Gaussian(sigma) if layer.filter.blurs() => Some(sigma),
            _ => None,
        };
        let (blurred, composite) = match (folded, layer.filter.blurs()) {
            (Some(sigma), _) => {
                mask.pad = sigma;
                let across =
                    self.gaussian_across(encoder, &source, sigma, Some(layer.blur_bounds(clip)));
                (across, Composite::Blurred)
            }
            (None, true) => (
                self.blur_source(
                    encoder,
                    &source,
                    true,
                    layer.filter.blur,
                    Some(layer.blur_bounds(clip)),
                ),
                Composite::of(layer),
            ),
            (None, false) => (source, Composite::of(layer)),
        };
        let params = self.params("layer_composite_params", &mask);
        ClosedLayer {
            onto,
            blurred,
            params,
            composite,
        }
    }

    /// Copies the mirrored frame into the surface's texture.
    pub(crate) fn blit(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        from: &wgpu::TextureView,
        to: &wgpu::TextureView,
    ) {
        let params = self.params("frame_blit_params", &BlurParams::default());
        self.fullscreen_pass(
            encoder,
            "frame_blit",
            &self.pipelines.blit,
            from,
            to,
            &params,
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::MaskParams;

    #[test]
    fn mask_params_match_the_shader_layout() {
        assert_eq!(std::mem::size_of::<MaskParams>(), 18 * 4);
        assert_eq!(std::mem::align_of::<MaskParams>(), 8);
        assert_eq!(std::mem::offset_of!(MaskParams, source_bounds), 0);
        assert_eq!(std::mem::offset_of!(MaskParams, fade_bounds), 16);
        assert_eq!(std::mem::offset_of!(MaskParams, transform_origin), 32);
        assert_eq!(std::mem::offset_of!(MaskParams, translation), 40);
        assert_eq!(std::mem::offset_of!(MaskParams, scale), 48);
        assert_eq!(std::mem::offset_of!(MaskParams, fade_top), 52);
        assert_eq!(std::mem::offset_of!(MaskParams, fade_bottom), 56);
        assert_eq!(std::mem::offset_of!(MaskParams, fade_left), 60);
        assert_eq!(std::mem::offset_of!(MaskParams, fade_right), 64);
        assert_eq!(std::mem::offset_of!(MaskParams, pad), 68);
    }
}
