//! L1 湖阳工业 8 大特种防腐内衬工艺、排板面积与工程红线引擎
//!
//! 从 `vesselcad-rs` 清洗移植，遵循 HuyangPV 严格 L0→L5 分层门禁与零恐慌红线：
//! - 严禁 `unsafe`、`unwrap`、`expect`、`panic`、`todo!`
//! - 仅依赖 L0 `pv-geom` 与基础序列化库，保证无头服务器端纯净编译
//! - 覆盖 8 大特种防腐内衬体系：PFA 模压、FEP 紧衬/热熔焊、PO 滚塑、PP/PE 滚塑、
//!   单层耐酸橡胶、双层硬/软复合橡胶(3+3mm)、丁基橡胶(IIR)、乙烯基酯玻璃鳞片胶泥，
//!   同时兼容 PTFE 钠化板贴衬 / 模压紧衬。

pub mod bolt_flange;
pub mod layout;
pub mod process;
pub mod vent_and_card;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use bolt_flange::{
    FlangeBoltLengthInput, NozzleFlaringDetail, NozzleFlaringDetailInput, SegmentedLiningPlan,
    compute_lining_bolt_length_from_geometry, compute_nozzle_flaring_detail,
    default_max_segment_length_mm, evaluate_lining_segmentation,
};
pub use layout::{
    DishedHeadLiningInput, LiningJointParams, LiningJointType, LiningLayoutEngine,
    LiningSheetWidth, LiningStripBlank, NozzleLiningFlaringBlank, NozzleLiningInput,
    SeamClearanceIssue, ShellCourseLiningInput, ShellLiningLayout, TwoLayerLiningLayout,
    VesselLiningAreaInput, VesselLiningAreaSummary,
};
pub use process::{
    ItpStep, LiningCuringThermalSpec, LiningFabricationCard, LiningInspectionCriteria,
    LiningProcessEngine, LiningProcessSpec, SubstrateSurfacePrepGate, VulcanizationCondition,
    WitnessLevel,
};
pub use vent_and_card::{
    LiningDetailSupplement, VentHoleZone, VentNozzleEntry, VentWeepHoleInput, VentWeepHolePlan,
    VentWeepHoleSpec, build_lining_detail_supplement, derive_vent_weep_holes,
    format_lining_supplement_summary,
};

/// 聚烯烃细分牌号
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PolyolefinGrade {
    /// 改性超高分子量聚烯烃（最高长期耐温 100℃）
    Po,
    /// 聚丙烯（最高长期耐温 110℃）
    Pp,
    /// 高密度聚乙烯（最高长期耐温 70℃）
    Hdpe,
}

/// 湖阳工业 8 大特种防腐内衬体系（含 PTFE 钠化板贴衬/紧衬兼容）
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
pub enum LiningSystem {
    /// 纯金属无内衬
    #[default]
    None,
    /// 1. PFA 模压紧衬（260℃ 电子级/工业级，耐强渗透与全负压）
    PfaMolded {
        thickness_mm: f64,
        is_electronic_grade: bool,
        spark_voltage_kv: f64,
    },
    /// 2. FEP (F46) 紧衬贴衬 / 热熔焊接（200℃）
    FepLined {
        thickness_mm: f64,
        is_welded_sheet: bool,
        adhesive_type: String,
        spark_voltage_kv: f64,
    },
    /// 3 & 4. 滚塑聚烯烃体系（PO / PP / HDPE 无缝整体滚衬）
    RotomoldedPolyolefin {
        grade: PolyolefinGrade,
        thickness_mm: f64,
        spark_voltage_kv: f64,
    },
    /// 5. 单层耐酸橡胶衬里（天然软胶/氯丁胶，HG/T 20677 蒸汽硫化）
    SingleLayerAcidRubber {
        rubber_type: String,
        thickness_mm: f64,
        spark_voltage_kv: f64,
    },
    /// 6. 双层硬胶/软胶复合橡胶衬里（典型 3mm 软胶底衬 + 3mm 硬胶面层）
    DualLayerCompositeRubber {
        soft_layer_mm: f64,
        hard_layer_mm: f64,
        spark_voltage_kv: f64,
    },
    /// 7. 丁基橡胶（IIR 高气密耐氧化性酸衬里）
    ButylRubberIir {
        thickness_mm: f64,
        spark_voltage_kv: f64,
    },
    /// 8. 乙烯基酯高温重防腐玻璃鳞片胶泥（红线：严禁开通气孔、免负压试验）
    GlassFlakeVinylEster {
        thickness_mm: f64,
        resin_base: String,
        flake_content_percent: f64,
        spark_voltage_kv: f64,
    },
    /// 兼容：PTFE 钠化板贴衬 + PFA 热风焊（260℃）
    PtfeSheetBonded {
        thickness_mm: f64,
        adhesive_type: String,
        spark_voltage_kv: f64,
    },
    /// 兼容：PTFE 等静压/模压紧衬（260℃）
    PtfeMoldedTight {
        thickness_mm: f64,
        max_vacuum_mpa: f64,
        spark_voltage_kv: f64,
    },
}

impl LiningSystem {
    /// 材料标准化工业全称
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::None => "无内衬",
            Self::PfaMolded {
                is_electronic_grade: true,
                ..
            } => "电子级高纯 PFA 模压衬里 (260℃/高耐腐蚀/负压级)",
            Self::PfaMolded {
                is_electronic_grade: false,
                ..
            } => "工业级 PFA 模压衬里 (260℃/高耐腐蚀/负压级)",
            Self::FepLined {
                is_welded_sheet: true,
                ..
            } => "FEP (F46) 氟塑料板热熔焊接衬里 (200℃)",
            Self::FepLined {
                is_welded_sheet: false,
                ..
            } => "FEP (F46) 紧衬贴衬/套衬 (200℃)",
            Self::RotomoldedPolyolefin {
                grade: PolyolefinGrade::Po,
                ..
            } => "PO (聚烯烃) 整体旋转滚衬 (100℃/无焊缝)",
            Self::RotomoldedPolyolefin {
                grade: PolyolefinGrade::Pp,
                ..
            } => "PP (聚丙烯) 滚塑衬里 (110℃)",
            Self::RotomoldedPolyolefin {
                grade: PolyolefinGrade::Hdpe,
                ..
            } => "HDPE (高密度聚乙烯) 滚塑衬里 (70℃)",
            Self::SingleLayerAcidRubber { .. } => "单层耐酸橡胶衬里 (65℃)",
            Self::DualLayerCompositeRubber { .. } => "硬胶/软胶复合双层橡胶衬里 (85℃/耐磨抗冲击)",
            Self::ButylRubberIir { .. } => "丁基橡胶 (IIR) 高气密衬里 (100℃)",
            Self::GlassFlakeVinylEster { .. } => "高温乙烯基重防腐玻璃鳞片胶泥 (120℃)",
            Self::PtfeSheetBonded { .. } => "PTFE 钠化板贴衬 + PFA 热风焊 (260℃)",
            Self::PtfeMoldedTight { .. } => "PTFE 模压/等静压推挤紧衬 (260℃)",
        }
    }

    /// 设计名义总厚度（mm）
    #[must_use]
    pub fn thickness_mm(&self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::PfaMolded { thickness_mm, .. }
            | Self::FepLined { thickness_mm, .. }
            | Self::RotomoldedPolyolefin { thickness_mm, .. }
            | Self::SingleLayerAcidRubber { thickness_mm, .. }
            | Self::ButylRubberIir { thickness_mm, .. }
            | Self::GlassFlakeVinylEster { thickness_mm, .. }
            | Self::PtfeSheetBonded { thickness_mm, .. }
            | Self::PtfeMoldedTight { thickness_mm, .. } => *thickness_mm,
            Self::DualLayerCompositeRubber {
                soft_layer_mm,
                hard_layer_mm,
                ..
            } => soft_layer_mm + hard_layer_mm,
        }
    }

    /// 电火花检测基准电压（kV）
    #[must_use]
    pub fn spark_voltage_kv(&self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::PfaMolded {
                spark_voltage_kv, ..
            }
            | Self::FepLined {
                spark_voltage_kv, ..
            }
            | Self::RotomoldedPolyolefin {
                spark_voltage_kv, ..
            }
            | Self::SingleLayerAcidRubber {
                spark_voltage_kv, ..
            }
            | Self::DualLayerCompositeRubber {
                spark_voltage_kv, ..
            }
            | Self::ButylRubberIir {
                spark_voltage_kv, ..
            }
            | Self::GlassFlakeVinylEster {
                spark_voltage_kv, ..
            }
            | Self::PtfeSheetBonded {
                spark_voltage_kv, ..
            }
            | Self::PtfeMoldedTight {
                spark_voltage_kv, ..
            } => *spark_voltage_kv,
        }
    }

    /// 最高长期工作耐温（℃）
    #[must_use]
    pub fn max_temperature_c(&self) -> f64 {
        match self {
            Self::None => 450.0,
            Self::PfaMolded { .. }
            | Self::PtfeSheetBonded { .. }
            | Self::PtfeMoldedTight { .. } => 260.0,
            Self::FepLined { .. } => 200.0,
            Self::RotomoldedPolyolefin {
                grade: PolyolefinGrade::Po,
                ..
            } => 100.0,
            Self::RotomoldedPolyolefin {
                grade: PolyolefinGrade::Pp,
                ..
            } => 110.0,
            Self::RotomoldedPolyolefin {
                grade: PolyolefinGrade::Hdpe,
                ..
            } => 70.0,
            Self::SingleLayerAcidRubber { .. } => 65.0,
            Self::DualLayerCompositeRubber { .. } => 85.0,
            Self::ButylRubberIir { .. } => 100.0,
            Self::GlassFlakeVinylEster { .. } => 120.0,
        }
    }

    /// 物理材料密度（kg/m³）——委托 `pv-standards` 唯一真值表，禁止在本层另立数值
    #[must_use]
    pub fn density_kg_m3(&self) -> f64 {
        let code = match self {
            Self::None => "NONE",
            Self::PfaMolded { .. } => "PFA",
            Self::FepLined { .. } => "FEP",
            Self::PtfeSheetBonded { .. } | Self::PtfeMoldedTight { .. } => "PTFE",
            Self::RotomoldedPolyolefin {
                grade: PolyolefinGrade::Po,
                ..
            } => "PO",
            Self::RotomoldedPolyolefin {
                grade: PolyolefinGrade::Pp,
                ..
            } => "PP",
            Self::RotomoldedPolyolefin {
                grade: PolyolefinGrade::Hdpe,
                ..
            } => "HDPE",
            Self::SingleLayerAcidRubber { .. } => "RUBBER",
            Self::DualLayerCompositeRubber { .. } => "RUBBER_DUAL",
            Self::ButylRubberIir { .. } => "IIR",
            Self::GlassFlakeVinylEster { .. } => "GLASS_FLAKE",
        };
        pv_standards::lining_material_density_kg_m3(code).unwrap_or(0.0)
    }

    /// 允许耐负压真空度极限（MPa）
    #[must_use]
    pub fn max_negative_pressure_mpa(&self) -> f64 {
        match self {
            Self::None => -0.1,
            Self::PfaMolded { .. }
            | Self::PtfeSheetBonded { .. }
            | Self::GlassFlakeVinylEster { .. } => -0.098,
            Self::PtfeMoldedTight { max_vacuum_mpa, .. } => *max_vacuum_mpa,
            Self::FepLined {
                is_welded_sheet: true,
                ..
            } => -0.090,
            Self::FepLined {
                is_welded_sheet: false,
                ..
            } => -0.098,
            Self::RotomoldedPolyolefin {
                grade: PolyolefinGrade::Po,
                ..
            }
            | Self::DualLayerCompositeRubber { .. } => -0.095,
            Self::RotomoldedPolyolefin { .. } => -0.090,
            Self::ButylRubberIir { .. } => -0.092,
            Self::SingleLayerAcidRubber { .. } => -0.085,
        }
    }

    /// 是否必须进行抽真空全负压试验（玻璃鳞片为原位抹涂胶泥，免除负压试验）
    #[must_use]
    pub fn requires_negative_pressure_test(&self) -> bool {
        !matches!(self, Self::None | Self::GlassFlakeVinylEster { .. })
    }

    /// 是否要求承压金属壳体开设 Φ3~6mm 防腐排气通气孔（Vent Hole）
    ///
    /// **工程红线**：玻璃鳞片胶泥为原位抹涂体系，严禁在壳体开设通气排气孔。
    #[must_use]
    pub fn requires_vent_holes(&self) -> bool {
        !matches!(self, Self::None | Self::GlassFlakeVinylEster { .. })
    }

    /// 基体金属最小内转角过渡圆角要求 R（mm）
    #[must_use]
    pub fn min_corner_radius_r_mm(&self) -> f64 {
        match self {
            Self::None => 3.0,
            Self::PfaMolded { .. } | Self::DualLayerCompositeRubber { .. } => 8.0,
            Self::RotomoldedPolyolefin { .. } => 10.0,
            Self::GlassFlakeVinylEster { .. } => 5.0,
            _ => 6.0,
        }
    }

    /// 内壁焊缝允许最大打磨余高（mm）
    #[must_use]
    pub fn max_internal_weld_height_mm(&self) -> f64 {
        match self {
            Self::None => 1.5,
            Self::PfaMolded { .. } => 0.3,
            Self::GlassFlakeVinylEster { .. } => 0.8,
            _ => 0.5,
        }
    }

    /// 是否为板材拼焊/搭接类衬里（需要排板下料与焊缝避让）
    #[must_use]
    pub fn is_sheet_lined(&self) -> bool {
        matches!(
            self,
            Self::FepLined {
                is_welded_sheet: true,
                ..
            } | Self::PtfeSheetBonded { .. }
                | Self::SingleLayerAcidRubber { .. }
                | Self::DualLayerCompositeRubber { .. }
                | Self::ButylRubberIir { .. }
        )
    }
}

/// 内衬法兰翻边加长螺栓长度计算结果
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoltExtensionResult {
    /// 原始标准螺栓长度（mm）
    pub base_bolt_length_mm: f64,
    /// 因翻边衬里增加的额外长度（mm）
    pub added_length_mm: f64,
    /// 圆整至 5mm 规格系列后的推荐螺栓长度（mm）
    pub recommended_bolt_length_mm: f64,
}

/// 计算内衬法兰翻边引起的螺栓加长量
///
/// 当配对法兰单侧或双侧存在翻边衬里时，螺栓长度需增加 `flanged_sides * lining_thickness_mm`，
/// 并按 `HG/T 20613-2009` 官方管法兰螺柱长度系列表向上精确圆整（超 300 mm 表上限按 10 mm 增量回退）。
#[must_use]
pub fn compute_extended_bolt_length(
    base_bolt_length_mm: f64,
    lining_thickness_mm: f64,
    flanged_sides: u8,
) -> BoltExtensionResult {
    let added = f64::from(flanged_sides.min(2)) * lining_thickness_mm.max(0.0);
    let raw = base_bolt_length_mm.max(0.0) + added;
    let rounded = if raw <= 0.0 {
        0.0
    } else {
        pv_standards::round_hgt20613_stud_length_mm(raw)
            .unwrap_or_else(|| (raw / 10.0).ceil() * 10.0)
    };
    BoltExtensionResult {
        base_bolt_length_mm,
        added_length_mm: added,
        recommended_bolt_length_mm: rounded,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_lining_systems_properties_and_redlines() {
        let pfa = LiningSystem::PfaMolded {
            thickness_mm: 4.5,
            is_electronic_grade: true,
            spark_voltage_kv: 15.0,
        };
        assert_eq!(pfa.max_temperature_c(), 260.0);
        assert_eq!(pfa.density_kg_m3(), 2150.0);
        assert_eq!(pfa.min_corner_radius_r_mm(), 8.0);
        assert_eq!(pfa.max_internal_weld_height_mm(), 0.3);
        assert!(pfa.requires_vent_holes());
        assert!(pfa.requires_negative_pressure_test());

        let po = LiningSystem::RotomoldedPolyolefin {
            grade: PolyolefinGrade::Po,
            thickness_mm: 5.0,
            spark_voltage_kv: 15.0,
        };
        assert_eq!(po.max_temperature_c(), 100.0);
        assert_eq!(po.min_corner_radius_r_mm(), 10.0);
        assert!(!po.is_sheet_lined());

        let dual = LiningSystem::DualLayerCompositeRubber {
            soft_layer_mm: 3.0,
            hard_layer_mm: 3.0,
            spark_voltage_kv: 6.0,
        };
        assert_eq!(dual.thickness_mm(), 6.0);
        assert_eq!(dual.max_temperature_c(), 85.0);
        assert!(dual.is_sheet_lined());

        let gf = LiningSystem::GlassFlakeVinylEster {
            thickness_mm: 2.5,
            resin_base: "酚醛乙烯基酯".to_string(),
            flake_content_percent: 25.0,
            spark_voltage_kv: 10.0,
        };
        assert!(!gf.requires_vent_holes(), "玻璃鳞片严禁开通气孔");
        assert!(!gf.requires_negative_pressure_test(), "玻璃鳞片免负压试验");
        assert_eq!(gf.max_internal_weld_height_mm(), 0.8);
    }

    #[test]
    fn bolt_extension_rounds_up_to_5mm_step() {
        // 双侧 4mm 翻边，原长 110mm -> 118mm -> 按 HG/T 20613 系列圆整至 120mm
        let res = compute_extended_bolt_length(110.0, 4.0, 2);
        assert_eq!(res.added_length_mm, 8.0);
        assert_eq!(res.recommended_bolt_length_mm, 120.0);

        // 280mm 以上在 HG/T 20613 表内直接跨档至 290mm（无 285mm 档）
        let large = compute_extended_bolt_length(275.0, 4.0, 2);
        assert_eq!(large.recommended_bolt_length_mm, 290.0);
    }
}
