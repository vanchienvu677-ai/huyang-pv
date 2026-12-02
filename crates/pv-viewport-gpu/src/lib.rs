//! L5 原生 `wgpu` 3D CAD 硬件渲染管线（离屏 Color+Depth24PlusStencil8、Stencil 实心剖切封口、Hatch 剖面线、曲面轮廓线）
//!
//! 架构优势（全面对标 SolidCraft `0.51.0` `viewport-gpu`）：
//! 1. 独立离屏 `Rgba8Unorm` + `Depth24PlusStencil8` 渲染目标，完整支持 8-bit 硬件模板缓冲，绝不与 egui 主通道冲突；
//! 2. 剖切开启实心封口时执行防 Stencil 串扰隔离管线：
//!    - 实例化彩色管束执行 `Count -> Fill -> CapDepth`（保留单管分色并用 Plane Quad 校正深度与清零 Stencil）；
//!    - 闭合主壳体/内衬/管板逐件执行 `Count -> CapColor`，直接在精准剖面 Quad 上以硬件 DepthBias 着色/斜线并自清 Stencil；
//!    - 全无 `discard` 的 `uncut` 管线让未跨剖面及未剖切几何体吃满硬件 Early-Z / HSR；
//! 3. 片元导数曲面轮廓线（Silhouette，1.5px 丝滑边缘）+ 纯投影深度边线偏置 + 视锥 AABB 剔除；
//! 4. 按 `EvaluatedScene::revision` 与单调 `uid` 缓存顶点/索引/边线/实例 GPU 缓冲，每帧仅刷新轻量 Uniform。

mod buffers;
mod pipelines;
#[cfg(test)]
mod tests;

use buffers::{
    FrameUniforms, GpuInstancedBatch, GpuLiquidBuffer, GpuPartBuffer, OffscreenTarget,
    PartUniforms, compute_render_key, draw_instanced_range, write_part_uniform_if_dirty,
};
use egui_wgpu::wgpu;
use egui_wgpu::wgpu::util::DeviceExt;
use glam::{Mat4, Vec3};
use pipelines::{
    CAD_WGSL, ClipClass, CutInstancedPipelines, OFFSCREEN_COLOR_FORMAT, OFFSCREEN_DEPTH_FORMAT,
    STENCIL_BASE, SolidPassKind, classify_aabb_vs_planes, create_cut_instanced_pipelines,
    create_section_cap_pipeline, create_section_count_pipeline, create_solid_pipeline,
    create_stencil_reset_pipeline, estimate_aabb_screen_span_px, estimate_px_diameter,
    frustum_intersects_aabb, hash_clip_planes, msaa_state, offset_aabb,
};
use pv_geom::{InstanceRaw, MeshVertex};
use pv_kernel::EvaluatedScene;
use pv_model::{NodeId, WorkMode};
use pv_viewport::{
    DisplayMode, ViewportState, apply_clash_highlight_level, apply_isolate_visual,
    build_liquid_level_mesh, hatch, is_gasket_render_part, part_clash_edge_rgba_level,
    resolve_part_rgba,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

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

/// 驻留于 `egui_wgpu::CallbackResources` 的工业 CAD GPU 渲染引擎
pub struct GpuCadResources {
    sample_count: u32,
    bg_pipeline: wgpu::RenderPipeline,
    solid_opaque_pipeline: wgpu::RenderPipeline,
    solid_uncut_pipeline: wgpu::RenderPipeline,
    solid_alpha_front_cull_pipeline: wgpu::RenderPipeline,
    solid_alpha_back_cull_pipeline: wgpu::RenderPipeline,
    hidden_depth_pipeline: wgpu::RenderPipeline,
    instanced_pipeline: wgpu::RenderPipeline,
    instanced_uncut_pipeline: wgpu::RenderPipeline,
    instanced_alpha_front_cull_pipeline: wgpu::RenderPipeline,
    instanced_alpha_back_cull_pipeline: wgpu::RenderPipeline,
    cut_solid_count: wgpu::RenderPipeline,
    cut_instanced: CutInstancedPipelines,
    section_cap_color_pipeline: wgpu::RenderPipeline,
    stencil_reset_pipeline: wgpu::RenderPipeline,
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
    /// 捕获到 wgpu OutOfMemory 时自动降级离屏分辨率上限（对标 SolidCraft #5486 零 panic 容错）
    oom_downgraded: Arc<AtomicBool>,
}

impl GpuCadResources {
    /// 依据适配器纹理能力自动启用 4× MSAA 并初始化离屏 3D CAD 管线（无 4× 时优雅回退 1×）
    #[must_use]
    pub fn new_with_adapter(
        adapter: &wgpu::Adapter,
        device: &wgpu::Device,
        egui_target_format: wgpu::TextureFormat,
    ) -> Self {
        let supports_4x = [OFFSCREEN_COLOR_FORMAT, OFFSCREEN_DEPTH_FORMAT]
            .iter()
            .all(|fmt| {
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
        let oom_downgraded = Arc::new(AtomicBool::new(false));
        let oom_flag = Arc::clone(&oom_downgraded);
        device.on_uncaptured_error(Arc::new(move |err: wgpu::Error| {
            if matches!(err, wgpu::Error::OutOfMemory { .. }) {
                oom_flag.store(true, Ordering::Relaxed);
            }
            let _ = std::io::Write::write_fmt(
                &mut std::io::stderr(),
                format_args!("[pv-viewport-gpu] wgpu uncaptured error: {err}\n"),
            );
        }));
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
            section_bounds: [0.0, 0.0, 0.0, 2000.0],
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
        let solid_uncut_pipeline = create_solid_pipeline(
            device,
            &shader,
            &cad_layout,
            mesh_vbuf_layout.clone(),
            SolidPassKind::UncutOpaque,
            sample_count,
        );
        let solid_alpha_front_cull_pipeline = create_solid_pipeline(
            device,
            &shader,
            &cad_layout,
            mesh_vbuf_layout.clone(),
            SolidPassKind::AlphaFrontCull,
            sample_count,
        );
        let solid_alpha_back_cull_pipeline = create_solid_pipeline(
            device,
            &shader,
            &cad_layout,
            mesh_vbuf_layout.clone(),
            SolidPassKind::AlphaBackCull,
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

        let instanced_depth_bias = wgpu::DepthBiasState {
            constant: 2,
            slope_scale: 1.0,
            clamp: 0.0,
        };
        let create_inst_opaque = |label: &str, fs_entry: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&cad_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_instanced"),
                    compilation_options: Default::default(),
                    buffers: &[
                        Some(mesh_vbuf_layout.clone()),
                        Some(instance_vbuf_layout.clone()),
                    ],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs_entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: OFFSCREEN_COLOR_FORMAT,
                        blend: None,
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
                    bias: instanced_depth_bias,
                }),
                multisample: msaa_state(sample_count),
                multiview_mask: None,
                cache: None,
            })
        };
        let instanced_pipeline = create_inst_opaque("instanced_pipeline", "fs_instanced_opaque");
        let instanced_uncut_pipeline =
            create_inst_opaque("instanced_uncut_pipeline", "fs_instanced_uncut");
        let create_inst_alpha = |label: &str, cull_face: wgpu::Face| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&cad_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_instanced"),
                    compilation_options: Default::default(),
                    buffers: &[
                        Some(mesh_vbuf_layout.clone()),
                        Some(instance_vbuf_layout.clone()),
                    ],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_instanced_opaque"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: OFFSCREEN_COLOR_FORMAT,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: Some(cull_face),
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
            })
        };
        let instanced_alpha_front_cull_pipeline =
            create_inst_alpha("instanced_alpha_front_cull_pipeline", wgpu::Face::Front);
        let instanced_alpha_back_cull_pipeline =
            create_inst_alpha("instanced_alpha_back_cull_pipeline", wgpu::Face::Back);

        let cut_solid_count = create_section_count_pipeline(
            device,
            &shader,
            &cad_layout,
            std::slice::from_ref(&mesh_vbuf_layout),
            "vs_solid",
            "solid",
            sample_count,
        );
        let cut_instanced = create_cut_instanced_pipelines(
            device,
            &shader,
            &cad_layout,
            &[mesh_vbuf_layout, instance_vbuf_layout],
            sample_count,
        );
        let section_cap_color_pipeline =
            create_section_cap_pipeline(device, &shader, &cad_layout, sample_count);
        let stencil_reset_pipeline =
            create_stencil_reset_pipeline(device, &shader, &bg_layout, sample_count);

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
            solid_uncut_pipeline,
            solid_alpha_front_cull_pipeline,
            solid_alpha_back_cull_pipeline,
            hidden_depth_pipeline,
            instanced_pipeline,
            instanced_uncut_pipeline,
            instanced_alpha_front_cull_pipeline,
            instanced_alpha_back_cull_pipeline,
            cut_solid_count,
            cut_instanced,
            section_cap_color_pipeline,
            stencil_reset_pipeline,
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
            oom_downgraded,
        }
    }

    /// 读取最近一帧的 GPU 渲染统计（DrawCall / 实例化管数 / 缓冲重建次数）
    #[must_use]
    pub const fn last_frame_stats(&self) -> GpuFrameStats {
        self.last_stats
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
        let persp_flag = if vp_state.camera.orthographic {
            0.0
        } else {
            1.0
        };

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

        let scene_center = scene.total_aabb.center();
        let scene_span = scene.total_aabb.diagonal().max(1000.0)
            * (1.0 + vp_state.explode_factor.abs() + vp_state.bundle_pull_factor.abs());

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
                if vp_state.background.gradient {
                    1.0
                } else {
                    0.0
                },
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
                if vp_state.show_section_hatch {
                    1.0
                } else {
                    0.0
                },
                sil_flag,
            ],
            viewport_px: [target.size[0] as f32, target.size[1] as f32, ppp, 0.0],
            section_bounds: [scene_center.x, scene_center.y, scene_center.z, scene_span],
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
        let planes_hash = hash_clip_planes(active_planes);
        let allow_edge_cull = !draw_wireframe_only && !draw_hidden_line;

        // 同步各构件 Uniform（视锥剔除 + 亚像素剔除 + 剖切三分剪枝 + 增量脏写入）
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
                    part.draw_edges = false;
                    continue;
                }
                let is_important = selected == Some(part.node_id)
                    || (vp_state.highlight_clashes && part.clash_level > 0);
                let screen_px =
                    estimate_aabb_screen_span_px(&view_proj, &shifted_aabb, target.size);
                if allow_edge_cull && !is_important && screen_px < 1.2 * ppp {
                    part.visible = false;
                    part.draw_edges = false;
                    continue;
                }
                part.draw_edges = !allow_edge_cull || is_important || screen_px >= 7.0 * ppp;

                let base_rgba = resolve_part_rgba(
                    part.base_rgba,
                    part.is_shell,
                    part.node_id,
                    selected,
                    work_mode,
                    part.mfg_stage,
                    vp_state.display_mode,
                );
                let rgba = apply_clash_highlight_level(
                    base_rgba,
                    part.clash_level,
                    vp_state.highlight_clashes,
                );
                let Some(rgba) = apply_isolate_visual(rgba, part.node_id, &vp_state.isolate) else {
                    part.visible = false;
                    part.draw_edges = false;
                    continue;
                };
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
            if clip_class == ClipClass::Culled
                || !frustum_intersects_aabb(&view_proj, &shifted_aabb)
            {
                batch.visible = false;
                continue;
            }
            batch.use_lod = batch.lod_vbuf.is_some()
                && estimate_px_diameter(
                    &view_proj,
                    &shifted_aabb,
                    cam_right,
                    batch.unit_radius_mm,
                    target.size,
                ) < 5.0 * ppp;

            // 只要开启剖切且批次跨越剖面，无论是否封口与是否半透明，均按实例级三分重排剔除 Culled 实例
            if !active_planes.is_empty() && clip_class == ClipClass::Straddling {
                let offset_bits = [offset.x.to_bits(), offset.y.to_bits(), offset.z.to_bits()];
                let key = (planes_hash, offset_bits);
                if batch.section_key != Some(key) {
                    let world_aabbs = batch.raw_instances.world_aabbs(&batch.unit_aabb);
                    let mut uncut_list: Vec<InstanceRaw> =
                        Vec::with_capacity(batch.raw_instances.len());
                    let mut straddling_list: Vec<InstanceRaw> = Vec::new();
                    for (inst, wb) in batch.raw_instances.iter().zip(world_aabbs.iter()) {
                        let shifted = offset_aabb(wb, offset);
                        match classify_aabb_vs_planes(&shifted, active_planes) {
                            ClipClass::Uncut => uncut_list.push(*inst),
                            ClipClass::Straddling => straddling_list.push(*inst),
                            ClipClass::Culled => {}
                        }
                    }
                    let uncut_cnt = uncut_list.len() as u32;
                    let straddling_cnt = straddling_list.len() as u32;
                    uncut_list.extend_from_slice(&straddling_list);
                    if !uncut_list.is_empty() {
                        if batch.section_inst_buf.is_none()
                            || batch.section_inst_cap < uncut_list.len()
                        {
                            let cap_elems = uncut_list.len().max(batch.raw_instances.len());
                            let buf = device.create_buffer(&wgpu::BufferDescriptor {
                                label: Some("section_inst_buf"),
                                size: (cap_elems * size_of::<InstanceRaw>()) as u64,
                                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                                mapped_at_creation: false,
                            });
                            queue.write_buffer(&buf, 0, bytemuck::cast_slice(&uncut_list));
                            batch.section_inst_buf = Some(buf);
                            batch.section_inst_cap = cap_elems;
                        } else if let Some(buf) = &batch.section_inst_buf {
                            queue.write_buffer(buf, 0, bytemuck::cast_slice(&uncut_list));
                        }
                    }
                    batch.section_uncut_count = uncut_cnt;
                    batch.section_straddling_count = straddling_cnt;
                    batch.section_key = Some(key);
                }
                if batch.section_uncut_count == 0 && batch.section_straddling_count == 0 {
                    batch.visible = false;
                    continue;
                }
            }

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
            let tint = apply_clash_highlight_level(
                base_tint,
                batch.clash_level,
                vp_state.highlight_clashes,
            );
            let Some(tint) = apply_isolate_visual(tint, batch.node_id, &vp_state.isolate) else {
                batch.visible = false;
                continue;
            };
            let is_trans = tint[3] < 0.96;
            batch.is_transparent = is_trans;
            let p_uni = PartUniforms {
                explode_offset: [offset.x, offset.y, offset.z, 0.0],
                color: tint,
                edge_color: [0.10, 0.13, 0.18, 0.85],
                meta: [
                    f32::from(batch.hatch_index),
                    if is_trans { 0.0 } else { 1.0 },
                    0.0,
                    0.0,
                ],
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
                    local_aabb: liq.compute_aabb(),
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
            // Pass A: 全量不透明留存几何表面（完全未跨面几何走无 discard 的 Early-Z 管线）
            pass.set_bind_group(0, &self.frame_bg, &[]);

            let mut cur_inst_pipe: Option<bool> = None; // false=uncut, true=clip
            for batch in self
                .cached_instanced
                .iter()
                .filter(|b| b.visible && !b.is_transparent)
            {
                if !sectioned || batch.clip_class == ClipClass::Uncut {
                    if cur_inst_pipe != Some(false) {
                        pass.set_pipeline(&self.instanced_uncut_pipeline);
                        cur_inst_pipe = Some(false);
                    }
                    draw_instanced_range(&mut pass, batch, false, 0..batch.instance_count);
                    draw_calls += 1;
                    instanced_tubes = instanced_tubes.saturating_add(batch.instance_count);
                } else if batch.clip_class == ClipClass::Straddling {
                    if batch.section_inst_buf.is_some() {
                        if batch.section_uncut_count > 0 {
                            if cur_inst_pipe != Some(false) {
                                pass.set_pipeline(&self.instanced_uncut_pipeline);
                                cur_inst_pipe = Some(false);
                            }
                            draw_instanced_range(
                                &mut pass,
                                batch,
                                true,
                                0..batch.section_uncut_count,
                            );
                            draw_calls += 1;
                            instanced_tubes =
                                instanced_tubes.saturating_add(batch.section_uncut_count);
                        }
                        if batch.section_straddling_count > 0 {
                            if cur_inst_pipe != Some(true) {
                                pass.set_pipeline(&self.instanced_pipeline);
                                cur_inst_pipe = Some(true);
                            }
                            let start = batch.section_uncut_count;
                            let end = start + batch.section_straddling_count;
                            draw_instanced_range(&mut pass, batch, true, start..end);
                            draw_calls += 1;
                            instanced_tubes =
                                instanced_tubes.saturating_add(batch.section_straddling_count);
                        }
                    } else {
                        if cur_inst_pipe != Some(true) {
                            pass.set_pipeline(&self.instanced_pipeline);
                            cur_inst_pipe = Some(true);
                        }
                        draw_instanced_range(&mut pass, batch, false, 0..batch.instance_count);
                        draw_calls += 1;
                        instanced_tubes = instanced_tubes.saturating_add(batch.instance_count);
                    }
                }
            }

            let mut cur_solid_pipe: Option<bool> = None; // false=uncut, true=clip
            for part in self
                .cached_parts
                .iter()
                .filter(|p| p.visible && !p.is_transparent)
            {
                let need_clip = sectioned && part.clip_class == ClipClass::Straddling;
                if cur_solid_pipe != Some(need_clip) {
                    pass.set_pipeline(if need_clip {
                        &self.solid_opaque_pipeline
                    } else {
                        &self.solid_uncut_pipeline
                    });
                    cur_solid_pipe = Some(need_clip);
                }
                pass.set_bind_group(1, &part.part_bg, &[]);
                pass.set_vertex_buffer(0, part.vbuf.slice(..));
                pass.set_index_buffer(part.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..part.index_count, 0, 0..1);
                draw_calls += 1;
            }

            // Pass B: 实心剖切独立封口（各批/各闭合零件独立 Count -> 只读 Stencil 多平面深度竞争封口 -> 全屏归位 Stencil=128）
            if use_section_cap {
                pass.set_stencil_reference(STENCIL_BASE);

                // Pass B-1: 闭合实例化批（保留各自 inst_color 彩色，并以精确切面 frag_depth 与 Stencil 归位收口）
                for batch in self.cached_instanced.iter().filter(|b| {
                    b.visible
                        && !b.is_transparent
                        && b.is_closed_solid
                        && b.clip_class == ClipClass::Straddling
                        && b.section_straddling_count > 0
                }) {
                    let start = batch.section_uncut_count;
                    let end = start + batch.section_straddling_count;
                    pass.set_pipeline(&self.cut_instanced.count);
                    draw_instanced_range(&mut pass, batch, true, start..end);
                    draw_calls += 1;

                    pass.set_pipeline(&self.cut_instanced.fill);
                    draw_instanced_range(&mut pass, batch, true, start..end);
                    draw_calls += 1;

                    pass.set_pipeline(&self.stencil_reset_pipeline);
                    pass.draw(0..3, 0..1);
                    draw_calls += 1;
                }

                // Pass B-2: 闭合非实例化零件（外筒主壳体优先，内衬/内部管板/接管随后，多剖平面自然 Z-Buffer 竞争且零 Stencil 串扰）
                for shell_pass in [true, false] {
                    for part in self.cached_parts.iter().filter(|p| {
                        p.visible
                            && !p.is_transparent
                            && p.is_closed_solid
                            && p.clip_class == ClipClass::Straddling
                            && p.is_shell == shell_pass
                    }) {
                        pass.set_pipeline(&self.cut_solid_count);
                        pass.set_bind_group(1, &part.part_bg, &[]);
                        pass.set_vertex_buffer(0, part.vbuf.slice(..));
                        pass.set_index_buffer(part.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..part.index_count, 0, 0..1);
                        draw_calls += 1;

                        pass.set_pipeline(&self.section_cap_color_pipeline);
                        pass.set_bind_group(1, &part.part_bg, &[]);
                        pass.draw(0..(clip_count * 6) as u32, 0..1);
                        draw_calls += 1;

                        pass.set_pipeline(&self.stencil_reset_pipeline);
                        pass.draw(0..3, 0..1);
                        draw_calls += 1;
                    }
                }
            }

            // Pass 4: 半透明壳体（XrayShell / 幽灵隔离态）、幽灵态实例化批次与三维液位水柱
            // 统一按视距降序排序（由远及近），按「背面 → 正面」双 Pass 绘制以保证内外表面混合顺序正确
            enum TransparentEntry<'a> {
                Part(&'a GpuPartBuffer),
                Instanced(&'a GpuInstancedBatch),
                Liquid(&'a GpuLiquidBuffer),
            }
            let mut trans_items: Vec<(f32, TransparentEntry<'_>)> = Vec::new();
            for part in self
                .cached_parts
                .iter()
                .filter(|p| p.visible && p.is_transparent)
            {
                let offset = part.explode_offset_mm
                    * vp_state.effective_explode_for_stage(part.assembly_stage)
                    + part.bundle_pull_offset_mm * vp_state.effective_bundle_pull();
                let center = part.local_aabb.center() + offset;
                trans_items.push((
                    (center - eye).length_squared(),
                    TransparentEntry::Part(part),
                ));
            }
            for batch in self
                .cached_instanced
                .iter()
                .filter(|b| b.visible && b.is_transparent)
            {
                let exp_factor = if batch.is_fastener {
                    vp_state.effective_explode_for_stage(batch.assembly_stage)
                } else {
                    vp_state.effective_explode_for_stage(1)
                };
                let offset = batch.explode_offset_mm * exp_factor
                    + batch.bundle_pull_offset_mm * vp_state.effective_bundle_pull();
                let center = batch.local_aabb.center() + offset;
                trans_items.push((
                    (center - eye).length_squared(),
                    TransparentEntry::Instanced(batch),
                ));
            }
            if let Some(liq) = &self.cached_liquid
                && liq.index_count > 0
            {
                let center = liq.local_aabb.center();
                trans_items.push((
                    (center - eye).length_squared(),
                    TransparentEntry::Liquid(liq),
                ));
            }
            trans_items.sort_by(|a, b| b.0.total_cmp(&a.0));

            if !trans_items.is_empty() {
                pass.set_bind_group(0, &self.frame_bg, &[]);
                for (_, item) in trans_items {
                    match item {
                        TransparentEntry::Part(part) => {
                            pass.set_bind_group(1, &part.part_bg, &[]);
                            pass.set_vertex_buffer(0, part.vbuf.slice(..));
                            pass.set_index_buffer(part.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                            for pipe in [
                                &self.solid_alpha_front_cull_pipeline,
                                &self.solid_alpha_back_cull_pipeline,
                            ] {
                                pass.set_pipeline(pipe);
                                pass.draw_indexed(0..part.index_count, 0, 0..1);
                                draw_calls += 1;
                            }
                        }
                        TransparentEntry::Liquid(liq) => {
                            pass.set_bind_group(1, &liq.part_bg, &[]);
                            pass.set_vertex_buffer(0, liq.vbuf.slice(..));
                            pass.set_index_buffer(liq.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                            for pipe in [
                                &self.solid_alpha_front_cull_pipeline,
                                &self.solid_alpha_back_cull_pipeline,
                            ] {
                                pass.set_pipeline(pipe);
                                pass.draw_indexed(0..liq.index_count, 0, 0..1);
                                draw_calls += 1;
                            }
                        }
                        TransparentEntry::Instanced(batch) => {
                            let use_section = !active_planes.is_empty()
                                && batch.clip_class == ClipClass::Straddling
                                && batch.section_inst_buf.is_some();
                            let count = if use_section {
                                batch.section_uncut_count + batch.section_straddling_count
                            } else {
                                batch.instance_count
                            };
                            for (idx, pipe) in [
                                &self.instanced_alpha_front_cull_pipeline,
                                &self.instanced_alpha_back_cull_pipeline,
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                pass.set_pipeline(pipe);
                                draw_instanced_range(&mut pass, batch, use_section, 0..count);
                                draw_calls += 1;
                                if idx == 1 {
                                    instanced_tubes = instanced_tubes.saturating_add(count);
                                }
                            }
                        }
                    }
                }
            }
        }

        // Pass 5: CAD 工程轮廓抗锯齿宽线
        if draw_edges {
            let has_part_edges = self.cached_parts.iter().any(|p| {
                p.visible && p.draw_edges && p.edge_vbuf.is_some() && p.edge_vertex_count >= 2
            });
            let has_liq_edges = self
                .cached_liquid
                .as_ref()
                .is_some_and(|liq| liq.edge_vbuf.is_some() && liq.edge_vertex_count >= 2);
            if has_part_edges || has_liq_edges {
                pass.set_pipeline(&self.edge_pipeline);
                pass.set_bind_group(0, &self.frame_bg, &[]);
                for part in self
                    .cached_parts
                    .iter()
                    .filter(|p| p.visible && p.draw_edges)
                {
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
        }

        drop(pass);
        self.last_render_key = Some(render_key);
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
