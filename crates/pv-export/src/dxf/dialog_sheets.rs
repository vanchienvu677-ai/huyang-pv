//! 高频弹窗纯参数工程图纸入口（架构解耦 Phase 2-3「弹窗图纸预览三件套」之一）
//!
//! 为 6 类高频弹窗提供**无文档依赖**的纯参数构造 `build_*_sheet(&Params) -> DrawingSheet`：
//! 管法兰对接、设备法兰、接管/人孔、椭圆封头下料、鞍座、管板布管。
//! 参数域逐一对齐桌面弹窗现有输入（`attachments_nozzle` / `tube_layout_dialog` /
//! `flange_diagrams` / `supports_and_access` 等），键名采用稳定英文代号（长期升级红线）。
//!
//! # 图层与点选联动（`pv_geom::drafting` 首个真实消费方）
//!
//! - 图层引用统一经 `DrawingSheet::intern_layer` 登记（内建名按值返回
//!   `CadLayer::Builtin`，非标名入驻留 `LayerTable`）；`Entity2D.layer` 字段
//!   保持 `&'static str` 不动（调用方零迁移红线）。
//! - 关键参数联动实体携带 `pick_tag`（`u64` = 高 16 位图纸种类码 | 中 16 位
//!   参数域码 | 低 16 位实例序号），为弹窗点选联动预埋：桌面端从拾取位反解
//!   参数域与实例索引，无需文本匹配。

use crate::dxf::sheet::{DrawingSheet, Entity2D, TextAlign};
use pv_geom::drafting::{BoundingBox2D, BuiltinLayer, CadLayer};
use pv_geom::formulas::{elliptical_head_2to1_surface_area_m2, elliptical_head_blank_diameter_mm};

/// 弹窗图纸种类码（`pick_tag` 高 16 位，稳定值：只增不改）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum SheetPickKind {
    /// 管法兰对接图
    PipeFlange = 1,
    /// 设备法兰图
    VesselFlange = 2,
    /// 接管 / 人孔装配图
    NozzleManhole = 3,
    /// 椭圆封头下料图
    HeadBlank = 4,
    /// 鞍座图
    Saddle = 5,
    /// 管板布管图
    TubesheetLayout = 6,
}

impl SheetPickKind {
    /// 种类码数值（用于 `pick_tag` 组装）
    #[must_use]
    pub const fn code(self) -> u16 {
        self as u16
    }
}

/// 组装点选拾取位：`(种类码 << 32) | (参数域码 << 16) | 实例序号`
#[must_use]
pub const fn make_pick_tag(kind: SheetPickKind, field: u16, idx: u16) -> u64 {
    ((kind.code() as u64) << 32) | ((field as u64) << 16) | (idx as u64)
}

/// 从拾取位反解 `(种类码, 参数域码, 实例序号)`（弹窗点选联动消费入口）
#[must_use]
pub const fn decode_pick_tag(tag: u64) -> (u16, u16, u16) {
    (
        ((tag >> 32) & 0xFFFF) as u16,
        ((tag >> 16) & 0xFFFF) as u16,
        (tag & 0xFFFF) as u16,
    )
}

// ============================ 1. 管法兰对接图 ============================

/// 管法兰对接图参数（参数域对齐管法兰弹窗 / `PipeFlangeDiagramInput`，键名稳定英文）
#[derive(Debug, Clone, PartialEq)]
pub struct PipeFlangeSheetParams<'a> {
    /// 标准号（如 `HG/T 20592-2009`）
    pub standard: &'a str,
    /// 压力等级标签（如 `PN16`）
    pub pressure_label: &'a str,
    /// 法兰型式代号（`WN` / `SO` / `PL` / `BL` / `TH`）
    pub flange_type: &'a str,
    /// 密封面型式（`RF` / `MFM` / `TG` / `RJ`）
    pub facing: &'a str,
    /// 公称通径 DN（mm）
    pub dn_mm: f64,
    /// 法兰外径 D（mm）
    pub flange_od_mm: f64,
    /// 螺栓孔中心圆 K（mm）
    pub bolt_circle_k_mm: f64,
    /// 螺栓孔径 L（mm）
    pub bolt_hole_l_mm: f64,
    /// 螺栓数量 n
    pub bolt_count: u32,
    /// 螺栓规格（如 `M20×110`）
    pub bolt_spec: &'a str,
    /// 法兰厚度 C（mm）
    pub thickness_c_mm: f64,
    /// 法兰总高度 H（mm，带颈法兰）
    pub total_height_h_mm: f64,
    /// 密封面突台直径 d（mm，RF 面）
    pub rf_dia_d_mm: f64,
    /// 密封面高度 f1（mm）
    pub f1_mm: f64,
    /// 垫片厚度（mm，对接组件垫片）
    pub gasket_thk_mm: f64,
}

/// 管法兰参数域码（`pick_tag` 中 16 位，稳定值：只增不改）
pub mod pipe_flange_pick {
    /// 法兰外径 D 标注
    pub const OD_DIM: u16 = 1;
    /// 螺栓孔中心圆 K 标注
    pub const BOLT_CIRCLE_DIM: u16 = 2;
    /// 法兰厚度 C 标注
    pub const THICKNESS_DIM: u16 = 3;
    /// 公称通径 DN 标注
    pub const DN_DIM: u16 = 4;
    /// 螺栓规格标注
    pub const BOLT_SPEC_LABEL: u16 = 5;
    /// 密封面参数标注
    pub const FACING_LABEL: u16 = 6;
}

/// 构建管法兰对接图纸（两片法兰对接剖面 + 垫片 + 双头螺柱 + 关键尺寸标注）
///
/// 剖面采用「画上半 → 两次镜像」得到完整四象限对称剖面；尺寸与文字单次绘制不参与镜像。
#[must_use]
pub fn build_pipe_flange_sheet(params: &PipeFlangeSheetParams<'_>) -> DrawingSheet {
    let mut sheet = DrawingSheet::new(0.0, 0.0, 1.0);
    let kind = SheetPickKind::PipeFlange;

    let d = params.flange_od_mm.max(60.0);
    let k = params.bolt_circle_k_mm.clamp(40.0, d - 16.0);
    let bore = params.dn_mm.clamp(15.0, k - 20.0);
    let rf_d = params.rf_dia_d_mm.clamp(bore + 10.0, k - 6.0);
    let c = params.thickness_c_mm.clamp(10.0, 200.0);
    let f1 = params.f1_mm.clamp(0.0, 8.0);
    let gap = params.gasket_thk_mm.clamp(0.5, 10.0);
    let neck_h = (params.total_height_h_mm - c - f1).clamp(0.0, 260.0);
    let is_blind = params.flange_type.trim().eq_ignore_ascii_case("BL");
    let half_bore = bore * 0.5;
    let half_rf = rf_d * 0.5;
    let half_k = k * 0.5;
    let half_d = d * 0.5;
    let hole_r = params.bolt_hole_l_mm * 0.5;
    let th = (d * 0.022).clamp(3.0, 9.0);

    // 上半剖面：左右两片法兰各画半边（x 轴为接管轴线，接合面位于 x = ±gap/2）
    for side in [-1.0_f64, 1.0] {
        let side_idx: u16 = if side < 0.0 { 0 } else { 1 };
        let x_face = side * gap * 0.5;
        let x_out = x_face + side * (c + f1);
        let ring_inner = half_rf.min(half_k - hole_r - 4.0).max(half_bore + 2.0);
        // 法兰环剖面
        push_tagged_polyline(
            &mut sheet,
            "PV_OUTLINE",
            vec![
                (x_face, ring_inner),
                (x_out, ring_inner),
                (x_out, half_d),
                (x_face, half_d),
            ],
            true,
            make_pick_tag(kind, pipe_flange_pick::OD_DIM, side_idx),
        );
        // 密封突台（f1 台阶）
        if f1 > 0.05 {
            push_tagged_rect(
                &mut sheet,
                "PV_OUTLINE",
                x_face.min(x_out),
                half_bore,
                f1,
                ring_inner - half_bore,
                make_pick_tag(kind, pipe_flange_pick::FACING_LABEL, side_idx),
            );
        }
        // 内孔 / 带颈接管段
        if is_blind {
            sheet.add_line("PV_OUTLINE", x_face, half_bore, x_out, half_bore);
        } else {
            let x_neck = x_out + side * neck_h;
            sheet.add_line("PV_HIDDEN", x_face, half_bore, x_neck, half_bore);
            sheet.add_line("PV_OUTLINE", x_out, ring_inner, x_neck, ring_inner);
        }
    }
    // 两次镜像补全下半剖面（沿 x 轴翻转 y）
    mirror_across_x_axis(&mut sheet);

    // 垫片（接合面之间，全高）
    sheet.add_rect("PV_HATCH", -gap * 0.5, -half_rf, gap, rf_d);

    // 双头螺柱中心线（上下各一颗，位于 K 圆）
    for hole_idx in 0_u16..2 {
        let y = if hole_idx == 0 { half_k } else { -half_k };
        sheet.add_line("PV_CENTER", -half_d - c * 0.6, y, half_d + c * 0.6, y);
        push_tagged_text(
            &mut sheet,
            "PV_DIM",
            half_d + c * 0.6 + th * 1.2,
            y + th * 0.3,
            th * 0.9,
            0.0,
            TextAlign::Left,
            format!(
                "{}-Φ{:.1} {}",
                params.bolt_count, params.bolt_hole_l_mm, params.bolt_spec
            ),
            make_pick_tag(kind, pipe_flange_pick::BOLT_SPEC_LABEL, hole_idx),
        );
    }

    // 主中心线与关键尺寸
    sheet.add_line("PV_CENTER", -half_d - c, 0.0, half_d + c, 0.0);
    push_tagged_horizontal_dim(
        &mut sheet,
        -half_d,
        half_d,
        half_d,
        half_d + 16.0,
        th,
        format!("D=Φ{d:.0}"),
        make_pick_tag(kind, pipe_flange_pick::OD_DIM, 2),
    );
    push_tagged_horizontal_dim(
        &mut sheet,
        -half_k,
        half_k,
        half_d,
        half_d + 16.0 + th * 3.4,
        th,
        format!("K=Φ{k:.0}"),
        make_pick_tag(kind, pipe_flange_pick::BOLT_CIRCLE_DIM, 0),
    );
    push_tagged_vertical_dim(
        &mut sheet,
        0.0,
        c + f1,
        half_d,
        half_d + 16.0 + th * 6.4,
        th,
        format!("C+f1={:.0}+{:.1}", c, f1),
        make_pick_tag(kind, pipe_flange_pick::THICKNESS_DIM, 0),
    );
    push_tagged_horizontal_dim(
        &mut sheet,
        -half_bore,
        half_bore,
        -half_rf,
        -half_rf - 18.0,
        th,
        format!("DN{bore:.0}"),
        make_pick_tag(kind, pipe_flange_pick::DN_DIM, 0),
    );

    // 标题与参数块
    sheet.add_text(
        "PV_TEXT",
        0.0,
        half_d + 16.0 + th * 10.0,
        th * 1.5,
        0.0,
        TextAlign::Center,
        format!(
            "{} {} {} {} 管法兰对接图",
            params.standard, params.pressure_label, params.flange_type, params.facing
        ),
    );
    sheet.add_text(
        "PV_TEXT",
        0.0,
        -half_rf - 18.0 - th * 4.0,
        th,
        0.0,
        TextAlign::Center,
        format!(
            "DN{:.0}/{} | n-ΦL={}-Φ{:.1} | C={:.1} | H={:.1} | f1={:.1} | 垫片δ={:.1}",
            params.dn_mm,
            params.pressure_label,
            params.bolt_count,
            params.bolt_hole_l_mm,
            params.thickness_c_mm,
            params.total_height_h_mm,
            params.f1_mm,
            params.gasket_thk_mm,
        ),
    );
    finalize_paper_from_extents(&mut sheet, 30.0);
    sheet
}

// ============================ 2. 设备法兰图 ============================

/// 设备法兰图参数（参数域对齐设备法兰弹窗 / `draw_vessel_flange_detail_diagram`）
#[derive(Debug, Clone, PartialEq)]
pub struct VesselFlangeSheetParams<'a> {
    /// 法兰型式（`A` 甲型平焊 / `B` 乙型平焊 / `C` 长颈对焊，沿用弹窗代号）
    pub kind_code: &'a str,
    /// 密封面型式（`RF` / `MFM` / `TG`）
    pub facing: &'a str,
    /// 法兰内径 Di（mm）
    pub di_mm: f64,
    /// 法兰外径 Do（mm）
    pub do_mm: f64,
    /// 螺栓孔中心圆 K（mm）
    pub bolt_circle_k_mm: f64,
    /// 法兰厚度 δ 或 C（mm）
    pub thickness_c_mm: f64,
    /// 法兰总高 H（mm）
    pub total_height_h_mm: f64,
    /// 螺栓数量 n
    pub bolt_count: u32,
    /// 螺栓规格（如 `M24`）
    pub bolt_spec: &'a str,
    /// 双头螺柱长度 L（mm）
    pub stud_len_mm: f64,
    /// 标准号（如 `NB/T 47021-2012`）
    pub standard: &'a str,
}

/// 设备法兰参数域码
pub mod vessel_flange_pick {
    /// 外径 Do 标注
    pub const OD_DIM: u16 = 1;
    /// 内径 Di 标注
    pub const ID_DIM: u16 = 2;
    /// 螺栓孔中心圆 K 标注
    pub const BOLT_CIRCLE_DIM: u16 = 3;
    /// 厚度 C 标注
    pub const THICKNESS_DIM: u16 = 4;
    /// 螺柱规格标注
    pub const STUD_LABEL: u16 = 5;
}

/// 构建设备法兰图纸（半剖剖面：法兰环 + 筒节/锥颈 + 螺柱 + 关键尺寸）
#[must_use]
pub fn build_vessel_flange_sheet(params: &VesselFlangeSheetParams<'_>) -> DrawingSheet {
    let mut sheet = DrawingSheet::new(0.0, 0.0, 1.0);
    let kind = SheetPickKind::VesselFlange;

    let di = params.di_mm.max(100.0);
    let d_o = params.do_mm.max(di + 60.0);
    let k = params.bolt_circle_k_mm.clamp(di + 40.0, d_o - 24.0);
    let c = params.thickness_c_mm.clamp(20.0, 220.0);
    let h = params.total_height_h_mm.max(c);
    let neck_h = (h - c).clamp(30.0, 400.0);
    let half_di = di * 0.5;
    let half_do = d_o * 0.5;
    let half_k = k * 0.5;
    let hole_r = (half_do - half_k).max(6.0) * 0.55;
    let th = (d_o * 0.018).clamp(3.0, 9.0);
    let is_long_neck = params.kind_code.trim().eq_ignore_ascii_case("C");

    // 上半剖面（y = 0 为密封面，法兰环带 y ∈ [0, -c]）
    push_tagged_polyline(
        &mut sheet,
        "PV_OUTLINE",
        vec![
            (half_di, 0.0),
            (half_di, -c),
            (half_do, -c),
            (half_do, 0.0),
            (half_k + hole_r, 0.0),
            (half_k + hole_r, -c * 0.24),
        ],
        false,
        make_pick_tag(kind, vessel_flange_pick::OD_DIM, 0),
    );
    // 筒节 / 锥颈剖面（上半）
    if is_long_neck {
        let neck_top = half_di + (half_k - half_di) * 0.42;
        sheet.add_line("PV_OUTLINE", half_di, 0.0, half_di, neck_h);
        sheet.add_line(
            "PV_OUTLINE",
            half_di,
            0.0,
            half_di + (neck_top - half_di) * 0.5,
            neck_h,
        );
        sheet.add_line("PV_OUTLINE", neck_top, -c * 0.05, neck_top, neck_h);
    } else {
        let shell_thk = (di * 0.006).clamp(4.0, 40.0);
        sheet.add_rect("PV_OUTLINE", half_di, 0.0, shell_thk, neck_h);
    }
    // 两次镜像补全下半剖面
    mirror_across_x_axis(&mut sheet);

    // 螺柱（上下 K 圆位置，双头螺柱贯通）
    for idx in 0_u16..2 {
        let y = if idx == 0 { half_k } else { -half_k };
        sheet.add_line("PV_CENTER", -half_do - 8.0, y, half_do + 8.0, y);
        push_tagged_text(
            &mut sheet,
            "PV_DIM",
            half_do + 10.0,
            y + th * 0.3,
            th * 0.9,
            0.0,
            TextAlign::Left,
            format!(
                "{}-{} ×{:.0}",
                params.bolt_count, params.bolt_spec, params.stud_len_mm
            ),
            make_pick_tag(kind, vessel_flange_pick::STUD_LABEL, idx),
        );
    }

    // 主中心线与尺寸
    sheet.add_line("PV_CENTER", -half_do - c * 0.5, 0.0, half_do + c * 0.5, 0.0);
    push_tagged_vertical_dim(
        &mut sheet,
        0.0,
        c,
        half_do,
        half_do + 18.0,
        th,
        format!("δ={c:.0}"),
        make_pick_tag(kind, vessel_flange_pick::THICKNESS_DIM, 0),
    );
    push_tagged_horizontal_dim(
        &mut sheet,
        -half_di,
        half_di,
        neck_h,
        neck_h + 18.0,
        th,
        format!("Di=Φ{di:.0}"),
        make_pick_tag(kind, vessel_flange_pick::ID_DIM, 0),
    );
    push_tagged_horizontal_dim(
        &mut sheet,
        -half_do,
        half_do,
        -c,
        -c - 18.0,
        th,
        format!("Do=Φ{d_o:.0}"),
        make_pick_tag(kind, vessel_flange_pick::OD_DIM, 1),
    );
    push_tagged_horizontal_dim(
        &mut sheet,
        -half_k,
        half_k,
        -c,
        -c - 18.0 - th * 3.4,
        th,
        format!("K=Φ{k:.0}"),
        make_pick_tag(kind, vessel_flange_pick::BOLT_CIRCLE_DIM, 0),
    );

    sheet.add_text(
        "PV_TEXT",
        0.0,
        neck_h + 18.0 + th * 4.2,
        th * 1.5,
        0.0,
        TextAlign::Center,
        format!(
            "{} {} 型设备法兰（{}）H={:.0}",
            params.standard, params.kind_code, params.facing, params.total_height_h_mm
        ),
    );
    finalize_paper_from_extents(&mut sheet, 30.0);
    sheet
}

// ============================ 3. 接管 / 人孔装配图 ============================

/// 接管 / 人孔装配图参数（参数域对齐接管配置弹窗 `attachments_nozzle`）
#[derive(Debug, Clone, PartialEq)]
pub struct NozzleManholeSheetParams<'a> {
    /// 管口位号 / 名称（如 `N1` / `人孔 M1`）
    pub tag: &'a str,
    /// 公称通径 DN（mm）
    pub dn_mm: f64,
    /// 公称压力 PN（MPa）
    pub pn_mpa: f64,
    /// 外伸长度（mm，壳体外表面至法兰密封面）
    pub projection_mm: f64,
    /// 内伸长度（mm，向壳体内伸）
    pub internal_projection_mm: f64,
    /// 方位角（°，俯视自 0° 基准顺时针）
    pub angle_deg: f64,
    /// 斜插角（°，0 = 正插）
    pub tilt_angle_deg: f64,
    /// 是否带补强圈
    pub has_repad: bool,
    /// 是否带盲法兰盖
    pub has_blind: bool,
    /// 法兰型式（`WN` / `SO` / `PL` / `BL`）
    pub flange_type: &'a str,
    /// 密封面型式（`RF` / `MFM` / `TG` / `RJ`）
    pub facing: &'a str,
    /// 法兰标准号
    pub flange_standard: &'a str,
    /// 法兰外径（mm）
    pub flange_od_mm: f64,
    /// 法兰厚度 C（mm）
    pub flange_thickness_c_mm: f64,
    /// 法兰总高 H（mm）
    pub flange_total_h_mm: f64,
    /// 接管外径（mm）
    pub pipe_od_mm: f64,
    /// 接管壁厚（mm）
    pub pipe_wall_mm: f64,
    /// 是否人孔
    pub is_manhole: bool,
    /// 宿主构件标签（如 `筒体` / `椭圆封头`）
    pub host_label: &'a str,
}

/// 接管 / 人孔参数域码
pub mod nozzle_manhole_pick {
    /// 公称通径标注
    pub const DN_DIM: u16 = 1;
    /// 外伸长度标注
    pub const PROJECTION_DIM: u16 = 2;
    /// 法兰外径标注
    pub const FLANGE_OD_DIM: u16 = 3;
    /// 方位角标注
    pub const ANGLE_DIM: u16 = 4;
    /// 补强圈轮廓
    pub const REPAD_OUTLINE: u16 = 5;
    /// 螺栓法兰参数标注
    pub const FLANGE_LABEL: u16 = 6;
}

/// 构建接管 / 人孔装配图纸（壳体局部剖面 + 接管 + 法兰 + 补强圈 + 方位角小图）
#[must_use]
pub fn build_nozzle_manhole_sheet(params: &NozzleManholeSheetParams<'_>) -> DrawingSheet {
    let mut sheet = DrawingSheet::new(0.0, 0.0, 1.0);
    let kind = SheetPickKind::NozzleManhole;

    let dn = params.dn_mm.max(15.0);
    let pipe_od = params.pipe_od_mm.max(dn * 0.6);
    let pipe_thk = params.pipe_wall_mm.clamp(1.5, pipe_od * 0.25);
    let flg_od = params.flange_od_mm.max(pipe_od + 40.0);
    let flg_c = params.flange_thickness_c_mm.clamp(8.0, 160.0);
    let flg_h = params.flange_total_h_mm.max(flg_c);
    let proj = params.projection_mm.clamp(50.0, 1200.0);
    let inner_proj = params.internal_projection_mm.clamp(0.0, 400.0);
    let shell_t = (dn * 0.05).clamp(6.0, 60.0);
    let host_r = (dn * 3.2).clamp(400.0, 4200.0); // 宿主壳体局部半径（示意）
    let th = (flg_od * 0.02).clamp(3.0, 9.0);

    // 坐标系：接管轴线 = x 轴，壳体外表面 x = 0，法兰密封面 x = proj
    let pipe_r_out = pipe_od * 0.5;
    let pipe_r_in = (pipe_r_out - pipe_thk).max(pipe_r_out * 0.4);
    let half_flange_od = flg_od * 0.5;

    // 宿主壳体剖面（上下两条线示意 + 壳壁厚）
    let host_half_span = half_flange_od + host_r * 0.4;
    for y_sign in [-1.0_f64, 1.0] {
        let yc = y_sign * host_r;
        sheet.add_line("PV_OUTLINE", -host_half_span, yc, host_half_span, yc);
        sheet.add_line(
            "PV_OUTLINE",
            -host_half_span,
            yc - y_sign * shell_t,
            host_half_span,
            yc - y_sign * shell_t,
        );
    }

    // 接管（外伸段 + 内伸段）
    sheet.add_rect(
        "PV_OUTLINE",
        -inner_proj,
        -pipe_r_out,
        proj + inner_proj,
        pipe_r_out * 2.0,
    );
    sheet.add_line("PV_HIDDEN", -inner_proj, -pipe_r_in, proj, -pipe_r_in);
    sheet.add_line("PV_HIDDEN", -inner_proj, pipe_r_in, proj, pipe_r_in);

    // 补强圈（外伸段根部贴合壳体）
    if params.has_repad {
        let repad_r = (dn * 1.6).clamp(pipe_r_out + 30.0, pipe_r_out + 180.0);
        for idx in 0_u16..2 {
            let y0 = if idx == 0 { pipe_r_out } else { -repad_r };
            push_tagged_rect(
                &mut sheet,
                "PV_OUTLINE",
                -shell_t * 1.6,
                y0,
                shell_t * 3.2,
                repad_r - pipe_r_out,
                make_pick_tag(kind, nozzle_manhole_pick::REPAD_OUTLINE, idx),
            );
        }
        sheet.add_circle(
            "PV_WELD",
            -shell_t * 0.8,
            pipe_r_out + (repad_r - pipe_r_out) * 0.5,
            th * 0.5,
        );
        sheet.add_circle(
            "PV_WELD",
            -shell_t * 0.8,
            -(pipe_r_out + (repad_r - pipe_r_out) * 0.5),
            th * 0.5,
        );
    }

    // 法兰（接管端部环剖面 + 颈）
    let flange_x0 = proj - flg_h;
    push_tagged_polyline(
        &mut sheet,
        "PV_OUTLINE",
        vec![
            (flange_x0, pipe_r_out + 4.0),
            (flange_x0, half_flange_od),
            (proj, half_flange_od),
            (proj, pipe_r_out + 2.0),
        ],
        false,
        make_pick_tag(kind, nozzle_manhole_pick::FLANGE_OD_DIM, 0),
    );
    push_tagged_polyline(
        &mut sheet,
        "PV_OUTLINE",
        vec![
            (flange_x0, -pipe_r_out - 4.0),
            (flange_x0, -half_flange_od),
            (proj, -half_flange_od),
            (proj, -pipe_r_out - 2.0),
        ],
        false,
        make_pick_tag(kind, nozzle_manhole_pick::FLANGE_OD_DIM, 1),
    );
    // 盲法兰盖
    if params.has_blind {
        sheet.add_rect("PV_OUTLINE", proj, -half_flange_od, flg_c, flg_od);
    }
    // 接管主中心线
    sheet.add_line(
        "PV_CENTER",
        -inner_proj - 40.0,
        0.0,
        proj + flg_c + 40.0,
        0.0,
    );

    // 关键尺寸
    push_tagged_vertical_dim(
        &mut sheet,
        pipe_r_in,
        pipe_r_out,
        -inner_proj,
        -inner_proj - 22.0,
        th,
        format!("DN{dn:.0}×{pipe_thk:.1}"),
        make_pick_tag(kind, nozzle_manhole_pick::DN_DIM, 0),
    );
    push_tagged_horizontal_dim(
        &mut sheet,
        0.0,
        proj,
        half_flange_od,
        half_flange_od + 20.0,
        th,
        format!("外伸 {proj:.0}"),
        make_pick_tag(kind, nozzle_manhole_pick::PROJECTION_DIM, 0),
    );
    push_tagged_vertical_dim(
        &mut sheet,
        pipe_r_out + 2.0,
        half_flange_od,
        flange_x0,
        flange_x0 - 22.0,
        th,
        format!("Φ{flg_od:.0}"),
        make_pick_tag(kind, nozzle_manhole_pick::FLANGE_OD_DIM, 2),
    );

    // 右上：方位角小图（圆 + 0° 基准 + 接管方位线）
    let az_cx = host_half_span + flg_od * 0.9 + 90.0;
    let az_cy = half_flange_od + host_r * 0.25;
    let az_r = (dn * 1.8).clamp(60.0, 220.0);
    sheet.add_circle("PV_CENTER", az_cx, az_cy, az_r);
    sheet.add_line(
        "PV_CENTER",
        az_cx + az_r * 1.15,
        az_cy,
        az_cx - az_r * 1.15,
        az_cy,
    );
    sheet.add_line(
        "PV_CENTER",
        az_cx,
        az_cy + az_r * 1.15,
        az_cx,
        az_cy - az_r * 1.15,
    );
    let ang = params.angle_deg.to_radians();
    push_tagged_line(
        &mut sheet,
        "PV_NOZZLE_TAG",
        az_cx,
        az_cy,
        az_cx + az_r * 0.92 * ang.cos(),
        az_cy + az_r * 0.92 * ang.sin(),
        make_pick_tag(kind, nozzle_manhole_pick::ANGLE_DIM, 0),
    );
    push_tagged_text(
        &mut sheet,
        "PV_NOZZLE_TAG",
        az_cx + az_r * 1.08 * ang.cos(),
        az_cy + az_r * 1.08 * ang.sin(),
        th,
        0.0,
        TextAlign::Center,
        format!("{:.0}°", params.angle_deg),
        make_pick_tag(kind, nozzle_manhole_pick::ANGLE_DIM, 1),
    );
    sheet.add_text(
        "PV_TEXT",
        az_cx,
        az_cy + az_r * 1.45,
        th * 0.95,
        0.0,
        TextAlign::Center,
        "方位角（俯视）",
    );

    // 标题与参数块
    let kind_label = if params.is_manhole {
        "人孔装配图"
    } else {
        "接管装配图"
    };
    sheet.add_text(
        "PV_TEXT",
        (proj - inner_proj) * 0.5,
        -half_flange_od - 36.0,
        th * 1.5,
        0.0,
        TextAlign::Center,
        format!(
            "{} {} {} {} {}",
            params.tag, kind_label, params.host_label, params.flange_type, params.facing
        ),
    );
    push_tagged_text(
        &mut sheet,
        "PV_TEXT",
        (proj - inner_proj) * 0.5,
        -half_flange_od - 36.0 - th * 3.4,
        th,
        0.0,
        TextAlign::Center,
        format!(
            "DN{:.0}/PN{:.2} | {} {} | 法兰 {:.0}×{:.1} | 内伸 {:.0} | 斜插 {:.0}° | {}",
            params.dn_mm,
            params.pn_mpa,
            params.flange_standard,
            params.flange_type,
            params.flange_od_mm,
            params.flange_thickness_c_mm,
            params.internal_projection_mm,
            params.tilt_angle_deg,
            if params.has_blind { "带盲板" } else { "—" },
        ),
        make_pick_tag(kind, nozzle_manhole_pick::FLANGE_LABEL, 0),
    );
    finalize_paper_from_extents(&mut sheet, 30.0);
    sheet
}

// ============================ 4. 椭圆封头下料图 ============================

/// 椭圆封头下料图参数（参数域对齐封头弹窗 + `fabrication` 下料数据）
#[derive(Debug, Clone, PartialEq)]
pub struct EllipticalHeadBlankSheetParams<'a> {
    /// 内径 Di（mm）
    pub di_mm: f64,
    /// 直边高度 h2（mm）
    pub straight_flange_mm: f64,
    /// 名义厚度 δn（mm）
    pub nominal_thk_mm: f64,
    /// 最小成形厚度 δmin（mm，成形减薄后）
    pub min_formed_thk_mm: f64,
    /// 材料牌号
    pub material: &'a str,
    /// 标准号（默认 `GB/T 25198` EHA）
    pub standard: &'a str,
}

/// 椭圆封头参数域码
pub mod head_blank_pick {
    /// 内径 Di 标注
    pub const ID_DIM: u16 = 1;
    /// 直边高度 h2 标注
    pub const FLANGE_DIM: u16 = 2;
    /// 下料圆直径标注
    pub const BLANK_DIA_DIM: u16 = 3;
    /// 最小成形厚度标注
    pub const MIN_THK_LABEL: u16 = 4;
}

/// 构建椭圆封头下料图纸（左：半剖剖面 + 厚度；右：毛坯下料圆 + 展开参数）
#[must_use]
pub fn build_elliptical_head_blank_sheet(
    params: &EllipticalHeadBlankSheetParams<'_>,
) -> DrawingSheet {
    let mut sheet = DrawingSheet::new(0.0, 0.0, 1.0);
    let kind = SheetPickKind::HeadBlank;

    let di = params.di_mm.clamp(159.0, 6000.0);
    let h2 = params.straight_flange_mm.clamp(0.0, 200.0);
    let thk = params.nominal_thk_mm.clamp(2.0, 120.0);
    let thk_min = params.min_formed_thk_mm.clamp(0.5, thk);
    let blank_d = elliptical_head_blank_diameter_mm(di, h2, thk);
    let area_m2 = elliptical_head_2to1_surface_area_m2(di, h2);
    let th = (di * 0.014).clamp(3.0, 12.0);

    // 左：半剖剖面（回转轴 = y 轴；赤道 y=0，顶点 y=Di/4，直边向下 h2）
    let ell_b = di * 0.5; // 长半轴（径向）
    let ell_a = di * 0.25; // 2:1 短半轴（深度）
    let n_seg = 24_u16;
    let mut outer: Vec<(f64, f64)> = Vec::new();
    let mut inner: Vec<(f64, f64)> = Vec::new();
    for i in 0..=n_seg {
        let theta = (f64::from(i) / f64::from(n_seg)) * std::f64::consts::FRAC_PI_2;
        let x = ell_b * theta.sin();
        let y = ell_a * theta.cos();
        outer.push((x, y));
        inner.push(((ell_b - thk) * theta.sin(), (y - thk).max(0.0)));
    }
    // 直边段（赤道向下 h2）
    outer.push((ell_b, -h2));
    inner.push((ell_b - thk, -h2));
    push_tagged_polyline(
        &mut sheet,
        "PV_OUTLINE",
        outer,
        false,
        make_pick_tag(kind, head_blank_pick::ID_DIM, 0),
    );
    sheet.add_polyline("PV_HIDDEN", inner, false);
    // 沿回转轴镜像补全左半
    mirror_across_y_axis(&mut sheet);
    sheet.add_line("PV_CENTER", 0.0, -h2 - 40.0, 0.0, ell_a + 40.0);

    push_tagged_vertical_dim(
        &mut sheet,
        -h2,
        0.0,
        ell_b,
        ell_b + 26.0,
        th,
        format!("h2={h2:.0}"),
        make_pick_tag(kind, head_blank_pick::FLANGE_DIM, 0),
    );
    push_tagged_vertical_dim(
        &mut sheet,
        0.0,
        ell_a,
        ell_b,
        ell_b + 26.0 + th * 3.4,
        th,
        format!("Di/4={ell_a:.0}"),
        make_pick_tag(kind, head_blank_pick::ID_DIM, 1),
    );
    push_tagged_text(
        &mut sheet,
        "PV_TEXT",
        ell_b * 0.5,
        -h2 - th * 3.0,
        th,
        0.0,
        TextAlign::Center,
        format!("δn={thk:.1} / δmin={thk_min:.1}"),
        make_pick_tag(kind, head_blank_pick::MIN_THK_LABEL, 0),
    );

    // 右：毛坯下料圆
    let bx = ell_b + blank_d * 0.75 + 130.0;
    let by = 0.0;
    let r_blank = blank_d * 0.5;
    push_tagged_circle(
        &mut sheet,
        "PV_OUTLINE",
        bx,
        by,
        r_blank,
        make_pick_tag(kind, head_blank_pick::BLANK_DIA_DIM, 0),
    );
    sheet.add_line(
        "PV_CENTER",
        bx - r_blank - 30.0,
        by,
        bx + r_blank + 30.0,
        by,
    );
    sheet.add_line(
        "PV_CENTER",
        bx,
        by - r_blank - 30.0,
        bx,
        by + r_blank + 30.0,
    );
    push_tagged_horizontal_dim(
        &mut sheet,
        bx - r_blank,
        bx + r_blank,
        by - r_blank,
        by - r_blank - 26.0,
        th,
        format!("毛坯 Φ{blank_d:.0}"),
        make_pick_tag(kind, head_blank_pick::BLANK_DIA_DIM, 1),
    );

    sheet.add_text(
        "PV_TEXT",
        0.0,
        ell_a + th * 5.0,
        th * 1.4,
        0.0,
        TextAlign::Center,
        format!(
            "{} EHA 椭圆封头下料图（{}）",
            params.standard, params.material
        ),
    );
    sheet.add_text(
        "PV_TEXT",
        bx,
        by + r_blank + th * 4.5,
        th * 0.95,
        0.0,
        TextAlign::Center,
        format!(
            "Di={:.0} | h2={:.0} | δn={:.1} | 毛坯 Φ{:.0} | 曲面面积 {:.2} m²",
            params.di_mm, params.straight_flange_mm, params.nominal_thk_mm, blank_d, area_m2,
        ),
    );
    finalize_paper_from_extents(&mut sheet, 30.0);
    sheet
}

// ============================ 5. 鞍座图 ============================

/// 鞍座图参数（参数域对齐鞍座弹窗 + `SaddleStandardRecord` 关键字段）
#[derive(Debug, Clone, PartialEq)]
pub struct SaddleSheetParams<'a> {
    /// 宿主筒体外径 Do（mm）
    pub vessel_od_mm: f64,
    /// 鞍座型式（`A` / `BI` / `BII`）
    pub saddle_type: &'a str,
    /// 包角（°，120 / 150）
    pub wrap_angle_deg: f64,
    /// 支座高度 h（筒体底面至底板底面，mm）
    pub saddle_height_mm: f64,
    /// 底板轴向宽度 b1（mm）
    pub base_plate_len_b1_mm: f64,
    /// 底板横向总长 b2（mm）
    pub base_plate_width_b2_mm: f64,
    /// 腹板厚度 δ2（mm）
    pub web_thickness_mm: f64,
    /// 底板厚度 δ1（mm）
    pub base_plate_thickness_mm: f64,
    /// 筋板数量
    pub rib_count: u32,
    /// 地脚螺栓规格（如 `M24`）
    pub bolt_spec: &'a str,
    /// 螺栓孔数
    pub bolt_hole_count: u32,
    /// 螺栓孔径 d（mm）
    pub bolt_hole_dia_mm: f64,
    /// 是否带垫板（耐磨板）
    pub has_wear_plate: bool,
    /// 标准号（默认 `NB/T 47065.1-2018`）
    pub standard: &'a str,
}

/// 鞍座参数域码
pub mod saddle_pick {
    /// 支座高度标注
    pub const HEIGHT_DIM: u16 = 1;
    /// 底板宽度标注
    pub const BASE_DIM: u16 = 2;
    /// 包角标注
    pub const WRAP_ANGLE_DIM: u16 = 3;
    /// 地脚螺栓孔（俯视，idx = 孔序号）
    pub const ANCHOR_HOLE: u16 = 4;
    /// 螺栓规格标注
    pub const BOLT_LABEL: u16 = 5;
}

/// 构建鞍座图纸（主视：腹板 + 底板 + 鞍座弧板包角；俯视：底板 + 地脚螺栓孔）
#[must_use]
pub fn build_saddle_sheet(params: &SaddleSheetParams<'_>) -> DrawingSheet {
    let mut sheet = DrawingSheet::new(0.0, 0.0, 1.0);
    let kind = SheetPickKind::Saddle;

    let d_o = params.vessel_od_mm.clamp(300.0, 6000.0);
    let wrap = params.wrap_angle_deg.clamp(100.0, 180.0);
    let h_saddle = params.saddle_height_mm.clamp(100.0, 800.0);
    let b1 = params.base_plate_len_b1_mm.clamp(120.0, d_o);
    let b2 = params.base_plate_width_b2_mm.clamp(b1, d_o * 1.5);
    let web_t = params.web_thickness_mm.clamp(4.0, 40.0);
    let base_t = params.base_plate_thickness_mm.clamp(6.0, 40.0);
    let th = (d_o * 0.014).clamp(3.0, 10.0);

    // 主视图（y 向上，筒体中心为原点）：筒体圆 + 鞍座腹板 + 底板
    let cx = 0.0;
    let cy = 0.0;
    let r_o = d_o * 0.5;
    let half_wrap = wrap * 0.5;
    let wrap_rad = half_wrap.to_radians();
    let web_half_span = r_o * wrap_rad.sin();
    let web_top = -r_o * wrap_rad.cos(); // 腹板顶 = 包角边缘处筒体外表面 y
    let saddle_bottom = -r_o - h_saddle;
    let web_h = (web_top - saddle_bottom - base_t).max(10.0);

    sheet.add_circle("PV_CENTER", cx, cy, r_o);
    sheet.add_line("PV_CENTER", cx - r_o - 40.0, cy, cx + r_o + 40.0, cy);
    push_tagged_text(
        &mut sheet,
        "PV_DIM",
        cx + r_o * 0.58,
        cy - r_o * 0.85,
        th,
        45.0,
        TextAlign::Left,
        format!("包角 {wrap:.0}°"),
        make_pick_tag(kind, saddle_pick::WRAP_ANGLE_DIM, 0),
    );

    // 两侧腹板（轴向厚度 web_t）
    for idx in 0_u16..2 {
        let wx = if idx == 0 {
            -web_half_span - web_t * 0.5
        } else {
            web_half_span - web_t * 0.5
        };
        sheet.add_rect("PV_OUTLINE", wx, saddle_bottom + base_t, web_t, web_h);
    }
    // 中间筋板（数量按参数，示意画剖面）
    let rib_n = params.rib_count.max(2);
    for rib in 1_u32..rib_n {
        let t = f64::from(rib) / f64::from(rib_n);
        let rx = -web_half_span + t * web_half_span * 2.0 - web_t * 0.35;
        if rx.abs() < web_half_span * 0.9 {
            sheet.add_rect(
                "PV_HIDDEN",
                rx,
                saddle_bottom + base_t,
                web_t * 0.7,
                web_h * 0.86,
            );
        }
    }

    // 垫板（弧板，包角 + 12°）
    if params.has_wear_plate {
        let wp_half = (half_wrap + 6.0).min(90.0);
        sheet.add_arc(
            "PV_OUTLINE",
            cx,
            cy,
            r_o + base_t,
            270.0 - wp_half,
            270.0 + wp_half,
        );
        sheet.add_arc("PV_OUTLINE", cx, cy, r_o, 270.0 - wp_half, 270.0 + wp_half);
    }

    // 底板（主视图）
    push_tagged_rect(
        &mut sheet,
        "PV_OUTLINE",
        cx - b1 * 0.5,
        saddle_bottom,
        b1,
        base_t,
        make_pick_tag(kind, saddle_pick::BASE_DIM, 0),
    );

    // 主视图尺寸
    push_tagged_vertical_dim(
        &mut sheet,
        saddle_bottom,
        -r_o,
        cx - b1 * 0.5,
        cx - b1 * 0.5 - 26.0,
        th,
        format!("h={h_saddle:.0}"),
        make_pick_tag(kind, saddle_pick::HEIGHT_DIM, 0),
    );
    push_tagged_horizontal_dim(
        &mut sheet,
        cx - b1 * 0.5,
        cx + b1 * 0.5,
        saddle_bottom,
        saddle_bottom - 26.0,
        th,
        format!("b1={b1:.0}"),
        make_pick_tag(kind, saddle_pick::BASE_DIM, 1),
    );

    // 俯视图：底板 + 地脚螺栓孔
    let fy = saddle_bottom - 130.0 - b2 * 0.5;
    push_tagged_rect(
        &mut sheet,
        "PV_OUTLINE",
        cx - b1 * 0.5,
        fy - b2 * 0.5,
        b1,
        b2,
        make_pick_tag(kind, saddle_pick::BASE_DIM, 2),
    );
    let hole_r = params.bolt_hole_dia_mm * 0.5;
    let hole_cnt = params.bolt_hole_count.clamp(1, 4);
    for hole_idx in 0_u16..hole_cnt as u16 {
        let (hx, hy) = match hole_cnt {
            1 => (cx, fy),
            2 => (
                if hole_idx == 0 {
                    cx - b1 * 0.36
                } else {
                    cx + b1 * 0.36
                },
                fy,
            ),
            _ => (
                cx + if hole_idx.rem_euclid(2) == 0 {
                    -b1 * 0.36
                } else {
                    b1 * 0.36
                },
                fy + if hole_idx < 2 { b2 * 0.36 } else { -b2 * 0.36 },
            ),
        };
        push_tagged_circle(
            &mut sheet,
            "PV_OUTLINE",
            hx,
            hy,
            hole_r,
            make_pick_tag(kind, saddle_pick::ANCHOR_HOLE, hole_idx),
        );
    }
    push_tagged_horizontal_dim(
        &mut sheet,
        cx - b1 * 0.5,
        cx + b1 * 0.5,
        fy + b2 * 0.5,
        fy + b2 * 0.5 + 24.0,
        th,
        format!("b2={b2:.0}"),
        make_pick_tag(kind, saddle_pick::BASE_DIM, 3),
    );
    push_tagged_text(
        &mut sheet,
        "PV_DIM",
        cx,
        fy - b2 * 0.5 - th * 3.2,
        th,
        0.0,
        TextAlign::Center,
        format!(
            "{}-Φ{:.0} {}",
            params.bolt_hole_count, params.bolt_hole_dia_mm, params.bolt_spec
        ),
        make_pick_tag(kind, saddle_pick::BOLT_LABEL, 0),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy + r_o + th * 4.0,
        th * 1.4,
        0.0,
        TextAlign::Center,
        format!(
            "{} {} 型鞍座（Do={d_o:.0}）",
            params.standard, params.saddle_type
        ),
    );
    finalize_paper_from_extents(&mut sheet, 30.0);
    sheet
}

// ============================ 6. 管板布管图 ============================

/// 管板布管图参数（参数域对齐管板布管弹窗 `tube_layout_dialog`）
#[derive(Debug, Clone, PartialEq)]
pub struct TubesheetLayoutSheetParams<'a> {
    /// 构件名称（如 `换热管束`）
    pub name: &'a str,
    /// 管束型式标签（`固定管板` / `U形管`）
    pub bundle_kind_label: &'a str,
    /// 排列方式标签（`正三角形` / `转角正方形` 等）
    pub layout_pattern_label: &'a str,
    /// 换热管外径（mm）
    pub tube_od_mm: f64,
    /// 管心距 t（mm）
    pub pitch_mm: f64,
    /// 布管限定圆直径 DL（mm）
    pub outer_limit_dia_mm: f64,
    /// 管板外径（mm）
    pub tubesheet_od_mm: f64,
    /// 管程分程隔板槽道数（0 = 单程）
    pub pass_partition_lanes: u32,
    /// 已求解换热管中心坐标（mm，管板平面系）
    pub tube_centers: &'a [(f64, f64)],
    /// 拉杆中心坐标（mm）
    pub tie_rod_centers: &'a [(f64, f64)],
    /// 拉杆直径（mm）
    pub tie_rod_dia_mm: f64,
    /// 换热管总根数（U 形管按管腿计）
    pub tube_count: u32,
}

/// 管板布管参数域码
pub mod tubesheet_pick {
    /// 管板外径标注
    pub const TUBESHEET_OD_DIM: u16 = 1;
    /// 布管限定圆标注
    pub const OUTER_LIMIT_DIM: u16 = 2;
    /// 管心距标注
    pub const PITCH_DIM: u16 = 3;
    /// 换热管孔（idx = 管序号，弹窗点选联动主键）
    pub const TUBE_HOLE: u16 = 4;
    /// 拉杆孔（idx = 拉杆序号）
    pub const TIE_ROD_HOLE: u16 = 5;
    /// 分程隔板槽
    pub const PARTITION_LANE: u16 = 6;
}

/// 构建管板布管图纸（管板正视图：管孔阵 + 限定圆 + 分程槽 + 拉杆 + 管心距标注）
///
/// 每个管孔实体携带 `pick_tag(kind, TUBE_HOLE, 管序号)`——弹窗点选联动据此
/// 直接反解被点中的换热管索引，无需几何命中反查。
#[must_use]
pub fn build_tubesheet_layout_sheet(params: &TubesheetLayoutSheetParams<'_>) -> DrawingSheet {
    let mut sheet = DrawingSheet::new(0.0, 0.0, 1.0);
    let kind = SheetPickKind::TubesheetLayout;

    let tube_od = params.tube_od_mm.clamp(6.0, 114.0);
    let pitch = params.pitch_mm.clamp(tube_od * 1.15, 200.0);
    let dl = params.outer_limit_dia_mm.clamp(120.0, 5200.0);
    let ts_od = params.tubesheet_od_mm.max(dl + 40.0);
    let th = (ts_od * 0.011).clamp(3.0, 10.0);
    let cx = 0.0;
    let cy = 0.0;
    let r_ts = ts_od * 0.5;
    let r_dl = dl * 0.5;

    // 管板外圆 + 密封台 + 限定圆 + 中心线
    sheet.add_circle("PV_OUTLINE", cx, cy, r_ts);
    sheet.add_circle("PV_OUTLINE", cx, cy, r_ts * 0.96);
    sheet.add_circle("PV_CENTER", cx, cy, r_dl);
    sheet.add_line("PV_CENTER", cx - r_ts * 1.12, cy, cx + r_ts * 1.12, cy);
    sheet.add_line("PV_CENTER", cx, cy - r_ts * 1.12, cx, cy + r_ts * 1.12);

    // 换热管孔（每个孔带稳定 pick_tag = 管序号）
    let hole_r = tube_od * 0.5 + 0.15;
    for (idx, &(tx, ty)) in params.tube_centers.iter().enumerate() {
        let idx_u16 = u16::try_from(idx).unwrap_or(u16::MAX);
        push_tagged_circle(
            &mut sheet,
            "PV_OUTLINE",
            tx,
            ty,
            hole_r,
            make_pick_tag(kind, tubesheet_pick::TUBE_HOLE, idx_u16),
        );
    }

    // 拉杆孔（NOZZLE_TAG 位号层，弹窗中红点高亮一致）
    let tie_r = params.tie_rod_dia_mm * 0.5;
    for (idx, &(tx, ty)) in params.tie_rod_centers.iter().enumerate() {
        let idx_u16 = u16::try_from(idx).unwrap_or(u16::MAX);
        push_tagged_circle(
            &mut sheet,
            "PV_NOZZLE_TAG",
            tx,
            ty,
            tie_r,
            make_pick_tag(kind, tubesheet_pick::TIE_ROD_HOLE, idx_u16),
        );
    }

    // 分程隔板槽（水平通道，槽宽 = 0.6 t）
    let lane_half = (pitch * 0.3).max(6.0);
    for lane in 0_u16..params.pass_partition_lanes.min(2) as u16 {
        let ly = if params.pass_partition_lanes <= 1 {
            0.0
        } else if lane == 0 {
            r_dl * 0.5
        } else {
            -r_dl * 0.5
        };
        let half_len = (r_dl * r_dl - ly * ly).sqrt();
        for offset in [lane_half, -lane_half] {
            push_tagged_line(
                &mut sheet,
                "PV_HIDDEN",
                cx - half_len,
                cy + ly + offset,
                cx + half_len,
                cy + ly + offset,
                make_pick_tag(kind, tubesheet_pick::PARTITION_LANE, lane),
            );
        }
    }

    // 关键尺寸
    push_tagged_horizontal_dim(
        &mut sheet,
        cx - r_ts,
        cx + r_ts,
        cy - r_ts,
        cy - r_ts - 28.0,
        th,
        format!("Φ{ts_od:.0}"),
        make_pick_tag(kind, tubesheet_pick::TUBESHEET_OD_DIM, 0),
    );
    push_tagged_horizontal_dim(
        &mut sheet,
        cx - r_dl,
        cx + r_dl,
        cy + r_ts,
        cy + r_ts + 24.0,
        th,
        format!("DL=Φ{dl:.0}"),
        make_pick_tag(kind, tubesheet_pick::OUTER_LIMIT_DIM, 0),
    );
    // 管心距标注（相邻两管孔之间，取前两孔）
    if let (Some(&(ax, ay)), Some(&(bx, _by))) =
        (params.tube_centers.first(), params.tube_centers.get(1))
    {
        push_tagged_horizontal_dim(
            &mut sheet,
            ax,
            bx,
            ay,
            ay - pitch * 0.9,
            th * 0.9,
            format!("t={pitch:.1}"),
            make_pick_tag(kind, tubesheet_pick::PITCH_DIM, 0),
        );
    }

    // 标题与参数块
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy + r_ts + 24.0 + th * 5.2,
        th * 1.5,
        0.0,
        TextAlign::Center,
        format!(
            "{} 管板布管图（{} {}）",
            params.name, params.bundle_kind_label, params.layout_pattern_label
        ),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - r_ts - 28.0 - th * 4.2,
        th * 0.95,
        0.0,
        TextAlign::Center,
        format!(
            "换热管 Φ{:.1} t={:.1} | 布管 {} 根 | 拉杆 {} 根 Φ{:.0} | 分程 {} 程",
            params.tube_od_mm,
            params.pitch_mm,
            params.tube_count,
            params.tie_rod_centers.len(),
            params.tie_rod_dia_mm,
            params.pass_partition_lanes.max(1),
        ),
    );
    finalize_paper_from_extents(&mut sheet, 30.0);
    sheet
}

// ============================ 公共绘制辅助 ============================

/// 图层名经 `intern_layer` 登记后返回（内建按值 `Builtin`，非标名驻留 `LayerTable`）。
///
/// 弹窗图纸全部使用 14 内建图层，此调用在驻留表为空时零成本；
/// 非标图层（如签发拦截门的 `PV_DRAFT`）经同一入口入驻留表，`Entity2D.layer`
/// 字段维持 `&'static str` 不变（调用方零迁移红线）。
fn interned_layer(sheet: &mut DrawingSheet, layer: &'static str) -> CadLayer {
    sheet.intern_layer(layer)
}

/// 追加带拾取位的直线（拾取位关联弹窗参数域）
fn push_tagged_line(
    sheet: &mut DrawingSheet,
    layer: &'static str,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    tag: u64,
) {
    let _cad = interned_layer(sheet, layer);
    sheet.extents.expand(x1, y1);
    sheet.extents.expand(x2, y2);
    sheet.entities.push(Entity2D::Line {
        layer,
        x1,
        y1,
        x2,
        y2,
        pick_tag: Some(tag),
    });
}

/// 追加带拾取位的整圆
fn push_tagged_circle(
    sheet: &mut DrawingSheet,
    layer: &'static str,
    cx: f64,
    cy: f64,
    radius: f64,
    tag: u64,
) {
    if !radius.is_finite() || radius <= 0.0 {
        return;
    }
    let _cad = interned_layer(sheet, layer);
    sheet.extents.expand(cx - radius, cy - radius);
    sheet.extents.expand(cx + radius, cy + radius);
    sheet.entities.push(Entity2D::Circle {
        layer,
        cx,
        cy,
        radius,
        pick_tag: Some(tag),
    });
}

/// 追加带拾取位的矩形（四条直线，w/h 取绝对值保证几何正向）
fn push_tagged_rect(
    sheet: &mut DrawingSheet,
    layer: &'static str,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    tag: u64,
) {
    let (x0, w_abs) = if w >= 0.0 { (x, w) } else { (x + w, -w) };
    let (y0, h_abs) = if h >= 0.0 { (y, h) } else { (y + h, -h) };
    push_tagged_line(sheet, layer, x0, y0, x0 + w_abs, y0, tag);
    push_tagged_line(sheet, layer, x0 + w_abs, y0, x0 + w_abs, y0 + h_abs, tag);
    push_tagged_line(sheet, layer, x0 + w_abs, y0 + h_abs, x0, y0 + h_abs, tag);
    push_tagged_line(sheet, layer, x0, y0 + h_abs, x0, y0, tag);
}

/// 追加带拾取位的开放/闭合多段线
fn push_tagged_polyline(
    sheet: &mut DrawingSheet,
    layer: &'static str,
    points: Vec<(f64, f64)>,
    closed: bool,
    tag: u64,
) {
    if points.len() < 2 {
        return;
    }
    let _cad = interned_layer(sheet, layer);
    for &(x, y) in &points {
        sheet.extents.expand(x, y);
    }
    sheet.entities.push(Entity2D::Polyline {
        layer,
        points,
        closed,
        pick_tag: Some(tag),
    });
}

/// 追加带拾取位的单行工程文字
///
/// 文本参数（层/位置/字高/旋转/对齐/内容/拾取位）天然超过 7 个，
/// 与 `pv_geom::drafting` 绘图 API 风格一致，收拢为参数对象反而伤害调用点可读性。
#[allow(clippy::too_many_arguments)]
fn push_tagged_text(
    sheet: &mut DrawingSheet,
    layer: &'static str,
    x: f64,
    y: f64,
    height: f64,
    rotation_deg: f64,
    align: TextAlign,
    content: impl Into<String>,
    tag: u64,
) {
    let _cad = interned_layer(sheet, layer);
    sheet.extents.expand(x, y);
    sheet.entities.push(Entity2D::Text {
        layer,
        x,
        y,
        height: height.max(0.5),
        rotation_deg,
        align,
        content: content.into(),
        pick_tag: Some(tag),
    });
}

/// 带拾取位的水平线性尺寸（尺寸数字文字实体承担拾取位）
///
/// 尺寸标注参数（界线基准/尺寸线高/字高/文案/拾取位）与 `DrawingSheet::add_horizontal_dim` 同构。
#[allow(clippy::too_many_arguments)]
fn push_tagged_horizontal_dim(
    sheet: &mut DrawingSheet,
    x1: f64,
    x2: f64,
    ref_y: f64,
    dim_y: f64,
    text_height: f64,
    label: impl Into<String>,
    tag: u64,
) {
    sheet.add_horizontal_dim(x1, x2, ref_y, dim_y, text_height, label);
    if let Some(last) = sheet.entities.last_mut() {
        tag_text_entity(last, tag);
    }
}

/// 带拾取位的竖直线性尺寸（尺寸数字文字实体承担拾取位）
///
/// 尺寸标注参数（界线基准/尺寸线位/字高/文案/拾取位）与 `DrawingSheet::add_vertical_dim` 同构。
#[allow(clippy::too_many_arguments)]
fn push_tagged_vertical_dim(
    sheet: &mut DrawingSheet,
    y1: f64,
    y2: f64,
    ref_x: f64,
    dim_x: f64,
    text_height: f64,
    label: impl Into<String>,
    tag: u64,
) {
    sheet.add_vertical_dim(y1, y2, ref_x, dim_x, text_height, label);
    if let Some(last) = sheet.entities.last_mut() {
        tag_text_entity(last, tag);
    }
}

/// 就地为图元写拾取位（仅文字实体承担，避免整组尺寸图元重复挂 tag）
fn tag_text_entity(entity: &mut Entity2D, tag: u64) {
    if let Entity2D::Text { pick_tag, .. } = entity {
        *pick_tag = Some(tag);
    }
}

/// 把当前全部实体绕 x 轴镜像复制（`(x, y) → (x, -y)`，上下对称剖面补全）
fn mirror_across_x_axis(sheet: &mut DrawingSheet) {
    let mut mirrored = Vec::with_capacity(sheet.entities.len());
    for entity in &sheet.entities {
        let mut e = entity.clone();
        match &mut e {
            Entity2D::Line { y1, y2, .. } => {
                *y1 = -*y1;
                *y2 = -*y2;
            }
            Entity2D::Circle { cy, .. } => *cy = -*cy,
            Entity2D::Arc {
                cy,
                start_angle_deg,
                end_angle_deg,
                ..
            } => {
                *cy = -*cy;
                let s = 360.0 - *end_angle_deg;
                let en = 360.0 - *start_angle_deg;
                *start_angle_deg = s;
                *end_angle_deg = en;
            }
            Entity2D::Polyline { points, .. } => {
                for (_, y) in points.iter_mut() {
                    *y = -*y;
                }
            }
            Entity2D::Text { y, .. } => *y = -*y,
        }
        mirrored.push(e);
    }
    for e in mirrored {
        expand_extents_for(&mut sheet.extents, &e);
        sheet.entities.push(e);
    }
}

/// 把当前全部实体绕 y 轴镜像复制（`(x, y) → (-x, y)`，左右对称剖面补全）
fn mirror_across_y_axis(sheet: &mut DrawingSheet) {
    let mut mirrored = Vec::with_capacity(sheet.entities.len());
    for entity in &sheet.entities {
        let mut e = entity.clone();
        match &mut e {
            Entity2D::Line { x1, x2, .. } => {
                *x1 = -*x1;
                *x2 = -*x2;
            }
            Entity2D::Circle { cx, .. } => *cx = -*cx,
            Entity2D::Arc {
                cx,
                start_angle_deg,
                end_angle_deg,
                ..
            } => {
                *cx = -*cx;
                let s = 180.0 - *end_angle_deg;
                let en = 180.0 - *start_angle_deg;
                *start_angle_deg = s;
                *end_angle_deg = en;
            }
            Entity2D::Polyline { points, .. } => {
                for (x, _) in points.iter_mut() {
                    *x = -*x;
                }
            }
            Entity2D::Text { x, .. } => *x = -*x,
        }
        mirrored.push(e);
    }
    for e in mirrored {
        expand_extents_for(&mut sheet.extents, &e);
        sheet.entities.push(e);
    }
}

/// 按图元几何扩围外包络（镜像复制体入表时统一补围）
fn expand_extents_for(bbox: &mut BoundingBox2D, entity: &Entity2D) {
    match entity {
        Entity2D::Line { x1, y1, x2, y2, .. } => {
            bbox.expand(*x1, *y1);
            bbox.expand(*x2, *y2);
        }
        Entity2D::Circle { cx, cy, radius, .. } => {
            bbox.expand(cx - radius, cy - radius);
            bbox.expand(cx + radius, cy + radius);
        }
        Entity2D::Arc { cx, cy, radius, .. } => {
            bbox.expand(cx - radius, cy - radius);
            bbox.expand(cx + radius, cy + radius);
        }
        Entity2D::Polyline { points, .. } => {
            for &(x, y) in points {
                bbox.expand(x, y);
            }
        }
        Entity2D::Text { x, y, .. } => bbox.expand(*x, *y),
    }
}

/// 按外包络回填图幅尺寸（纯参数图纸无固定图幅，纸面 = 外包络 + 边距）
fn finalize_paper_from_extents(sheet: &mut DrawingSheet, margin_mm: f64) {
    if sheet.extents.is_valid() {
        sheet.paper_width_mm = sheet.extents.width() + margin_mm * 2.0;
        sheet.paper_height_mm = sheet.extents.height() + margin_mm * 2.0;
    } else {
        sheet.paper_width_mm = 420.0;
        sheet.paper_height_mm = 297.0;
    }
}

/// 图纸外包络（供弹窗预览自检与单测断言）
#[must_use]
pub fn sheet_extents(sheet: &DrawingSheet) -> BoundingBox2D {
    sheet.extents
}

/// 校验弹窗图纸全部实体落位内建图层且几何合法（弹窗接线上屏前自检）
#[must_use]
pub fn validate_dialog_sheet(sheet: &DrawingSheet) -> Vec<String> {
    let mut issues = sheet.validate_geometry();
    for (idx, entity) in sheet.entities.iter().enumerate() {
        if BuiltinLayer::from_name(entity.layer()).is_none() {
            issues.push(format!(
                "图元 #{idx} 图层 {} 非内建图层，需经驻留表登记",
                entity.layer()
            ));
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_geom::drafting::LayerTable;

    fn sample_nozzle_params() -> NozzleManholeSheetParams<'static> {
        NozzleManholeSheetParams {
            tag: "N1",
            dn_mm: 150.0,
            pn_mpa: 1.6,
            projection_mm: 200.0,
            internal_projection_mm: 0.0,
            angle_deg: 90.0,
            tilt_angle_deg: 0.0,
            has_repad: true,
            has_blind: false,
            flange_type: "WN",
            facing: "RF",
            flange_standard: "HG/T 20592-2009",
            flange_od_mm: 285.0,
            flange_thickness_c_mm: 26.0,
            flange_total_h_mm: 62.0,
            pipe_od_mm: 159.0,
            pipe_wall_mm: 6.0,
            is_manhole: false,
            host_label: "筒体",
        }
    }

    fn sample_tubesheet_params(
        tube_centers: &'static [(f64, f64)],
        tie_rod_centers: &'static [(f64, f64)],
    ) -> TubesheetLayoutSheetParams<'static> {
        TubesheetLayoutSheetParams {
            name: "换热管束",
            bundle_kind_label: "固定管板",
            layout_pattern_label: "转角正方形",
            tube_od_mm: 25.0,
            pitch_mm: 32.0,
            outer_limit_dia_mm: 400.0,
            tubesheet_od_mm: 460.0,
            pass_partition_lanes: 2,
            tube_centers,
            tie_rod_centers,
            tie_rod_dia_mm: 12.0,
            tube_count: tube_centers.len() as u32,
        }
    }

    /// 接管装配图全参数断言：实体数量下限、外包络包裹关键几何、拾取位反解参数域
    #[test]
    fn build_nozzle_manhole_sheet_full_params_entity_and_bbox() {
        let params = sample_nozzle_params();
        let sheet = build_nozzle_manhole_sheet(&params);

        // 实体规模下限：壳体 4 + 接管 6 + 补强圈 6 + 法兰 2 + 中心线 1
        // + 尺寸 3 组（每组 ≥6 图元）+ 方位角 6 + 文字 4 —— 保守断言 ≥40
        assert!(
            sheet.entity_count() >= 40,
            "接管装配图实体过少：{}",
            sheet.entity_count()
        );
        // 外包络必须包裹：法兰外径（±142.5）、外伸 200、补强圈与壳体示意
        let bbox = sheet_extents(&sheet);
        assert!(bbox.is_valid(), "外包络必须有效");
        assert!(
            bbox.max_y >= params.flange_od_mm * 0.5,
            "外包盒上边界 {bbox:?} 未包裹法兰外径"
        );
        assert!(
            bbox.min_y <= -params.flange_od_mm * 0.5,
            "外包盒下边界 {bbox:?} 未包裹法兰外径"
        );
        assert!(
            bbox.max_x >= params.projection_mm,
            "外包盒右边界 {bbox:?} 未包裹外伸长度"
        );
        // 拾取位反解：存在 NozzleManhole 种类码且参数域码可还原
        let kind_tags: Vec<u64> = sheet
            .entities
            .iter()
            .filter_map(|e| e.pick_tag())
            .filter(|t| decode_pick_tag(*t).0 == SheetPickKind::NozzleManhole.code())
            .collect();
        assert!(!kind_tags.is_empty(), "接管装配图应携带拾取位");
        let fields: std::collections::BTreeSet<u16> =
            kind_tags.iter().map(|t| decode_pick_tag(*t).1).collect();
        assert!(fields.contains(&nozzle_manhole_pick::DN_DIM));
        assert!(fields.contains(&nozzle_manhole_pick::PROJECTION_DIM));
        assert!(fields.contains(&nozzle_manhole_pick::REPAD_OUTLINE));
        // 图纸自检：全部实体落位内建图层且几何合法
        assert!(validate_dialog_sheet(&sheet).is_empty());
        // 内建图层不占驻留表（CadLayer 按值返回，LayerTable 保持空）
        assert_eq!(sheet.layer_table, LayerTable::default());
    }

    /// 管板布管图全参数断言：每根换热管一个带序号拾取位的管孔、外包络与管板外圆一致
    #[test]
    fn build_tubesheet_layout_sheet_tagged_tube_holes_and_bbox() {
        let centers: &'static [(f64, f64)] = Box::leak(
            (-1_i32..=1)
                .flat_map(|row| {
                    (-1_i32..=1).map(move |col| (f64::from(col) * 32.0, f64::from(row) * 32.0))
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        );
        let tie_rods: &'static [(f64, f64)] =
            Box::leak(vec![(-176.0, 0.0), (176.0, 0.0)].into_boxed_slice());
        let params = sample_tubesheet_params(centers, tie_rods);
        let sheet = build_tubesheet_layout_sheet(&params);

        // 9 个管孔 + 2 个拉杆孔全部携带 TubesheetLayout 种类拾取位
        let mut tube_hole_idxs = std::collections::BTreeSet::new();
        let mut tie_rod_idxs = std::collections::BTreeSet::new();
        for entity in &sheet.entities {
            if let Some(tag) = entity.pick_tag() {
                let (kind, field, idx) = decode_pick_tag(tag);
                if kind == SheetPickKind::TubesheetLayout.code() {
                    if field == tubesheet_pick::TUBE_HOLE {
                        tube_hole_idxs.insert(idx);
                    } else if field == tubesheet_pick::TIE_ROD_HOLE {
                        tie_rod_idxs.insert(idx);
                    }
                }
            }
        }
        assert_eq!(
            tube_hole_idxs.len(),
            params.tube_centers.len(),
            "每个管孔应携带唯一序号拾取位"
        );
        assert_eq!(
            tie_rod_idxs.len(),
            params.tie_rod_centers.len(),
            "每个拉杆孔应携带唯一序号拾取位"
        );
        // 序号连续覆盖 0..n（弹窗据 pick_tag 反解被点管号）
        for i in 0_u16..params.tube_centers.len() as u16 {
            assert!(tube_hole_idxs.contains(&i), "管孔序号 {i} 缺失");
        }
        // 实体总数 ≥ 管孔数 + 基础图元（圆 3 + 中心线 2 + 分程槽 4 + 尺寸 3 组 + 标题 2）
        assert!(sheet.entity_count() >= params.tube_centers.len() + 13);
        // 外包络包裹管板外圆（半径 230）
        let bbox = sheet_extents(&sheet);
        assert!(bbox.is_valid());
        assert!(bbox.max_x >= params.tubesheet_od_mm * 0.5);
        assert!(bbox.min_x <= -params.tubesheet_od_mm * 0.5);
        assert!(bbox.max_y >= params.tubesheet_od_mm * 0.5);
        assert!(bbox.min_y <= -params.tubesheet_od_mm * 0.5);
        // 图幅自外包络回填
        assert!(sheet.paper_width_mm > 0.0 && sheet.paper_height_mm > 0.0);
        assert!(validate_dialog_sheet(&sheet).is_empty());
    }

    /// 六类入口冒烟：全参数构造不空、几何合法、拾取位种类码各自正确
    #[test]
    fn all_six_builders_produce_valid_nonempty_sheets() {
        let pipe = build_pipe_flange_sheet(&PipeFlangeSheetParams {
            standard: "HG/T 20592-2009",
            pressure_label: "PN16",
            flange_type: "WN",
            facing: "RF",
            dn_mm: 100.0,
            flange_od_mm: 220.0,
            bolt_circle_k_mm: 170.0,
            bolt_hole_l_mm: 18.0,
            bolt_count: 8,
            bolt_spec: "M16",
            thickness_c_mm: 20.0,
            total_height_h_mm: 52.0,
            rf_dia_d_mm: 158.0,
            f1_mm: 2.0,
            gasket_thk_mm: 3.0,
        });
        let vessel = build_vessel_flange_sheet(&VesselFlangeSheetParams {
            kind_code: "B",
            facing: "MFM",
            di_mm: 1000.0,
            do_mm: 1130.0,
            bolt_circle_k_mm: 1070.0,
            thickness_c_mm: 62.0,
            total_height_h_mm: 180.0,
            bolt_count: 32,
            bolt_spec: "M24",
            stud_len_mm: 160.0,
            standard: "NB/T 47021-2012",
        });
        let nozzle = build_nozzle_manhole_sheet(&sample_nozzle_params());
        let head = build_elliptical_head_blank_sheet(&EllipticalHeadBlankSheetParams {
            di_mm: 2000.0,
            straight_flange_mm: 40.0,
            nominal_thk_mm: 14.0,
            min_formed_thk_mm: 12.2,
            material: "Q345R",
            standard: "GB/T 25198",
        });
        let saddle = build_saddle_sheet(&SaddleSheetParams {
            vessel_od_mm: 2400.0,
            saddle_type: "BI",
            wrap_angle_deg: 120.0,
            saddle_height_mm: 250.0,
            base_plate_len_b1_mm: 460.0,
            base_plate_width_b2_mm: 560.0,
            web_thickness_mm: 12.0,
            base_plate_thickness_mm: 16.0,
            rib_count: 6,
            bolt_spec: "M24",
            bolt_hole_count: 2,
            bolt_hole_dia_mm: 26.0,
            has_wear_plate: true,
            standard: "NB/T 47065.1-2018",
        });
        let empty_centers: &'static [(f64, f64)] = Box::leak(Vec::new().into_boxed_slice());
        let tubesheet =
            build_tubesheet_layout_sheet(&sample_tubesheet_params(empty_centers, empty_centers));

        for (label, sheet, kind) in [
            ("管法兰", &pipe, SheetPickKind::PipeFlange),
            ("设备法兰", &vessel, SheetPickKind::VesselFlange),
            ("接管", &nozzle, SheetPickKind::NozzleManhole),
            ("封头下料", &head, SheetPickKind::HeadBlank),
            ("鞍座", &saddle, SheetPickKind::Saddle),
            ("管板布管", &tubesheet, SheetPickKind::TubesheetLayout),
        ] {
            assert!(sheet.entity_count() >= 20, "{label} 图纸实体过少");
            let issues = validate_dialog_sheet(sheet);
            assert!(issues.is_empty(), "{label} 图纸自检不过：{issues:?}");
            assert!(sheet.extents.is_valid(), "{label} 图纸外包络无效");
            assert!(
                sheet.paper_width_mm > 0.0 && sheet.paper_height_mm > 0.0,
                "{label} 图幅未回填"
            );
            let has_kind = sheet
                .entities
                .iter()
                .filter_map(|e| e.pick_tag())
                .any(|t| decode_pick_tag(t).0 == kind.code());
            assert!(has_kind, "{label} 图纸缺少本种类拾取位");
        }

        // 封头下料圆直径与 L0 公式一致（单一真源）
        let expect_blank = elliptical_head_blank_diameter_mm(2000.0, 40.0, 14.0);
        let head_texts: Vec<&str> = head
            .entities
            .iter()
            .filter_map(|e| match e {
                Entity2D::Text { content, .. } => Some(content.as_str()),
                _ => None,
            })
            .collect();
        assert!(
            head_texts
                .iter()
                .any(|t| t.contains(&format!("{expect_blank:.0}"))),
            "下料圆直径 Φ{expect_blank:.0} 应出现在图面"
        );

        // 空管孔输入退化：仍产出图纸框架（外圆 + 限定圆 + 标题），不 panic 不空图
        assert!(tubesheet.entity_count() >= 20);
    }

    /// 拾取位编解码往返稳定性
    #[test]
    fn pick_tag_roundtrip_encode_decode() {
        for kind in [
            SheetPickKind::PipeFlange,
            SheetPickKind::VesselFlange,
            SheetPickKind::NozzleManhole,
            SheetPickKind::HeadBlank,
            SheetPickKind::Saddle,
            SheetPickKind::TubesheetLayout,
        ] {
            let tag = make_pick_tag(kind, 0xBEEF, 0x0042);
            assert_eq!(decode_pick_tag(tag), (kind.code(), 0xBEEF, 0x0042));
        }
        // 边界：全 1 参数域与序号
        let tag = make_pick_tag(SheetPickKind::Saddle, u16::MAX, u16::MAX);
        assert_eq!(
            decode_pick_tag(tag),
            (SheetPickKind::Saddle.code(), u16::MAX, u16::MAX)
        );
    }
}
