//! 化工压力容器标准焊接节点与通用附件详图库（不按比例，纯 Rust 参数化绘制）
//!
//! 对标 GB/T 150.4 / GB/T 985.1-2008 / GB/T 25198-2023 / HG/T 20583-2020 / NB/T 47041-2014 /
//! GB/T 151-2014 / NB/T 47065.1~4-2018 / HG/T 21515~21535 / HG/T 21574-2018 / HG/T 20582-2020 /
//! HG/T 20678-2023，共 17 张参数化标准工程节点详图卡：
//! - 基础必选详图（3 项）：
//!   1. A/B 类对接焊缝坡口详图（60°±5° V 型坡口、钝边、间隙）
//!   2. C/D 类接管与壳体全焊透焊接详图（自动适配是否带补强圈与 M10 信号孔）
//!   3. 静电接地极（接地板）安装详图（HG/T 20675 / SH/T 3097）
//! - 按设备模型自动挂接的专有焊接与结构节点详图（14 项）：
//!   4. 裙座与下封头搭接焊缝节点（NB/T 47041-2014）
//!   5. 管板与壳体/换热管胀焊节点（GB/T 151-2014）
//!   6. 特种防腐衬里法兰翻边与信号孔节点（HG/T 20678-2023）
//!   7. 外压加强圈双侧交错间断焊节点（GB/T 150.3-2024）
//!   8. 卧式鞍座垫板与筒体连续角焊缝及试漏孔节点（NB/T 47065.1-2018）
//!   9. 立式耳座/支腿垫板与壳体焊接节点（NB/T 47065.2~4-2018）
//!   10. 外半管盘管/夹套与筒体焊接节点（HG/T 20582-2020）
//!   11. 吊耳垫板与壳体连续角焊缝节点（HG/T 21574-2018）
//!   12. 人孔/设备法兰密封面与螺栓紧固节点（HG/T 21515 / NB/T 47020-2012）
//!   13. 不等厚受压元件 1:3 锥形削薄与双面焊坡口节点（GB/T 150.4 / GB/T 25198-2023）
//!   14. 支座地脚螺栓孔定位投影详图（固定圆孔 + 滑动长圆孔，NB/T 47065.1~3-2018）
//!   15. 人孔/手孔回转盖与螺栓均布装配简图（HG/T 21515~21535）
//!   16. U 形管换热器弯管区最小弯曲半径节点（GB/T 151-2014）
//!   17. M12/M16 接地螺栓与 NPT 丝扣管嘴焊接节点（HG/T 20583-2020 / HG/T 20675）

use crate::dxf::WeldNodeLibraryOptions;
use crate::dxf::layout::symbols::{
    WeldBasicSymbol, draw_roughness_symbol, draw_section_symbol, draw_weld_symbol,
};
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_model::{AttachmentKind, LiningKind, MainComponentKind, PvDocument, TubeBundleKind};
use pv_standards::StandardsCatalog;

/// 2D 总装施工图自动挂接的标准焊接节点详图类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeldingDetailKind {
    /// 1. A/B 类对接焊缝坡口详图
    AbButtWeld,
    /// 2. C/D 类接管与壳体全焊透焊接详图
    NozzleShellWeld { has_repad: bool },
    /// 3. 静电接地极安装详图
    GroundingLug,
    /// 4. 裙座与下封头搭接焊缝节点（NB/T 47041-2014）
    SkirtHeadLapWeld,
    /// 5. 管板与壳体/换热管胀焊节点（GB/T 151-2014）
    TubesheetShellTubeWeld,
    /// 6. 防腐衬里法兰翻边与信号孔节点（HG/T 20678-2023）
    LiningFlangeFlare {
        glass_flake_no_vent: bool,
        has_vent_hole: bool,
    },
    /// 7. 外压加强圈双侧交错间断焊节点（HG/T 20583-2020）
    StiffeningRingIntermittentWeld,
    /// 8. 卧式鞍座垫板与筒体连续角焊缝节点（NB/T 47065.1-2018）
    SaddleShellWeld,
    /// 9. 立式耳座/支腿/支承座垫板与壳体焊接节点（NB/T 47065.2~4-2018）
    EarOrLegSupportWeld,
    /// 10. 外半管盘管/夹套与筒体焊接节点（HG/T 20582-2020）
    HalfPipeCoilOrJacketWeld,
    /// 11. 吊耳垫板与壳体连续角焊缝节点（HG/T 21574-2018）
    LiftingLugWeld,
    /// 12. 人孔/设备法兰密封面与螺栓紧固节点（HG/T 21515 / NB/T 47020-2012）
    ManholeOrEquipmentFlangeSeal,
    /// 13. 不等厚受压元件 1:3 锥形削薄与双面焊坡口节点（GB/T 150.4 / GB/T 25198-2023）
    UnequalThicknessTaperWeld,
    /// 14. 支座地脚螺栓孔定位投影详图（NB/T 47065.1~3-2018）
    SupportAnchorBoltProjection,
    /// 15. 人孔/手孔回转盖与螺栓均布装配简图（HG/T 21515~21535）
    ManholeDavitAssemblyDetail,
    /// 16. U 形管换热器弯管区最小弯曲半径节点（GB/T 151-2014）
    UtubeBendZoneDetail,
    /// 17. M12/M16 接地螺栓与 NPT 丝扣管嘴焊接节点（HG/T 20583-2020 / HG/T 20675）
    NptThreadedBossAndGroundBolt,
}

/// 根据设备三维文档自动筛选应挂接的焊接节点详图清单
#[must_use]
pub fn select_welding_details_for_doc(doc: &PvDocument) -> Vec<WeldingDetailKind> {
    let mut has_repad = false;
    let mut has_skirt = false;
    let mut has_tubesheet = false;
    let mut has_stiffening_ring = false;
    let mut has_saddle = false;
    let mut has_vertical_support = false;
    let mut has_jacket_or_coil = false;
    let mut has_lifting_lug = false;
    let mut has_manhole_or_eq_flange = false;
    let mut has_manhole_or_handhole = false;
    let mut has_utube = false;
    let mut has_small_boss = false;
    let mut has_unequal_thickness = false;

    for ap in &doc.assemblies {
        let mut prev_shell_thk: Option<f64> = None;
        for mc in &ap.main_chain {
            let cur_thk = match mc.kind {
                MainComponentKind::Cylinder { thickness_mm, .. }
                | MainComponentKind::EllipticalHead { thickness_mm, .. }
                | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
                | MainComponentKind::Cone { thickness_mm, .. } => Some(thickness_mm),
                _ => None,
            };
            if let (Some(p), Some(c)) = (prev_shell_thk, cur_thk)
                && (p - c).abs() >= 2.0
            {
                has_unequal_thickness = true;
            }
            if cur_thk.is_some() {
                prev_shell_thk = cur_thk;
            }

            match mc.kind {
                MainComponentKind::Skirt { .. } => has_skirt = true,
                MainComponentKind::Tubesheet { .. } => has_tubesheet = true,
                MainComponentKind::EquipmentFlange { .. } => has_manhole_or_eq_flange = true,
                _ => {}
            }
            for att in &mc.attachments {
                match att.kind {
                    AttachmentKind::Nozzle {
                        dn_mm,
                        has_repad: repad,
                        is_manhole,
                        ..
                    } => {
                        if repad {
                            has_repad = true;
                        }
                        if is_manhole {
                            has_manhole_or_eq_flange = true;
                            has_manhole_or_handhole = true;
                        }
                        if dn_mm <= 25.0 {
                            has_small_boss = true;
                        }
                    }
                    AttachmentKind::Handhole { .. } => {
                        has_manhole_or_handhole = true;
                    }
                    AttachmentKind::DrainAndVentSet { .. }
                    | AttachmentKind::LevelGauge { .. }
                    | AttachmentKind::NameplateAndGround { .. } => {
                        has_small_boss = true;
                    }
                    AttachmentKind::SupportLeg {
                        has_repad: repad, ..
                    } => {
                        if repad {
                            has_repad = true;
                        }
                        has_vertical_support = true;
                    }
                    AttachmentKind::SupportLug { .. } | AttachmentKind::BracketSupport { .. } => {
                        has_vertical_support = true;
                    }
                    AttachmentKind::Saddle { .. } => has_saddle = true,
                    AttachmentKind::TubeBundle { bundle_kind, .. } => {
                        has_tubesheet = true;
                        if bundle_kind == TubeBundleKind::UTube {
                            has_utube = true;
                        }
                    }
                    AttachmentKind::StiffeningRing { .. } => has_stiffening_ring = true,
                    AttachmentKind::ExternalJacketOrCoil { .. } => has_jacket_or_coil = true,
                    AttachmentKind::LiftingLug { .. } => has_lifting_lug = true,
                    _ => {}
                }
            }
        }
    }

    let mut details = vec![
        WeldingDetailKind::AbButtWeld,
        WeldingDetailKind::NozzleShellWeld { has_repad },
        WeldingDetailKind::GroundingLug,
    ];
    if has_skirt {
        details.push(WeldingDetailKind::SkirtHeadLapWeld);
    }
    if has_tubesheet {
        details.push(WeldingDetailKind::TubesheetShellTubeWeld);
    }
    if doc.lining.kind != LiningKind::None {
        let is_gf = doc.lining.kind == LiningKind::GlassFlake;
        details.push(WeldingDetailKind::LiningFlangeFlare {
            glass_flake_no_vent: is_gf,
            has_vent_hole: !is_gf && doc.lining.vent_hole,
        });
    }
    if has_stiffening_ring {
        details.push(WeldingDetailKind::StiffeningRingIntermittentWeld);
    }
    if has_saddle {
        details.push(WeldingDetailKind::SaddleShellWeld);
    }
    if has_vertical_support {
        details.push(WeldingDetailKind::EarOrLegSupportWeld);
    }
    if has_jacket_or_coil {
        details.push(WeldingDetailKind::HalfPipeCoilOrJacketWeld);
    }
    if has_lifting_lug {
        details.push(WeldingDetailKind::LiftingLugWeld);
    }
    if has_manhole_or_eq_flange {
        details.push(WeldingDetailKind::ManholeOrEquipmentFlangeSeal);
    }
    if has_unequal_thickness {
        details.push(WeldingDetailKind::UnequalThicknessTaperWeld);
    }
    if has_saddle || has_vertical_support {
        details.push(WeldingDetailKind::SupportAnchorBoltProjection);
    }
    if has_manhole_or_handhole {
        details.push(WeldingDetailKind::ManholeDavitAssemblyDetail);
    }
    if has_utube {
        details.push(WeldingDetailKind::UtubeBendZoneDetail);
    }
    if has_small_boss {
        details.push(WeldingDetailKind::NptThreadedBossAndGroundBolt);
    }
    details
}

/// 将 0-based 详图序号转为国标罗马数字局部放大索引（`I`..`XVII`）
#[must_use]
pub fn roman_detail_index(idx: usize) -> &'static str {
    const ROMAN: [&str; 24] = [
        "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII", "XIII", "XIV",
        "XV", "XVI", "XVII", "XVIII", "XIX", "XX", "XXI", "XXII", "XXIII", "XXIV",
    ];
    ROMAN.get(idx).copied().unwrap_or("XXV")
}

/// 首个匹配人孔/手孔的真实标准参数摘要（驱动详图 15 按实际螺栓数与启闭机构绘制）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ManholeDetailSummary {
    pub dn_mm: f64,
    pub bolt_count: u32,
    pub h1_mm: f64,
    pub h3_arm_mm: f64,
    pub h4_face_mm: f64,
    pub standard: &'static str,
    pub open_mechanism: &'static str,
}

/// 从三维设备文档实时提取的焊接节点真参数（驱动坡口型式、壁厚、焊脚与弯管半径联动）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeldingDetailParams {
    /// 主受压壳体/封头代表名义壁厚 (mm)
    pub shell_thickness_mm: f64,
    /// 典型接管名义壁厚 (mm)
    pub nozzle_wall_mm: f64,
    /// 接管角焊缝推荐焊脚尺寸 K (mm)
    pub fillet_leg_k_mm: f64,
    /// 管板名义厚度 (mm)
    pub tubesheet_thickness_mm: f64,
    /// 不等厚相邻受压元件壁厚对 `(薄板mm, 厚板mm)`
    pub unequal_pair_mm: Option<(f64, f64)>,
    /// U 形管换热器最小弯曲半径 `Rmin >= 2*do` (mm)
    pub utube_min_radius_mm: f64,
    /// 首个真实人孔/手孔标准表参数（无则回退默认回转盖）
    pub manhole_summary: Option<ManholeDetailSummary>,
}

/// 提取设备真实几何参数以驱动 17 张节点详图卡（取代固定示意文字）
#[must_use]
pub fn extract_welding_detail_params(doc: &PvDocument) -> WeldingDetailParams {
    let mut max_shell_thk = 0.0_f64;
    let mut nozzle_wall = 0.0_f64;
    let mut tubesheet_thk = 0.0_f64;
    let mut unequal_pair: Option<(f64, f64)> = None;
    let mut utube_rmin = 0.0_f64;
    let mut manhole_summary: Option<ManholeDetailSummary> = None;

    for ap in &doc.assemblies {
        let mut prev_thk: Option<f64> = None;
        for mc in &ap.main_chain {
            let cur_thk = match mc.kind {
                MainComponentKind::Cylinder { thickness_mm, .. }
                | MainComponentKind::EllipticalHead { thickness_mm, .. }
                | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
                | MainComponentKind::Cone { thickness_mm, .. } => Some(thickness_mm),
                MainComponentKind::Tubesheet { thickness_mm, .. } => {
                    if tubesheet_thk <= 0.0 {
                        tubesheet_thk = thickness_mm;
                    }
                    None
                }
                _ => None,
            };
            if let Some(t) = cur_thk {
                max_shell_thk = max_shell_thk.max(t);
                if let Some(p) = prev_thk
                    && unequal_pair.is_none()
                    && (p - t).abs() >= 2.0
                {
                    unequal_pair = Some((p.min(t), p.max(t)));
                }
                prev_thk = Some(t);
            }
            for att in &mc.attachments {
                match &att.kind {
                    AttachmentKind::Nozzle {
                        dn_mm,
                        wall_thickness_mm,
                        pn_mpa,
                        is_manhole,
                        flange_spec,
                        ..
                    } => {
                        if nozzle_wall <= 0.0 && *wall_thickness_mm > 0.0 {
                            nozzle_wall = *wall_thickness_mm;
                        }
                        if *is_manhole && manhole_summary.is_none() {
                            let std_f = (!flange_spec.manhole_standard.trim().is_empty())
                                .then_some(flange_spec.manhole_standard.trim());
                            let face_f = (!flange_spec.manhole_facing.trim().is_empty())
                                .then_some(flange_spec.manhole_facing.trim())
                                .or_else(|| {
                                    (!flange_spec.facing.trim().is_empty())
                                        .then_some(flange_spec.facing.trim())
                                });
                            if let Some(r) = StandardsCatalog::find_manhole_handhole_exact(
                                false,
                                std_f,
                                face_f,
                                dn_mm.round().max(300.0) as u32,
                                *pn_mpa,
                            ) {
                                manhole_summary = Some(ManholeDetailSummary {
                                    dn_mm: *dn_mm,
                                    bolt_count: r.bolt_count,
                                    h1_mm: if flange_spec.manhole_h1_mm > 50.0 {
                                        flange_spec.manhole_h1_mm
                                    } else {
                                        r.total_height_mm
                                    },
                                    h3_arm_mm: r.h3_arm_mm,
                                    h4_face_mm: r.h4_face_mm,
                                    standard: r.standard,
                                    open_mechanism: r.open_mechanism,
                                });
                            }
                        }
                    }
                    AttachmentKind::Handhole { dn_mm, pn_mpa, .. } if manhole_summary.is_none() => {
                        if let AttachmentKind::Handhole { is_quick_open, .. } = &att.kind
                            && let Some(r) = StandardsCatalog::find_handhole(
                                dn_mm.round().max(100.0) as u32,
                                *pn_mpa,
                                *is_quick_open,
                            )
                        {
                            manhole_summary = Some(ManholeDetailSummary {
                                dn_mm: *dn_mm,
                                bolt_count: r.bolt_count,
                                h1_mm: r.total_height_mm,
                                h3_arm_mm: r.h3_arm_mm,
                                h4_face_mm: r.h4_face_mm,
                                standard: r.standard,
                                open_mechanism: r.open_mechanism,
                            });
                        }
                    }
                    AttachmentKind::TubeBundle {
                        bundle_kind,
                        tube_od_mm,
                        ..
                    } if *bundle_kind == TubeBundleKind::UTube && *tube_od_mm > 0.0 => {
                        utube_rmin = (2.0 * tube_od_mm).max(38.0);
                    }
                    _ => {}
                }
            }
        }
    }

    let shell_thickness_mm = if max_shell_thk > 0.0 {
        max_shell_thk
    } else {
        12.0
    };
    let nozzle_wall_mm = if nozzle_wall > 0.0 { nozzle_wall } else { 6.0 };
    let fillet_leg_k_mm = (0.7 * shell_thickness_mm).clamp(5.0, 14.0).round();
    let tubesheet_thickness_mm = if tubesheet_thk > 0.0 {
        tubesheet_thk
    } else {
        40.0
    };
    let utube_min_radius_mm = if utube_rmin > 0.0 { utube_rmin } else { 50.0 };

    WeldingDetailParams {
        shell_thickness_mm,
        nozzle_wall_mm,
        fillet_leg_k_mm,
        tubesheet_thickness_mm,
        unequal_pair_mm: unequal_pair,
        utube_min_radius_mm,
        manhole_summary,
    }
}

/// 按节点库开关过滤详图清单：`None` 表示全量保留（兼容旧调用）；
/// `Some(lib)` 时按「坡口系列 / 管板节点 / 补强圈与通气孔 / 衬里翻边 / 结构节点」五组开关裁剪，
/// 与 GB/T 985.1（坡口系列）、GB/T 151（管板节点）、NB/T 11025（补强圈与通气孔）、
/// HG/T 20678（衬里翻边）、HG/T 20583（结构节点）分组一一对应。
#[must_use]
pub fn filter_details_by_library(
    details: &[WeldingDetailKind],
    lib: &WeldNodeLibraryOptions,
) -> Vec<WeldingDetailKind> {
    // 总开关关闭：仅保留模型自动挂接的最小集（对接坡口 + 接管节点 + 接地板）
    if !lib.enabled {
        return details
            .iter()
            .copied()
            .filter(|kind| {
                matches!(
                    *kind,
                    WeldingDetailKind::AbButtWeld
                        | WeldingDetailKind::NozzleShellWeld { .. }
                        | WeldingDetailKind::GroundingLug
                )
            })
            .collect();
    }
    details
        .iter()
        .copied()
        .filter(|kind| match *kind {
            WeldingDetailKind::AbButtWeld | WeldingDetailKind::UnequalThicknessTaperWeld => {
                lib.groove_series
            }
            WeldingDetailKind::TubesheetShellTubeWeld | WeldingDetailKind::UtubeBendZoneDetail => {
                lib.tubesheet_grooves
            }
            WeldingDetailKind::NozzleShellWeld { has_repad } => !has_repad || lib.repad_vent_hole,
            WeldingDetailKind::LiningFlangeFlare { .. } => lib.lining_flare,
            _ => lib.structure_nodes,
        })
        .collect()
}

/// 在图纸指定矩形基点 `(origin_x, origin_y)` 处排布标准焊接节点与接地板详图区
///
/// 每行最多排 3 张详图卡，超过 3 张时自动向上生长多行，保证水平总宽不溢出；
/// 自动标注 `I处放大`、`II处放大`... 与主视图局部放大索引圈一一对应；
/// 焊缝类卡挂 GB/T 324 焊接符号、管板/U 型管断面卡挂 A-A 剖切符号、
/// 法兰密封面与管板加工面卡挂 GB/T 131 粗糙度符号（评审 P2-1：符号库端到端挂图）；
/// 返回详图区占用的水平总宽度（模型空间 mm）。
pub fn draw_standard_welding_details(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    origin_x: f64,
    origin_y: f64,
    scale: f64,
    text_h: f64,
    lib: Option<&WeldNodeLibraryOptions>,
) -> f64 {
    let all_details = select_welding_details_for_doc(doc);
    let details = match lib {
        Some(l) => filter_details_by_library(&all_details, l),
        None => all_details,
    };
    let params = extract_welding_detail_params(doc);
    let card_w = 52.0 * scale;
    let card_h = 34.0 * scale;
    let gap_x = 6.0 * scale;
    let gap_y = 4.0 * scale;
    let max_cols = 3_usize;

    for (idx, kind) in details.iter().enumerate() {
        let col = idx % max_cols;
        let row = idx / max_cols;
        let x = origin_x + (col as f64) * (card_w + gap_x);
        let y = origin_y + (row as f64) * (card_h + gap_y);
        let tag = roman_detail_index(idx);
        // 每张详图卡左上角标注罗马数字放大索引，与主视图局部放大圈严格联动
        sheet.add_text(
            "PV_DIM",
            x + 1.5 * scale,
            y + card_h - 2.6 * scale,
            text_h * 0.72,
            0.0,
            TextAlign::Left,
            format!("{tag}处放大"),
        );
        match *kind {
            WeldingDetailKind::AbButtWeld => {
                draw_ab_butt_weld_detail(sheet, x, y, card_w, card_h, &params, scale, text_h);
            }
            WeldingDetailKind::NozzleShellWeld { has_repad } => {
                draw_nozzle_weld_detail(
                    sheet, x, y, card_w, card_h, has_repad, &params, scale, text_h,
                );
            }
            WeldingDetailKind::GroundingLug => {
                draw_grounding_lug_detail(sheet, x, y, card_w, card_h, scale, text_h);
            }
            WeldingDetailKind::SkirtHeadLapWeld => {
                draw_skirt_head_lap_detail(sheet, x, y, card_w, card_h, scale, text_h);
            }
            WeldingDetailKind::TubesheetShellTubeWeld => {
                draw_tubesheet_weld_detail(sheet, x, y, card_w, card_h, &params, scale, text_h);
            }
            WeldingDetailKind::LiningFlangeFlare {
                glass_flake_no_vent,
                has_vent_hole,
            } => {
                draw_lining_flare_detail(
                    sheet,
                    x,
                    y,
                    card_w,
                    card_h,
                    glass_flake_no_vent,
                    has_vent_hole,
                    scale,
                    text_h,
                );
            }
            WeldingDetailKind::StiffeningRingIntermittentWeld => {
                draw_stiffening_ring_weld_detail(sheet, x, y, card_w, card_h, scale, text_h);
            }
            WeldingDetailKind::SaddleShellWeld => {
                draw_saddle_shell_weld_detail(sheet, x, y, card_w, card_h, scale, text_h);
            }
            WeldingDetailKind::EarOrLegSupportWeld => {
                draw_ear_or_leg_support_weld_detail(sheet, x, y, card_w, card_h, scale, text_h);
            }
            WeldingDetailKind::HalfPipeCoilOrJacketWeld => {
                draw_half_pipe_coil_weld_detail(sheet, x, y, card_w, card_h, scale, text_h);
            }
            WeldingDetailKind::LiftingLugWeld => {
                draw_lifting_lug_weld_detail(sheet, x, y, card_w, card_h, scale, text_h);
            }
            WeldingDetailKind::ManholeOrEquipmentFlangeSeal => {
                draw_manhole_flange_seal_detail(sheet, x, y, card_w, card_h, scale, text_h);
            }
            WeldingDetailKind::UnequalThicknessTaperWeld => {
                draw_unequal_thickness_taper_detail(
                    sheet, x, y, card_w, card_h, &params, scale, text_h,
                );
            }
            WeldingDetailKind::SupportAnchorBoltProjection => {
                draw_support_anchor_bolt_projection_detail(
                    sheet, x, y, card_w, card_h, scale, text_h,
                );
            }
            WeldingDetailKind::ManholeDavitAssemblyDetail => {
                draw_manhole_davit_assembly_detail(
                    sheet, x, y, card_w, card_h, &params, scale, text_h,
                );
            }
            WeldingDetailKind::UtubeBendZoneDetail => {
                draw_utube_bend_zone_detail(sheet, x, y, card_w, card_h, &params, scale, text_h);
            }
            WeldingDetailKind::NptThreadedBossAndGroundBolt => {
                draw_npt_boss_and_ground_bolt_detail(sheet, x, y, card_w, card_h, scale, text_h);
            }
        }

        // 评审 P2-1：符号库端到端挂图——焊缝类卡挂 GB/T 324 焊接符号
        let weld_sym = match *kind {
            WeldingDetailKind::AbButtWeld => {
                // 与卡内坡口逻辑一致：δ>16mm 双面 X 型，否则单面 V 型（GB/T 985.1-2008）
                Some(if params.shell_thickness_mm > 16.0 {
                    WeldBasicSymbol::GrooveDoubleV
                } else {
                    WeldBasicSymbol::GrooveV
                })
            }
            WeldingDetailKind::UnequalThicknessTaperWeld => Some(WeldBasicSymbol::GrooveBevel),
            WeldingDetailKind::NozzleShellWeld { .. }
            | WeldingDetailKind::SkirtHeadLapWeld
            | WeldingDetailKind::StiffeningRingIntermittentWeld
            | WeldingDetailKind::SaddleShellWeld
            | WeldingDetailKind::EarOrLegSupportWeld
            | WeldingDetailKind::HalfPipeCoilOrJacketWeld
            | WeldingDetailKind::LiftingLugWeld => Some(WeldBasicSymbol::Fillet),
            _ => None,
        };
        if let Some(basic) = weld_sym {
            draw_weld_symbol(
                sheet,
                x + card_w * 0.55,
                y + 4.5 * scale,
                text_h * 0.62,
                basic,
                Some("GB/T 324"),
            );
        }
        // 管板 / U 型管断面卡：GB/T 4458.1 A-A 剖切符号
        if matches!(
            *kind,
            WeldingDetailKind::TubesheetShellTubeWeld | WeldingDetailKind::UtubeBendZoneDetail
        ) {
            draw_section_symbol(
                sheet,
                x + card_w * 0.20,
                y + card_h - 6.8 * scale,
                x + card_w * 0.80,
                y + card_h - 6.8 * scale,
                "A-A",
                text_h * 0.55,
            );
        }
        // 机加工面（法兰密封面 / 管板加工面）：GB/T 131 表面粗糙度符号
        // HG/T 20592 突面密封面 Ra3.2 为常规要求（TODO(溯源): 逐 DN 复核 Ra 档位上限）
        if matches!(
            *kind,
            WeldingDetailKind::ManholeOrEquipmentFlangeSeal
                | WeldingDetailKind::TubesheetShellTubeWeld
        ) {
            draw_roughness_symbol(
                sheet,
                x + card_w * 0.66,
                y + card_h * 0.42,
                text_h * 0.62,
                Some("Ra3.2"),
            );
        }
    }

    let used_cols = details.len().min(max_cols).max(1) as f64;
    card_w * used_cols + gap_x * (used_cols - 1.0)
}

#[allow(clippy::too_many_arguments)]
fn draw_ab_butt_weld_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    params: &WeldingDetailParams,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let plate_y0 = y + 10.0 * scale;
    let plate_t = 9.0 * scale;
    let plate_y1 = plate_y0 + plate_t;
    let root_gap = 1.2 * scale;
    let root_face = 2.0 * scale;
    let bevel_w = 4.2 * scale;
    let half_span = 18.0 * scale;
    // GB/T 985.1-2008：名义壁厚 δ > 16mm 自动切换为双面 X 型坡口，δ <= 16mm 采用单面 V 型坡口
    let is_double_x = params.shell_thickness_mm > 16.0;

    if is_double_x {
        let mid_y = plate_y0 + plate_t * 0.5;
        let half_rf = root_face * 0.5;
        let x_bevel = bevel_w * 0.72;
        // 左侧钢板 X 型双面坡口
        sheet.add_polyline(
            "PV_OUTLINE",
            vec![
                (cx - half_span, plate_y0),
                (cx - root_gap - x_bevel, plate_y0),
                (cx - root_gap, mid_y - half_rf),
                (cx - root_gap, mid_y + half_rf),
                (cx - root_gap - x_bevel, plate_y1),
                (cx - half_span, plate_y1),
                (cx - half_span, plate_y0),
            ],
            false,
        );
        // 右侧钢板 X 型双面坡口
        sheet.add_polyline(
            "PV_OUTLINE",
            vec![
                (cx + half_span, plate_y0),
                (cx + root_gap + x_bevel, plate_y0),
                (cx + root_gap, mid_y - half_rf),
                (cx + root_gap, mid_y + half_rf),
                (cx + root_gap + x_bevel, plate_y1),
                (cx + half_span, plate_y1),
                (cx + half_span, plate_y0),
            ],
            false,
        );
        sheet.add_arc(
            "PV_WELD",
            cx,
            plate_y1 - 1.6 * scale,
            x_bevel + root_gap + 1.2 * scale,
            28.0,
            152.0,
        );
        sheet.add_arc(
            "PV_WELD",
            cx,
            plate_y0 + 1.6 * scale,
            x_bevel + root_gap + 1.2 * scale,
            208.0,
            332.0,
        );
    } else {
        // 左侧钢板单面 V 型坡口
        sheet.add_polyline(
            "PV_OUTLINE",
            vec![
                (cx - half_span, plate_y0),
                (cx - root_gap, plate_y0),
                (cx - root_gap, plate_y0 + root_face),
                (cx - root_gap - bevel_w, plate_y1),
                (cx - half_span, plate_y1),
                (cx - half_span, plate_y0),
            ],
            false,
        );
        // 右侧钢板单面 V 型坡口
        sheet.add_polyline(
            "PV_OUTLINE",
            vec![
                (cx + half_span, plate_y0),
                (cx + root_gap, plate_y0),
                (cx + root_gap, plate_y0 + root_face),
                (cx + root_gap + bevel_w, plate_y1),
                (cx + half_span, plate_y1),
                (cx + half_span, plate_y0),
            ],
            false,
        );
        // 焊缝盖面与背面清根封底轮廓
        sheet.add_arc(
            "PV_WELD",
            cx,
            plate_y1 - 2.0 * scale,
            bevel_w + root_gap + 1.4 * scale,
            28.0,
            152.0,
        );
        sheet.add_arc(
            "PV_WELD",
            cx,
            plate_y0 + 1.0 * scale,
            root_gap + 1.8 * scale,
            210.0,
            330.0,
        );
    }

    // 中心线与 45° 截面剖面线
    sheet.add_line(
        "PV_CENTER",
        cx,
        plate_y0 - 3.5 * scale,
        cx,
        plate_y1 + 5.0 * scale,
    );
    for step in 0..4 {
        let d = (step as f64) * 3.0 * scale;
        sheet.add_line(
            "PV_HATCH",
            cx - half_span + 1.5 * scale + d,
            plate_y0,
            cx - half_span + 1.5 * scale + d + 4.0 * scale,
            plate_y1,
        );
        sheet.add_line(
            "PV_HATCH",
            cx + root_gap + bevel_w + 1.0 * scale + d,
            plate_y0,
            cx + root_gap + bevel_w + 1.0 * scale + d + 4.0 * scale,
            plate_y1,
        );
    }

    let bevel_lbl = if is_double_x {
        format!("X型双面60°±5° δ={:.0} 钝边2±1", params.shell_thickness_mm)
    } else {
        format!("V型单面60°±5° δ={:.0} 钝边2±1", params.shell_thickness_mm)
    };
    sheet.add_text(
        "PV_TEXT",
        cx,
        plate_y1 + 6.2 * scale,
        text_h * 0.64,
        0.0,
        TextAlign::Center,
        bevel_lbl,
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.78,
        0.0,
        TextAlign::Center,
        "A、B类焊缝详图(不按比例)",
    );
    let _ = h;
}

#[allow(clippy::too_many_arguments)]
fn draw_nozzle_weld_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    has_repad: bool,
    params: &WeldingDetailParams,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let shell_y0 = y + 10.0 * scale;
    let shell_t = 7.0 * scale;
    let shell_y1 = shell_y0 + shell_t;
    let pipe_r = 5.5 * scale;
    let pipe_t = 2.6 * scale;
    let pipe_top = shell_y1 + 11.5 * scale;

    // 壳体左右截面
    let span = 20.0 * scale;
    sheet.add_rect("PV_OUTLINE", cx - span, shell_y0, span - pipe_r, shell_t);
    sheet.add_rect("PV_OUTLINE", cx + pipe_r, shell_y0, span - pipe_r, shell_t);
    // 接管管壁（插入全焊透）
    sheet.add_rect(
        "PV_OUTLINE",
        cx - pipe_r,
        shell_y0,
        pipe_t,
        pipe_top - shell_y0,
    );
    sheet.add_rect(
        "PV_OUTLINE",
        cx + pipe_r - pipe_t,
        shell_y0,
        pipe_t,
        pipe_top - shell_y0,
    );
    // 接管中心线
    sheet.add_line(
        "PV_CENTER",
        cx,
        shell_y0 - 3.0 * scale,
        cx,
        pipe_top + 2.5 * scale,
    );

    // 内外角焊缝三角坡口示意
    let leg = 2.8 * scale;
    for side in [-1.0_f64, 1.0_f64] {
        let px = cx + side * pipe_r;
        sheet.add_polyline(
            "PV_WELD",
            vec![
                (px, shell_y1),
                (px + side * leg, shell_y1),
                (px, shell_y1 + leg),
            ],
            true,
        );
        sheet.add_polyline(
            "PV_WELD",
            vec![
                (px, shell_y0),
                (px + side * leg, shell_y0),
                (px, shell_y0 - leg * 0.7),
            ],
            true,
        );
    }

    if has_repad {
        let pad_w = 7.0 * scale;
        let pad_t = 3.2 * scale;
        sheet.add_rect("PV_OUTLINE", cx - pipe_r - pad_w, shell_y1, pad_w, pad_t);
        sheet.add_rect("PV_OUTLINE", cx + pipe_r, shell_y1, pad_w, pad_t);
        sheet.add_text(
            "PV_TEXT",
            cx + pipe_r + pad_w * 0.5,
            shell_y1 + pad_t + 2.2 * scale,
            text_h * 0.58,
            0.0,
            TextAlign::Center,
            "M10信号孔",
        );
    }
    sheet.add_text(
        "PV_TEXT",
        cx - pipe_r - 5.0 * scale,
        shell_y1 + 5.2 * scale,
        text_h * 0.58,
        0.0,
        TextAlign::Center,
        format!(
            "K={:.0} δ={:.0}",
            params.fillet_leg_k_mm, params.shell_thickness_mm
        ),
    );

    let title = if has_repad {
        "带补强圈接管焊接详图(不按比例)"
    } else {
        "接管与壳体焊接详图(不按比例)"
    };
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.76,
        0.0,
        TextAlign::Center,
        title,
    );
    let _ = h;
}

#[allow(clippy::too_many_arguments)]
fn draw_grounding_lug_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let lug_w = 24.0 * scale;
    let lug_h = 11.0 * scale;
    let lx = cx - lug_w * 0.5;
    let ly = y + 12.0 * scale;

    sheet.add_rect("PV_OUTLINE", lx, ly, lug_w, lug_h);
    let hole_x = lx + lug_w * 0.72;
    let hole_y = ly + lug_h * 0.5;
    let hole_r = 2.0 * scale;
    sheet.add_circle("PV_OUTLINE", hole_x, hole_y, hole_r);
    sheet.add_line(
        "PV_CENTER",
        hole_x - 3.8 * scale,
        hole_y,
        hole_x + 3.8 * scale,
        hole_y,
    );
    sheet.add_line(
        "PV_CENTER",
        hole_x,
        hole_y - 3.8 * scale,
        hole_x,
        hole_y + 3.8 * scale,
    );

    sheet.add_text(
        "PV_TEXT",
        cx,
        ly + lug_h + 2.5 * scale,
        text_h * 0.66,
        0.0,
        TextAlign::Center,
        "110×50 δ=10  孔Φ12 (S30408)",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.76,
        0.0,
        TextAlign::Center,
        "接地板尺寸示意图(不按比例)",
    );
    let _ = h;
}

/// 详图 4：裙座与下封头搭接焊缝节点（NB/T 47041-2014 / HG/T 20583-2020）
#[allow(clippy::too_many_arguments)]
fn draw_skirt_head_lap_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let base_y = y + 9.5 * scale;
    let skirt_x = cx - 4.0 * scale;
    let skirt_t = 3.6 * scale;
    let skirt_h = 15.0 * scale;

    // 裙座筒体截面（竖直向上至封头切线）
    sheet.add_rect("PV_OUTLINE", skirt_x, base_y, skirt_t, skirt_h);
    // 下封头外廓弧段 + 内廓弧段示意（向左上平滑过渡）
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (skirt_x - 10.0 * scale, base_y + 11.0 * scale),
            (skirt_x - 2.0 * scale, base_y + 14.5 * scale),
            (skirt_x, base_y + skirt_h + 3.5 * scale),
        ],
        false,
    );
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (skirt_x - 10.0 * scale, base_y + 7.5 * scale),
            (skirt_x - 2.5 * scale, base_y + 10.8 * scale),
            (skirt_x + skirt_t, base_y + skirt_h + 3.5 * scale),
        ],
        false,
    );
    // 搭接连续角焊缝（焊脚 K=δs，圆滑过渡）
    let weld_leg = 3.2 * scale;
    sheet.add_polyline(
        "PV_WELD",
        vec![
            (skirt_x, base_y + skirt_h),
            (skirt_x - weld_leg, base_y + skirt_h - 1.2 * scale),
            (skirt_x, base_y + skirt_h + weld_leg),
        ],
        true,
    );
    sheet.add_text(
        "PV_TEXT",
        cx + 4.0 * scale,
        base_y + skirt_h + 1.5 * scale,
        text_h * 0.62,
        0.0,
        TextAlign::Left,
        "连续角焊圆滑过渡",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.74,
        0.0,
        TextAlign::Center,
        "裙座与下封头搭接焊缝(NB/T 47041)",
    );
    let _ = h;
}

/// 详图 5：管板与壳体/换热管胀焊节点（GB/T 151-2014）
#[allow(clippy::too_many_arguments)]
fn draw_tubesheet_weld_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    params: &WeldingDetailParams,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let ts_x = cx - 4.0 * scale;
    let ts_y = y + 9.5 * scale;
    let ts_w = 8.0 * scale;
    let ts_h = 18.0 * scale;

    // 管板截面（含一根换热管孔穿透）
    sheet.add_rect("PV_OUTLINE", ts_x, ts_y, ts_w, 6.0 * scale);
    sheet.add_rect("PV_OUTLINE", ts_x, ts_y + 10.5 * scale, ts_w, 7.5 * scale);
    // 换热管（向左伸出管板端面 3mm，向右进入壳程）
    let tube_y0 = ts_y + 6.0 * scale;
    let tube_h = 4.5 * scale;
    sheet.add_rect(
        "PV_OUTLINE",
        ts_x - 2.5 * scale,
        tube_y0,
        ts_w + 15.0 * scale,
        1.1 * scale,
    );
    sheet.add_rect(
        "PV_OUTLINE",
        ts_x - 2.5 * scale,
        tube_y0 + tube_h - 1.1 * scale,
        ts_w + 15.0 * scale,
        1.1 * scale,
    );
    // 管头强度焊角焊缝示意
    let leg = 1.8 * scale;
    sheet.add_polyline(
        "PV_WELD",
        vec![
            (ts_x, tube_y0),
            (ts_x - leg, tube_y0),
            (ts_x, tube_y0 - leg),
        ],
        true,
    );
    sheet.add_polyline(
        "PV_WELD",
        vec![
            (ts_x, tube_y0 + tube_h),
            (ts_x - leg, tube_y0 + tube_h),
            (ts_x, tube_y0 + tube_h + leg),
        ],
        true,
    );
    // 壳体与管板顶部对接全焊透示意
    sheet.add_rect(
        "PV_OUTLINE",
        ts_x + ts_w,
        ts_y + ts_h - 3.0 * scale,
        12.5 * scale,
        3.0 * scale,
    );

    sheet.add_text(
        "PV_TEXT",
        cx,
        ts_y + ts_h + 2.2 * scale,
        text_h * 0.58,
        0.0,
        TextAlign::Center,
        format!(
            "δ管板={:.0} 伸出3mm 强度焊+贴胀",
            params.tubesheet_thickness_mm
        ),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.74,
        0.0,
        TextAlign::Center,
        "管板与换热管胀焊节点(GB/T 151)",
    );
    let _ = h;
}

/// 详图 6：特种防腐衬里法兰翻边与信号孔节点（HG/T 20678-2023）
#[allow(clippy::too_many_arguments)]
fn draw_lining_flare_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    glass_flake_no_vent: bool,
    has_vent_hole: bool,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let flg_y = y + 19.0 * scale;
    let pipe_r = 6.0 * scale;
    let flg_r = 16.0 * scale;
    let flg_t = 4.2 * scale;
    let lining_t = 1.6 * scale;

    // 钢制法兰盘 + 接管段
    sheet.add_rect("PV_OUTLINE", cx - flg_r, flg_y, flg_r - pipe_r, flg_t);
    sheet.add_rect("PV_OUTLINE", cx + pipe_r, flg_y, flg_r - pipe_r, flg_t);
    sheet.add_rect(
        "PV_OUTLINE",
        cx - pipe_r - 2.4 * scale,
        y + 10.0 * scale,
        2.4 * scale,
        flg_y - (y + 10.0 * scale),
    );
    sheet.add_rect(
        "PV_OUTLINE",
        cx + pipe_r,
        y + 10.0 * scale,
        2.4 * scale,
        flg_y - (y + 10.0 * scale),
    );

    // 衬里层内壁 + 翻边压覆密封面（用 PV_WELD 图层高亮）
    for side in [-1.0_f64, 1.0_f64] {
        sheet.add_polyline(
            "PV_WELD",
            vec![
                (cx + side * (pipe_r - lining_t), y + 10.0 * scale),
                (cx + side * (pipe_r - lining_t), flg_y + flg_t + lining_t),
                (cx + side * (flg_r - 3.0 * scale), flg_y + flg_t + lining_t),
                (cx + side * (flg_r - 3.0 * scale), flg_y + flg_t),
                (cx + side * pipe_r, flg_y + flg_t),
                (cx + side * pipe_r, y + 10.0 * scale),
            ],
            false,
        );
    }

    let note = if glass_flake_no_vent {
        "玻璃鳞片严禁开信号孔"
    } else if has_vent_hole {
        "翻边压覆RF面 + Φ6信号孔"
    } else {
        "翻边压覆RF密封面"
    };
    sheet.add_text(
        "PV_TEXT",
        cx,
        flg_y + flg_t + 3.6 * scale,
        text_h * 0.62,
        0.0,
        TextAlign::Center,
        note,
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.74,
        0.0,
        TextAlign::Center,
        "衬里法兰翻边节点(HG/T 20678)",
    );
    let _ = h;
}

/// 详图 7：外压加强圈双侧交错间断焊节点（GB/T 150.3-2024 / HG/T 20583-2020）
#[allow(clippy::too_many_arguments)]
fn draw_stiffening_ring_weld_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let shell_y = y + 10.0 * scale;
    let shell_t = 5.0 * scale;
    let span = 18.0 * scale;

    // 壳体截面
    sheet.add_rect("PV_OUTLINE", cx - span, shell_y, span * 2.0, shell_t);
    // 扁钢/角钢加强圈截面
    let ring_w = 3.2 * scale;
    let ring_h = 11.5 * scale;
    sheet.add_rect(
        "PV_OUTLINE",
        cx - ring_w * 0.5,
        shell_y + shell_t,
        ring_w,
        ring_h,
    );
    // 双侧交错间断角焊缝
    let leg = 2.4 * scale;
    sheet.add_polyline(
        "PV_WELD",
        vec![
            (cx - ring_w * 0.5, shell_y + shell_t),
            (cx - ring_w * 0.5 - leg, shell_y + shell_t),
            (cx - ring_w * 0.5, shell_y + shell_t + leg),
        ],
        true,
    );
    sheet.add_polyline(
        "PV_WELD",
        vec![
            (cx + ring_w * 0.5, shell_y + shell_t),
            (cx + ring_w * 0.5 + leg, shell_y + shell_t),
            (cx + ring_w * 0.5, shell_y + shell_t + leg),
        ],
        true,
    );

    sheet.add_text(
        "PV_TEXT",
        cx,
        shell_y + shell_t + ring_h + 2.2 * scale,
        text_h * 0.62,
        0.0,
        TextAlign::Center,
        "双侧交错间断焊 焊长≥50 间距≤8δ",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.74,
        0.0,
        TextAlign::Center,
        "加强圈间断焊节点(GB/T 150.3)",
    );
    let _ = h;
}

/// 详图 8：卧式鞍座垫板与筒体连续角焊缝及试漏孔节点（NB/T 47065.1-2018）
#[allow(clippy::too_many_arguments)]
fn draw_saddle_shell_weld_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let pad_y = y + 14.0 * scale;
    let pad_t = 3.2 * scale;
    let shell_t = 5.0 * scale;
    let span = 18.0 * scale;
    let pad_w = 13.0 * scale;

    // 筒体壁板截面（上方）
    sheet.add_rect("PV_OUTLINE", cx - span, pad_y + pad_t, span * 2.0, shell_t);
    // 鞍座弧形垫板截面（紧贴筒体下方）
    sheet.add_rect("PV_OUTLINE", cx - pad_w, pad_y, pad_w * 2.0, pad_t);
    // 鞍座腹板截面（竖直向下）
    let web_w = 3.2 * scale;
    sheet.add_rect(
        "PV_OUTLINE",
        cx - web_w * 0.5,
        y + 8.0 * scale,
        web_w,
        pad_y - (y + 8.0 * scale),
    );
    // 垫板周边连续角焊缝 + 腹板双侧角焊缝
    let leg = 2.2 * scale;
    for side in [-1.0_f64, 1.0_f64] {
        let px = cx + side * pad_w;
        sheet.add_polyline(
            "PV_WELD",
            vec![
                (px, pad_y + pad_t),
                (px + side * leg, pad_y + pad_t),
                (px, pad_y + pad_t - leg),
            ],
            true,
        );
        let wx = cx + side * (web_w * 0.5);
        sheet.add_polyline(
            "PV_WELD",
            vec![(wx, pad_y), (wx + side * leg, pad_y), (wx, pad_y - leg)],
            true,
        );
    }

    sheet.add_text(
        "PV_TEXT",
        cx,
        pad_y + pad_t + shell_t + 2.2 * scale,
        text_h * 0.60,
        0.0,
        TextAlign::Center,
        "垫板连续角焊 + M10试漏孔",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.72,
        0.0,
        TextAlign::Center,
        "鞍座垫板焊接节点(NB/T 47065.1)",
    );
    let _ = h;
}

/// 详图 9：立式耳座/支腿垫板与壳体连续角焊缝节点（NB/T 47065.2~4-2018）
#[allow(clippy::too_many_arguments)]
fn draw_ear_or_leg_support_weld_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let shell_x = cx - 10.0 * scale;
    let shell_t = 4.2 * scale;
    let pad_t = 2.8 * scale;
    let base_y = y + 9.0 * scale;
    let body_h = 16.5 * scale;

    // 立式壳体壁板（左侧竖直）
    sheet.add_rect("PV_OUTLINE", shell_x, base_y, shell_t, body_h);
    // 补强垫板（紧贴壳体外壁）
    let pad_x = shell_x + shell_t;
    sheet.add_rect(
        "PV_OUTLINE",
        pad_x,
        base_y + 2.5 * scale,
        pad_t,
        body_h - 5.0 * scale,
    );
    // 耳座/支腿底板与筋板
    let lug_x = pad_x + pad_t;
    let lug_w = 12.0 * scale;
    sheet.add_rect(
        "PV_OUTLINE",
        lug_x,
        base_y + 4.0 * scale,
        lug_w,
        2.8 * scale,
    );
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (lug_x, base_y + 6.8 * scale),
            (lug_x + lug_w * 0.85, base_y + 6.8 * scale),
            (lug_x, base_y + 13.5 * scale),
        ],
        true,
    );
    // 垫板周边连续角焊缝
    let leg = 2.0 * scale;
    sheet.add_polyline(
        "PV_WELD",
        vec![
            (pad_x, base_y + body_h - 2.5 * scale),
            (pad_x + leg, base_y + body_h - 2.5 * scale),
            (pad_x, base_y + body_h - 2.5 * scale + leg),
        ],
        true,
    );
    sheet.add_polyline(
        "PV_WELD",
        vec![
            (pad_x, base_y + 2.5 * scale),
            (pad_x + leg, base_y + 2.5 * scale),
            (pad_x, base_y + 2.5 * scale - leg),
        ],
        true,
    );

    sheet.add_text(
        "PV_TEXT",
        cx + 2.0 * scale,
        base_y + body_h + 1.8 * scale,
        text_h * 0.60,
        0.0,
        TextAlign::Center,
        "垫板连续角焊 焊脚K=0.7δp",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.72,
        0.0,
        TextAlign::Center,
        "耳座/支腿垫板节点(NB/T 47065)",
    );
    let _ = h;
}

/// 详图 10：外半管盘管/夹套与筒体焊接节点（HG/T 20582-2020）
#[allow(clippy::too_many_arguments)]
fn draw_half_pipe_coil_weld_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let shell_y = y + 10.0 * scale;
    let shell_t = 4.8 * scale;
    let span = 18.0 * scale;
    let coil_r = 7.5 * scale;
    let coil_t = 2.0 * scale;

    // 内筒体壁板截面
    sheet.add_rect("PV_OUTLINE", cx - span, shell_y, span * 2.0, shell_t);
    // 半管外壁弧与内壁弧
    let arc_cy = shell_y + shell_t;
    sheet.add_arc("PV_OUTLINE", cx, arc_cy, coil_r, 0.0, 180.0);
    sheet.add_arc("PV_OUTLINE", cx, arc_cy, coil_r - coil_t, 0.0, 180.0);
    // 两侧连续角焊缝
    let leg = 2.2 * scale;
    for side in [-1.0_f64, 1.0_f64] {
        let wx = cx + side * coil_r;
        sheet.add_polyline(
            "PV_WELD",
            vec![(wx, arc_cy), (wx + side * leg, arc_cy), (wx, arc_cy + leg)],
            true,
        );
    }

    sheet.add_text(
        "PV_TEXT",
        cx,
        arc_cy + coil_r + 2.2 * scale,
        text_h * 0.60,
        0.0,
        TextAlign::Center,
        "全焊透连续角焊 100%PT/MT",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.72,
        0.0,
        TextAlign::Center,
        "外半管/夹套焊接节点(HG/T 20582)",
    );
    let _ = h;
}

/// 详图 11：吊耳垫板与壳体连续角焊缝节点（HG/T 21574-2018）
#[allow(clippy::too_many_arguments)]
fn draw_lifting_lug_weld_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let shell_y = y + 9.5 * scale;
    let shell_t = 4.2 * scale;
    let pad_t = 2.6 * scale;
    let span = 18.0 * scale;
    let pad_w = 10.0 * scale;

    // 壳体与吊耳补强垫板
    sheet.add_rect("PV_OUTLINE", cx - span, shell_y, span * 2.0, shell_t);
    sheet.add_rect(
        "PV_OUTLINE",
        cx - pad_w,
        shell_y + shell_t,
        pad_w * 2.0,
        pad_t,
    );
    // 吊耳主体板 + 吊装销孔
    let lug_w = 7.6 * scale;
    let lug_h = 9.2 * scale;
    let lug_y = shell_y + shell_t + pad_t;
    sheet.add_rect("PV_OUTLINE", cx - lug_w * 0.5, lug_y, lug_w, lug_h);
    sheet.add_circle("PV_OUTLINE", cx, lug_y + lug_h * 0.58, 2.0 * scale);
    // 吊耳与垫板双侧全焊透角焊缝
    let leg = 2.0 * scale;
    for side in [-1.0_f64, 1.0_f64] {
        let lx = cx + side * (lug_w * 0.5);
        sheet.add_polyline(
            "PV_WELD",
            vec![(lx, lug_y), (lx + side * leg, lug_y), (lx, lug_y + leg)],
            true,
        );
    }

    sheet.add_text(
        "PV_TEXT",
        cx,
        lug_y + lug_h + 2.0 * scale,
        text_h * 0.60,
        0.0,
        TextAlign::Center,
        "吊耳焊缝100%MT/PT I级合格",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.72,
        0.0,
        TextAlign::Center,
        "吊耳垫板焊接节点(HG/T 21574)",
    );
    let _ = h;
}

/// 详图 12：人孔/设备法兰密封面与螺栓紧固节点（HG/T 21515 / NB/T 47020-2012）
#[allow(clippy::too_many_arguments)]
fn draw_manhole_flange_seal_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let mid_y = y + 17.5 * scale;
    let flg_w = 15.0 * scale;
    let flg_t = 4.2 * scale;
    let gasket_t = 1.4 * scale;

    // 上下对焊法兰盘截面
    sheet.add_rect(
        "PV_OUTLINE",
        cx - flg_w,
        mid_y + gasket_t * 0.5,
        flg_w * 2.0,
        flg_t,
    );
    sheet.add_rect(
        "PV_OUTLINE",
        cx - flg_w,
        mid_y - gasket_t * 0.5 - flg_t,
        flg_w * 2.0,
        flg_t,
    );
    // 密封垫片（用 PV_WELD 高亮）
    sheet.add_rect(
        "PV_WELD",
        cx - flg_w * 0.65,
        mid_y - gasket_t * 0.5,
        flg_w * 1.3,
        gasket_t,
    );
    // 两侧双头螺柱中心线与螺母示意
    for side in [-1.0_f64, 1.0_f64] {
        let bx = cx + side * (flg_w * 0.78);
        sheet.add_line(
            "PV_CENTER",
            bx,
            mid_y - flg_t - 4.0 * scale,
            bx,
            mid_y + flg_t + 4.0 * scale,
        );
        sheet.add_rect(
            "PV_OUTLINE",
            bx - 1.6 * scale,
            mid_y + gasket_t * 0.5 + flg_t,
            3.2 * scale,
            2.0 * scale,
        );
        sheet.add_rect(
            "PV_OUTLINE",
            bx - 1.6 * scale,
            mid_y - gasket_t * 0.5 - flg_t - 2.0 * scale,
            3.2 * scale,
            2.0 * scale,
        );
    }

    sheet.add_text(
        "PV_TEXT",
        cx,
        mid_y + flg_t + 4.6 * scale,
        text_h * 0.60,
        0.0,
        TextAlign::Center,
        "对角分次均匀拧紧 螺柱外露2~3扣",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.72,
        0.0,
        TextAlign::Center,
        "法兰密封紧固节点(NB/T 47020)",
    );
    let _ = h;
}

/// 详图 13：不等厚受压元件 1:3 锥形削薄与双面焊坡口节点（GB/T 150.4-2024 / GB/T 25198-2023）
#[allow(clippy::too_many_arguments)]
fn draw_unequal_thickness_taper_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    params: &WeldingDetailParams,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let y0 = y + 10.5 * scale;
    let thin_t = 5.5 * scale;
    let thick_t = 10.0 * scale;
    let span = 19.0 * scale;
    let root_gap = 1.0 * scale;
    let taper_l = 10.5 * scale;

    // 左侧薄板
    sheet.add_rect("PV_OUTLINE", cx - span, y0, span - root_gap, thin_t);
    // 右侧厚板带 1:3 锥形削薄过渡至等厚
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (cx + root_gap, y0),
            (cx + span, y0),
            (cx + span, y0 + thick_t),
            (cx + root_gap + taper_l, y0 + thick_t),
            (cx + root_gap, y0 + thin_t),
            (cx + root_gap, y0),
        ],
        false,
    );
    // 双面 V/X 型对接焊缝示意
    sheet.add_arc(
        "PV_WELD",
        cx,
        y0 + thin_t - 0.8 * scale,
        2.6 * scale,
        20.0,
        160.0,
    );
    sheet.add_arc("PV_WELD", cx, y0 + 0.8 * scale, 2.2 * scale, 200.0, 340.0);
    sheet.add_line(
        "PV_CENTER",
        cx,
        y0 - 3.0 * scale,
        cx,
        y0 + thick_t + 2.5 * scale,
    );

    let taper_note = match params.unequal_pair_mm {
        Some((thin, thick)) => format!("δ1={thin:.0}→δ2={thick:.0} 削薄<=1:3"),
        None => "削薄斜度<=1:3  双面全焊透".to_string(),
    };
    sheet.add_text(
        "PV_TEXT",
        cx,
        y0 + thick_t + 3.2 * scale,
        text_h * 0.60,
        0.0,
        TextAlign::Center,
        taper_note,
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.72,
        0.0,
        TextAlign::Center,
        "不等厚削薄对接节点(GB/T 25198)",
    );
    let _ = h;
}

/// 详图 14：支座地脚螺栓孔定位投影详图（固定圆孔 + 滑动长圆孔，NB/T 47065.1~3-2018）
#[allow(clippy::too_many_arguments)]
fn draw_support_anchor_bolt_projection_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let plate_w = 34.0 * scale;
    let plate_h = 11.0 * scale;
    let px = cx - plate_w * 0.5;
    let py = y + 11.5 * scale;
    let mid_y = py + plate_h * 0.5;

    // 支座底板平面投影
    sheet.add_rect("PV_OUTLINE", px, py, plate_w, plate_h);
    sheet.add_line(
        "PV_CENTER",
        px - 2.5 * scale,
        mid_y,
        px + plate_w + 2.5 * scale,
        mid_y,
    );

    // 左侧固定端圆孔
    let fx = cx - 9.5 * scale;
    sheet.add_circle("PV_OUTLINE", fx, mid_y, 2.2 * scale);
    sheet.add_line(
        "PV_CENTER",
        fx,
        mid_y - 3.6 * scale,
        fx,
        mid_y + 3.6 * scale,
    );

    // 右侧滑动端长圆孔
    let sx = cx + 9.5 * scale;
    let slot_half = 3.2 * scale;
    let slot_r = 2.2 * scale;
    sheet.add_arc("PV_OUTLINE", sx - slot_half, mid_y, slot_r, 90.0, 270.0);
    sheet.add_arc("PV_OUTLINE", sx + slot_half, mid_y, slot_r, 270.0, 90.0);
    sheet.add_line(
        "PV_OUTLINE",
        sx - slot_half,
        mid_y + slot_r,
        sx + slot_half,
        mid_y + slot_r,
    );
    sheet.add_line(
        "PV_OUTLINE",
        sx - slot_half,
        mid_y - slot_r,
        sx + slot_half,
        mid_y - slot_r,
    );
    sheet.add_line(
        "PV_CENTER",
        sx,
        mid_y - 3.6 * scale,
        sx,
        mid_y + 3.6 * scale,
    );

    sheet.add_text(
        "PV_TEXT",
        cx,
        py + plate_h + 2.5 * scale,
        text_h * 0.60,
        0.0,
        TextAlign::Center,
        "左:固定圆孔  右:滑动长圆孔(留热胀隙)",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.72,
        0.0,
        TextAlign::Center,
        "地脚螺栓孔投影节点(NB/T 47065)",
    );
    let _ = h;
}

/// 详图 15：人孔/手孔启闭机构与螺栓均布装配简图（按真实标准表与启闭机构联动）
#[allow(clippy::too_many_arguments)]
fn draw_manhole_davit_assembly_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    params: &WeldingDetailParams,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let cy = y + 17.5 * scale;
    let outer_r = 8.2 * scale;
    let bcd_r = 6.5 * scale;
    let inner_r = 4.6 * scale;
    let mh = params.manhole_summary;
    let bolt_n = mh.map_or(16, |m| m.bolt_count).clamp(6, 24);
    let mech = mh.map_or("回转盖", |m| m.open_mechanism);
    let std_str = mh.map_or("HG/T 21515", |m| m.standard);

    // 左侧法兰正视图（外圆 + 螺栓中心圆 + 内孔 + 真实螺栓孔均布）
    let lx = cx - 8.5 * scale;
    sheet.add_circle("PV_OUTLINE", lx, cy, outer_r);
    sheet.add_circle("PV_CENTER", lx, cy, bcd_r);
    sheet.add_circle("PV_OUTLINE", lx, cy, inner_r);
    for k in 0..bolt_n {
        let ang = ((k as f64) + 0.5) * (std::f64::consts::TAU / f64::from(bolt_n));
        let bx = lx + bcd_r * ang.cos();
        let by = cy + bcd_r * ang.sin();
        sheet.add_circle("PV_OUTLINE", bx, by, 0.72 * scale);
    }

    // 右侧侧向结构图（接管 + 锥颈 + 法兰 + 盖板 + 对应启闭机构）
    let rx = cx + 9.5 * scale;
    sheet.add_rect(
        "PV_OUTLINE",
        rx - 3.6 * scale,
        cy - 6.0 * scale,
        7.2 * scale,
        5.2 * scale,
    );
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (rx - 3.6 * scale, cy - 0.8 * scale),
            (rx - 4.8 * scale, cy + 1.0 * scale),
            (rx + 4.8 * scale, cy + 1.0 * scale),
            (rx + 3.6 * scale, cy - 0.8 * scale),
        ],
        false,
    );
    sheet.add_rect(
        "PV_OUTLINE",
        rx - 6.5 * scale,
        cy + 1.0 * scale,
        13.0 * scale,
        2.0 * scale,
    );
    sheet.add_rect(
        "PV_OUTLINE",
        rx - 6.5 * scale,
        cy + 3.3 * scale,
        13.0 * scale,
        1.9 * scale,
    );

    if mech.contains("吊盖") || mech.contains("吊柱") {
        sheet.add_rect(
            "PV_OUTLINE",
            rx + 7.2 * scale,
            cy - 1.5 * scale,
            2.0 * scale,
            4.5 * scale,
        );
        sheet.add_polyline(
            "PV_WELD",
            vec![
                (rx + 8.2 * scale, cy + 3.0 * scale),
                (rx + 8.2 * scale, cy + 7.6 * scale),
                (rx, cy + 7.6 * scale),
                (rx, cy + 5.2 * scale),
            ],
            false,
        );
    } else if mech.contains("快开") || mech.contains("手轮") {
        sheet.add_line("PV_WELD", rx, cy + 5.2 * scale, rx, cy + 7.8 * scale);
        sheet.add_rect(
            "PV_WELD",
            rx - 3.8 * scale,
            cy + 7.8 * scale,
            7.6 * scale,
            1.0 * scale,
        );
    } else if mech.contains("常压") {
        for s in [-1.0_f64, 1.0_f64] {
            let ux = rx + s * 3.0 * scale;
            sheet.add_polyline(
                "PV_WELD",
                vec![
                    (ux - 1.2 * scale, cy + 5.2 * scale),
                    (ux - 1.2 * scale, cy + 7.0 * scale),
                    (ux + 1.2 * scale, cy + 7.0 * scale),
                    (ux + 1.2 * scale, cy + 5.2 * scale),
                ],
                false,
            );
        }
    } else {
        sheet.add_rect(
            "PV_WELD",
            rx + 6.5 * scale,
            cy + 0.8 * scale,
            2.2 * scale,
            4.6 * scale,
        );
    }

    let top_note = if let Some(m) = mh {
        format!("DN{:.0} {bolt_n}孔 H1={:.0} {mech}", m.dn_mm, m.h1_mm)
    } else {
        "回转盖/吊柱开向按方位图施工".to_string()
    };
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy + outer_r + 2.2 * scale,
        text_h * 0.60,
        0.0,
        TextAlign::Center,
        top_note,
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.72,
        0.0,
        TextAlign::Center,
        format!("人孔/手孔装配详图({std_str})"),
    );
    let _ = h;
}

/// 详图 16：U 形管换热器弯管区最小弯曲半径节点（GB/T 151-2014）
#[allow(clippy::too_many_arguments)]
fn draw_utube_bend_zone_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    params: &WeldingDetailParams,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let cy = y + 17.5 * scale;
    let left_x = cx - 14.0 * scale;
    let bend_x = cx + 2.5 * scale;

    // 3 排嵌套 U 形弯管示意
    for r_mul in [2.6_f64, 5.2, 7.8] {
        let r = r_mul * scale;
        sheet.add_line("PV_OUTLINE", left_x, cy + r, bend_x, cy + r);
        sheet.add_line("PV_OUTLINE", left_x, cy - r, bend_x, cy - r);
        sheet.add_arc("PV_OUTLINE", bend_x, cy, r, 270.0, 90.0);
    }
    // 中心分程隔板中心线
    sheet.add_line(
        "PV_CENTER",
        left_x - 2.0 * scale,
        cy,
        bend_x + 10.0 * scale,
        cy,
    );

    sheet.add_text(
        "PV_TEXT",
        cx,
        cy + 9.2 * scale,
        text_h * 0.60,
        0.0,
        TextAlign::Center,
        format!(
            "Rmin>={:.0}mm 弯管段消应力热处理",
            params.utube_min_radius_mm
        ),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.72,
        0.0,
        TextAlign::Center,
        "U形管弯管区节点(GB/T 151)",
    );
    let _ = h;
}

/// 详图 17：M12/M16 接地螺栓与 NPT 丝扣管嘴焊接节点（HG/T 20583-2020 / HG/T 20675）
#[allow(clippy::too_many_arguments)]
fn draw_npt_boss_and_ground_bolt_detail(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    text_h: f64,
) {
    let cx = x + w * 0.5;
    let shell_y = y + 10.0 * scale;
    let shell_t = 4.6 * scale;
    let span = 18.0 * scale;

    // 壳体壁板
    sheet.add_rect("PV_OUTLINE", cx - span, shell_y, span * 2.0, shell_t);
    // 丝扣管嘴凸台（左侧）+ 内部螺纹孔虚线示意
    let boss_x = cx - 10.5 * scale;
    let boss_w = 8.0 * scale;
    let boss_h = 9.5 * scale;
    sheet.add_rect("PV_OUTLINE", boss_x, shell_y + shell_t, boss_w, boss_h);
    sheet.add_rect(
        "PV_HIDDEN",
        boss_x + 2.2 * scale,
        shell_y,
        boss_w - 4.4 * scale,
        shell_t + boss_h,
    );
    // 凸台角焊缝
    let leg = 2.0 * scale;
    sheet.add_polyline(
        "PV_WELD",
        vec![
            (boss_x, shell_y + shell_t),
            (boss_x - leg, shell_y + shell_t),
            (boss_x, shell_y + shell_t + leg),
        ],
        true,
    );
    sheet.add_polyline(
        "PV_WELD",
        vec![
            (boss_x + boss_w, shell_y + shell_t),
            (boss_x + boss_w + leg, shell_y + shell_t),
            (boss_x + boss_w, shell_y + shell_t + leg),
        ],
        true,
    );

    // 右侧 M12/M16 接地螺柱与平垫/螺母示意
    let gx = cx + 9.0 * scale;
    sheet.add_rect(
        "PV_OUTLINE",
        gx - 1.4 * scale,
        shell_y + shell_t,
        2.8 * scale,
        8.5 * scale,
    );
    sheet.add_rect(
        "PV_OUTLINE",
        gx - 3.0 * scale,
        shell_y + shell_t + 3.2 * scale,
        6.0 * scale,
        2.2 * scale,
    );

    sheet.add_text(
        "PV_TEXT",
        cx,
        shell_y + shell_t + boss_h + 2.2 * scale,
        text_h * 0.58,
        0.0,
        TextAlign::Center,
        "左:NPT丝扣管嘴  右:M12/M16接地栓",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.72,
        0.0,
        TextAlign::Center,
        "丝扣管嘴与接地栓节点(HG/T 20583)",
    );
    let _ = h;
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::presets;

    #[test]
    fn selects_context_specific_welding_details_for_hx_tower_and_lined_vessel() {
        let hx = presets::preset_3e_128_kettle_exchanger();
        let hx_details = select_welding_details_for_doc(&hx);
        assert!(hx_details.contains(&WeldingDetailKind::AbButtWeld));
        assert!(hx_details.contains(&WeldingDetailKind::TubesheetShellTubeWeld));
        assert!(hx_details.contains(&WeldingDetailKind::SaddleShellWeld));
        assert!(hx_details.contains(&WeldingDetailKind::SupportAnchorBoltProjection));

        let utube = presets::preset_u_tube_exchanger();
        let utube_details = select_welding_details_for_doc(&utube);
        assert!(utube_details.contains(&WeldingDetailKind::UtubeBendZoneDetail));

        let tower = presets::preset_y101_spray_tower();
        let tower_details = select_welding_details_for_doc(&tower);
        assert!(tower_details.contains(&WeldingDetailKind::SkirtHeadLapWeld));

        let ptfe = presets::preset_v1101_vertical_ptfe_tank();
        let ptfe_details = select_welding_details_for_doc(&ptfe);
        assert!(
            ptfe_details.contains(&WeldingDetailKind::LiningFlangeFlare {
                glass_flake_no_vent: false,
                has_vent_hole: true,
            })
        );
        assert!(ptfe_details.contains(&WeldingDetailKind::EarOrLegSupportWeld));
        assert!(ptfe_details.contains(&WeldingDetailKind::ManholeOrEquipmentFlangeSeal));
        assert!(ptfe_details.contains(&WeldingDetailKind::ManholeDavitAssemblyDetail));

        let mut ptfe_no_vent = ptfe.clone();
        ptfe_no_vent.lining.vent_hole = false;
        let ptfe_no_vent_details = select_welding_details_for_doc(&ptfe_no_vent);
        assert!(
            ptfe_no_vent_details.contains(&WeldingDetailKind::LiningFlangeFlare {
                glass_flake_no_vent: false,
                has_vent_hole: false,
            })
        );

        let mut gf = ptfe.clone();
        gf.lining.kind = LiningKind::GlassFlake;
        let gf_details = select_welding_details_for_doc(&gf);
        assert!(gf_details.contains(&WeldingDetailKind::LiningFlangeFlare {
            glass_flake_no_vent: true,
            has_vent_hole: false,
        }));

        let mut sheet = DrawingSheet::new(841.0, 594.0, 20.0);
        let used_w = draw_standard_welding_details(&mut sheet, &utube, 0.0, 0.0, 20.0, 70.0, None);
        assert!(used_w > 0.0);
        assert!(!sheet.entities.is_empty());
    }

    #[test]
    fn parameterized_bevel_switches_v_and_x_and_stamps_roman_badges() {
        use crate::dxf::sheet::Entity2D;

        let mut thin_doc = presets::preset_v1101_vertical_ptfe_tank();
        for ap in &mut thin_doc.assemblies {
            for mc in &mut ap.main_chain {
                if let MainComponentKind::Cylinder { thickness_mm, .. }
                | MainComponentKind::EllipticalHead { thickness_mm, .. } = &mut mc.kind
                {
                    *thickness_mm = 12.0;
                }
            }
        }
        let thin_params = extract_welding_detail_params(&thin_doc);
        assert!((thin_params.shell_thickness_mm - 12.0).abs() < 0.1);
        let mut thin_sheet = DrawingSheet::new(841.0, 594.0, 20.0);
        draw_standard_welding_details(&mut thin_sheet, &thin_doc, 0.0, 0.0, 20.0, 70.0, None);
        let thin_texts: Vec<&str> = thin_sheet
            .entities
            .iter()
            .filter_map(|e| match e {
                Entity2D::Text { content, .. } => Some(content.as_str()),
                _ => None,
            })
            .collect();
        assert!(thin_texts.iter().any(|t| t.contains("I处放大")));
        assert!(thin_texts.iter().any(|t| t.contains("V型单面")));

        let mut thick_doc = thin_doc.clone();
        for ap in &mut thick_doc.assemblies {
            for mc in &mut ap.main_chain {
                if let MainComponentKind::Cylinder { thickness_mm, .. } = &mut mc.kind {
                    *thickness_mm = 24.0;
                }
            }
        }
        let mut thick_sheet = DrawingSheet::new(841.0, 594.0, 20.0);
        draw_standard_welding_details(&mut thick_sheet, &thick_doc, 0.0, 0.0, 20.0, 70.0, None);
        let thick_texts: Vec<&str> = thick_sheet
            .entities
            .iter()
            .filter_map(|e| match e {
                Entity2D::Text { content, .. } => Some(content.as_str()),
                _ => None,
            })
            .collect();
        assert!(thick_texts.iter().any(|t| t.contains("X型双面")));
    }
}
