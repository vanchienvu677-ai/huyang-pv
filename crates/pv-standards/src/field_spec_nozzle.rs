//! 工艺接管 / 人孔弹窗三段规格组（第二批迁移：人孔段 / 接管法兰段 / 补强圈段）。
//!
//! 声明式字段规格的真源组装件：全部默认值取自本 crate 既有标准表查询结果
//! （HG/T 21515~21599 人孔、HG/T 20592/20615/20623 管法兰、NB/T 11025 补强圈），
//! 未命中原表时回落既有弹窗口径且不参与联动，绝不内置凭空数值。

use crate::catalog::StandardsCatalog;
use crate::field_spec::{FieldSpec, FieldSpecGroup};
use crate::flange::types::{FlangeStandard, FlangeType};

// ---------------------------------------------------------------------------
// 工艺接管 / 人孔弹窗三段规格组（第二批迁移：人孔段 / 接管法兰段 / 补强圈段）
// ---------------------------------------------------------------------------

/// 人孔 / 手孔弹窗开盖方向既有选项集（回转盖与吊盖机构的开盖方向，既有弹窗快选口径）
pub const MANHOLE_OPEN_DIR_OPTIONS: [&str; 3] = ["垂直左开", "垂直右开", "水平转臂"];

/// 人孔 / 手孔弹窗密封面既有选项集（HG/T 21515~21526 系列弹窗快选口径）
pub const MANHOLE_FACING_OPTIONS: [&str; 5] = ["RF", "MFM", "TG", "FF", "GF"];

/// 开孔补强型式既有选项集（无补强切换 + NB/T 11025 补强圈 / 整体锻管，既有弹窗单选口径）
pub const REINFORCE_TYPE_OPTIONS: [&str; 3] = ["无补强", "补强圈", "整体锻管"];

/// 接管法兰密封面既有选项集（HG/T 20592 / 20615 管法兰弹窗快选口径）
pub const PIPE_FACING_OPTIONS: [&str; 5] = ["RF", "MFM", "TG", "RJ", "FF"];

/// 接管外径配管系列选项集（自动 / A=I系列英制大外径 / B=II系列公制）
pub const PIPE_SERIES_OPTIONS: [&str; 3] = ["自动", "A", "B"];

/// 接管壁厚 SCH 系列选项集
pub const PIPE_SCHEDULE_OPTIONS: [&str; 5] =
    ["自动", "SCH20", "SCH40 / STD", "SCH80 / XS", "SCH160"];

/// 由人孔开启机构真源记录映射既有弹窗开盖方向默认值：
/// 水平吊盖机构 → 水平转臂；回转盖 / 垂直吊盖等垂直向机构 → 垂直左开（既有弹窗默认口径）
#[must_use]
pub fn manhole_open_dir_from_mechanism(open_mechanism: &str) -> &'static str {
    if open_mechanism.contains("水平") {
        "水平转臂"
    } else {
        "垂直左开"
    }
}

/// `FlangeType` → 管法兰型式代号（与弹窗层 `flange_type_code` 同口径维护）
#[must_use]
fn pipe_flange_type_code(ft: FlangeType) -> &'static str {
    match ft {
        FlangeType::WeldNeck => "WN",
        FlangeType::SlipOn => "SO",
        FlangeType::PlateWeld => "PL",
        FlangeType::Blind => "BL",
        FlangeType::Integral => "IF",
        FlangeType::SocketWeld => "SW",
        FlangeType::Threaded => "Th",
        FlangeType::LooseRingWelded => "LFSE",
        FlangeType::LooseRingFlat => "PJ/SE",
        FlangeType::LongWeldNeck => "LWN",
    }
}

/// 管法兰执行标准允许的型式代号集（与弹窗层 `flange_types_for_standard` 同口径维护）
#[must_use]
fn pipe_flange_allowed_type_codes(std: FlangeStandard) -> Vec<&'static str> {
    match std {
        FlangeStandard::Hgt20592_2009 | FlangeStandard::Gb9124_1_2019 => {
            vec!["WN", "SO", "PL", "BL", "IF"]
        }
        FlangeStandard::Hgt20615_2009 => vec!["WN", "SO", "LWN", "BL", "SW", "Th"],
        FlangeStandard::Hgt20623A_2009 | FlangeStandard::Hgt20623B_2009 => vec!["WN", "BL"],
        FlangeStandard::Gb9124_2_2019 => vec!["WN", "SO", "IF"],
    }
}

/// HG/T 21515~21599-2014 人孔成套关联参数规格组（人孔段表驱动真源）。
///
/// 默认值链：按 `(标准系列, 密封面, DN, PN)` 经既有精确检索命中原表记录——
/// - `manhole_facing` 默认值取自命中记录的密封面；
/// - `manhole_open_dir` 默认值按开启机构映射（水平吊盖 → 水平转臂，垂直向 → 既有弹窗默认垂直左开）；
/// - 未命中原表时回落既有弹窗默认且不参与联动（不造数）。
#[must_use]
pub fn manhole_field_spec_group(
    series_code: &str,
    facing: &str,
    dn_mm: u32,
    pn_mpa: f64,
) -> FieldSpecGroup {
    let series_q = series_code.trim();
    let facing_q = facing.trim();
    let hit = StandardsCatalog::find_manhole_handhole_exact(
        false,
        (!series_q.is_empty()).then_some(series_q),
        (!facing_q.is_empty()).then_some(facing_q),
        dn_mm,
        pn_mpa,
    );
    let mut group = FieldSpecGroup::new(
        "HG/T 21515~21599 人孔成套关联参数",
        hit.map_or("HG/T 21515~21526-2014", |r| r.standard),
    )
    .with_triggers(&["manhole_standard", "dn_mm", "pn_mpa"]);
    if let Some(rec) = hit {
        group = group
            .with_summary(&format!(
                "{} {} DN{} PN{:.1} — D={:.0} H1={:.0} ({:.0}kg) [{}·{}]",
                rec.standard,
                rec.kind_label,
                rec.dn_mm,
                rec.pn_mpa,
                rec.flange_od_mm,
                rec.total_height_mm,
                rec.mass_kg,
                rec.open_mechanism,
                rec.facing,
            ))
            .with_field(FieldSpec::choice(
                "manhole_facing",
                "人孔密封面",
                rec.facing,
                &MANHOLE_FACING_OPTIONS,
                &format!("{} 原表密封面 {} 回填", rec.standard, rec.facing),
                "std",
            ))
            .with_field(
                FieldSpec::choice(
                    "manhole_open_dir",
                    "开盖方向",
                    manhole_open_dir_from_mechanism(rec.open_mechanism),
                    &MANHOLE_OPEN_DIR_OPTIONS,
                    &format!(
                        "{} 原表开启机构 {} → {}（垂直向左开为既有弹窗默认）",
                        rec.standard,
                        rec.open_mechanism,
                        manhole_open_dir_from_mechanism(rec.open_mechanism)
                    ),
                    "std",
                )
                .with_diagram_anchor("manhole_open_dir"),
            )
            .with_field(
                FieldSpec::bool_flag(
                    "manhole_has_baffle_plate",
                    "人孔内部防料落挡板",
                    false,
                    "卸料/物料人孔内部挡料板与定位挡块开关",
                    "",
                )
                .with_diagram_anchor("manhole_baffle"),
            );
    } else {
        group = group
            .with_field(FieldSpec::choice(
                "manhole_facing",
                "人孔密封面",
                if facing_q.is_empty() { "RF" } else { facing_q },
                &MANHOLE_FACING_OPTIONS,
                "未命中原表，保留当前密封面（既有弹窗口径，不参与联动）",
                "",
            ))
            .with_field(FieldSpec::choice(
                "manhole_open_dir",
                "开盖方向",
                "垂直左开",
                &MANHOLE_OPEN_DIR_OPTIONS,
                "未命中原表，保留既有弹窗默认开盖方向（不参与联动）",
                "",
            ))
            .with_field(
                FieldSpec::bool_flag(
                    "manhole_has_baffle_plate",
                    "人孔内部防料落挡板",
                    false,
                    "卸料/物料人孔内部挡料板与定位挡块开关",
                    "",
                )
                .with_diagram_anchor("manhole_baffle"),
            );
    }
    group
}

/// HG/T 20592 / 20615 / 20623 接管法兰关联参数规格组（接管法兰段表驱动真源）。
///
/// `query_pressure` 与弹窗层管法兰检索同口径（PN 体系传 bar，Class 体系传 CL 档位号）。
/// DN/PN 变更后仍以已选型式精确查询。未命中时保留用户选择并关闭标准联动，不猜测其他型式。
/// `facing` 默认值为既有弹窗 RF 突面口径。
#[must_use]
pub fn nozzle_flange_field_spec_group(
    flange_standard: FlangeStandard,
    standard_code: &str,
    flange_type: FlangeType,
    query_pressure: f64,
    dn_mm: u32,
    flange_material: &str,
) -> FieldSpecGroup {
    let dn_f = f64::from(dn_mm);
    let code = standard_code.trim();
    let hit =
        StandardsCatalog::find_flange_by_standard_name(code, flange_type, query_pressure, dn_f);
    let type_src = if hit.is_some() {
        format!(
            "{code} 原表命中 {} 组合回填",
            pipe_flange_type_code(flange_type)
        )
    } else {
        format!(
            "{code} 未命中所选 {} 型式，保留当前值且不参与联动",
            pipe_flange_type_code(flange_type)
        )
    };
    let anchor_hit = hit;
    let linkage = if anchor_hit.is_some() { "std" } else { "" };
    let mut group = FieldSpecGroup::new("管法兰关联参数（HG/T 20592 / 20615 / 20623）", code)
        .with_triggers(&["dn_mm", "pn_mpa"]);
    if let Some(lk) = anchor_hit {
        let total_height = lk
            .record
            .total_height
            .map_or_else(|| "待核".to_string(), |height| format!("{height:.0}"));
        group = group.with_summary(&format!(
            "{} {} DN{:.0} — D={:.0} K={:.0} {}-Φ{:.0} C={:.0} H={}",
            lk.target_standard,
            lk.record.pressure_str,
            lk.record.dn_mm,
            lk.record.flange_od,
            lk.record.bolt_circle,
            lk.record.bolt_count,
            lk.record.bolt_hole_dia,
            lk.record.flange_thickness,
            total_height,
        ));
    }
    let allowed = pipe_flange_allowed_type_codes(flange_standard);
    let default_series = match flange_standard {
        FlangeStandard::Hgt20615_2009
        | FlangeStandard::Hgt20623A_2009
        | FlangeStandard::Hgt20623B_2009
        | FlangeStandard::Gb9124_2_2019 => "A",
        FlangeStandard::Hgt20592_2009 | FlangeStandard::Gb9124_1_2019 => "B",
    };
    group
        .with_field(
            FieldSpec::choice(
                "flange_type",
                "法兰型式",
                pipe_flange_type_code(flange_type),
                &allowed,
                &type_src,
                linkage,
            )
            .with_diagram_anchor("flange_type")
            .with_override_confirm(true),
        )
        .with_field(
            FieldSpec::choice(
                "facing",
                "密封面",
                "RF",
                &PIPE_FACING_OPTIONS,
                "既有弹窗密封面默认 RF 突面（HG/T 20592 常用突面口径）",
                linkage,
            )
            .with_diagram_anchor("facing")
            .with_override_confirm(true),
        )
        .with_field(
            FieldSpec::choice(
                "pipe_series",
                "配管外径系列",
                default_series,
                &PIPE_SERIES_OPTIONS,
                &format!("{code} 默认配管外径系列（A=I系列大外径 / B=II系列公制）"),
                linkage,
            )
            .with_diagram_anchor("pipe_od")
            .with_override_confirm(false),
        )
        .with_field(
            FieldSpec::text(
                "flange_material",
                "法兰材料",
                flange_material,
                "既有弹窗法兰材料（随元件分材，不参与标准联动）",
                "",
            )
            .with_diagram_anchor("material"),
        )
}

/// NB/T 11025-2022 补强圈关联参数规格组（表 A.1 精确 DN 查表）。
///
/// 表 A.1 只提供 D2 与按厚度的质量矩阵，厚度由设计输入确定；未收录 DN 按图设计，
/// 不从邻档继承标准尺寸。`repad_material` 为独立分材字段，不参与标准联动。
#[must_use]
pub fn repad_field_spec_group(
    dn_mm: u32,
    current_reinforce_type: &str,
    current_material: &str,
) -> FieldSpecGroup {
    let rec = StandardsCatalog::find_reinforcing_pad(dn_mm);
    let mut group = FieldSpecGroup::new(
        "NB/T 11025 补强圈关联参数",
        rec.map_or("NB/T 11025-2022", |r| r.standard),
    )
    .with_triggers(&["dn_mm"]);
    if let Some(rp) = rec {
        let mass_rows = crate::component_tables::REINFORCING_PAD_THICKNESSES_MM
            .iter()
            .filter_map(|thickness| {
                rp.mass_for_thickness(f64::from(*thickness))
                    .map(|mass| format!("{thickness} mm: {mass:.2} kg"))
            })
            .collect::<Vec<_>>()
            .join(" / ");
        group = group
            .with_summary(&format!(
                "{} 附录 A 表 A.1 DN{} — D2={:.0} mm；分厚度质量 {}",
                rp.standard, rp.dn_mm, rp.pad_od_mm, mass_rows,
            ))
            .with_field(FieldSpec::choice(
                "reinforce_type",
                "补强型式",
                "补强圈",
                &REINFORCE_TYPE_OPTIONS,
                &format!("{} 附录 A 表 A.1 DN{} 原表命中", rp.standard, rp.dn_mm),
                "std",
            ));
    } else {
        group = group.with_field(FieldSpec::choice(
            "reinforce_type",
            "补强型式",
            if current_reinforce_type.trim().is_empty() {
                "补强圈"
            } else {
                current_reinforce_type.trim()
            },
            &REINFORCE_TYPE_OPTIONS,
            "未命中原表（保留既有口径，不参与联动）",
            "",
        ));
    }
    group
        .with_field(FieldSpec::text(
            "repad_material",
            "补强圈材料",
            current_material,
            "既有弹窗补强材料（随元件分材，不参与标准联动）",
            "",
        ))
        .with_field(
            FieldSpec::bool_flag(
                "repad_tell_hole",
                "M10 检漏信号孔",
                false,
                "NB/T 11025-2022 补强圈外缘 M10 检漏信号丝堵孔",
                "",
            )
            .with_diagram_anchor("repad_tell_hole"),
        )
}

// ---------------------------------------------------------------------------
// 第二批迁移（工艺接管 / 人孔弹窗）三段规格组 RED 测试
// ---------------------------------------------------------------------------

#[cfg(test)]
mod nozzle_migration_tests {
    use super::*;
    use crate::component_tables::MANHOLE_HANDHOLE_STANDARDS;
    use crate::field_spec::{FieldValue, FieldValues};
    use crate::flange::types::{FlangeStandard, FlangeType};

    /// 开盖方向映射：水平吊盖机构 → 水平转臂；回转盖/垂直吊盖 → 垂直左开既有弹窗默认
    #[test]
    fn manhole_open_dir_maps_mechanism_from_table() {
        assert_eq!(manhole_open_dir_from_mechanism("水平吊盖"), "水平转臂");
        assert_eq!(manhole_open_dir_from_mechanism("回转盖"), "垂直左开");
        assert_eq!(manhole_open_dir_from_mechanism("垂直吊盖"), "垂直左开");
        assert!(MANHOLE_OPEN_DIR_OPTIONS.contains(&"垂直左开"));
        assert!(MANHOLE_OPEN_DIR_OPTIONS.contains(&"水平转臂"));
    }

    /// 人孔规格组默认值与 HG/T 21515~21599 原表命中记录逐项一致（零编造）
    #[test]
    fn manhole_group_defaults_match_standard_record() -> Result<(), String> {
        let rec = MANHOLE_HANDHOLE_STANDARDS
            .iter()
            .find(|r| !r.is_handhole)
            .ok_or("人孔表应收录人孔记录")?;
        let group = manhole_field_spec_group(rec.series_code, rec.facing, rec.dn_mm, rec.pn_mpa);
        let hit = StandardsCatalog::find_manhole_handhole_exact(
            false,
            Some(rec.series_code),
            Some(rec.facing),
            rec.dn_mm,
            rec.pn_mpa,
        )
        .ok_or("同口径精确检索应命中原表")?;
        let facing_f = group
            .spec("manhole_facing")
            .ok_or("缺 manhole_facing 字段")?;
        let FieldValue::Text(f) = &facing_f.default else {
            return Err("人孔密封面默认值应为文本".to_string());
        };
        assert_eq!(f, hit.facing, "密封面默认值应取自命中原表记录");
        assert_eq!(facing_f.linkage_group, "std", "密封面应参与标准联动");
        assert!(
            facing_f.allowed_text_values().contains(&"RF".to_string()),
            "枚举集应含既有弹窗密封面选项"
        );
        let dir_f = group
            .spec("manhole_open_dir")
            .ok_or("缺 manhole_open_dir 字段")?;
        let FieldValue::Text(d) = &dir_f.default else {
            return Err("开盖方向默认值应为文本".to_string());
        };
        assert_eq!(d, manhole_open_dir_from_mechanism(hit.open_mechanism));
        assert!(MANHOLE_OPEN_DIR_OPTIONS.contains(&d.as_str()));
        // 联动触发键与规格摘要可溯源
        assert!(
            group
                .linkage_trigger_codes
                .iter()
                .any(|c| c == "manhole_standard")
        );
        assert!(
            group.spec_summary.contains(hit.standard),
            "摘要应引用标准号"
        );
        Ok(())
    }

    /// 人孔规格组超表未命中：回落既有弹窗默认且不参与联动（不造数）
    #[test]
    fn manhole_group_miss_falls_back_to_dialog_defaults() -> Result<(), String> {
        assert!(
            StandardsCatalog::find_manhole_handhole_exact(
                false,
                Some("21518"),
                Some("RF"),
                5000,
                2.5
            )
            .is_none(),
            "超表组合应未命中"
        );
        let group = manhole_field_spec_group("21518", "RF", 5000, 2.5);
        let facing_f = group
            .spec("manhole_facing")
            .ok_or("缺 manhole_facing 字段")?;
        assert!(facing_f.linkage_group.is_empty(), "未命中字段不应参与联动");
        assert!(
            facing_f.default_source.contains("未命中"),
            "未命中来源说明应显式披露: {}",
            facing_f.default_source
        );
        Ok(())
    }

    /// 接管法兰规格组命中组合：默认值与管法兰真源一致、型式枚举集与弹窗允许口径一致
    #[test]
    fn nozzle_flange_group_defaults_match_record() -> Result<(), String> {
        let hit = StandardsCatalog::find_flange_by_standard_name(
            "HG/T 20592-2009",
            FlangeType::WeldNeck,
            16.0,
            150.0,
        )
        .ok_or("HG/T 20592 应收录 WN PN16 DN150")?;
        let group = nozzle_flange_field_spec_group(
            FlangeStandard::Hgt20592_2009,
            "HG/T 20592-2009",
            FlangeType::WeldNeck,
            16.0,
            150,
            "16MnIII",
        );
        let ft = group.spec("flange_type").ok_or("缺 flange_type 字段")?;
        let FieldValue::Text(c) = &ft.default else {
            return Err("法兰型式默认值应为文本".to_string());
        };
        assert_eq!(c, "WN", "命中组合默认型式应保持当前型式");
        assert_eq!(ft.linkage_group, "std", "命中型式应参与标准联动");
        for code in ["WN", "SO", "PL", "BL", "IF"] {
            assert!(
                ft.allowed_text_values().contains(&code.to_string()),
                "HG/T 20592 允许型式应含 {code}"
            );
        }
        assert!(
            !ft.allowed_text_values().contains(&"LWN".to_string()),
            "HG/T 20592 不允许长颈型式"
        );
        let facing_f = group.spec("facing").ok_or("缺 facing 字段")?;
        let FieldValue::Text(fc) = &facing_f.default else {
            return Err("密封面默认值应为文本".to_string());
        };
        assert_eq!(fc, "RF", "密封面默认值为既有弹窗 RF 突面口径");
        assert!(group.spec_summary.contains(hit.target_standard));
        assert!(
            group.linkage_trigger_codes.iter().any(|c| c == "dn_mm"),
            "DN 应为联动触发键"
        );
        Ok(())
    }

    /// 接管法兰 DN/PN 联动不应在当前型式未命中时猜选其他型式
    #[test]
    fn nozzle_flange_group_keeps_current_type_on_miss() -> Result<(), String> {
        // 真源网格实测：HG/T 20592 PN2.5 档 WN/SO 未收录而 PL 收录
        assert!(
            StandardsCatalog::find_flange_by_standard_name(
                "HG/T 20592-2009",
                FlangeType::WeldNeck,
                2.5,
                150.0,
            )
            .is_none(),
            "WN PN2.5 DN150 应未收录"
        );
        assert!(
            StandardsCatalog::find_flange_by_standard_name(
                "HG/T 20592-2009",
                FlangeType::PlateWeld,
                2.5,
                150.0,
            )
            .is_some()
        );
        let group = nozzle_flange_field_spec_group(
            FlangeStandard::Hgt20592_2009,
            "HG/T 20592-2009",
            FlangeType::WeldNeck,
            2.5,
            150,
            "16MnIII",
        );
        let ft = group.spec("flange_type").ok_or("缺 flange_type 字段")?;
        let FieldValue::Text(c) = &ft.default else {
            return Err("法兰型式默认值应为文本".to_string());
        };
        assert_eq!(c, "WN", "未命中时必须保留用户选择的 WN 型式");
        assert!(ft.linkage_group.is_empty(), "未命中型式不得参与标准联动");
        Ok(())
    }

    /// 全部型式均未命中原表：保留当前型式且不参与联动（不造数）
    #[test]
    fn nozzle_flange_group_keeps_current_type_on_total_miss() -> Result<(), String> {
        // 大口径 HG/T 20623A 不收录小口径规格
        assert!(
            StandardsCatalog::find_flange_by_standard_name(
                "HG/T 20623A-2009",
                FlangeType::WeldNeck,
                150.0,
                150.0,
            )
            .is_none(),
            "HG/T 20623A 小口径应未收录"
        );
        let group = nozzle_flange_field_spec_group(
            FlangeStandard::Hgt20623A_2009,
            "HG/T 20623A-2009",
            FlangeType::WeldNeck,
            150.0,
            150,
            "16MnIII",
        );
        let ft = group.spec("flange_type").ok_or("缺 flange_type 字段")?;
        let FieldValue::Text(c) = &ft.default else {
            return Err("法兰型式默认值应为文本".to_string());
        };
        assert_eq!(c, "WN", "全部未命中应保留当前型式");
        assert!(ft.linkage_group.is_empty(), "未命中型式不应参与联动");
        Ok(())
    }

    #[test]
    fn nozzle_flange_group_does_not_alias_unknown_standard() -> Result<(), String> {
        let group = nozzle_flange_field_spec_group(
            FlangeStandard::Hgt20592_2009,
            "未识别标准",
            FlangeType::WeldNeck,
            160.0,
            100,
            "16MnIII",
        );
        let flange_type = group.spec("flange_type").ok_or("缺 flange_type 字段")?;
        let FieldValue::Text(code) = &flange_type.default else {
            return Err("法兰型式默认值应为文本".to_string());
        };
        assert_eq!(code, "WN");
        assert!(flange_type.linkage_group.is_empty());
        assert!(group.spec_summary.is_empty());
        Ok(())
    }

    /// 补强圈规格组默认值与 NB/T 11025 原表记录一致（最近邻检索在来源中显式披露）
    #[test]
    fn repad_group_defaults_match_standard_record() -> Result<(), String> {
        let group = repad_field_spec_group(200, "补强圈", "Q345R");
        let rp = StandardsCatalog::find_reinforcing_pad(200).ok_or("DN200 应命中补强圈原表")?;
        let rt = group
            .spec("reinforce_type")
            .ok_or("缺 reinforce_type 字段")?;
        let FieldValue::Text(t) = &rt.default else {
            return Err("补强型式默认值应为文本".to_string());
        };
        assert_eq!(t, "补强圈", "真源命中联动默认补强圈型式");
        assert_eq!(rt.linkage_group, "std", "补强型式应参与 DN 联动");
        for opt in ["无补强", "补强圈", "整体锻管"] {
            assert!(
                rt.allowed_text_values().contains(&opt.to_string()),
                "枚举集应含既有弹窗补强型式选项 {opt}"
            );
        }
        assert!(group.spec_summary.contains(rp.standard), "摘要应引用标准号");
        assert!(
            group.spec_summary.contains("400"),
            "摘要应引用原表外径 D2=400"
        );
        let mat = group
            .spec("repad_material")
            .ok_or("缺 repad_material 字段")?;
        assert_eq!(mat.linkage_group, "", "补强材料为独立分材字段不联动");
        let out_of_table = repad_field_spec_group(700, "补强圈", "Q345R");
        assert!(StandardsCatalog::find_reinforcing_pad(700).is_none());
        let out_of_table_type = out_of_table.spec("reinforce_type").ok_or("缺字段")?;
        assert!(
            out_of_table_type.default_source.contains("未命中原表"),
            "表外 DN 应明确标为未命中原表: {}",
            out_of_table_type.default_source,
        );
        let pad175 = StandardsCatalog::find_reinforcing_pad(175).ok_or("表 A.1 含 DN175")?;
        let pad225 = StandardsCatalog::find_reinforcing_pad(225).ok_or("表 A.1 含 DN225")?;
        assert_eq!(pad175.pad_od_mm, 350.0);
        assert_eq!(pad225.pad_od_mm, 440.0);
        Ok(())
    }

    /// 三段规格组默认值全部通过校验（校验横幅常态不显示）
    #[test]
    fn migration_groups_defaults_pass_validation() -> Result<(), String> {
        for g in [
            manhole_field_spec_group("21518", "RF", 450, 2.5),
            nozzle_flange_field_spec_group(
                FlangeStandard::Hgt20592_2009,
                "HG/T 20592-2009",
                FlangeType::WeldNeck,
                16.0,
                150,
                "16MnIII",
            ),
            repad_field_spec_group(200, "补强圈", "Q345R"),
        ] {
            let mut vals = FieldValues::new();
            for f in &g.fields {
                vals.0.insert(f.code.clone(), f.default.clone());
            }
            assert!(
                g.validate(&vals).is_empty(),
                "组 {} 默认值不应触发校验: {:?}",
                g.name,
                g.validate(&vals)
            );
        }
        Ok(())
    }
}
