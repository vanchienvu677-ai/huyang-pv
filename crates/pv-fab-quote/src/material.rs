//! 材料牌号归一化解析、三大材质分组与物理密度映射
//!
//! 覆盖压力容器常用碳钢/低合金钢、奥氏体/双相不锈钢及复合板（基层+复层）。
//! 未识别牌号显式返回 `FabQuoteError::UnknownMaterial`，绝不静默误判。

use crate::error::FabQuoteError;
use pv_standards::{AUSTENITIC_STAINLESS_DENSITY_KG_M3, CARBON_STEEL_DENSITY_KG_M3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 湖阳压力容器焊接与报价材质分组
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum MaterialGroup {
    /// 碳钢 / 低合金钢（如 Q245R / Q345R / 16MnII / 16MnIII / 16MnDR / 20# / Q235B）
    CarbonSteel,
    /// 奥氏体不锈钢（如 S30408 / S31603 / S32168）
    StainlessSteel,
    /// 铬钼耐热钢（如 15CrMoR / 14Cr1MoR / 12Cr2Mo1R）
    CrMoSteel,
    /// 双相不锈钢（如 S22053 / S25073）
    DuplexStainless,
    /// 镍基耐蚀合金（如 N10276 / N08825 / N08904）
    NickelAlloy,
    /// 钛及钛合金（如 TA1 / TA2 / TA9 / TA10）
    TitaniumAlloy,
    /// 复合板（基层碳钢 + 复层耐蚀合金，如 Q345R+S31603）
    CladPlate {
        /// 基层牌号
        base_grade: String,
        /// 复层牌号
        clad_grade: String,
        /// 复层名义厚度（mm）
        clad_thickness_mm: f64,
    },
    /// 非金属或不可焊密封件（如金属缠绕垫、PTFE 垫片）
    NonWeldable,
    /// 未收录/未知材料牌号（禁止静默回退碳钢，强制触发 TBD）
    UnknownMaterial(String),
}

impl MaterialGroup {
    /// 中文分组名称
    #[must_use]
    pub const fn label(&self) -> &'static str {
        match self {
            Self::CarbonSteel => "碳钢/低合金钢",
            Self::StainlessSteel => "不锈钢",
            Self::CrMoSteel => "铬钼耐热钢",
            Self::DuplexStainless => "双相不锈钢",
            Self::NickelAlloy => "镍基合金",
            Self::TitaniumAlloy => "钛及钛合金",
            Self::CladPlate { .. } => "复合板",
            Self::NonWeldable => "非焊接密封件",
            Self::UnknownMaterial(_) => "未知材料(TBD)",
        }
    }

    /// 是否需要不锈钢酸洗钝化（而非普通碳钢喷砂油漆）
    #[must_use]
    pub const fn requires_pickling_passivation(&self) -> bool {
        matches!(self, Self::StainlessSteel | Self::DuplexStainless)
    }

    /// 是否需要复层 100% PT 与三层分面积焊材核算
    #[must_use]
    pub const fn is_clad(&self) -> bool {
        matches!(self, Self::CladPlate { .. })
    }
}

/// 牌号解析结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MaterialClassification {
    /// 归一化后的主牌号
    pub normalized_grade: String,
    /// 所属材质分组
    pub group: MaterialGroup,
    /// 焊缝金属参考密度（kg/m³）
    pub weld_metal_density_kg_m3: f64,
}

/// 解析构件材料牌号为 `MaterialClassification`
///
/// - 识别 `"20#+PTFE"` / `"Q345R+PTFE"` 等带防腐内衬标注（剥离内衬后缀，按基体金属归类）
/// - 识别 `"Q345R+S31603"` / `"Q245R+S30408"` 等复合板格式（复层默认 3.0mm 或由 `clad_thickness_override_mm` 指定）
/// - 未识别牌号返回 `Err(FabQuoteError::UnknownMaterial)`
pub fn parse_material(
    raw: &str,
    clad_thickness_override_mm: Option<f64>,
) -> Result<MaterialClassification, FabQuoteError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(FabQuoteError::UnknownMaterial("空材料牌号".to_string()));
    }

    // 垫片/非金属件
    if trimmed.contains("垫") || trimmed.to_uppercase().contains("GASKET") {
        return Ok(MaterialClassification {
            normalized_grade: trimmed.to_string(),
            group: MaterialGroup::NonWeldable,
            weld_metal_density_kg_m3: 0.0,
        });
    }

    let upper = trimmed.to_uppercase();

    // 处理带 `+` 的复合标注：区分「金属+防腐内衬（PTFE/PFA/FEP/PO/橡胶）」与「金属+金属复合板」
    if let Some((left, right)) = upper.split_once('+') {
        let left_clean = left.trim();
        let right_clean = right.trim();
        let is_lining_suffix = matches!(
            right_clean,
            "PTFE" | "PFA" | "FEP" | "PO" | "PP" | "PE" | "RUBBER" | "IIR" | "GF"
        ) || right_clean.contains("衬");

        if is_lining_suffix {
            return parse_single_metal(left_clean);
        }

        // 校验左右均为合法金属牌号
        let base_cls = parse_single_metal(left_clean)?;
        let clad_cls = parse_single_metal(right_clean)?;
        let clad_thk = clad_thickness_override_mm.unwrap_or(3.0);
        if !clad_thk.is_finite() || clad_thk <= 0.0 {
            return Err(FabQuoteError::InvalidParameter(format!(
                "复合板复层厚度非法: {clad_thk}"
            )));
        }
        return Ok(MaterialClassification {
            normalized_grade: format!(
                "{}+{}",
                base_cls.normalized_grade, clad_cls.normalized_grade
            ),
            group: MaterialGroup::CladPlate {
                base_grade: base_cls.normalized_grade,
                clad_grade: clad_cls.normalized_grade,
                clad_thickness_mm: clad_thk,
            },
            // 基层为主体，焊缝金属按层分别核算，此处给出基层密度作默认参考
            weld_metal_density_kg_m3: base_cls.weld_metal_density_kg_m3,
        });
    }

    parse_single_metal(&upper)
}

fn parse_single_metal(upper: &str) -> Result<MaterialClassification, FabQuoteError> {
    // 不锈钢与耐蚀合金牌号
    if upper.starts_with("S304")
        || upper.starts_with("S316")
        || upper.starts_with("S321")
        || upper.starts_with("S310")
        || upper.starts_with("304")
        || upper.starts_with("316")
        || upper.starts_with("321")
        || upper.starts_with("06CR19")
        || upper.starts_with("022CR17")
    {
        // 密度统一走 GB/T 150.2 牌号库唯一真源；未精确命中时才回退通用值
        let gb150 = pv_calc::lookup_gb150_material(upper, 20.0, 20.0);
        let density = if gb150.exact_match {
            gb150.density_kg_m3
        } else {
            AUSTENITIC_STAINLESS_DENSITY_KG_M3
        };
        return Ok(MaterialClassification {
            normalized_grade: upper.to_string(),
            group: MaterialGroup::StainlessSteel,
            weld_metal_density_kg_m3: density,
        });
    }

    // 钛及钛合金牌号（按 4510 kg/m³，严禁回退碳钢）
    if upper.starts_with("TA1")
        || upper.starts_with("TA2")
        || upper.starts_with("TA9")
        || upper.starts_with("TA10")
    {
        return Ok(MaterialClassification {
            normalized_grade: upper.to_string(),
            group: MaterialGroup::TitaniumAlloy,
            weld_metal_density_kg_m3: 4510.0,
        });
    }

    // 镍基耐蚀合金牌号
    if upper.starts_with("N10276")
        || upper.starts_with("N08825")
        || upper.starts_with("N08904")
        || upper.starts_with("N088")
    {
        let density = if upper.starts_with("N10276") {
            8890.0
        } else if upper.starts_with("N08825") {
            8140.0
        } else {
            8000.0
        };
        return Ok(MaterialClassification {
            normalized_grade: upper.to_string(),
            group: MaterialGroup::NickelAlloy,
            weld_metal_density_kg_m3: density,
        });
    }

    // 双相不锈钢牌号
    if upper.starts_with("S2205")
        || upper.starts_with("2205")
        || upper.starts_with("S2507")
        || upper.starts_with("2507")
    {
        let gb150 = pv_calc::lookup_gb150_material(upper, 20.0, 20.0);
        let density = if gb150.exact_match {
            gb150.density_kg_m3
        } else {
            7800.0
        };
        return Ok(MaterialClassification {
            normalized_grade: upper.to_string(),
            group: MaterialGroup::DuplexStainless,
            weld_metal_density_kg_m3: density,
        });
    }

    // 铬钼耐热钢牌号
    if upper.starts_with("15CRMO") || upper.starts_with("14CR1MO") || upper.starts_with("12CR2MO") {
        return Ok(MaterialClassification {
            normalized_grade: upper.to_string(),
            group: MaterialGroup::CrMoSteel,
            weld_metal_density_kg_m3: CARBON_STEEL_DENSITY_KG_M3,
        });
    }

    // 碳钢与低合金压力容器钢
    if upper.starts_with("Q245")
        || upper.starts_with("Q345")
        || upper.starts_with("Q370")
        || upper.starts_with("Q235")
        || upper.starts_with("16MN")
        || upper.starts_with("20#")
        || upper == "20"
        || upper.starts_with("20R")
        || upper.starts_with("20G")
        || upper.starts_with("09MNNI")
    {
        return Ok(MaterialClassification {
            normalized_grade: upper.to_string(),
            group: MaterialGroup::CarbonSteel,
            // 碳钢/低合金钢通用密度 7850 kg/m³
            weld_metal_density_kg_m3: CARBON_STEEL_DENSITY_KG_M3,
        });
    }

    Err(FabQuoteError::UnknownMaterial(upper.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_carbon_stainless_clad_and_lined_grades() -> Result<(), FabQuoteError> {
        let c = parse_material("Q345R", None)?;
        assert_eq!(c.group, MaterialGroup::CarbonSteel);
        assert_eq!(c.weld_metal_density_kg_m3, 7850.0);

        let s = parse_material("S30408", None)?;
        assert_eq!(s.group, MaterialGroup::StainlessSteel);
        assert_eq!(s.weld_metal_density_kg_m3, 7930.0);

        let clad = parse_material("Q345R+S31603", Some(3.0))?;
        assert!(clad.group.is_clad());

        let lined = parse_material("20#+PTFE", None)?;
        assert_eq!(lined.group, MaterialGroup::CarbonSteel);

        let gasket = parse_material("金属缠绕垫", None)?;
        assert_eq!(gasket.group, MaterialGroup::NonWeldable);

        assert!(parse_material("UNKNOWN_ALLOY_999", None).is_err());
        Ok(())
    }
}
