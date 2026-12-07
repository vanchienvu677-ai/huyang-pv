//! 法兰单向级联事务引擎与换热器浮头法兰 / 勾圈选型下拉链
//!
//! 解决法兰/管口与设备法兰弹窗 10 项缺陷中的核心状态链问题：
//! 1. 管法兰标准代号精确解析（HG/T 20623A/B 严格区分，未注明 A/B 不静默归 A）；
//! 2. 单向级联：`标准体系 → 型式 → PN/Class（Class 下等效 MPa 只读）→ DN → 密封面 → 管系列 I/II → SCH 壁厚 → 垫片/螺柱摘要`；
//! 3. 所有输入方式（下拉 / DragValue / 快捷按钮 / 三视图型式选择器）统一触发同一级联刷新标记；
//! 4. 设备法兰编辑态从 `MainPartExtraMeta` 原样回填 + 密封面变更刷新派生尺寸 + 校验报错阻断保存；
//! 5. 打通 `heat_exchanger_tables.rs` 已入库的 GB/T 29465-2023 浮头壳/盖法兰与 B 型对开勾圈选型下拉链。

use egui::{RichText, Ui};
use pv_model::MainPartExtraMeta;
use pv_standards::{
    FieldSpecGroup, FlangeStandard, FlangeType, PipeSeries, StandardsCatalog, UnifiedFlangeRecord,
    VesselFlangeType, find_gasket_standard,
};
use pv_ui_kit::theme;

use super::form_from_spec::SpecFormState;
use super::std_dropdown::{DropdownOption, searchable_std_dropdown_ui};

/// 管法兰标准下拉真源列表（与 `dialogs/mod.rs` 同口径）
pub const CASCADE_PIPE_FLANGE_STANDARDS: [(&str, &str, FlangeStandard, bool); 8] = [
    (
        "HG/T 20592-2009",
        "HG/T 20592-2009 (PN)",
        FlangeStandard::Hgt20592_2009,
        false,
    ),
    (
        "HG/T 20615-2009",
        "HG/T 20615-2009 (Class)",
        FlangeStandard::Hgt20615_2009,
        true,
    ),
    (
        "HG/T 20623A-2009",
        "HG/T 20623A-2009 (大口径 A)",
        FlangeStandard::Hgt20623A_2009,
        true,
    ),
    (
        "HG/T 20623B-2009",
        "HG/T 20623B-2009 (大口径 B)",
        FlangeStandard::Hgt20623B_2009,
        true,
    ),
    (
        "GB/T 9124.1-2019",
        "GB/T 9124.1-2019 (PN)",
        FlangeStandard::Gb9124_1_2019,
        false,
    ),
    (
        "GB/T 9124.2-2019",
        "GB/T 9124.2-2019 (Class)",
        FlangeStandard::Gb9124_2_2019,
        true,
    ),
    (
        "SH/T 3406-2022 (PN)",
        "SH/T 3406-2022 (PN)",
        FlangeStandard::Hgt20592_2009,
        false,
    ),
    (
        "SH/T 3406-2022 (Class)",
        "SH/T 3406-2022 (Class)",
        FlangeStandard::Hgt20615_2009,
        true,
    ),
];

/// 管法兰标准代号解析结果（禁止 20623 模糊归 A）
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipeFlangeStdResolution {
    /// 精确命中或明确区分 A/B 后的已知标准
    Matched {
        canonical_code: &'static str,
        standard: FlangeStandard,
        is_class: bool,
    },
    /// 仅包含 `20623` 但未明确区分 A 或 B，禁止静默回退到 A
    AmbiguousHgt20623 { raw: String },
    /// 未知标准代号（保留原值，不参与标准查表）
    Unknown { raw: String },
}

/// 精确解析管法兰标准代号：
/// - 先精确匹配规范清单；
/// - 再精确识别 `20623B` → `HG/T 20623B-2009`、`20623A` → `HG/T 20623A-2009`；
/// - 含 `20623` 但缺 A/B 时返回 `AmbiguousHgt20623`，绝不静默归为 A！
#[must_use]
pub fn resolve_pipe_flange_standard_strict(raw: &str) -> PipeFlangeStdResolution {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return PipeFlangeStdResolution::Unknown { raw: String::new() };
    }
    if let Some((code, _, std_enum, is_cls)) = CASCADE_PIPE_FLANGE_STANDARDS
        .iter()
        .find(|(c, _, _, _)| c.eq_ignore_ascii_case(trimmed))
    {
        return PipeFlangeStdResolution::Matched {
            canonical_code: code,
            standard: *std_enum,
            is_class: *is_cls,
        };
    }
    let up = trimmed.to_ascii_uppercase();
    if up.contains("20623") {
        let has_b = up.contains("20623B") || up.contains("20623-B") || up.contains("20623 B");
        let has_a = up.contains("20623A") || up.contains("20623-A") || up.contains("20623 A");
        if has_b && !has_a {
            return PipeFlangeStdResolution::Matched {
                canonical_code: "HG/T 20623B-2009",
                standard: FlangeStandard::Hgt20623B_2009,
                is_class: true,
            };
        }
        if has_a && !has_b {
            return PipeFlangeStdResolution::Matched {
                canonical_code: "HG/T 20623A-2009",
                standard: FlangeStandard::Hgt20623A_2009,
                is_class: true,
            };
        }
        return PipeFlangeStdResolution::AmbiguousHgt20623 {
            raw: trimmed.to_string(),
        };
    }
    if up.contains("3406") {
        if up.contains("CLASS") {
            return PipeFlangeStdResolution::Matched {
                canonical_code: "SH/T 3406-2022 (Class)",
                standard: FlangeStandard::Hgt20615_2009,
                is_class: true,
            };
        }
        return PipeFlangeStdResolution::Matched {
            canonical_code: "SH/T 3406-2022 (PN)",
            standard: FlangeStandard::Hgt20592_2009,
            is_class: false,
        };
    }
    if up.contains("9124.2") {
        return PipeFlangeStdResolution::Matched {
            canonical_code: "GB/T 9124.2-2019",
            standard: FlangeStandard::Gb9124_2_2019,
            is_class: true,
        };
    }
    if up.contains("9124.1") || up.contains("9124") {
        return PipeFlangeStdResolution::Matched {
            canonical_code: "GB/T 9124.1-2019",
            standard: FlangeStandard::Gb9124_1_2019,
            is_class: false,
        };
    }
    if up.contains("20615") || up.contains("B16.5") {
        return PipeFlangeStdResolution::Matched {
            canonical_code: "HG/T 20615-2009",
            standard: FlangeStandard::Hgt20615_2009,
            is_class: true,
        };
    }
    if up.contains("20592") {
        return PipeFlangeStdResolution::Matched {
            canonical_code: "HG/T 20592-2009",
            standard: FlangeStandard::Hgt20592_2009,
            is_class: false,
        };
    }
    PipeFlangeStdResolution::Unknown {
        raw: trimmed.to_string(),
    }
}

/// Class 磅级 → 只读等效公称压力 PN（MPa）
#[must_use]
pub const fn class_rating_to_equivalent_mpa(class_rating: u32) -> f64 {
    match class_rating {
        150 => 2.0,
        300 => 5.0,
        600 => 11.0,
        900 => 15.0,
        1500 => 26.0,
        2500 => 42.0,
        _ => 2.0,
    }
}

/// 常用管口 DN 标准序列（优先按所选标准/型式/等级过滤实际命中项）
const CANDIDATE_DNS: [u32; 25] = [
    15, 20, 25, 32, 40, 50, 65, 80, 100, 125, 150, 200, 250, 300, 350, 400, 450, 500, 600, 700,
    800, 900, 1000, 1200, 1400,
];

/// 按 `(标准代号, 法兰型式, 压力)` 过滤标准表中实际命中的 DN 列表（未命中时返回空表）
#[must_use]
pub fn available_standard_dns(
    standard_code: &str,
    flange_type: FlangeType,
    query_pressure: f64,
) -> Vec<u32> {
    if query_pressure <= 0.0 {
        return Vec::new();
    }
    CANDIDATE_DNS
        .iter()
        .copied()
        .filter(|&dn| {
            StandardsCatalog::find_flange_by_standard_name(
                standard_code,
                flange_type,
                query_pressure,
                f64::from(dn),
            )
            .is_some()
        })
        .collect()
}

/// 按所选配管系列计算有效管外径 OD（mm）与展示文案（如 DN100：A=114.3 mm / B=108.0 mm）
#[must_use]
pub fn resolve_pipe_series_od_mm(
    dn_mm: u32,
    pipe_series: &str,
    is_class_std: bool,
) -> (PipeSeries, Option<f64>) {
    let series = match pipe_series.trim().to_ascii_uppercase().as_str() {
        "A" | "I" | "SERIES_I" => PipeSeries::SeriesA,
        "B" | "II" | "SERIES_II" => PipeSeries::SeriesB,
        _ if is_class_std => PipeSeries::SeriesA,
        _ => PipeSeries::SeriesB,
    };
    let od = StandardsCatalog::lookup_pipe_od_by_series(dn_mm, series);
    (series, od)
}

/// 联动推导配对垫片与螺柱规格摘要（依据命中法兰记录与所选密封面）
#[must_use]
pub fn cascade_gasket_stud_summary(
    rec: Option<&UnifiedFlangeRecord>,
    facing: &str,
    is_class_std: bool,
    class_rating: u32,
    dn_mm: u32,
) -> String {
    let Some(flg) = rec else {
        return "当前规格未命中标准表，垫片与螺柱按自定义非标处理".to_string();
    };
    let bolt_dia: f64 = flg
        .bolt_spec
        .trim()
        .trim_start_matches(['M', 'm'])
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse::<f64>()
        .unwrap_or(16.0);
    let base_stud = StandardsCatalog::calc_nbt47027_stud(bolt_dia, flg.flange_thickness, 3.0, 0.0);
    let stud_len =
        StandardsCatalog::stud_length_for_facing_mm(base_stud.estimated_length_mm, facing);
    let gasket_desc = if is_class_std {
        StandardsCatalog::find_class_spiral_gasket(
            u16::try_from(class_rating).unwrap_or(150),
            dn_mm,
        )
        .map_or_else(
            || format!("Class {class_rating} {facing} 垫片"),
            |cg| {
                format!(
                    "{} CL{} ({:.1}/{:.1}×{:.1} mm)",
                    cg.standard,
                    cg.class_rating,
                    cg.inner_ring_id_mm,
                    cg.outer_ring_od_mm,
                    cg.thickness_mm
                )
            },
        )
    } else if facing.eq_ignore_ascii_case("RJ") {
        StandardsCatalog::find_ring_joint_gasket(&format!("DN{dn_mm}")).map_or_else(
            || "HG/T 20612 金属环垫".to_string(),
            |rj| {
                format!(
                    "{} {} (P={:.1}×H{:.1} mm)",
                    rj.standard, rj.ring_number, rj.pitch_dia_mm, rj.height_h_mm
                )
            },
        )
    } else {
        let prefer_spiral = !facing.eq_ignore_ascii_case("FF");
        find_gasket_standard(dn_mm, prefer_spiral).map_or_else(
            || format!("HG/T 20610/20606 {facing} 垫片"),
            |g| {
                format!(
                    "{} {} ({:.0}/{:.0}×{:.1} mm)",
                    g.standard, g.gasket_type, g.inner_dia_mm, g.outer_ring_od_mm, g.thickness_mm
                )
            },
        )
    };
    format!(
        "配对紧固件：{}×{} (L≈{:.0} mm) | 推荐垫片：{gasket_desc}",
        flg.bolt_count, flg.bolt_spec, stud_len
    )
}

/// 管口法兰单向级联 UI 区块输入（封装为结构体避免 `too_many_arguments`）
pub struct PipeSeriesScheduleUiArgs<'a> {
    pub dn_mm: u32,
    pub is_class_std: bool,
    pub pipe_series: &'a mut String,
    pub pipe_schedule: &'a mut String,
    pub wall_thickness_mm: &'a mut f64,
    pub std_flg: Option<&'a UnifiedFlangeRecord>,
    pub facing: &'a str,
    pub class_rating: u32,
}

/// 在管口 Tab 0 渲染「配管外径系列 I/II + SCH 壁厚系列 + 垫片/螺柱联动摘要」
///
/// 返回 `true` 表示本帧修改了管系列或 SCH 壁厚。
pub fn render_pipe_series_and_schedule_ui(ui: &mut Ui, args: PipeSeriesScheduleUiArgs<'_>) -> bool {
    let mut changed = false;
    let dn = args.dn_mm;
    let od_a = StandardsCatalog::lookup_pipe_od_by_series(dn, PipeSeries::SeriesA);
    let od_b = StandardsCatalog::lookup_pipe_od_by_series(dn, PipeSeries::SeriesB);
    let (eff_series, eff_od) =
        resolve_pipe_series_od_mm(dn, args.pipe_series.as_str(), args.is_class_std);

    ui.label("配管外径系列:");
    ui.horizontal_wrapped(|ui| {
        let series_opts = [
            DropdownOption {
                code: "",
                label: "自动（随法兰体系）".to_string(),
                summary: if args.is_class_std {
                    format!(
                        "Class 默认 I 系列 Φ{}",
                        od_a.map_or_else(|| "—".to_string(), |v| format!("{v:.1}"))
                    )
                } else {
                    format!(
                        "PN 默认 II 系列 Φ{}",
                        od_b.map_or_else(|| "—".to_string(), |v| format!("{v:.1}"))
                    )
                },
                disabled: false,
                disabled_reason: "",
            },
            DropdownOption {
                code: "A",
                label: "A（I 系列 / 英制大外径）".to_string(),
                summary: od_a.map_or_else(
                    || "当前 DN 无表值".to_string(),
                    |v| format!("OD = Φ{v:.1} mm"),
                ),
                disabled: false,
                disabled_reason: "",
            },
            DropdownOption {
                code: "B",
                label: "B（II 系列 / 国内公制）".to_string(),
                summary: od_b.map_or_else(
                    || "当前 DN 无表值".to_string(),
                    |v| format!("OD = Φ{v:.1} mm"),
                ),
                disabled: false,
                disabled_reason: "",
            },
        ];
        let cur_code = args.pipe_series.trim();
        let sel_lbl = match cur_code {
            "A" => format!(
                "A (I系列 Φ{})",
                od_a.map_or_else(|| "—".to_string(), |v| format!("{v:.1}"))
            ),
            "B" => format!(
                "B (II系列 Φ{})",
                od_b.map_or_else(|| "—".to_string(), |v| format!("{v:.1}"))
            ),
            _ => format!(
                "自动 ({} Φ{})",
                match eff_series {
                    PipeSeries::SeriesA => "I系列",
                    PipeSeries::SeriesB => "II系列",
                },
                eff_od.map_or_else(|| "—".to_string(), |v| format!("{v:.1}"))
            ),
        };
        if let Some(code) = searchable_std_dropdown_ui(
            ui,
            "noz_pipe_series_dd",
            &sel_lbl,
            &series_opts,
            cur_code,
            188.0,
            true,
        ) {
            *args.pipe_series = code;
            changed = true;
        }
    });
    ui.end_row();

    ui.label("壁厚系列 SCH:");
    ui.horizontal_wrapped(|ui| {
        let sch_rec = pv_engine::lookup_pipe_schedule(dn);
        let mut sch_opts: Vec<DropdownOption<'_>> = vec![DropdownOption {
            code: "",
            label: "自定义 / 手动壁厚".to_string(),
            summary: format!("当前 δ = {:.1} mm", *args.wall_thickness_mm),
            disabled: false,
            disabled_reason: "",
        }];
        if let Some(sch) = sch_rec {
            for (code, wt) in [
                ("SCH20", sch.sch20_mm),
                ("SCH40 / STD", sch.sch40_mm),
                ("SCH80 / XS", sch.sch80_mm),
                ("SCH160", sch.sch160_mm),
            ] {
                if wt > 0.0 {
                    sch_opts.push(DropdownOption {
                        code,
                        label: code.to_string(),
                        summary: format!("{wt:.2} mm（取整 {:.0} mm）", wt.ceil().max(3.0)),
                        disabled: false,
                        disabled_reason: "",
                    });
                }
            }
        }
        let cur_sch = args.pipe_schedule.trim();
        let sch_lbl = if cur_sch.is_empty() {
            "自定义壁厚".to_string()
        } else {
            cur_sch.to_string()
        };
        if let Some(code) = searchable_std_dropdown_ui(
            ui,
            "noz_pipe_sch_dd",
            &sch_lbl,
            &sch_opts,
            cur_sch,
            165.0,
            true,
        ) {
            *args.pipe_schedule = code.clone();
            if let Some(sch) = sch_rec {
                let wt_opt = match code.as_str() {
                    "SCH20" => Some(sch.sch20_mm),
                    "SCH40 / STD" => Some(sch.sch40_mm),
                    "SCH80 / XS" => Some(sch.sch80_mm),
                    "SCH160" => Some(sch.sch160_mm),
                    _ => None,
                };
                if let Some(wt) = wt_opt.filter(|v| *v > 0.0) {
                    *args.wall_thickness_mm = wt.ceil().max(3.0);
                }
            }
            changed = true;
        }
        if let Some(od) = eff_od {
            let id_mm = (od - 2.0 * *args.wall_thickness_mm).max(0.0);
            ui.label(
                RichText::new(format!(
                    "Φ{od:.1}×{:.1} (ID {id_mm:.1})",
                    *args.wall_thickness_mm
                ))
                .size(10.0)
                .color(theme::TEXT_MUTED),
            );
        }
    });
    ui.end_row();

    let summary = cascade_gasket_stud_summary(
        args.std_flg,
        args.facing,
        args.is_class_std,
        args.class_rating,
        dn,
    );
    ui.label("垫片 / 螺柱联动:");
    ui.label(RichText::new(summary).size(10.2).color(theme::ACCENT_DARK));
    ui.end_row();
    changed
}

/// 设备法兰编辑态元数据还原结果（纯函数，修复 Bug 8：原样读取持久化字段，禁止猜型式与硬编码覆盖）
#[derive(Debug, Clone, PartialEq)]
pub struct VesselFlangeRestoredMeta {
    pub flange_type: VesselFlangeType,
    pub from_persisted_type: bool,
    pub paired_with_gasket: bool,
    pub gasket_thickness_mm: f64,
    pub bolt_dia_mm: f64,
    pub ring_thickness_mm: Option<f64>,
    pub neck_height_h2_mm: Option<f64>,
    pub straight_height_h1_mm: Option<f64>,
    pub fillet_r_mm: Option<f64>,
    pub facing_d_mm: Option<f64>,
    pub facing_f1_mm: Option<f64>,
    pub facing_f2_mm: Option<f64>,
    pub facing_f3_mm: Option<f64>,
    pub stud_length_mm: Option<f64>,
}

/// 从持久化的 `MainPartExtraMeta` 精确解析设备法兰型式（不猜测；仅在元数据缺失时返回 None）。
/// 匹配逻辑唯一真源在 `dialogs::flange_infer::vessel_flange_type_from_stored_label`。
#[must_use]
pub fn parse_persisted_vessel_flange_type(extra: &MainPartExtraMeta) -> Option<VesselFlangeType> {
    crate::dialogs::flange_infer::vessel_flange_type_from_stored_label(
        extra.flange_type_label.trim(),
        extra.flange_standard.trim(),
    )
}

/// 从 `MainPartExtraMeta` 原样恢复设备法兰编辑态字段（有持久化值时严格保留，不以默认值覆写）
#[must_use]
pub fn restore_vessel_flange_meta(
    extra: &MainPartExtraMeta,
    fallback_type: VesselFlangeType,
    fallback_bolt_dia_mm: f64,
) -> VesselFlangeRestoredMeta {
    let persisted_type = parse_persisted_vessel_flange_type(extra);
    let bolt_from_spec = extra
        .flange_bolt_spec
        .trim()
        .trim_start_matches(['M', 'm'])
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse::<f64>()
        .ok()
        .filter(|v| *v > 0.0);
    VesselFlangeRestoredMeta {
        flange_type: persisted_type.unwrap_or(fallback_type),
        from_persisted_type: persisted_type.is_some(),
        paired_with_gasket: extra.flange_paired_with_gasket.unwrap_or(false),
        gasket_thickness_mm: extra
            .flange_gasket_thickness_mm
            .filter(|v| *v > 0.0)
            .unwrap_or(4.5),
        bolt_dia_mm: extra
            .flange_bolt_dia_mm
            .filter(|v| *v > 0.0)
            .or(bolt_from_spec)
            .unwrap_or(fallback_bolt_dia_mm),
        ring_thickness_mm: extra.flange_ring_thickness_mm.filter(|v| *v > 0.0),
        neck_height_h2_mm: extra.flange_neck_height_h2_mm.filter(|v| *v >= 0.0),
        straight_height_h1_mm: extra.flange_straight_height_h1_mm.filter(|v| *v >= 0.0),
        fillet_r_mm: extra.flange_fillet_r_mm.filter(|v| *v >= 0.0),
        facing_d_mm: extra.flange_facing_d_mm.filter(|v| *v > 0.0),
        facing_f1_mm: extra.flange_facing_f1_mm.filter(|v| *v >= 0.0),
        facing_f2_mm: extra.flange_facing_f2_mm.filter(|v| *v >= 0.0),
        facing_f3_mm: extra.flange_facing_f3_mm.filter(|v| *v >= 0.0),
        stud_length_mm: extra.flange_stud_length_mm.filter(|v| *v > 0.0),
    }
}

/// 设备法兰编辑态最终还原结果：侧表覆写优先，缺失细部回退按型式推导的标准默认（全部为具体值）
#[derive(Debug, Clone, PartialEq)]
pub struct VesselFlangeRestoredFull {
    pub flange_type: VesselFlangeType,
    pub paired_with_gasket: bool,
    pub gasket_thickness_mm: f64,
    pub bolt_dia_mm: f64,
    pub ring_thickness_mm: f64,
    pub neck_height_h2_mm: f64,
    pub straight_height_h1_mm: f64,
    pub fillet_r_mm: f64,
    pub facing_d_mm: f64,
    pub facing_f1_mm: f64,
    pub facing_f2_mm: f64,
    pub facing_f3_mm: f64,
    pub stud_length_mm: f64,
}

/// 把侧表覆写合并到按当前型式推导的标准默认细部上（`unwrap_or(base)` 语义下沉，收敛调用点行数）
#[must_use]
pub fn merge_vessel_flange_details(
    r: VesselFlangeRestoredMeta,
    base: crate::dialogs::VesselFlangeDetailDefaults,
) -> VesselFlangeRestoredFull {
    VesselFlangeRestoredFull {
        flange_type: r.flange_type,
        paired_with_gasket: r.paired_with_gasket,
        gasket_thickness_mm: r.gasket_thickness_mm,
        bolt_dia_mm: r.bolt_dia_mm,
        ring_thickness_mm: r.ring_thickness_mm.unwrap_or(base.ring_thickness_mm),
        neck_height_h2_mm: r.neck_height_h2_mm.unwrap_or(base.neck_height_h2_mm),
        straight_height_h1_mm: r
            .straight_height_h1_mm
            .unwrap_or(base.straight_height_h1_mm),
        fillet_r_mm: r.fillet_r_mm.unwrap_or(base.fillet_r_mm),
        facing_d_mm: r.facing_d_mm.unwrap_or(base.facing_d_mm),
        facing_f1_mm: r.facing_f1_mm.unwrap_or(base.facing_f1_mm),
        facing_f2_mm: r.facing_f2_mm.unwrap_or(base.facing_f2_mm),
        facing_f3_mm: r.facing_f3_mm.unwrap_or(base.facing_f3_mm),
        stud_length_mm: r.stud_length_mm.unwrap_or(base.stud_length_mm),
    }
}

/// 设备法兰保存前完整性校验（修复 Bug 10：非空错误必须阻断保存按钮）
#[must_use]
pub fn validate_vessel_flange_dialog(
    name: &str,
    di_mm: f64,
    do_mm: f64,
    height_mm: f64,
    ring_thickness_mm: f64,
    spec_group: &FieldSpecGroup,
    spec_form: &SpecFormState,
) -> Vec<String> {
    let mut errs = Vec::new();
    if name.trim().is_empty() {
        errs.push("法兰名称不能为空".to_string());
    }
    if di_mm <= 0.0 {
        errs.push("公称内径 Di 必须大于 0".to_string());
    }
    if do_mm <= di_mm {
        errs.push(format!(
            "法兰外径 Do ({do_mm:.1} mm) 必须大于公称内径 Di ({di_mm:.1} mm)"
        ));
    }
    if height_mm <= 0.0 {
        errs.push("法兰总高 H 必须大于 0".to_string());
    }
    if ring_thickness_mm > height_mm + 1e-6 {
        errs.push(format!(
            "法兰盘厚 C ({ring_thickness_mm:.1} mm) 不能大于法兰总高 H ({height_mm:.1} mm)"
        ));
    }
    errs.extend(spec_group.validate(&spec_form.values));
    errs
}
