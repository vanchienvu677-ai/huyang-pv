//! L5 原生 `wgpu` 3D 硬件渲染管线（离屏 Color+Depth24PlusStencil8、Stencil 实心剖切封口、Hatch 剖面线、曲面轮廓线）
//!
//! 架构优势（全面对标 SolidCraft `0.51.0` `viewport-gpu`）：
//! 1. 独立离屏 `Rgba8Unorm` + `Depth24PlusStencil8` 渲染目标，完整支持 8-bit 硬件模板缓冲，绝不与 egui 主通道冲突；
//! 2. 剖切开启实心封口时执行四趟 Stencil 交叉计数管线（`Count -> Fill -> Cap -> Rest`）：
//!    支持最多 6 个任意法向平面联合剖切，精确覆写切面深度 `@builtin(frag_depth)` 遮挡内腔，按零件错开 45°/135° 斜线阴影；
//! 3. 片元导数曲面轮廓线（Silhouette，1.5px 丝滑边缘）+ 纯投影深度边线偏置 + 视锥 AABB 剔除；
//! 4. 按 `EvaluatedScene::revision` 缓存顶点/索引/边线/实例 GPU 缓冲，每帧仅刷新轻量 Uniform。

use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu;
use egui_wgpu::wgpu::util::DeviceExt;
use glam::{Mat4, Vec3, Vec4};
use pv_geom::{Aabb, InstanceRaw, MeshVertex};
use pv_kernel::EvaluatedScene;
use pv_model::{MfgStage, NodeId, WorkMode};
use pv_viewport::{
    DisplayMode, ViewportState, apply_clash_highlight_level, build_liquid_level_mesh,
    collect_clash_sets, hatch, is_gasket_render_part, part_clash_edge_rgba_level,
    part_clash_level, resolve_part_rgba,
};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

const OFFSCREEN_COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const OFFSCREEN_DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

/// Stencil 交叉计数起始基准（半值 128：背面进入 +1，正面离开 -1，最终 > 128 表示位于闭合实体内部）
const STENCIL_BASE: u32 = 128;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct FrameUniforms {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4], // xyz = eye, w = 1 透视 / 0 正交
    look_dir: [f32; 4],   // xyz = 相机正前方视线单位向量（供正交投影与轮廓边）, w = ortho_span
    clip_planes: [[f32; 4]; 6],
    plane_hatch: [[f32; 4]; 6],
    hatch_tints: [[f32; 4]; 4],
    bg_top: [f32; 4],
    bg_bottom: [f32; 4],
    flags: [f32; 4],       // x = clip_count, y = cap_enable, z = hatch_enable, w = silhouette_enable
    viewport_px: [f32; 4], // x = width_px, y = height_px, z = pixels_per_point, w = unused
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct PartUniforms {
    explode_offset: [f32; 4],
    color: [f32; 4],
    edge_color: [f32; 4],
    meta: [f32; 4], // x = hatch_index (0..6), y = is_solid_closed (0/1)
}

/// 单帧 GPU 渲染统计（供 60fps 万管性能监控与回归测试）
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GpuFrameStats {
    /// 本帧总 DrawCall 数
    pub draw_calls: u32,
    /// 本帧实例化渲染的换热管总数
    pub instanced_tubes: u32,
    /// 当前缓存的场景版本号
    pub cached_revision: u64,
    /// 累计 GPU 缓冲重建次数
    pub buffer_rebuilds: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClipClass {
    Culled,
    Uncut,
    Straddling,
}

struct GpuPartBuffer {
    scene_part_index: usize,
    node_id: NodeId,
    clash_level: u8,
    hatch_index: u8,
    visible: bool,
    clip_class: ClipClass,
    is_shell: bool,
    assembly_stage: u8,
    local_aabb: Aabb,
    base_rgba: [f32; 4],
    mfg_stage: MfgStage,
    explode_offset_mm: Vec3,
    bundle_pull_offset_mm: Vec3,
    vbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    index_count: u32,
    edge_vbuf: Option<wgpu::Buffer>,
    edge_vertex_count: u32,
    part_ubuf: wgpu::Buffer,
    part_bg: wgpu::BindGroup,
    last_uniform: Option<[u8; size_of::<PartUniforms>()]>,
    is_transparent: bool,
}

struct GpuInstancedBatch {
    scene_batch_index: usize,
    node_id: NodeId,
    clash_level: u8,
    hatch_index: u8,
    is_fastener: bool,
    assembly_stage: u8,
    local_aabb: Aabb,
    visible: bool,
    clip_class: ClipClass,
    mfg_stage: MfgStage,
    explode_offset_mm: Vec3,
    bundle_pull_offset_mm: Vec3,
    vbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    index_count: u32,
    lod_vbuf: Option<wgpu::Buffer>,
    lod_ibuf: Option<wgpu::Buffer>,
    lod_index_count: u32,
    unit_radius_mm: f32,
    use_lod: bool,
    inst_buf: wgpu::Buffer,
    instance_count: u32,
    part_ubuf: wgpu::Buffer,
    part_bg: wgpu::BindGroup,
    last_uniform: Option<[u8; size_of::<PartUniforms>()]>,
}

struct GpuLiquidBuffer {
    revision: u64,
    level_q: u32,
    vbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    index_count: u32,
    edge_vbuf: Option<wgpu::Buffer>,
    edge_vertex_count: u32,
    part_bg: wgpu::BindGroup,
}

struct OffscreenTarget {
    size: [u32; 2],
    sample_count: u32,
    msaa_color_view: Option<wgpu::TextureView>,
    resolve_color_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    blit_bg: wgpu::BindGroup,
}

/// 4-Pass Stencil 实心剖切封口渲染管线组（对标 SolidCraft `Cut`）
struct CutPipelines {
    count: wgpu::RenderPipeline,
    fill: wgpu::RenderPipeline,
    cap: wgpu::RenderPipeline,
    rest: wgpu::RenderPipeline,
}

/// 驻留于 `egui_wgpu::CallbackResources` 的工业 CAD GPU 渲染引擎
pub struct GpuCadResources {
    sample_count: u32,
    bg_pipeline: wgpu::RenderPipeline,
    solid_opaque_pipeline: wgpu::RenderPipeline,
    solid_alpha_pipeline: wgpu::RenderPipeline,
    hidden_depth_pipeline: wgpu::RenderPipeline,
    instanced_pipeline: wgpu::RenderPipeline,
    cut_solid: CutPipelines,
    cut_instanced: CutPipelines,
    edge_pipeline: wgpu::RenderPipeline,
    blit_pipeline: wgpu::RenderPipeline,
    blit_bgl: wgpu::BindGroupLayout,
    blit_sampler: wgpu::Sampler,
    frame_ubuf: wgpu::Buffer,
    frame_bg: wgpu::BindGroup,
    part_bgl: wgpu::BindGroupLayout,
    target: Option<OffscreenTarget>,
    last_render_key: Option<u64>,
    cached_revision: u64,
    cached_parts: Vec<GpuPartBuffer>,
    cached_instanced: Vec<GpuInstancedBatch>,
    cached_liquid: Option<GpuLiquidBuffer>,
    last_stats: GpuFrameStats,
}

fn msaa_state(sample_count: u32) -> wgpu::MultisampleState {
    wgpu::MultisampleState {
        count: sample_count.max(1),
        mask: !0,
        alpha_to_coverage_enabled: false,
    }
}

impl GpuCadResources {
    /// 依据适配器纹理能力自动启用 4× MSAA 并初始化离屏 3D CAD 管线（无 4× 时优雅回退 1×）
    #[must_use]
    pub fn new_with_adapter(
        adapter: &wgpu::Adapter,
        device: &wgpu::Device,
        egui_target_format: wgpu::TextureFormat,
    ) -> Self {
        let supports_4x = [OFFSCREEN_COLOR_FORMAT, OFFSCREEN_DEPTH_FORMAT].iter().all(|fmt| {
            adapter
                .get_texture_format_features(*fmt)
                .flags
                .sample_count_supported(4)
        });
        let sample_count = if supports_4x { 4 } else { 1 };
        Self::new_with_samples(device, egui_target_format, sample_count)
    }

    /// 初始化离屏 3D CAD 管线与 egui Blit 管线（单采样回退接口）
    #[must_use]
    pub fn new(device: &wgpu::Device, egui_target_format: wgpu::TextureFormat) -> Self {
        Self::new_with_samples(device, egui_target_format, 1)
    }

    /// 当前离屏管线硬件多重采样倍率（4 或 1）
    #[must_use]
    pub const fn sample_count(&self) -> u32 {
        self.sample_count
    }

    fn new_with_samples(
        device: &wgpu::Device,
        egui_target_format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("pvstudio_cad_shader"),
            source: wgpu::ShaderSource::Wgsl(CAD_WGSL.into()),
        });

        let frame_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let part_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("part_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let blit_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blit_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let blit_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("blit_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let default_frame = FrameUniforms {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            camera_pos: [0.0; 4],
            look_dir: [0.0, 0.0, -1.0, 0.0],
            clip_planes: [[0.0; 4]; 6],
            plane_hatch: [[1.0 / 9.0, 1.0 / 9.0, 0.0, 0.0]; 6],
            hatch_tints: [
                hatch::HATCH_TINTS[0],
                hatch::HATCH_TINTS[1],
                hatch::HATCH_TINTS[2],
                [0.26, 0.34, 0.44, 1.0],
            ],
            bg_top: [1.0, 1.0, 1.0, 1.0],
            bg_bottom: [56.0 / 255.0, 200.0 / 255.0, 205.0 / 255.0, 1.0],
            flags: [0.0, 1.0, 1.0, 1.0],
            viewport_px: [1280.0, 720.0, 1.0, 0.0],
        };

        let frame_ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("frame_ubuf"),
            contents: bytemuck::bytes_of(&default_frame),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let frame_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame_bg"),
            layout: &frame_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: frame_ubuf.as_entire_binding(),
            }],
        });

        let bg_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bg_layout"),
            bind_group_layouts: &[Some(&frame_bgl)],
            immediate_size: 0,
        });
        let cad_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cad_layout"),
            bind_group_layouts: &[Some(&frame_bgl), Some(&part_bgl)],
            immediate_size: 0,
        });
        let blit_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("blit_layout"),
            bind_group_layouts: &[Some(&blit_bgl)],
            immediate_size: 0,
        });

        let bg_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bg_pipeline"),
            layout: Some(&bg_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_bg"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_bg"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OFFSCREEN_COLOR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: OFFSCREEN_DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: msaa_state(sample_count),
            multiview_mask: None,
            cache: None,
        });

        let mesh_vbuf_layout = wgpu::VertexBufferLayout {
            array_stride: size_of::<MeshVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
        };
        let instance_vbuf_layout = wgpu::VertexBufferLayout {
            array_stride: size_of::<InstanceRaw>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![
                2 => Float32x4,
                3 => Float32x4,
                4 => Float32x4,
                5 => Float32x4,
                6 => Float32x4
            ],
        };

        let solid_opaque_pipeline = create_solid_pipeline(
            device,
            &shader,
            &cad_layout,
            mesh_vbuf_layout.clone(),
            SolidPassKind::Opaque,
            sample_count,
        );
        let solid_alpha_pipeline = create_solid_pipeline(
            device,
            &shader,
            &cad_layout,
            mesh_vbuf_layout.clone(),
            SolidPassKind::Alpha,
            sample_count,
        );
        let hidden_depth_pipeline = create_solid_pipeline(
            device,
            &shader,
            &cad_layout,
            mesh_vbuf_layout.clone(),
            SolidPassKind::HiddenDepthOnly,
            sample_count,
        );

        let instanced_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("instanced_pipeline"),
            layout: Some(&cad_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_instanced"),
                compilation_options: Default::default(),
                buffers: &[Some(mesh_vbuf_layout.clone()), Some(instance_vbuf_layout.clone())],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_solid"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OFFSCREEN_COLOR_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: OFFSCREEN_DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: msaa_state(sample_count),
            multiview_mask: None,
            cache: None,
        });

        let cut_solid = create_cut_pipelines(
            device,
            &shader,
            &cad_layout,
            std::slice::from_ref(&mesh_vbuf_layout),
            "vs_solid",
            "solid",
            sample_count,
        );
        let cut_instanced = create_cut_pipelines(
            device,
            &shader,
            &cad_layout,
            &[mesh_vbuf_layout, instance_vbuf_layout],
            "vs_instanced",
            "instanced",
            sample_count,
        );

        let edge_vbuf_layout = wgpu::VertexBufferLayout {
            array_stride: (size_of::<[f32; 3]>() * 2) as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
        };
        let edge_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("edge_pipeline"),
            layout: Some(&cad_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_edge"),
                compilation_options: Default::default(),
                buffers: &[Some(edge_vbuf_layout)],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_edge"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OFFSCREEN_COLOR_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: OFFSCREEN_DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: msaa_state(sample_count),
            multiview_mask: None,
            cache: None,
        });

        let blit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("blit_pipeline"),
            layout: Some(&blit_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_blit"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_blit"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: egui_target_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        Self {
            sample_count,
            bg_pipeline,
            solid_opaque_pipeline,
            solid_alpha_pipeline,
            hidden_depth_pipeline,
            instanced_pipeline,
            cut_solid,
            cut_instanced,
            edge_pipeline,
            blit_pipeline,
            blit_bgl,
            blit_sampler,
            frame_ubuf,
            frame_bg,
            part_bgl,
            target: None,
            last_render_key: None,
            cached_revision: 0,
            cached_parts: Vec::new(),
            cached_instanced: Vec::new(),
            cached_liquid: None,
            last_stats: GpuFrameStats::default(),
        }
    }

    /// 读取最近一帧的 GPU 渲染统计（DrawCall / 实例化管数 / 缓冲重建次数）
    #[must_use]
    pub const fn last_frame_stats(&self) -> GpuFrameStats {
        self.last_stats
    }

    fn ensure_target(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.clamp(2, 4096);
        let h = height.clamp(2, 4096);
        if self
            .target
            .as_ref()
            .is_some_and(|t| t.size == [w, h] && t.sample_count == self.sample_count)
        {
            return;
        }
        let resolve_color_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cad_offscreen_resolve_color"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let resolve_color_view =
            resolve_color_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let msaa_color_view = (self.sample_count > 1).then(|| {
            let ms_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("cad_offscreen_msaa_color"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: self.sample_count,
                dimension: wgpu::TextureDimension::D2,
                format: OFFSCREEN_COLOR_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            ms_tex.create_view(&wgpu::TextureViewDescriptor::default())
        });

        let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cad_offscreen_depth_stencil"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: self.sample_count,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let blit_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blit_bg"),
            layout: &self.blit_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&resolve_color_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.blit_sampler),
                },
            ],
        });

        self.target = Some(OffscreenTarget {
            size: [w, h],
            sample_count: self.sample_count,
            msaa_color_view,
            resolve_color_view,
            depth_view,
            blit_bg,
        });
        self.last_render_key = None;
    }

    /// 仅当 `scene.revision` 变化时重建并上传 GPU 顶点/索引/边线/实例缓冲
    fn sync_scene_buffers(&mut self, device: &wgpu::Device, scene: &EvaluatedScene) {
        if scene.revision != 0 && self.cached_revision == scene.revision {
            return;
        }
        self.last_render_key = None;
        self.cached_parts.clear();
        self.cached_instanced.clear();
        self.cached_liquid = None;
        let clashes = collect_clash_sets(scene);

        let default_uni = PartUniforms {
            explode_offset: [0.0; 4],
            color: [1.0; 4],
            edge_color: [0.10, 0.13, 0.18, 0.85],
            meta: [0.0, 1.0, 0.0, 0.0],
        };

        for (scene_part_index, part) in scene.parts.iter().enumerate() {
            if part.mesh.vertices.is_empty() || part.mesh.indices.is_empty() {
                continue;
            }
            let part_ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("part_ubuf"),
                contents: bytemuck::bytes_of(&default_uni),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
            let part_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("part_bg"),
                layout: &self.part_bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: part_ubuf.as_entire_binding(),
                }],
            });
            let vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("part_vbuf"),
                contents: bytemuck::cast_slice(&part.mesh.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("part_ibuf"),
                contents: bytemuck::cast_slice(&part.mesh.indices),
                usage: wgpu::BufferUsages::INDEX,
            });
            let (edge_vbuf, edge_vertex_count) = if !part.mesh.edge_positions.is_empty() {
                let eb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("part_ebuf"),
                    contents: bytemuck::cast_slice(&part.mesh.edge_positions),
                    usage: wgpu::BufferUsages::VERTEX,
                });
                (Some(eb), part.mesh.edge_positions.len() as u32)
            } else {
                (None, 0)
            };

            let hatch_index =
                hatch::part_hatch_index(&part.name, part.node_id, part.sub_part_key.as_deref());
            let clash_level = part_clash_level(&part.name, &clashes);

            self.cached_parts.push(GpuPartBuffer {
                scene_part_index,
                node_id: part.node_id,
                clash_level,
                hatch_index,
                visible: part.visual.visible,
                clip_class: ClipClass::Uncut,
                is_shell: part.is_shell,
                assembly_stage: pv_viewport::part_assembly_stage(&part.type_label, part.is_shell),
                local_aabb: part.aabb,
                base_rgba: part.visual.to_f32_rgba(),
                mfg_stage: part.mfg_stage,
                explode_offset_mm: part.explode_offset_mm,
                bundle_pull_offset_mm: part.bundle_pull_offset_mm,
                vbuf,
                ibuf,
                index_count: part.mesh.indices.len() as u32,
                edge_vbuf,
                edge_vertex_count,
                part_ubuf,
                part_bg,
                last_uniform: None,
                is_transparent: false,
            });
        }

        for (scene_batch_index, batch) in scene.instanced_batches.iter().enumerate() {
            if batch.instances.is_empty() || batch.unit_mesh.indices.is_empty() {
                continue;
            }
            let part_ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("inst_ubuf"),
                contents: bytemuck::bytes_of(&default_uni),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
            let part_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("inst_bg"),
                layout: &self.part_bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: part_ubuf.as_entire_binding(),
                }],
            });
            let vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("inst_vbuf"),
                contents: bytemuck::cast_slice(&batch.unit_mesh.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("inst_ibuf"),
                contents: bytemuck::cast_slice(&batch.unit_mesh.indices),
                usage: wgpu::BufferUsages::INDEX,
            });
            let (lod_vbuf, lod_ibuf, lod_index_count, unit_radius_mm) = build_instanced_lod_buffers(
                device,
                &batch.unit_mesh.vertices,
                batch.unit_mesh.indices.len(),
                Some(2),
                batch.instances.first(),
            );
            let inst_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("inst_buf"),
                contents: bytemuck::cast_slice(&batch.instances),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let hatch_index = hatch::part_hatch_index("换热管束", batch.node_id, None);
            let clash_level = part_clash_level("换热管束", &clashes);
            self.cached_instanced.push(GpuInstancedBatch {
                scene_batch_index,
                node_id: batch.node_id,
                clash_level,
                hatch_index,
                is_fastener: false,
                assembly_stage: 1,
                local_aabb: batch.aabb,
                visible: batch.visible,
                clip_class: ClipClass::Uncut,
                mfg_stage: batch.mfg_stage,
                explode_offset_mm: batch.explode_offset_mm,
                bundle_pull_offset_mm: batch.bundle_pull_offset_mm,
                vbuf,
                ibuf,
                index_count: batch.unit_mesh.indices.len() as u32,
                lod_vbuf,
                lod_ibuf,
                lod_index_count,
                unit_radius_mm,
                use_lod: false,
                inst_buf,
                instance_count: batch.instances.len() as u32,
                part_ubuf,
                part_bg,
                last_uniform: None,
            });
        }

        for (scene_batch_index, batch) in scene.instanced_fasteners.iter().enumerate() {
            if batch.instances.is_empty() || batch.unit_mesh.indices.is_empty() {
                continue;
            }
            let part_ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("fastener_ubuf"),
                contents: bytemuck::bytes_of(&default_uni),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
            let part_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fastener_bg"),
                layout: &self.part_bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: part_ubuf.as_entire_binding(),
                }],
            });
            let vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("fastener_vbuf"),
                contents: bytemuck::cast_slice(&batch.unit_mesh.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("fastener_ibuf"),
                contents: bytemuck::cast_slice(&batch.unit_mesh.indices),
                usage: wgpu::BufferUsages::INDEX,
            });
            let (lod_vbuf, lod_ibuf, lod_index_count, unit_radius_mm) = build_instanced_lod_buffers(
                device,
                &batch.unit_mesh.vertices,
                batch.unit_mesh.indices.len(),
                None,
                batch.instances.first(),
            );
            let inst_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("fastener_inst_buf"),
                contents: bytemuck::cast_slice(&batch.instances),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let hatch_index = hatch::part_hatch_index(&batch.name, batch.node_id, Some("紧固件"));
            let clash_level = part_clash_level(&batch.name, &clashes);
            self.cached_instanced.push(GpuInstancedBatch {
                scene_batch_index,
                node_id: batch.node_id,
                clash_level,
                hatch_index,
                is_fastener: true,
                assembly_stage: batch.assembly_stage,
                local_aabb: batch.aabb,
                visible: batch.visible,
                clip_class: ClipClass::Uncut,
                mfg_stage: batch.mfg_stage,
                explode_offset_mm: batch.explode_offset_mm,
                bundle_pull_offset_mm: Vec3::ZERO,
                vbuf,
                ibuf,
                index_count: batch.unit_mesh.indices.len() as u32,
                lod_vbuf,
                lod_ibuf,
                lod_index_count,
                unit_radius_mm,
                use_lod: false,
                inst_buf,
                instance_count: batch.instances.len() as u32,
                part_ubuf,
                part_bg,
                last_uniform: None,
            });
        }

        self.cached_revision = scene.revision;
        self.last_stats.cached_revision = scene.revision;
        self.last_stats.buffer_rebuilds += 1;
    }

    #[allow(clippy::too_many_arguments)]
    fn render_offscreen(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        scene: &EvaluatedScene,
        vp_state: &ViewportState,
        work_mode: WorkMode,
        selected: Option<NodeId>,
        px_size: [u32; 2],
        pixels_per_point: f32,
    ) {
        self.ensure_target(device, px_size[0], px_size[1]);
        self.sync_scene_buffers(device, scene);
        let Some(target) = &self.target else {
            return;
        };

        let ppp = pixels_per_point.clamp(1.0, 4.0);
        let clip_eqs = vp_state.active_clip_equations(&scene.total_aabb);
        let render_key = compute_render_key(
            scene,
            target.size,
            ppp,
            vp_state,
            work_mode,
            selected,
            &clip_eqs,
        );
        if self.last_render_key == Some(render_key) {
            self.last_stats.draw_calls = 0;
            self.last_stats.instanced_tubes = 0;
            return;
        }

        let aspect = target.size[0] as f32 / target.size[1].max(1) as f32;
        let view_proj = vp_state.camera.view_proj(aspect);
        let clip_count = clip_eqs.len().min(6);
        let mut clip_planes = [[0.0_f32; 4]; 6];
        let mut plane_hatch = [[1.0_f32 / 9.0, 1.0_f32 / 9.0, 0.0, 0.0]; 6];
        for (k, eq) in clip_eqs.iter().take(6).enumerate() {
            clip_planes[k] = *eq;
            let hv = hatch::section_hatch_screen_vector_for_plane(
                view_proj,
                Vec3::new(eq[0], eq[1], eq[2]),
                k,
                target.size[0] as f32,
                target.size[1] as f32,
                ppp,
            );
            plane_hatch[k] = [hv[0], hv[1], 0.0, 0.0];
        }

        let eye = vp_state.camera.eye();
        let look_dir = (vp_state.camera.target - eye).normalize_or_zero();
        let persp_flag = if vp_state.camera.orthographic { 0.0 } else { 1.0 };

        let draw_hidden_line = vp_state.display_mode == DisplayMode::HiddenLine;
        let draw_wireframe_only = vp_state.display_mode == DisplayMode::Wireframe;
        let sectioned = clip_count > 0;
        let use_section_cap =
            sectioned && vp_state.show_section_cap && !draw_hidden_line && !draw_wireframe_only;
        let sil_flag = if vp_state.show_silhouettes && !draw_hidden_line && !draw_wireframe_only {
            1.0
        } else {
            0.0
        };

        let uniforms = FrameUniforms {
            view_proj: view_proj.to_cols_array_2d(),
            camera_pos: [eye.x, eye.y, eye.z, persp_flag],
            look_dir: [look_dir.x, look_dir.y, look_dir.z, 0.0],
            clip_planes,
            plane_hatch,
            hatch_tints: [
                hatch::HATCH_TINTS[0],
                hatch::HATCH_TINTS[1],
                hatch::HATCH_TINTS[2],
                [0.26, 0.34, 0.44, 1.0],
            ],
            bg_top: [
                f32::from(vp_state.background.top_rgb[0]) / 255.0,
                f32::from(vp_state.background.top_rgb[1]) / 255.0,
                f32::from(vp_state.background.top_rgb[2]) / 255.0,
                if vp_state.background.gradient { 1.0 } else { 0.0 },
            ],
            bg_bottom: [
                f32::from(vp_state.background.bottom_rgb[0]) / 255.0,
                f32::from(vp_state.background.bottom_rgb[1]) / 255.0,
                f32::from(vp_state.background.bottom_rgb[2]) / 255.0,
                1.0,
            ],
            flags: [
                clip_count as f32,
                if use_section_cap { 1.0 } else { 0.0 },
                if vp_state.show_section_hatch { 1.0 } else { 0.0 },
                sil_flag,
            ],
            viewport_px: [target.size[0] as f32, target.size[1] as f32, ppp, 0.0],
        };
        queue.write_buffer(&self.frame_ubuf, 0, bytemuck::bytes_of(&uniforms));

        let cross_z = look_dir.cross(Vec3::Z);
        let cam_right = if cross_z.length_squared() > 1e-6 {
            cross_z.normalize()
        } else {
            let cross_y = look_dir.cross(Vec3::Y);
            if cross_y.length_squared() > 1e-6 {
                cross_y.normalize()
            } else {
                Vec3::X
            }
        };
        let active_planes = &clip_eqs[..clip_count];
        // 同步各构件 Uniform（视锥剔除 + 剖切三分剪枝 + 增量脏写入）
        for part in &mut self.cached_parts {
            if let Some(sp) = scene.parts.get(part.scene_part_index) {
                let offset = part.explode_offset_mm
                    * vp_state.effective_explode_for_stage(part.assembly_stage)
                    + part.bundle_pull_offset_mm * vp_state.effective_bundle_pull();
                let shifted_aabb = offset_aabb(&part.local_aabb, offset);
                let in_view = frustum_intersects_aabb(&view_proj, &shifted_aabb);
                let clip_class = classify_aabb_vs_planes(&shifted_aabb, active_planes);
                part.clip_class = clip_class;
                part.visible = sp.visual.visible
                    && in_view
                    && clip_class != ClipClass::Culled
                    && (vp_state.show_fasteners_gaskets || !is_gasket_render_part(sp));
                part.base_rgba = sp.visual.to_f32_rgba();
                part.mfg_stage = sp.mfg_stage;
                if !part.visible {
                    continue;
                }
                let base_rgba = resolve_part_rgba(
                    part.base_rgba,
                    part.is_shell,
                    part.node_id,
                    selected,
                    work_mode,
                    part.mfg_stage,
                    vp_state.display_mode,
                );
                let rgba =
                    apply_clash_highlight_level(base_rgba, part.clash_level, vp_state.highlight_clashes);
                let edge_color =
                    part_clash_edge_rgba_level(part.clash_level, vp_state.highlight_clashes);
                let is_trans = rgba[3] < 0.96;
                part.is_transparent = is_trans;
                let p_uni = PartUniforms {
                    explode_offset: [offset.x, offset.y, offset.z, 0.0],
                    color: rgba,
                    edge_color,
                    meta: [
                        f32::from(part.hatch_index),
                        if is_trans { 0.0 } else { 1.0 },
                        0.0,
                        0.0,
                    ],
                };
                write_part_uniform_if_dirty(queue, &part.part_ubuf, &mut part.last_uniform, &p_uni);
            }
        }

        let bundle_pull = vp_state.effective_bundle_pull();
        for batch in &mut self.cached_instanced {
            if batch.is_fastener {
                if let Some(sb) = scene.instanced_fasteners.get(batch.scene_batch_index) {
                    batch.visible = sb.visible && vp_state.show_fasteners_gaskets;
                    batch.mfg_stage = sb.mfg_stage;
                }
            } else if let Some(sb) = scene.instanced_batches.get(batch.scene_batch_index) {
                batch.visible = sb.visible;
                batch.mfg_stage = sb.mfg_stage;
            }
            if !batch.visible {
                continue;
            }
            let exp_factor = vp_state.effective_explode_for_stage(batch.assembly_stage);
            let offset = batch.explode_offset_mm * exp_factor
                + if batch.is_fastener {
                    Vec3::ZERO
                } else {
                    batch.bundle_pull_offset_mm * bundle_pull
                };
            let shifted_aabb = offset_aabb(&batch.local_aabb, offset);
            let clip_class = classify_aabb_vs_planes(&shifted_aabb, active_planes);
            batch.clip_class = clip_class;
            if clip_class == ClipClass::Culled || !frustum_intersects_aabb(&view_proj, &shifted_aabb)
            {
                batch.visible = false;
                continue;
            }
            // 按真实世界半径投影出的屏幕像素直径动态切换高精模 / 8边平滑轻量化 LOD
            batch.use_lod = batch.lod_vbuf.is_some()
                && estimate_px_diameter(
                    &view_proj,
                    &shifted_aabb,
                    cam_right,
                    batch.unit_radius_mm,
                    target.size,
                ) < 5.0 * ppp;

            let base_tint = match work_mode {
                WorkMode::Design => {
                    if selected == Some(batch.node_id) {
                        [1.0, 0.86, 0.35, 1.0]
                    } else {
                        [1.0, 1.0, 1.0, 1.0]
                    }
                }
                WorkMode::Workshop => resolve_part_rgba(
                    [1.0, 1.0, 1.0, 1.0],
                    false,
                    batch.node_id,
                    selected,
                    work_mode,
                    batch.mfg_stage,
                    vp_state.display_mode,
                ),
            };
            let tint =
                apply_clash_highlight_level(base_tint, batch.clash_level, vp_state.highlight_clashes);
            let p_uni = PartUniforms {
                explode_offset: [offset.x, offset.y, offset.z, 0.0],
                color: tint,
                edge_color: [0.10, 0.13, 0.18, 0.85],
                meta: [f32::from(batch.hatch_index), 1.0, 0.0, 0.0],
            };
            write_part_uniform_if_dirty(queue, &batch.part_ubuf, &mut batch.last_uniform, &p_uni);
        }

        // 同步动态液位半透明体网格缓冲（按场景版本 + 液位千分位懒更新）
        let level_q = (vp_state.liquid_level.clamp(0.0, 1.0) * 1000.0).round() as u32;
        if vp_state.liquid_level <= 0.005 {
            self.cached_liquid = None;
        } else if self
            .cached_liquid
            .as_ref()
            .is_none_or(|c| c.revision != scene.revision || c.level_q != level_q)
        {
            self.cached_liquid = build_liquid_level_mesh(scene, vp_state.liquid_level).map(|liq| {
                let uni = PartUniforms {
                    explode_offset: [0.0; 4],
                    color: [0.10, 0.62, 0.94, 0.34],
                    edge_color: [0.18, 0.86, 1.0, 0.92],
                    meta: [0.0, 0.0, 0.0, 0.0],
                };
                let part_ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("liquid_ubuf"),
                    contents: bytemuck::bytes_of(&uni),
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                });
                let part_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("liquid_bg"),
                    layout: &self.part_bgl,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: part_ubuf.as_entire_binding(),
                    }],
                });
                let vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("liquid_vbuf"),
                    contents: bytemuck::cast_slice(&liq.vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                });
                let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("liquid_ibuf"),
                    contents: bytemuck::cast_slice(&liq.indices),
                    usage: wgpu::BufferUsages::INDEX,
                });
                let (edge_vbuf, edge_vertex_count) = if !liq.edge_positions.is_empty() {
                    let eb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("liquid_ebuf"),
                        contents: bytemuck::cast_slice(&liq.edge_positions),
                        usage: wgpu::BufferUsages::VERTEX,
                    });
                    (Some(eb), liq.edge_positions.len() as u32)
                } else {
                    (None, 0)
                };
                GpuLiquidBuffer {
                    revision: scene.revision,
                    level_q,
                    vbuf,
                    ibuf,
                    index_count: liq.indices.len() as u32,
                    edge_vbuf,
                    edge_vertex_count,
                    part_bg,
                }
            });
        }

        let draw_edges = matches!(
            vp_state.display_mode,
            DisplayMode::ShadedWithEdges
                | DisplayMode::Wireframe
                | DisplayMode::HiddenLine
                | DisplayMode::XrayShell
        );

        let (color_view, resolve_target) = match &target.msaa_color_view {
            Some(ms_view) => (ms_view, Some(&target.resolve_color_view)),
            None => (&target.resolve_color_view, None),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cad_offscreen_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color_view,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(STENCIL_BASE),
                    store: wgpu::StoreOp::Store,
                }),
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        let mut draw_calls = 0_u32;
        let mut instanced_tubes = 0_u32;

        // Pass 1: 高惠青蓝渐变背景
        pass.set_pipeline(&self.bg_pipeline);
        pass.set_bind_group(0, &self.frame_bg, &[]);
        pass.draw(0..3, 0..1);
        draw_calls += 1;

        if draw_hidden_line {
            // 消隐线框模式：写入全部不透明实体深度以遮挡背面硬边
            pass.set_pipeline(&self.hidden_depth_pipeline);
            pass.set_bind_group(0, &self.frame_bg, &[]);
            for part in self.cached_parts.iter().filter(|p| p.visible) {
                pass.set_bind_group(1, &part.part_bg, &[]);
                pass.set_vertex_buffer(0, part.vbuf.slice(..));
                pass.set_index_buffer(part.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..part.index_count, 0, 0..1);
                draw_calls += 1;
            }
        } else if !draw_wireframe_only {
            if use_section_cap {
                pass.set_stencil_reference(STENCIL_BASE);
                pass.set_bind_group(0, &self.frame_bg, &[]);

                // 仅对真正跨越剖平面的实体（Straddling）运行 4-Pass Stencil；未跨面件（Uncut）只画 1 趟
                let draw_straddling_stage = |pass: &mut wgpu::RenderPass<'_>,
                                             solid_pipe: &wgpu::RenderPipeline,
                                             inst_pipe: &wgpu::RenderPipeline,
                                             calls: &mut u32,
                                             tubes: &mut u32,
                                             count_tubes: bool| {
                    pass.set_pipeline(inst_pipe);
                    for batch in self
                        .cached_instanced
                        .iter()
                        .filter(|b| b.visible && b.clip_class == ClipClass::Straddling)
                    {
                        draw_instanced_batch(pass, batch);
                        *calls += 1;
                        if count_tubes {
                            *tubes = tubes.saturating_add(batch.instance_count);
                        }
                    }
                    pass.set_pipeline(solid_pipe);
                    for part in self
                        .cached_parts
                        .iter()
                        .filter(|p| p.visible && !p.is_transparent && p.clip_class == ClipClass::Straddling)
                    {
                        pass.set_bind_group(1, &part.part_bg, &[]);
                        pass.set_vertex_buffer(0, part.vbuf.slice(..));
                        pass.set_index_buffer(part.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..part.index_count, 0, 0..1);
                        *calls += 1;
                    }
                };

                // Pass 2A: Count
                draw_straddling_stage(
                    &mut pass,
                    &self.cut_solid.count,
                    &self.cut_instanced.count,
                    &mut draw_calls,
                    &mut instanced_tubes,
                    false,
                );
                // Pass 2B: Fill
                draw_straddling_stage(
                    &mut pass,
                    &self.cut_solid.fill,
                    &self.cut_instanced.fill,
                    &mut draw_calls,
                    &mut instanced_tubes,
                    false,
                );
                // Pass 2C: Cap（写切面深度，严密遮挡其后未跨面件与内腔）
                draw_straddling_stage(
                    &mut pass,
                    &self.cut_solid.cap,
                    &self.cut_instanced.cap,
                    &mut draw_calls,
                    &mut instanced_tubes,
                    false,
                );
                // Pass 2D: Rest（跨面件走 stencil<=128 外表面）
                draw_straddling_stage(
                    &mut pass,
                    &self.cut_solid.rest,
                    &self.cut_instanced.rest,
                    &mut draw_calls,
                    &mut instanced_tubes,
                    true,
                );

                // Pass 2E: 未跨越剖平面的实体（Uncut）直接走常规 1 趟渲染，节省 75% 剖切开销
                pass.set_pipeline(&self.instanced_pipeline);
                for batch in self
                    .cached_instanced
                    .iter()
                    .filter(|b| b.visible && b.clip_class == ClipClass::Uncut)
                {
                    draw_instanced_batch(&mut pass, batch);
                    draw_calls += 1;
                    instanced_tubes = instanced_tubes.saturating_add(batch.instance_count);
                }
                pass.set_pipeline(&self.solid_opaque_pipeline);
                for part in self
                    .cached_parts
                    .iter()
                    .filter(|p| p.visible && !p.is_transparent && p.clip_class == ClipClass::Uncut)
                {
                    pass.set_bind_group(1, &part.part_bg, &[]);
                    pass.set_vertex_buffer(0, part.vbuf.slice(..));
                    pass.set_index_buffer(part.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..part.index_count, 0, 0..1);
                    draw_calls += 1;
                }
            } else {
                // 常规未剖切或关闭封口路径：GPU Instancing 万管 + 不透明实体
                pass.set_pipeline(&self.instanced_pipeline);
                pass.set_bind_group(0, &self.frame_bg, &[]);
                for batch in self.cached_instanced.iter().filter(|b| b.visible) {
                    draw_instanced_batch(&mut pass, batch);
                    draw_calls += 1;
                    instanced_tubes = instanced_tubes.saturating_add(batch.instance_count);
                }

                pass.set_pipeline(&self.solid_opaque_pipeline);
                pass.set_bind_group(0, &self.frame_bg, &[]);
                for part in self.cached_parts.iter().filter(|p| p.visible && !p.is_transparent) {
                    pass.set_bind_group(1, &part.part_bg, &[]);
                    pass.set_vertex_buffer(0, part.vbuf.slice(..));
                    pass.set_index_buffer(part.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..part.index_count, 0, 0..1);
                    draw_calls += 1;
                }
            }

            // Pass 4: 半透明壳体（如 XrayShell）与三维液位水柱
            pass.set_pipeline(&self.solid_alpha_pipeline);
            pass.set_bind_group(0, &self.frame_bg, &[]);
            for part in self.cached_parts.iter().filter(|p| p.visible && p.is_transparent) {
                pass.set_bind_group(1, &part.part_bg, &[]);
                pass.set_vertex_buffer(0, part.vbuf.slice(..));
                pass.set_index_buffer(part.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..part.index_count, 0, 0..1);
                draw_calls += 1;
            }
            if let Some(liq) = &self.cached_liquid
                && liq.index_count > 0
            {
                pass.set_bind_group(1, &liq.part_bg, &[]);
                pass.set_vertex_buffer(0, liq.vbuf.slice(..));
                pass.set_index_buffer(liq.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..liq.index_count, 0, 0..1);
                draw_calls += 1;
            }
        }

        // Pass 5: CAD 工程轮廓抗锯齿宽线（含碰撞警示红线与水波青蓝液面线）
        if draw_edges {
            pass.set_pipeline(&self.edge_pipeline);
            pass.set_bind_group(0, &self.frame_bg, &[]);
            for part in self.cached_parts.iter().filter(|p| p.visible) {
                let seg_cnt = part.edge_vertex_count / 2;
                if let Some(ebuf) = &part.edge_vbuf
                    && seg_cnt > 0
                {
                    pass.set_bind_group(1, &part.part_bg, &[]);
                    pass.set_vertex_buffer(0, ebuf.slice(..));
                    pass.draw(0..6, 0..seg_cnt);
                    draw_calls += 1;
                }
            }
            if let Some(liq) = &self.cached_liquid
                && let Some(ebuf) = &liq.edge_vbuf
                && (liq.edge_vertex_count / 2) > 0
            {
                let seg_cnt = liq.edge_vertex_count / 2;
                pass.set_bind_group(1, &liq.part_bg, &[]);
                pass.set_vertex_buffer(0, ebuf.slice(..));
                pass.draw(0..6, 0..seg_cnt);
                draw_calls += 1;
            }
        }

        drop(pass);
        self.last_render_key = Some(render_key);
        self.last_stats.draw_calls = draw_calls;
        self.last_stats.instanced_tubes = instanced_tubes;
    }
}

fn write_part_uniform_if_dirty(
    queue: &wgpu::Queue,
    ubuf: &wgpu::Buffer,
    cache: &mut Option<[u8; size_of::<PartUniforms>()]>,
    uni: &PartUniforms,
) {
    let bytes = bytemuck::bytes_of(uni);
    if let Some(prev) = cache
        && prev.as_slice() == bytes
    {
        return;
    }
    let mut next = [0_u8; size_of::<PartUniforms>()];
    next.copy_from_slice(bytes);
    *cache = Some(next);
    queue.write_buffer(ubuf, 0, bytes);
}

fn draw_instanced_batch(pass: &mut wgpu::RenderPass<'_>, batch: &GpuInstancedBatch) {
    let (vbuf, ibuf, idx_count) = if batch.use_lod
        && let (Some(lv), Some(li)) = (&batch.lod_vbuf, &batch.lod_ibuf)
        && batch.lod_index_count > 0
    {
        (lv, li, batch.lod_index_count)
    } else {
        (&batch.vbuf, &batch.ibuf, batch.index_count)
    };
    pass.set_bind_group(1, &batch.part_bg, &[]);
    pass.set_vertex_buffer(0, vbuf.slice(..));
    pass.set_vertex_buffer(1, batch.inst_buf.slice(..));
    pass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
    pass.draw_indexed(0..idx_count, 0, 0..batch.instance_count);
}

/// 将 AABB 按激活剖切面三分：`Culled`（全被裁掉）、`Uncut`（完全保留）、`Straddling`（跨越剖面）
#[must_use]
fn classify_aabb_vs_planes(aabb: &Aabb, planes: &[[f32; 4]]) -> ClipClass {
    if planes.is_empty() || !aabb.is_valid() {
        return ClipClass::Uncut;
    }
    let slack = 1e-3 * (1.0 + aabb.diagonal());
    let mut straddling = false;
    for &[nx, ny, nz, d] in planes {
        if nx * nx + ny * ny + nz * nz < 0.25 {
            continue;
        }
        let min_x = if nx >= 0.0 { aabb.min[0] } else { aabb.max[0] };
        let max_x = if nx >= 0.0 { aabb.max[0] } else { aabb.min[0] };
        let min_y = if ny >= 0.0 { aabb.min[1] } else { aabb.max[1] };
        let max_y = if ny >= 0.0 { aabb.max[1] } else { aabb.min[1] };
        let min_z = if nz >= 0.0 { aabb.min[2] } else { aabb.max[2] };
        let max_z = if nz >= 0.0 { aabb.max[2] } else { aabb.min[2] };
        let p_min = nx * min_x + ny * min_y + nz * min_z;
        let p_max = nx * max_x + ny * max_y + nz * max_z;
        let s = slack + 1e-4 * d.abs();
        if p_min > d + s {
            return ClipClass::Culled;
        }
        if p_max > d - s {
            straddling = true;
        }
    }
    if straddling {
        ClipClass::Straddling
    } else {
        ClipClass::Uncut
    }
}

/// 估算实例化单元横截面在当前相机下的屏幕物理像素直径（兼容透视与正交）
#[must_use]
fn estimate_px_diameter(
    vp: &Mat4,
    aabb: &Aabb,
    cam_right: Vec3,
    unit_radius_mm: f32,
    size: [u32; 2],
) -> f32 {
    let center = (Vec3::from(aabb.min) + Vec3::from(aabb.max)) * 0.5;
    let c0 = *vp * Vec4::new(center.x, center.y, center.z, 1.0);
    let p1 = center + cam_right * (unit_radius_mm * 2.0);
    let c1 = *vp * Vec4::new(p1.x, p1.y, p1.z, 1.0);
    if !c0.is_finite() || !c1.is_finite() || c0.w <= 1e-4 || c1.w <= 1e-4 {
        return f32::MAX;
    }
    let sx = (c1.x / c1.w - c0.x / c0.w) * (size[0] as f32 * 0.5);
    let sy = (c1.y / c1.w - c0.y / c0.w) * (size[1] as f32 * 0.5);
    sx.hypot(sy)
}

/// 为高细分圆柱/螺栓单元网格生成 8 边平滑轻量化 LOD 几何数据及真实世界半径（mm）
fn build_instanced_lod_mesh(
    verts: &[MeshVertex],
    orig_index_count: usize,
    forced_main_axis: Option<usize>,
    sample_instance: Option<&InstanceRaw>,
) -> Option<(Vec<MeshVertex>, Vec<u32>, f32)> {
    const SEGMENTS: usize = 8;
    if verts.is_empty() || orig_index_count <= 96 {
        return None;
    }
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for v in verts {
        for axis in 0..3 {
            let val = v.position[axis];
            if val.is_finite() {
                lo[axis] = lo[axis].min(val);
                hi[axis] = hi[axis].max(val);
            }
        }
    }
    if !lo.iter().chain(hi.iter()).all(|v| v.is_finite()) {
        return None;
    }
    let spans = [
        (hi[0] - lo[0]).max(0.1),
        (hi[1] - lo[1]).max(0.1),
        (hi[2] - lo[2]).max(0.1),
    ];
    let (main_axis, u_axis, v_axis) = match forced_main_axis {
        Some(0) => (0, 1, 2),
        Some(1) => (1, 2, 0),
        Some(2) => (2, 0, 1),
        _ => {
            if spans[0] >= spans[1] && spans[0] >= spans[2] {
                (0, 1, 2)
            } else if spans[1] >= spans[0] && spans[1] >= spans[2] {
                (1, 2, 0)
            } else {
                (2, 0, 1)
            }
        }
    };
    let local_r = ((spans[u_axis] + spans[v_axis]) * 0.25).max(0.5);
    let radial_scale = sample_instance
        .map(|inst| {
            let col_len = |axis: usize| -> f32 {
                let c = inst.model[axis];
                Vec3::new(c[0], c[1], c[2]).length()
            };
            let s = 0.5 * (col_len(u_axis) + col_len(v_axis));
            if s.is_finite() && s > 1e-3 { s } else { 1.0 }
        })
        .unwrap_or(1.0);
    let world_radius_mm = local_r * radial_scale;

    let cu = (lo[u_axis] + hi[u_axis]) * 0.5;
    let cv = (lo[v_axis] + hi[v_axis]) * 0.5;
    let z0 = lo[main_axis];
    let z1 = hi[main_axis];

    let make_pt = |a_m: f32, a_u: f32, a_v: f32| -> [f32; 3] {
        let mut p = [0.0_f32; 3];
        p[main_axis] = a_m;
        p[u_axis] = a_u;
        p[v_axis] = a_v;
        p
    };
    let mut lod_verts = Vec::with_capacity(SEGMENTS * 6);
    let mut lod_indices = Vec::with_capacity(SEGMENTS * 6 + (SEGMENTS - 2) * 6);
    let mut ring_lo = Vec::with_capacity(SEGMENTS);
    let mut ring_hi = Vec::with_capacity(SEGMENTS);
    let mut ring_nrm = Vec::with_capacity(SEGMENTS);
    for k in 0..SEGMENTS {
        let a = (k as f32 / SEGMENTS as f32) * std::f32::consts::TAU;
        let (sa, ca) = a.sin_cos();
        ring_lo.push(make_pt(z0, cu + local_r * ca, cv + local_r * sa));
        ring_hi.push(make_pt(z1, cu + local_r * ca, cv + local_r * sa));
        ring_nrm.push(make_pt(0.0, ca, sa));
    }
    // 侧面 8 个四边形（采用平滑径向法线，远景依然保持圆管光影过渡）
    for k in 0..SEGMENTS {
        let kn = (k + 1) % SEGMENTS;
        let base = lod_verts.len() as u32;
        lod_verts.push(MeshVertex {
            position: ring_lo[k],
            normal: ring_nrm[k],
        });
        lod_verts.push(MeshVertex {
            position: ring_lo[kn],
            normal: ring_nrm[kn],
        });
        lod_verts.push(MeshVertex {
            position: ring_hi[kn],
            normal: ring_nrm[kn],
        });
        lod_verts.push(MeshVertex {
            position: ring_hi[k],
            normal: ring_nrm[k],
        });
        lod_indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    // 两端封口 8 边形
    let n_lo = make_pt(-1.0, 0.0, 0.0);
    let base_lo = lod_verts.len() as u32;
    for &pos in &ring_lo {
        lod_verts.push(MeshVertex {
            position: pos,
            normal: n_lo,
        });
    }
    for k in 1..(SEGMENTS - 1) as u32 {
        lod_indices.extend_from_slice(&[base_lo, base_lo + k + 1, base_lo + k]);
    }
    let n_hi = make_pt(1.0, 0.0, 0.0);
    let base_hi = lod_verts.len() as u32;
    for &pos in &ring_hi {
        lod_verts.push(MeshVertex {
            position: pos,
            normal: n_hi,
        });
    }
    for k in 1..(SEGMENTS - 1) as u32 {
        lod_indices.extend_from_slice(&[base_hi, base_hi + k, base_hi + k + 1]);
    }

    Some((lod_verts, lod_indices, world_radius_mm))
}

/// 为高细分圆柱/螺栓单元网格创建轻量化 LOD GPU 缓冲
fn build_instanced_lod_buffers(
    device: &wgpu::Device,
    verts: &[MeshVertex],
    orig_index_count: usize,
    forced_main_axis: Option<usize>,
    sample_instance: Option<&InstanceRaw>,
) -> (Option<wgpu::Buffer>, Option<wgpu::Buffer>, u32, f32) {
    let Some((lod_verts, lod_indices, world_radius_mm)) =
        build_instanced_lod_mesh(verts, orig_index_count, forced_main_axis, sample_instance)
    else {
        return (None, None, 0, 10.0);
    };
    let lv = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("inst_lod_vbuf"),
        contents: bytemuck::cast_slice(&lod_verts),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let li = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("inst_lod_ibuf"),
        contents: bytemuck::cast_slice(&lod_indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    (Some(lv), Some(li), lod_indices.len() as u32, world_radius_mm)
}

/// 计算 3D 离屏帧渲染指纹（对标 SolidCraft `frame_key`）：状态未变时直接复用缓存纹理（0 DrawCall）
#[allow(clippy::too_many_arguments)]
fn compute_render_key(
    scene: &EvaluatedScene,
    target_size: [u32; 2],
    ppp: f32,
    vp: &ViewportState,
    work_mode: WorkMode,
    selected: Option<NodeId>,
    clip_eqs: &[[f32; 4]],
) -> u64 {
    let mut h = DefaultHasher::new();
    scene.revision.hash(&mut h);
    target_size.hash(&mut h);
    ppp.to_bits().hash(&mut h);
    for v in [
        vp.camera.target.x,
        vp.camera.target.y,
        vp.camera.target.z,
        vp.camera.distance,
        vp.camera.yaw,
        vp.camera.pitch,
        vp.camera.fov_y_rad,
    ] {
        v.to_bits().hash(&mut h);
    }
    vp.camera.orthographic.hash(&mut h);
    clip_eqs.len().hash(&mut h);
    for eq in clip_eqs {
        for c in eq {
            c.to_bits().hash(&mut h);
        }
    }
    std::mem::discriminant(&vp.display_mode).hash(&mut h);
    std::mem::discriminant(&work_mode).hash(&mut h);
    selected.hash(&mut h);
    vp.explode_factor.to_bits().hash(&mut h);
    vp.bundle_pull_factor.to_bits().hash(&mut h);
    std::mem::discriminant(&vp.assembly_anim.mode).hash(&mut h);
    vp.assembly_anim.playing.hash(&mut h);
    vp.assembly_anim.reverse.hash(&mut h);
    vp.assembly_anim.progress.to_bits().hash(&mut h);
    vp.liquid_level.to_bits().hash(&mut h);
    vp.background.gradient.hash(&mut h);
    vp.background.top_rgb.hash(&mut h);
    vp.background.bottom_rgb.hash(&mut h);
    vp.show_fasteners_gaskets.hash(&mut h);
    vp.show_section_cap.hash(&mut h);
    vp.show_section_hatch.hash(&mut h);
    vp.show_silhouettes.hash(&mut h);
    vp.highlight_clashes.hash(&mut h);
    for p in &scene.parts {
        p.visual.visible.hash(&mut h);
        for c in p.visual.to_f32_rgba() {
            c.to_bits().hash(&mut h);
        }
        std::mem::discriminant(&p.mfg_stage).hash(&mut h);
    }
    for b in &scene.instanced_batches {
        b.visible.hash(&mut h);
        std::mem::discriminant(&b.mfg_stage).hash(&mut h);
    }
    for f in &scene.instanced_fasteners {
        f.visible.hash(&mut h);
        std::mem::discriminant(&f.mfg_stage).hash(&mut h);
    }
    h.finish()
}

/// 嵌入 `egui` 画布的 `wgpu` 回调
pub struct CadViewportCallback {
    /// 已求值 3D 场景
    pub scene: Arc<EvaluatedScene>,
    /// 视口状态
    pub viewport_state: ViewportState,
    /// 工作模式
    pub work_mode: WorkMode,
    /// 当前选中节点
    pub selected: Option<NodeId>,
    /// 期望离屏像素尺寸
    pub pixel_size: [u32; 2],
    /// 显示缩放倍率（HiDPI，如 Mac Retina 为 2.0）
    pub pixels_per_point: f32,
}

impl egui_wgpu::CallbackTrait for CadViewportCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &egui_wgpu::ScreenDescriptor,
        egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(res) = callback_resources.get_mut::<GpuCadResources>() {
            res.render_offscreen(
                device,
                queue,
                egui_encoder,
                &self.scene,
                &self.viewport_state,
                self.work_mode,
                self.selected,
                self.pixel_size,
                self.pixels_per_point,
            );
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &egui_wgpu::CallbackResources,
    ) {
        let Some(res) = callback_resources.get::<GpuCadResources>() else {
            return;
        };
        let Some(target) = &res.target else {
            return;
        };
        render_pass.set_pipeline(&res.blit_pipeline);
        render_pass.set_bind_group(0, &target.blit_bg, &[]);
        render_pass.draw(0..3, 0..1);
    }
}

fn offset_aabb(aabb: &Aabb, offset: Vec3) -> Aabb {
    if !aabb.is_valid() {
        return *aabb;
    }
    Aabb {
        min: [
            aabb.min[0] + offset.x,
            aabb.min[1] + offset.y,
            aabb.min[2] + offset.z,
        ],
        max: [
            aabb.max[0] + offset.x,
            aabb.max[1] + offset.y,
            aabb.max[2] + offset.z,
        ],
    }
}

/// 视锥 AABB 快速裁剪（仅当 8 个角点都在某一个剪裁面外侧时剔除，保守且零误杀）
#[must_use]
fn frustum_intersects_aabb(vp: &Mat4, aabb: &Aabb) -> bool {
    if !aabb.is_valid() {
        return true;
    }
    let min = aabb.min;
    let max = aabb.max;
    let corners = [
        Vec4::new(min[0], min[1], min[2], 1.0),
        Vec4::new(max[0], min[1], min[2], 1.0),
        Vec4::new(min[0], max[1], min[2], 1.0),
        Vec4::new(max[0], max[1], min[2], 1.0),
        Vec4::new(min[0], min[1], max[2], 1.0),
        Vec4::new(max[0], min[1], max[2], 1.0),
        Vec4::new(min[0], max[1], max[2], 1.0),
        Vec4::new(max[0], max[1], max[2], 1.0),
    ];
    let mut all_left = true;
    let mut all_right = true;
    let mut all_bottom = true;
    let mut all_top = true;
    let mut all_near = true;
    let mut all_far = true;

    for corner in corners {
        let c = *vp * corner;
        if !c.is_finite() {
            return true;
        }
        all_left &= c.x < -c.w;
        all_right &= c.x > c.w;
        all_bottom &= c.y < -c.w;
        all_top &= c.y > c.w;
        all_near &= c.z < 0.0;
        all_far &= c.z > c.w;
    }

    !(all_left || all_right || all_bottom || all_top || all_near || all_far)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SolidPassKind {
    Opaque,
    Alpha,
    HiddenDepthOnly,
}

fn create_solid_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    vbuf_layout: wgpu::VertexBufferLayout<'_>,
    kind: SolidPassKind,
    sample_count: u32,
) -> wgpu::RenderPipeline {
    let (label, blend, write_mask, depth_write, bias) = match kind {
        SolidPassKind::Opaque => (
            "solid_opaque_pipeline",
            Some(wgpu::BlendState::ALPHA_BLENDING),
            wgpu::ColorWrites::ALL,
            true,
            wgpu::DepthBiasState {
                constant: 2,
                slope_scale: 1.0,
                clamp: 0.0,
            },
        ),
        SolidPassKind::Alpha => (
            "solid_alpha_pipeline",
            Some(wgpu::BlendState::ALPHA_BLENDING),
            wgpu::ColorWrites::ALL,
            false,
            wgpu::DepthBiasState::default(),
        ),
        SolidPassKind::HiddenDepthOnly => (
            "hidden_depth_pipeline",
            None,
            wgpu::ColorWrites::empty(),
            true,
            wgpu::DepthBiasState {
                constant: 2,
                slope_scale: 1.5,
                clamp: 0.0,
            },
        ),
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_solid"),
            compilation_options: Default::default(),
            buffers: &[Some(vbuf_layout)],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_solid"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: OFFSCREEN_COLOR_FORMAT,
                blend,
                write_mask,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: OFFSCREEN_DEPTH_FORMAT,
            depth_write_enabled: Some(depth_write),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias,
        }),
        multisample: msaa_state(sample_count),
        multiview_mask: None,
        cache: None,
    })
}

fn create_cut_pipelines(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    buffers: &[wgpu::VertexBufferLayout<'_>],
    vs_entry: &str,
    tag: &str,
    sample_count: u32,
) -> CutPipelines {
    use wgpu::CompareFunction::{Always, GreaterEqual, Less, LessEqual};
    use wgpu::StencilOperation::{DecrementWrap, IncrementWrap, Keep};

    let buf_refs: Vec<Option<wgpu::VertexBufferLayout<'_>>> =
        buffers.iter().cloned().map(Some).collect();
    let face = |compare, pass_op| wgpu::StencilFaceState {
        compare,
        fail_op: Keep,
        depth_fail_op: Keep,
        pass_op,
    };
    let stencil_state = |front, back, write_mask| wgpu::StencilState {
        front,
        back,
        read_mask: 0xff,
        write_mask,
    };
    // STENCIL_BASE = 128，参考值 < Stencil 时（即 Stencil > 128）命中实心切口区
    let inside = stencil_state(face(Less, Keep), face(Less, Keep), 0);
    let outside = stencil_state(face(GreaterEqual, Keep), face(GreaterEqual, Keep), 0);

    let make = |stage: &str,
                fs_entry: &str,
                cull_mode: Option<wgpu::Face>,
                write_color: bool,
                depth_write: bool,
                depth_compare: wgpu::CompareFunction,
                stencil: wgpu::StencilState,
                bias: wgpu::DepthBiasState| {
        let label = format!("cut_{tag}_{stage}");
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(&label),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some(vs_entry),
                compilation_options: Default::default(),
                buffers: &buf_refs,
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(fs_entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OFFSCREEN_COLOR_FORMAT,
                    blend: if write_color {
                        Some(wgpu::BlendState::ALPHA_BLENDING)
                    } else {
                        None
                    },
                    write_mask: if write_color {
                        wgpu::ColorWrites::ALL
                    } else {
                        wgpu::ColorWrites::empty()
                    },
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: OFFSCREEN_DEPTH_FORMAT,
                depth_write_enabled: Some(depth_write),
                depth_compare: Some(depth_compare),
                stencil,
                bias,
            }),
            multisample: msaa_state(sample_count),
            multiview_mask: None,
            cache: None,
        })
    };

    let count = make(
        "count",
        "fs_section_count",
        None,
        false,
        false,
        Always,
        stencil_state(face(Always, DecrementWrap), face(Always, IncrementWrap), 0xff),
        wgpu::DepthBiasState::default(),
    );
    let fill = make(
        "fill",
        "fs_section_fill",
        Some(wgpu::Face::Front),
        true,
        true,
        Less,
        inside.clone(),
        wgpu::DepthBiasState::default(),
    );
    let cap = make(
        "cap",
        "fs_solid_cut",
        Some(wgpu::Face::Front),
        false,
        true,
        Always,
        inside,
        wgpu::DepthBiasState::default(),
    );
    let rest = make(
        "rest",
        "fs_solid_open",
        None,
        true,
        true,
        LessEqual,
        outside,
        wgpu::DepthBiasState {
            constant: 2,
            slope_scale: 1.0,
            clamp: 0.0,
        },
    );

    CutPipelines {
        count,
        fill,
        cap,
        rest,
    }
}

const CAD_WGSL: &str = r#"
struct FrameUniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    look_dir: vec4<f32>,
    clip_planes: array<vec4<f32>, 6>,
    plane_hatch: array<vec4<f32>, 6>,
    hatch_tints: array<vec4<f32>, 4>,
    bg_top: vec4<f32>,
    bg_bottom: vec4<f32>,
    flags: vec4<f32>,
    viewport_px: vec4<f32>,
};

struct PartUniforms {
    explode_offset: vec4<f32>,
    color: vec4<f32>,
    edge_color: vec4<f32>,
    hatch_meta: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(1) @binding(0) var<uniform> part: PartUniforms;

struct BgOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv_y: f32,
};

@vertex
fn vs_bg(@builtin(vertex_index) vid: u32) -> BgOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(3.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let p = positions[vid];
    var out: BgOut;
    out.pos = vec4<f32>(p, 0.9999, 1.0);
    out.uv_y = clamp((1.0 - p.y) * 0.5, 0.0, 1.0);
    return out;
}

@fragment
fn fs_bg(in: BgOut) -> @location(0) vec4<f32> {
    if (frame.bg_top.w > 0.5) {
        let rgb = mix(frame.bg_top.rgb, frame.bg_bottom.rgb, in.uv_y);
        return vec4<f32>(rgb, 1.0);
    }
    return vec4<f32>(frame.bg_bottom.rgb, 1.0);
}

struct SolidIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

struct SolidOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

@vertex
fn vs_solid(in: SolidIn) -> SolidOut {
    let wp = in.position + part.explode_offset.xyz;
    var out: SolidOut;
    out.clip_pos = frame.view_proj * vec4<f32>(wp, 1.0);
    out.world_pos = wp;
    out.normal = in.normal;
    out.color = part.color;
    return out;
}

struct InstIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) m0: vec4<f32>,
    @location(3) m1: vec4<f32>,
    @location(4) m2: vec4<f32>,
    @location(5) m3: vec4<f32>,
    @location(6) inst_color: vec4<f32>,
};

@vertex
fn vs_instanced(in: InstIn) -> SolidOut {
    let model = mat4x4<f32>(in.m0, in.m1, in.m2, in.m3);
    let wp = (model * vec4<f32>(in.position, 1.0)).xyz + part.explode_offset.xyz;
    let n3 = mat3x3<f32>(in.m0.xyz, in.m1.xyz, in.m2.xyz) * in.normal;
    var out: SolidOut;
    out.clip_pos = frame.view_proj * vec4<f32>(wp, 1.0);
    out.world_pos = wp;
    out.normal = normalize(n3);
    out.color = vec4<f32>(in.inst_color.rgb * part.color.rgb, part.color.a);
    return out;
}

fn sectioned() -> bool {
    return frame.flags.x > 0.5;
}

fn clip_slack(p: vec3<f32>, c: vec4<f32>) -> f32 {
    return 1e-4 * (1.0 + abs(c.w) + length(p));
}

fn check_clip(wp: vec3<f32>) -> bool {
    if (!sectioned()) { return false; }
    let count = min(u32(frame.flags.x + 0.5), 6u);
    for (var k = 0u; k < count; k++) {
        let c = frame.clip_planes[k];
        if (length(c.xyz) > 0.25 && dot(c.xyz, wp) > c.w + clip_slack(wp, c)) {
            return true;
        }
    }
    return false;
}

fn view_ray(wp: vec3<f32>) -> vec3<f32> {
    if (frame.camera_pos.w > 0.5) {
        return wp - frame.camera_pos.xyz;
    }
    return frame.look_dir.xyz;
}

struct Span {
    lo: f32,
    hi: f32,
    k: u32,
};

fn kept_span(wp: vec3<f32>) -> Span {
    let dir = view_ray(wp);
    var s = Span(-1e30, 1e30, 6u);
    let count = min(u32(frame.flags.x + 0.5), 6u);
    for (var k = 0u; k < count; k++) {
        let c = frame.clip_planes[k];
        if (length(c.xyz) < 0.25) { continue; }
        let dn = dot(c.xyz, dir);
        let r = c.w + clip_slack(wp, c) - dot(c.xyz, wp);
        if (abs(dn) < 1e-9) {
            if (r < 0.0) { return Span(1e30, -1e30, 6u); }
        } else if (dn > 0.0) {
            s.hi = min(s.hi, r / dn);
        } else if (r / dn > s.lo) {
            s.lo = r / dn;
            s.k = k;
        }
    }
    return s;
}

fn past_entry(s: Span) -> bool {
    return s.k < 6u && s.lo < 0.0 && s.lo < s.hi && (frame.camera_pos.w < 0.5 || s.lo > -1.0);
}

fn cap_depth(wp: vec3<f32>, z: f32) -> f32 {
    let s = kept_span(wp);
    if (!past_entry(s)) { return z; }
    let c = frame.view_proj * vec4<f32>(wp + view_ray(wp) * s.lo, 1.0);
    if (c.w <= 0.0) { return z; }
    return clamp(c.z / c.w, 0.0, z);
}

fn pushed_depth(z: f32) -> f32 {
    let slope = max(abs(dpdx(z)), abs(dpdy(z)));
    let push = slope * 1.0 + 1.5 / 16777216.0;
    return clamp(z + push, 0.0, 1.0);
}

fn cap_color(in: SolidOut) -> vec4<f32> {
    if (frame.flags.z < 0.5) {
        return vec4<f32>(mix(in.color.rgb, vec3<f32>(0.78, 0.84, 0.90), 0.22), 1.0);
    }
    let span = kept_span(in.world_pos);
    var s = frame.plane_hatch[min(span.k, 5u)].xy;
    let h_idx = u32(max(part.hatch_meta.x, 0.0) + 0.5);
    let tint = frame.hatch_tints[min(h_idx >> 1u, 3u)].rgb;
    if ((h_idx & 1u) == 1u) {
        s = vec2<f32>(-s.y, s.x);
    }
    let base = mix(in.color.rgb, tint, 0.32);
    // 基于屏幕波矢的解析亚像素抗锯齿过滤，彻底消除剖面斜线锯齿与闪烁
    let u_phase = dot(in.clip_pos.xy, s);
    let du = max(length(s), 1e-4);
    let p = fract(u_phase);
    let dist = min(p, 1.0 - p);
    let half_w = 0.08;
    let aa = du * 0.65;
    let cov = 1.0 - smoothstep(max(half_w - aa, 0.0), half_w + aa, dist);
    let shade = mix(base, base * 0.56, cov);
    return vec4<f32>(shade, 1.0);
}

fn shade_solid(in: SolidOut, silhouette: bool) -> vec4<f32> {
    let n = normalize(in.normal);
    let v = select(-frame.look_dir.xyz, normalize(frame.camera_pos.xyz - in.world_pos), frame.camera_pos.w > 0.5);
    let ndv = dot(n, v);
    let fw = fwidth(ndv);

    if (check_clip(in.world_pos)) {
        discard;
    }

    let key_dir = normalize(vec3<f32>(0.42, -0.58, 0.70));
    let fill_dir = normalize(vec3<f32>(-0.55, 0.45, 0.35));
    let diff_key = abs(dot(n, key_dir)) * 0.56;
    let diff_fill = abs(dot(n, fill_dir)) * 0.22;
    let h = normalize(key_dir + v);
    let spec = pow(abs(dot(n, h)), 32.0) * 0.18;
    var lit = clamp(in.color.rgb * (0.36 + diff_key + diff_fill) + vec3<f32>(spec), vec3<f32>(0.0), vec3<f32>(1.0));

    // 基于视角导数的 1.5px 曲面轮廓线（圆筒/封头平滑轮廓自动勾边）
    if (silhouette && frame.flags.w > 0.5 && in.color.a > 0.96 && fw > 1e-6) {
        let edge_a = (1.0 - smoothstep(fw * 0.75, fw * 1.9, abs(ndv))) * 0.78;
        lit = mix(lit, vec3<f32>(0.07, 0.08, 0.10), edge_a);
    }
    return vec4<f32>(lit, in.color.a);
}

@fragment
fn fs_solid(in: SolidOut) -> @location(0) vec4<f32> {
    return shade_solid(in, true);
}

@fragment
fn fs_solid_open(in: SolidOut) -> @location(0) vec4<f32> {
    return shade_solid(in, true);
}

@fragment
fn fs_section_count(in: SolidOut) -> @location(0) vec4<f32> {
    if (!past_entry(kept_span(in.world_pos))) {
        discard;
    }
    return vec4<f32>(0.0);
}

@fragment
fn fs_section_fill(in: SolidOut) -> @location(0) vec4<f32> {
    if (!past_entry(kept_span(in.world_pos))) {
        discard;
    }
    return cap_color(in);
}

struct CutOut {
    @location(0) c: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs_solid_cut(in: SolidOut) -> CutOut {
    var out: CutOut;
    out.depth = pushed_depth(cap_depth(in.world_pos, in.clip_pos.z));
    if (!past_entry(kept_span(in.world_pos))) {
        discard;
    }
    out.c = vec4<f32>(0.0);
    return out;
}

struct EdgeOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) edge_dist_px: f32,
    @location(2) @interpolate(flat) half_w: f32,
};

@vertex
fn vs_edge(
    @builtin(vertex_index) vid: u32,
    @location(0) p0_in: vec3<f32>,
    @location(1) p1_in: vec3<f32>,
) -> EdgeOut {
    var pa = p0_in + part.explode_offset.xyz;
    var pb = p1_in + part.explode_offset.xyz;
    var ca = frame.view_proj * vec4<f32>(pa, 1.0);
    var cb = frame.view_proj * vec4<f32>(pb, 1.0);

    var out: EdgeOut;
    if (ca.z < 0.0 && cb.z < 0.0) {
        out.clip_pos = vec4<f32>(0.0, 0.0, 2.0, 1.0);
        out.world_pos = pa;
        out.edge_dist_px = 0.0;
        out.half_w = 1.0;
        return out;
    }
    if (ca.z < 0.0 && cb.z > 0.0) {
        let k = ca.z / (ca.z - cb.z);
        ca = mix(ca, cb, k);
        pa = mix(pa, pb, k);
    } else if (cb.z < 0.0 && ca.z > 0.0) {
        let k = cb.z / (cb.z - ca.z);
        cb = mix(cb, ca, k);
        pb = mix(pb, pa, k);
    }

    var ts = array<f32, 6>(0.0, 1.0, 1.0, 0.0, 1.0, 0.0);
    var ss = array<f32, 6>(-1.0, -1.0, 1.0, -1.0, 1.0, 1.0);
    let corner = vid % 6u;
    let t = ts[corner];
    let s = ss[corner];

    let half = max(frame.viewport_px.xy * 0.5, vec2<f32>(1.0, 1.0));
    let sa = (ca.xy / max(ca.w, 1e-5)) * half;
    let sb = (cb.xy / max(cb.w, 1e-5)) * half;
    var d = sb - sa;
    let dlen = length(d);
    if (dlen < 1e-4) {
        d = vec2<f32>(1.0, 0.0);
    } else {
        d = vec2<f32>(d.x / dlen, d.y / dlen);
    }
    let nrm = vec2<f32>(-d.y, d.x);

    let half_w = 0.65 * max(frame.viewport_px.z, 1.0);
    let expand = half_w + 0.6;
    let base = mix(ca, cb, t);
    let off = nrm * (s * expand) + d * ((t * 2.0 - 1.0) * 0.5);
    var clip = vec4<f32>(base.xy + (off / half) * base.w, base.z, base.w);
    // 仅微推投影深度防止 z-fighting，保持 world_pos 精确用于剖面裁剪
    let eps = max(2.0e-5 * abs(clip.w), 1.0e-6);
    clip.z = max(0.0, clip.z - eps);

    out.clip_pos = clip;
    out.world_pos = mix(pa, pb, t);
    out.edge_dist_px = s * expand;
    out.half_w = half_w;
    return out;
}

@fragment
fn fs_edge(in: EdgeOut) -> @location(0) vec4<f32> {
    if (check_clip(in.world_pos)) {
        discard;
    }
    let cov = 1.0 - smoothstep(max(in.half_w - 0.5, 0.0), in.half_w + 0.55, abs(in.edge_dist_px));
    if (cov <= 0.01) {
        discard;
    }
    return vec4<f32>(part.edge_color.rgb, part.edge_color.a * cov);
}

@group(0) @binding(0) var blit_tex: texture_2d<f32>;
@group(0) @binding(1) var blit_smp: sampler;

struct BlitOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_blit(@builtin(vertex_index) vid: u32) -> BlitOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(3.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let p = positions[vid];
    var out: BlitOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

@fragment
fn fs_blit(in: BlitOut) -> @location(0) vec4<f32> {
    return textureSample(blit_tex, blit_smp, in.uv);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniforms_match_wgsl_16byte_alignment() {
        assert_eq!(size_of::<FrameUniforms>() % 16, 0);
        assert_eq!(size_of::<PartUniforms>() % 16, 0);
    }

    #[test]
    fn frustum_culling_accepts_center_and_rejects_far_offscreen() {
        let cam = pv_viewport::OrbitCamera::default();
        let vp = cam.view_proj(16.0 / 9.0);

        let visible = Aabb {
            min: [-200.0, -200.0, -200.0],
            max: [200.0, 200.0, 200.0],
        };
        let offscreen = Aabb {
            min: [50_000.0, 50_000.0, 50_000.0],
            max: [50_500.0, 50_500.0, 50_500.0],
        };
        assert!(frustum_intersects_aabb(&vp, &visible));
        assert!(!frustum_intersects_aabb(&vp, &offscreen));
    }

    #[test]
    fn clip_class_separates_culled_uncut_and_straddling() {
        let aabb = Aabb {
            min: [100.0, -50.0, -50.0],
            max: [200.0, 50.0, 50.0],
        };
        assert_eq!(classify_aabb_vs_planes(&aabb, &[]), ClipClass::Uncut);
        // 平面 x > 50 切除 -> [100..200] 全被切掉
        assert_eq!(
            classify_aabb_vs_planes(&aabb, &[[1.0, 0.0, 0.0, 50.0]]),
            ClipClass::Culled
        );
        // 平面 x > 300 切除 -> [100..200] 全在保留侧
        assert_eq!(
            classify_aabb_vs_planes(&aabb, &[[1.0, 0.0, 0.0, 300.0]]),
            ClipClass::Uncut
        );
        // 平面 x > 150 切除 -> 横跨剖面
        assert_eq!(
            classify_aabb_vs_planes(&aabb, &[[1.0, 0.0, 0.0, 150.0]]),
            ClipClass::Straddling
        );
    }

    #[test]
    fn headless_wgpu_shader_and_stencil_section_cap_render_cleanly() {
        let instance = wgpu::Instance::default();
        let Ok(adapter) = pollster_block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        })) else {
            return;
        };
        let Ok((device, queue)) =
            pollster_block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        else {
            return;
        };

        let mut res = GpuCadResources::new_with_adapter(&adapter, &device, wgpu::TextureFormat::Bgra8Unorm);
        assert!(res.sample_count() == 4 || res.sample_count() == 1);
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let scene = pv_kernel::evaluate_document(&doc);
        let mut vp = ViewportState::default();
        vp.camera.fit_aabb(&scene.total_aabb);
        vp.tri_clip.x = pv_viewport::AxisClipPlane {
            enabled: true,
            ratio: 0.5,
            invert: false,
        };
        vp.tri_clip.y = pv_viewport::AxisClipPlane {
            enabled: true,
            ratio: 0.5,
            invert: false,
        };
        vp.show_section_cap = true;
        vp.show_section_hatch = true;
        vp.show_silhouettes = true;

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("gpu_smoke_test"),
        });
        res.render_offscreen(
            &device,
            &queue,
            &mut encoder,
            &scene,
            &vp,
            WorkMode::Design,
            None,
            [128, 128],
            2.0,
        );
        queue.submit(Some(encoder.finish()));
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        assert!(res.last_frame_stats().draw_calls > 0);

        // 第 2 帧完全相同状态应直接命中静态帧指纹缓存（0 DrawCall）
        let mut enc2 = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("gpu_cache_hit_test"),
        });
        res.render_offscreen(
            &device,
            &queue,
            &mut enc2,
            &scene,
            &vp,
            WorkMode::Design,
            None,
            [128, 128],
            2.0,
        );
        assert_eq!(res.last_frame_stats().draw_calls, 0);

        // 第 3 帧旋转视角应自动失效缓存并重新渲染
        vp.camera.yaw += 0.25;
        let mut enc3 = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("gpu_cache_miss_test"),
        });
        res.render_offscreen(
            &device,
            &queue,
            &mut enc3,
            &scene,
            &vp,
            WorkMode::Design,
            None,
            [128, 128],
            2.0,
        );
        queue.submit(Some(enc3.finish()));
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        assert!(res.last_frame_stats().draw_calls > 0);
    }

    #[test]
    fn instanced_tube_lod_keeps_z_axis_and_world_radius() {
        // 模拟换热管单位网格：直径 2.0（x/y ∈ [-1, 1]）> 单位长度 1.0（z ∈ [0, 1]）
        let mut unit_verts = Vec::new();
        for k in 0..24 {
            let a = (k as f32 / 24.0) * std::f32::consts::TAU;
            let (sa, ca) = a.sin_cos();
            unit_verts.push(MeshVertex {
                position: [ca, sa, 0.0],
                normal: [ca, sa, 0.0],
            });
            unit_verts.push(MeshVertex {
                position: [ca, sa, 1.0],
                normal: [ca, sa, 0.0],
            });
        }
        let sample_inst = InstanceRaw {
            model: Mat4::from_scale(Vec3::new(12.5, 12.5, 4500.0)).to_cols_array_2d(),
            color: [1.0; 4],
        };
        let built = build_instanced_lod_mesh(&unit_verts, 24 * 6, Some(2), Some(&sample_inst));
        assert!(built.is_some());
        if let Some((lod_verts, lod_indices, world_radius_mm)) = built {
            assert!(!lod_verts.is_empty());
            assert!(!lod_indices.is_empty());
            assert!((world_radius_mm - 12.5).abs() < 1e-3);
            for v in &lod_verts {
                assert!(v.position[0].abs() <= 1.01);
                assert!(v.position[1].abs() <= 1.01);
                assert!(v.position[2] >= -1e-4 && v.position[2] <= 1.0001);
            }
        }
    }

    fn pollster_block_on<F: Future>(fut: F) -> F::Output {
        use std::task::{Context, Poll, Waker};
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        let mut fut = std::pin::pin!(fut);
        loop {
            match fut.as_mut().poll(&mut cx) {
                Poll::Ready(v) => return v,
                Poll::Pending => std::thread::yield_now(),
            }
        }
    }
}
