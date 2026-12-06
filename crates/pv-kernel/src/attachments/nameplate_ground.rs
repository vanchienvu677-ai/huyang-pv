//! 独立铭牌支架与独立静电接地板 3D 几何构造器（第 2C 批彻底拆分）
//!
//! 尺寸真值全部取自 `pv_model` 三端统一常量（3D / BOM / DXF 同源），
//! 彻底解除旧实现对耳座 `extra.insulation_gap_mm` / `ground_independent_z_mm` 的串台借用。
//! 接地板几何对齐 `SH/T 3097-2017` 4.4.4 条：板 50×δ10、双孔 φ11、接地螺栓 `M10×30`。

use crate::mesh_builders::{make_box, make_standard_hex_bolt_assembly};
use glam::{Mat4, Vec3};
use pv_geom::CadMesh;
use pv_model::{
    GROUND_LUG_BOLT_HOLE_DIA_MM, NAMEPLATE_PLATE_HEIGHT_MM, NAMEPLATE_PLATE_THICKNESS_MM,
    NAMEPLATE_PLATE_WIDTH_MM,
};
use std::f32::consts::TAU;

/// 支架钣金壁厚（mm，U 型折弯薄壁）
const BRACKET_SHEET_T_MM: f32 = 3.0;

/// 独立铭牌支架网格：U 型折弯钣金支架 + 挂装铭牌片（180×168×δ1.5）
///
/// `standoff_mm` 为支架外伸总长（保温厚度 + 40 焊脚余量；调用前已完成自动推导与夹持）。
#[must_use]
pub(crate) fn build_nameplate_bracket_mesh(
    r_out: f32,
    standoff_mm: f32,
    plate_width_mm: f64,
    plate_height_mm: f64,
    angle_deg: f64,
    axial_offset_mm: f64,
) -> CadMesh {
    let st_w = plate_width_mm.max(80.0) as f32;
    let st_h = plate_height_mm.max(60.0) as f32;
    let standoff = standoff_mm.clamp(40.0, 260.0);
    let ang = (angle_deg as f32).to_radians();
    let rot = Mat4::from_rotation_z(ang);
    let z_pos = axial_offset_mm as f32;
    let mut local_mesh = CadMesh::default();

    // U 型折弯薄壁钣金支架（背板 + 上下折边 + 前立板，壁厚 3mm）
    let back_flange = make_box(BRACKET_SHEET_T_MM, st_w * 0.85, st_h);
    local_mesh.append_transformed(
        &back_flange,
        rot * Mat4::from_translation(Vec3::new(r_out + BRACKET_SHEET_T_MM * 0.5, 0.0, z_pos)),
    );
    for sz in [
        -(st_h * 0.5 - BRACKET_SHEET_T_MM * 0.5),
        st_h * 0.5 - BRACKET_SHEET_T_MM * 0.5,
    ] {
        let side_arm = make_box(standoff, st_w * 0.85, BRACKET_SHEET_T_MM);
        local_mesh.append_transformed(
            &side_arm,
            rot * Mat4::from_translation(Vec3::new(r_out + standoff * 0.5, 0.0, z_pos + sz)),
        );
    }
    let front_plate = make_box(BRACKET_SHEET_T_MM, st_w, st_h);
    local_mesh.append_transformed(
        &front_plate,
        rot * Mat4::from_translation(Vec3::new(r_out + standoff, 0.0, z_pos)),
    );
    // 挂装铭牌片（统一真值 180×168×δ1.5）
    let nameplate = make_box(
        NAMEPLATE_PLATE_THICKNESS_MM as f32,
        NAMEPLATE_PLATE_WIDTH_MM as f32,
        NAMEPLATE_PLATE_HEIGHT_MM as f32,
    );
    local_mesh.append_transformed(
        &nameplate,
        rot * Mat4::from_translation(Vec3::new(
            r_out + standoff + 2.0 + NAMEPLATE_PLATE_THICKNESS_MM as f32 * 0.5,
            0.0,
            z_pos,
        )),
    );
    local_mesh
}

/// 独立静电接地板网格：穿孔耳板（双孔 φ11）+ `M10×30` 接地螺栓副
///
/// 两孔沿板宽（切向）对称布置，孔心半距按「板宽/2 − 孔半径 − 2.5 mm 孔边距」几何派生；
/// 螺栓副规格统一 `M10×30`（消除旧实现的 `M10×35` 与 BOM `M10×30` 打架）。
#[must_use]
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_ground_lug_mesh(
    r_out: f32,
    effective_length_mm: f64,
    plate_width_mm: f64,
    plate_thickness_mm: f64,
    angle_deg: f64,
    axial_offset_mm: f64,
    count: usize,
) -> CadMesh {
    let eff_len = (effective_length_mm.max(40.0) as f32).clamp(40.0, 260.0);
    let plate_w = (plate_width_mm.max(30.0) as f32).clamp(30.0, 120.0);
    let plate_t = (plate_thickness_mm.max(4.0) as f32).clamp(4.0, 20.0);
    let hole_r = (GROUND_LUG_BOLT_HOLE_DIA_MM * 0.5) as f32;
    // 双孔沿板宽对称：孔心半距 = 板宽一半 − 孔半径 − 2.5 mm 最小孔边距（几何派生，非官标值）
    let hole_half_pitch = (plate_w * 0.5 - hole_r - 2.5).max(hole_r + 2.0);
    let bolt_x = r_out + eff_len - hole_r * 2.0 - 1.0;
    let ang = (angle_deg as f32).to_radians();
    let z_pos = axial_offset_mm as f32;
    let mut local_mesh = CadMesh::default();

    // 穿孔耳板：径向伸出板（长 eff_len × 宽 plate_w × 厚 plate_t，双孔 φ11 对称；
    // 孔心距外端 22 mm 沿用既有耳板实现，孔构造复用全仓统一开孔工具）
    let lug = super::supports_std::make_perforated_ear_base_plate(
        eff_len,
        plate_w,
        plate_t,
        &[hole_half_pitch, -hole_half_pitch],
        eff_len * 0.5 - 22.0,
        hole_r,
        false,
    );
    let bolt = make_standard_hex_bolt_assembly(10, 30.0, -5.0, 5.0);
    let count = count.max(1);
    for i in 0..count {
        let lug_ang = ang + (i as f32) * (TAU / count as f32);
        let lug_rot = Mat4::from_rotation_z(lug_ang);
        local_mesh.append_transformed(
            &lug,
            lug_rot
                * Mat4::from_translation(Vec3::new(
                    r_out + eff_len * 0.5,
                    0.0,
                    z_pos - plate_t * 0.5,
                )),
        );
        local_mesh.append_transformed(
            &bolt,
            lug_rot * Mat4::from_translation(Vec3::new(bolt_x, 0.0, z_pos)),
        );
    }
    local_mesh
}

/// 旧 `NameplateAndGround` 组合节点兜底网格（迁移前置数据防御路径）。
///
/// 迁移（`load_document → migrate_legacy_attachments`）保证正常链路不会走到本函数；
/// 但缓存测试、直接反序列化等旁路仍可能传入旧变体，此处按三端统一真值拼装，
/// 接地位置/数量沿用旧字段语义，严禁再借用耳座字段以外的任何串台数据。
#[must_use]
pub(crate) fn legacy_nameplate_and_ground_mesh(
    r_out: f32,
    axial_offset_mm: f64,
    angle_deg: f64,
    insulation_thickness_mm: f64,
    has_ground_lug: bool,
    lug_count: usize,
    lug_len_total_mm: f32,
    ground_independent_z_mm: f64,
    insulation_gap_mm: f64,
) -> CadMesh {
    let mut local_mesh = CadMesh::default();
    // 铭牌支架：外伸优先旧侧表保温退让，否则保温厚 + 40 焊脚余量
    let standoff = if insulation_gap_mm > 1.0 {
        (insulation_gap_mm.max(0.0) as f32).clamp(40.0, 260.0)
    } else {
        (insulation_thickness_mm.max(0.0) as f32 + 40.0).clamp(40.0, 260.0)
    };
    local_mesh.append_transformed(
        &build_nameplate_bracket_mesh(
            r_out,
            standoff,
            pv_model::NAMEPLATE_BRACKET_PLATE_WIDTH_MM,
            pv_model::NAMEPLATE_BRACKET_PLATE_HEIGHT_MM,
            angle_deg,
            axial_offset_mm,
        ),
        Mat4::IDENTITY,
    );
    if has_ground_lug && lug_count > 0 {
        let z_lug = if ground_independent_z_mm > 1.0 {
            ground_independent_z_mm as f32
        } else {
            axial_offset_mm as f32 - 220.0
        };
        local_mesh.append_transformed(
            &build_ground_lug_mesh(
                r_out,
                f64::from(lug_len_total_mm),
                pv_model::GROUND_LUG_PLATE_WIDTH_MM,
                pv_model::GROUND_LUG_PLATE_THICKNESS_MM,
                angle_deg,
                f64::from(z_lug),
                lug_count,
            ),
            Mat4::IDENTITY,
        );
    }
    local_mesh
}
