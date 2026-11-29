//! 湖阳特种防腐衬里设备专用标准件表（钢衬四氟 PTFE / 钢衬塑 PO / 钢衬胶 / 玻璃鳞片）
//!
//! 覆盖：
//! - 衬里管口法兰翻边尺寸、加长紧固螺栓增量 ΔL 与专用垫片选型
//! - Φ6 通气检漏孔 / 检漏短管标准件（严格遵循玻璃鳞片禁开孔工艺红线）

use serde::{Deserialize, Serialize};

/// 衬里管口法兰翻边与加长螺栓适配规格
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LiningFlangeSpec {
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// PTFE/FEP 翻边外径（mm，压覆于 RF 密封面）
    pub flare_od_mm: f64,
    /// PTFE 紧衬单侧翻边厚度（mm）
    pub ptfe_flare_thk_mm: f64,
    /// PO/PE 滚塑单侧翻边厚度（mm）
    pub po_flare_thk_mm: f64,
    /// 衬胶单侧翻边厚度（mm）
    pub rubber_flare_thk_mm: f64,
    /// 相对常规无衬法兰的推荐螺柱加长量 ΔL（mm，双侧翻边 + 专用垫片）
    pub bolt_length_extra_mm: f64,
    /// 推荐配套垫片型式
    pub recommended_gasket: &'static str,
    /// 单口翻边衬层附加重量（kg，按 PTFE 估算）
    pub flare_extra_weight_kg: f64,
}

/// 常用 DN15 ~ DN600 衬里法兰翻边与螺栓加长标准表
pub const LINING_FLANGE_SPECS: &[LiningFlangeSpec] = &[
    LiningFlangeSpec {
        dn_mm: 15,
        flare_od_mm: 45.0,
        ptfe_flare_thk_mm: 3.0,
        po_flare_thk_mm: 3.5,
        rubber_flare_thk_mm: 4.0,
        bolt_length_extra_mm: 10.0,
        recommended_gasket: "PTFE 包覆垫 / 膨体四氟垫",
        flare_extra_weight_kg: 0.03,
    },
    LiningFlangeSpec {
        dn_mm: 25,
        flare_od_mm: 68.0,
        ptfe_flare_thk_mm: 3.0,
        po_flare_thk_mm: 4.0,
        rubber_flare_thk_mm: 4.0,
        bolt_length_extra_mm: 10.0,
        recommended_gasket: "PTFE 包覆垫 / 膨体四氟垫",
        flare_extra_weight_kg: 0.06,
    },
    LiningFlangeSpec {
        dn_mm: 40,
        flare_od_mm: 88.0,
        ptfe_flare_thk_mm: 3.5,
        po_flare_thk_mm: 4.0,
        rubber_flare_thk_mm: 4.0,
        bolt_length_extra_mm: 10.0,
        recommended_gasket: "PTFE 包覆垫 / 膨体四氟垫",
        flare_extra_weight_kg: 0.10,
    },
    LiningFlangeSpec {
        dn_mm: 50,
        flare_od_mm: 102.0,
        ptfe_flare_thk_mm: 3.5,
        po_flare_thk_mm: 4.5,
        rubber_flare_thk_mm: 4.5,
        bolt_length_extra_mm: 15.0,
        recommended_gasket: "PTFE 包覆垫 / 膨体四氟垫",
        flare_extra_weight_kg: 0.14,
    },
    LiningFlangeSpec {
        dn_mm: 80,
        flare_od_mm: 138.0,
        ptfe_flare_thk_mm: 4.0,
        po_flare_thk_mm: 5.0,
        rubber_flare_thk_mm: 5.0,
        bolt_length_extra_mm: 15.0,
        recommended_gasket: "PTFE 包覆垫 / 膨体四氟垫",
        flare_extra_weight_kg: 0.25,
    },
    LiningFlangeSpec {
        dn_mm: 100,
        flare_od_mm: 158.0,
        ptfe_flare_thk_mm: 4.0,
        po_flare_thk_mm: 5.0,
        rubber_flare_thk_mm: 5.0,
        bolt_length_extra_mm: 15.0,
        recommended_gasket: "PTFE 包覆垫 / 膨体四氟垫",
        flare_extra_weight_kg: 0.34,
    },
    LiningFlangeSpec {
        dn_mm: 150,
        flare_od_mm: 212.0,
        ptfe_flare_thk_mm: 4.0,
        po_flare_thk_mm: 5.0,
        rubber_flare_thk_mm: 5.0,
        bolt_length_extra_mm: 15.0,
        recommended_gasket: "PTFE 包覆垫 / 膨体四氟垫",
        flare_extra_weight_kg: 0.56,
    },
    LiningFlangeSpec {
        dn_mm: 200,
        flare_od_mm: 268.0,
        ptfe_flare_thk_mm: 4.5,
        po_flare_thk_mm: 5.5,
        rubber_flare_thk_mm: 6.0,
        bolt_length_extra_mm: 20.0,
        recommended_gasket: "PTFE 包覆垫 / 膨体四氟垫",
        flare_extra_weight_kg: 0.88,
    },
    LiningFlangeSpec {
        dn_mm: 250,
        flare_od_mm: 320.0,
        ptfe_flare_thk_mm: 4.5,
        po_flare_thk_mm: 5.5,
        rubber_flare_thk_mm: 6.0,
        bolt_length_extra_mm: 20.0,
        recommended_gasket: "PTFE 包覆垫 / 膨体四氟垫",
        flare_extra_weight_kg: 1.25,
    },
    LiningFlangeSpec {
        dn_mm: 300,
        flare_od_mm: 378.0,
        ptfe_flare_thk_mm: 5.0,
        po_flare_thk_mm: 6.0,
        rubber_flare_thk_mm: 6.0,
        bolt_length_extra_mm: 20.0,
        recommended_gasket: "PTFE 包覆垫 / 膨体四氟垫",
        flare_extra_weight_kg: 1.72,
    },
    LiningFlangeSpec {
        dn_mm: 450,
        flare_od_mm: 532.0,
        ptfe_flare_thk_mm: 5.0,
        po_flare_thk_mm: 6.0,
        rubber_flare_thk_mm: 6.0,
        bolt_length_extra_mm: 25.0,
        recommended_gasket: "人孔 PTFE 包覆垫（配耐酸密封脂）",
        flare_extra_weight_kg: 3.15,
    },
    LiningFlangeSpec {
        dn_mm: 500,
        flare_od_mm: 585.0,
        ptfe_flare_thk_mm: 5.0,
        po_flare_thk_mm: 6.0,
        rubber_flare_thk_mm: 6.0,
        bolt_length_extra_mm: 25.0,
        recommended_gasket: "人孔 PTFE 包覆垫（配耐酸密封脂）",
        flare_extra_weight_kg: 3.75,
    },
    LiningFlangeSpec {
        dn_mm: 600,
        flare_od_mm: 685.0,
        ptfe_flare_thk_mm: 5.0,
        po_flare_thk_mm: 6.0,
        rubber_flare_thk_mm: 6.0,
        bolt_length_extra_mm: 25.0,
        recommended_gasket: "人孔 PTFE 包覆垫（配耐酸密封脂）",
        flare_extra_weight_kg: 4.90,
    },
];

/// 通气检漏孔 / 检漏短管标准件规格
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VentHoleBossSpec {
    /// 衬里工艺代号（如 `"PTFE"`、`"PO"`、`"RUBBER"`、`"GLASS_FLAKE"`）
    pub lining_code: &'static str,
    /// 是否允许/要求开设通气检漏孔（玻璃鳞片为 `false`——工艺红线禁开孔）
    pub vent_hole_allowed: bool,
    /// 检漏孔直径（mm，常规 Φ6）
    pub hole_dia_mm: f64,
    /// 检漏短管 / 焊套规格（如 `Φ18×4 L=35`）
    pub boss_spec: &'static str,
    /// 建议每平方米或每筒节布孔间距说明
    pub spacing_rule: &'static str,
    /// 单套检漏短管参考重（kg）
    pub unit_weight_kg: f64,
}

/// 湖阳特种防腐衬里通气检漏孔标准件表
pub const VENT_HOLE_BOSS_SPECS: &[VentHoleBossSpec] = &[
    VentHoleBossSpec {
        lining_code: "PTFE",
        vent_hole_allowed: true,
        hole_dia_mm: 6.0,
        boss_spec: "Φ18×4 L=35 (带M10丝堵)",
        spacing_rule: "每节筒体对称开设 ≥2 处，底部与顶部封头各 ≥1 处",
        unit_weight_kg: 0.14,
    },
    VentHoleBossSpec {
        lining_code: "PFA",
        vent_hole_allowed: true,
        hole_dia_mm: 6.0,
        boss_spec: "Φ18×4 L=35 (带M10丝堵)",
        spacing_rule: "每节筒体对称开设 ≥2 处，负压工况接真空抽气口",
        unit_weight_kg: 0.14,
    },
    VentHoleBossSpec {
        lining_code: "FEP",
        vent_hole_allowed: true,
        hole_dia_mm: 6.0,
        boss_spec: "Φ18×4 L=35 (带M10丝堵)",
        spacing_rule: "每节筒体对称开设 ≥2 处",
        unit_weight_kg: 0.14,
    },
    VentHoleBossSpec {
        lining_code: "PO",
        vent_hole_allowed: true,
        hole_dia_mm: 6.0,
        boss_spec: "Φ14×3 L=25 (常压排气孔)",
        spacing_rule: "滚塑排气工艺孔，焊后按需保留或封堵",
        unit_weight_kg: 0.08,
    },
    VentHoleBossSpec {
        lining_code: "RUBBER",
        vent_hole_allowed: true,
        hole_dia_mm: 6.0,
        boss_spec: "Φ16×3.5 L=30",
        spacing_rule: "大直径衬胶设备筒体底/侧设检漏孔",
        unit_weight_kg: 0.10,
    },
    VentHoleBossSpec {
        lining_code: "GLASS_FLAKE",
        vent_hole_allowed: false,
        hole_dia_mm: 0.0,
        boss_spec: "严禁开孔（玻璃鳞片涂覆免负压排气）",
        spacing_rule: "红线禁开 Φ6 通气孔，避免湿气渗入钢基鼓泡",
        unit_weight_kg: 0.0,
    },
];

/// 按公称直径查找衬里法兰翻边与加长螺栓规格（未列中间口径向上归入相邻更大 DN；超 DN600 返回 `None` 禁止静默降级）
#[must_use]
pub fn find_lining_flange_spec(dn_mm: u32) -> Option<&'static LiningFlangeSpec> {
    LINING_FLANGE_SPECS.iter().find(|r| r.dn_mm >= dn_mm)
}

/// 根据基础螺柱长度与 DN 计算衬里翻边后的标准加长螺柱长度（向上圆整至 5mm 倍数）
#[must_use]
pub fn calc_lined_bolt_length_mm(base_length_mm: f64, dn_mm: u32) -> f64 {
    let extra = find_lining_flange_spec(dn_mm).map_or(15.0, |s| s.bolt_length_extra_mm);
    ((base_length_mm + extra) / 5.0).ceil() * 5.0
}

/// 按衬里工艺代号（如 `"PTFE"`、`"PO"`、`"RUBBER"`、`"GLASS_FLAKE"`）查询通气检漏孔标准件
#[must_use]
pub fn find_vent_hole_boss(lining_code: &str) -> Option<&'static VentHoleBossSpec> {
    let key = lining_code.trim().to_ascii_uppercase();
    VENT_HOLE_BOSS_SPECS
        .iter()
        .find(|r| key.contains(r.lining_code))
}

/// 内衬材料密度真值表（kg/m³）——全系统唯一数据源
///
/// 来源：湖阳厂内衬里材料实测 / 产品手册。`pv-model::LiningKind` 与 `pv-lining::LiningSystem`
/// 必须共用本表，避免同一台设备的 GUI 重量与报价重量出现口径漂移。
pub const LINING_MATERIAL_DENSITY_KG_M3: &[(&str, f64)] = &[
    ("NONE", 0.0),
    ("PTFE", 2180.0),
    ("PFA", 2150.0),
    ("FEP", 2150.0),
    ("PO", 930.0),
    ("PP", 910.0),
    ("HDPE", 950.0),
    ("RUBBER", 1250.0),
    ("RUBBER_DUAL", 1350.0),
    ("IIR", 1200.0),
    ("GLASS_FLAKE", 1450.0),
];

/// 按内衬工艺代号查询材料密度（kg/m³），未收录代号返回 `None` 由调用方显式处理。
#[must_use]
pub fn lining_material_density_kg_m3(lining_code: &str) -> Option<f64> {
    LINING_MATERIAL_DENSITY_KG_M3
        .iter()
        .find(|(code, _)| *code == lining_code)
        .map(|(_, density)| *density)
}
