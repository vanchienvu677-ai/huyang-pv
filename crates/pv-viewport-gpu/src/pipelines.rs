//! GPU 渲染管线工厂、视锥/剖平面空间裁剪与实例化 LOD 网格生成

use egui_wgpu::wgpu;
use egui_wgpu::wgpu::util::DeviceExt;
use glam::{Mat4, Vec3, Vec4};
use pv_geom::{Aabb, InstanceRaw, MeshVertex};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

pub(super) const OFFSCREEN_COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub(super) const OFFSCREEN_DEPTH_FORMAT: wgpu::TextureFormat =
    wgpu::TextureFormat::Depth24PlusStencil8;

/// Stencil 交叉计数起始基准（半值 128：背面进入 +1，正面离开 -1，最终 > 128 表示位于闭合实体内部）
pub(super) const STENCIL_BASE: u32 = 128;

pub(super) const CAD_WGSL: &str = include_str!("shaders/cad.wgsl");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ClipClass {
    Culled,
    Uncut,
    Straddling,
}

/// Stencil 实心剖切计数-封口渲染管线组（实例化彩色批专用）
pub(super) struct CutInstancedPipelines {
    pub(super) count: wgpu::RenderPipeline,
    pub(super) fill: wgpu::RenderPipeline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SolidPassKind {
    Opaque,
    UncutOpaque,
    AlphaFrontCull,
    AlphaBackCull,
    HiddenDepthOnly,
}

#[must_use]
pub(super) fn msaa_state(sample_count: u32) -> wgpu::MultisampleState {
    wgpu::MultisampleState {
        count: sample_count.max(1),
        mask: !0,
        alpha_to_coverage_enabled: false,
    }
}

pub(super) fn create_solid_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    vbuf_layout: wgpu::VertexBufferLayout<'_>,
    kind: SolidPassKind,
    sample_count: u32,
) -> wgpu::RenderPipeline {
    let (label, fs_entry, blend, write_mask, depth_write, cull_mode, bias) = match kind {
        SolidPassKind::Opaque => (
            "solid_opaque_pipeline",
            "fs_solid",
            None,
            wgpu::ColorWrites::ALL,
            true,
            None,
            wgpu::DepthBiasState {
                constant: 2,
                slope_scale: 1.0,
                clamp: 0.0,
            },
        ),
        SolidPassKind::UncutOpaque => (
            "solid_uncut_pipeline",
            "fs_solid_uncut",
            None,
            wgpu::ColorWrites::ALL,
            true,
            None,
            wgpu::DepthBiasState {
                constant: 2,
                slope_scale: 1.0,
                clamp: 0.0,
            },
        ),
        SolidPassKind::AlphaFrontCull => (
            "solid_alpha_front_cull_pipeline",
            "fs_solid",
            Some(wgpu::BlendState::ALPHA_BLENDING),
            wgpu::ColorWrites::ALL,
            false,
            Some(wgpu::Face::Front),
            wgpu::DepthBiasState::default(),
        ),
        SolidPassKind::AlphaBackCull => (
            "solid_alpha_back_cull_pipeline",
            "fs_solid",
            Some(wgpu::BlendState::ALPHA_BLENDING),
            wgpu::ColorWrites::ALL,
            false,
            Some(wgpu::Face::Back),
            wgpu::DepthBiasState::default(),
        ),
        SolidPassKind::HiddenDepthOnly => (
            "hidden_depth_pipeline",
            "fs_solid",
            None,
            wgpu::ColorWrites::empty(),
            true,
            None,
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
            entry_point: Some(fs_entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: OFFSCREEN_COLOR_FORMAT,
                blend,
                write_mask,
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
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias,
        }),
        multisample: msaa_state(sample_count),
        multiview_mask: None,
        cache: None,
    })
}

pub(super) fn create_section_count_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    buffers: &[wgpu::VertexBufferLayout<'_>],
    vs_entry: &str,
    tag: &str,
    sample_count: u32,
) -> wgpu::RenderPipeline {
    use wgpu::CompareFunction::Always;
    use wgpu::StencilOperation::{DecrementWrap, IncrementWrap, Keep};

    let buf_refs: Vec<Option<wgpu::VertexBufferLayout<'_>>> =
        buffers.iter().cloned().map(Some).collect();
    let label = format!("cut_{tag}_count");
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
            entry_point: Some("fs_section_count"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: OFFSCREEN_COLOR_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::empty(),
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
            depth_compare: Some(Always),
            stencil: wgpu::StencilState {
                front: wgpu::StencilFaceState {
                    compare: Always,
                    fail_op: Keep,
                    depth_fail_op: Keep,
                    pass_op: DecrementWrap,
                },
                back: wgpu::StencilFaceState {
                    compare: Always,
                    fail_op: Keep,
                    depth_fail_op: Keep,
                    pass_op: IncrementWrap,
                },
                read_mask: 0xff,
                write_mask: 0xff,
            },
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: msaa_state(sample_count),
        multiview_mask: None,
        cache: None,
    })
}

pub(super) fn create_cut_instanced_pipelines(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    buffers: &[wgpu::VertexBufferLayout<'_>],
    sample_count: u32,
) -> CutInstancedPipelines {
    use wgpu::CompareFunction::{Less, LessEqual};
    use wgpu::StencilOperation::Keep;

    let count = create_section_count_pipeline(
        device,
        shader,
        layout,
        buffers,
        "vs_instanced",
        "instanced",
        sample_count,
    );
    let buf_refs: Vec<Option<wgpu::VertexBufferLayout<'_>>> =
        buffers.iter().cloned().map(Some).collect();
    let inside_face = wgpu::StencilFaceState {
        compare: Less,
        fail_op: Keep,
        depth_fail_op: Keep,
        pass_op: Keep,
    };
    let fill = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("cut_instanced_fill"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_instanced"),
            compilation_options: Default::default(),
            buffers: &buf_refs,
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_section_fill"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: OFFSCREEN_COLOR_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: Some(wgpu::Face::Front),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: OFFSCREEN_DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(LessEqual),
            stencil: wgpu::StencilState {
                front: inside_face,
                back: inside_face,
                read_mask: 0xff,
                write_mask: 0,
            },
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: msaa_state(sample_count),
        multiview_mask: None,
        cache: None,
    });
    CutInstancedPipelines { count, fill }
}

/// 创建有限大剖切面 Quad 管线：仅读取 `Stencil > STENCIL_BASE` 封口而不改写 Stencil，让多剖平面直接通过硬件 Z-Buffer 竞争胜出
pub(super) fn create_section_cap_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    sample_count: u32,
) -> wgpu::RenderPipeline {
    let cap_stencil_face = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Less,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: wgpu::StencilOperation::Keep,
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("section_cap_color_pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_section_cap_quad"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_section_cap_quad_color"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: OFFSCREEN_COLOR_FORMAT,
                blend: None,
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
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState {
                front: cap_stencil_face,
                back: cap_stencil_face,
                read_mask: 0xff,
                write_mask: 0,
            },
            // 轻微负 bias 与外壳正向 +2 bias 错开，彻底消除交界 z-fighting 与外壳 clip_slack 穿刺
            bias: wgpu::DepthBiasState {
                constant: -2,
                slope_scale: -1.0,
                clamp: 0.0,
            },
        }),
        multisample: msaa_state(sample_count),
        multiview_mask: None,
        cache: None,
    })
}

/// 全屏 Stencil 归位管线：仅将非 `STENCIL_BASE` 像素无条件还原为 `STENCIL_BASE`，彻底消除多平面竞争与零件间模板泄漏
pub(super) fn create_stencil_reset_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    sample_count: u32,
) -> wgpu::RenderPipeline {
    let reset_face = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::NotEqual,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: wgpu::StencilOperation::Replace,
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("stencil_reset_pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_bg"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_stencil_reset"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: OFFSCREEN_COLOR_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::empty(),
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: OFFSCREEN_DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState {
                front: reset_face,
                back: reset_face,
                read_mask: 0xff,
                write_mask: 0xff,
            },
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: msaa_state(sample_count),
        multiview_mask: None,
        cache: None,
    })
}

#[must_use]
pub(super) fn hash_clip_planes(planes: &[[f32; 4]]) -> u64 {
    let mut h = DefaultHasher::new();
    planes.len().hash(&mut h);
    for eq in planes {
        for v in eq {
            let bits = if *v == 0.0 { 0u32 } else { v.to_bits() };
            bits.hash(&mut h);
        }
    }
    h.finish()
}

#[must_use]
pub(super) fn offset_aabb(aabb: &Aabb, offset: Vec3) -> Aabb {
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
pub(super) fn frustum_intersects_aabb(vp: &Mat4, aabb: &Aabb) -> bool {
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

/// 快速估算零件 AABB 投影在屏幕上的外接跨度（物理像素，用于远景亚像素级微零件及边线剔除）
#[must_use]
pub(super) fn estimate_aabb_screen_span_px(vp: &Mat4, aabb: &Aabb, size: [u32; 2]) -> f32 {
    if !aabb.is_valid() {
        return f32::MAX;
    }
    let lo = aabb.min;
    let hi = aabb.max;
    let corners = [
        Vec4::new(lo[0], lo[1], lo[2], 1.0),
        Vec4::new(hi[0], lo[1], lo[2], 1.0),
        Vec4::new(lo[0], hi[1], lo[2], 1.0),
        Vec4::new(hi[0], hi[1], lo[2], 1.0),
        Vec4::new(lo[0], lo[1], hi[2], 1.0),
        Vec4::new(hi[0], lo[1], hi[2], 1.0),
        Vec4::new(lo[0], hi[1], hi[2], 1.0),
        Vec4::new(hi[0], hi[1], hi[2], 1.0),
    ];
    let mut sx_min = f32::INFINITY;
    let mut sx_max = f32::NEG_INFINITY;
    let mut sy_min = f32::INFINITY;
    let mut sy_max = f32::NEG_INFINITY;
    let half_w = size[0] as f32 * 0.5;
    let half_h = size[1] as f32 * 0.5;
    for corner in corners {
        let c = *vp * corner;
        if !c.is_finite() || c.w <= 1e-4 {
            return f32::MAX;
        }
        let sx = (c.x / c.w) * half_w;
        let sy = (c.y / c.w) * half_h;
        sx_min = sx_min.min(sx);
        sx_max = sx_max.max(sx);
        sy_min = sy_min.min(sy);
        sy_max = sy_max.max(sy);
    }
    (sx_max - sx_min).max(sy_max - sy_min)
}

/// 将 AABB 按激活剖切面三分：`Culled`（全被裁掉）、`Uncut`（完全保留）、`Straddling`（跨越剖面）
#[must_use]
pub(super) fn classify_aabb_vs_planes(aabb: &Aabb, planes: &[[f32; 4]]) -> ClipClass {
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
pub(super) fn estimate_px_diameter(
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
pub(super) fn build_instanced_lod_mesh(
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
pub(super) fn build_instanced_lod_buffers(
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
    (
        Some(lv),
        Some(li),
        lod_indices.len() as u32,
        world_radius_mm,
    )
}
