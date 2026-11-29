//! 纯 Rust 无头 CPU 软光栅化器（支持轻量单线程快路径与大场景按行条带多核并行加速）

use super::raster_tri::{
    ScreenTri, camera_right_axis, rasterize_screen_tri_in_band, rasterize_triangle_fast,
    select_cpu_tube_lod_mesh,
};
use super::{
    DisplayMode, IsolateState, ViewportState, apply_clash_highlight, apply_isolate_visual,
    build_liquid_level_mesh, collect_clash_sets, is_gasket_render_part, part_assembly_stage,
    resolve_part_rgba,
};
use glam::{Mat3, Mat4, Vec3};
use image::RgbaImage;
use pv_geom::{Aabb, CadMesh, InstanceRaw};
use pv_kernel::EvaluatedScene;
use pv_model::{NodeId, WorkMode};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const PARALLEL_BAND_HEIGHT: usize = 32;

/// 纯 Rust 无头 CPU 软光栅化器（供无显卡 Linux 服务器与 CI 视觉回归）
#[must_use]
pub fn render_headless_image(
    scene: &EvaluatedScene,
    state: &ViewportState,
    work_mode: WorkMode,
    selected: Option<NodeId>,
    width: u32,
    height: u32,
) -> RgbaImage {
    let w = width.max(1) as usize;
    let h = height.max(1) as usize;
    let total_instances: usize = scene
        .instanced_batches
        .iter()
        .map(|b| b.instances.len())
        .sum::<usize>()
        + scene
            .instanced_fasteners
            .iter()
            .map(|b| b.instances.len())
            .sum::<usize>();
    let total_part_tris: usize = scene.parts.iter().map(|p| p.mesh.indices.len() / 3).sum();

    // 小图/轻场景直接走单线程零分配快路径；大分辨率或重型几何多核并行的收益可覆盖线程调度开销
    let use_parallel = (w * h >= 256 * 256 && (total_instances >= 512 || total_part_tris >= 8_000))
        || (w * h >= 960 * 600 && (scene.parts.len() + total_instances >= 32));

    render_headless_image_internal(
        scene,
        state,
        work_mode,
        selected,
        width,
        height,
        use_parallel,
    )
}

#[cfg(test)]
pub(crate) fn render_headless_image_with_parallel(
    scene: &EvaluatedScene,
    state: &ViewportState,
    work_mode: WorkMode,
    selected: Option<NodeId>,
    width: u32,
    height: u32,
    parallel: bool,
) -> RgbaImage {
    render_headless_image_internal(scene, state, work_mode, selected, width, height, parallel)
}

fn render_headless_image_internal(
    scene: &EvaluatedScene,
    state: &ViewportState,
    work_mode: WorkMode,
    selected: Option<NodeId>,
    width: u32,
    height: u32,
    parallel: bool,
) -> RgbaImage {
    let mut img = RgbaImage::new(width, height);
    let w = width.max(1) as usize;
    let h = height.max(1) as usize;
    let mut depth_buf = vec![f32::INFINITY; w * h];

    fill_gradient_background(img.as_mut(), w, h, state);

    let aspect = w as f32 / h as f32;
    let vp = state.camera.view_proj(aspect);
    let light_dir = Vec3::new(0.45, -0.55, 0.72).normalize();
    let clip_equations = state.active_clip_equations(&scene.total_aabb);
    let clashes = collect_clash_sets(scene);

    if parallel {
        render_parallel_bands(
            img.as_mut(),
            &mut depth_buf,
            w,
            h,
            vp,
            light_dir,
            &clip_equations,
            &clashes,
            scene,
            state,
            work_mode,
            selected,
        );
    } else {
        render_serial_direct(
            img.as_mut(),
            &mut depth_buf,
            w,
            h,
            vp,
            light_dir,
            &clip_equations,
            &clashes,
            scene,
            state,
            work_mode,
            selected,
        );
    }

    img
}

fn fill_gradient_background(raw: &mut [u8], w: usize, h: usize, state: &ViewportState) {
    let row_bytes = w * 4;
    for (y, row) in raw.chunks_exact_mut(row_bytes).enumerate().take(h) {
        let t = y as f32 / (h.saturating_sub(1).max(1)) as f32;
        let bg = if state.background.gradient {
            [
                lerp_u8(
                    state.background.top_rgb[0],
                    state.background.bottom_rgb[0],
                    t,
                ),
                lerp_u8(
                    state.background.top_rgb[1],
                    state.background.bottom_rgb[1],
                    t,
                ),
                lerp_u8(
                    state.background.top_rgb[2],
                    state.background.bottom_rgb[2],
                    t,
                ),
                255,
            ]
        } else {
            [
                state.background.bottom_rgb[0],
                state.background.bottom_rgb[1],
                state.background.bottom_rgb[2],
                255,
            ]
        };
        for px in row.as_chunks_mut::<4>().0 {
            *px = bg;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_serial_direct(
    raw_pixels: &mut [u8],
    depth_buf: &mut [f32],
    w: usize,
    h: usize,
    vp: Mat4,
    light_dir: Vec3,
    clip_equations: &[[f32; 4]],
    clashes: &super::ClashHighlightSets,
    scene: &EvaluatedScene,
    state: &ViewportState,
    work_mode: WorkMode,
    selected: Option<NodeId>,
) {
    let mut scratch = RasterScratch::default();

    // 1. 普通零件
    for part in &scene.parts {
        if !part.visual.visible || (!state.show_fasteners_gaskets && is_gasket_render_part(part)) {
            continue;
        }
        let stage = part_assembly_stage(&part.type_label, part.is_shell);
        let offset = part.explode_offset_mm * state.effective_explode_for_stage(stage)
            + part.bundle_pull_offset_mm * state.effective_bundle_pull();
        let shifted_aabb = shift_aabb(&part.aabb, offset);
        let clip_mode = classify_aabb_clip(&shifted_aabb, clip_equations);
        if clip_mode == RasterClipClass::Culled
            || !aabb_visible_in_screen(&vp, &shifted_aabb, w as f32, h as f32)
        {
            continue;
        }
        let base_rgba = resolve_part_rgba(
            part.visual.to_f32_rgba(),
            part.is_shell,
            part.node_id,
            selected,
            work_mode,
            part.mfg_stage,
            state.display_mode,
        );
        let rgba = apply_clash_highlight(base_rgba, &part.name, clashes, state.highlight_clashes);
        let Some(rgba) = apply_isolate_visual(rgba, part.node_id, &state.isolate) else {
            continue;
        };
        rasterize_mesh_direct(
            raw_pixels,
            depth_buf,
            w,
            h,
            vp,
            light_dir,
            if clip_mode == RasterClipClass::Straddling {
                clip_equations
            } else {
                &[]
            },
            &part.mesh,
            Mat4::from_translation(offset),
            rgba,
            false,
            &mut scratch,
        );
    }

    // 2. 实例化万管阵列
    let bundle_exp = state.effective_explode_for_stage(1);
    let bundle_pull = state.effective_bundle_pull();
    let cam_right = camera_right_axis(state);
    for batch in &scene.instanced_batches {
        if !batch.visible || batch.instances.is_empty() {
            continue;
        }
        let offset =
            batch.explode_offset_mm * bundle_exp + batch.bundle_pull_offset_mm * bundle_pull;
        let tint = resolve_part_rgba(
            [1.0, 1.0, 1.0, 1.0],
            false,
            batch.node_id,
            selected,
            work_mode,
            batch.mfg_stage,
            state.display_mode,
        );
        let Some(tint) = apply_isolate_visual(tint, batch.node_id, &state.isolate) else {
            continue;
        };
        let unit_aabb = batch.unit_mesh.cached_aabb();
        let world_aabbs = batch.instances.world_aabbs(&unit_aabb);
        let unit_closed = batch.unit_mesh.is_closed_solid();
        let lod_mesh = select_cpu_tube_lod_mesh(
            &batch.unit_mesh,
            &unit_aabb,
            unit_closed,
            &vp,
            &shift_aabb(&batch.aabb, offset),
            cam_right,
            batch.instances.first(),
            w,
            h,
        );
        rasterize_instanced_slice_direct(
            raw_pixels,
            depth_buf,
            w,
            h,
            vp,
            light_dir,
            clip_equations,
            &batch.unit_mesh,
            lod_mesh.as_deref(),
            &batch.instances,
            &world_aabbs,
            offset,
            tint,
            false,
            unit_closed,
            &mut scratch,
        );
    }

    // 3. 实例化紧固件批次
    for batch in &scene.instanced_fasteners {
        if !state.show_fasteners_gaskets || !batch.visible || batch.instances.is_empty() {
            continue;
        }
        let offset =
            batch.explode_offset_mm * state.effective_explode_for_stage(batch.assembly_stage);
        let tint = resolve_part_rgba(
            [1.0, 1.0, 1.0, 1.0],
            false,
            batch.node_id,
            selected,
            work_mode,
            batch.mfg_stage,
            state.display_mode,
        );
        let clash_tint = apply_clash_highlight(tint, &batch.name, clashes, state.highlight_clashes);
        let Some(clash_tint) = apply_isolate_visual(clash_tint, batch.node_id, &state.isolate)
        else {
            continue;
        };
        let unit_aabb = batch.unit_mesh.cached_aabb();
        let world_aabbs = batch.instances.world_aabbs(&unit_aabb);
        let unit_closed = batch.unit_mesh.is_closed_solid();
        rasterize_instanced_slice_direct(
            raw_pixels,
            depth_buf,
            w,
            h,
            vp,
            light_dir,
            clip_equations,
            &batch.unit_mesh,
            None,
            &batch.instances,
            &world_aabbs,
            offset,
            clash_tint,
            true,
            unit_closed,
            &mut scratch,
        );
    }

    // 4. 半透明三维液位介质柱
    if let Some(liq_mesh) = build_liquid_level_mesh(scene, state.liquid_level) {
        rasterize_mesh_direct(
            raw_pixels,
            depth_buf,
            w,
            h,
            vp,
            light_dir,
            clip_equations,
            &liq_mesh,
            Mat4::IDENTITY,
            [0.12, 0.64, 0.94, 0.36],
            false,
            &mut scratch,
        );
    }
}

struct ChunkTriangles {
    tris: Vec<ScreenTri>,
    band_bins: Vec<Vec<u32>>,
}

enum GeometryWork {
    PartRange {
        start: usize,
        end: usize,
    },
    InstancedRange {
        batch_idx: usize,
        is_fastener: bool,
        start: usize,
        end: usize,
        offset: Vec3,
        tint: [f32; 4],
        unit_closed: bool,
        lod_mesh: Option<Arc<CadMesh>>,
        world_aabbs: Arc<[Aabb]>,
    },
    LiquidMesh(CadMesh),
}

#[allow(clippy::too_many_arguments)]
fn render_parallel_bands(
    raw_pixels: &mut [u8],
    depth_buf: &mut [f32],
    w: usize,
    h: usize,
    vp: Mat4,
    light_dir: Vec3,
    clip_equations: &[[f32; 4]],
    clashes: &super::ClashHighlightSets,
    scene: &EvaluatedScene,
    state: &ViewportState,
    work_mode: WorkMode,
    selected: Option<NodeId>,
) {
    let workers = std::thread::available_parallelism()
        .map_or(4, std::num::NonZeroUsize::get)
        .clamp(1, 8);
    if workers <= 1 {
        render_serial_direct(
            raw_pixels,
            depth_buf,
            w,
            h,
            vp,
            light_dir,
            clip_equations,
            clashes,
            scene,
            state,
            work_mode,
            selected,
        );
        return;
    }

    // 第一步：构建保序几何变换分块（普通零件在前，接续万管与紧固件，最后液位透明体）
    let mut jobs: Vec<GeometryWork> = Vec::new();
    let part_len = scene.parts.len();
    let part_step = (part_len / (workers * 2)).clamp(1, 8);
    let mut ps = 0;
    while ps < part_len {
        let pe = (ps + part_step).min(part_len);
        jobs.push(GeometryWork::PartRange { start: ps, end: pe });
        ps = pe;
    }

    let bundle_exp = state.effective_explode_for_stage(1);
    let bundle_pull = state.effective_bundle_pull();
    let cam_right = camera_right_axis(state);
    for (batch_idx, batch) in scene.instanced_batches.iter().enumerate() {
        if !batch.visible || batch.instances.is_empty() {
            continue;
        }
        let tint = resolve_part_rgba(
            [1.0, 1.0, 1.0, 1.0],
            false,
            batch.node_id,
            selected,
            work_mode,
            batch.mfg_stage,
            state.display_mode,
        );
        let Some(tint) = apply_isolate_visual(tint, batch.node_id, &state.isolate) else {
            continue;
        };
        let unit_aabb = batch.unit_mesh.cached_aabb();
        let world_aabbs = batch.instances.world_aabbs(&unit_aabb);
        let unit_closed = batch.unit_mesh.is_closed_solid();
        let offset =
            batch.explode_offset_mm * bundle_exp + batch.bundle_pull_offset_mm * bundle_pull;
        let lod_mesh = select_cpu_tube_lod_mesh(
            &batch.unit_mesh,
            &unit_aabb,
            unit_closed,
            &vp,
            &shift_aabb(&batch.aabb, offset),
            cam_right,
            batch.instances.first(),
            w,
            h,
        );
        let inst_step = 256_usize;
        let mut is = 0;
        while is < batch.instances.len() {
            let ie = (is + inst_step).min(batch.instances.len());
            jobs.push(GeometryWork::InstancedRange {
                batch_idx,
                is_fastener: false,
                start: is,
                end: ie,
                offset,
                tint,
                unit_closed,
                lod_mesh: lod_mesh.clone(),
                world_aabbs: Arc::clone(&world_aabbs),
            });
            is = ie;
        }
    }

    for (batch_idx, batch) in scene.instanced_fasteners.iter().enumerate() {
        if !state.show_fasteners_gaskets || !batch.visible || batch.instances.is_empty() {
            continue;
        }
        let tint = resolve_part_rgba(
            [1.0, 1.0, 1.0, 1.0],
            false,
            batch.node_id,
            selected,
            work_mode,
            batch.mfg_stage,
            state.display_mode,
        );
        let clash_tint = apply_clash_highlight(tint, &batch.name, clashes, state.highlight_clashes);
        let Some(clash_tint) = apply_isolate_visual(clash_tint, batch.node_id, &state.isolate)
        else {
            continue;
        };
        let unit_aabb = batch.unit_mesh.cached_aabb();
        let world_aabbs = batch.instances.world_aabbs(&unit_aabb);
        let unit_closed = batch.unit_mesh.is_closed_solid();
        let offset =
            batch.explode_offset_mm * state.effective_explode_for_stage(batch.assembly_stage);
        let inst_step = 128_usize;
        let mut is = 0;
        while is < batch.instances.len() {
            let ie = (is + inst_step).min(batch.instances.len());
            jobs.push(GeometryWork::InstancedRange {
                batch_idx,
                is_fastener: true,
                start: is,
                end: ie,
                offset,
                tint: clash_tint,
                unit_closed,
                lod_mesh: None,
                world_aabbs: Arc::clone(&world_aabbs),
            });
            is = ie;
        }
    }

    if let Some(liq_mesh) = build_liquid_level_mesh(scene, state.liquid_level) {
        jobs.push(GeometryWork::LiquidMesh(liq_mesh));
    }

    if jobs.is_empty() {
        return;
    }

    let num_bands = h.div_ceil(PARALLEL_BAND_HEIGHT);
    let explode_bundle_pull = state.effective_bundle_pull();
    let display_mode = state.display_mode;
    let show_fasteners_gaskets = state.show_fasteners_gaskets;
    let highlight_clashes = state.highlight_clashes;
    let isolate = &state.isolate;

    // 并行阶段 A：多核计算可见性、投影、光照并按水平条带装桶
    let next_job = AtomicUsize::new(0);
    let mut chunk_slots: Vec<Option<ChunkTriangles>> = (0..jobs.len()).map(|_| None).collect();
    let jobs_ref = &jobs;

    let mut geom_ok = true;
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers.min(jobs.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut scratch = RasterScratch::default();
                    let mut out = Vec::new();
                    loop {
                        let job_idx = next_job.fetch_add(1, Ordering::Relaxed);
                        let Some(job) = jobs_ref.get(job_idx) else {
                            break;
                        };
                        let chunk = build_job_chunk_triangles(
                            job,
                            scene,
                            state,
                            work_mode,
                            selected,
                            display_mode,
                            show_fasteners_gaskets,
                            highlight_clashes,
                            explode_bundle_pull,
                            isolate,
                            clashes,
                            vp,
                            light_dir,
                            clip_equations,
                            w,
                            h,
                            num_bands,
                            &mut scratch,
                        );
                        out.push((job_idx, chunk));
                    }
                    out
                })
            })
            .collect();

        for handle in handles {
            match handle.join() {
                Ok(items) => {
                    for (idx, chunk) in items {
                        if let Some(slot) = chunk_slots.get_mut(idx) {
                            *slot = Some(chunk);
                        }
                    }
                }
                Err(_) => {
                    geom_ok = false;
                }
            }
        }
    });

    if !geom_ok {
        eprintln!("[pv-viewport] 警告: CPU 并行几何变换线程异常，回退串行光栅路径");
        render_serial_direct(
            raw_pixels,
            depth_buf,
            w,
            h,
            vp,
            light_dir,
            clip_equations,
            clashes,
            scene,
            state,
            work_mode,
            selected,
        );
        return;
    }

    let ordered_chunks: Vec<ChunkTriangles> = chunk_slots
        .into_iter()
        .flatten()
        .filter(|c| !c.tris.is_empty())
        .collect();
    if ordered_chunks.is_empty() {
        return;
    }

    // 并行阶段 B：按 32 像素高互斥水平条带抢占光栅化（零读写竞争 + 完美负载均衡 + L1/L2 缓存驻留）
    struct BandTask<'a> {
        band_idx: usize,
        y0: usize,
        y1: usize,
        pixels: &'a mut [u8],
        depth: &'a mut [f32],
    }

    let row_bytes = w * 4;
    let band_tasks: Vec<BandTask<'_>> = raw_pixels
        .chunks_mut(PARALLEL_BAND_HEIGHT * row_bytes)
        .zip(depth_buf.chunks_mut(PARALLEL_BAND_HEIGHT * w))
        .enumerate()
        .filter_map(|(band_idx, (pix_slice, dep_slice))| {
            let y0 = band_idx * PARALLEL_BAND_HEIGHT;
            let band_rows = dep_slice.len() / w;
            if band_rows == 0 {
                return None;
            }
            let y1 = y0 + band_rows;
            Some(BandTask {
                band_idx,
                y0,
                y1,
                pixels: pix_slice,
                depth: dep_slice,
            })
        })
        .collect();

    let queue = Mutex::new(band_tasks);
    let chunks_ref = &ordered_chunks;

    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers.min(num_bands));
        for _ in 0..workers.min(num_bands) {
            handles.push(scope.spawn(|| {
                loop {
                    let next = queue.lock().ok().and_then(|mut g| g.pop());
                    let Some(task) = next else {
                        break;
                    };
                    for chunk in chunks_ref {
                        let Some(indices) = chunk.band_bins.get(task.band_idx) else {
                            continue;
                        };
                        for &tri_idx in indices {
                            if let Some(tri) = chunk.tris.get(tri_idx as usize) {
                                rasterize_screen_tri_in_band(
                                    task.pixels,
                                    task.depth,
                                    w,
                                    task.y0,
                                    task.y1,
                                    tri,
                                );
                            }
                        }
                    }
                }
            }));
        }
        for handle in handles {
            if handle.join().is_err() {
                eprintln!("[pv-viewport] 警告: CPU 条带并行光栅线程异常退出");
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn build_job_chunk_triangles(
    job: &GeometryWork,
    scene: &EvaluatedScene,
    state: &ViewportState,
    work_mode: WorkMode,
    selected: Option<NodeId>,
    display_mode: DisplayMode,
    show_fasteners_gaskets: bool,
    highlight_clashes: bool,
    bundle_pull: f32,
    isolate: &IsolateState,
    clashes: &super::ClashHighlightSets,
    vp: Mat4,
    light_dir: Vec3,
    clip_equations: &[[f32; 4]],
    w: usize,
    h: usize,
    num_bands: usize,
    scratch: &mut RasterScratch,
) -> ChunkTriangles {
    let mut chunk = ChunkTriangles {
        tris: Vec::new(),
        band_bins: vec![Vec::new(); num_bands],
    };

    match job {
        GeometryWork::PartRange { start, end } => {
            for part in &scene.parts[*start..*end] {
                if !part.visual.visible || (!show_fasteners_gaskets && is_gasket_render_part(part))
                {
                    continue;
                }
                let stage = part_assembly_stage(&part.type_label, part.is_shell);
                let offset = part.explode_offset_mm * state.effective_explode_for_stage(stage)
                    + part.bundle_pull_offset_mm * bundle_pull;
                let shifted_aabb = shift_aabb(&part.aabb, offset);
                let clip_mode = classify_aabb_clip(&shifted_aabb, clip_equations);
                if clip_mode == RasterClipClass::Culled
                    || !aabb_visible_in_screen(&vp, &shifted_aabb, w as f32, h as f32)
                {
                    continue;
                }
                let base_rgba = resolve_part_rgba(
                    part.visual.to_f32_rgba(),
                    part.is_shell,
                    part.node_id,
                    selected,
                    work_mode,
                    part.mfg_stage,
                    display_mode,
                );
                let rgba = apply_clash_highlight(base_rgba, &part.name, clashes, highlight_clashes);
                let Some(rgba) = apply_isolate_visual(rgba, part.node_id, isolate) else {
                    continue;
                };
                collect_mesh_screen_tris(
                    &mut chunk,
                    w,
                    h,
                    vp,
                    light_dir,
                    if clip_mode == RasterClipClass::Straddling {
                        clip_equations
                    } else {
                        &[]
                    },
                    &part.mesh,
                    Mat4::from_translation(offset),
                    rgba,
                    false,
                    scratch,
                );
            }
        }
        GeometryWork::InstancedRange {
            batch_idx,
            is_fastener,
            start,
            end,
            offset,
            tint,
            unit_closed,
            lod_mesh,
            world_aabbs,
        } => {
            let (unit_mesh, instances) = if *is_fastener {
                let Some(b) = scene.instanced_fasteners.get(*batch_idx) else {
                    return chunk;
                };
                (&b.unit_mesh, &b.instances)
            } else {
                let Some(b) = scene.instanced_batches.get(*batch_idx) else {
                    return chunk;
                };
                (&b.unit_mesh, &b.instances)
            };
            let off_xform = Mat4::from_translation(*offset);
            for (inst, wb) in instances[*start..*end]
                .iter()
                .zip(world_aabbs[*start..*end].iter())
            {
                let shifted = shift_aabb(wb, *offset);
                let clip_mode = classify_aabb_clip(&shifted, clip_equations);
                if clip_mode == RasterClipClass::Culled
                    || !aabb_visible_in_screen(&vp, &shifted, w as f32, h as f32)
                {
                    continue;
                }
                let inst_xf = off_xform * Mat4::from_cols_array_2d(&inst.model);
                let rgba = [
                    inst.color[0] * tint[0],
                    inst.color[1] * tint[1],
                    inst.color[2] * tint[2],
                    if *is_fastener {
                        inst.color[3].min(tint[3])
                    } else {
                        tint[3]
                    },
                ];
                let mesh = if clip_mode != RasterClipClass::Straddling {
                    lod_mesh.as_deref().unwrap_or(unit_mesh)
                } else {
                    unit_mesh
                };
                let cull_back = *unit_closed
                    && clip_mode != RasterClipClass::Straddling
                    && rgba[3] >= 0.98
                    && Mat3::from_mat4(inst_xf).determinant() > 0.0;
                collect_mesh_screen_tris(
                    &mut chunk,
                    w,
                    h,
                    vp,
                    light_dir,
                    if clip_mode == RasterClipClass::Straddling {
                        clip_equations
                    } else {
                        &[]
                    },
                    mesh,
                    inst_xf,
                    rgba,
                    cull_back,
                    scratch,
                );
            }
        }
        GeometryWork::LiquidMesh(liq_mesh) => {
            collect_mesh_screen_tris(
                &mut chunk,
                w,
                h,
                vp,
                light_dir,
                clip_equations,
                liq_mesh,
                Mat4::IDENTITY,
                [0.12, 0.64, 0.94, 0.36],
                false,
                scratch,
            );
        }
    }

    chunk
}

#[inline]
fn shift_aabb(aabb: &Aabb, offset: Vec3) -> Aabb {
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

#[derive(Default)]
struct RasterScratch {
    projected: Vec<Option<Vec3>>,
    world_pos: Vec<Vec3>,
    shaded_u8: Vec<u8>,
    last_mesh_ptr: usize,
    last_mesh_vlen: usize,
    last_mesh_ilen: usize,
    last_m3_bits: [u32; 9],
}

#[inline]
fn mat3_norm_bits(m3: &Mat3) -> [u32; 9] {
    let arr = m3.to_cols_array();
    let norm = |v: f32| if v == 0.0 { 0u32 } else { v.to_bits() };
    [
        norm(arr[0]),
        norm(arr[1]),
        norm(arr[2]),
        norm(arr[3]),
        norm(arr[4]),
        norm(arr[5]),
        norm(arr[6]),
        norm(arr[7]),
        norm(arr[8]),
    ]
}

#[allow(clippy::too_many_arguments)]
fn rasterize_instanced_slice_direct(
    raw_pixels: &mut [u8],
    depth_buf: &mut [f32],
    w: usize,
    h: usize,
    vp: Mat4,
    light_dir: Vec3,
    clip_equations: &[[f32; 4]],
    unit_mesh: &CadMesh,
    lod_mesh: Option<&CadMesh>,
    instances: &[InstanceRaw],
    world_aabbs: &[Aabb],
    offset: Vec3,
    tint: [f32; 4],
    is_fastener: bool,
    unit_closed: bool,
    scratch: &mut RasterScratch,
) {
    let off_xform = Mat4::from_translation(offset);
    for (inst, wb) in instances.iter().zip(world_aabbs.iter()) {
        let shifted = shift_aabb(wb, offset);
        let clip_mode = classify_aabb_clip(&shifted, clip_equations);
        if clip_mode == RasterClipClass::Culled
            || !aabb_visible_in_screen(&vp, &shifted, w as f32, h as f32)
        {
            continue;
        }
        let inst_xf = off_xform * Mat4::from_cols_array_2d(&inst.model);
        let rgba = [
            inst.color[0] * tint[0],
            inst.color[1] * tint[1],
            inst.color[2] * tint[2],
            if is_fastener {
                inst.color[3].min(tint[3])
            } else {
                tint[3]
            },
        ];
        let mesh = if clip_mode != RasterClipClass::Straddling {
            lod_mesh.unwrap_or(unit_mesh)
        } else {
            unit_mesh
        };
        let cull_back = unit_closed
            && clip_mode != RasterClipClass::Straddling
            && rgba[3] >= 0.98
            && Mat3::from_mat4(inst_xf).determinant() > 0.0;
        rasterize_mesh_direct(
            raw_pixels,
            depth_buf,
            w,
            h,
            vp,
            light_dir,
            if clip_mode == RasterClipClass::Straddling {
                clip_equations
            } else {
                &[]
            },
            mesh,
            inst_xf,
            rgba,
            cull_back,
            scratch,
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RasterClipClass {
    Culled,
    Uncut,
    Straddling,
}

fn classify_aabb_clip(aabb: &Aabb, planes: &[[f32; 4]]) -> RasterClipClass {
    if planes.is_empty() || !aabb.is_valid() {
        return RasterClipClass::Uncut;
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
            return RasterClipClass::Culled;
        }
        if p_max > d - s {
            straddling = true;
        }
    }
    if straddling {
        RasterClipClass::Straddling
    } else {
        RasterClipClass::Uncut
    }
}

fn aabb_visible_in_screen(vp: &Mat4, aabb: &Aabb, w: f32, h: f32) -> bool {
    if !aabb.is_valid() {
        return true;
    }
    let lo = aabb.min;
    let hi = aabb.max;
    let corners = [
        Vec3::new(lo[0], lo[1], lo[2]),
        Vec3::new(hi[0], lo[1], lo[2]),
        Vec3::new(lo[0], hi[1], lo[2]),
        Vec3::new(hi[0], hi[1], lo[2]),
        Vec3::new(lo[0], lo[1], hi[2]),
        Vec3::new(hi[0], lo[1], hi[2]),
        Vec3::new(lo[0], hi[1], hi[2]),
        Vec3::new(hi[0], hi[1], hi[2]),
    ];
    let mut all_left = true;
    let mut all_right = true;
    let mut all_bottom = true;
    let mut all_top = true;
    let mut all_near = true;
    let mut all_far = true;
    let mut sx_min = f32::INFINITY;
    let mut sx_max = f32::NEG_INFINITY;
    let mut sy_min = f32::INFINITY;
    let mut sy_max = f32::NEG_INFINITY;

    for p in corners {
        let c = *vp * p.extend(1.0);
        if !c.is_finite() {
            return true;
        }
        all_left &= c.x < -c.w;
        all_right &= c.x > c.w;
        all_bottom &= c.y < -c.w;
        all_top &= c.y > c.w;
        all_near &= c.z < 0.0;
        all_far &= c.z > c.w;
        if c.w <= 1e-4 {
            return true;
        }
        let sx = (c.x / c.w * 0.5 + 0.5) * w;
        let sy = (0.5 - c.y / c.w * 0.5) * h;
        sx_min = sx_min.min(sx);
        sx_max = sx_max.max(sx);
        sy_min = sy_min.min(sy);
        sy_max = sy_max.max(sy);
    }

    if all_left || all_right || all_bottom || all_top || all_near || all_far {
        return false;
    }
    (sx_max - sx_min).max(sy_max - sy_min) >= 0.4
}

/// 填充单网格的投影与每顶点漫反射亮度缓存（对非均匀缩放矩阵自动采用正规矩阵 $M_3^{-T}$，并按 `(mesh, M_3)` 缓存万管重复方向光照）
fn prepare_mesh_scratch(
    size: [usize; 2],
    vp: Mat4,
    light_dir: Vec3,
    need_world: bool,
    mesh: &CadMesh,
    xform: Mat4,
    scratch: &mut RasterScratch,
) {
    let wf = size[0] as f32;
    let hf = size[1] as f32;
    let mvp = vp * xform;
    let verts = &mesh.vertices;

    scratch.projected.clear();
    scratch.projected.reserve(verts.len());
    if need_world {
        scratch.world_pos.clear();
        scratch.world_pos.reserve(verts.len());
        for v in verts {
            let lp = Vec3::from(v.position);
            scratch.projected.push(project_ndc(mvp, lp, wf, hf));
            scratch.world_pos.push(xform.transform_point3(lp));
        }
    } else {
        for v in verts {
            scratch
                .projected
                .push(project_ndc(mvp, Vec3::from(v.position), wf, hf));
        }
    }

    let m3 = Mat3::from_mat4(xform);
    let m3_bits = mat3_norm_bits(&m3);
    let mesh_ptr = std::ptr::from_ref(mesh) as usize;
    if scratch.last_mesh_ptr == mesh_ptr
        && scratch.last_mesh_vlen == verts.len()
        && scratch.last_mesh_ilen == mesh.indices.len()
        && scratch.last_m3_bits == m3_bits
        && scratch.shaded_u8.len() == verts.len()
    {
        return;
    }

    scratch.shaded_u8.clear();
    scratch.shaded_u8.reserve(verts.len());
    let c0 = m3.x_axis.length_squared();
    let c1 = m3.y_axis.length_squared();
    let c2 = m3.z_axis.length_squared();
    let is_uniform_orthogonal = (c0 - c1).abs() < 1e-4 * c0.max(1.0)
        && (c1 - c2).abs() < 1e-4 * c1.max(1.0)
        && m3.x_axis.dot(m3.y_axis).abs() < 1e-4 * c0.max(1.0)
        && m3.y_axis.dot(m3.z_axis).abs() < 1e-4 * c1.max(1.0)
        && m3.z_axis.dot(m3.x_axis).abs() < 1e-4 * c2.max(1.0);

    if is_uniform_orthogonal {
        // 等比正交刚体快速路径：免除每顶点正规矩阵乘法
        let local_light = m3.transpose().mul_vec3(light_dir).normalize_or_zero();
        for v in verts {
            let n = Vec3::from(v.normal);
            let diff = (n.dot(local_light).abs() * 0.62 + 0.38).clamp(0.0, 1.0);
            scratch.shaded_u8.push((diff * 255.0) as u8);
        }
    } else {
        // 非均匀缩放（如 R=9.5, L=3000 换热管）：必须经逆转置正规矩阵并逐顶点归一化世界法线
        let det = m3.determinant();
        let normal_mat = if det.abs() > 1e-12 {
            m3.inverse().transpose()
        } else {
            m3
        };
        for v in verts {
            let n_world = normal_mat
                .mul_vec3(Vec3::from(v.normal))
                .normalize_or_zero();
            let diff = (n_world.dot(light_dir).abs() * 0.62 + 0.38).clamp(0.0, 1.0);
            scratch.shaded_u8.push((diff * 255.0) as u8);
        }
    }
    scratch.last_mesh_ptr = mesh_ptr;
    scratch.last_mesh_vlen = verts.len();
    scratch.last_mesh_ilen = mesh.indices.len();
    scratch.last_m3_bits = m3_bits;
}

#[allow(clippy::too_many_arguments)]
fn rasterize_mesh_direct(
    raw_pixels: &mut [u8],
    depth_buf: &mut [f32],
    w: usize,
    h: usize,
    vp: Mat4,
    light_dir: Vec3,
    clip_equations: &[[f32; 4]],
    mesh: &CadMesh,
    xform: Mat4,
    rgba: [f32; 4],
    cull_back: bool,
    scratch: &mut RasterScratch,
) {
    if mesh.vertices.is_empty() || mesh.indices.len() < 3 {
        return;
    }
    let need_world = !clip_equations.is_empty();
    prepare_mesh_scratch([w, h], vp, light_dir, need_world, mesh, xform, scratch);

    let alpha_u8 = (rgba[3] * 255.0).clamp(0.0, 255.0) as u8;
    for tri in mesh.indices.as_chunks::<3>().0 {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let (Some(Some(s0)), Some(Some(s1)), Some(Some(s2))) = (
            scratch.projected.get(i0).copied(),
            scratch.projected.get(i1).copied(),
            scratch.projected.get(i2).copied(),
        ) else {
            continue;
        };

        let area = (s1.x - s0.x) * (s2.y - s0.y) - (s1.y - s0.y) * (s2.x - s0.x);
        if cull_back {
            if area >= -0.05 {
                continue;
            }
        } else if area.abs() < 0.05 {
            continue;
        }

        if need_world
            && let (Some(&p0), Some(&p1), Some(&p2)) = (
                scratch.world_pos.get(i0),
                scratch.world_pos.get(i1),
                scratch.world_pos.get(i2),
            )
        {
            let c = (p0 + p1 + p2) * (1.0 / 3.0);
            let clipped = clip_equations.iter().any(|eq| {
                let n = Vec3::new(eq[0], eq[1], eq[2]);
                n.length_squared() > 0.25 && n.dot(c) > eq[3]
            });
            if clipped {
                continue;
            }
        }

        let avg_d = (u16::from(scratch.shaded_u8.get(i0).copied().unwrap_or(160))
            + u16::from(scratch.shaded_u8.get(i1).copied().unwrap_or(160))
            + u16::from(scratch.shaded_u8.get(i2).copied().unwrap_or(160)))
            as f32
            * (1.0 / (3.0 * 255.0));
        let shaded = [
            (rgba[0] * avg_d * 255.0).clamp(0.0, 255.0) as u8,
            (rgba[1] * avg_d * 255.0).clamp(0.0, 255.0) as u8,
            (rgba[2] * avg_d * 255.0).clamp(0.0, 255.0) as u8,
            alpha_u8,
        ];

        rasterize_triangle_fast(raw_pixels, depth_buf, w, h, s0, s1, s2, area, shaded);
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_mesh_screen_tris(
    chunk: &mut ChunkTriangles,
    w: usize,
    h: usize,
    vp: Mat4,
    light_dir: Vec3,
    clip_equations: &[[f32; 4]],
    mesh: &CadMesh,
    xform: Mat4,
    rgba: [f32; 4],
    cull_back: bool,
    scratch: &mut RasterScratch,
) {
    if mesh.vertices.is_empty() || mesh.indices.len() < 3 {
        return;
    }
    let need_world = !clip_equations.is_empty();
    prepare_mesh_scratch([w, h], vp, light_dir, need_world, mesh, xform, scratch);

    let wf = w as f32;
    let hf = h as f32;
    let w_max = (w - 1) as f32;
    let h_max = (h - 1) as f32;
    let alpha_u8 = (rgba[3] * 255.0).clamp(0.0, 255.0) as u8;

    for tri in mesh.indices.as_chunks::<3>().0 {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let (Some(Some(s0)), Some(Some(s1)), Some(Some(s2))) = (
            scratch.projected.get(i0).copied(),
            scratch.projected.get(i1).copied(),
            scratch.projected.get(i2).copied(),
        ) else {
            continue;
        };

        let area = (s1.x - s0.x) * (s2.y - s0.y) - (s1.y - s0.y) * (s2.x - s0.x);
        if cull_back {
            if area >= -0.05 {
                continue;
            }
        } else if area.abs() < 0.05 {
            continue;
        }

        let min_xf = s0.x.min(s1.x).min(s2.x).floor();
        let max_xf = s0.x.max(s1.x).max(s2.x).ceil();
        let min_yf = s0.y.min(s1.y).min(s2.y).floor();
        let max_yf = s0.y.max(s1.y).max(s2.y).ceil();
        if max_xf < 0.0 || max_yf < 0.0 || min_xf >= wf || min_yf >= hf {
            continue;
        }
        let min_x = min_xf.max(0.0) as usize;
        let max_x = max_xf.min(w_max) as usize;
        let min_y = min_yf.max(0.0) as usize;
        let max_y = max_yf.min(h_max) as usize;
        if min_x > max_x || min_y > max_y {
            continue;
        }

        if need_world
            && let (Some(&p0), Some(&p1), Some(&p2)) = (
                scratch.world_pos.get(i0),
                scratch.world_pos.get(i1),
                scratch.world_pos.get(i2),
            )
        {
            let c = (p0 + p1 + p2) * (1.0 / 3.0);
            let clipped = clip_equations.iter().any(|eq| {
                let n = Vec3::new(eq[0], eq[1], eq[2]);
                n.length_squared() > 0.25 && n.dot(c) > eq[3]
            });
            if clipped {
                continue;
            }
        }

        let avg_d = (u16::from(scratch.shaded_u8.get(i0).copied().unwrap_or(160))
            + u16::from(scratch.shaded_u8.get(i1).copied().unwrap_or(160))
            + u16::from(scratch.shaded_u8.get(i2).copied().unwrap_or(160)))
            as f32
            * (1.0 / (3.0 * 255.0));
        let shaded = [
            (rgba[0] * avg_d * 255.0).clamp(0.0, 255.0) as u8,
            (rgba[1] * avg_d * 255.0).clamp(0.0, 255.0) as u8,
            (rgba[2] * avg_d * 255.0).clamp(0.0, 255.0) as u8,
            alpha_u8,
        ];

        let tri_idx = chunk.tris.len() as u32;
        chunk.tris.push(ScreenTri {
            a: s0,
            b: s1,
            c: s2,
            area,
            rgba: shaded,
            min_x: min_x as u32,
            max_x: max_x as u32,
            min_y: min_y as u32,
            max_y: max_y as u32,
        });
        let band_lo = min_y / PARALLEL_BAND_HEIGHT;
        let band_hi = (max_y / PARALLEL_BAND_HEIGHT).min(chunk.band_bins.len().saturating_sub(1));
        for bin in &mut chunk.band_bins[band_lo..=band_hi] {
            bin.push(tri_idx);
        }
    }
}

/// 将无头 CPU 渲染结果编码为 PNG 字节流（可用于写入 `.ghpv` `preview/viewport.png` 等）
pub fn render_headless_png_bytes(
    scene: &EvaluatedScene,
    state: &ViewportState,
    work_mode: WorkMode,
    selected: Option<NodeId>,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    let img = render_headless_image(scene, state, work_mode, selected, width, height);
    let mut buf = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
        .map_err(|e| format!("编码无头渲染 PNG 失败: {e}"))?;
    Ok(buf)
}

/// 将无头 CPU 渲染结果落盘为 PNG 文件（供服务器 API 或 CI 回归使用）
pub fn save_headless_png(
    scene: &EvaluatedScene,
    state: &ViewportState,
    work_mode: WorkMode,
    selected: Option<NodeId>,
    width: u32,
    height: u32,
    path: &Path,
) -> Result<(), String> {
    let img = render_headless_image(scene, state, work_mode, selected, width, height);
    img.save(path)
        .map_err(|e| format!("保存无头渲染图失败: {e}"))
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t).clamp(0.0, 255.0) as u8
}

#[inline]
fn project_ndc(vp: Mat4, p: Vec3, w: f32, h: f32) -> Option<Vec3> {
    let c = vp * p.extend(1.0);
    if c.w <= 1e-4 {
        return None;
    }
    let inv_w = 1.0 / c.w;
    Some(Vec3::new(
        (c.x * inv_w * 0.5 + 0.5) * w,
        (0.5 - c.y * inv_w * 0.5) * h,
        c.z * inv_w,
    ))
}
