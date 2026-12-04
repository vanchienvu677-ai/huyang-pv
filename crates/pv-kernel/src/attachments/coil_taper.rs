//! 锥面/圆柱面盘管几何（供 `process_ext` 夹套盘管复用）

use crate::main_parts::shell_wall_thickness_mm;
use crate::mesh_builders::make_helical_tube_mesh;
use pv_geom::CadMesh;
use pv_model::{AttachmentExtraSpec, MainComponentKind};

/// 生成半管盘管网格：锥体按覆盖区间插值起止半径贴合锥面，圆柱等径。
/// 返回 `(盘管网格, 起始半径)`；起始半径供进出口短管定位复用。
#[must_use]
pub(crate) fn build_coil(
    parent_kind: &MainComponentKind,
    z0: f32,
    j_len: f32,
    pitch: f32,
    pipe_r: f32,
    parent_radius_mm: f64,
    extra: &AttachmentExtraSpec,
) -> (CadMesh, f32) {
    let is_half = extra.coil_radius_mm <= 40.0 || extra.coil_half_pipe;
    let (r0, r1) = coil_radii(
        parent_kind,
        z0,
        j_len,
        is_half,
        pipe_r,
        parent_radius_mm,
        extra.coil_radius_mm,
    );
    let in_rad = (extra.coil_inlet_angle_deg as f32).to_radians();
    let mesh = make_helical_tube_mesh(r0, r1, pipe_r, z0, j_len, pitch, is_half, in_rad);
    (mesh, r0)
}

/// 计算盘管起止半径。
///
/// 锥体（`Cone`）按盘管轴向覆盖区间线性插值起止半径，使螺旋贴合渐缩锥面；
/// 其余主构件两端半径相等，退化为等径圆柱螺旋（行为与原实现一致）。
#[must_use]
pub(crate) fn coil_radii(
    parent_kind: &MainComponentKind,
    z0: f32,
    j_len: f32,
    is_half: bool,
    pipe_r: f32,
    parent_radius_mm: f64,
    coil_radius_override: f64,
) -> (f32, f32) {
    match parent_kind {
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            length_mm,
            ..
        } => {
            let cone_len = (*length_mm as f32).max(1.0);
            let thk = shell_wall_thickness_mm(parent_kind) as f32;
            // d1 起始端(下)、d2 终止端(上)内径 → 外壁半径
            let ra = *d1_mm as f32 * 0.5 + thk;
            let rb = *d2_mm as f32 * 0.5 + thk;
            let t0 = (z0 / cone_len).clamp(0.0, 1.0);
            let t1 = ((z0 + j_len) / cone_len).clamp(0.0, 1.0);
            let off = if is_half { 0.0 } else { pipe_r };
            (ra + (rb - ra) * t0 + off, ra + (rb - ra) * t1 + off)
        }
        _ => {
            let r = if coil_radius_override > 40.0 {
                coil_radius_override as f32
            } else if is_half {
                parent_radius_mm as f32
            } else {
                parent_radius_mm as f32 + pipe_r
            };
            (r, r)
        }
    }
}
