//! 左侧结构树规范工程命名模板、构件类型图标映射与树内快捷操作（重命名 / 同父附件排序）
//!
//! 命名规范：`位号 + 类别 + 关键规格/DN/PN + 鞍座 F/S 状态 + 材质`
//! 示例：
//! - `C1 筒体 Φ1200×12 L=3000 (Q345R)`
//! - `N1 工艺接管 DN100 PN16 (S30408)`
//! - `S1 鞍座 BI-1200 [固定端 F] (Q235B)`
//! - `S2 鞍座 BI-1200 [滑动端 S] (Q235B)`

use pv_model::{
    Attachment, AttachmentKind, MainComponent, MainComponentKind, SphericalHeadKind, TankRoofKind,
};
use pv_ui_kit::icons::CadIcon;

/// 紧凑工程数值格式化：整数去小数零，非整数保留 1 位小数
fn fmt_dim(v: f64) -> String {
    let rounded = v.round();
    if (v - rounded).abs() < 0.05 {
        format!("{rounded:.0}")
    } else {
        format!("{v:.1}")
    }
}

/// 将公称压力（MPa）格式化为国标 PN 标记（如 `1.6 MPa → PN16`，`0.25 MPa → PN2.5`）
#[must_use]
pub(crate) fn format_pn_label(pn_mpa: f64) -> String {
    if pn_mpa <= 0.0 {
        return "常压".to_string();
    }
    let pn = pn_mpa * 10.0;
    format!("PN{}", fmt_dim(pn))
}

/// 通用中文默认名基词表（未填写自定义位号时自动补全标准位号前缀）
const GENERIC_DEFAULT_BASES: &[&str] = &[
    "筒体",
    "筒节",
    "椭圆封头",
    "封头",
    "锥壳",
    "平盖",
    "平盖封头",
    "设备法兰",
    "垫片",
    "管板",
    "固定管板",
    "裙座",
    "膨胀节",
    "波形膨胀节",
    "球壳",
    "罐底",
    "罐底板",
    "罐顶",
    "拱顶",
    "锥顶",
    "接管",
    "工艺接管",
    "管口",
    "人孔",
    "法兰人孔",
    "鞍座",
    "卧式鞍座",
    "耳座",
    "立式耳座",
    "支腿",
    "支承式支座",
    "吊耳",
    "管束",
    "换热管束",
    "加强圈",
    "外压加强圈",
    "保温支承圈",
    "铭牌支架",
    "铭牌座",
    "静电接地板",
    "接地板",
    "铭牌座/接地极",
    "视镜",
    "液位计",
    "手孔",
    "平台",
    "操作平台",
    "直梯",
    "钢直梯",
    "盘梯",
    "螺旋盘梯",
    "安全阀",
    "爆破片",
    "呼吸阀",
    "排净口",
    "放空口",
    "牺牲阳极",
    "自定义部件",
];

/// 判断节点名称是否仅为自动生成的通用中文默认名（无自定义位号或工程说明）
fn is_generic_default_name(name: &str, category_label: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return true;
    }
    let base = trimmed
        .split(['(', '（'])
        .next()
        .unwrap_or(trimmed)
        .trim()
        .trim_end_matches(|c: char| c.is_ascii_digit() || c == '-' || c == '_');
    base.is_empty() || base == category_label || GENERIC_DEFAULT_BASES.contains(&base)
}

/// 判断名称是否为规范简短位号（如 `N1`、`C1`、`S1`、`TS-01`、`M1`、`E1`）
fn is_short_engineering_tag(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 10
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && trimmed.chars().any(|c| c.is_ascii_alphabetic())
}

/// 组合「位号 + 类别 + 规格 + 材质」标准工程树标签
fn compose_tree_label(
    raw_name: &str,
    default_tag_prefix: &str,
    seq: usize,
    category: &str,
    spec: &str,
    material: &str,
) -> String {
    let trimmed = raw_name.trim();
    let seq_num = seq.max(1);
    let head = if is_generic_default_name(trimmed, category) {
        format!("{default_tag_prefix}{seq_num} {category}")
    } else if is_short_engineering_tag(trimmed) {
        format!("{trimmed} {category}")
    } else if trimmed.contains(category) {
        trimmed.to_string()
    } else {
        format!("{trimmed} {category}")
    };

    let mut out = head;
    if !spec.trim().is_empty() {
        out.push(' ');
        out.push_str(spec.trim());
    }
    let mat = material.trim();
    if !mat.is_empty() {
        out.push_str(" (");
        out.push_str(mat);
        out.push(')');
    }
    out
}

/// 主构件类型前缀与工程类别名
fn main_tag_and_category(kind: &MainComponentKind) -> (&'static str, &'static str) {
    match kind {
        MainComponentKind::Cylinder { .. } => ("C", "筒体"),
        MainComponentKind::EllipticalHead { .. } => ("H", "椭圆封头"),
        MainComponentKind::SphericalDishedHead { head_kind, .. } => match head_kind {
            SphericalHeadKind::Hemispherical => ("H", "半球封头"),
            SphericalHeadKind::Torispherical => ("H", "碟形封头"),
            SphericalHeadKind::SphericalCap => ("H", "球冠封头"),
        },
        MainComponentKind::Cone { .. } => ("K", "锥壳"),
        MainComponentKind::FlatCover { .. } => ("FC", "平盖封头"),
        MainComponentKind::EquipmentFlange { .. } => ("EF", "设备法兰"),
        MainComponentKind::Gasket { .. } => ("G", "垫片"),
        MainComponentKind::Tubesheet { .. } => ("TS", "管板"),
        MainComponentKind::Skirt { .. } => ("SK", "裙座"),
        MainComponentKind::ExpansionJoint { .. } => ("EJ", "膨胀节"),
        MainComponentKind::SphereShell { .. } => ("SP", "球壳"),
        MainComponentKind::TankBottom { .. } => ("TB", "罐底板"),
        MainComponentKind::TankRoof { roof_kind, .. } => match roof_kind {
            TankRoofKind::Dome => ("TR", "拱顶"),
            TankRoofKind::Cone => ("TR", "锥顶"),
        },
    }
}

/// 主构件精炼规格摘要（突出关键直径/壁厚/长度/PN/孔数）
fn main_compact_spec(kind: &MainComponentKind) -> String {
    match kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
        } => format!(
            "Φ{}×{} L={}",
            fmt_dim(*inner_diameter_mm),
            fmt_dim(*thickness_mm),
            fmt_dim(*length_mm)
        ),
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            ..
        }
        | MainComponentKind::SphericalDishedHead {
            inner_diameter_mm,
            thickness_mm,
            ..
        } => format!(
            "Φ{}×{}",
            fmt_dim(*inner_diameter_mm),
            fmt_dim(*thickness_mm)
        ),
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => format!(
            "Φ{}/{}×{} L={}",
            fmt_dim(*d1_mm),
            fmt_dim(*d2_mm),
            fmt_dim(*thickness_mm),
            fmt_dim(*length_mm)
        ),
        MainComponentKind::FlatCover {
            outer_diameter_mm,
            thickness_mm,
        } => format!(
            "Φ{}×{}",
            fmt_dim(*outer_diameter_mm),
            fmt_dim(*thickness_mm)
        ),
        MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            pn_mpa,
            ..
        } => format!(
            "DN{} {}",
            fmt_dim(*inner_diameter_mm),
            format_pn_label(*pn_mpa)
        ),
        MainComponentKind::Gasket {
            inner_diameter_mm,
            outer_diameter_mm,
            thickness_mm,
            ..
        } => format!(
            "Φ{}/{}×{}",
            fmt_dim(*inner_diameter_mm),
            fmt_dim(*outer_diameter_mm),
            fmt_dim(*thickness_mm)
        ),
        MainComponentKind::Tubesheet {
            outer_diameter_mm,
            thickness_mm,
            hole_count,
            ..
        } => format!(
            "Φ{}×{} {hole_count}孔",
            fmt_dim(*outer_diameter_mm),
            fmt_dim(*thickness_mm)
        ),
        MainComponentKind::Skirt {
            top_diameter_mm,
            thickness_mm,
            height_mm,
            ..
        } => format!(
            "Φ{}×{} H={}",
            fmt_dim(*top_diameter_mm),
            fmt_dim(*thickness_mm),
            fmt_dim(*height_mm)
        ),
        MainComponentKind::ExpansionJoint {
            inner_diameter_mm,
            length_mm,
            ..
        } => format!(
            "DN{} L={}",
            fmt_dim(*inner_diameter_mm),
            fmt_dim(*length_mm)
        ),
        MainComponentKind::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            ..
        } => format!(
            "Φ{}×{}",
            fmt_dim(*inner_diameter_mm),
            fmt_dim(*thickness_mm)
        ),
        MainComponentKind::TankBottom {
            diameter_mm,
            plate_thickness_mm,
            ..
        } => format!(
            "Φ{}×{}",
            fmt_dim(*diameter_mm),
            fmt_dim(*plate_thickness_mm)
        ),
        MainComponentKind::TankRoof {
            diameter_mm,
            thickness_mm,
            ..
        } => format!("Φ{}×{}", fmt_dim(*diameter_mm), fmt_dim(*thickness_mm)),
    }
}

/// 生成主构件规范工程树标签：`位号 + 类别 + 关键规格 + 材质`
#[must_use]
pub(crate) fn format_main_tree_label(mc: &MainComponent, same_kind_seq: usize) -> String {
    let (prefix, category) = main_tag_and_category(&mc.kind);
    let spec = main_compact_spec(&mc.kind);
    compose_tree_label(
        &mc.name,
        prefix,
        same_kind_seq,
        category,
        &spec,
        &mc.material,
    )
}

/// 附属件类型前缀与工程类别名
fn attachment_tag_and_category(kind: &AttachmentKind) -> (&'static str, &'static str) {
    match kind {
        AttachmentKind::Nozzle { is_manhole, .. } => {
            if *is_manhole {
                ("M", "人孔")
            } else {
                ("N", "工艺接管")
            }
        }
        AttachmentKind::Saddle { .. } => ("S", "鞍座"),
        AttachmentKind::SupportLug { .. } => ("SL", "立式耳座"),
        AttachmentKind::SupportLeg { .. } => ("LG", "支腿"),
        AttachmentKind::BracketSupport { .. } => ("BS", "支承式支座"),
        AttachmentKind::TubeBundle { .. } => ("TB", "管束"),
        AttachmentKind::SphereColumns { .. } => ("SC", "赤道支柱"),
        AttachmentKind::StiffeningRing { .. } => ("SR", "外压加强圈"),
        AttachmentKind::InsulationSupportRing { .. } => ("IR", "保温支承圈"),
        AttachmentKind::Platform { .. } => ("PL", "操作平台"),
        AttachmentKind::Ladder { is_spiral, .. } => {
            if *is_spiral {
                ("LD", "螺旋盘梯")
            } else {
                ("LD", "钢直梯")
            }
        }
        AttachmentKind::PreWeldClip { .. } => ("PW", "预焊件"),
        AttachmentKind::LiftingLug { .. } => ("LUG", "吊耳"),
        AttachmentKind::SightGlass { .. } => ("SG", "视镜"),
        AttachmentKind::TowerInternal { .. } => ("IN", "塔内件"),
        AttachmentKind::NameplateBracket { .. } => ("NP", "铭牌支架"),
        AttachmentKind::GroundLug { .. } => ("EP", "静电接地板"),
        AttachmentKind::NameplateAndGround { .. } => ("NP", "铭牌支架"),
        AttachmentKind::LevelGauge { .. } => ("LI", "液位计"),
        AttachmentKind::Handhole { .. } => ("HH", "手孔"),
        AttachmentKind::HelicalStrake { .. } => ("HS", "破风板"),
        AttachmentKind::InternalBaffleOrPipe { .. } => ("BF", "内防冲件"),
        AttachmentKind::SafetyReliefDevice { .. } => ("PSV", "安全泄放"),
        AttachmentKind::ExternalJacketOrCoil { .. } => ("JK", "夹套/盘管"),
        AttachmentKind::AgitatorAssembly { .. } => ("AG", "搅拌器"),
        AttachmentKind::BreatherAndArrestor { .. } => ("BV", "呼吸阀"),
        AttachmentKind::CathodicAnode { .. } => ("CA", "牺牲阳极"),
        AttachmentKind::DrainAndVentSet { .. } => ("DR", "排净放空"),
        AttachmentKind::CustomPart { .. } => ("CP", "非标件"),
    }
}

/// 附属件精炼规格摘要（突出 DN/PN、鞍座 F/S 状态与关键尺寸）
fn attachment_compact_spec(kind: &AttachmentKind, parent_di_mm: f64) -> String {
    match kind {
        AttachmentKind::Nozzle {
            dn_mm,
            pn_mpa,
            flange_spec,
            ..
        } => {
            let pressure = if flange_spec.is_class_series() {
                format!("Class{}", flange_spec.class_rating.unwrap_or(150))
            } else {
                format_pn_label(*pn_mpa)
            };
            format!("DN{} {pressure}", fmt_dim(*dn_mm))
        }
        AttachmentKind::Saddle { spec, .. } => {
            let st = if spec.saddle_type.trim().is_empty() {
                "BI"
            } else {
                spec.saddle_type.trim()
            };
            let dn_str = if parent_di_mm > 1.0 {
                format!("{st}-{}", fmt_dim(parent_di_mm))
            } else {
                st.to_string()
            };
            let fs = if spec.is_sliding {
                "[滑动端 S]"
            } else {
                "[固定端 F]"
            };
            if spec.is_transport_saddle {
                format!("{dn_str} {fs} [运输]")
            } else {
                format!("{dn_str} {fs}")
            }
        }
        AttachmentKind::SupportLug {
            count,
            slotted_hole,
            ..
        } => format!("×{count} {}", if *slotted_hole { "长圆孔" } else { "圆孔" }),
        AttachmentKind::SupportLeg {
            leg_type,
            count,
            leg_height_mm,
            ..
        } => format!(
            "{} ×{count} H={}",
            leg_type.label(),
            fmt_dim(*leg_height_mm)
        ),
        AttachmentKind::BracketSupport {
            count,
            support_height_mm,
            ..
        } => format!("×{count} H={}", fmt_dim(*support_height_mm)),
        AttachmentKind::TubeBundle {
            tube_od_mm,
            tube_wall_thickness_mm,
            pitch_mm,
            length_mm,
            ..
        } => {
            let wt =
                pv_model::effective_tube_wall_thickness_mm(*tube_od_mm, *tube_wall_thickness_mm);
            format!(
                "Φ{}×{} P={} L={}",
                fmt_dim(*tube_od_mm),
                fmt_dim(wt),
                fmt_dim(*pitch_mm),
                fmt_dim(*length_mm)
            )
        }
        AttachmentKind::SphereColumns {
            count,
            column_od_mm,
            ..
        } => format!("×{count} Φ{}", fmt_dim(*column_od_mm)),
        AttachmentKind::StiffeningRing {
            height_mm,
            thickness_mm,
            ..
        } => format!("{}×{}", fmt_dim(*height_mm), fmt_dim(*thickness_mm)),
        AttachmentKind::InsulationSupportRing {
            ring_count,
            ring_width_mm,
            ring_thickness_mm,
            ..
        } => format!(
            "×{ring_count} {}×{}",
            fmt_dim(*ring_width_mm),
            fmt_dim(*ring_thickness_mm)
        ),
        AttachmentKind::Platform {
            elevation_mm,
            width_mm,
            sweep_angle_deg,
            ..
        } => format!(
            "EL={} W={} {}°",
            fmt_dim(*elevation_mm),
            fmt_dim(*width_mm),
            fmt_dim(*sweep_angle_deg)
        ),
        AttachmentKind::Ladder {
            start_elevation_mm,
            end_elevation_mm,
            ..
        } => format!(
            "H={}",
            fmt_dim((end_elevation_mm - start_elevation_mm).abs())
        ),
        AttachmentKind::PreWeldClip {
            count,
            latitude_deg,
            ..
        } => format!("×{count} {}°", fmt_dim(*latitude_deg)),
        AttachmentKind::LiftingLug {
            count,
            rated_load_ton,
            ..
        } => format!("{}t ×{count}", fmt_dim(*rated_load_ton)),
        AttachmentKind::SightGlass { dn_mm, pn_mpa, .. }
        | AttachmentKind::Handhole { dn_mm, pn_mpa, .. }
        | AttachmentKind::DrainAndVentSet { dn_mm, pn_mpa, .. } => {
            format!("DN{} {}", fmt_dim(*dn_mm), format_pn_label(*pn_mpa))
        }
        AttachmentKind::TowerInternal {
            layer_count,
            diameter_mm,
            ..
        } => format!("Φ{} ×{layer_count}层", fmt_dim(*diameter_mm)),
        AttachmentKind::NameplateBracket {
            plate_width_mm,
            plate_height_mm,
            angle_deg,
            ..
        } => format!(
            "{}×{} {}°",
            fmt_dim(*plate_width_mm),
            fmt_dim(*plate_height_mm),
            fmt_dim(*angle_deg)
        ),
        AttachmentKind::GroundLug {
            count,
            plate_width_mm,
            plate_thickness_mm,
            bolt_spec,
            ..
        } => format!(
            "×{count} {}×{} {}",
            fmt_dim(*plate_width_mm),
            fmt_dim(*plate_thickness_mm),
            bolt_spec.trim()
        ),
        AttachmentKind::NameplateAndGround { angle_deg, .. } => {
            format!("{}°", fmt_dim(*angle_deg))
        }
        AttachmentKind::LevelGauge {
            dn_mm,
            center_distance_mm,
            ..
        } => format!("DN{} L={}", fmt_dim(*dn_mm), fmt_dim(*center_distance_mm)),
        AttachmentKind::HelicalStrake {
            starts, height_mm, ..
        } => format!("{starts}头 H={}", fmt_dim(*height_mm)),
        AttachmentKind::InternalBaffleOrPipe {
            size_mm,
            thickness_mm,
            ..
        } => format!("{}×{}", fmt_dim(*size_mm), fmt_dim(*thickness_mm)),
        AttachmentKind::SafetyReliefDevice {
            dn_mm,
            set_pressure_mpa,
            ..
        } => format!("DN{} P={:.2}MPa", fmt_dim(*dn_mm), set_pressure_mpa),
        AttachmentKind::ExternalJacketOrCoil {
            gap_or_pipe_dn_mm,
            jacket_length_mm,
            ..
        } => format!(
            "DN{} L={}",
            fmt_dim(*gap_or_pipe_dn_mm),
            fmt_dim(*jacket_length_mm)
        ),
        AttachmentKind::AgitatorAssembly {
            impeller_diameter_mm,
            motor_power_kw,
            ..
        } => format!(
            "Φ{} {}kW",
            fmt_dim(*impeller_diameter_mm),
            fmt_dim(*motor_power_kw)
        ),
        AttachmentKind::BreatherAndArrestor { dn_mm, .. } => format!("DN{}", fmt_dim(*dn_mm)),
        AttachmentKind::CathodicAnode {
            count,
            unit_weight_kg,
            ..
        } => format!("×{count} {}kg", fmt_dim(*unit_weight_kg)),
        AttachmentKind::CustomPart { part_no, .. } => part_no.trim().to_string(),
    }
}

/// 生成附属件规范工程树标签：`位号 + 类别 + 关键规格/DN/PN + 鞍座 F/S 状态 + 材质`
#[must_use]
pub(crate) fn format_attachment_tree_label(
    att: &Attachment,
    same_kind_seq: usize,
    parent_di_mm: f64,
) -> String {
    let (prefix, category) = attachment_tag_and_category(&att.kind);
    let spec = attachment_compact_spec(&att.kind, parent_di_mm);
    compose_tree_label(
        &att.name,
        prefix,
        same_kind_seq,
        category,
        &spec,
        &att.material,
    )
}

/// 主构件类型图标映射
#[must_use]
pub(crate) const fn main_component_icon(kind: &MainComponentKind) -> CadIcon {
    match kind {
        MainComponentKind::Cylinder { .. } => CadIcon::Cylinder,
        MainComponentKind::EllipticalHead { .. } => CadIcon::EllipticalHead,
        MainComponentKind::SphericalDishedHead { .. } => CadIcon::SphereHead,
        MainComponentKind::Cone { .. } => CadIcon::Cone,
        MainComponentKind::FlatCover { .. } | MainComponentKind::Tubesheet { .. } => {
            CadIcon::Tubesheet
        }
        MainComponentKind::EquipmentFlange { .. } => CadIcon::EquipmentFlange,
        MainComponentKind::Gasket { .. } => CadIcon::Gasket,
        MainComponentKind::Skirt { .. } => CadIcon::Skirt,
        MainComponentKind::ExpansionJoint { .. } => CadIcon::ExpansionJoint,
        MainComponentKind::SphereShell { .. } => CadIcon::SpherePetal,
        MainComponentKind::TankBottom { .. } => CadIcon::TankBottom,
        MainComponentKind::TankRoof { .. } => CadIcon::TankRoof,
    }
}

/// 附属件类型图标映射
#[must_use]
pub(crate) const fn attachment_icon(kind: &AttachmentKind) -> CadIcon {
    match kind {
        AttachmentKind::Nozzle { is_manhole, .. } => {
            if *is_manhole {
                CadIcon::Manhole
            } else {
                CadIcon::Nozzle
            }
        }
        AttachmentKind::Saddle { .. } => CadIcon::Saddle,
        AttachmentKind::SupportLug { .. } => CadIcon::SupportLug,
        AttachmentKind::SupportLeg { .. } | AttachmentKind::BracketSupport { .. } => {
            CadIcon::SupportLeg
        }
        AttachmentKind::TubeBundle { .. } => CadIcon::TubeBundle,
        AttachmentKind::SphereColumns { .. } => CadIcon::SphereColumn,
        AttachmentKind::StiffeningRing { .. } | AttachmentKind::InsulationSupportRing { .. } => {
            CadIcon::StiffeningRing
        }
        AttachmentKind::Platform {
            is_horizontal_vessel,
            ..
        } => {
            if *is_horizontal_vessel {
                CadIcon::HorizPlatform
            } else {
                CadIcon::TowerPlatform
            }
        }
        AttachmentKind::Ladder { is_spiral, .. } => {
            if *is_spiral {
                CadIcon::LadderPlatform
            } else {
                CadIcon::StraightLadder
            }
        }
        AttachmentKind::PreWeldClip { .. } => CadIcon::PreWeld,
        AttachmentKind::LiftingLug { .. } => CadIcon::LiftingLug,
        AttachmentKind::SightGlass { .. }
        | AttachmentKind::LevelGauge { .. }
        | AttachmentKind::Handhole { .. } => CadIcon::SightGlass,
        AttachmentKind::TowerInternal { .. }
        | AttachmentKind::InternalBaffleOrPipe { .. }
        | AttachmentKind::ExternalJacketOrCoil { .. }
        | AttachmentKind::AgitatorAssembly { .. }
        | AttachmentKind::HelicalStrake { .. } => CadIcon::TowerInternal,
        AttachmentKind::NameplateBracket { .. } | AttachmentKind::NameplateAndGround { .. } => {
            CadIcon::TechTable
        }
        AttachmentKind::GroundLug { .. } => CadIcon::OriginAxis,
        AttachmentKind::SafetyReliefDevice { .. }
        | AttachmentKind::BreatherAndArrestor { .. }
        | AttachmentKind::DrainAndVentSet { .. } => CadIcon::Nozzle,
        AttachmentKind::CathodicAnode { .. } => CadIcon::Lining,
        AttachmentKind::CustomPart { .. } => CadIcon::InsertPart,
    }
}

#[cfg(test)]
#[path = "naming_template_tests.rs"]
mod tests;
