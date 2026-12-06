//! 人孔启闭机构分档标准三维网格（按 HG/T 21514~21526-2014 机械尺寸分档查表生成）。
//!
//! 局部坐标系约定（由 `nozzle.rs` 传入）：
//! - `+Z`: 人孔外伸轴向（由容器壳体指向法兰端面与盲盖外侧）
//! - `+X`: 母壳切向（面对立式容器径向人孔时的右侧）
//! - `+Y`: 母壳轴向（立式容器径向人孔的竖直向上方向）

use crate::mesh_builders::{make_box, make_solid_cylinder};
use glam::{Mat4, Quat, Vec3};
use pv_geom::{CadMesh, MeshVertex};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// 构造支持开盖角度运动学预览的人孔启闭机构网格，返回 `(机构合并网格, 盲盖开盖变换矩阵)`。
///
/// - `open_angle_deg`：开盖预览角度（`0.0..=120.0`），`> 0.5°` 时按各机构真实转轴旋转活动件与盲盖；
/// - 水平吊盖：先沿 `+Z` 顶升 18 mm 脱离密封面，再绕套筒轴线（`+Z`）回转；
/// - 垂直吊盖：绕竖向套筒轴线（`+Y`）向外摆开；
/// - 回转盖 / 快开手轮 / 长圆形回转盖：绕侧铰链竖向销轴（`+Y`）向外摆开；
/// - 常压盲盖：无铰链，沿 `+Z` 轴向直线平移抽出便于检修预览。
#[allow(clippy::too_many_arguments)]
pub(super) fn build_manhole_mechanism_kinematic(
    open_mechanism: &str,
    open_dir: &str,
    dn_mm: f64,
    flg_ro: f32,
    r_out: f32,
    pipe_end: f32,
    proj: f32,
    cover_z0: f32,
    cover_z1: f32,
    arm_rise_mm: f32,
    open_angle_deg: f32,
) -> (CadMesh, Mat4) {
    let mech_dims = pv_standards::find_manhole_mech_dims(dn_mm.round().max(100.0) as u32);
    let sleeve_r = (mech_dims.davit_sleeve_od_mm * 0.5) as f32;
    let arm_r = (mech_dims.davit_arm_od_mm * 0.5) as f32;
    let screw_r = (mech_dims.davit_screw_dia_mm * 0.5) as f32;
    let sleeve_off = mech_dims.davit_sleeve_offset_mm as f32;
    let handle_span = mech_dims.handle_span_mm as f32;
    let handle_r = (mech_dims.handle_rod_dia_mm * 0.5) as f32;

    let mut static_mesh = CadMesh::default();
    let mut moving_mesh = CadMesh::default();
    let side_x: f32 = if open_dir.contains('左') { -1.0 } else { 1.0 };
    // 严格以标准机构类型路由；避免 "水平转臂" 的开盖方位标签误劫持回转盖或垂直吊盖
    let is_horizontal_davit = open_mechanism.contains("水平吊盖");
    let is_vertical_davit = open_mechanism.contains("垂直吊盖");
    let is_quick_open = open_mechanism.contains("快开");
    let is_atmospheric_cover = open_mechanism.contains("常压盲盖");

    let flg_h = (proj - pipe_end).max(14.0);
    let cover_h = (cover_z1 - cover_z0).max(10.0);
    let cover_mid_z = 0.5 * (cover_z0 + cover_z1);
    let clamped_deg = open_angle_deg.clamp(0.0, 120.0);
    let open_rad = clamped_deg.to_radians();

    let cover_open_xform = if is_horizontal_davit {
        let sleeve_x = side_x * (flg_ro + sleeve_off);
        let sleeve_z0 = pipe_end - 95.0;
        let sleeve_len = (proj - sleeve_z0 + 18.0).max(125.0);

        let brace_x0 = side_x * (r_out - 2.0);
        let brace_x1 = sleeve_x;
        let brace_w = (brace_x1 - brace_x0).abs().max(24.0);
        let brace = make_box(
            brace_w,
            mech_dims.hinge_ear_thk_mm as f32,
            (sleeve_len * 0.72).max(80.0),
        );
        static_mesh.append_transformed(
            &brace,
            Mat4::from_translation(Vec3::new(
                0.5 * (brace_x0 + brace_x1),
                0.0,
                sleeve_z0 + sleeve_len * 0.44,
            )),
        );

        let sleeve = make_solid_cylinder(sleeve_r, sleeve_len, 18);
        static_mesh.append_transformed(
            &sleeve,
            Mat4::from_translation(Vec3::new(sleeve_x, 0.0, sleeve_z0)),
        );
        for ring_z in [sleeve_z0 + 4.0, sleeve_z0 + sleeve_len - 12.0] {
            let collar = make_solid_cylinder(sleeve_r + 8.0, 10.0, 18);
            static_mesh.append_transformed(
                &collar,
                Mat4::from_translation(Vec3::new(sleeve_x, 0.0, ring_z)),
            );
        }

        let arm_z = cover_z1 + arm_rise_mm.clamp(95.0, 175.0);
        let bend_r = 105.0_f32.min((arm_z - (sleeve_z0 + sleeve_len) + 30.0).max(55.0));
        let arm_pts =
            build_bent_arm_path_xz(sleeve_x, sleeve_z0 + 12.0, arm_z, 0.0, bend_r, side_x, 12);
        let arm_pipe = make_swept_rod_mesh(&arm_pts, arm_r, 14);
        moving_mesh.append_transformed(&arm_pipe, Mat4::IDENTITY);

        let hook_ring_h = 46.0_f32;
        append_u_ring_on_z_face(
            &mut moving_mesh,
            Vec3::new(0.0, 0.0, cover_z1),
            28.0,
            hook_ring_h,
            handle_r,
            0.0,
        );
        let hook_rod_z0 = cover_z1 + hook_ring_h - 8.0;
        let hook_rod_len = (arm_z - hook_rod_z0 + 52.0).max(55.0);
        let hook_rod = make_solid_cylinder(screw_r, hook_rod_len, 12);
        moving_mesh.append_transformed(
            &hook_rod,
            Mat4::from_translation(Vec3::new(0.0, 0.0, hook_rod_z0)),
        );
        let washer = make_solid_cylinder(screw_r * 2.1, 5.0, 16);
        moving_mesh.append_transformed(
            &washer,
            Mat4::from_translation(Vec3::new(0.0, 0.0, arm_z + 18.0)),
        );
        let nut1 = make_solid_cylinder(screw_r * 1.85, 16.0, 6);
        moving_mesh.append_transformed(
            &nut1,
            Mat4::from_translation(Vec3::new(0.0, 0.0, arm_z + 23.0)),
        );
        let nut2 = make_solid_cylinder(screw_r * 1.85, 14.0, 6);
        moving_mesh.append_transformed(
            &nut2,
            Mat4::from_translation(Vec3::new(0.0, 0.0, arm_z + 40.0)),
        );

        for sy in [-1.0_f32, 1.0_f32] {
            append_u_ring_on_z_face(
                &mut moving_mesh,
                Vec3::new(0.0, sy * (flg_ro * 0.48), cover_z1),
                handle_span,
                42.0,
                handle_r,
                0.0,
            );
        }

        if clamped_deg > 0.5 {
            let pivot = Vec3::new(sleeve_x, 0.0, 0.0);
            Mat4::from_translation(pivot + Vec3::new(0.0, 0.0, 18.0))
                * Mat4::from_rotation_z(side_x * open_rad)
                * Mat4::from_translation(-pivot)
        } else {
            Mat4::IDENTITY
        }
    } else if is_vertical_davit {
        let sleeve_x = side_x * (flg_ro + sleeve_off + 2.0);
        let sleeve_z = pipe_end + flg_h * 0.5;
        let sleeve_y0 = -75.0_f32;
        let sleeve_len = 150.0_f32;
        let rot_z_to_y = Mat4::from_quat(Quat::from_rotation_arc(Vec3::Z, Vec3::Y));

        let brace_x0 = side_x * (flg_ro - 6.0);
        let brace_w = (sleeve_x - brace_x0).abs().max(24.0);
        let brace = make_box(brace_w, 105.0, flg_h.max(20.0));
        static_mesh.append_transformed(
            &brace,
            Mat4::from_translation(Vec3::new(0.5 * (brace_x0 + sleeve_x), 0.0, sleeve_z)),
        );

        let sleeve = make_solid_cylinder(sleeve_r, sleeve_len, 18);
        static_mesh.append_transformed(
            &sleeve,
            Mat4::from_translation(Vec3::new(sleeve_x, sleeve_y0, sleeve_z)) * rot_z_to_y,
        );
        for ring_y in [sleeve_y0 + 6.0, sleeve_y0 + sleeve_len - 14.0] {
            let collar = make_solid_cylinder(sleeve_r + 8.0, 10.0, 18);
            static_mesh.append_transformed(
                &collar,
                Mat4::from_translation(Vec3::new(sleeve_x, ring_y, sleeve_z)) * rot_z_to_y,
            );
        }

        let arm_top_y = flg_ro + arm_rise_mm.clamp(78.0, 130.0);
        let bend_r = 105.0_f32;
        let arm_pts = build_vertical_davit_arm_path(
            sleeve_x,
            sleeve_y0 + 14.0,
            sleeve_z,
            arm_top_y,
            cover_mid_z,
            bend_r,
            side_x,
            12,
        );
        let arm_pipe = make_swept_rod_mesh(&arm_pts, arm_r, 14);
        moving_mesh.append_transformed(&arm_pipe, Mat4::IDENTITY);

        let lug_base_y = flg_ro - 2.0;
        let lug_h = 40.0_f32;
        append_u_ring_on_y_top(
            &mut moving_mesh,
            Vec3::new(0.0, lug_base_y, cover_mid_z),
            26.0,
            lug_h,
            handle_r,
        );
        let rod_y0 = lug_base_y + lug_h - 8.0;
        let rod_len = (arm_top_y - rod_y0 + 48.0).max(52.0);
        let hook_rod = make_solid_cylinder(screw_r, rod_len, 12);
        moving_mesh.append_transformed(
            &hook_rod,
            Mat4::from_translation(Vec3::new(0.0, rod_y0, cover_mid_z)) * rot_z_to_y,
        );
        let washer = make_solid_cylinder(screw_r * 2.1, 5.0, 16);
        moving_mesh.append_transformed(
            &washer,
            Mat4::from_translation(Vec3::new(0.0, arm_top_y + 18.0, cover_mid_z)) * rot_z_to_y,
        );
        let nut1 = make_solid_cylinder(screw_r * 1.85, 16.0, 6);
        moving_mesh.append_transformed(
            &nut1,
            Mat4::from_translation(Vec3::new(0.0, arm_top_y + 23.0, cover_mid_z)) * rot_z_to_y,
        );
        let nut2 = make_solid_cylinder(screw_r * 1.85, 14.0, 6);
        moving_mesh.append_transformed(
            &nut2,
            Mat4::from_translation(Vec3::new(0.0, arm_top_y + 40.0, cover_mid_z)) * rot_z_to_y,
        );

        for sx in [-1.0_f32, 1.0_f32] {
            append_u_ring_on_z_face(
                &mut moving_mesh,
                Vec3::new(sx * (flg_ro * 0.36), -flg_ro * 0.28, cover_z1),
                handle_span,
                40.0,
                handle_r,
                FRAC_PI_2,
            );
        }

        if clamped_deg > 0.5 {
            let pivot = Vec3::new(sleeve_x, 0.0, sleeve_z);
            Mat4::from_translation(pivot)
                * Mat4::from_rotation_y(side_x * open_rad)
                * Mat4::from_translation(-pivot)
        } else {
            Mat4::IDENTITY
        }
    } else if is_quick_open {
        let pivot = append_hinge_assembly_split(
            &mut static_mesh,
            &mut moving_mesh,
            side_x,
            flg_ro,
            pipe_end,
            flg_h,
            cover_z0,
            cover_h,
        );
        let screw = make_solid_cylinder(14.0, 82.0, 14);
        moving_mesh.append_transformed(
            &screw,
            Mat4::from_translation(Vec3::new(0.0, 0.0, cover_z1)),
        );
        let wheel_z = cover_z1 + 74.0;
        let hub = make_solid_cylinder(24.0, 22.0, 16);
        moving_mesh.append_transformed(
            &hub,
            Mat4::from_translation(Vec3::new(0.0, 0.0, wheel_z - 11.0)),
        );
        let wheel_r = (mech_dims.handwheel_od_mm as f32 * 0.5).clamp(95.0, 170.0);
        let rim =
            make_closed_torus_mesh(Vec3::new(0.0, 0.0, wheel_z), Vec3::Z, wheel_r, 11.0, 28, 12);
        moving_mesh.append_transformed(&rim, Mat4::IDENTITY);
        for k in 0..4 {
            let ang = (k as f32) * FRAC_PI_2;
            let spoke_path = [
                Vec3::new(18.0 * ang.cos(), 18.0 * ang.sin(), wheel_z),
                Vec3::new(wheel_r * ang.cos(), wheel_r * ang.sin(), wheel_z),
            ];
            let spoke = make_swept_rod_mesh(&spoke_path, 8.0, 10);
            moving_mesh.append_transformed(&spoke, Mat4::IDENTITY);
        }

        if clamped_deg > 0.5 {
            Mat4::from_translation(pivot)
                * Mat4::from_rotation_y(side_x * open_rad)
                * Mat4::from_translation(-pivot)
        } else {
            Mat4::IDENTITY
        }
    } else if is_atmospheric_cover {
        for sx in [-1.0_f32, 1.0_f32] {
            append_u_ring_on_z_face(
                &mut moving_mesh,
                Vec3::new(sx * (flg_ro * 0.42), 0.0, cover_z1),
                50.0,
                44.0,
                8.5,
                FRAC_PI_2,
            );
        }
        if clamped_deg > 0.5 {
            Mat4::from_translation(Vec3::new(0.0, 0.0, (clamped_deg / 90.0) * 180.0))
        } else {
            Mat4::IDENTITY
        }
    } else {
        let pivot = append_hinge_assembly_split(
            &mut static_mesh,
            &mut moving_mesh,
            side_x,
            flg_ro,
            pipe_end,
            flg_h,
            cover_z0,
            cover_h,
        );
        append_u_ring_on_z_face(
            &mut moving_mesh,
            Vec3::new(-side_x * (flg_ro * 0.46), 0.0, cover_z1),
            52.0,
            44.0,
            8.5,
            FRAC_PI_2,
        );

        if clamped_deg > 0.5 {
            Mat4::from_translation(pivot)
                * Mat4::from_rotation_y(side_x * open_rad)
                * Mat4::from_translation(-pivot)
        } else {
            Mat4::IDENTITY
        }
    };

    static_mesh.append_transformed(&moving_mesh, cover_open_xform);
    (static_mesh, cover_open_xform)
}

/// 回转盖铰链（外置旋转立柱、固定双耳板、销轴及盲盖背面上下双平行拉杆转臂），返回销轴中心。
#[allow(clippy::too_many_arguments)]
fn append_hinge_assembly_split(
    static_mesh: &mut CadMesh,
    moving_mesh: &mut CadMesh,
    side_x: f32,
    flg_ro: f32,
    pipe_end: f32,
    flg_h: f32,
    cover_z0: f32,
    cover_h: f32,
) -> Vec3 {
    let pin_x = side_x * (flg_ro + 48.0);
    let pin_z = cover_z0 + cover_h * 0.5;
    let rot_z_to_y = Mat4::from_quat(Quat::from_rotation_arc(Vec3::Z, Vec3::Y));

    // 1. 法兰侧固定双耳板与外置支撑立柱（跨接主法兰至铰链销轴套筒）
    let ear_len = 72.0_f32;
    let ear_x = side_x * (flg_ro + 20.0);
    let col_h = (pin_z - pipe_end + 18.0).max(34.0);
    let col_post = make_solid_cylinder(15.0, col_h, 16);
    static_mesh.append_transformed(
        &col_post,
        Mat4::from_translation(Vec3::new(pin_x, 0.0, pipe_end - 4.0)),
    );
    for sy in [-24.0_f32, 24.0_f32] {
        let flg_ear = make_box(ear_len, 12.0, flg_h.min(28.0));
        static_mesh.append_transformed(
            &flg_ear,
            Mat4::from_translation(Vec3::new(ear_x, sy, pipe_end + flg_h * 0.5)),
        );
        let pin_lug = make_box(36.0, 12.0, (pin_z - pipe_end + 14.0).max(30.0));
        static_mesh.append_transformed(
            &pin_lug,
            Mat4::from_translation(Vec3::new(
                side_x * (flg_ro + 38.0),
                sy,
                0.5 * (pipe_end + pin_z),
            )),
        );
    }

    // 2. HG/T 21518 回转盖双平行长转臂拉杆：自盲盖背面上表面跨向铰链套筒，加横向连桥与端套
    let arm_start_x = side_x * (flg_ro * 0.12);
    let arm_len = (pin_x - arm_start_x).abs().max(60.0);
    let arm_mid_x = 0.5 * (arm_start_x + pin_x);
    let arm_z = (cover_z0 + cover_h + 7.0).max(pin_z);
    for sy in [-24.0_f32, 24.0_f32] {
        let arm = make_box(arm_len, 12.0, 14.0);
        moving_mesh.append_transformed(
            &arm,
            Mat4::from_translation(Vec3::new(arm_mid_x, sy, arm_z)),
        );
        let sleeve = make_solid_cylinder(13.0, 16.0, 14);
        moving_mesh.append_transformed(
            &sleeve,
            Mat4::from_translation(Vec3::new(pin_x, sy - 8.0, pin_z)) * rot_z_to_y,
        );
    }
    let bridge = make_box(18.0, 60.0, 12.0);
    moving_mesh.append_transformed(
        &bridge,
        Mat4::from_translation(Vec3::new(arm_start_x + side_x * 16.0, 0.0, arm_z)),
    );

    let pin_len = 84.0_f32;
    let pin = make_solid_cylinder(10.0, pin_len, 14);
    static_mesh.append_transformed(
        &pin,
        Mat4::from_translation(Vec3::new(pin_x, -pin_len * 0.5, pin_z)) * rot_z_to_y,
    );
    let cap = make_solid_cylinder(15.0, 8.0, 14);
    static_mesh.append_transformed(
        &cap,
        Mat4::from_translation(Vec3::new(pin_x, pin_len * 0.5 - 2.0, pin_z)) * rot_z_to_y,
    );
    let bot_washer = make_solid_cylinder(14.0, 6.0, 14);
    static_mesh.append_transformed(
        &bot_washer,
        Mat4::from_translation(Vec3::new(pin_x, -pin_len * 0.5 - 2.0, pin_z)) * rot_z_to_y,
    );

    Vec3::new(pin_x, 0.0, pin_z)
}

/// 生成长圆形（跑道型）XY 平面逆时针闭合轮廓点列（长轴沿 Y，半直段 `half_flat_y`，两端半圆半径 `radius`）。
pub(super) fn racetrack_loop_2d(
    radius: f32,
    half_flat_y: f32,
    segs_per_arc: usize,
) -> Vec<(f32, f32)> {
    let segs = segs_per_arc.max(6);
    let mut pts = Vec::with_capacity(segs * 2 + 2);
    for i in 0..=segs {
        let a = (i as f32) * PI / (segs as f32);
        pts.push((radius * a.cos(), half_flat_y + radius * a.sin()));
    }
    for i in 0..=segs {
        let a = PI + (i as f32) * PI / (segs as f32);
        pts.push((radius * a.cos(), -half_flat_y + radius * a.sin()));
    }
    pts
}

/// 按跑道型螺栓中心线周长弧长均匀分布 `n_bolts` 个螺栓孔坐标 `(x, y)`（关于 X/Y 轴双对称）。
pub(super) fn racetrack_bolt_positions(
    r_bcd: f32,
    half_flat_y: f32,
    n_bolts: u32,
) -> Vec<(f32, f32)> {
    let n = n_bolts.max(4) as usize;
    let straight_len = (2.0 * half_flat_y).max(0.0);
    let arc_len = PI * r_bcd;
    let perim = 2.0 * straight_len + 2.0 * arc_len;
    if perim <= 1e-3 {
        return Vec::new();
    }
    let step = perim / (n as f32);
    let mut pts = Vec::with_capacity(n);
    for i in 0..n {
        let mut s = ((i as f32 + 0.5) * step) % perim;
        let pt = if s < straight_len {
            (r_bcd, -half_flat_y + s)
        } else {
            s -= straight_len;
            if s < arc_len {
                let a = (s / arc_len) * PI;
                (r_bcd * a.cos(), half_flat_y + r_bcd * a.sin())
            } else {
                s -= arc_len;
                if s < straight_len {
                    (-r_bcd, half_flat_y - s)
                } else {
                    s -= straight_len;
                    let a = PI + (s / arc_len) * PI;
                    (r_bcd * a.cos(), -half_flat_y + r_bcd * a.sin())
                }
            }
        };
        pts.push(pt);
    }
    pts
}

/// 生成严格水密闭合的跑道型空心筒节/法兰环/垫片实体（长轴沿 Y，挤出范围 `z0..z1`）。
pub(super) fn make_racetrack_tube_mesh(
    r_in: f32,
    r_out: f32,
    half_flat_y: f32,
    z0: f32,
    z1: f32,
    segs_per_arc: usize,
) -> CadMesh {
    let mut mesh = CadMesh::default();
    if r_out <= r_in + 0.1 || z1 <= z0 + 0.05 {
        return mesh;
    }
    let outer = racetrack_loop_2d(r_out, half_flat_y, segs_per_arc);
    let inner = racetrack_loop_2d(r_in, half_flat_y, segs_per_arc);
    let n = outer.len();
    if n < 6 || inner.len() != n {
        return mesh;
    }

    let mut push_ring = |pts: &[(f32, f32)], z: f32, sign: f32| -> u32 {
        let base = mesh.vertices.len() as u32;
        for &(x, y) in pts {
            let cy = y.clamp(-half_flat_y, half_flat_y);
            let n2 = Vec3::new(x, y - cy, 0.0).normalize_or_zero() * sign;
            let normal = if n2.length_squared() > 1e-6 {
                n2
            } else {
                Vec3::new(sign, 0.0, 0.0)
            };
            mesh.vertices.push(MeshVertex {
                position: [x, y, z],
                normal: normal.to_array(),
            });
        }
        base
    };

    let o_bot = push_ring(&outer, z0, 1.0);
    let o_top = push_ring(&outer, z1, 1.0);
    let i_bot = push_ring(&inner, z0, -1.0);
    let i_top = push_ring(&inner, z1, -1.0);

    for i in 0..n {
        let inext = (i + 1) % n;
        let iu = i as u32;
        let inu = inext as u32;

        mesh.indices.extend_from_slice(&[
            o_bot + iu,
            o_bot + inu,
            o_top + inu,
            o_bot + iu,
            o_top + inu,
            o_top + iu,
        ]);
        mesh.indices.extend_from_slice(&[
            i_bot + iu,
            i_top + inu,
            i_bot + inu,
            i_bot + iu,
            i_top + iu,
            i_top + inu,
        ]);
        mesh.indices.extend_from_slice(&[
            o_top + iu,
            o_top + inu,
            i_top + inu,
            o_top + iu,
            i_top + inu,
            i_top + iu,
        ]);
        mesh.indices.extend_from_slice(&[
            o_bot + iu,
            i_bot + inu,
            o_bot + inu,
            o_bot + iu,
            i_bot + iu,
            i_bot + inu,
        ]);
    }
    mesh
}

/// 生成严格水密闭合的跑道型实心盖板实体（用于 HG/T 21526 长圆形盲盖与密封面凸台）。
pub(super) fn make_racetrack_solid_plate_mesh(
    r_out: f32,
    half_flat_y: f32,
    z0: f32,
    z1: f32,
    segs_per_arc: usize,
) -> CadMesh {
    let mut mesh = CadMesh::default();
    if r_out <= 1.0 || z1 <= z0 + 0.05 {
        return mesh;
    }
    let outer = racetrack_loop_2d(r_out, half_flat_y, segs_per_arc);
    let n = outer.len();
    if n < 6 {
        return mesh;
    }

    let o_bot = mesh.vertices.len() as u32;
    for &(x, y) in &outer {
        let cy = y.clamp(-half_flat_y, half_flat_y);
        let n2 = Vec3::new(x, y - cy, 0.0).normalize_or_zero();
        mesh.vertices.push(MeshVertex {
            position: [x, y, z0],
            normal: n2.to_array(),
        });
    }
    let o_top = mesh.vertices.len() as u32;
    for &(x, y) in &outer {
        let cy = y.clamp(-half_flat_y, half_flat_y);
        let n2 = Vec3::new(x, y - cy, 0.0).normalize_or_zero();
        mesh.vertices.push(MeshVertex {
            position: [x, y, z1],
            normal: n2.to_array(),
        });
    }

    let bot_center = mesh.vertices.len() as u32;
    mesh.vertices.push(MeshVertex {
        position: [0.0, 0.0, z0],
        normal: [0.0, 0.0, -1.0],
    });
    let top_center = mesh.vertices.len() as u32;
    mesh.vertices.push(MeshVertex {
        position: [0.0, 0.0, z1],
        normal: [0.0, 0.0, 1.0],
    });

    for i in 0..n {
        let inext = (i + 1) % n;
        let iu = i as u32;
        let inu = inext as u32;
        mesh.indices.extend_from_slice(&[
            o_bot + iu,
            o_bot + inu,
            o_top + inu,
            o_bot + iu,
            o_top + inu,
            o_top + iu,
        ]);
        mesh.indices
            .extend_from_slice(&[bot_center, o_bot + inu, o_bot + iu]);
        mesh.indices
            .extend_from_slice(&[top_center, o_top + iu, o_top + inu]);
    }
    mesh
}

/// 生成水平吊盖 90° 圆弧弯管转臂中心线（位于 XZ 平面）
fn build_bent_arm_path_xz(
    sleeve_x: f32,
    z_start: f32,
    arm_z: f32,
    target_x: f32,
    bend_r: f32,
    side_x: f32,
    arc_segs: usize,
) -> Vec<Vec3> {
    let mut pts = Vec::with_capacity(arc_segs + 4);
    let bend_start_z = (arm_z - bend_r).max(z_start + 20.0);
    let cx = sleeve_x - side_x * bend_r;
    let cz = bend_start_z;

    pts.push(Vec3::new(sleeve_x, 0.0, z_start));
    pts.push(Vec3::new(sleeve_x, 0.0, bend_start_z));
    for i in 1..=arc_segs {
        let t = i as f32 / arc_segs as f32;
        let theta = t * FRAC_PI_2;
        let x = cx + side_x * bend_r * theta.cos();
        let z = cz + bend_r * theta.sin();
        pts.push(Vec3::new(x, 0.0, z));
    }
    pts.push(Vec3::new(target_x - side_x * 16.0, 0.0, arm_z));
    pts
}

/// 生成垂直吊盖 90° 圆弧弯管转臂中心线（沿 +Y 升起并经圆弧弯至盖顶上方）
#[allow(clippy::too_many_arguments)]
fn build_vertical_davit_arm_path(
    sleeve_x: f32,
    y_start: f32,
    sleeve_z: f32,
    arm_top_y: f32,
    cover_mid_z: f32,
    bend_r: f32,
    side_x: f32,
    arc_segs: usize,
) -> Vec<Vec3> {
    let mut pts = Vec::with_capacity(arc_segs + 4);
    let bend_start_y = (arm_top_y - bend_r).max(y_start + 40.0);
    let cx = sleeve_x - side_x * bend_r;
    let cy = bend_start_y;

    pts.push(Vec3::new(sleeve_x, y_start, sleeve_z));
    pts.push(Vec3::new(sleeve_x, bend_start_y, sleeve_z));
    for i in 1..=arc_segs {
        let t = i as f32 / arc_segs as f32;
        let theta = t * FRAC_PI_2;
        let x = cx + side_x * bend_r * theta.cos();
        let y = cy + bend_r * theta.sin();
        // 在弯管段同时平滑过渡到盲盖中心厚度平面 cover_mid_z
        let z = sleeve_z + (cover_mid_z - sleeve_z) * t;
        pts.push(Vec3::new(x, y, z));
    }
    pts.push(Vec3::new(-side_x * 16.0, arm_top_y, cover_mid_z));
    pts
}

/// 在盖面外端面（`+Z` 朝外）生成真实圆角弯折 U 形圆钢拉手/吊环
fn append_u_ring_on_z_face(
    mesh: &mut CadMesh,
    center: Vec3,
    half_span: f32,
    height: f32,
    rod_r: f32,
    rot_z_rad: f32,
) {
    let corner_r = (half_span * 0.45).min(height * 0.55).max(rod_r * 1.4);
    let straight_h = (height - corner_r).max(4.0);
    let flat_half = (half_span - corner_r).max(0.0);
    let segs = 6usize;

    let mut local_pts = Vec::with_capacity(segs * 2 + 4);
    local_pts.push(Vec3::new(-half_span, 0.0, 0.0));
    local_pts.push(Vec3::new(-half_span, 0.0, straight_h));
    for i in 1..=segs {
        let a = PI - (i as f32 / segs as f32) * FRAC_PI_2;
        local_pts.push(Vec3::new(
            -flat_half + corner_r * a.cos(),
            0.0,
            straight_h + corner_r * a.sin(),
        ));
    }
    for i in 1..=segs {
        let a = FRAC_PI_2 - (i as f32 / segs as f32) * FRAC_PI_2;
        local_pts.push(Vec3::new(
            flat_half + corner_r * a.cos(),
            0.0,
            straight_h + corner_r * a.sin(),
        ));
    }
    local_pts.push(Vec3::new(half_span, 0.0, 0.0));

    let rod = make_swept_rod_mesh(&local_pts, rod_r, 10);
    let xf = Mat4::from_translation(center) * Mat4::from_rotation_z(rot_z_rad);
    mesh.append_transformed(&rod, xf);
}

/// 在盲盖外圆顶端（`+Y` 朝上）生成 U 形圆钢吊环
fn append_u_ring_on_y_top(
    mesh: &mut CadMesh,
    base_center: Vec3,
    half_span: f32,
    height: f32,
    rod_r: f32,
) {
    let rot_z_to_y = Mat4::from_quat(Quat::from_rotation_arc(Vec3::Z, Vec3::Y));
    let mut tmp = CadMesh::default();
    append_u_ring_on_z_face(&mut tmp, Vec3::ZERO, half_span, height, rod_r, 0.0);
    mesh.append_transformed(&tmp, Mat4::from_translation(base_center) * rot_z_to_y);
}

/// 沿任意 3D 折线扫掠生成严格水密闭合的圆形截面管/杆实体（Parallel-Transport 无扭转标架 + 两端封盖）
pub(super) fn make_swept_rod_mesh(path: &[Vec3], radius: f32, radial_segs: usize) -> CadMesh {
    let mut mesh = CadMesh::default();
    if path.len() < 2 || radius <= 0.0 || radial_segs < 3 {
        return mesh;
    }

    // 过滤极短重复点，防止零长度切向量
    let mut clean: Vec<Vec3> = Vec::with_capacity(path.len());
    for &p in path {
        if clean
            .last()
            .is_none_or(|&prev| prev.distance_squared(p) > 1e-4)
        {
            clean.push(p);
        }
    }
    if clean.len() < 2 {
        return mesh;
    }

    let n_pts = clean.len();
    let mut tangents = Vec::with_capacity(n_pts);
    for i in 0..n_pts {
        let t = if i == 0 {
            (clean[1] - clean[0]).normalize_or_zero()
        } else if i + 1 == n_pts {
            (clean[i] - clean[i - 1]).normalize_or_zero()
        } else {
            let t0 = (clean[i] - clean[i - 1]).normalize_or_zero();
            let t1 = (clean[i + 1] - clean[i]).normalize_or_zero();
            (t0 + t1).normalize_or_zero()
        };
        tangents.push(if t.length_squared() > 1e-6 {
            t
        } else {
            Vec3::Z
        });
    }

    // 初始正交法向与副法向（Parallel-Transport Frame）
    let ref_up = if tangents[0].z.abs() < 0.9 {
        Vec3::Z
    } else {
        Vec3::X
    };
    let mut normal = tangents[0].cross(ref_up).normalize_or_zero();
    if normal.length_squared() < 1e-6 {
        normal = Vec3::Y;
    }
    let mut binormal = tangents[0].cross(normal).normalize_or_zero();

    let mut frames = Vec::with_capacity(n_pts);
    frames.push((normal, binormal));
    for i in 1..n_pts {
        let prev_t = tangents[i - 1];
        let cur_t = tangents[i];
        let rot = Quat::from_rotation_arc(prev_t, cur_t);
        normal = (rot * normal).normalize_or_zero();
        // 重新正交化消除浮点漂移
        normal = (normal - cur_t * normal.dot(cur_t)).normalize_or_zero();
        binormal = cur_t.cross(normal).normalize_or_zero();
        frames.push((normal, binormal));
    }

    // 生成各截面圆环顶点
    let stride = radial_segs as u32;
    for (pi, &pt) in clean.iter().enumerate() {
        let (n, b) = frames[pi];
        for s in 0..radial_segs {
            let a = (s as f32) * TAU / (radial_segs as f32);
            let dir = n * a.cos() + b * a.sin();
            let pos = pt + dir * radius;
            mesh.vertices.push(MeshVertex {
                position: pos.to_array(),
                normal: dir.to_array(),
            });
        }
    }

    // 管身侧面三角形（严格共享边，法向朝外）
    for pi in 0..(n_pts - 1) {
        let r0 = (pi as u32) * stride;
        let r1 = ((pi + 1) as u32) * stride;
        for s in 0..radial_segs {
            let sn = (s + 1) % radial_segs;
            let a = r0 + s as u32;
            let b = r0 + sn as u32;
            let c = r1 + sn as u32;
            let d = r1 + s as u32;
            mesh.indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    // 起点与终点封盖（复用圆环边界顶点保证水密闭合）
    let start_center_idx = mesh.vertices.len() as u32;
    mesh.vertices.push(MeshVertex {
        position: clean[0].to_array(),
        normal: (-tangents[0]).to_array(),
    });
    for s in 0..radial_segs {
        let sn = (s + 1) % radial_segs;
        mesh.indices
            .extend_from_slice(&[start_center_idx, sn as u32, s as u32]);
    }

    let end_ring_base = ((n_pts - 1) as u32) * stride;
    let end_center_idx = mesh.vertices.len() as u32;
    mesh.vertices.push(MeshVertex {
        position: clean[n_pts - 1].to_array(),
        normal: tangents[n_pts - 1].to_array(),
    });
    for s in 0..radial_segs {
        let sn = (s + 1) % radial_segs;
        mesh.indices.extend_from_slice(&[
            end_center_idx,
            end_ring_base + s as u32,
            end_ring_base + sn as u32,
        ]);
    }

    mesh
}

/// 生成严格水密闭合的圆环面实体（用于快开人孔圆环手轮轮圈）
fn make_closed_torus_mesh(
    center: Vec3,
    normal_axis: Vec3,
    major_r: f32,
    minor_r: f32,
    major_segs: usize,
    minor_segs: usize,
) -> CadMesh {
    let mut mesh = CadMesh::default();
    if major_segs < 6 || minor_segs < 6 || major_r <= minor_r {
        return mesh;
    }
    let axis = normal_axis.normalize_or_zero();
    let ref_v = if axis.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    let u_vec = axis.cross(ref_v).normalize_or_zero();
    let v_vec = axis.cross(u_vec).normalize_or_zero();

    for i in 0..major_segs {
        let phi = (i as f32) * TAU / (major_segs as f32);
        let radial = u_vec * phi.cos() + v_vec * phi.sin();
        let ring_center = center + radial * major_r;
        for j in 0..minor_segs {
            let theta = (j as f32) * TAU / (minor_segs as f32);
            let n = radial * theta.cos() + axis * theta.sin();
            let p = ring_center + n * minor_r;
            mesh.vertices.push(MeshVertex {
                position: p.to_array(),
                normal: n.to_array(),
            });
        }
    }

    let stride = minor_segs as u32;
    for i in 0..major_segs {
        let inext = (i + 1) % major_segs;
        let r0 = (i as u32) * stride;
        let r1 = (inext as u32) * stride;
        for j in 0..minor_segs {
            let jnext = (j + 1) % minor_segs;
            let a = r0 + j as u32;
            let b = r1 + j as u32;
            let c = r1 + jnext as u32;
            let d = r0 + jnext as u32;
            mesh.indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swivel_cover_with_horizontal_open_dir_is_not_hijacked_as_davit() -> Result<(), &'static str>
    {
        let (mesh, _) = build_manhole_mechanism_kinematic(
            "回转盖",
            "水平转臂",
            500.0,
            340.0,
            262.0,
            560.0,
            603.0,
            606.0,
            640.0,
            95.0,
            0.0,
        );
        let aabb = mesh.compute_aabb();
        // 真实回转盖无向上顶出 +95mm 的长悬臂立杆，Z 顶紧贴盲盖双臂（~690mm 内）且双臂外延跨过外置铰链立柱
        if aabb.max[2] > 710.0 || aabb.max[0] < 385.0 {
            return Err("回转盖应生成外置旋转立柱铰链并保留双平行转臂拉杆");
        }
        Ok(())
    }
}
