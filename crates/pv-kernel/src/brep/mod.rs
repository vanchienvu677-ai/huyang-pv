//! L2 SolidCore 纯 Rust B-Rep 几何底座与视口网格/测量统一桥接层
//!
//! 将原本割裂在 L3 导出层的 SolidCore B-Rep 构建与开孔布尔流水线下沉至 L2 `pv-kernel`，实现：
//! 1. 与 L3 `pv-export` 共享同一套主构件、封头、接管、马鞍形补强圈、弧面鞍座 B-Rep 构体；
//! 2. 通过 `solidcore-tess` 将布尔裁剪后的精确 B-Rep 离散化为无裂隙三角网格与真实三维相贯线硬边；
//! 3. 通过 `solidcore_ops::measure` 对开孔扣除后的复杂实体执行精确积分重量/质心与 `closest_faces` 最小净距校验。

pub mod attachments_ap242;
mod attachments_ap242_standard;
pub mod eval;
pub mod nozzle;
pub mod primitives;
pub mod solidcraft;
pub mod tess;
#[cfg(test)]
mod tests;

pub use attachments_ap242::{
    AttachmentBrepBuildResult, AttachmentBrepDiagnostic, build_attachment_bodies_ap242,
    build_attachment_bodies_ap242_with_extra,
};
pub(crate) use eval::build_main_component_brep_with_cg;
pub use eval::{
    attachment_is_complex_nozzle, build_main_component_brep, build_nozzle_brep_meshes,
    mc_has_complex_nozzle,
};
pub use nozzle::{
    build_nozzle_bodies, build_other_attachment_body, cut_nozzles_on_main_body_for_document,
    cut_nozzles_on_main_body_with_skip, main_shell_geom_info,
};
pub use primitives::{
    build_main_component_body, make_hollow_cone_body, make_hollow_cylinder_body,
    make_knuckled_cone_body, make_shell_inner_cavity_body, round_body_edges_by_z,
};
pub use solidcore_ops::Body;
pub use solidcore_record::brep::Brep as SolidcoreRecord;
pub use tess::{
    CadTessellationDiagnostics, body_to_cad_mesh, body_to_cad_mesh_with_diagnostics,
    measure_body_physical_props, measure_brep_min_clearance, record_to_cad_mesh_with_diagnostics,
};

use glam::{Mat4, Quat, Vec3};
use pv_model::AssemblyPoint;
use solidcore_ops::session;
use std::sync::Once;

static SOLIDCORE_SESSION_INIT: Once = Once::new();

/// 单位 4×4 双精度刚体矩阵
pub const IDENTITY_F64: [[f64; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// 全局幂等初始化 SolidCore 会话内核修复选项（开启上游全量几何稳健性修复）
pub fn ensure_solidcore_session() {
    SOLIDCORE_SESSION_INIT.call_once(|| {
        let _ = session::set_fixes(solidcore::kernel::UpstreamFixes::NAMES.iter().copied());
    });
}

/// 将 `glam::Mat4`（列主序）经双精度 Gram-Schmidt 重正交化转换为 SolidCore 刚体矩阵
///
/// SolidCore 的 `Body::transform` 与 `solidcore_step` 均采用「前 3 行存 X/Y/Z 单位基向量、
/// 第 4 行存平移、第 4 列为 `(0,0,0,1)`」的内存布局，与 `glam::Mat4::to_cols_array_2d()` 一致，
/// 严禁再行转置；重正交化可消除 f32 矩阵乘积微误差导致的 `NotRigid` 报错。
#[must_use]
pub fn mat4_to_rigid_col_major_f64(m: Mat4) -> [[f64; 4]; 4] {
    let x_raw = m.x_axis;
    let y_raw = m.y_axis;
    let t_raw = m.w_axis;

    let mut x = [f64::from(x_raw.x), f64::from(x_raw.y), f64::from(x_raw.z)];
    let x_len = (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt();
    if x_len > 1e-9 {
        x = [x[0] / x_len, x[1] / x_len, x[2] / x_len];
    } else {
        x = [1.0, 0.0, 0.0];
    }

    let y0 = [f64::from(y_raw.x), f64::from(y_raw.y), f64::from(y_raw.z)];
    let xy_dot = x[0] * y0[0] + x[1] * y0[1] + x[2] * y0[2];
    let mut y = [
        y0[0] - xy_dot * x[0],
        y0[1] - xy_dot * x[1],
        y0[2] - xy_dot * x[2],
    ];
    let y_len = (y[0] * y[0] + y[1] * y[1] + y[2] * y[2]).sqrt();
    if y_len > 1e-9 {
        y = [y[0] / y_len, y[1] / y_len, y[2] / y_len];
    } else {
        y = if x[2].abs() < 0.9 {
            [-x[1], x[0], 0.0]
        } else {
            [0.0, -x[2], x[1]]
        };
        let l = (y[0] * y[0] + y[1] * y[1] + y[2] * y[2]).sqrt().max(1e-9);
        y = [y[0] / l, y[1] / l, y[2] / l];
    }

    let z = [
        x[1] * y[2] - x[2] * y[1],
        x[2] * y[0] - x[0] * y[2],
        x[0] * y[1] - x[1] * y[0],
    ];

    [
        [x[0], x[1], x[2], 0.0],
        [y[0], y[1], y[2], 0.0],
        [z[0], z[1], z[2], 0.0],
        [
            f64::from(t_raw.x),
            f64::from(t_raw.y),
            f64::from(t_raw.z),
            1.0,
        ],
    ]
}

/// 生成供 `solidcore_ops::Body::transform` 使用的 4×4 刚体变换矩阵（重用正交化转换）
#[must_use]
pub fn mat4_to_row_major_f64(m: Mat4) -> [[f64; 4]; 4] {
    mat4_to_rigid_col_major_f64(m)
}

/// 将装配点坐标轴方位转化为 `Quat`
#[must_use]
pub fn assembly_frame_quat_brep(ap: &AssemblyPoint) -> Quat {
    let (x, y, z) = ap.world_axes();
    let mat = Mat4::from_cols(
        glam::Vec4::new(x[0] as f32, x[1] as f32, x[2] as f32, 0.0),
        glam::Vec4::new(y[0] as f32, y[1] as f32, y[2] as f32, 0.0),
        glam::Vec4::new(z[0] as f32, z[1] as f32, z[2] as f32, 0.0),
        glam::Vec4::new(0.0, 0.0, 0.0, 1.0),
    );
    Quat::from_mat4(&mat)
}

/// 按给定轴向量与原位生成局部-世界变换矩阵
#[must_use]
pub fn segment_local_to_world(ap: &AssemblyPoint, seg_cursor_mm: f64) -> Mat4 {
    let base_rot = assembly_frame_quat_brep(ap);
    let origin = Vec3::new(
        ap.origin_mm[0] as f32,
        ap.origin_mm[1] as f32,
        ap.origin_mm[2] as f32,
    );
    let axis_dir = base_rot * Vec3::Z;
    let seg_origin = origin + axis_dir * (seg_cursor_mm as f32);
    Mat4::from_translation(seg_origin) * Mat4::from_quat(base_rot)
}
