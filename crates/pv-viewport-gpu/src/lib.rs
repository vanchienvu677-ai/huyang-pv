//! L5 原生 `wgpu` 3D 硬件渲染管线（工业级离屏 Color+Depth32Float 渲染目标 + Blit 嵌接 egui）
//!
//! 架构优势（对标 SolidCraft `viewport-gpu`）：
//! 1. 独立离屏 `Rgba8Unorm` + `Depth32Float` 渲染目标，100% 避免与 egui 主通道深度附件冲突；
//! 2. 渲染五阶段 Pass：高惠青蓝渐变背景 → GPU Instancing 万管 → 不透明实体 → 半透明壳体 → 黑色硬边线；
//! 3. 按 `EvaluatedScene::revision` 缓存顶点/索引/边线/实例 GPU 缓冲，每帧仅更新轻量 Uniform；
//! 4. `paint()` 阶段仅执行一次全屏纹理 Blit，零拷贝精准贴合中央视口矩形。

use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu;
use egui_wgpu::wgpu::util::DeviceExt;
use glam::{Mat4, Vec3};
use pv_geom::{InstanceRaw, MeshVertex};
use pv_kernel::EvaluatedScene;
use pv_model::{MfgStage, NodeId, WorkMode};
use pv_viewport::{
    DisplayMode, ViewportState, apply_clash_highlight, build_liquid_level_mesh,
    collect_clash_sets, is_gasket_render_part, part_clash_edge_rgba, resolve_part_rgba,
};
use std::sync::Arc;

const OFFSCREEN_COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const OFFSCREEN_DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct FrameUniforms {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    clip_cuts: [f32; 4],
    clip_modes: [f32; 4],
    bg_top: [f32; 4],
    bg_bottom: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct PartUniforms {
    explode_offset: [f32; 4],
    color: [f32; 4],
    edge_color: [f32; 4],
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

struct GpuPartBuffer {
    scene_part_index: usize,
    node_id: NodeId,
    name: String,
    visible: bool,
    is_shell: bool,
    assembly_stage: u8,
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
    is_transparent: bool,
}

struct GpuInstancedBatch {
    scene_batch_index: usize,
    node_id: NodeId,
    name: String,
    is_fastener: bool,
    assembly_stage: u8,
    visible: bool,
    mfg_stage: MfgStage,
    explode_offset_mm: Vec3,
    bundle_pull_offset_mm: Vec3,
    vbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    index_count: u32,
    inst_buf: wgpu::Buffer,
    instance_count: u32,
    part_ubuf: wgpu::Buffer,
    part_bg: wgpu::BindGroup,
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
    color_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    blit_bg: wgpu::BindGroup,
}

/// 驻留于 `egui_wgpu::CallbackResources` 的工业 CAD GPU 渲染引擎
pub struct GpuCadResources {
    bg_pipeline: wgpu::RenderPipeline,
    solid_opaque_pipeline: wgpu::RenderPipeline,
    solid_alpha_pipeline: wgpu::RenderPipeline,
    hidden_depth_pipeline: wgpu::RenderPipeline,
    instanced_pipeline: wgpu::RenderPipeline,
    edge_pipeline: wgpu::RenderPipeline,
    blit_pipeline: wgpu::RenderPipeline,
    blit_bgl: wgpu::BindGroupLayout,
    blit_sampler: wgpu::Sampler,
    frame_ubuf: wgpu::Buffer,
    frame_bg: wgpu::BindGroup,
    part_bgl: wgpu::BindGroupLayout,
    target: Option<OffscreenTarget>,
    cached_revision: u64,
    cached_parts: Vec<GpuPartBuffer>,
    cached_instanced: Vec<GpuInstancedBatch>,
    cached_liquid: Option<GpuLiquidBuffer>,
    last_stats: GpuFrameStats,
}

impl GpuCadResources {
    /// 初始化离屏 3D CAD 管线与 egui Blit 管线
    #[must_use]
    pub fn new(device: &wgpu::Device, egui_target_format: wgpu::TextureFormat) -> Self {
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

        let frame_ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("frame_ubuf"),
            contents: bytemuck::bytes_of(&FrameUniforms {
                view_proj: Mat4::IDENTITY.to_cols_array_2d(),
                camera_pos: [0.0; 4],
                clip_cuts: [0.0; 4],
                clip_modes: [0.0; 4],
                bg_top: [1.0, 1.0, 1.0, 1.0],
                bg_bottom: [56.0 / 255.0, 200.0 / 255.0, 205.0 / 255.0, 1.0],
            }),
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
            multisample: wgpu::MultisampleState::default(),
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
        );
        let solid_alpha_pipeline = create_solid_pipeline(
            device,
            &shader,
            &cad_layout,
            mesh_vbuf_layout.clone(),
            SolidPassKind::Alpha,
        );
        let hidden_depth_pipeline = create_solid_pipeline(
            device,
            &shader,
            &cad_layout,
            mesh_vbuf_layout.clone(),
            SolidPassKind::HiddenDepthOnly,
        );

        let instanced_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("instanced_pipeline"),
            layout: Some(&cad_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_instanced"),
                compilation_options: Default::default(),
                buffers: &[Some(mesh_vbuf_layout), Some(instance_vbuf_layout)],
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
                // 实例化换热管为闭合外法线圆柱，启用背面剔除可将 2 万管片元开销减半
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
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let edge_vbuf_layout = wgpu::VertexBufferLayout {
            array_stride: size_of::<[f32; 3]>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3],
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
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: OFFSCREEN_DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                // wgpu 规范禁止非三角形拓扑携带 depth bias（见 vs_edge 内的顶点拉近替代）
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        // 零深度附件 Blit 管线，安全融入 egui 主 RenderPass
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
            bg_pipeline,
            solid_opaque_pipeline,
            solid_alpha_pipeline,
            hidden_depth_pipeline,
            instanced_pipeline,
            edge_pipeline,
            blit_pipeline,
            blit_bgl,
            blit_sampler,
            frame_ubuf,
            frame_bg,
            part_bgl,
            target: None,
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
        if self.target.as_ref().is_some_and(|t| t.size == [w, h]) {
            return;
        }
        let color_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cad_offscreen_color"),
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
        let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cad_offscreen_depth"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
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
                    resource: wgpu::BindingResource::TextureView(&color_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.blit_sampler),
                },
            ],
        });

        self.target = Some(OffscreenTarget {
            size: [w, h],
            color_view,
            depth_view,
            blit_bg,
        });
    }

    /// 仅当 `scene.revision` 变化时重建并上传 GPU 顶点/索引/边线/实例缓冲
    fn sync_scene_buffers(&mut self, device: &wgpu::Device, scene: &EvaluatedScene) {
        if scene.revision != 0 && self.cached_revision == scene.revision {
            return;
        }
        self.cached_parts.clear();
        self.cached_instanced.clear();
        self.cached_liquid = None;

        let default_uni = PartUniforms {
            explode_offset: [0.0; 4],
            color: [1.0; 4],
            edge_color: [0.10, 0.13, 0.18, 0.85],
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

            self.cached_parts.push(GpuPartBuffer {
                scene_part_index,
                node_id: part.node_id,
                name: part.name.clone(),
                visible: part.visual.visible,
                is_shell: part.is_shell,
                assembly_stage: pv_viewport::part_assembly_stage(&part.type_label, part.is_shell),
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
                is_transparent: false,
            });
        }

        for (scene_batch_index, batch) in scene.instanced_batches.iter().enumerate() {
            if batch.instances.is_empty() {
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
            let inst_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("inst_buf"),
                contents: bytemuck::cast_slice(&batch.instances),
                usage: wgpu::BufferUsages::VERTEX,
            });
            self.cached_instanced.push(GpuInstancedBatch {
                scene_batch_index,
                node_id: batch.node_id,
                name: "换热管束".to_string(),
                is_fastener: false,
                assembly_stage: 1,
                visible: batch.visible,
                mfg_stage: batch.mfg_stage,
                explode_offset_mm: batch.explode_offset_mm,
                bundle_pull_offset_mm: batch.bundle_pull_offset_mm,
                vbuf,
                ibuf,
                index_count: batch.unit_mesh.indices.len() as u32,
                inst_buf,
                instance_count: batch.instances.len() as u32,
                part_ubuf,
                part_bg,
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
            let inst_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("fastener_inst_buf"),
                contents: bytemuck::cast_slice(&batch.instances),
                usage: wgpu::BufferUsages::VERTEX,
            });
            self.cached_instanced.push(GpuInstancedBatch {
                scene_batch_index,
                node_id: batch.node_id,
                name: batch.name.clone(),
                is_fastener: true,
                assembly_stage: batch.assembly_stage,
                visible: batch.visible,
                mfg_stage: batch.mfg_stage,
                explode_offset_mm: batch.explode_offset_mm,
                bundle_pull_offset_mm: Vec3::ZERO,
                vbuf,
                ibuf,
                index_count: batch.unit_mesh.indices.len() as u32,
                inst_buf,
                instance_count: batch.instances.len() as u32,
                part_ubuf,
                part_bg,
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
    ) {
        self.ensure_target(device, px_size[0], px_size[1]);
        self.sync_scene_buffers(device, scene);
        let Some(target) = &self.target else {
            return;
        };

        let aspect = target.size[0] as f32 / target.size[1].max(1) as f32;
        let clip_planes = vp_state.active_clip_planes(&scene.total_aabb);
        let mut clip_cuts = [0.0_f32; 4];
        let mut clip_modes = [0.0_f32; 4];
        for (axis, plane) in clip_planes.iter().enumerate() {
            if let Some((cut_val, invert)) = *plane {
                clip_cuts[axis] = cut_val;
                clip_modes[axis] = if invert { -1.0 } else { 1.0 };
            }
        }

        let eye = vp_state.camera.eye();
        let uniforms = FrameUniforms {
            view_proj: vp_state.camera.view_proj(aspect).to_cols_array_2d(),
            camera_pos: [eye.x, eye.y, eye.z, 1.0],
            clip_cuts,
            clip_modes,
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
        };
        queue.write_buffer(&self.frame_ubuf, 0, bytemuck::bytes_of(&uniforms));

        let clashes = collect_clash_sets(scene);
        // 每帧同步最新颜色/显隐/报工状态并仅原地刷新 48B 构件 Uniform（零 GPU 缓冲重建）
        for part in &mut self.cached_parts {
            if let Some(sp) = scene.parts.get(part.scene_part_index) {
                part.visible = sp.visual.visible
                    && (vp_state.show_fasteners_gaskets || !is_gasket_render_part(sp));
                part.base_rgba = sp.visual.to_f32_rgba();
                part.mfg_stage = sp.mfg_stage;
            }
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
                apply_clash_highlight(base_rgba, &part.name, &clashes, vp_state.highlight_clashes);
            let edge_color =
                part_clash_edge_rgba(&part.name, &clashes, vp_state.highlight_clashes);
            let offset = part.explode_offset_mm * vp_state.effective_explode_for_stage(part.assembly_stage)
                + part.bundle_pull_offset_mm * vp_state.effective_bundle_pull();
            let p_uni = PartUniforms {
                explode_offset: [offset.x, offset.y, offset.z, 0.0],
                color: rgba,
                edge_color,
            };
            queue.write_buffer(&part.part_ubuf, 0, bytemuck::bytes_of(&p_uni));
            part.is_transparent = rgba[3] < 0.96;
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
                apply_clash_highlight(base_tint, &batch.name, &clashes, vp_state.highlight_clashes);
            let p_uni = PartUniforms {
                explode_offset: [offset.x, offset.y, offset.z, 0.0],
                color: tint,
                edge_color: [0.10, 0.13, 0.18, 0.85],
            };
            queue.write_buffer(&batch.part_ubuf, 0, bytemuck::bytes_of(&p_uni));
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

        let draw_hidden_line = vp_state.display_mode == DisplayMode::HiddenLine;
        let draw_wireframe_only = vp_state.display_mode == DisplayMode::Wireframe;
        let draw_edges = matches!(
            vp_state.display_mode,
            DisplayMode::ShadedWithEdges
                | DisplayMode::Wireframe
                | DisplayMode::HiddenLine
                | DisplayMode::XrayShell
        );

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cad_offscreen_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.color_view,
                depth_slice: None,
                resolve_target: None,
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
                stencil_ops: None,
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
            // 消隐线框模式：先向深度缓冲写入全部不透明实体深度，再由 Pass 5 过滤被遮挡背面轮廓线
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
            // Pass 2: GPU Instancing 万管阵列（每批次单次 DrawCall，支持 2 万+ 换热管 60fps 抽芯）
            pass.set_pipeline(&self.instanced_pipeline);
            pass.set_bind_group(0, &self.frame_bg, &[]);
            for batch in self.cached_instanced.iter().filter(|b| b.visible) {
                pass.set_bind_group(1, &batch.part_bg, &[]);
                pass.set_vertex_buffer(0, batch.vbuf.slice(..));
                pass.set_vertex_buffer(1, batch.inst_buf.slice(..));
                pass.set_index_buffer(batch.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..batch.index_count, 0, 0..batch.instance_count);
                draw_calls += 1;
                instanced_tubes = instanced_tubes.saturating_add(batch.instance_count);
            }

            // Pass 3: 不透明实体
            pass.set_pipeline(&self.solid_opaque_pipeline);
            pass.set_bind_group(0, &self.frame_bg, &[]);
            for part in self.cached_parts.iter().filter(|p| p.visible && !p.is_transparent) {
                pass.set_bind_group(1, &part.part_bg, &[]);
                pass.set_vertex_buffer(0, part.vbuf.slice(..));
                pass.set_index_buffer(part.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..part.index_count, 0, 0..1);
                draw_calls += 1;
            }

            // Pass 4: 半透明壳体与三维液位水柱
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

        // Pass 5: CAD 工程轮廓硬边（含碰撞警示红线与水波青蓝液面线）
        if draw_edges {
            pass.set_pipeline(&self.edge_pipeline);
            pass.set_bind_group(0, &self.frame_bg, &[]);
            for part in self.cached_parts.iter().filter(|p| p.visible) {
                if let Some(ebuf) = &part.edge_vbuf
                    && part.edge_vertex_count > 0
                {
                    pass.set_bind_group(1, &part.part_bg, &[]);
                    pass.set_vertex_buffer(0, ebuf.slice(..));
                    pass.draw(0..part.edge_vertex_count, 0..1);
                    draw_calls += 1;
                }
            }
            if let Some(liq) = &self.cached_liquid
                && let Some(ebuf) = &liq.edge_vbuf
                && liq.edge_vertex_count > 0
            {
                pass.set_bind_group(1, &liq.part_bg, &[]);
                pass.set_vertex_buffer(0, ebuf.slice(..));
                pass.draw(0..liq.edge_vertex_count, 0..1);
                draw_calls += 1;
            }
        }

        drop(pass);
        self.last_stats.draw_calls = draw_calls;
        self.last_stats.instanced_tubes = instanced_tubes;
    }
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
) -> wgpu::RenderPipeline {
    let (label, blend, write_mask, depth_write, bias) = match kind {
        SolidPassKind::Opaque => (
            "solid_opaque_pipeline",
            Some(wgpu::BlendState::ALPHA_BLENDING),
            wgpu::ColorWrites::ALL,
            true,
            wgpu::DepthBiasState::default(),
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
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

const CAD_WGSL: &str = r#"
struct FrameUniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    clip_cuts: vec4<f32>,
    clip_modes: vec4<f32>,
    bg_top: vec4<f32>,
    bg_bottom: vec4<f32>,
};

struct PartUniforms {
    explode_offset: vec4<f32>,
    color: vec4<f32>,
    edge_color: vec4<f32>,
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

fn check_clip(wp: vec3<f32>) -> bool {
    if (frame.clip_modes.x > 0.5 && wp.x > frame.clip_cuts.x) { return true; }
    if (frame.clip_modes.x < -0.5 && wp.x < frame.clip_cuts.x) { return true; }
    if (frame.clip_modes.y > 0.5 && wp.y > frame.clip_cuts.y) { return true; }
    if (frame.clip_modes.y < -0.5 && wp.y < frame.clip_cuts.y) { return true; }
    if (frame.clip_modes.z > 0.5 && wp.z > frame.clip_cuts.z) { return true; }
    if (frame.clip_modes.z < -0.5 && wp.z < frame.clip_cuts.z) { return true; }
    return false;
}

@fragment
fn fs_solid(in: SolidOut) -> @location(0) vec4<f32> {
    if (check_clip(in.world_pos)) {
        discard;
    }
    let n = normalize(in.normal);
    let v = normalize(frame.camera_pos.xyz - in.world_pos);
    let key_dir = normalize(vec3<f32>(0.42, -0.58, 0.70));
    let fill_dir = normalize(vec3<f32>(-0.55, 0.45, 0.35));

    let diff_key = abs(dot(n, key_dir)) * 0.56;
    let diff_fill = abs(dot(n, fill_dir)) * 0.22;
    let h = normalize(key_dir + v);
    let spec = pow(abs(dot(n, h)), 32.0) * 0.18;

    let lit = in.color.rgb * (0.36 + diff_key + diff_fill) + vec3<f32>(spec);
    return vec4<f32>(clamp(lit, vec3<f32>(0.0), vec3<f32>(1.0)), in.color.a);
}

struct EdgeOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
};

@vertex
fn vs_edge(@location(0) position: vec3<f32>) -> EdgeOut {
    let wp = position + part.explode_offset.xyz;
    // LineList 拓扑不允许 depth bias：把边顶点沿视线往相机拉近少量距离
    // （随视距缩放，0.05mm 下限），避免与共用同一坐标的实体面 z-fighting
    let to_cam = normalize(frame.camera_pos.xyz - wp);
    let pulled = wp + to_cam * max(0.05, distance(frame.camera_pos.xyz, wp) * 0.0005);
    var out: EdgeOut;
    out.clip_pos = frame.view_proj * vec4<f32>(pulled, 1.0);
    out.world_pos = wp;
    return out;
}

@fragment
fn fs_edge(in: EdgeOut) -> @location(0) vec4<f32> {
    if (check_clip(in.world_pos)) {
        discard;
    }
    return part.edge_color;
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
