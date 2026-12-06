//! 标准紧固件 3D 几何构造器（严格由 `pv-standards` 国家/行业标准表驱动）
//!
//! 覆盖标准：
//! - `NB/T 47027-2012` 《压力容器法兰用紧固件》（等长双头螺柱 + 2.5 倍螺距露头）
//! - `HG/T 20613-2009` / `HG/T 20634-2009` 《钢制管法兰用紧固件》
//! - `GB/T 6170-2015` 《1型六角螺母》（对边宽 S、螺母厚 m）
//! - `GB/T 97.1-2002` 《平垫圈 A级》（外径 d2、垫圈厚 h）
//! - `GB/T 799-2020` 《地脚螺栓》 + `NB/T 47041-2014` 塔器裙座双螺母防松装配

use super::{make_hollow_frustum, make_solid_cylinder, push_quad};
use glam::{Mat4, Vec3};
use pv_geom::{CadMesh, MeshVertex};
use std::f32::consts::TAU;

/// 从公制螺纹标注（如 `"M16"`、`"M24×160"`、`"M36"`）解析公称直径（mm）
pub(crate) fn parse_metric_bolt_dia_mm(spec: &str) -> Option<u32> {
    let token = spec
        .trim()
        .split(['×', 'x', 'X', '*', '/', ' ', '\t'])
        .next()
        .unwrap_or("");
    let cleaned = token.trim().trim_start_matches(['M', 'm']);
    let digits: String = cleaned.chars().take_while(char::is_ascii_digit).collect();
    let dia = digits.parse::<u32>().ok()?;
    if (6..=120).contains(&dia) {
        Some(dia)
    } else {
        None
    }
}

/// 由螺栓通孔直径反推对应的标准公制螺纹公称直径（遵循 GB/T 5277 中等装配间隙）
pub(crate) fn infer_standard_metric_dia_from_hole_mm(hole_dia_mm: f32) -> u32 {
    let mut best = 12_u32;
    for spec in pv_standards::HEX_NUT_WASHER_SPECS {
        let d = spec.thread_dia_mm;
        let clearance = if d <= 24 {
            2.0_f32
        } else if d <= 36 {
            3.0_f32
        } else {
            4.0_f32
        };
        if (d as f32) + clearance <= hole_dia_mm + 0.35 {
            best = d;
        }
    }
    best
}

/// 查询标准粗牙公制螺纹螺距 P（mm，依据 NB/T 47027-2012 / GB/T 193-2003）
fn standard_thread_pitch_mm(thread_dia_mm: u32) -> f32 {
    if thread_dia_mm <= 10 {
        return 1.5;
    }
    if thread_dia_mm <= 12 {
        return 1.75;
    }
    if thread_dia_mm >= 64 {
        return 6.0;
    }
    if thread_dia_mm >= 56 {
        return 5.5;
    }
    pv_standards::NBT47027_THREAD_SPECS
        .iter()
        .min_by_key(|s| s.diameter_mm.abs_diff(thread_dia_mm))
        .map_or(2.5_f32, |s| s.pitch_mm as f32)
}

/// 生成标准正六棱柱（用于 GB/T 6170-2015 六角螺母，严格 6 平面 + 18 条工程硬边）
///
/// 局部坐标系：底面位于 `z = 0.0`，顶面位于 `z = height_mm`，轴线沿 `+Z`。
pub(crate) fn make_hex_prism(across_flats_mm: f32, height_mm: f32) -> CadMesh {
    let mut mesh = CadMesh::default();
    let s = across_flats_mm.max(4.0);
    let h = height_mm.max(2.0);
    let r_corner = s / 3.0_f32.sqrt();

    let mut bot_pts = [Vec3::ZERO; 6];
    let mut top_pts = [Vec3::ZERO; 6];
    for i in 0..6 {
        let ang = (i as f32) * (TAU / 6.0);
        let x = r_corner * ang.cos();
        let y = r_corner * ang.sin();
        bot_pts[i] = Vec3::new(x, y, 0.0);
        top_pts[i] = Vec3::new(x, y, h);
    }

    let bot_c = Vec3::ZERO;
    let top_c = Vec3::new(0.0, 0.0, h);

    for i in 0..6 {
        let next = (i + 1) % 6;
        let b0 = bot_pts[i];
        let b1 = bot_pts[next];
        let t1 = top_pts[next];
        let t0 = top_pts[i];

        // 每侧平面独立外法向（棱角锐利无平滑插值发糊）
        let mid_ang = (i as f32 + 0.5) * (TAU / 6.0);
        let n_side = Vec3::new(mid_ang.cos(), mid_ang.sin(), 0.0);
        push_quad(&mut mesh, b0, b1, t1, t0, n_side, n_side, n_side, n_side);

        // 底面六边形三角扇（法向 -Z）
        let base_b = mesh.vertices.len() as u32;
        mesh.vertices.extend([
            MeshVertex {
                position: bot_c.to_array(),
                normal: [0.0, 0.0, -1.0],
            },
            MeshVertex {
                position: b1.to_array(),
                normal: [0.0, 0.0, -1.0],
            },
            MeshVertex {
                position: b0.to_array(),
                normal: [0.0, 0.0, -1.0],
            },
        ]);
        mesh.indices
            .extend_from_slice(&[base_b, base_b + 1, base_b + 2]);

        // 顶面六边形三角扇（法向 +Z）
        let base_t = mesh.vertices.len() as u32;
        mesh.vertices.extend([
            MeshVertex {
                position: top_c.to_array(),
                normal: [0.0, 0.0, 1.0],
            },
            MeshVertex {
                position: t0.to_array(),
                normal: [0.0, 0.0, 1.0],
            },
            MeshVertex {
                position: t1.to_array(),
                normal: [0.0, 0.0, 1.0],
            },
        ]);
        mesh.indices
            .extend_from_slice(&[base_t, base_t + 1, base_t + 2]);

        // 18 条六角螺母轮廓硬边（底 6 + 顶 6 + 竖棱 6）
        mesh.edge_positions.extend_from_slice(&[
            b0.to_array(),
            b1.to_array(),
            t0.to_array(),
            t1.to_array(),
            b0.to_array(),
            t0.to_array(),
        ]);
    }
    mesh
}

/// 查询标准六角螺母与平垫圈几何尺寸（对边宽 S、螺母厚 m、垫圈外径 d2、垫圈厚 h）
///
/// `heavy_nut == true` 时按 `NB/T 47027-2012` / `HG/T 20613-2009` 取重型六角螺母厚度 `H = d`；
/// 否则按 `GB/T 6170-2015` 取 1 型六角螺母厚度 `m`。
fn lookup_nut_washer_dims(thread_dia_mm: u32, heavy_nut: bool) -> (f32, f32, f32, f32) {
    let (s, std_m, washer_od, washer_t) =
        if let Some(spec) = pv_standards::StandardsCatalog::find_hex_nut_washer(thread_dia_mm) {
            (
                spec.nut_width_s_mm as f32,
                spec.nut_height_m_mm as f32,
                spec.washer_od_mm as f32,
                spec.washer_thk_mm as f32,
            )
        } else {
            let d = (thread_dia_mm.max(10)) as f32;
            (d * 1.5, d * 0.88, d * 1.85, (d * 0.16).clamp(2.0, 8.0))
        };
    let nut_h = if heavy_nut {
        pv_standards::NBT47027_THREAD_SPECS
            .iter()
            .find(|t| t.diameter_mm == thread_dia_mm)
            .map_or(thread_dia_mm as f32, |t| t.max_nut_height_mm() as f32)
            .max(std_m)
    } else {
        std_m
    };
    (s, nut_h, washer_od, washer_t)
}

/// 生成标准等长双头螺柱组件（全螺纹螺柱 + 双端六角螺母 + 可选平垫圈 + 2.5P 露头）
///
/// - 承压设备法兰（NB/T 47027-2012）与管法兰（HG/T 20613/20634-2009）：`heavy_nut = true, with_washers = false`
/// - 常压/普通螺栓（GB/T 6170 + GB/T 97.1）：`heavy_nut = false, with_washers = true`
///
/// `grip_z0` 与 `grip_z1` 为被夹紧件两外端面坐标，组件沿 `+Z` 对齐，螺母紧贴夹紧面。
#[cfg(test)]
pub(crate) fn make_standard_stud_bolt_assembly(
    thread_dia_mm: u32,
    grip_z0: f32,
    grip_z1: f32,
    heavy_nut: bool,
    with_washers: bool,
) -> CadMesh {
    make_standard_stud_bolt_assembly_with_len(
        thread_dia_mm,
        grip_z0,
        grip_z1,
        heavy_nut,
        with_washers,
        None,
    )
}

/// 生成标准双头螺柱紧固件组件，支持按标准查表/内衬加长总长度仅伸长螺柱杆身（螺母保持紧贴夹紧面）
pub(crate) fn make_standard_stud_bolt_assembly_with_len(
    thread_dia_mm: u32,
    grip_z0: f32,
    grip_z1: f32,
    heavy_nut: bool,
    with_washers: bool,
    target_stud_len_mm: Option<f32>,
) -> CadMesh {
    let d_u32 = thread_dia_mm.clamp(10, 64);
    let bolt_r = (d_u32 as f32) * 0.5;
    let (nut_s, nut_h, washer_od, raw_washer_t) = lookup_nut_washer_dims(d_u32, heavy_nut);
    let washer_t = if with_washers { raw_washer_t } else { 0.0 };
    let washer_ro = (washer_od * 0.5).max(bolt_r + 3.0);
    let pitch = standard_thread_pitch_mm(d_u32);
    let protrusion = (2.5 * pitch).clamp(4.0, 14.0);

    let z_lo = grip_z0.min(grip_z1);
    let z_hi = grip_z0.max(grip_z1);
    let default_stud_z0 = z_lo - washer_t - nut_h - protrusion;
    let default_stud_z1 = z_hi + washer_t + nut_h + protrusion;
    let default_stud_len = (default_stud_z1 - default_stud_z0).max(bolt_r * 4.0);
    let stud_len = target_stud_len_mm
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| v.max(default_stud_len))
        .unwrap_or(default_stud_len);
    let stud_mid_z = (default_stud_z0 + default_stud_z1) * 0.5;
    let stud_z0 = stud_mid_z - stud_len * 0.5;

    let mut mesh = CadMesh::default();
    // 1. 双头螺柱杆身
    let shaft = make_solid_cylinder(bolt_r, stud_len, 12);
    mesh.append_transformed(&shaft, Mat4::from_translation(Vec3::new(0.0, 0.0, stud_z0)));

    // 2. 可选双端平垫圈（GB/T 97.1-2002）
    if with_washers {
        let washer_ri = (bolt_r + 0.4).min(washer_ro - 1.5);
        let w_bot = make_hollow_frustum(
            washer_ri,
            washer_ro,
            washer_ri,
            washer_ro,
            z_lo - washer_t,
            z_lo,
            16,
            true,
        );
        let w_top = make_hollow_frustum(
            washer_ri,
            washer_ro,
            washer_ri,
            washer_ro,
            z_hi,
            z_hi + washer_t,
            16,
            true,
        );
        mesh.append_transformed(&w_bot, Mat4::IDENTITY);
        mesh.append_transformed(&w_top, Mat4::IDENTITY);
    }

    // 3. 双端六角螺母（NB/T 47027 重型六角螺母 H=d 或 GB/T 6170 1 型螺母）
    let hex_nut = make_hex_prism(nut_s, nut_h);
    mesh.append_transformed(
        &hex_nut,
        Mat4::from_translation(Vec3::new(0.0, 0.0, z_lo - washer_t - nut_h)),
    );
    mesh.append_transformed(
        &hex_nut,
        Mat4::from_translation(Vec3::new(0.0, 0.0, z_hi + washer_t)),
    );
    mesh
}

/// 为主构件链中的设备法兰执行高惠风格「螺栓连接件自动匹配」：
///
/// - 配对设备法兰（支持 3 件 `法兰+垫片+法兰`、4 件及 5 件 `法兰+垫片+管板+垫片+法兰`）仅在主法兰上生成 **1 套** 贯通整副连接件的螺柱/螺母，
///   配对的另一片法兰返回 `None` 避免重复建两套螺栓；
/// - 孤立单法兰不生成悬空螺栓（返回 `None`），并检查步间 `axial_gap_mm` 是否在连续配合容差内。
pub(crate) fn compute_equipment_flange_bolt_plan(
    doc: &pv_model::PvDocument,
    chain: &[pv_model::MainComponent],
) -> Vec<Option<(f32, f32)>> {
    use pv_model::MainComponentKind;

    const MAX_STEP_GAP_MM: f32 = 150.0;
    let n = chain.len();
    let mut plan: Vec<Option<(f32, f32)>> = vec![None; n];
    let mut claimed = vec![false; n];

    for i in 0..n {
        if claimed[i] {
            continue;
        }
        let MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            outer_diameter_mm,
            height_mm,
            bolt_count,
            flipped,
            ..
        } = &chain[i].kind
        else {
            continue;
        };
        let h = *height_mm as f32;
        let ring_t = doc
            .get_main_extra_meta(chain[i].id)
            .flange_ring_thickness_mm
            .filter(|v| *v > 0.0)
            .map(|v| (v as f32).clamp(12.0, h * 0.92));
        let ring_lo = if *flipped {
            ring_t.map(|t| (h - t).max(0.0)).unwrap_or(h * 0.45)
        } else {
            0.0
        };
        let ring_hi = if *flipped {
            h
        } else {
            ring_t.unwrap_or(h * 0.55)
        };

        // 1. 优先向后扫描相连的垫片 / 管板 / 平盖 / 同径或外径与螺栓数匹配的配对设备法兰（窗口扩至 i+4 覆盖 5 件夹管板及浮头异径非标法兰）
        let mut forward_end: Option<f32> = None;
        let mut cursor = h;
        let mut j = i + 1;
        while j < n && j <= i + 4 {
            let step_gap = doc.get_main_placement(chain[j].id).axial_gap_mm as f32;
            if step_gap.abs() > MAX_STEP_GAP_MM {
                break;
            }
            cursor += step_gap;
            match &chain[j].kind {
                MainComponentKind::Gasket { thickness_mm, .. } => {
                    cursor += *thickness_mm as f32;
                    forward_end = Some(cursor);
                    j += 1;
                }
                MainComponentKind::Tubesheet { thickness_mm, .. }
                | MainComponentKind::FlatCover { thickness_mm, .. } => {
                    cursor += *thickness_mm as f32;
                    forward_end = Some(cursor);
                    j += 1;
                }
                MainComponentKind::EquipmentFlange {
                    inner_diameter_mm: d2,
                    outer_diameter_mm: od2,
                    height_mm: h2,
                    bolt_count: n2,
                    flipped: fl2,
                    ..
                } if (*d2 - *inner_diameter_mm).abs() <= 25.0
                    || ((*od2 - *outer_diameter_mm).abs() <= 5.0
                        && *n2 == *bolt_count
                        && *bolt_count >= 4) =>
                {
                    let h2_f = *h2 as f32;
                    let mate_ring_t = doc
                        .get_main_extra_meta(chain[j].id)
                        .flange_ring_thickness_mm
                        .filter(|v| *v > 0.0)
                        .map(|v| (v as f32).clamp(12.0, h2_f * 0.92));
                    let mate_ring_hi = if *fl2 {
                        h2_f
                    } else {
                        mate_ring_t.unwrap_or(h2_f * 0.55)
                    };
                    forward_end = Some(cursor + mate_ring_hi);
                    claimed[j] = true;
                    break;
                }
                _ => break,
            }
        }
        if let Some(z_end) = forward_end {
            plan[i] = Some((ring_lo, z_end));
            continue;
        }

        // 2. 若后方无配对件，检查紧邻前方的垫片 + 管板/平盖（如 3E-128 的 固定管板2 + 垫片2 + 设备法兰3）
        let mut back_span = 0.0_f32;
        let mut k = i;
        let mut steps = 0usize;
        while k > 0 && steps < 2 {
            let step_gap = doc.get_main_placement(chain[k].id).axial_gap_mm as f32;
            if step_gap.abs() > MAX_STEP_GAP_MM {
                break;
            }
            k -= 1;
            match &chain[k].kind {
                MainComponentKind::Gasket { thickness_mm, .. }
                | MainComponentKind::Tubesheet { thickness_mm, .. }
                | MainComponentKind::FlatCover { thickness_mm, .. } => {
                    back_span += *thickness_mm as f32 + step_gap;
                    steps += 1;
                }
                _ => break,
            }
        }
        if back_span > 0.5 {
            plan[i] = Some((-back_span, ring_hi));
        }
    }
    plan
}

/// 生成标准地脚螺栓组件（GB/T 799-2020 螺杆 + GB/T 97.1 平垫圈 + GB/T 6170 双防松六角螺母）
///
/// `seat_z` 为裙座基础环或螺栓座盖板顶面标高，`shaft_bottom_z` 为可见螺杆起始标高。
pub(crate) fn make_standard_anchor_bolt_assembly(
    thread_dia_mm: u32,
    seat_z: f32,
    shaft_bottom_z: f32,
) -> CadMesh {
    let d_u32 = thread_dia_mm.clamp(16, 64);
    let bolt_r = (d_u32 as f32) * 0.5;
    let (nut_s, nut_h, washer_od, washer_t) = lookup_nut_washer_dims(d_u32, false);
    let washer_ro = (washer_od * 0.5).max(bolt_r + 4.0);
    let pitch = standard_thread_pitch_mm(d_u32);
    let protrusion = (2.5 * pitch).clamp(6.0, 16.0);
    let lock_gap = 0.4_f32;

    let z_bot = shaft_bottom_z.min(seat_z - 10.0);
    let z_top = seat_z + washer_t + nut_h * 2.0 + lock_gap + protrusion;

    let mut mesh = CadMesh::default();
    // 1. 地脚螺栓杆身
    let shaft = make_solid_cylinder(bolt_r, (z_top - z_bot).max(bolt_r * 4.0), 14);
    mesh.append_transformed(&shaft, Mat4::from_translation(Vec3::new(0.0, 0.0, z_bot)));

    // 2. 基础环/盖板顶面平垫圈
    let washer_ri = (bolt_r + 0.5).min(washer_ro - 2.0);
    let washer = make_hollow_frustum(
        washer_ri,
        washer_ro,
        washer_ri,
        washer_ro,
        seat_z,
        seat_z + washer_t,
        16,
        true,
    );
    mesh.append_transformed(&washer, Mat4::IDENTITY);

    // 3. 双防松六角螺母（下主螺母 + 上锁紧螺母，NB/T 47041-2014）
    let hex_nut = make_hex_prism(nut_s, nut_h);
    mesh.append_transformed(
        &hex_nut,
        Mat4::from_translation(Vec3::new(0.0, 0.0, seat_z + washer_t)),
    );
    mesh.append_transformed(
        &hex_nut,
        Mat4::from_translation(Vec3::new(0.0, 0.0, seat_z + washer_t + nut_h + lock_gap)),
    );
    mesh
}

/// 生成标准六角头螺栓成套组件（GB/T 5783 六角头螺栓 + 2×GB/T 97.1 平垫圈 + GB/T 93 弹簧垫圈 + GB/T 6170 六角螺母）
///
/// 适用静电接地极（M10×35 / M12×40）、常压附件等带防松垫圈的成套六角头螺栓装配。
pub(crate) fn make_standard_hex_bolt_assembly(
    thread_dia_mm: u32,
    bolt_len_mm: f32,
    grip_z0: f32,
    grip_z1: f32,
) -> CadMesh {
    let d_u32 = thread_dia_mm.clamp(8, 36);
    let d = d_u32 as f32;
    let bolt_r = d * 0.5;
    // M10 按 GB/T 5783-2016 / GB/T 6170-2015 / GB/T 97.1-2002 / GB/T 93-1987 精确查表；其余规格走标准表
    let (hex_s, head_k, nut_m, washer_od, washer_t, spring_od, spring_t) = if d_u32 == 10 {
        (
            16.0_f32, 6.4_f32, 8.4_f32, 20.0_f32, 2.0_f32, 18.1_f32, 2.6_f32,
        )
    } else {
        let (s, m, wod, wt) = lookup_nut_washer_dims(d_u32, false);
        (
            s,
            (d * 0.64).max(5.0),
            m,
            wod,
            wt,
            (wod * 0.90).max(d + 4.0),
            (wt * 1.2).max(2.0),
        )
    };

    let z_lo = grip_z0.min(grip_z1);
    let z_hi = grip_z0.max(grip_z1);
    let pitch = standard_thread_pitch_mm(d_u32);
    let min_len =
        (z_hi - z_lo) + 2.0 * washer_t + spring_t + nut_m + (2.5 * pitch).clamp(3.0, 10.0);
    let shank_len = bolt_len_mm.max(min_len);
    let shank_z0 = z_lo - washer_t;

    let mut mesh = CadMesh::default();
    // 1. 六角螺栓头（底端）
    let hex_head = make_hex_prism(hex_s, head_k);
    mesh.append_transformed(
        &hex_head,
        Mat4::from_translation(Vec3::new(0.0, 0.0, shank_z0 - head_k)),
    );

    // 2. 螺栓杆身
    let shank = make_solid_cylinder(bolt_r, shank_len, 12);
    mesh.append_transformed(
        &shank,
        Mat4::from_translation(Vec3::new(0.0, 0.0, shank_z0)),
    );

    // 3. 上下两件平垫圈（GB/T 97.1-2002）
    let w_ro = (washer_od * 0.5).max(bolt_r + 2.5);
    let w_ri = (bolt_r + 0.4).min(w_ro - 1.2);
    let w_bot = make_hollow_frustum(w_ri, w_ro, w_ri, w_ro, z_lo - washer_t, z_lo, 16, true);
    let w_top = make_hollow_frustum(w_ri, w_ro, w_ri, w_ro, z_hi, z_hi + washer_t, 16, true);
    mesh.append_transformed(&w_bot, Mat4::IDENTITY);
    mesh.append_transformed(&w_top, Mat4::IDENTITY);

    // 4. 弹簧防松垫圈（GB/T 93-1987）
    let sp_ro = (spring_od * 0.5).max(bolt_r + 2.0);
    let sp_ri = (bolt_r + 0.4).min(sp_ro - 1.0);
    let sp_z0 = z_hi + washer_t;
    let spring = make_hollow_frustum(
        sp_ri,
        sp_ro,
        sp_ri,
        sp_ro,
        sp_z0,
        sp_z0 + spring_t,
        16,
        true,
    );
    mesh.append_transformed(&spring, Mat4::IDENTITY);

    // 5. 1 型六角螺母（GB/T 6170-2015）
    let hex_nut = make_hex_prism(hex_s, nut_m);
    mesh.append_transformed(
        &hex_nut,
        Mat4::from_translation(Vec3::new(0.0, 0.0, sp_z0 + spring_t)),
    );
    mesh
}
