//! 国标支座、吊耳、型钢加强圈、铭牌支架与盘管支撑细部 3D 几何构造器
//!
//! 集中落实以下国标级三维几何纠偏：
//! 1. `NB/T 47065.3-2018` 耳式支座（A/B/C 型）：弧形贴壳垫板 + B 型保温退让外挑 + 斜切梯形双立筋（留足地脚扳手空间）+ 开孔底板 + 全宽顶盖板；
//! 2. `HG/T 21574-2018` SP 型侧壁板式吊耳：跨环缝贴壁长垫板 + 切向竖立带弧头主板（径向销孔+双面补强凸台）+ 封头侧水平支撑板及中央立筋；
//! 3. `StiffeningRing` 全截面型钢加强圈（T型钢 / 角钢 / 槽钢 / 工字钢真实翼缘环）；
//! 4. `SupportLeg`（修正 A/B/C 型式映射、角钢 L 截面、弧面垫板与底板加劲肋/开孔）；
//! 5. `NameplateAndGround` 折弯 U 型钣金支架与独立接地板、`coil` U 型卡子支撑及分段保温支承圈。

use crate::main_parts::{shell_local_inner_radius_mm, shell_wall_thickness_mm};
use crate::mesh_builders::{make_box, make_hollow_frustum, make_solid_cylinder, push_quad};
use glam::{Mat4, Quat, Vec3, Vec4};
use pv_geom::{CadMesh, MeshVertex};
use pv_model::{
    Attachment, AttachmentExtraSpec, AttachmentKind, LegType, MainComponent, MainComponentKind,
    StiffeningRingSection,
};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// 构造贴合容器外壁曲率的分段弧形垫板（轴向高度 `pad_h`，切向弧宽 `pad_w`，壁厚 `pad_t`）
#[must_use]
pub(crate) fn make_curved_shell_pad(
    shell_r_out: f32,
    pad_t: f32,
    pad_w: f32,
    pad_h: f32,
    z_center: f32,
    segs: usize,
) -> CadMesh {
    let n_segs = segs.clamp(4, 16);
    let r_mid = shell_r_out + pad_t * 0.5;
    let total_ang = (pad_w / r_mid.max(40.0)).clamp(0.02, PI * 0.8);
    let seg_chord = (total_ang * r_mid / n_segs as f32) * 1.06;
    let seg_box = make_box(pad_t, seg_chord.max(4.0), pad_h);
    let mut mesh = CadMesh::default();
    for i in 0..n_segs {
        let theta = ((i as f32 + 0.5) / n_segs as f32 - 0.5) * total_ang;
        let xf =
            Mat4::from_rotation_z(theta) * Mat4::from_translation(Vec3::new(r_mid, 0.0, z_center));
        mesh.append_transformed(&seg_box, xf);
    }
    mesh
}

/// 沿局部 Z `[z_min..z_max]` 解析拉伸 CCW 凸多边形为轻量水密棱柱（每 5 边形仅 16 三角面）
#[must_use]
fn make_convex_poly_prism(pts: &[(f32, f32)], z_min: f32, z_max: f32) -> CadMesh {
    let mut mesh = CadMesh::default();
    let n = pts.len();
    if n < 3 || z_max <= z_min {
        return mesh;
    }
    let top_base = mesh.vertices.len() as u32;
    for &(x, y) in pts {
        mesh.vertices.push(MeshVertex {
            position: [x, y, z_max],
            normal: [0.0, 0.0, 1.0],
        });
    }
    let bot_base = mesh.vertices.len() as u32;
    for &(x, y) in pts {
        mesh.vertices.push(MeshVertex {
            position: [x, y, z_min],
            normal: [0.0, 0.0, -1.0],
        });
    }
    for i in 1..(n - 1) {
        mesh.indices
            .extend_from_slice(&[top_base, top_base + i as u32, top_base + i as u32 + 1]);
        mesh.indices
            .extend_from_slice(&[bot_base, bot_base + i as u32 + 1, bot_base + i as u32]);
    }
    for i in 0..n {
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[(i + 1) % n];
        let mut edge_n = Vec3::new(y1 - y0, x0 - x1, 0.0);
        if edge_n.length_squared() < 1e-8 {
            continue;
        }
        edge_n = edge_n.normalize();
        push_quad(
            &mut mesh,
            Vec3::new(x0, y0, z_min),
            Vec3::new(x1, y1, z_min),
            Vec3::new(x1, y1, z_max),
            Vec3::new(x0, y0, z_max),
            edge_n,
            edge_n,
            edge_n,
            edge_n,
        );
    }
    mesh
}

/// 沿局部 Z `[0..z_h]` 拉伸一一对应的外环与内孔环（CCW 等长数组），构建高精度低面数闭合板
#[must_use]
fn make_ring_bridge_prism(outer: &[(f32, f32)], inner: &[(f32, f32)], z_h: f32) -> CadMesh {
    let mut mesh = CadMesh::default();
    let n = outer.len();
    if n < 3 || inner.len() != n || z_h <= 0.0 {
        return mesh;
    }
    let nz_up = Vec3::Z;
    let nz_dn = -Vec3::Z;
    for i in 0..n {
        let j = (i + 1) % n;
        let (ox0, oy0) = outer[i];
        let (ox1, oy1) = outer[j];
        let (ix0, iy0) = inner[i];
        let (ix1, iy1) = inner[j];
        push_quad(
            &mut mesh,
            Vec3::new(ix0, iy0, z_h),
            Vec3::new(ix1, iy1, z_h),
            Vec3::new(ox1, oy1, z_h),
            Vec3::new(ox0, oy0, z_h),
            nz_up,
            nz_up,
            nz_up,
            nz_up,
        );
        push_quad(
            &mut mesh,
            Vec3::new(ox0, oy0, 0.0),
            Vec3::new(ox1, oy1, 0.0),
            Vec3::new(ix1, iy1, 0.0),
            Vec3::new(ix0, iy0, 0.0),
            nz_dn,
            nz_dn,
            nz_dn,
            nz_dn,
        );
        let on = Vec3::new(oy1 - oy0, ox0 - ox1, 0.0).normalize_or_zero();
        push_quad(
            &mut mesh,
            Vec3::new(ox0, oy0, 0.0),
            Vec3::new(ox1, oy1, 0.0),
            Vec3::new(ox1, oy1, z_h),
            Vec3::new(ox0, oy0, z_h),
            on,
            on,
            on,
            on,
        );
        let in_n = Vec3::new(iy0 - iy1, ix1 - ix0, 0.0).normalize_or_zero();
        push_quad(
            &mut mesh,
            Vec3::new(ix0, iy0, z_h),
            Vec3::new(ix1, iy1, z_h),
            Vec3::new(ix1, iy1, 0.0),
            Vec3::new(ix0, iy0, 0.0),
            in_n,
            in_n,
            in_n,
            in_n,
        );
    }
    mesh
}

/// 生成单孔矩形块（矩形 [x_min..x_max]×[y_min..y_max]，内挖圆孔或腰形长圆孔）
#[must_use]
fn make_single_hole_rect_block(
    x_min: f32,
    x_max: f32,
    y_min: f32,
    y_max: f32,
    thk: f32,
    cx: f32,
    cy: f32,
    hole_r: f32,
    slot_half: f32,
) -> CadMesh {
    let seg_n = 16_usize;
    let mut thetas: Vec<f32> = (0..seg_n)
        .map(|i| (i as f32 / seg_n as f32) * TAU - PI)
        .collect();
    for (ax, ay) in [
        (x_max, y_max),
        (x_min, y_max),
        (x_min, y_min),
        (x_max, y_min),
    ] {
        let ang = (ay - cy).atan2(ax - cx);
        if thetas.iter().all(|&t| (t - ang).abs() > 0.03) {
            thetas.push(ang);
        }
    }
    thetas.sort_by(|a, b| a.total_cmp(b));
    let mut outer = Vec::with_capacity(thetas.len());
    let mut inner = Vec::with_capacity(thetas.len());
    for th in thetas {
        let (dy, dx) = th.sin_cos();
        let tx = if dx > 1e-5 {
            (x_max - cx) / dx
        } else if dx < -1e-5 {
            (x_min - cx) / dx
        } else {
            f32::MAX
        };
        let ty = if dy > 1e-5 {
            (y_max - cy) / dy
        } else if dy < -1e-5 {
            (y_min - cy) / dy
        } else {
            f32::MAX
        };
        let t_box = tx.min(ty);
        outer.push((cx + t_box * dx, cy + t_box * dy));
        let ix = cx + hole_r * dx + dx.signum() * slot_half * dx.abs().sqrt();
        let iy = cy + hole_r * dy;
        inner.push((ix.clamp(x_min + 2.0, x_max - 2.0), iy));
    }
    make_ring_bridge_prism(&outer, &inner, thk)
}

/// 生成斜切直角梯形板（用于 B/C 型耳座双立筋，X 为径向外伸 [0..rib_b]，Y 为切向厚度 [-t/2..+t/2]，Z 为高度 [0..rib_h]）
#[must_use]
fn make_trapezoid_ear_rib(
    rib_b: f32,
    rib_h: f32,
    rib_t: f32,
    top_w: f32,
    bot_vert_h: f32,
) -> CadMesh {
    let bx = rib_b.max(40.0);
    let hz = rib_h.max(40.0);
    let tw = top_w.clamp(25.0, bx);
    let vh = bot_vert_h.clamp(12.0, hz * 0.6);
    let pts = [(0.0, 0.0), (bx, 0.0), (bx, vh), (tw, hz), (0.0, hz)];
    let raw = make_convex_poly_prism(&pts, -rib_t * 0.5, rib_t * 0.5);
    let mut out = CadMesh::default();
    out.append_transformed(&raw, Mat4::from_rotation_x(FRAC_PI_2));
    out
}

/// 生成开孔（圆孔或腰形长圆孔）矩形底板（X 为径向 [-b1/2..+b1/2]，Y 为切向 [-l1/2..+l1/2]，Z ∈ [0..thk]）
#[must_use]
fn make_perforated_ear_base_plate(
    base_b1: f32,
    base_l1: f32,
    base_t: f32,
    bolt_offsets_y: &[f32],
    bolt_x_rel: f32,
    hole_r: f32,
    slotted_hole: bool,
) -> CadMesh {
    let hx = base_b1 * 0.5;
    let hy = base_l1 * 0.5;
    if bolt_offsets_y.is_empty() {
        let mut out = CadMesh::default();
        out.append_transformed(
            &make_box(base_b1, base_l1, base_t),
            Mat4::from_translation(Vec3::new(0.0, 0.0, base_t * 0.5)),
        );
        return out;
    }
    let hr = hole_r.clamp(6.0, (hx * 0.45).max(8.0));
    let slot_half = if slotted_hole {
        (hr * 0.85).min(hx * 0.25)
    } else {
        0.0
    };
    let mut ys_sorted = bolt_offsets_y.to_vec();
    ys_sorted.sort_by(|a, b| a.total_cmp(b));
    let mut mesh = CadMesh::default();
    for (idx, &cy) in ys_sorted.iter().enumerate() {
        let y0 = if idx == 0 {
            -hy
        } else {
            0.5 * (ys_sorted[idx - 1] + cy)
        };
        let y1 = if idx + 1 == ys_sorted.len() {
            hy
        } else {
            0.5 * (cy + ys_sorted[idx + 1])
        };
        let cy_clamped = cy.clamp(y0 + hr + 2.0, y1 - hr - 2.0);
        let blk = make_single_hole_rect_block(
            -hx,
            hx,
            y0,
            y1,
            base_t,
            bolt_x_rel.clamp(-hx + hr + 2.0, hx - hr - 2.0),
            cy_clamped,
            hr,
            slot_half,
        );
        mesh.append_transformed(&blk, Mat4::IDENTITY);
    }
    mesh
}

/// 构造 `NB/T 47065.3-2018` 耳式支座 3D 网格与真实体积/表面积，返回 `(世界坐标网格, 实建总体积 m3, 外表面积 m2)`
#[must_use]
pub(crate) fn build_ear_lug_support_geometry(
    parent: &MainComponent,
    parent_radius_mm: f64,
    parent_to_world: Mat4,
    att: &Attachment,
    extra: &AttachmentExtraSpec,
) -> (CadMesh, f64, f64) {
    let AttachmentKind::SupportLug {
        axial_offset_mm,
        count,
        start_angle_deg,
        slotted_hole,
    } = att.kind
    else {
        return (CadMesh::default(), 0.0, 0.0);
    };
    let att_name = att.name.as_str();
    let r_in = shell_local_inner_radius_mm(&parent.kind, axial_offset_mm, parent_radius_mm) as f32;
    let shell_r_out = r_in + shell_wall_thickness_mm(&parent.kind) as f32;
    let dn_u32 = (r_in * 2.0).round().max(300.0) as u32;

    let series_prefix = if extra.sub_mode.trim().eq_ignore_ascii_case("B")
        || att_name.contains("B型")
        || att_name.contains(" B")
    {
        'B'
    } else if extra.sub_mode.trim().eq_ignore_ascii_case("C") || att_name.contains("C型") {
        'C'
    } else {
        'A'
    };
    let std_ear = (!extra.std_model_code.trim().is_empty())
        .then(|| pv_standards::find_ear_lug_detail_by_code(&extra.std_model_code))
        .flatten()
        .or_else(|| {
            pv_standards::EAR_LUG_DETAIL_STANDARDS
                .iter()
                .find(|e| att_name.contains(e.model_code))
        })
        .or_else(|| {
            pv_standards::EAR_LUG_DETAIL_STANDARDS
                .iter()
                .filter(|e| e.model_code.starts_with(series_prefix))
                .min_by_key(|e| {
                    let mid = u32::midpoint(e.dn_min_mm, e.dn_max_mm);
                    let penalty = if (e.dn_min_mm..=e.dn_max_mm).contains(&dn_u32) {
                        0
                    } else {
                        2000
                    };
                    penalty + mid.abs_diff(dn_u32)
                })
        });

    let (
        base_b1,
        base_l1,
        base_t,
        rib_l2,
        rib_t,
        rib_half_y,
        arm_gap,
        total_rib_b,
        pad_b3,
        pad_l3,
        pad_t,
        cap_b4,
        cap_t,
        bolt_s1,
        bolt_pitch_c,
        hole_d,
    ) = if let Some(e) = std_ear {
        let (gap, tot_b) = e.arm_layout_mm(extra.insulation_gap_mm);
        (
            e.base_b1_mm as f32,
            e.base_l1_mm as f32,
            e.base_thk_d1_mm as f32,
            e.rib_l2_mm as f32,
            e.rib_thk_d2_mm as f32,
            e.rib_center_half_span_mm() as f32,
            gap as f32,
            tot_b as f32,
            e.pad_b3_mm as f32,
            e.pad_l3_mm as f32,
            e.pad_thk_d3_mm as f32,
            e.cap_b4_mm as f32,
            e.cap_thk_d4_mm as f32,
            e.bolt_offset_s1_mm as f32,
            e.bolt_pitch_c_mm as f32,
            e.bolt_hole_d_mm as f32,
        )
    } else {
        (
            140.0, 200.0, 14.0, 160.0, 8.0, 62.0, 0.0, 140.0, 250.0, 315.0, 8.0, 0.0, 0.0, 70.0,
            0.0, 24.0,
        )
    };

    let n = count.clamp(2, 8);
    let z0 = axial_offset_mm as f32;
    let bolt_ys: Vec<f32> = if bolt_pitch_c > 1.0 {
        vec![-bolt_pitch_c * 0.5, bolt_pitch_c * 0.5]
    } else {
        vec![0.0]
    };
    let bolt_x_rel = (base_b1 * 0.5 - bolt_s1).clamp(-base_b1 * 0.35, base_b1 * 0.35);

    // 预构建单耳各组件原型网格以高效实例化到各个方位角
    let pad_proto = make_curved_shell_pad(shell_r_out, pad_t, pad_b3, pad_l3, z0 + rib_l2 * 0.5, 8);
    let base_proto = make_perforated_ear_base_plate(
        base_b1,
        base_l1,
        base_t,
        &bolt_ys,
        bolt_x_rel,
        hole_d * 0.5,
        slotted_hole,
    );
    let eff_cap_b4 = if cap_b4 > 1.0 && arm_gap > 1.0 {
        cap_b4.max((arm_gap + 18.0).min(total_rib_b * 0.65))
    } else {
        cap_b4
    };
    let top_cap_w = if eff_cap_b4 > 1.0 {
        eff_cap_b4
    } else {
        (total_rib_b * 0.35).max(40.0)
    };
    let rib_proto = make_trapezoid_ear_rib(
        total_rib_b.max(base_b1),
        rib_l2,
        rib_t,
        top_cap_w,
        (rib_l2 * 0.14).clamp(32.0, 62.0),
    );
    let cap_y = (rib_half_y * 2.0 + rib_t + 24.0).max(eff_cap_b4);
    let cap_proto = (eff_cap_b4 > 1.0 && cap_t > 1.0).then(|| make_box(eff_cap_b4, cap_y, cap_t));

    let mut local_mesh = CadMesh::default();
    for i in 0..n {
        let ang = (start_angle_deg as f32 + (360.0 / n as f32) * i as f32).to_radians();
        let rot = Mat4::from_rotation_z(ang);
        local_mesh.append_transformed(&pad_proto, rot);
        local_mesh.append_transformed(
            &base_proto,
            rot * Mat4::from_translation(Vec3::new(
                shell_r_out + pad_t + arm_gap + base_b1 * 0.5,
                0.0,
                z0,
            )),
        );
        for dy in [-rib_half_y, rib_half_y] {
            local_mesh.append_transformed(
                &rib_proto,
                rot * Mat4::from_translation(Vec3::new(shell_r_out + pad_t, dy, z0 + base_t)),
            );
        }
        if let Some(ref cap) = cap_proto {
            local_mesh.append_transformed(
                cap,
                rot * Mat4::from_translation(Vec3::new(
                    shell_r_out + pad_t + eff_cap_b4 * 0.5,
                    0.0,
                    z0 + base_t + rib_l2 + cap_t * 0.5,
                )),
            );
        }
    }

    let mut world_mesh = CadMesh::default();
    world_mesh.append_transformed(&local_mesh, parent_to_world);

    // 与梯形斜切、开孔扣减及盖板实建 1:1 对应的精确体积和表面积
    let rib_area = 0.5 * f64::from(top_cap_w + total_rib_b) * f64::from(rib_l2) * 0.94;
    let hole_area = bolt_ys.len() as f64 * std::f64::consts::PI * (f64::from(hole_d) * 0.5).powi(2);
    let base_vol =
        (f64::from(base_b1) * f64::from(base_l1) - hole_area).max(100.0) * f64::from(base_t);
    let cap_vol = if cap_b4 > 1.0 && cap_t > 1.0 {
        f64::from(cap_b4) * f64::from(cap_y) * f64::from(cap_t)
    } else {
        0.0
    };
    let one_vol = (f64::from(pad_t) * f64::from(pad_b3) * f64::from(pad_l3)
        + base_vol
        + 2.0 * rib_area * f64::from(rib_t)
        + cap_vol)
        / 1e9;
    let one_area = (f64::from(pad_b3) * f64::from(pad_l3)
        + 2.0 * f64::from(base_b1) * f64::from(base_l1)
        + 4.0 * rib_area
        + 2.0 * f64::from(cap_b4) * f64::from(cap_y))
        / 1e6;
    (world_mesh, f64::from(n) * one_vol, f64::from(n) * one_area)
}

/// 构造 `HG/T 21574-2018` `SP` 型侧壁板式吊耳 3D 网格与理论单重（kg），返回 `(网格, 单件实测质量 kg)`
#[must_use]
pub(crate) fn build_sp_lifting_lug_geometry(
    parent: &MainComponent,
    parent_radius_mm: f64,
    att: &Attachment,
    rho: f64,
    extra: &AttachmentExtraSpec,
) -> (CadMesh, f64) {
    let AttachmentKind::LiftingLug {
        count,
        rated_load_ton,
        axial_offset_mm,
        start_angle_deg,
        projection_mm,
        ..
    } = att.kind
    else {
        return (CadMesh::default(), 0.0);
    };
    let att_name = att.name.as_str();
    let r_in = shell_local_inner_radius_mm(&parent.kind, axial_offset_mm, parent_radius_mm) as f32;
    let shell_thk = shell_wall_thickness_mm(&parent.kind) as f32;
    let r_out = r_in + shell_thk;
    let n = count.clamp(1, 4);
    let combo = pv_standards::find_sp_lug_combo(
        if !extra.std_model_code.trim().is_empty() {
            &extra.std_model_code
        } else {
            att_name
        },
        rated_load_ton,
    );
    let sp = pv_standards::find_sp_lug_detail(rated_load_ton);
    let proj = (projection_mm as f32).clamp(100.0, 600.0);

    let (
        pad_t,
        pad_w,
        pad_h,
        pad_below_tan,
        ear_t,
        ear_tan_w,
        rise_above_tan,
        pin_above_tan,
        boss_ro,
        hole_ri,
        boss_t,
        brace_z_rel,
        brace_t,
        unit_wt,
    ) = if let Some(c) = combo {
        (
            c.pad_thk_mm as f32,
            c.pad_tan_width_mm as f32,
            c.pad_axial_len_mm as f32,
            c.pad_below_tangent_mm as f32,
            c.plate_s_mm as f32,
            c.plate_tan_width_mm as f32,
            c.head_tangent_rise_mm as f32,
            c.pin_center_above_tan_mm as f32,
            (c.boss_dia_mm * 0.5) as f32,
            (c.pin_hole_dia_mm * 0.5) as f32,
            c.boss_thk_mm as f32,
            c.brace_z_above_tan_mm as f32,
            c.brace_thk_mm as f32,
            c.unit_weight_kg,
        )
    } else if let Some(s) = sp {
        let rise = (s.plate_h_mm as f32).max(260.0);
        (
            s.pad_thk_mm as f32,
            s.pad_lsp_mm as f32,
            s.pad_len_mm.max(420.0) as f32,
            160.0,
            s.plate_s_mm.max(10.0) as f32,
            s.pad_lsp_mm.max(115.0) as f32,
            rise,
            rise - s.edge_f_mm as f32 - 20.0,
            (s.boss_dia_mm * 0.5) as f32,
            (s.pin_hole_dia_mm * 0.5) as f32,
            s.boss_thk_mm as f32,
            rise * 0.62,
            14.0,
            s.unit_weight_kg,
        )
    } else {
        let thk = (12.0 + (rated_load_ton as f32) * 0.8).clamp(10.0, 40.0);
        (
            8.0,
            160.0,
            480.0,
            180.0,
            thk,
            130.0,
            340.0,
            280.0,
            43.0,
            20.0,
            6.0,
            210.0,
            14.0,
            (f64::from(proj) * f64::from(proj) * f64::from(thk) * 1.45) / 1e9 * rho,
        )
    };

    // 安装切线基准：当明确标记切线骑跨且父壳为筒体时对齐筒顶；否则沿用 axial_offset_mm
    let z_tan = if extra.mount_at_head_tangent
        && let MainComponentKind::Cylinder { length_mm, .. } = &parent.kind
    {
        *length_mm as f32
    } else {
        axial_offset_mm as f32
    };

    let pad_top_z = z_tan + 25.0;
    let pad_eff_h = pad_h.min(pad_below_tan + 25.0).max(180.0);
    let pad_proto = make_curved_shell_pad(
        r_out,
        pad_t,
        pad_w,
        pad_eff_h,
        pad_top_z - pad_eff_h * 0.5,
        8,
    );
    // 2. 切向竖立带圆弧头主板（局部 +X->+Y 切向, +Y->+Z 轴向, +Z->+X 径向）
    let (ear_bot, ear_top) = (-pad_below_tan * 0.65, rise_above_tan);
    let (half_w, half_h, mid_h) = (
        ear_tan_w * 0.5,
        (ear_top - ear_bot) * 0.5,
        0.5 * (ear_top + ear_bot),
    );
    let pin_v = pin_above_tan - mid_h;
    let mut sp_thetas: Vec<f32> = (0..18).map(|i| (i as f32 / 18.0) * TAU - PI).collect();
    for (ax, ay) in [
        (half_w, pin_v),
        (-half_w, pin_v),
        (-half_w, -half_h),
        (half_w, -half_h),
    ] {
        let ang = (ay - pin_v).atan2(ax);
        if sp_thetas.iter().all(|&t| (t - ang).abs() > 0.03) {
            sp_thetas.push(ang);
        }
    }
    sp_thetas.sort_by(|a, b| a.total_cmp(b));
    let mut sp_outer = Vec::with_capacity(sp_thetas.len());
    let mut sp_inner = Vec::with_capacity(sp_thetas.len());
    for th in sp_thetas {
        let (dy, dx) = th.sin_cos();
        let ox_oy = if dy >= 0.0 {
            (half_w * dx, pin_v + half_w * dy)
        } else {
            let tx = if dx > 1e-5 {
                half_w / dx
            } else if dx < -1e-5 {
                -half_w / dx
            } else {
                f32::MAX
            };
            let ty = (-half_h - pin_v) / dy;
            let t = tx.min(ty);
            (t * dx, pin_v + t * dy)
        };
        sp_outer.push(ox_oy);
        sp_inner.push((hole_ri * dx, pin_v + hole_ri * dy));
    }
    let raw_ear = make_ring_bridge_prism(&sp_outer, &sp_inner, ear_t);
    // 将 2D 主板局部系映射：局部 +X -> +Y(切向)，局部 +Y -> +Z(轴向)，局部 +Z -> +X(径向厚度)
    let to_tan_plane = Mat4::from_cols(
        Vec4::new(0.0, 1.0, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 1.0, 0.0),
        Vec4::new(1.0, 0.0, 0.0, 0.0),
        Vec4::new(r_out + pad_t, 0.0, z_tan + mid_h, 1.0),
    );

    // 3. 沿径向贯通的销孔双面补强凸台环
    let boss_raw = make_hollow_frustum(
        hole_ri,
        boss_ro,
        hole_ri,
        boss_ro,
        -(ear_t * 0.5 + boss_t),
        ear_t * 0.5 + boss_t,
        20,
        true,
    );
    let to_radial = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
    let boss_xf = Mat4::from_translation(Vec3::new(
        r_out + pad_t + ear_t * 0.5,
        0.0,
        z_tan + pin_above_tan,
    )) * Mat4::from_quat(to_radial);

    // 4. 封头侧水平支撑板 + 中央径向加劲立筋（将主板内侧撑在椭圆封头外壁曲面上）
    let head_b = (r_out * 0.5).max(120.0);
    let head_dz = (brace_z_rel - 25.0).max(15.0);
    let r_head_brace = r_out * (1.0 - (head_dz / head_b).powi(2)).max(0.0).sqrt();
    let brace_inner_r = (r_head_brace - 10.0).max(r_out * 0.45);
    let brace_outer_r = r_out + pad_t + 2.0;
    let brace_len = (brace_outer_r - brace_inner_r).max(40.0);
    let brace_plate = make_box(brace_len, ear_tan_w, brace_t);
    let brace_xf = Mat4::from_translation(Vec3::new(
        0.5 * (brace_inner_r + brace_outer_r),
        0.0,
        z_tan + brace_z_rel,
    ));
    let gusset_h = (brace_z_rel * 0.58).clamp(55.0, 140.0);
    let gusset = make_box(brace_len * 0.85, ear_t, gusset_h);
    let gusset_xf = Mat4::from_translation(Vec3::new(
        brace_outer_r - brace_len * 0.44,
        0.0,
        z_tan + brace_z_rel - brace_t * 0.5 - gusset_h * 0.5,
    ));

    let mut local_mesh = CadMesh::default();
    for i in 0..n {
        let ang = (start_angle_deg as f32 + (360.0 / n as f32) * i as f32).to_radians();
        let rot = Mat4::from_rotation_z(ang);
        local_mesh.append_transformed(&pad_proto, rot);
        local_mesh.append_transformed(&raw_ear, rot * to_tan_plane);
        local_mesh.append_transformed(&boss_raw, rot * boss_xf);
        local_mesh.append_transformed(&brace_plate, rot * brace_xf);
        local_mesh.append_transformed(&gusset, rot * gusset_xf);
    }
    (local_mesh, unit_wt)
}

/// 构造 `StiffeningRing` 全截面型钢加强圈（支持 T型钢 / 角钢 / 槽钢 / 工字钢 / 扁钢真实轮廓）
#[must_use]
pub(crate) fn build_stiffening_ring_mesh(
    shell_ri: f32,
    shell_thk: f32,
    axial_offset_mm: f64,
    height_mm: f64,
    thickness_mm: f64,
    section: &StiffeningRingSection,
) -> (CadMesh, f32, f32) {
    let h = height_mm as f32;
    let thk = (thickness_mm as f32).max(4.0);
    let z0 = axial_offset_mm as f32;
    let (ri, ro) = if section.on_inside {
        ((shell_ri - h).max(20.0), shell_ri)
    } else {
        let ob = shell_ri + shell_thk;
        (ob, ob + h)
    };
    let mut mesh = make_hollow_frustum(ri, ro, ri, ro, z0 - thk * 0.5, z0 + thk * 0.5, 56, true);
    let fw = (section.flange_width_mm as f32).max(
        if section.profile_kind.contains("T")
            || section.profile_kind.contains("工")
            || section.profile_kind.contains("槽")
            || section.profile_kind.contains("角")
        {
            h * 0.72
        } else {
            0.0
        },
    );
    let ft = (section.flange_thickness_mm as f32).max(thk);
    let pk = section.profile_kind.as_str();
    let tip_r = if section.on_inside { ri } else { ro };
    let (f_ri, f_ro) = if section.on_inside {
        (tip_r, (tip_r + ft).min(shell_ri))
    } else {
        ((tip_r - ft).max(shell_ri + shell_thk), tip_r)
    };
    if (pk.contains('T') || pk.contains("工")) && fw > thk + 2.0 {
        let flange_out = make_hollow_frustum(
            f_ri,
            f_ro,
            f_ri,
            f_ro,
            z0 - fw * 0.5,
            z0 + fw * 0.5,
            56,
            true,
        );
        mesh.append_transformed(&flange_out, Mat4::IDENTITY);
        if pk.contains("工") {
            let base_ri = if section.on_inside {
                shell_ri - ft
            } else {
                shell_ri + shell_thk
            };
            let base_ro = if section.on_inside {
                shell_ri
            } else {
                shell_ri + shell_thk + ft
            };
            let inner_fl = make_hollow_frustum(
                base_ri,
                base_ro,
                base_ri,
                base_ro,
                z0 - fw * 0.5,
                z0 + fw * 0.5,
                56,
                true,
            );
            mesh.append_transformed(&inner_fl, Mat4::IDENTITY);
        }
    } else if (pk.contains("角") || pk.contains("槽")) && fw > thk + 2.0 {
        let leg = make_hollow_frustum(
            f_ri,
            f_ro,
            f_ri,
            f_ro,
            z0 - thk * 0.5,
            z0 - thk * 0.5 + fw,
            56,
            true,
        );
        mesh.append_transformed(&leg, Mat4::IDENTITY);
        if pk.contains("槽") {
            let leg_base_ri = if section.on_inside {
                shell_ri - ft
            } else {
                shell_ri + shell_thk
            };
            let leg_base_ro = if section.on_inside {
                shell_ri
            } else {
                shell_ri + shell_thk + ft
            };
            let base_leg = make_hollow_frustum(
                leg_base_ri,
                leg_base_ro,
                leg_base_ri,
                leg_base_ro,
                z0 - thk * 0.5,
                z0 - thk * 0.5 + fw,
                56,
                true,
            );
            mesh.append_transformed(&base_leg, Mat4::IDENTITY);
        }
    }
    (mesh, ri, ro)
}

/// 构造 `NB/T 47065.2-2018` 腿式支座 3D 网格（区分角钢 A / 钢管 B / 槽钢 C、弧面垫板及底板肋板/开孔）
#[must_use]
pub(crate) fn build_support_leg_mesh(
    parent: &MainComponent,
    parent_radius_mm: f64,
    att: &Attachment,
    extra: &AttachmentExtraSpec,
) -> CadMesh {
    let AttachmentKind::SupportLeg {
        leg_type,
        count,
        leg_height_mm,
        section_size_mm,
        axial_offset_mm,
        start_angle_deg,
        has_repad,
    } = att.kind
    else {
        return CadMesh::default();
    };
    let att_name = att.name.as_str();
    let r_in = shell_local_inner_radius_mm(&parent.kind, axial_offset_mm, parent_radius_mm) as f32;
    let r_out = r_in + shell_wall_thickness_mm(&parent.kind) as f32;
    let dn_u32 = (r_in * 2.0).round().max(300.0) as u32;
    let is_legacy_pipe_leg = leg_type == LegType::TypeA
        && (extra.std_model_code.starts_with('B')
            || att_name.contains("B型")
            || att_name.contains('Φ'));
    let is_pipe_leg = leg_type == LegType::TypeB || is_legacy_pipe_leg;
    let leg_std_code = if is_pipe_leg {
        "B"
    } else {
        match leg_type {
            LegType::TypeA => "A",
            LegType::TypeB => "B",
            LegType::TypeC => "C",
        }
    };
    let std_leg = pv_standards::find_leg_support_detail(leg_std_code, dn_u32);
    let n = count.clamp(2, 8);
    let h = (leg_height_mm as f32).clamp(300.0, 4500.0);
    let sec = (section_size_mm as f32).clamp(60.0, 360.0);
    let foot_b = std_leg
        .map(|l| (l.base_plate_b_mm as f32).max(sec * 1.25))
        .unwrap_or(sec * 1.9);
    let foot_t = std_leg
        .map(|l| (l.base_plate_thk_mm as f32).clamp(12.0, 40.0))
        .unwrap_or(20.0);
    let hole_r = std_leg
        .map(|l| (l.bolt_hole_dia_mm as f32 * 0.5).clamp(8.0, 22.0))
        .unwrap_or(12.0);
    let pad_w = std_leg
        .map(|l| (l.pad_width_mm as f32).max(sec * 1.25))
        .unwrap_or(sec * 1.6);
    let pad_l = std_leg
        .map(|l| (l.pad_length_mm as f32).clamp(140.0, h * 0.45))
        .unwrap_or((h * 0.32).clamp(180.0, 420.0));
    let pad_t = 12.0_f32;
    let z_top = axial_offset_mm as f32;
    let z_bot = z_top - h;
    let r_mount = if has_repad { r_out + pad_t } else { r_out };

    let foot_proto = make_perforated_ear_base_plate(
        foot_b,
        foot_b,
        foot_t,
        &[-foot_b * 0.28, foot_b * 0.28],
        foot_b * 0.22,
        hole_r,
        false,
    );
    let pad_proto = has_repad.then(|| {
        make_curved_shell_pad(
            r_out,
            pad_t,
            pad_w,
            pad_l,
            z_top - (pad_l * 0.45).min(h * 0.45),
            6,
        )
    });

    let mut local_mesh = CadMesh::default();
    for i in 0..n {
        let ang = (start_angle_deg as f32 + (360.0 / n as f32) * i as f32).to_radians();
        let rot = Mat4::from_rotation_z(ang);
        let col_x = match leg_type {
            LegType::TypeA if !is_pipe_leg => {
                // NB/T 47065.2 A型：等边角钢两肢 L 截面 + 底部三角形地脚肋板
                let arm_t = (sec * 0.1).clamp(6.0, 14.0);
                let cx = r_mount + sec * 0.42;
                let limb1 = make_box(sec, arm_t, h);
                let limb2 = make_box(arm_t, sec, h);
                local_mesh.append_transformed(
                    &limb1,
                    rot * Mat4::from_translation(Vec3::new(cx, -sec * 0.45, z_bot + h * 0.5)),
                );
                local_mesh.append_transformed(
                    &limb2,
                    rot * Mat4::from_translation(Vec3::new(cx - sec * 0.45, 0.0, z_bot + h * 0.5)),
                );
                cx
            }
            LegType::TypeA => {
                let cx = r_mount + sec * 0.35;
                let col = make_solid_cylinder(sec * 0.5, h, 16);
                local_mesh.append_transformed(
                    &col,
                    rot * Mat4::from_translation(Vec3::new(cx, 0.0, z_bot)),
                );
                cx
            }
            LegType::TypeB => {
                let cx = r_mount + sec * 0.35;
                let col = make_solid_cylinder(sec * 0.5, h, 16);
                local_mesh.append_transformed(
                    &col,
                    rot * Mat4::from_translation(Vec3::new(cx, 0.0, z_bot)),
                );
                cx
            }
            LegType::TypeC => {
                let cx = r_mount + sec * 0.50;
                let web = make_box(sec, 12.0, h);
                local_mesh.append_transformed(
                    &web,
                    rot * Mat4::from_translation(Vec3::new(cx, 0.0, z_bot + h * 0.5)),
                );
                for dy in [-sec * 0.38, sec * 0.38] {
                    let flange = make_box(sec * 0.92, 14.0, h);
                    local_mesh.append_transformed(
                        &flange,
                        rot * Mat4::from_translation(Vec3::new(cx, dy, z_bot + h * 0.5)),
                    );
                }
                cx
            }
        };
        local_mesh.append_transformed(
            &foot_proto,
            rot * Mat4::from_translation(Vec3::new(col_x, 0.0, z_bot)),
        );
        // 支腿与底板之间三角形防偏肋板
        let leg_rib = make_trapezoid_ear_rib(foot_b * 0.38, sec * 1.15, 8.0, 22.0, 24.0);
        local_mesh.append_transformed(
            &leg_rib,
            rot * Mat4::from_translation(Vec3::new(col_x + sec * 0.1, 0.0, z_bot + foot_t)),
        );
        if let Some(ref pad) = pad_proto {
            local_mesh.append_transformed(pad, rot);
        }
    }
    local_mesh
}

/// 构造 U 型折弯钣金铭牌支架及独立可调接地板（SH/T 3097-2017 + JB/T 4711）
#[must_use]
pub(crate) fn build_nameplate_and_ground_mesh(
    r_out: f32,
    att: &Attachment,
    lug_count: usize,
    lug_len: f32,
    extra: &AttachmentExtraSpec,
) -> CadMesh {
    use crate::mesh_builders::make_standard_hex_bolt_assembly;
    let AttachmentKind::NameplateAndGround {
        axial_offset_mm,
        angle_deg,
        insulation_thickness_mm,
        has_ground_lug,
    } = att.kind
    else {
        return CadMesh::default();
    };
    let insul = if extra.insulation_gap_mm > 1.0 {
        extra.insulation_gap_mm as f32
    } else {
        insulation_thickness_mm as f32
    };
    let standoff = (insul + 40.0).clamp(40.0, 260.0);
    let ang = (angle_deg as f32).to_radians();
    let rot = Mat4::from_rotation_z(ang);
    let z_pos = axial_offset_mm as f32;
    let mut local_mesh = CadMesh::default();

    // U 型折弯薄壁钣金支架（上下折边壁厚 3mm，总宽 200mm，高 175mm）
    let st_h = 175.0_f32;
    let st_w = 200.0_f32;
    let wall_t = 3.0_f32;
    let back_flange = make_box(wall_t, st_w * 0.85, st_h);
    local_mesh.append_transformed(
        &back_flange,
        rot * Mat4::from_translation(Vec3::new(r_out + wall_t * 0.5, 0.0, z_pos)),
    );
    for sz in [-(st_h * 0.5 - wall_t * 0.5), st_h * 0.5 - wall_t * 0.5] {
        let side_arm = make_box(standoff, st_w * 0.85, wall_t);
        local_mesh.append_transformed(
            &side_arm,
            rot * Mat4::from_translation(Vec3::new(r_out + standoff * 0.5, 0.0, z_pos + sz)),
        );
    }
    let front_plate = make_box(wall_t, st_w, st_h);
    local_mesh.append_transformed(
        &front_plate,
        rot * Mat4::from_translation(Vec3::new(r_out + standoff, 0.0, z_pos)),
    );
    let nameplate = make_box(1.5, 180.0, 168.0);
    local_mesh.append_transformed(
        &nameplate,
        rot * Mat4::from_translation(Vec3::new(r_out + standoff + 2.2, 0.0, z_pos)),
    );

    if has_ground_lug && lug_count > 0 {
        let z_lug = if extra.ground_independent_z_mm > 1.0 {
            extra.ground_independent_z_mm as f32
        } else {
            z_pos - 220.0
        };
        let eff_len = lug_len.clamp(60.0, 260.0);
        let lug = make_perforated_ear_base_plate(
            eff_len,
            50.0,
            10.0,
            &[0.0],
            eff_len * 0.5 - 22.0,
            5.5,
            false,
        );
        let bolt = make_standard_hex_bolt_assembly(10, 35.0, -5.0, 5.0);
        let bolt_x = r_out + eff_len - 22.0;
        for i in 0..lug_count {
            let lug_ang = ang + (i as f32) * (TAU / lug_count as f32);
            let lug_rot = Mat4::from_rotation_z(lug_ang);
            local_mesh.append_transformed(
                &lug,
                lug_rot
                    * Mat4::from_translation(Vec3::new(r_out + eff_len * 0.5, 0.0, z_lug - 5.0)),
            );
            local_mesh.append_transformed(
                &bolt,
                lug_rot * Mat4::from_translation(Vec3::new(bolt_x, 0.0, z_lug)),
            );
        }
    }
    local_mesh
}

/// 沿螺旋盘管周向均布生成 `δ=6` U 型槽卡子支撑（匹配锥面或圆柱插值半径）
#[must_use]
pub(crate) fn build_coil_support_clips_mesh(
    parent_kind: &MainComponentKind,
    parent_radius_mm: f64,
    z0: f32,
    j_len: f32,
    pipe_r: f32,
    inlet_ang_deg: f64,
    pitch: f32,
    clip_count: u32,
) -> CadMesh {
    let mut mesh = CadMesh::default();
    if clip_count == 0 || j_len <= 10.0 || pitch <= 10.0 {
        return mesh;
    }
    let thk = shell_wall_thickness_mm(parent_kind) as f32;
    let turns = (j_len / pitch).max(0.5);
    let in_rad = (inlet_ang_deg as f32).to_radians();
    let clip_h = (pipe_r * 2.0 + 36.0).clamp(68.0, 96.0);
    let clip_w = (pipe_r * 2.0 + 36.0).clamp(56.0, 82.0);
    let arm_w = (pipe_r * 2.0 + 14.0).clamp(32.0, clip_w * 0.78);
    let leg_h = ((clip_h - pipe_r * 2.0 - 2.0) * 0.5).clamp(14.0, 24.0);
    let mut clip = CadMesh::default();
    let back_w = (clip_w - arm_w).max(14.0);
    clip.append_transformed(
        &make_box(back_w, 6.0, clip_h),
        Mat4::from_translation(Vec3::new(-arm_w * 0.5, 0.0, 0.0)),
    );
    let arm = make_box(arm_w, 6.0, leg_h);
    clip.append_transformed(
        &arm,
        Mat4::from_translation(Vec3::new(back_w * 0.5, 0.0, (clip_h - leg_h) * 0.5)),
    );
    clip.append_transformed(
        &arm,
        Mat4::from_translation(Vec3::new(back_w * 0.5, 0.0, -(clip_h - leg_h) * 0.5)),
    );
    for i in 0..clip_count {
        let frac = (i as f32 + 0.5) / (clip_count as f32);
        let z = z0 + frac * j_len;
        let theta = in_rad + frac * turns * TAU;
        let r_local =
            shell_local_inner_radius_mm(parent_kind, f64::from(z), parent_radius_mm) as f32 + thk;
        mesh.append_transformed(
            &clip,
            Mat4::from_rotation_z(theta)
                * Mat4::from_translation(Vec3::new(r_local + clip_w * 0.35, 0.0, z)),
        );
    }
    mesh
}

/// 构造保温支承圈网格：按 `D_o+3` 装配隙、`segments` 分段及吊耳避让区 `(z_min, z_max, ang_rad, half_gap_rad)` 断开缺口
#[must_use]
pub(crate) fn build_insulation_ring_mesh(
    ri: f32,
    ro: f32,
    axial_start_mm: f64,
    ring_count: u32,
    ring_spacing_mm: f64,
    thk: f32,
    segments: u32,
    avoid_zones: &[(f32, f32, f32, f32)],
) -> CadMesh {
    let n = ring_count.clamp(1, 32);
    let eff_ri = ri + 1.5;
    let ring_w = (ro - ri).max(16.0);
    let eff_ro = eff_ri + ring_w;
    let mut local_mesh = CadMesh::default();
    if segments >= 2 || !avoid_zones.is_empty() {
        let seg_n = segments.max(2).clamp(2, 16);
        let arc_step = TAU / seg_n as f32;
        let gap_ang = (15.0 / eff_ri.max(80.0)).min(arc_step * 0.14);
        let sub_n = 12_usize;
        let sub_ang = (arc_step - gap_ang) / sub_n as f32;
        let chord = (sub_ang * (eff_ri + ring_w * 0.5)) * 1.03;
        let sub_box = make_box(ring_w, chord.max(4.0), thk);
        for i in 0..n {
            let z = axial_start_mm as f32 + (i as f32) * (ring_spacing_mm as f32);
            for s in 0..seg_n {
                let base_ang = (s as f32) * arc_step + gap_ang * 0.5;
                for k in 0..sub_n {
                    let ang = base_ang + (k as f32 + 0.5) * sub_ang;
                    let blocked = avoid_zones.iter().any(|&(z0, z1, az, hw)| {
                        if z < z0 || z > z1 {
                            return false;
                        }
                        let mut da = (ang - az).rem_euclid(TAU);
                        if da > PI {
                            da = TAU - da;
                        }
                        da.abs() <= hw
                    });
                    if !blocked {
                        local_mesh.append_transformed(
                            &sub_box,
                            Mat4::from_rotation_z(ang)
                                * Mat4::from_translation(Vec3::new(eff_ri + ring_w * 0.5, 0.0, z)),
                        );
                    }
                }
            }
        }
    } else {
        for i in 0..n {
            let z = axial_start_mm as f32 + (i as f32) * (ring_spacing_mm as f32);
            let ring = make_hollow_frustum(
                eff_ri,
                eff_ro,
                eff_ri,
                eff_ro,
                z - thk * 0.5,
                z + thk * 0.5,
                48,
                true,
            );
            local_mesh.append_transformed(&ring, Mat4::IDENTITY);
        }
    }
    local_mesh
}

/// 构造 HG/T 21620 长圆形视镜细部网格（带压紧框、玻璃窗与环周压紧螺栓阵列）
#[must_use]
pub(crate) fn build_oblong_sight_glass_mesh(
    r_out: f32,
    slot_len: f32,
    start_r: f32,
    proj: f32,
) -> CadMesh {
    use crate::mesh_builders::make_standard_hex_bolt_assembly;
    let body_h = (proj - start_r - 22.0).max(58.0);
    let half_w = (slot_len * 0.5).max(80.0);
    let half_t = r_out.max(30.0);
    let mut mesh = CadMesh::default();

    let flat = (half_w - half_t).max(10.0);
    let make_racetrack_ring = |r_out_v: f32, r_in_v: f32, z_h: f32| -> CadMesh {
        let seg_n = 24_usize;
        let mut outer = Vec::with_capacity(seg_n);
        let mut inner = Vec::with_capacity(seg_n);
        for i in 0..seg_n {
            let half = seg_n / 2;
            let (cx, a) = if i < half {
                (flat, -FRAC_PI_2 + (i as f32 / (half - 1) as f32) * PI)
            } else {
                (
                    -flat,
                    FRAC_PI_2 + ((i - half) as f32 / (half - 1) as f32) * PI,
                )
            };
            let (sy, cx_cos) = a.sin_cos();
            outer.push((cx + r_out_v * cx_cos, r_out_v * sy));
            inner.push((cx + r_in_v * cx_cos, r_in_v * sy));
        }
        make_ring_bridge_prism(&outer, &inner, z_h)
    };

    let body = make_racetrack_ring(half_t, half_t * 0.68, body_h);
    mesh.append_transformed(&body, Mat4::from_translation(Vec3::new(0.0, 0.0, start_r)));

    let frame_t = half_t + 26.0;
    let frame = make_racetrack_ring(frame_t, half_t * 0.65, 22.0);
    mesh.append_transformed(
        &frame,
        Mat4::from_translation(Vec3::new(0.0, 0.0, proj - 22.0)),
    );

    let glass = make_box((half_w - half_t * 0.3) * 2.0, half_t * 1.25, 10.0);
    mesh.append_transformed(
        &glass,
        Mat4::from_translation(Vec3::new(0.0, 0.0, proj - 12.0)),
    );

    let bolt = make_standard_hex_bolt_assembly(12, 34.0, -4.0, 2.0);
    let flat = (half_w - half_t).max(10.0);
    for ix in [-flat * 0.85, 0.0, flat * 0.85] {
        for sy in [-1.0_f32, 1.0_f32] {
            mesh.append_transformed(
                &bolt,
                Mat4::from_translation(Vec3::new(ix, sy * (half_t + 14.0), proj)),
            );
        }
    }
    mesh
}

/// 构造安全阀六角阀体底座、弹簧护罩及顶部试跳扳手细节
#[must_use]
pub(crate) fn build_safety_valve_upper_details(r_out: f32, base_z: f32) -> CadMesh {
    let mut mesh = CadMesh::default();
    let hex_body = make_solid_cylinder(r_out * 1.4, 58.0, 6);
    mesh.append_transformed(
        &hex_body,
        Mat4::from_translation(Vec3::new(0.0, 0.0, base_z)),
    );
    let cap_top = make_solid_cylinder(r_out * 0.62, 42.0, 14);
    mesh.append_transformed(
        &cap_top,
        Mat4::from_translation(Vec3::new(0.0, 0.0, base_z + 220.0)),
    );
    let lever = make_box(r_out * 1.9, 12.0, 14.0);
    mesh.append_transformed(
        &lever,
        Mat4::from_translation(Vec3::new(r_out * 0.8, 0.0, base_z + 248.0)),
    );
    mesh
}

/// 构造卧式鞍座斜切梯形筋板与带双地脚螺栓孔底板
#[must_use]
pub(crate) fn build_saddle_ribs_and_base(
    web_h: f32,
    span_y: f32,
    base_w: f32,
    base_thk: f32,
    rib_thk: f32,
    rib_w_ax: f32,
    h: f32,
    z_ax: f32,
    rib_positions: &[f32],
) -> (CadMesh, CadMesh) {
    let mut ribs_local = CadMesh::default();
    let rib_h = web_h * 0.92;
    let rib = make_trapezoid_ear_rib(rib_h, rib_w_ax, rib_thk, rib_w_ax * 0.78, rib_h * 0.15);
    let rib_rot = Mat4::from_rotation_y(-FRAC_PI_2);
    for &side in rib_positions {
        ribs_local.append_transformed(
            &rib,
            Mat4::from_translation(Vec3::new(
                -h + base_thk,
                side * span_y * 0.42,
                z_ax - rib_w_ax * 0.5,
            )) * rib_rot,
        );
    }
    let bolt_ys = [-span_y * 0.36, span_y * 0.36];
    let base_plate = make_perforated_ear_base_plate(
        base_w,
        span_y,
        base_thk,
        &bolt_ys,
        0.0,
        (base_thk * 0.68).clamp(12.0, 22.0),
        true,
    );
    let mut base_local = CadMesh::default();
    let to_horiz = Mat4::from_rotation_y(FRAC_PI_2);
    base_local.append_transformed(
        &base_plate,
        Mat4::from_translation(Vec3::new(-h, 0.0, z_ax)) * to_horiz,
    );
    (ribs_local, base_local)
}

/// 构造人孔内部防料滑脱挡板+挡块及补强圈 M10 信号检漏丝堵凸台
#[must_use]
pub(crate) fn build_manhole_baffle_and_tell_hole(
    r_in: f32,
    inner_z: f32,
    has_baffle: bool,
    repad_ro: f32,
    repad_z: f32,
    has_tell_hole: bool,
) -> (Option<CadMesh>, Option<CadMesh>) {
    let baffle = has_baffle.then(|| {
        let mut m = CadMesh::default();
        let plate = make_solid_cylinder((r_in - 2.0).max(40.0), 12.0, 32);
        m.append_transformed(&plate, Mat4::from_translation(Vec3::new(0.0, 0.0, inner_z)));
        for k in 0..3 {
            let a = (k as f32) * (TAU / 3.0);
            let sr = (r_in - 14.0).max(20.0);
            for dz in [-16.0_f32, 16.0_f32] {
                m.append_transformed(
                    &make_box(20.0, 20.0, 20.0),
                    Mat4::from_translation(Vec3::new(sr * a.cos(), sr * a.sin(), inner_z + dz)),
                );
            }
        }
        m
    });
    let tell = has_tell_hole.then(|| {
        let boss = make_solid_cylinder(9.0, 14.0, 12);
        let mut m = CadMesh::default();
        let ang = std::f32::consts::FRAC_PI_4;
        m.append_transformed(
            &boss,
            Mat4::from_translation(Vec3::new(
                (repad_ro - 12.0) * ang.cos(),
                (repad_ro - 12.0) * ang.sin(),
                repad_z,
            )),
        );
        m
    });
    (baffle, tell)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::{MfgStatus, PartVisual};

    fn test_cyl() -> MainComponent {
        MainComponent {
            id: 1,
            name: "主筒体".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 2000.0,
                thickness_mm: 12.0,
                length_mm: 4000.0,
            },
            visual: PartVisual::rgb(160, 175, 190),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        }
    }

    #[test]
    fn ear_lug_b6_extends_past_insulation_and_builds_trapezoid_mesh() -> Result<(), &'static str> {
        let cyl = test_cyl();
        let att = Attachment {
            id: 1,
            name: "耳座 B6-I".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::SupportLug {
                axial_offset_mm: 1500.0,
                count: 4,
                start_angle_deg: 0.0,
                slotted_hole: false,
            },
            visual: Default::default(),
            mfg: Default::default(),
        };
        let extra = AttachmentExtraSpec {
            std_model_code: "B6".to_string(),
            insulation_gap_mm: 158.0,
            ..Default::default()
        };
        let (mesh, vol, _) =
            build_ear_lug_support_geometry(&cyl, 1000.0, Mat4::IDENTITY, &att, &extra);
        if mesh.vertices.is_empty() || vol <= 0.0 {
            return Err("B6 耳式支座网格与体积应非空");
        }
        let aabb = mesh.compute_aabb();
        // 壳外半径 1012 + 垫板 12 + 退让 158 + 底板 230 = 1412mm
        if aabb.max[0] < 1405.0 {
            return Err("B6 加长臂底板外缘应伸出至 1412mm 附近以避让保温层");
        }
        Ok(())
    }

    #[test]
    fn sp_lifting_lug_straddles_top_tangent_with_brace() -> Result<(), &'static str> {
        let cyl = test_cyl();
        let att = Attachment {
            id: 2,
            name: "吊耳 SP-1-3".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::LiftingLug {
                lug_kind: pv_model::LiftingLugKind::PlateSide,
                count: 2,
                rated_load_ton: 3.0,
                axial_offset_mm: 4000.0,
                start_angle_deg: 90.0,
                projection_mm: 140.0,
                sling_angle_deg: 0.0,
                device_dn_mm: 1000.0,
                head_thk_mm: 12.0,
                pin_shaft_dia_mm: 30.0,
                head_kind_idx: 0,
            },
            visual: Default::default(),
            mfg: Default::default(),
        };
        let extra = AttachmentExtraSpec {
            std_model_code: "SP-1-3".to_string(),
            mount_at_head_tangent: true,
            ..Default::default()
        };
        let (mesh, wt) = build_sp_lifting_lug_geometry(&cyl, 1000.0, &att, 7850.0, &extra);
        if mesh.vertices.is_empty() || (wt - 5.4).abs() > 0.05 {
            return Err("SP-1-3 吊耳应返回非空网格及 5.4 kg 标准单重");
        }
        let aabb = mesh.compute_aabb();
        if aabb.max[2] < 4370.0 || aabb.min[2] > 3810.0 {
            return Err("SP-1-3 应向下跨越 3800mm 且向上高出切线至 4377mm 附近");
        }
        Ok(())
    }

    #[test]
    fn stiffening_ring_t80x10_includes_outer_flange() -> Result<(), &'static str> {
        let sec = StiffeningRingSection {
            profile_kind: "T型钢".to_string(),
            section_model: "T80×10".to_string(),
            flange_width_mm: 80.0,
            flange_thickness_mm: 10.0,
            kg_per_m: 11.78,
            on_inside: false,
        };
        let (mesh, _, ro) = build_stiffening_ring_mesh(1000.0, 12.0, 2200.0, 80.0, 10.0, &sec);
        let aabb = mesh.compute_aabb();
        // 外翼缘宽 80mm → Z 向应跨越 2200 ± 40 = [2160..2240]
        if ro < 1090.0 || (aabb.max[2] - aabb.min[2]) < 78.0 {
            return Err("T80×10 加强圈应包含 80mm 轴向外翼缘");
        }
        Ok(())
    }
}
