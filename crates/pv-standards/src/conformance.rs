//! 标准件尺寸符合性比对与非标偏差引擎
//!
//! 针对 13 类压力容器常见标准件（管法兰、设备法兰、垫片、封头、鞍座、支腿、耳座、
//! 刚性环/加强圈、吊耳、人手孔、视镜、膨胀节、弯头管件），将实际三维/建模尺寸逐项比对
//! 官方标准原表，输出 `StandardConformance` 枚举及 BOM 标准号/偏差摘要展示文本。

use crate::accessories::{
    EarLugSupportRecord, ExpansionJointStandardRecord, LegSupportRecord, LiftingLugRecord,
    SightGlassRecord,
};
use crate::component_tables::{GasketStandardRecord, ManholeHandholeRecord};
use crate::elbow::ElbowSpec;
use crate::flange::UnifiedFlangeRecord;
use crate::head::types::{HeadSpecRecord, HeadStandardType};
use crate::pipe_fittings::Elbow45Spec;
use crate::rigid_ring::RigidRingSupportRecord;
use crate::saddle::types::SaddleStandardRecord;
use crate::structural_steel::StructuralSectionRecord;
use crate::support_details::{EarLugDetailRecord, LegSupportDetailRecord};
use crate::vessel_flange::VesselFlangeRecord;
use crate::vessel_gaskets::VesselGasketRecord;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 关键尺寸允许工程容差（mm），超出该阈值即视为偏离标准
pub const STANDARD_CONFORMANCE_TOLERANCE_MM: f64 = 0.1;

/// 单项几何尺寸偏离记录
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DimDeviation {
    /// 偏离尺寸名称（如 `"外径D"`、`"总高H"`、`"直边高度h"`）
    pub field: String,
    /// 当前模型或人工录入的实际值（mm 或无量纲计数）
    pub actual_mm: f64,
    /// 对应官方标准原表标准值（mm 或无量纲计数）
    pub standard_mm: f64,
}

/// 标准件尺寸符合性标定结论
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum StandardConformance {
    /// 与官方标准原表关键尺寸完全一致（误差 <= 0.1 mm）
    StandardExact {
        /// 官方标准编号及规格描述
        standard: String,
    },
    /// 以标准为基础局部调整尺寸（改制非标件）
    ModifiedFromStandard {
        /// 原参照官方标准编号
        base_standard: String,
        /// 逐项超差尺寸明细
        deviations: Vec<DimDeviation>,
        /// 企业自编非标零件图号（可选）
        custom_drawing_no: Option<String>,
    },
    /// 完全按图加工或超出标准范围的定制非标件
    CustomNonStandard {
        /// 非标原因或依据说明
        reason: String,
        /// 企业自编非标零件图号（可选）
        custom_drawing_no: Option<String>,
    },
}

impl Default for StandardConformance {
    fn default() -> Self {
        Self::CustomNonStandard {
            reason: String::new(),
            custom_drawing_no: None,
        }
    }
}

impl StandardConformance {
    /// 是否为基于标准修改尺寸的非标件
    #[must_use]
    pub const fn is_modified(&self) -> bool {
        matches!(self, Self::ModifiedFromStandard { .. })
    }

    /// 是否完全符合官方标准
    #[must_use]
    pub const fn is_exact(&self) -> bool {
        matches!(self, Self::StandardExact { .. })
    }

    /// 是否为非标状态（包含改制与按图非标）
    #[must_use]
    pub const fn is_non_standard(&self) -> bool {
        !matches!(self, Self::StandardExact { .. })
    }

    /// 输出 BOM「图号/标准号」列文本：
    /// - 完全符合：`<标准号>`
    /// - 改自标准：`非标(改自 <标准号>)`
    /// - 完全按图：`非标(按图)`
    #[must_use]
    pub fn format_standard_column(&self) -> String {
        match self {
            Self::StandardExact { standard } => standard.clone(),
            Self::ModifiedFromStandard { base_standard, .. } => {
                format!("非标(改自 {base_standard})")
            }
            Self::CustomNonStandard { .. } => "非标(按图)".to_string(),
        }
    }

    /// 输出 BOM 偏差或非标原因摘要（如 `与标准不一致: 外径D=230≠标准220; 高度H=75≠标准52`）
    #[must_use]
    pub fn format_deviation_summary(&self) -> Option<String> {
        match self {
            Self::StandardExact { .. } => None,
            Self::ModifiedFromStandard {
                deviations,
                custom_drawing_no,
                ..
            } => {
                let parts: Vec<String> = deviations
                    .iter()
                    .map(|d| {
                        format!(
                            "{}={}≠标准{}",
                            d.field,
                            format_compact_num(d.actual_mm),
                            format_compact_num(d.standard_mm)
                        )
                    })
                    .collect();
                let body = if parts.is_empty() {
                    "已手工标记为改自标准非标件".to_string()
                } else {
                    format!("与标准不一致: {}", parts.join("; "))
                };
                if let Some(dwg) = custom_drawing_no
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    Some(format!("{body} [图号:{dwg}]"))
                } else {
                    Some(body)
                }
            }
            Self::CustomNonStandard {
                reason,
                custom_drawing_no,
            } => {
                let r = reason.trim();
                let dwg = custom_drawing_no
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                match (r.is_empty(), dwg) {
                    (false, Some(d)) => Some(format!("非标定制: {r} [图号:{d}]")),
                    (false, None) => Some(format!("非标定制: {r}")),
                    (true, Some(d)) => Some(format!("非标按图 [图号:{d}]")),
                    (true, None) => None,
                }
            }
        }
    }

    /// 获取企业自定义非标图号（若存在且非空）
    #[must_use]
    pub fn custom_drawing_no(&self) -> Option<&str> {
        match self {
            Self::StandardExact { .. } => None,
            Self::ModifiedFromStandard {
                custom_drawing_no, ..
            }
            | Self::CustomNonStandard {
                custom_drawing_no, ..
            } => custom_drawing_no
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
        }
    }
}

/// 构件级非标关键尺寸覆写与图号持久化载体（供前端解锁修改并由 BOM/2D 引擎读取）
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct StandardDimOverride {
    /// 强制标记为非标按图定制（即使未填写尺寸变化也按 `CustomNonStandard` 输出）
    pub force_custom_nonstandard: bool,
    /// 自定义非标原因说明
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_reason: Option<String>,
    /// 自定义企业零件图号
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_drawing_no: Option<String>,
    /// 实际内径 / 通径相关内径 d1（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inner_diameter_mm: Option<f64>,
    /// 实际外径 D / d2（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outer_diameter_mm: Option<f64>,
    /// 定位外环外径 d4（mm，缠绕垫等）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outer_ring_od_mm: Option<f64>,
    /// 螺栓孔中心圆直径 K / BCD（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bolt_circle_mm: Option<f64>,
    /// 螺栓孔径 L（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bolt_hole_dia_mm: Option<f64>,
    /// 螺栓数量 n
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bolt_count: Option<u32>,
    /// 法兰盘厚 C / 环厚 δc / 壁厚（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thickness_mm: Option<f64>,
    /// 总高 H / 高度（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height_mm: Option<f64>,
    /// 密封面直径 d（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sealing_diameter_mm: Option<f64>,
    /// 突面高度 f1（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facing_height_f1_mm: Option<f64>,
    /// 颈部/筒节/管外径（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub neck_od_mm: Option<f64>,
    /// 颈部/筒节/筋板壁厚（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub neck_thickness_mm: Option<f64>,
    /// 宽度 b / 底板宽（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_mm: Option<f64>,
    /// 长度 l / 底板长 / 视窗长（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length_mm: Option<f64>,
    /// 包角（度）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wrap_angle_deg: Option<f64>,
    /// 外伸长度 L / 吊耳悬臂长（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub projection_mm: Option<f64>,
    /// 销孔直径 / 销轴孔径（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_hole_dia_mm: Option<f64>,
    /// 弯曲半径 / 中心至端面尺寸 A（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bend_radius_mm: Option<f64>,
    /// 封头曲面内高 hi（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inner_depth_hi_mm: Option<f64>,
    /// 封头球面内半径 Ri（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crown_radius_mm: Option<f64>,
    /// 封头过渡转角内半径 r（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub knuckle_radius_mm: Option<f64>,
    /// 封头直边高度 h（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub straight_flange_mm: Option<f64>,
    /// 支腿型材主尺寸（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section_size_mm: Option<f64>,
    /// 膨胀节波高（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wave_height_mm: Option<f64>,
    /// 膨胀节波距（mm）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wave_pitch_mm: Option<f64>,
}

impl StandardDimOverride {
    /// 判断覆写记录是否完全为空
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.force_custom_nonstandard
            && self
                .custom_reason
                .as_deref()
                .is_none_or(|s| s.trim().is_empty())
            && self
                .custom_drawing_no
                .as_deref()
                .is_none_or(|s| s.trim().is_empty())
            && self.inner_diameter_mm.is_none()
            && self.outer_diameter_mm.is_none()
            && self.outer_ring_od_mm.is_none()
            && self.bolt_circle_mm.is_none()
            && self.bolt_hole_dia_mm.is_none()
            && self.bolt_count.is_none()
            && self.thickness_mm.is_none()
            && self.height_mm.is_none()
            && self.sealing_diameter_mm.is_none()
            && self.facing_height_f1_mm.is_none()
            && self.neck_od_mm.is_none()
            && self.neck_thickness_mm.is_none()
            && self.width_mm.is_none()
            && self.length_mm.is_none()
            && self.wrap_angle_deg.is_none()
            && self.projection_mm.is_none()
            && self.pin_hole_dia_mm.is_none()
            && self.bend_radius_mm.is_none()
            && self.inner_depth_hi_mm.is_none()
            && self.crown_radius_mm.is_none()
            && self.knuckle_radius_mm.is_none()
            && self.straight_flange_mm.is_none()
            && self.section_size_mm.is_none()
            && self.wave_height_mm.is_none()
            && self.wave_pitch_mm.is_none()
    }
}

fn format_compact_num(v: f64) -> String {
    if (v - v.round()).abs() < 0.01 {
        format!("{:.0}", v.round())
    } else {
        format!("{v:.1}")
    }
}

/// 比对单个正值尺寸（仅当 `actual` 为有效正数且 `standard > 0` 且偏差超过 `0.1 mm` 时记录偏差）
pub fn compare_dim(
    deviations: &mut Vec<DimDeviation>,
    field: &str,
    actual_mm: Option<f64>,
    standard_mm: f64,
) {
    if let Some(actual) = actual_mm
        && actual.is_finite()
        && standard_mm.is_finite()
        && actual > 0.0
        && standard_mm > 0.0
        && (actual - standard_mm).abs() > STANDARD_CONFORMANCE_TOLERANCE_MM
    {
        deviations.push(DimDeviation {
            field: field.to_string(),
            actual_mm: actual,
            standard_mm,
        });
    }
}

/// 比对允许为 0 的尺寸（如直边高度 h=0 vs 25，或长圆视窗长=0）
pub fn compare_dim_nonneg(
    deviations: &mut Vec<DimDeviation>,
    field: &str,
    actual_mm: Option<f64>,
    standard_mm: f64,
) {
    if let Some(actual) = actual_mm
        && actual.is_finite()
        && standard_mm.is_finite()
        && actual >= 0.0
        && standard_mm >= 0.0
        && (actual - standard_mm).abs() > STANDARD_CONFORMANCE_TOLERANCE_MM
    {
        deviations.push(DimDeviation {
            field: field.to_string(),
            actual_mm: actual,
            standard_mm,
        });
    }
}

/// 比对整数计数（如螺栓数、波数、层数）
pub fn compare_count(
    deviations: &mut Vec<DimDeviation>,
    field: &str,
    actual: Option<u32>,
    standard: u32,
) {
    if let Some(actual_n) = actual
        && actual_n != standard
        && standard > 0
    {
        deviations.push(DimDeviation {
            field: field.to_string(),
            actual_mm: f64::from(actual_n),
            standard_mm: f64::from(standard),
        });
    }
}

/// 统一收口函数：根据偏差与覆写标记生成最终 `StandardConformance`
#[must_use]
pub fn finalize_conformance(
    std_label: String,
    deviations: Vec<DimDeviation>,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let dwg = ov
        .and_then(|o| o.custom_drawing_no.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    if let Some(o) = ov
        && o.force_custom_nonstandard
    {
        let reason = o
            .custom_reason
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("已标记为非标按图定制")
            .to_string();
        return StandardConformance::CustomNonStandard {
            reason,
            custom_drawing_no: dwg,
        };
    }

    if deviations.is_empty() {
        StandardConformance::StandardExact {
            standard: std_label,
        }
    } else {
        StandardConformance::ModifiedFromStandard {
            base_standard: std_label,
            deviations,
            custom_drawing_no: dwg,
        }
    }
}

// ============================================================================
// 13 类标准件关键尺寸比对接口
// ============================================================================

/// 1. 管法兰（HG/T 20592 / 20615 / 20623 / ASME B16.5）尺寸符合性比对
#[must_use]
pub fn check_pipe_flange_conformance(
    std_rec: Option<&UnifiedFlangeRecord>,
    std_label: &str,
    ov: Option<&StandardDimOverride>,
    pipe_series_b: bool,
) -> StandardConformance {
    let Some(rec) = std_rec else {
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|o| o.custom_reason.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "超出管法兰标准表范围（按图定制）".to_string()),
            custom_drawing_no: ov.and_then(|o| o.custom_drawing_no.clone()),
        };
    };

    let mut deviations = Vec::new();
    if let Some(o) = ov {
        compare_dim(&mut deviations, "外径D", o.outer_diameter_mm, rec.flange_od);
        compare_dim(
            &mut deviations,
            "中心圆K",
            o.bolt_circle_mm,
            rec.bolt_circle,
        );
        compare_dim(
            &mut deviations,
            "法兰厚C",
            o.thickness_mm,
            rec.flange_thickness,
        );
        if let Some(total_height) = rec.total_height {
            compare_dim(&mut deviations, "高度H", o.height_mm, total_height);
        }
        compare_dim(
            &mut deviations,
            "孔径L",
            o.bolt_hole_dia_mm,
            rec.bolt_hole_dia,
        );
        compare_count(&mut deviations, "螺栓数n", o.bolt_count, rec.bolt_count);
        let std_pipe_od = if pipe_series_b {
            rec.pipe_od_b.or(rec.pipe_od)
        } else {
            rec.pipe_od
        };
        if let Some(std_pipe_od) = std_pipe_od {
            compare_dim(&mut deviations, "接管外径", o.neck_od_mm, std_pipe_od);
        }
        if let Some(rf_d) = rec.rf_diameter {
            compare_dim(&mut deviations, "密封面d", o.sealing_diameter_mm, rf_d);
        }
    }

    let label = if std_label.trim().is_empty() {
        let std_code = match rec.standard {
            crate::flange::FlangeStandard::Hgt20592_2009 => "HG/T 20592-2009",
            crate::flange::FlangeStandard::Hgt20615_2009 => "HG/T 20615-2009",
            crate::flange::FlangeStandard::Hgt20623A_2009 => "HG/T 20623A-2009",
            crate::flange::FlangeStandard::Hgt20623B_2009 => "HG/T 20623B-2009",
        };
        let type_code = match rec.flange_type {
            crate::flange::FlangeType::WeldNeck => "WN",
            crate::flange::FlangeType::SlipOn => "SO",
            crate::flange::FlangeType::PlateWeld => "PL",
            crate::flange::FlangeType::Blind => "BL",
            crate::flange::FlangeType::Integral => "IF",
            crate::flange::FlangeType::SocketWeld => "SW",
            crate::flange::FlangeType::Threaded => "Th",
            crate::flange::FlangeType::LooseRingWelded => "LFSE",
            crate::flange::FlangeType::LooseRingFlat => "PJ/SE",
            crate::flange::FlangeType::LongWeldNeck => "LWN",
        };
        format!(
            "{std_code} {type_code} {} DN{:.0}",
            rec.pressure_str, rec.dn_mm
        )
    } else {
        std_label.to_string()
    };
    finalize_conformance(label, deviations, ov)
}

/// 2. 设备法兰（NB/T 47021~47023-2012）实际尺寸快照
#[derive(Debug, Clone, Copy, Default)]
pub struct VesselFlangeActual {
    pub outer_diameter_mm: Option<f64>,
    pub bolt_circle_mm: Option<f64>,
    pub bolt_hole_dia_mm: Option<f64>,
    pub bolt_count: Option<u32>,
    pub thickness_c_mm: Option<f64>,
    pub total_height_h_mm: Option<f64>,
    pub rf_dia_d_mm: Option<f64>,
    pub rf_height_f1_mm: Option<f64>,
}

/// 2. 设备法兰尺寸符合性比对
#[must_use]
pub fn check_vessel_flange_conformance(
    std_rec: Option<&VesselFlangeRecord>,
    actual: VesselFlangeActual,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let Some(rec) = std_rec else {
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|o| o.custom_reason.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "非标设备法兰（超出 NB/T 47021~47023 表范围）".to_string()),
            custom_drawing_no: ov.and_then(|o| o.custom_drawing_no.clone()),
        };
    };

    let od = ov
        .and_then(|o| o.outer_diameter_mm)
        .or(actual.outer_diameter_mm);
    let bcd = ov.and_then(|o| o.bolt_circle_mm).or(actual.bolt_circle_mm);
    let hole = ov
        .and_then(|o| o.bolt_hole_dia_mm)
        .or(actual.bolt_hole_dia_mm);
    let bolts = ov.and_then(|o| o.bolt_count).or(actual.bolt_count);
    let thk = ov.and_then(|o| o.thickness_mm).or(actual.thickness_c_mm);
    let total_h = ov.and_then(|o| o.height_mm).or(actual.total_height_h_mm);
    let rf_d = ov
        .and_then(|o| o.sealing_diameter_mm)
        .or(actual.rf_dia_d_mm);
    let f1 = ov
        .and_then(|o| o.facing_height_f1_mm)
        .or(actual.rf_height_f1_mm);

    let mut deviations = Vec::new();
    compare_dim(&mut deviations, "外径D", od, rec.flange_od);
    compare_dim(&mut deviations, "中心圆K", bcd, rec.bolt_circle);
    compare_dim(&mut deviations, "孔径L", hole, rec.bolt_hole_dia);
    compare_count(&mut deviations, "螺栓数n", bolts, rec.bolt_count);
    compare_dim(&mut deviations, "法兰厚C", thk, rec.thickness_c);
    compare_dim(&mut deviations, "总高H", total_h, rec.total_height_h);
    compare_dim(&mut deviations, "密封面d", rf_d, rec.rf_dia_d);
    compare_dim(&mut deviations, "突面高度f1", f1, rec.rf_height_f1);

    let label = format!("{} {}", rec.standard, rec.spec_key);
    finalize_conformance(label, deviations, ov)
}

/// 3a. 管法兰垫片（HG/T 20610 / 20606 / 20633）尺寸符合性比对
#[must_use]
pub fn check_pipe_gasket_conformance(
    std_rec: Option<&GasketStandardRecord>,
    std_label: &str,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let Some(rec) = std_rec else {
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|o| o.custom_reason.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "超出管法兰垫片标准表范围（按图定制）".to_string()),
            custom_drawing_no: ov.and_then(|o| o.custom_drawing_no.clone()),
        };
    };

    let mut deviations = Vec::new();
    if let Some(o) = ov {
        compare_dim(
            &mut deviations,
            "内径d1",
            o.inner_diameter_mm,
            rec.inner_dia_mm,
        );
        compare_dim(
            &mut deviations,
            "密封外径d2",
            o.outer_diameter_mm,
            rec.sealing_od_mm,
        );
        compare_dim(
            &mut deviations,
            "定位外径d4",
            o.outer_ring_od_mm,
            rec.outer_ring_od_mm,
        );
        compare_dim(&mut deviations, "厚度δ", o.thickness_mm, rec.thickness_mm);
    }

    let label = if std_label.trim().is_empty() {
        format!("{} DN{}", rec.standard, rec.dn_mm)
    } else {
        std_label.to_string()
    };
    finalize_conformance(label, deviations, ov)
}

/// 3b. 设备法兰大口径垫片（NB/T 47024~47026）实际尺寸快照
#[derive(Debug, Clone, Copy, Default)]
pub struct VesselGasketActual {
    pub inner_dia_mm: Option<f64>,
    pub outer_dia_mm: Option<f64>,
    pub thickness_mm: Option<f64>,
}

/// 3b. 设备法兰大口径垫片尺寸符合性比对
#[must_use]
pub fn check_vessel_gasket_conformance(
    std_rec: Option<&VesselGasketRecord>,
    actual: VesselGasketActual,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let Some(rec) = std_rec else {
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|o| o.custom_reason.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "非标设备垫片（按图裁切）".to_string()),
            custom_drawing_no: ov.and_then(|o| o.custom_drawing_no.clone()),
        };
    };

    let id = ov.and_then(|o| o.inner_diameter_mm).or(actual.inner_dia_mm);
    let od = ov.and_then(|o| o.outer_diameter_mm).or(actual.outer_dia_mm);
    let thk = ov.and_then(|o| o.thickness_mm).or(actual.thickness_mm);

    let mut deviations = Vec::new();
    compare_dim(&mut deviations, "内径d1", id, rec.inner_dia_mm);
    compare_dim(&mut deviations, "外径d2", od, rec.outer_dia_mm);
    compare_dim(&mut deviations, "厚度δ", thk, rec.thickness_mm);

    let label = format!("{} DN{}", rec.standard, rec.dn_mm);
    finalize_conformance(label, deviations, ov)
}

/// 4. 封头实际关键尺寸快照（EHA / THA / HHA / SDH）
#[derive(Debug, Clone, Copy, Default)]
pub struct HeadActual {
    pub inner_diameter_mm: Option<f64>,
    pub straight_flange_mm: Option<f64>,
    pub inner_depth_hi_mm: Option<f64>,
    pub crown_radius_mm: Option<f64>,
    pub knuckle_radius_mm: Option<f64>,
}

/// 4. 封头尺寸符合性比对（GB/T 25198-2023）
#[must_use]
pub fn check_head_conformance(
    std_rec: Option<&HeadSpecRecord>,
    actual: HeadActual,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let Some(rec) = std_rec else {
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|o| o.custom_reason.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "非标内径封头（超出 GB/T 25198 模压规格系列）".to_string()),
            custom_drawing_no: ov.and_then(|o| o.custom_drawing_no.clone()),
        };
    };

    let di = ov
        .and_then(|o| o.inner_diameter_mm)
        .or(actual.inner_diameter_mm);
    let h = ov
        .and_then(|o| o.straight_flange_mm)
        .or(actual.straight_flange_mm);
    let hi = ov
        .and_then(|o| o.inner_depth_hi_mm)
        .or(actual.inner_depth_hi_mm);
    let ri = ov
        .and_then(|o| o.crown_radius_mm)
        .or(actual.crown_radius_mm);
    let r = ov
        .and_then(|o| o.knuckle_radius_mm)
        .or(actual.knuckle_radius_mm);

    let mut deviations = Vec::new();
    compare_dim(&mut deviations, "内径Di", di, rec.inner_diameter_di);
    compare_dim_nonneg(&mut deviations, "直边高度h", h, rec.straight_flange_h);
    compare_dim(&mut deviations, "曲面内高hi", hi, rec.inner_depth_hi);

    match rec.head_type {
        HeadStandardType::THA | HeadStandardType::THB => {
            compare_dim(&mut deviations, "球冠内半径Ri", ri, rec.inner_diameter_di);
            compare_dim(
                &mut deviations,
                "过渡转角内半径r",
                r,
                0.1 * rec.inner_diameter_di,
            );
        }
        HeadStandardType::HHA => {
            compare_dim(
                &mut deviations,
                "球面内半径Ri",
                ri,
                0.5 * rec.inner_diameter_di,
            );
        }
        HeadStandardType::SDH => {
            compare_dim(&mut deviations, "球冠内半径Ri", ri, rec.inner_diameter_di);
        }
        HeadStandardType::EHA | HeadStandardType::EHB => {}
    }

    let label = format!("{} {}{}", rec.standard, rec.head_type.code(), rec.dn_mm);
    finalize_conformance(label, deviations, ov)
}

/// 按用户选择的封头型式执行尺寸校核，避免 EHB / THB 静默命中 EHA / THA 内径基准行。
#[must_use]
pub fn check_head_conformance_for_type(
    head_type: HeadStandardType,
    std_rec: Option<&HeadSpecRecord>,
    actual: HeadActual,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let Some(rec) = std_rec.filter(|record| record.head_type == head_type) else {
        let reason = match head_type {
            HeadStandardType::EHB => {
                "EHB 以外径 Do 为基准，当前目录未录入可用于外径与名义厚度校核的参数化记录"
            }
            HeadStandardType::THB => "THB 以外径 Do 为基准，不能按 THA 内径基准记录校核",
            _ => "未找到该封头型式与直径对应的标准记录",
        };
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|override_spec| override_spec.custom_reason.clone())
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| reason.to_string()),
            custom_drawing_no: ov.and_then(|override_spec| override_spec.custom_drawing_no.clone()),
        };
    };

    check_head_conformance(Some(rec), actual, ov)
}

/// 5. 卧式鞍座实际尺寸快照
#[derive(Debug, Clone, Copy, Default)]
pub struct SaddleActual {
    /// 净高度 h = center_height_mm - 壳体参考半径（与建模弹窗按 parent_di * 0.5 换算对齐；传 None 时跳过净高比对）
    pub axis_height_h_mm: Option<f64>,
    /// 包角（度）
    pub wrap_angle_deg: Option<f64>,
    /// 底板/鞍座宽度 b1（mm）
    pub base_plate_len_b1_mm: Option<f64>,
    /// 底板横向总长 l1（mm）
    pub base_plate_width_b2_mm: Option<f64>,
}

/// 5. 鞍座尺寸符合性比对（NB/T 47065.1-2018）
#[must_use]
pub fn check_saddle_conformance(
    std_rec: Option<&SaddleStandardRecord>,
    actual: SaddleActual,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let Some(rec) = std_rec else {
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|o| o.custom_reason.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "非标鞍座（超出 NB/T 47065.1-2018 规格表）".to_string()),
            custom_drawing_no: ov.and_then(|o| o.custom_drawing_no.clone()),
        };
    };

    let h = ov.and_then(|o| o.height_mm).or(actual.axis_height_h_mm);
    let wrap = ov.and_then(|o| o.wrap_angle_deg).or(actual.wrap_angle_deg);
    let b1 = ov.and_then(|o| o.width_mm).or(actual.base_plate_len_b1_mm);
    let b2 = ov
        .and_then(|o| o.length_mm)
        .or(actual.base_plate_width_b2_mm);

    let mut deviations = Vec::new();
    compare_dim(&mut deviations, "中心净高h", h, rec.axis_height_h);
    compare_dim(&mut deviations, "包角", wrap, rec.wrap_angle_deg);
    compare_dim(&mut deviations, "底板宽度b1", b1, rec.base_plate_len_b1);
    compare_dim(&mut deviations, "底板长l1", b2, rec.base_plate_width_b2);

    let label = format!("{} {}", rec.standard, rec.model_key);
    finalize_conformance(label, deviations, ov)
}

/// 6. 支腿实际尺寸快照
#[derive(Debug, Clone, Copy, Default)]
pub struct LegSupportActual {
    pub section_size_mm: Option<f64>,
    pub height_mm: Option<f64>,
    pub base_width_mm: Option<f64>,
}

/// 6. 支腿尺寸符合性比对（NB/T 47065.2-2018）
#[must_use]
pub fn check_leg_support_conformance(
    std_rec: Option<&LegSupportRecord>,
    detail_rec: Option<&LegSupportDetailRecord>,
    actual: LegSupportActual,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let Some(rec) = std_rec else {
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|o| o.custom_reason.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "非标支腿（超出 NB/T 47065.2 型材系列）".to_string()),
            custom_drawing_no: ov.and_then(|o| o.custom_drawing_no.clone()),
        };
    };

    let sec = ov
        .and_then(|o| o.section_size_mm)
        .or(actual.section_size_mm);
    let h = ov.and_then(|o| o.height_mm).or(actual.height_mm);
    let base_b = ov.and_then(|o| o.width_mm).or(actual.base_width_mm);

    let mut deviations = Vec::new();
    compare_dim(&mut deviations, "型材主尺寸", sec, rec.section_size_mm);
    // 注：支腿工作高度 H 若由标准默认值修改且偏离标准基准高度时记录提示，工程上常调高/调低支腿
    compare_dim(&mut deviations, "高度H", h, rec.default_height_mm);
    if let Some(d) = detail_rec {
        compare_dim(&mut deviations, "底板边长B", base_b, d.base_plate_b_mm);
        if let Some(o) = ov {
            compare_dim(
                &mut deviations,
                "底板厚δb",
                o.thickness_mm,
                d.base_plate_thk_mm,
            );
        }
    }

    let label = format!("{} {}", rec.standard, rec.model_code);
    finalize_conformance(label, deviations, ov)
}

/// 7. 耳座实际尺寸快照
#[derive(Debug, Clone, Copy, Default)]
pub struct EarLugActual {
    pub base_width_mm: Option<f64>,
    pub base_length_mm: Option<f64>,
    pub height_mm: Option<f64>,
}

/// 7. 耳座尺寸符合性比对（NB/T 47065.3-2018）
#[must_use]
pub fn check_ear_lug_conformance(
    std_rec: Option<&EarLugSupportRecord>,
    detail_rec: Option<&EarLugDetailRecord>,
    actual: EarLugActual,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let Some(rec) = std_rec else {
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|o| o.custom_reason.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "非标耳座（按图组焊，无匹配 NB/T 47065.3 型号）".to_string()),
            custom_drawing_no: ov.and_then(|o| o.custom_drawing_no.clone()),
        };
    };

    let w = ov.and_then(|o| o.width_mm).or(actual.base_width_mm);
    let l = ov.and_then(|o| o.length_mm).or(actual.base_length_mm);
    let h = ov.and_then(|o| o.height_mm).or(actual.height_mm);

    let mut deviations = Vec::new();
    compare_dim(&mut deviations, "底板宽b", w, rec.base_width_mm);
    compare_dim(&mut deviations, "底板长l", l, rec.base_length_mm);
    compare_dim(&mut deviations, "耳座高h", h, rec.height_mm);
    if let Some(d) = detail_rec
        && let Some(o) = ov
    {
        compare_dim(
            &mut deviations,
            "底板厚δ1",
            o.thickness_mm,
            d.base_thk_d1_mm,
        );
        compare_dim(
            &mut deviations,
            "筋板厚δ2",
            o.neck_thickness_mm,
            d.rib_thk_d2_mm,
        );
    }

    let label = format!("{} {}", rec.standard, rec.model_code);
    finalize_conformance(label, deviations, ov)
}

/// 8a. 刚性环支座实际尺寸快照（NB/T 47065.5-2018）
#[derive(Debug, Clone, Copy, Default)]
pub struct RigidRingActual {
    pub ring_width_mm: Option<f64>,
    pub base_width_c_mm: Option<f64>,
    pub height_h_mm: Option<f64>,
    pub ring_thk_mm: Option<f64>,
    pub rib_thk_mm: Option<f64>,
}

/// 8a. 刚性环支座尺寸符合性比对
#[must_use]
pub fn check_rigid_ring_conformance(
    std_rec: Option<&RigidRingSupportRecord>,
    actual: RigidRingActual,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let Some(rec) = std_rec else {
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|o| o.custom_reason.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "非标刚性环支座（超出 NB/T 47065.5 表范围）".to_string()),
            custom_drawing_no: ov.and_then(|o| o.custom_drawing_no.clone()),
        };
    };

    let rw = ov.and_then(|o| o.width_mm).or(actual.ring_width_mm);
    let bw = ov.and_then(|o| o.length_mm).or(actual.base_width_c_mm);
    let h = ov.and_then(|o| o.height_mm).or(actual.height_h_mm);
    let rt = ov.and_then(|o| o.thickness_mm).or(actual.ring_thk_mm);
    let rib = ov.and_then(|o| o.neck_thickness_mm).or(actual.rib_thk_mm);

    let mut deviations = Vec::new();
    compare_dim(&mut deviations, "环宽a", rw, rec.ring_width_mm);
    compare_dim(&mut deviations, "底板宽C", bw, rec.base_width_c_mm);
    compare_dim(&mut deviations, "支座高H", h, rec.height_h_mm);
    compare_dim(&mut deviations, "环厚δc", rt, rec.ring_thk_mm);
    compare_dim(&mut deviations, "筋板厚δg", rib, rec.rib_thk_mm);

    let label = format!("NB/T 47065.5-2018 DN{} No.{}", rec.dn_mm, rec.no);
    finalize_conformance(label, deviations, ov)
}

/// 8b. 外/内压加强圈实际截面尺寸比对（GB/T 706 / GB/T 11263 热轧型钢）
#[must_use]
pub fn check_stiffening_ring_conformance(
    std_rec: Option<&StructuralSectionRecord>,
    actual_height_mm: Option<f64>,
    actual_web_thk_mm: Option<f64>,
    actual_flange_width_mm: Option<f64>,
    actual_flange_thk_mm: Option<f64>,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let Some(rec) = std_rec else {
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|o| o.custom_reason.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "按图卷制加强圈（扁钢或定制截面）".to_string()),
            custom_drawing_no: ov.and_then(|o| o.custom_drawing_no.clone()),
        };
    };

    let h = ov.and_then(|o| o.height_mm).or(actual_height_mm);
    let wt = ov.and_then(|o| o.thickness_mm).or(actual_web_thk_mm);
    let fw = ov.and_then(|o| o.width_mm).or(actual_flange_width_mm);
    let ft = ov
        .and_then(|o| o.neck_thickness_mm)
        .or(actual_flange_thk_mm);

    let mut deviations = Vec::new();
    compare_dim(&mut deviations, "截面高h", h, rec.height_h_mm);
    compare_dim(&mut deviations, "腹板厚d", wt, rec.web_thk_mm);
    compare_dim(&mut deviations, "翼缘宽b", fw, rec.width_b_mm);
    compare_dim(&mut deviations, "翼缘厚t", ft, rec.flange_thk_mm);

    let label = format!("{} {}", rec.standard, rec.designation);
    finalize_conformance(label, deviations, ov)
}

/// 9. 吊耳实际尺寸快照
#[derive(Debug, Clone, Copy, Default)]
pub struct LiftingLugActual {
    pub projection_mm: Option<f64>,
    pub thickness_or_dia_mm: Option<f64>,
    pub pin_hole_dia_mm: Option<f64>,
}

/// 9. 吊耳尺寸符合性比对（HG/T 21574-2018）
#[must_use]
pub fn check_lifting_lug_conformance(
    std_rec: Option<&LiftingLugRecord>,
    actual: LiftingLugActual,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let Some(rec) = std_rec else {
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|o| o.custom_reason.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "非标吊耳（超出 HG/T 21574-2018 载荷级）".to_string()),
            custom_drawing_no: ov.and_then(|o| o.custom_drawing_no.clone()),
        };
    };

    let proj = ov.and_then(|o| o.projection_mm).or(actual.projection_mm);
    let thk = ov
        .and_then(|o| o.thickness_mm)
        .or(actual.thickness_or_dia_mm);
    let hole = ov
        .and_then(|o| o.pin_hole_dia_mm)
        .or(actual.pin_hole_dia_mm);

    let mut deviations = Vec::new();
    compare_dim(&mut deviations, "外伸L", proj, rec.projection_mm);
    compare_dim(&mut deviations, "板厚/轴径", thk, rec.thickness_or_dia_mm);
    if rec.pin_hole_dia_mm > 0.0 {
        compare_dim(&mut deviations, "销孔径d", hole, rec.pin_hole_dia_mm);
    }

    let label = format!(
        "{} {}-{}t",
        rec.standard,
        rec.lug_code,
        format_compact_num(rec.rated_load_ton)
    );
    finalize_conformance(label, deviations, ov)
}

/// 10. 人孔/手孔实际尺寸快照
#[derive(Debug, Clone, Copy, Default)]
pub struct ManholeHandholeActual {
    pub flange_od_mm: Option<f64>,
    pub total_height_mm: Option<f64>,
    pub neck_od_mm: Option<f64>,
    pub neck_thk_mm: Option<f64>,
    pub bolt_circle_mm: Option<f64>,
    pub bolt_count: Option<u32>,
}

/// 10. 人手孔尺寸符合性比对（HG/T 21514~21535 / 21596~21599-2014）
#[must_use]
pub fn check_manhole_handhole_conformance(
    std_rec: Option<&ManholeHandholeRecord>,
    actual: ManholeHandholeActual,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let Some(rec) = std_rec else {
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|o| o.custom_reason.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "非标人/手孔（超出标准系列范围）".to_string()),
            custom_drawing_no: ov.and_then(|o| o.custom_drawing_no.clone()),
        };
    };

    let fod = ov.and_then(|o| o.outer_diameter_mm).or(actual.flange_od_mm);
    let h1 = ov.and_then(|o| o.height_mm).or(actual.total_height_mm);
    let nod = ov.and_then(|o| o.neck_od_mm).or(actual.neck_od_mm);
    let nthk = ov.and_then(|o| o.neck_thickness_mm).or(actual.neck_thk_mm);
    let bcd = ov.and_then(|o| o.bolt_circle_mm).or(actual.bolt_circle_mm);
    let bolts = ov.and_then(|o| o.bolt_count).or(actual.bolt_count);

    let mut deviations = Vec::new();
    compare_dim(&mut deviations, "法兰外径D", fod, rec.flange_od_mm);
    compare_dim(&mut deviations, "总高H1", h1, rec.total_height_mm);
    compare_dim(&mut deviations, "筒节外径", nod, rec.neck_od_mm);
    compare_dim(&mut deviations, "筒节壁厚", nthk, rec.neck_thk_mm);
    compare_dim(&mut deviations, "中心圆K", bcd, rec.bolt_circle_mm);
    compare_count(&mut deviations, "螺栓数n", bolts, rec.bolt_count);

    let label = format!("{} DN{}", rec.standard, rec.dn_mm);
    finalize_conformance(label, deviations, ov)
}

/// 11. 视镜实际尺寸快照
#[derive(Debug, Clone, Copy, Default)]
pub struct SightGlassActual {
    pub outer_dia_or_width_mm: Option<f64>,
    pub slot_length_mm: Option<f64>,
    pub bolt_count: Option<u32>,
}

/// 11. 视镜尺寸符合性比对（NB/T 47017-2011 / HG/T 21619~21620）
#[must_use]
pub fn check_sight_glass_conformance(
    std_rec: Option<&SightGlassRecord>,
    actual: SightGlassActual,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let Some(rec) = std_rec else {
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|o| o.custom_reason.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "非标视镜（超出标准 DN/PN 规格表）".to_string()),
            custom_drawing_no: ov.and_then(|o| o.custom_drawing_no.clone()),
        };
    };

    let od = ov
        .and_then(|o| o.outer_diameter_mm)
        .or(actual.outer_dia_or_width_mm);
    let slot = ov.and_then(|o| o.length_mm).or(actual.slot_length_mm);
    let bolts = ov.and_then(|o| o.bolt_count).or(actual.bolt_count);

    let mut deviations = Vec::new();
    compare_dim(&mut deviations, "外径/宽D", od, rec.outer_dia_or_width_mm);
    if rec.is_oblong {
        compare_dim(&mut deviations, "视窗长度L", slot, rec.slot_length_mm);
    }
    compare_count(&mut deviations, "螺栓数n", bolts, rec.bolt_count);

    let label = format!("{} DN{} PN{}", rec.standard, rec.dn_mm, rec.pn_bar);
    finalize_conformance(label, deviations, ov)
}

/// 12. 金属波纹管膨胀节实际尺寸快照
#[derive(Debug, Clone, Copy, Default)]
pub struct ExpansionJointActual {
    pub wave_height_mm: Option<f64>,
    pub wave_pitch_mm: Option<f64>,
    pub ply_count: Option<u32>,
}

/// 12. 膨胀节尺寸符合性比对（GB/T 16749-2018）
#[must_use]
pub fn check_expansion_joint_conformance(
    std_rec: Option<&ExpansionJointStandardRecord>,
    actual: ExpansionJointActual,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let Some(rec) = std_rec else {
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|o| o.custom_reason.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "非标膨胀节（超出 GB/T 16749-2018 系列 DN）".to_string()),
            custom_drawing_no: ov.and_then(|o| o.custom_drawing_no.clone()),
        };
    };

    let wh = ov.and_then(|o| o.wave_height_mm).or(actual.wave_height_mm);
    let wp = ov.and_then(|o| o.wave_pitch_mm).or(actual.wave_pitch_mm);

    let mut deviations = Vec::new();
    compare_dim(&mut deviations, "波高", wh, rec.wave_height_mm);
    compare_dim(&mut deviations, "波距", wp, rec.wave_pitch_mm);
    compare_count(
        &mut deviations,
        "波纹层数",
        actual.ply_count,
        rec.recommended_plies,
    );

    let label = format!("{} DN{}", rec.standard, rec.dn_mm);
    finalize_conformance(label, deviations, ov)
}

/// 13a. 90° 对焊弯头（GB/T 12459-2017 / 2025）尺寸符合性比对
#[must_use]
pub fn check_elbow_conformance(
    std_rec: Option<&ElbowSpec>,
    std_label: &str,
    is_short_radius: bool,
    series_ii: bool,
    actual_od_mm: Option<f64>,
    actual_bend_radius_mm: Option<f64>,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let Some(rec) = std_rec else {
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|o| o.custom_reason.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "非标弯头管件（超出标准 DN 范围）".to_string()),
            custom_drawing_no: ov.and_then(|o| o.custom_drawing_no.clone()),
        };
    };

    let std_od = if series_ii && rec.od_series_ii_mm > 0.0 {
        rec.od_series_ii_mm
    } else {
        rec.od_series_i_mm
    };
    let std_r = if is_short_radius && rec.short_radius_a_mm > 0.0 {
        rec.short_radius_a_mm
    } else {
        rec.long_radius_a_mm
    };

    let od = ov.and_then(|o| o.outer_diameter_mm).or(actual_od_mm);
    let bend_r = ov.and_then(|o| o.bend_radius_mm).or(actual_bend_radius_mm);

    let mut deviations = Vec::new();
    compare_dim(&mut deviations, "管外径OD", od, std_od);
    compare_dim(&mut deviations, "弯曲半径R", bend_r, std_r);

    let label = if std_label.trim().is_empty() {
        format!("GB/T 12459-2017 DN{}", rec.dn_mm)
    } else {
        std_label.to_string()
    };
    finalize_conformance(label, deviations, ov)
}

/// 13b. 45° 弯头（GB/T 12459-2025）尺寸符合性比对
#[must_use]
pub fn check_elbow45_conformance(
    std_rec: Option<&Elbow45Spec>,
    actual_od_mm: Option<f64>,
    actual_center_to_end_b_mm: Option<f64>,
    ov: Option<&StandardDimOverride>,
) -> StandardConformance {
    let Some(rec) = std_rec else {
        return StandardConformance::CustomNonStandard {
            reason: ov
                .and_then(|o| o.custom_reason.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "非标 45° 弯头管件".to_string()),
            custom_drawing_no: ov.and_then(|o| o.custom_drawing_no.clone()),
        };
    };

    let od = ov.and_then(|o| o.outer_diameter_mm).or(actual_od_mm);
    let b = ov
        .and_then(|o| o.bend_radius_mm)
        .or(actual_center_to_end_b_mm);

    let mut deviations = Vec::new();
    compare_dim(&mut deviations, "管外径OD", od, rec.od_a_mm);
    compare_dim(&mut deviations, "端面至中心B", b, rec.center_to_end_b_mm);

    let label = format!("{} DN{}", rec.standard, rec.dn_mm);
    finalize_conformance(label, deviations, ov)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pipe_flange_exact_and_modified_formats() -> Result<(), String> {
        let rec = crate::StandardsCatalog::find_flange_20592_wn(16.0, 100.0)
            .ok_or_else(|| "缺少 DN100 PN16 WN 标准记录".to_string())?;
        let exact =
            check_pipe_flange_conformance(Some(rec), "HG/T 20592-2009 WN PN16 DN100", None, false);
        assert!(exact.is_exact());
        assert_eq!(
            exact.format_standard_column(),
            "HG/T 20592-2009 WN PN16 DN100"
        );
        assert!(exact.format_deviation_summary().is_none());

        let ov = StandardDimOverride {
            outer_diameter_mm: Some(rec.flange_od + 10.0),
            height_mm: rec.total_height.map(|height| height + 23.0),
            ..Default::default()
        };
        let modified =
            check_pipe_flange_conformance(Some(rec), "HG/T 20592-2009", Some(&ov), false);
        assert!(modified.is_modified());
        assert_eq!(
            modified.format_standard_column(),
            "非标(改自 HG/T 20592-2009)"
        );
        let summary = modified
            .format_deviation_summary()
            .ok_or_else(|| "应输出偏差详情".to_string())?;
        assert!(summary.contains("与标准不一致:"));
        assert!(summary.contains("外径D="));
        assert!(summary.contains("高度H="));
        Ok(())
    }

    #[test]
    fn test_tolerance_boundary_within_0_1mm_is_exact() -> Result<(), String> {
        let rec = crate::StandardsCatalog::find_head_eha(1200)
            .ok_or_else(|| "缺少 EHA1200 封头记录".to_string())?;
        let exact = check_head_conformance(
            Some(rec),
            HeadActual {
                inner_diameter_mm: Some(1200.05),
                straight_flange_mm: Some(25.08),
                ..Default::default()
            },
            None,
        );
        assert!(exact.is_exact(), "0.1mm 容差内应判为标准一致");

        let modified = check_head_conformance(
            Some(rec),
            HeadActual {
                inner_diameter_mm: Some(1200.0),
                straight_flange_mm: Some(40.0),
                ..Default::default()
            },
            None,
        );
        assert!(modified.is_modified());
        assert_eq!(
            modified.format_standard_column(),
            "非标(改自 GB/T 25198-2023 EHA1200)"
        );
        let wrong_type = check_head_conformance_for_type(
            HeadStandardType::EHB,
            Some(rec),
            HeadActual {
                inner_diameter_mm: Some(1200.0),
                straight_flange_mm: Some(25.0),
                ..Default::default()
            },
            None,
        );
        assert!(!wrong_type.is_exact());
        assert!(wrong_type.format_deviation_summary().is_some());
        Ok(())
    }

    #[test]
    fn test_all_13_standard_part_checkers_cover_exact_and_nonstandard() -> Result<(), String> {
        let cat_head = crate::StandardsCatalog::find_head_tha(1000)
            .ok_or_else(|| "缺少 THA1000".to_string())?;
        assert!(
            check_head_conformance(
                Some(cat_head),
                HeadActual {
                    inner_diameter_mm: Some(1000.0),
                    crown_radius_mm: Some(900.0),
                    ..Default::default()
                },
                None
            )
            .is_modified()
        );

        let vf = crate::StandardsCatalog::find_vessel_flange(
            crate::VesselFlangeType::TypeAFlatWeld,
            10,
            1000,
        );
        if let Some(rec) = vf {
            let status = check_vessel_flange_conformance(
                Some(rec),
                VesselFlangeActual {
                    outer_diameter_mm: Some(rec.flange_od + 20.0),
                    ..Default::default()
                },
                None,
            );
            assert!(status.is_modified());
        }

        let custom = check_pipe_gasket_conformance(None, "", None);
        assert_eq!(custom.format_standard_column(), "非标(按图)");

        let saddle = crate::StandardsCatalog::find_saddle("BI", 120, 1200);
        if let Some(s) = saddle {
            let st = check_saddle_conformance(
                Some(s),
                SaddleActual {
                    wrap_angle_deg: Some(150.0),
                    ..Default::default()
                },
                None,
            );
            assert!(st.is_modified());
        }

        let leg = crate::StandardsCatalog::find_leg_support("B", 114.0);
        if let Some(l) = leg {
            assert!(
                check_leg_support_conformance(
                    Some(l),
                    None,
                    LegSupportActual {
                        section_size_mm: Some(l.section_size_mm),
                        height_mm: Some(l.default_height_mm),
                        ..Default::default()
                    },
                    None
                )
                .is_exact()
            );
        }

        let ear = crate::EAR_LUG_SUPPORT_STANDARDS.first();
        if let Some(e) = ear {
            assert!(
                check_ear_lug_conformance(
                    Some(e),
                    None,
                    EarLugActual {
                        base_width_mm: Some(e.base_width_mm + 15.0),
                        ..Default::default()
                    },
                    None
                )
                .is_modified()
            );
        }

        let rr = crate::RIGID_RING_SUPPORTS_NB47065_5.first();
        if let Some(r) = rr {
            assert!(
                check_rigid_ring_conformance(
                    Some(r),
                    RigidRingActual {
                        height_h_mm: Some(r.height_h_mm + 12.0),
                        ..Default::default()
                    },
                    None
                )
                .is_modified()
            );
        }

        let lug = crate::StandardsCatalog::find_lifting_lug("SP", 5.0);
        if let Some(lu) = lug {
            assert!(
                check_lifting_lug_conformance(
                    Some(lu),
                    LiftingLugActual {
                        projection_mm: Some(lu.projection_mm + 20.0),
                        ..Default::default()
                    },
                    None
                )
                .is_modified()
            );
        }

        let mh = crate::StandardsCatalog::find_manhole_handhole(false, 450, 1.0);
        if let Some(m) = mh {
            assert!(
                check_manhole_handhole_conformance(
                    Some(m),
                    ManholeHandholeActual {
                        total_height_mm: Some(m.total_height_mm + 50.0),
                        ..Default::default()
                    },
                    None
                )
                .is_modified()
            );
        }

        let sg = crate::StandardsCatalog::find_sight_glass(false, 100, 6);
        if let Some(s) = sg {
            assert!(
                check_sight_glass_conformance(
                    Some(s),
                    SightGlassActual {
                        outer_dia_or_width_mm: Some(s.outer_dia_or_width_mm),
                        bolt_count: Some(s.bolt_count),
                        ..Default::default()
                    },
                    None
                )
                .is_exact()
            );
        }

        let ej = crate::StandardsCatalog::find_expansion_joint(400);
        if let Some(e) = ej {
            assert!(
                check_expansion_joint_conformance(
                    Some(e),
                    ExpansionJointActual {
                        wave_height_mm: Some(e.wave_height_mm + 6.0),
                        ..Default::default()
                    },
                    None
                )
                .is_modified()
            );
        }

        let el = crate::find_elbow(100);
        assert!(
            check_elbow_conformance(
                el,
                "GB/T 12459-2017 DN100",
                false,
                false,
                Some(114.3),
                Some(180.0),
                None
            )
            .is_modified()
        );
        Ok(())
    }
}
