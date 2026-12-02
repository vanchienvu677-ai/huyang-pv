//! GPU 场景缓冲同步（按单调 `uid` 零 ABA 增量池化）、离屏靶重建与帧渲染指纹

use crate::GpuCadResources;
use crate::pipelines::{
    ClipClass, OFFSCREEN_COLOR_FORMAT, OFFSCREEN_DEPTH_FORMAT, build_instanced_lod_buffers,
};
use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu;
use egui_wgpu::wgpu::util::DeviceExt;
use glam::Vec3;
use pv_geom::{Aabb, SharedInstances, SharedMesh};
use pv_kernel::EvaluatedScene;
use pv_model::{MfgStage, NodeId, WorkMode};
use pv_viewport::{ViewportState, collect_clash_sets, hatch, part_clash_level};
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::atomic::Ordering;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(super) struct FrameUniforms {
    pub(super) view_proj: [[f32; 4]; 4],
    pub(super) camera_pos: [f32; 4], // xyz = eye, w = 1 透视 / 0 正交
    pub(super) look_dir: [f32; 4], // xyz = 相机正前方视线单位向量（供正交投影与轮廓边）, w = ortho_span
    pub(super) clip_planes: [[f32; 4]; 6],
    pub(super) plane_hatch: [[f32; 4]; 6],
    pub(super) hatch_tints: [[f32; 4]; 4],
    pub(super) bg_top: [f32; 4],
    pub(super) bg_bottom: [f32; 4],
    pub(super) flags: [f32; 4], // x = clip_count, y = cap_enable, z = hatch_enable, w = silhouette_enable
    pub(super) viewport_px: [f32; 4], // x = width_px, y = height_px, z = pixels_per_point, w = unused
    pub(super) section_bounds: [f32; 4], // xyz = 场景中心, w = 剖切 Quad 半包络半径
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(super) struct PartUniforms {
    pub(super) explode_offset: [f32; 4],
    pub(super) color: [f32; 4],
    pub(super) edge_color: [f32; 4],
    pub(super) meta: [f32; 4], // x = hatch_index (0..6), y = is_solid_closed (0/1)
}

pub(super) struct GpuPartBuffer {
    pub(super) mesh_uid: u64,
    pub(super) scene_part_index: usize,
    pub(super) node_id: NodeId,
    pub(super) clash_level: u8,
    pub(super) hatch_index: u8,
    pub(super) visible: bool,
    pub(super) draw_edges: bool,
    pub(super) clip_class: ClipClass,
    pub(super) is_shell: bool,
    pub(super) assembly_stage: u8,
    pub(super) local_aabb: Aabb,
    pub(super) base_rgba: [f32; 4],
    pub(super) mfg_stage: MfgStage,
    pub(super) explode_offset_mm: Vec3,
    pub(super) bundle_pull_offset_mm: Vec3,
    pub(super) vbuf: wgpu::Buffer,
    pub(super) ibuf: wgpu::Buffer,
    pub(super) index_count: u32,
    pub(super) edge_vbuf: Option<wgpu::Buffer>,
    pub(super) edge_vertex_count: u32,
    pub(super) part_ubuf: wgpu::Buffer,
    pub(super) part_bg: wgpu::BindGroup,
    pub(super) last_uniform: Option<[u8; size_of::<PartUniforms>()]>,
    pub(super) is_transparent: bool,
    /// 闭合实体水密性标记：仅闭合实体参与 Stencil 实心剖切封口，开口薄片跳过以防模板泄漏
    pub(super) is_closed_solid: bool,
}

pub(super) struct GpuInstancedBatch {
    pub(super) unit_mesh_uid: u64,
    pub(super) instances_uid: u64,
    pub(super) raw_instances: SharedInstances,
    pub(super) unit_aabb: Aabb,
    pub(super) scene_batch_index: usize,
    pub(super) node_id: NodeId,
    pub(super) clash_level: u8,
    pub(super) hatch_index: u8,
    pub(super) is_fastener: bool,
    pub(super) assembly_stage: u8,
    pub(super) local_aabb: Aabb,
    pub(super) visible: bool,
    pub(super) clip_class: ClipClass,
    pub(super) mfg_stage: MfgStage,
    pub(super) explode_offset_mm: Vec3,
    pub(super) bundle_pull_offset_mm: Vec3,
    pub(super) vbuf: wgpu::Buffer,
    pub(super) ibuf: wgpu::Buffer,
    pub(super) index_count: u32,
    pub(super) lod_vbuf: Option<wgpu::Buffer>,
    pub(super) lod_ibuf: Option<wgpu::Buffer>,
    pub(super) lod_index_count: u32,
    pub(super) unit_radius_mm: f32,
    pub(super) use_lod: bool,
    pub(super) inst_buf: wgpu::Buffer,
    pub(super) instance_count: u32,
    /// 开启剖切时按实例包围盒重排缓存：`[0..uncut)` 进 Pass 2E，`[uncut..uncut+straddling)` 进 4-Pass Cut，Culled 彻底丢弃
    pub(super) section_key: Option<(u64, [u32; 3])>,
    pub(super) section_inst_buf: Option<wgpu::Buffer>,
    pub(super) section_inst_cap: usize,
    pub(super) section_uncut_count: u32,
    pub(super) section_straddling_count: u32,
    pub(super) part_ubuf: wgpu::Buffer,
    pub(super) part_bg: wgpu::BindGroup,
    pub(super) last_uniform: Option<[u8; size_of::<PartUniforms>()]>,
    pub(super) is_transparent: bool,
    /// 实例化单元网格闭合水密性：非水密批禁止进入 Stencil Count 防止模板泄漏
    pub(super) is_closed_solid: bool,
}

pub(super) struct GpuLiquidBuffer {
    pub(super) revision: u64,
    pub(super) level_q: u32,
    pub(super) local_aabb: Aabb,
    pub(super) vbuf: wgpu::Buffer,
    pub(super) ibuf: wgpu::Buffer,
    pub(super) index_count: u32,
    pub(super) edge_vbuf: Option<wgpu::Buffer>,
    pub(super) edge_vertex_count: u32,
    pub(super) part_bg: wgpu::BindGroup,
}

pub(super) struct OffscreenTarget {
    pub(super) size: [u32; 2],
    pub(super) sample_count: u32,
    pub(super) msaa_color_view: Option<wgpu::TextureView>,
    pub(super) resolve_color_view: wgpu::TextureView,
    #[cfg(test)]
    pub(super) resolve_color_tex: wgpu::Texture,
    pub(super) depth_view: wgpu::TextureView,
    pub(super) blit_bg: wgpu::BindGroup,
}

impl GpuCadResources {
    pub(super) fn ensure_target(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let max_dim = if self.oom_downgraded.load(Ordering::Relaxed) {
            1280
        } else {
            4096
        };
        let w = width.clamp(2, max_dim);
        let h = height.clamp(2, max_dim);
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
            usage: if cfg!(test) {
                wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC
            } else {
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING
            },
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
            #[cfg(test)]
            resolve_color_tex,
            depth_view,
            blit_bg,
        });
        self.last_render_key = None;
    }

    /// 按 `SharedMesh::uid` / `SharedInstances::uid` 跨版本增量复用 GPU 缓冲，彻底避免内存指针复用的 ABA 碰撞
    pub(super) fn sync_scene_buffers(&mut self, device: &wgpu::Device, scene: &EvaluatedScene) {
        if scene.revision != 0 && self.cached_revision == scene.revision {
            return;
        }
        self.last_render_key = None;

        let prev_parts = std::mem::take(&mut self.cached_parts);
        let mut part_pool: HashMap<u64, Vec<GpuPartBuffer>> =
            HashMap::with_capacity(prev_parts.len());
        for p in prev_parts {
            part_pool.entry(p.mesh_uid).or_default().push(p);
        }

        let prev_instanced = std::mem::take(&mut self.cached_instanced);
        let mut inst_pool: HashMap<(u64, u64), Vec<GpuInstancedBatch>> =
            HashMap::with_capacity(prev_instanced.len());
        for b in prev_instanced {
            inst_pool
                .entry((b.unit_mesh_uid, b.instances_uid))
                .or_default()
                .push(b);
        }

        let mut reused_all_buffers = !part_pool.is_empty() || !inst_pool.is_empty();
        if let Some(liq) = &self.cached_liquid
            && liq.revision != scene.revision
        {
            self.cached_liquid = None;
        }
        let clashes = collect_clash_sets(scene);

        let default_uni = PartUniforms {
            explode_offset: [0.0; 4],
            color: [1.0; 4],
            edge_color: [0.10, 0.13, 0.18, 0.85],
            meta: [0.0, 1.0, 0.0, 0.0],
        };

        self.cached_parts.reserve(scene.parts.len());
        for (scene_part_index, part) in scene.parts.iter().enumerate() {
            if part.mesh.vertices.is_empty() || part.mesh.indices.is_empty() {
                continue;
            }
            let mesh_uid = part.mesh.uid();
            let hatch_index =
                hatch::part_hatch_index(&part.name, part.node_id, part.sub_part_key.as_deref());
            let clash_level = part_clash_level(&part.name, &clashes);

            if let Some(mut old) = part_pool.get_mut(&mesh_uid).and_then(Vec::pop) {
                old.scene_part_index = scene_part_index;
                old.node_id = part.node_id;
                old.clash_level = clash_level;
                old.hatch_index = hatch_index;
                old.visible = part.visual.visible;
                old.draw_edges = true;
                old.is_shell = part.is_shell;
                old.assembly_stage =
                    pv_viewport::part_assembly_stage(&part.type_label, part.is_shell);
                old.local_aabb = part.aabb;
                old.base_rgba = part.visual.to_f32_rgba();
                old.mfg_stage = part.mfg_stage;
                old.explode_offset_mm = part.explode_offset_mm;
                old.bundle_pull_offset_mm = part.bundle_pull_offset_mm;
                self.cached_parts.push(old);
                continue;
            }

            reused_all_buffers = false;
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
                mesh_uid,
                scene_part_index,
                node_id: part.node_id,
                clash_level,
                hatch_index,
                visible: part.visual.visible,
                draw_edges: true,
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
                is_closed_solid: part.mesh.is_closed_solid(),
            });
        }

        let mut push_instanced = |scene_batch_index: usize,
                                  node_id: NodeId,
                                  is_fastener: bool,
                                  assembly_stage: u8,
                                  local_aabb: Aabb,
                                  visible: bool,
                                  mfg_stage: MfgStage,
                                  explode_offset_mm: Vec3,
                                  bundle_pull_offset_mm: Vec3,
                                  clash_label: &str,
                                  hatch_sub: Option<&str>,
                                  forced_lod_axis: Option<usize>,
                                  unit_mesh: &SharedMesh,
                                  instances: &SharedInstances| {
            if instances.is_empty() || unit_mesh.indices.is_empty() {
                return;
            }
            let unit_uid = unit_mesh.uid();
            let inst_uid = instances.uid();
            let hatch_index = hatch::part_hatch_index(clash_label, node_id, hatch_sub);
            let clash_level = part_clash_level(clash_label, &clashes);

            if let Some(mut old) = inst_pool.get_mut(&(unit_uid, inst_uid)).and_then(Vec::pop) {
                old.scene_batch_index = scene_batch_index;
                old.node_id = node_id;
                old.clash_level = clash_level;
                old.hatch_index = hatch_index;
                old.is_fastener = is_fastener;
                old.assembly_stage = assembly_stage;
                old.local_aabb = local_aabb;
                old.visible = visible;
                old.mfg_stage = mfg_stage;
                old.explode_offset_mm = explode_offset_mm;
                old.bundle_pull_offset_mm = bundle_pull_offset_mm;
                self.cached_instanced.push(old);
                return;
            }

            reused_all_buffers = false;
            let part_ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(if is_fastener {
                    "fastener_ubuf"
                } else {
                    "inst_ubuf"
                }),
                contents: bytemuck::bytes_of(&default_uni),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
            let part_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(if is_fastener {
                    "fastener_bg"
                } else {
                    "inst_bg"
                }),
                layout: &self.part_bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: part_ubuf.as_entire_binding(),
                }],
            });
            let vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(if is_fastener {
                    "fastener_vbuf"
                } else {
                    "inst_vbuf"
                }),
                contents: bytemuck::cast_slice(&unit_mesh.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(if is_fastener {
                    "fastener_ibuf"
                } else {
                    "inst_ibuf"
                }),
                contents: bytemuck::cast_slice(&unit_mesh.indices),
                usage: wgpu::BufferUsages::INDEX,
            });
            let (lod_vbuf, lod_ibuf, lod_index_count, unit_radius_mm) = build_instanced_lod_buffers(
                device,
                &unit_mesh.vertices,
                unit_mesh.indices.len(),
                forced_lod_axis,
                instances.first(),
            );
            let inst_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(if is_fastener {
                    "fastener_inst_buf"
                } else {
                    "inst_buf"
                }),
                contents: bytemuck::cast_slice(instances),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let unit_aabb = unit_mesh.cached_aabb();
            self.cached_instanced.push(GpuInstancedBatch {
                unit_mesh_uid: unit_uid,
                instances_uid: inst_uid,
                raw_instances: instances.clone(),
                unit_aabb,
                scene_batch_index,
                node_id,
                clash_level,
                hatch_index,
                is_fastener,
                assembly_stage,
                local_aabb,
                visible,
                clip_class: ClipClass::Uncut,
                mfg_stage,
                explode_offset_mm,
                bundle_pull_offset_mm,
                vbuf,
                ibuf,
                index_count: unit_mesh.indices.len() as u32,
                lod_vbuf,
                lod_ibuf,
                lod_index_count,
                unit_radius_mm,
                use_lod: false,
                inst_buf,
                instance_count: instances.len() as u32,
                section_key: None,
                section_inst_buf: None,
                section_inst_cap: 0,
                section_uncut_count: 0,
                section_straddling_count: 0,
                part_ubuf,
                part_bg,
                last_uniform: None,
                is_transparent: false,
                is_closed_solid: unit_mesh.is_closed_solid(),
            });
        };

        for (scene_batch_index, batch) in scene.instanced_batches.iter().enumerate() {
            push_instanced(
                scene_batch_index,
                batch.node_id,
                false,
                1,
                batch.aabb,
                batch.visible,
                batch.mfg_stage,
                batch.explode_offset_mm,
                batch.bundle_pull_offset_mm,
                "换热管束",
                None,
                Some(2),
                &batch.unit_mesh,
                &batch.instances,
            );
        }

        for (scene_batch_index, batch) in scene.instanced_fasteners.iter().enumerate() {
            push_instanced(
                scene_batch_index,
                batch.node_id,
                true,
                batch.assembly_stage,
                batch.aabb,
                batch.visible,
                batch.mfg_stage,
                batch.explode_offset_mm,
                Vec3::ZERO,
                &batch.name,
                Some("紧固件"),
                None,
                &batch.unit_mesh,
                &batch.instances,
            );
        }

        self.cached_revision = scene.revision;
        self.last_stats.cached_revision = scene.revision;
        if !reused_all_buffers || !part_pool.is_empty() || !inst_pool.is_empty() {
            self.last_stats.buffer_rebuilds += 1;
        }
    }
}

pub(super) fn write_part_uniform_if_dirty(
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

pub(super) fn draw_instanced_range(
    pass: &mut wgpu::RenderPass<'_>,
    batch: &GpuInstancedBatch,
    use_section_buf: bool,
    instances: std::ops::Range<u32>,
) {
    if instances.is_empty() {
        return;
    }
    let (vbuf, ibuf, idx_count) = if batch.use_lod
        && let (Some(lv), Some(li)) = (&batch.lod_vbuf, &batch.lod_ibuf)
        && batch.lod_index_count > 0
    {
        (lv, li, batch.lod_index_count)
    } else {
        (&batch.vbuf, &batch.ibuf, batch.index_count)
    };
    let inst_buf = if use_section_buf && let Some(sb) = &batch.section_inst_buf {
        sb
    } else {
        &batch.inst_buf
    };
    pass.set_bind_group(1, &batch.part_bg, &[]);
    pass.set_vertex_buffer(0, vbuf.slice(..));
    pass.set_vertex_buffer(1, inst_buf.slice(..));
    pass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
    pass.draw_indexed(0..idx_count, 0, instances);
}

/// 计算 3D 离屏帧渲染指纹（对标 SolidCraft `frame_key`）：状态未变时直接复用缓存纹理（0 DrawCall）
#[allow(clippy::too_many_arguments)]
pub(super) fn compute_render_key(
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
    let isolate_active = vp.isolate.is_active();
    isolate_active.hash(&mut h);
    if isolate_active {
        std::mem::discriminant(&vp.isolate.mode).hash(&mut h);
        vp.isolate.ghost_alpha.to_bits().hash(&mut h);
        vp.isolate.targets.hash(&mut h);
    }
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
