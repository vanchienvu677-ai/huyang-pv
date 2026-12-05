//! 工程规范速查表数据（L0 纯数据与静态查表函数，零外部依赖）
//!
//! 对齐 VCAD-2024 & GHPV-2025 工程工具箱：
//! - GB/T 151-2014 管壳式热交换器关键制造公差 (`httol`)
//! - GB/T 150.3-2024 法兰垫片系数 `m` 与比压 `y` (`gasketmy`)
//! - HG/T 20583-2020 螺栓扳手操作空间 (`bskj`)
//! - API RP 941 纳尔逊曲线抗氢选材界限 (`nelson`) 与 TSG 21 / HG/T 20660 常用介质危害分类

/// GB/T 151-2014 管壳式热交换器制造公差条目
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HxToleranceRecord {
    /// 检验项目
    pub item: &'static str,
    /// 标准条款
    pub standard_clause: &'static str,
    /// 适用规格范围
    pub nominal_range: &'static str,
    /// 允许公差 / 间隙
    pub tolerance_mm: &'static str,
    /// 制造检验说明
    pub note: &'static str,
}

/// GB/T 151-2014 常用换热器制造公差速查表
pub const HX_TOLERANCE_TABLE: &[HxToleranceRecord] = &[
    HxToleranceRecord {
        item: "管板管孔直径 (I级)",
        standard_clause: "GB/T 151-2014 表31",
        nominal_range: "Φ19 / Φ25 换热管",
        tolerance_mm: "d+0.25 (+0.15/0)",
        note: "强度胀接或胀焊并用管孔，表面粗糙度 Ra≤12.5μm",
    },
    HxToleranceRecord {
        item: "管板管孔直径 (II级)",
        standard_clause: "GB/T 151-2014 表31",
        nominal_range: "Φ19 / Φ25 / Φ32 换热管",
        tolerance_mm: "d+0.40 (+0.20/0)",
        note: "常规强度焊换热管孔，允许轻微扩大便于穿管",
    },
    HxToleranceRecord {
        item: "管孔中心距偏差",
        standard_clause: "GB/T 151-2014 7.4.3",
        nominal_range: "任意相邻两孔 / 累积",
        tolerance_mm: "±0.50 / 累积 ≤±1.0",
        note: "CNC 数控钻床加工时应抽检最小管桥宽度不小于 0.85×理论管桥",
    },
    HxToleranceRecord {
        item: "折流板外径与壳体间隙",
        standard_clause: "GB/T 151-2014 表35",
        nominal_range: "DN ≤ 600 mm",
        tolerance_mm: "Di - (2.5 ~ 3.5)",
        note: "碳钢/低合金钢卷制筒体，抽芯不卡阻且控旁路泄漏",
    },
    HxToleranceRecord {
        item: "折流板外径与壳体间隙",
        standard_clause: "GB/T 151-2014 表35",
        nominal_range: "600 < DN ≤ 1200 mm",
        tolerance_mm: "Di - (4.0 ~ 5.5)",
        note: "壳体椭圆度超标时需局部修磨折流板外缘",
    },
    HxToleranceRecord {
        item: "折流板外径与壳体间隙",
        standard_clause: "GB/T 151-2014 表35",
        nominal_range: "DN > 1200 mm",
        tolerance_mm: "Di - (6.0 ~ 8.0)",
        note: "大直径重型管束宜配滑动滑道与防短路挡板",
    },
    HxToleranceRecord {
        item: "折流板管孔直径",
        standard_clause: "GB/T 151-2014 表34",
        nominal_range: "无支承跨距 ≤ 900 / > 900",
        tolerance_mm: "d+0.8 / d+0.5",
        note: "脉动流或易诱发振动工况取较紧间隙 d+0.4~0.5",
    },
    HxToleranceRecord {
        item: "壳体圆筒圆度",
        standard_clause: "GB/T 150.4-2024",
        nominal_range: "全截面最大最小内径差",
        tolerance_mm: "≤ 0.5%Di 且 ≤ 15",
        note: "浮头/抽芯换热器筒体内焊缝余高须磨平至与母材齐平",
    },
    HxToleranceRecord {
        item: "壳体圆筒直线度",
        standard_clause: "GB/T 150.4-2024",
        nominal_range: "壳体总长 L",
        tolerance_mm: "≤ L/1000",
        note: "长径比大的管壳换热器组装前应拉钢丝检验直线度",
    },
];

/// GB/T 150.3-2024 法兰垫片系数 m 与最小设计压紧比压 y
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GasketMyRecord {
    /// 垫片类型名称
    pub gasket_name: &'static str,
    /// 材料与标准
    pub material_spec: &'static str,
    /// 典型厚度 (mm)
    pub thickness_range_mm: &'static str,
    /// 垫片系数 m
    pub m_factor: f64,
    /// 最小设计压紧比压 y (MPa)
    pub y_mpa: f64,
    /// 适用最高温度 (℃)
    pub max_temp_c: f64,
    /// 推荐密封面型式
    pub facing_hint: &'static str,
}

/// GB/T 150.3-2024 常用法兰垫片 m / y 速查表
pub const GASKET_MY_TABLE: &[GasketMyRecord] = &[
    GasketMyRecord {
        gasket_name: "柔性石墨金属缠绕垫 (带内外环)",
        material_spec: "304/316L + 柔性石墨 (HG/T 20610)",
        thickness_range_mm: "4.5",
        m_factor: 3.0,
        y_mpa: 69.0,
        max_temp_c: 450.0,
        facing_hint: "RF 突面 / MFM 凹凸面",
    },
    GasketMyRecord {
        gasket_name: "PTFE 金属缠绕垫",
        material_spec: "316L + PTFE (HG/T 20610)",
        thickness_range_mm: "4.5",
        m_factor: 2.5,
        y_mpa: 55.0,
        max_temp_c: 200.0,
        facing_hint: "RF / MFM（强腐蚀工况）",
    },
    GasketMyRecord {
        gasket_name: "非石棉纤维橡胶板",
        material_spec: "芳纶纤维压缩板 (HG/T 20606)",
        thickness_range_mm: "3.0",
        m_factor: 2.0,
        y_mpa: 11.0,
        max_temp_c: 200.0,
        facing_hint: "RF / FF（PN≤2.5MPa 低压）",
    },
    GasketMyRecord {
        gasket_name: "非石棉纤维橡胶板 (薄型)",
        material_spec: "芳纶纤维压缩板 (HG/T 20606)",
        thickness_range_mm: "1.5",
        m_factor: 2.75,
        y_mpa: 25.5,
        max_temp_c: 250.0,
        facing_hint: "RF / MFM（中低压）",
    },
    GasketMyRecord {
        gasket_name: "聚四氟乙烯包覆垫",
        material_spec: "PTFE 外皮 + 非金属芯 (HG/T 20607)",
        thickness_range_mm: "3.0",
        m_factor: 2.0,
        y_mpa: 11.0,
        max_temp_c: 150.0,
        facing_hint: "RF / 衬氟与搪玻璃法兰",
    },
    GasketMyRecord {
        gasket_name: "金属包覆垫 (碳钢/不锈钢)",
        material_spec: "08F/304 外包柔性石墨 (HG/T 20609)",
        thickness_range_mm: "3.0 ~ 3.2",
        m_factor: 3.75,
        y_mpa: 62.0,
        max_temp_c: 450.0,
        facing_hint: "MFM / 换热器管箱主法兰",
    },
    GasketMyRecord {
        gasket_name: "金属齿形复合垫",
        material_spec: "304/316L 齿芯 + 石墨贴面 (HG/T 20611)",
        thickness_range_mm: "4.0",
        m_factor: 3.5,
        y_mpa: 55.0,
        max_temp_c: 500.0,
        facing_hint: "MFM / 高温高压管壳法兰",
    },
    GasketMyRecord {
        gasket_name: "金属环垫 (八角/椭圆 软铁)",
        material_spec: "软铁 / 低碳钢 (HG/T 20612)",
        thickness_range_mm: "标准 R/RX",
        m_factor: 5.5,
        y_mpa: 124.0,
        max_temp_c: 450.0,
        facing_hint: "RJ 环连接面 (PN≥10MPa)",
    },
    GasketMyRecord {
        gasket_name: "金属环垫 (八角/椭圆 304/316)",
        material_spec: "304 / 316L 锻环 (HG/T 20612)",
        thickness_range_mm: "标准 R/RX",
        m_factor: 6.5,
        y_mpa: 180.0,
        max_temp_c: 550.0,
        facing_hint: "RJ 环连接面 (CL600~2500)",
    },
];

/// HG/T 20583-2020 螺栓扳手操作空间与最小螺栓间距
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WrenchClearanceRecord {
    /// 螺栓规格
    pub bolt_size: &'static str,
    /// 六角螺母对边宽度 S (mm)
    pub across_flats_s_mm: f64,
    /// 螺栓中心至壳壁/筋板最小径向净距 C (mm)
    pub min_radial_c_mm: f64,
    /// 最小螺栓中心距 P (mm)
    pub min_pitch_p_mm: f64,
    /// 常规套筒外径 (mm)
    pub socket_od_mm: f64,
    /// 液压/梅花扳手回转半径 (mm)
    pub wrench_swing_r_mm: f64,
}

/// 常用压力容器螺栓扳手空间速查表（M12 ~ M64）
pub const WRENCH_CLEARANCE_TABLE: &[WrenchClearanceRecord] = &[
    WrenchClearanceRecord {
        bolt_size: "M12",
        across_flats_s_mm: 18.0,
        min_radial_c_mm: 24.0,
        min_pitch_p_mm: 40.0,
        socket_od_mm: 26.0,
        wrench_swing_r_mm: 32.0,
    },
    WrenchClearanceRecord {
        bolt_size: "M16",
        across_flats_s_mm: 24.0,
        min_radial_c_mm: 30.0,
        min_pitch_p_mm: 52.0,
        socket_od_mm: 34.0,
        wrench_swing_r_mm: 42.0,
    },
    WrenchClearanceRecord {
        bolt_size: "M20",
        across_flats_s_mm: 30.0,
        min_radial_c_mm: 36.0,
        min_pitch_p_mm: 64.0,
        socket_od_mm: 42.0,
        wrench_swing_r_mm: 52.0,
    },
    WrenchClearanceRecord {
        bolt_size: "M24",
        across_flats_s_mm: 36.0,
        min_radial_c_mm: 42.0,
        min_pitch_p_mm: 76.0,
        socket_od_mm: 50.0,
        wrench_swing_r_mm: 62.0,
    },
    WrenchClearanceRecord {
        bolt_size: "M27",
        across_flats_s_mm: 41.0,
        min_radial_c_mm: 46.0,
        min_pitch_p_mm: 84.0,
        socket_od_mm: 56.0,
        wrench_swing_r_mm: 70.0,
    },
    WrenchClearanceRecord {
        bolt_size: "M30",
        across_flats_s_mm: 46.0,
        min_radial_c_mm: 52.0,
        min_pitch_p_mm: 92.0,
        socket_od_mm: 64.0,
        wrench_swing_r_mm: 78.0,
    },
    WrenchClearanceRecord {
        bolt_size: "M33",
        across_flats_s_mm: 50.0,
        min_radial_c_mm: 56.0,
        min_pitch_p_mm: 100.0,
        socket_od_mm: 70.0,
        wrench_swing_r_mm: 85.0,
    },
    WrenchClearanceRecord {
        bolt_size: "M36",
        across_flats_s_mm: 55.0,
        min_radial_c_mm: 60.0,
        min_pitch_p_mm: 108.0,
        socket_od_mm: 76.0,
        wrench_swing_r_mm: 92.0,
    },
    WrenchClearanceRecord {
        bolt_size: "M42",
        across_flats_s_mm: 65.0,
        min_radial_c_mm: 70.0,
        min_pitch_p_mm: 125.0,
        socket_od_mm: 88.0,
        wrench_swing_r_mm: 108.0,
    },
    WrenchClearanceRecord {
        bolt_size: "M48",
        across_flats_s_mm: 75.0,
        min_radial_c_mm: 78.0,
        min_pitch_p_mm: 140.0,
        socket_od_mm: 102.0,
        wrench_swing_r_mm: 122.0,
    },
    WrenchClearanceRecord {
        bolt_size: "M56",
        across_flats_s_mm: 85.0,
        min_radial_c_mm: 88.0,
        min_pitch_p_mm: 162.0,
        socket_od_mm: 116.0,
        wrench_swing_r_mm: 138.0,
    },
    WrenchClearanceRecord {
        bolt_size: "M64",
        across_flats_s_mm: 95.0,
        min_radial_c_mm: 98.0,
        min_pitch_p_mm: 185.0,
        socket_od_mm: 130.0,
        wrench_swing_r_mm: 155.0,
    },
];

/// 按螺栓规格字符串（如 `"M24"`）查询扳手操作空间
#[must_use]
pub fn find_wrench_clearance(bolt_size: &str) -> Option<&'static WrenchClearanceRecord> {
    let norm = bolt_size.trim().to_ascii_uppercase();
    WRENCH_CLEARANCE_TABLE
        .iter()
        .find(|r| r.bolt_size.eq_ignore_ascii_case(&norm))
}

/// API RP 941 纳尔逊曲线抗氢蚀钢种使用上限（参考选材边界）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NelsonCurveRecord {
    /// 钢种名称（含对应国标牌号）
    pub steel_grade: &'static str,
    /// 氢分压 ≤1 MPa 时上限温度 (℃)
    pub max_temp_c_at_1mpa: f64,
    /// 氢分压 5 MPa 时上限温度 (℃)
    pub max_temp_c_at_5mpa: f64,
    /// 氢分压 10 MPa 时上限温度 (℃)
    pub max_temp_c_at_10mpa: f64,
    /// 氢分压 20 MPa 时上限温度 (℃)
    pub max_temp_c_at_20mpa: f64,
    /// 典型适用工况说明
    pub typical_service: &'static str,
}

/// API RP 941 纳尔逊曲线常用抗氢钢种界限参考表（工程初选，正式设计须按最新版 API RP 941 图线复核）
pub const NELSON_CURVE_TABLE: &[NelsonCurveRecord] = &[
    NelsonCurveRecord {
        steel_grade: "碳钢 (Q245R / Q345R)",
        max_temp_c_at_1mpa: 260.0,
        max_temp_c_at_5mpa: 215.0,
        max_temp_c_at_10mpa: 205.0,
        max_temp_c_at_20mpa: 195.0,
        typical_service: "低温临氢分离器、低压含氢缓冲罐",
    },
    NelsonCurveRecord {
        steel_grade: "1.25Cr-0.5Mo (15CrMoR)",
        max_temp_c_at_1mpa: 455.0,
        max_temp_c_at_5mpa: 350.0,
        max_temp_c_at_10mpa: 315.0,
        max_temp_c_at_20mpa: 295.0,
        typical_service: "中压加氢精制换热器壳体、催化重整反应器",
    },
    NelsonCurveRecord {
        steel_grade: "2.25Cr-1Mo (12Cr2Mo1R)",
        max_temp_c_at_1mpa: 480.0,
        max_temp_c_at_5mpa: 455.0,
        max_temp_c_at_10mpa: 440.0,
        max_temp_c_at_20mpa: 425.0,
        typical_service: "高压加氢裂化/加氢精制反应器主力钢种",
    },
    NelsonCurveRecord {
        steel_grade: "2.25Cr-1Mo-0.25V (12Cr2Mo1VR)",
        max_temp_c_at_1mpa: 482.0,
        max_temp_c_at_5mpa: 465.0,
        max_temp_c_at_10mpa: 454.0,
        max_temp_c_at_20mpa: 440.0,
        typical_service: "超高压加氢反应器（抗氢剥离与高温强度更优）",
    },
    NelsonCurveRecord {
        steel_grade: "3Cr-1Mo",
        max_temp_c_at_1mpa: 510.0,
        max_temp_c_at_5mpa: 485.0,
        max_temp_c_at_10mpa: 470.0,
        max_temp_c_at_20mpa: 455.0,
        typical_service: "高温高压临氢反应器与高压换热器",
    },
    NelsonCurveRecord {
        steel_grade: "300 系奥氏体不锈钢 (S30408 / S32168 / S34778)",
        max_temp_c_at_1mpa: 650.0,
        max_temp_c_at_5mpa: 650.0,
        max_temp_c_at_10mpa: 650.0,
        max_temp_c_at_20mpa: 650.0,
        typical_service: "抗高温氢蚀免疫（常用作堆焊/复合层或内构件）",
    },
];

/// 按给定操作温度与氢分压插值估算各抗氢钢种的温度上限，返回最低满足要求的经济钢种。
///
/// 无收录钢种满足工况时返回 `None`（禁止静默返回末行冒充推荐——审计 P1 修正，2026-12-04）。
/// 注意：本表曲线数值为工程初选近似（待 API RP 941 原文终核，见
/// `docs/standards/审计报告_2026-12-04.md` P0-9），正式临氢选材须人工复核。
#[must_use]
pub fn recommend_nelson_steel(
    temp_c: f64,
    h2_partial_pressure_mpa: f64,
) -> Option<&'static NelsonCurveRecord> {
    if !temp_c.is_finite() || !h2_partial_pressure_mpa.is_finite() {
        return None;
    }
    let p = h2_partial_pressure_mpa.max(0.0);
    for rec in NELSON_CURVE_TABLE {
        let limit_t = if p <= 1.0 {
            rec.max_temp_c_at_1mpa
        } else if p <= 5.0 {
            let f = (p - 1.0) / 4.0;
            rec.max_temp_c_at_1mpa + f * (rec.max_temp_c_at_5mpa - rec.max_temp_c_at_1mpa)
        } else if p <= 10.0 {
            let f = (p - 5.0) / 5.0;
            rec.max_temp_c_at_5mpa + f * (rec.max_temp_c_at_10mpa - rec.max_temp_c_at_5mpa)
        } else {
            let f = ((p - 10.0) / 10.0).clamp(0.0, 1.0);
            rec.max_temp_c_at_10mpa + f * (rec.max_temp_c_at_20mpa - rec.max_temp_c_at_10mpa)
        };
        if temp_c <= limit_t {
            return Some(rec);
        }
    }
    None
}

/// TSG 21-2016 / HG/T 20660 常用压力容器介质危害分类条目
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MediumHazardRecord {
    /// 介质中文名称
    pub medium_name: &'static str,
    /// 化学式
    pub formula: &'static str,
    /// TSG 21 介质分组
    pub tsg21_group: &'static str,
    /// 毒性危害程度 (HG/T 20660)
    pub toxicity_level: &'static str,
    /// 是否易燃易爆
    pub explosive: bool,
    /// 典型液态/气态参考密度 (kg/m³)
    pub typical_density_kg_m3: f64,
    /// 选材与检验提示
    pub note: &'static str,
}

/// TSG 21-2016 / HG/T 20660 常用工业介质危害分类速查表
pub const MEDIUM_HAZARD_TABLE: &[MediumHazardRecord] = &[
    MediumHazardRecord {
        medium_name: "液氯 / 氯气",
        formula: "Cl2",
        tsg21_group: "第一组",
        toxicity_level: "高度危害",
        explosive: false,
        typical_density_kg_m3: 1468.0,
        note: "须 100% 射线/超声检测，严格控制含水量防湿氯腐蚀",
    },
    MediumHazardRecord {
        medium_name: "硫化氢",
        formula: "H2S",
        tsg21_group: "第一组",
        toxicity_level: "高度危害",
        explosive: true,
        typical_density_kg_m3: 1.54,
        note: "湿 H2S 工况须按抗硫要求控制硬度 ≤200HB 并做 PWHT",
    },
    MediumHazardRecord {
        medium_name: "液氨 / 氨气",
        formula: "NH3",
        tsg21_group: "第一组",
        toxicity_level: "中度危害",
        explosive: true,
        typical_density_kg_m3: 610.0,
        note: "液氨应力腐蚀敏感，须做焊后消应力热处理 (PWHT)",
    },
    MediumHazardRecord {
        medium_name: "氢气",
        formula: "H2",
        tsg21_group: "第一组",
        toxicity_level: "轻度/窒息",
        explosive: true,
        typical_density_kg_m3: 0.09,
        note: "高温高压临氢须按 API RP 941 纳尔逊曲线选材",
    },
    MediumHazardRecord {
        medium_name: "苯",
        formula: "C6H6",
        tsg21_group: "第一组",
        toxicity_level: "极度危害",
        explosive: true,
        typical_density_kg_m3: 876.0,
        note: "极度危害介质，全焊透结构 + 100% NDT + 气密性试验",
    },
    MediumHazardRecord {
        medium_name: "一氧化碳",
        formula: "CO",
        tsg21_group: "第一组",
        toxicity_level: "高度危害",
        explosive: true,
        typical_density_kg_m3: 1.25,
        note: "高度危害易爆气体，法兰宜选用凹凸面/榫槽面+缠绕垫",
    },
    MediumHazardRecord {
        medium_name: "甲醇",
        formula: "CH3OH",
        tsg21_group: "第一组",
        toxicity_level: "中度危害",
        explosive: true,
        typical_density_kg_m3: 792.0,
        note: "易燃有毒性液体，需配置静电接地与呼吸阀/阻火器",
    },
    MediumHazardRecord {
        medium_name: "丙烷 / 液化石油气 (LPG)",
        formula: "C3H8",
        tsg21_group: "第一组",
        toxicity_level: "轻度危害",
        explosive: true,
        typical_density_kg_m3: 510.0,
        note: "易爆液化气体，大型储存常用 Q370R 球罐或卧式储罐",
    },
    MediumHazardRecord {
        medium_name: "盐酸 (31% 工业级)",
        formula: "HCl(aq)",
        tsg21_group: "第一组",
        toxicity_level: "高度/强腐蚀",
        explosive: false,
        typical_density_kg_m3: 1155.0,
        note: "碳钢需衬丁基胶/PTFE/PFA/PO 防腐，严禁裸碳钢直接接触",
    },
    MediumHazardRecord {
        medium_name: "氢氧化钠 (32% 烧碱)",
        formula: "NaOH(aq)",
        tsg21_group: "第二组",
        toxicity_level: "中度/碱脆",
        explosive: false,
        typical_density_kg_m3: 1350.0,
        note: "高温浓碱存在碱脆风险，须按规范要求做 PWHT",
    },
    MediumHazardRecord {
        medium_name: "水蒸气",
        formula: "H2O(g)",
        tsg21_group: "第二组",
        toxicity_level: "无毒",
        explosive: false,
        typical_density_kg_m3: 5.0,
        note: "常规第二组介质，注意高温蠕变与热膨胀补偿",
    },
    MediumHazardRecord {
        medium_name: "工艺水 / 循环水",
        formula: "H2O",
        tsg21_group: "第二组",
        toxicity_level: "无毒",
        explosive: false,
        typical_density_kg_m3: 1000.0,
        note: "注意氯离子含量对 304/316L 奥氏体不锈钢应力腐蚀的影响",
    },
    MediumHazardRecord {
        medium_name: "氮气 / 压缩空气",
        formula: "N2 / Air",
        tsg21_group: "第二组",
        toxicity_level: "无毒(窒息)",
        explosive: false,
        typical_density_kg_m3: 1.25,
        note: "常规第二组气体，按图 A-2 划类",
    },
];

/// NB/T 47018 / GB/T 5117 常用压力容器焊材推荐条目（借鉴 VCAD hjcl）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeldConsumableRecord {
    /// 母材组合
    pub base_metal_pair: &'static str,
    /// 焊条电弧焊 (SMAW)
    pub smaw_electrode: &'static str,
    /// 氩弧焊丝 (GTAW / TIG)
    pub gtaw_wire: &'static str,
    /// 埋弧焊丝 + 焊剂 (SAW)
    pub saw_wire_flux: &'static str,
    /// 推荐预热温度
    pub preheat_temp_c: &'static str,
    /// 焊后热处理 / 工艺提示
    pub pwht_note: &'static str,
}

/// 常用压力容器焊材速查表
pub const WELD_CONSUMABLE_TABLE: &[WeldConsumableRecord] = &[
    WeldConsumableRecord {
        base_metal_pair: "Q245R / 20# (碳素钢)",
        smaw_electrode: "J427 (E4315)",
        gtaw_wire: "ER50-6 / H08Mn2SiA",
        saw_wire_flux: "H08A + SJ501 / H10Mn2 + SJ101",
        preheat_temp_c: "厚≥32mm 预热≥100℃",
        pwht_note: "碳钢壁厚 >32mm（预热≥100℃时 >38mm）须做 PWHT 600~650℃",
    },
    WeldConsumableRecord {
        base_metal_pair: "Q345R / 16MnII/III (低合金钢)",
        smaw_electrode: "J507 (E5015)",
        gtaw_wire: "ER50-6 / H08Mn2SiA",
        saw_wire_flux: "H10Mn2 + SJ101",
        preheat_temp_c: "厚≥26mm 预热 100~150℃",
        pwht_note: "低合金钢壁厚 >30mm（预热≥100℃时 >34mm）或盛装液氨/湿H2S 须做 PWHT 600~640℃",
    },
    WeldConsumableRecord {
        base_metal_pair: "16MnDR (-40℃ 低温容器)",
        smaw_electrode: "J507RH / W707Ni (E5015-G)",
        gtaw_wire: "ER50-6 / ER70S-G(Ni)",
        saw_wire_flux: "H10Mn2 + SJ101 (低氢)",
        preheat_temp_c: "100~150℃",
        pwht_note: "严格控制焊接线能量 ≤25 kJ/cm，做 -40℃ 低温冲击试验",
    },
    WeldConsumableRecord {
        base_metal_pair: "15CrMoR (珠光体耐热钢)",
        smaw_electrode: "R307 (E5515-B2)",
        gtaw_wire: "TIG-R30 (ER55-B2)",
        saw_wire_flux: "H08CrMoA + SJ101",
        preheat_temp_c: "150~200℃",
        pwht_note: "焊后须及时消氢并做 PWHT 670~700℃",
    },
    WeldConsumableRecord {
        base_metal_pair: "12Cr2Mo1R (2.25Cr-1Mo 抗氢钢)",
        smaw_electrode: "R407 (E6015-B3)",
        gtaw_wire: "TIG-R40 (ER60-B3)",
        saw_wire_flux: "H08Cr2MoA + SJ101",
        preheat_temp_c: "180~250℃",
        pwht_note: "须做回火脆化评定 (J系数/X系数) 及 PWHT 680~710℃",
    },
    WeldConsumableRecord {
        base_metal_pair: "S30408 (304 奥氏体不锈钢)",
        smaw_electrode: "A102 / A107 (E308-16/15)",
        gtaw_wire: "ER308 / H0Cr21Ni10",
        saw_wire_flux: "H0Cr21Ni10 + SJ601",
        preheat_temp_c: "免预热 (层间≤150℃)",
        pwht_note: "小电流快速焊控层间温度，焊后酸洗钝化防晶间腐蚀",
    },
    WeldConsumableRecord {
        base_metal_pair: "S31603 (316L 超低碳不锈钢)",
        smaw_electrode: "A022 (E316L-16)",
        gtaw_wire: "ER316L",
        saw_wire_flux: "H00Cr19Ni12Mo2 + SJ601",
        preheat_temp_c: "免预热 (层间≤150℃)",
        pwht_note: "耐氯离子点蚀，控制铁素体数 FN 3~8",
    },
    WeldConsumableRecord {
        base_metal_pair: "Q345R + S30408/S31603 (异种钢/复合板过渡层)",
        smaw_electrode: "A302 / A307 / A042 (E309L)",
        gtaw_wire: "ER309L",
        saw_wire_flux: "H00Cr24Ni13 + SJ601",
        preheat_temp_c: "基层 100℃ / 复层免预热",
        pwht_note: "先焊基层，再焊高铬镍 E309L 过渡层，最后焊复层",
    },
];

/// 石化压力容器常用 RAL 油漆色卡条目（借鉴 VCAD ral）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RalPaintRecord {
    /// RAL 色号
    pub ral_code: &'static str,
    /// 中文色名
    pub zh_name: &'static str,
    /// RGB 预览色值
    pub rgb: [u8; 3],
    /// 化工装置典型涂装部位
    pub typical_vessel_usage: &'static str,
}

/// 压力容器与石化装置常用 RAL 油漆色卡
pub const RAL_PAINT_TABLE: &[RalPaintRecord] = &[
    RalPaintRecord {
        ral_code: "RAL 7035",
        zh_name: "浅灰色 (Light Grey)",
        rgb: [215, 215, 215],
        typical_vessel_usage: "石化装置压力容器、换热器与储罐最通用标准面漆色",
    },
    RalPaintRecord {
        ral_code: "RAL 7032",
        zh_name: "卵石灰 (Pebble Grey)",
        rgb: [184, 183, 153],
        typical_vessel_usage: "化工厂区设备本体、裙座与操作平台护栏常用色",
    },
    RalPaintRecord {
        ral_code: "RAL 9006",
        zh_name: "白铝色 (White Aluminium)",
        rgb: [165, 165, 165],
        typical_vessel_usage: "耐高温有机硅铝粉漆（200~450℃ 非保温高温设备）",
    },
    RalPaintRecord {
        ral_code: "RAL 7040",
        zh_name: "窗灰色 (Window Grey)",
        rgb: [152, 158, 161],
        typical_vessel_usage: "钢结构支座、鞍座与重型设备框架面漆",
    },
    RalPaintRecord {
        ral_code: "RAL 5012",
        zh_name: "淡蓝色 (Light Blue)",
        rgb: [59, 131, 189],
        typical_vessel_usage: "空分/仪表风储罐、脱盐水/纯水储罐识别色",
    },
    RalPaintRecord {
        ral_code: "RAL 6018",
        zh_name: "黄绿色 (Yellow Green)",
        rgb: [87, 166, 57],
        typical_vessel_usage: "工艺水/循环水设备及环保脱硫吸收塔常用识别色",
    },
    RalPaintRecord {
        ral_code: "RAL 1021",
        zh_name: "油菜黄 (Rape Yellow)",
        rgb: [243, 218, 11],
        typical_vessel_usage: "钢直梯护笼、平台踢脚板、吊耳及安全警示标识",
    },
    RalPaintRecord {
        ral_code: "RAL 3000",
        zh_name: "火焰红 (Flame Red)",
        rgb: [175, 43, 30],
        typical_vessel_usage: "消防水罐、安全阀放空标识及紧急切断装置",
    },
    RalPaintRecord {
        ral_code: "RAL 9005",
        zh_name: "墨黑色 (Jet Black)",
        rgb: [14, 14, 16],
        typical_vessel_usage: "设备位号喷字、介质流向箭头及高温重油管线",
    },
];

/// 过程设备工程设计常见问答与避坑速查条目（结合一线工程实践与现行国标/行标）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesignQaRecord {
    /// 序号编码（如 `Q01`）
    pub code: &'static str,
    /// 专业分类（壳体与封头 / 开孔与人手孔 / 支座与梯台 / 法兰与换热器 / 检验与法规）
    pub category: &'static str,
    /// 工程设计常见问题
    pub question: &'static str,
    /// 标准依据（含年号）
    pub standard_basis: &'static str,
    /// 核心设计结论与避坑要点
    pub answer: &'static str,
}

/// 过程设备设计高频工程问答与审图避坑速查库
pub const DESIGN_QA_TABLE: &[DesignQaRecord] = &[
    // 一、壳体与封头
    DesignQaRecord {
        code: "Q01",
        category: "壳体与封头",
        question: "标准椭圆封头（EHA/EHB）为什么必须同时标注投料厚度与最小成形厚度？",
        standard_basis: "GB/T 25198-2023 / GB/T 150.4-2024",
        answer: "封头冲压或旋压成形时过渡区减薄，制造图与技术特性表须明确最小成形厚度 δmin（不得小于名义厚度减去钢板负偏差 C1 与成形减薄量，通常按 δmin ≥ δn - C1 - 成形裕量或计算厚度+腐蚀裕量校核），并写明规格如 EHA2200×48(42.42)。",
    },
    DesignQaRecord {
        code: "Q02",
        category: "壳体与封头",
        question: "标准椭圆封头直边高度 h 如何选取？",
        standard_basis: "GB/T 25198-2023",
        answer: "DN ≤ 2000 且 δn ≤ 10mm 常取 h = 25mm；DN > 2000 或 δn > 10mm 常取 h = 40mm；厚壁或需要容纳封头侧近环缝开孔/保温支承时可按制造厂模具取 h = 50mm。",
    },
    DesignQaRecord {
        code: "Q03",
        category: "壳体与封头",
        question: "不锈钢复合板（如 Q345R+S30408）的复层厚度能否计入承压计算厚度？",
        standard_basis: "GB/T 150.3-2024 / NB/T 47002.1-2019",
        answer: "常规设计仅以基层名义厚度减去基层负偏差与腐蚀裕量参与强度计算，复层（通常 2~4mm）仅作耐蚀层不计入强度；BOM 须在备注列单独标出复层重量（如 S.S=xx.xxx kg）以便核价与采购，且基层/复层密度分别取 7.85 与 7.93 g/cm³。",
    },
    DesignQaRecord {
        code: "Q04",
        category: "壳体与封头",
        question: "相邻筒节 A 类纵焊缝错开距离有什么强制要求？",
        standard_basis: "GB/T 150.4-2024",
        answer: "相邻筒节的 A 类纵焊缝以及封头拼缝与相邻筒节 A 类纵焊缝之间的外圆弧长错开距离应大于筒体厚度的 3 倍（3δ），且不得小于 100mm；排板下料图应显式校核跨筒节最小错缝值并避开接管开孔。",
    },
    DesignQaRecord {
        code: "Q05",
        category: "壳体与封头",
        question: "无折边锥壳半顶角 α 超过多少度时需改用折边锥壳或加强段？",
        standard_basis: "GB/T 150.3-2024",
        answer: "内压无折边锥壳半顶角 α > 30° 时须按规范校核大端/小端过渡区局部应力并增设加强段或改用带折边锥壳；α > 45° 时不宜采用常规简化公式，应按折边过渡或应力分析设计。",
    },
    DesignQaRecord {
        code: "Q06",
        category: "壳体与封头",
        question: "外压/真空容器什么时候优先设置外加强圈而不是一味加厚筒体？",
        standard_basis: "GB/T 150.3-2024",
        answer: "长径比 L/Do 较大、薄壁大直径全真空（-0.1 MPa）容器失稳控制壁厚，增设外加强圈可显著缩短计算长度 L，大幅降低主体钢材重量；加强圈需满足最小惯性矩 Is 要求且与筒体焊缝避开主焊缝与管口。",
    },
    // 二、开孔与人手孔
    DesignQaRecord {
        code: "Q07",
        category: "开孔与人手孔",
        question: "人孔开孔方向与铰链/回转盖开启朝向设计时有哪些避坑要点？",
        standard_basis: "HG/T 21514~21535-2014 / HG/T 20583-2020",
        answer: "人孔方位应避开相邻平台主立柱、梯子护笼、仪表桥架及工艺主管廊；水平回转盖（如 HG/T 21518）应向操作平台空旷侧开启并校核 180° 旋转扫掠半径，避免与护栏或相邻法兰干涉；立式设备顶人孔需核查吊臂/转臂旋转空间与检修通道净高。",
    },
    DesignQaRecord {
        code: "Q08",
        category: "开孔与人手孔",
        question: "什么情况下开孔可以免除另行补强？补强圈上为什么必须开 M10×1 孔？",
        standard_basis: "GB/T 150.3-2024 / NB/T 11025-2022（替代 JB/T 4736）",
        answer: "当满足设计压力 ≤ 2.5 MPa、相邻开孔中心距不小于两孔径之和的 2 倍且接管公称直径 ≤ 89mm（具体按壁厚查表）时可免补强；采用补强圈时，必须在非主受力方位钻至少 1 个 M10×1 检漏信号孔，用于 0.4~0.5 MPa 压缩空气检漏并防止焊后封闭空腔鼓包。",
    },
    DesignQaRecord {
        code: "Q09",
        category: "开孔与人手孔",
        question: "接管开孔能否落在壳体 A/B 类主焊缝上？若无法避开如何处理？",
        standard_basis: "GB/T 150.4-2024",
        answer: "接管开孔应优先避开 A、B 类焊缝及其热影响区（一般要求开孔边缘或补强圈边缘距焊缝 ≥ 50mm）；当结构受限无法避开时，被开孔覆盖及周围规定范围内的焊缝须实施 100% 射线（RT）或超声（UT）检测合格。",
    },
    DesignQaRecord {
        code: "Q10",
        category: "开孔与人手孔",
        question: "接管最小外伸高度 H 如何确定？保温设备容易忽略什么？",
        standard_basis: "HG/T 20583-2020",
        answer: "接管外伸高度（壳体外壁至法兰密封面）必须同时满足：保温层厚度 + 螺栓拆卸净空间（至少螺栓露出长度加螺母厚）+ 补强圈/焊脚高度，通常裸罐不小于 150mm，保温罐（δ=80~100mm）DN100 以上常取 200~250mm。",
    },
    DesignQaRecord {
        code: "Q11",
        category: "开孔与人手孔",
        question: "容器管法兰与设备法兰螺栓孔为什么要求「跨中均布」？",
        standard_basis: "HG/T 20592-2009 / NB/T 47020-2012",
        answer: "所有法兰螺栓孔均应跨设备主轴线（0°/90°/180°/270°）对称均布，不得有螺栓孔落在主坐标轴线上，以保证管道专业对接安装一致、扳手操作空间对称且避免底排液/液位计接口被螺栓挡死。",
    },
    // 三、支座与梯台
    DesignQaRecord {
        code: "Q12",
        category: "支座与梯台",
        question: "卧式容器双鞍座的固定端、滑动端和外伸端长度 A 怎么定？",
        standard_basis: "NB/T 47065.1-2018",
        answer: "双鞍座必须一端设为固定端（圆孔）、一端设为滑动端（腰圆孔），固定端优先靠近重型工艺管道接口侧以减少管道热位移推力；外伸长度 A 宜取 A ≤ 0.2L（且尽量不超过 0.5Ro）以利用封头刚度加强圆筒截面，鞍座包角优先取 120°（薄壁大直径取 150°）。",
    },
    DesignQaRecord {
        code: "Q13",
        category: "支座与梯台",
        question: "立式容器在运输阶段增设的「运输鞍座」在图纸和 BOM 中应如何处理？",
        standard_basis: "HG/T 20583-2020 / 企业制造惯例",
        answer: "大型立式塔器卧置发运时配置的运输鞍座属于临时工装，应在图面与 BOM 备注栏明确标注「运输鞍座(临时)」，不计入设备操作净重与基础载荷，发运到场吊装前拆除。",
    },
    DesignQaRecord {
        code: "Q14",
        category: "支座与梯台",
        question: "圆形塔器平台（HG/T 21543）托架方位角与槽钢开口方向如何排布？",
        standard_basis: "HG/T 21543-2009",
        answer: "先按塔体半径与保温层厚度确定标准内半径 R1 与平台宽度 W，再按相邻托架最大允许间距（约 1500~1600mm）反推推荐夹角（通常 30°~45°）及直梯与相邻托架夹角（约 15°~22°）；槽钢梁开口方向按「顺/逆」错向布置，确保安全门向平台内侧开启。",
    },
    DesignQaRecord {
        code: "Q15",
        category: "支座与梯台",
        question: "塔器裙座地脚螺栓孔方位图与裙座排气管/检查孔怎么配合？",
        standard_basis: "NB/T 47041-2014",
        answer: "裙座地脚螺栓须跨 0°/90°/180°/270° 主轴均布，基础环厚度与筋板高度按风载/地震倾覆力矩校核；裙座上部应设排气管防可燃气体积聚，下部设检查孔与引出管穿孔套管，且所有开孔须避开地脚螺栓座筋板。",
    },
    DesignQaRecord {
        code: "Q16",
        category: "支座与梯台",
        question: "高塔 20 层以上梯子平台批量定制时，梯段组合与平台标高如何衔接？",
        standard_basis: "HG/T 21543-2009 / GB 4053.1-2009",
        answer: "单段钢直梯攀登高度超过 6m（或按石化规范 5~6m）须设中间休息平台，护笼自距基准面 2.2~2.5m 起设；立梯上端扶手应高出平台面 1050~1200mm，相邻梯段宜左右交替布置并按标准梯段（T1/T2/T3 系列）组合以减少非标下料。",
    },
    // 四、法兰与换热器
    DesignQaRecord {
        code: "Q17",
        category: "法兰与换热器",
        question: "为什么设计压力 1.6 MPa、温度 300℃ 时不能直接选用 PN16 碳钢法兰？",
        standard_basis: "HG/T 20592-2009",
        answer: "管法兰公称压力 PN 指常温（20℃）基准压力，温度升高后材料许用应力下降，PN16 碳钢（3E0 组）在 300℃ 时 MAWP 已降至约 1.11 MPa < 1.6 MPa，必须升档至 PN25 或更换高等级锻件。",
    },
    DesignQaRecord {
        code: "Q18",
        category: "法兰与换热器",
        question: "HG/T 20615 美标系列法兰配套垫片和螺柱/螺母应采用什么标准号？",
        standard_basis: "HG/T 20615 / 20633 / 20634-2009",
        answer: "Class 系列（美洲体系）管法兰按 HG/T 20615-2009 选用，配套缠绕垫/金属垫按 HG/T 20631~20633-2009，配套专用全螺纹螺柱与螺母按 HG/T 20634-2009；严禁将欧标 PN 系列与美标 Class 系列螺栓/垫片混配。",
    },
    DesignQaRecord {
        code: "Q19",
        category: "法兰与换热器",
        question: "固定管板与浮头式换热器折流板外径和管孔间隙怎么控？",
        standard_basis: "GB/T 151-2014",
        answer: "折流板外径与壳体内径之间需留装配间隙（按 DN 分档约 2.5~6.5mm），管孔比换热管外径大 0.4~0.8mm（I 级管束更严）；抽芯式浮头/U 形管换热器须保证管束外切圆小于壳体最小内径及滑道净空。",
    },
    DesignQaRecord {
        code: "Q20",
        category: "法兰与换热器",
        question: "缠绕垫片（m=3.0, y=69 MPa）与非金属软垫（PTFE/石棉）选型区别是什么？",
        standard_basis: "GB/T 150.3-2024 / HG/T 20610-2009",
        answer: "非金属软垫压紧比压 y 低、适用于低压常温或钢衬四氟等低载荷密封面；金属缠绕垫需较高预紧力（y=69 MPa），适用于中高压、温度波动工况，且突面 RF 法兰宜带内外加强环防失稳压溃。",
    },
    // 五、检验与法规
    DesignQaRecord {
        code: "Q21",
        category: "检验与法规",
        question: "TSG 21-2016 压力容器划类（第 I/II/III 类）的核心判定维度是什么？",
        standard_basis: "TSG 21-2016 附件 A",
        answer: "先按介质毒性与易燃易爆性划分为第一组（极度/高度危害或易爆）与第二组（其他），再在对应 P-V 分类图中按设计压力 P（MPa）与几何容积 V（m³）落点确定 I/II/III 类，从而决定制造许可级别与法定监检要求。",
    },
    DesignQaRecord {
        code: "Q22",
        category: "检验与法规",
        question: "液压试验压力如何计算？立式塔器卧置水压试验时要不要叠加液柱静压力？",
        standard_basis: "GB/T 150.1-2024 / TSG 21-2016",
        answer: "内压容器液压试验压力 pT = 1.25·p·([σ]/[σ]^t)，且须校核试验工况下壳体薄膜应力 ≤ 0.9·Rel·φ；立式容器卧置试压时，除按公式计算外还须计入立置操作时的最大液柱静压力差值。",
    },
    DesignQaRecord {
        code: "Q23",
        category: "检验与法规",
        question: "碳钢（Q345R）压力容器厚度达到多少需要做焊后热处理（PWHT）？",
        standard_basis: "GB/T 150.4-2024",
        answer: "按表 4（不焊前预热口径）：耐热铬钼钢（15CrMoR/14Cr1MoR 等）任意厚度均须 PWHT；高强钢 Q370R/Q420R 与低温钢 09MnNiDR/08Ni3DR 焊接厚度 > 25mm；碳素钢（Q245R/Q235B）与普低合金钢（Q345R/16MnDR）> 32mm；纯奥氏体及双相不锈钢免除常规 PWHT。复合板按基层判定；盛装极度/高度危害介质或有应力腐蚀倾向时另行强制。焊前预热 100℃ 以上的放宽值以表 4 原文为准（判定逻辑见 pwht 模块，与报价、合规审计同源）。",
    },
    DesignQaRecord {
        code: "Q24",
        category: "检验与法规",
        question: "钢衬四氟（PTFE）/ 钢衬胶容器与常规碳钢容器在检验上有什么特殊门禁？",
        standard_basis: "HG/T 20678-2000 / HG/T 21501",
        answer: "衬里前基体焊缝须打磨平齐、内转角倒圆（R ≥ 5~10mm）且水压试验合格；衬里完成后严禁在壳体上再施焊，须逐面执行高电压电火花致密性检测（无击穿针孔）并核查法兰翻边厚度对应的加长螺栓长度。",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handbook_tables_are_populated_and_lookup_helpers_work() {
        assert!(HX_TOLERANCE_TABLE.len() >= 8);
        assert!(GASKET_MY_TABLE.len() >= 8);
        assert!(WRENCH_CLEARANCE_TABLE.len() >= 10);
        assert!(NELSON_CURVE_TABLE.len() >= 5);
        assert!(MEDIUM_HAZARD_TABLE.len() >= 10);
        assert!(WELD_CONSUMABLE_TABLE.len() >= 8);
        assert!(RAL_PAINT_TABLE.len() >= 8);
        assert!(DESIGN_QA_TABLE.len() >= 20);

        let w24 = find_wrench_clearance("m24");
        assert!(w24.is_some());
        assert_eq!(w24.map(|r| r.across_flats_s_mm), Some(36.0));

        // 低温低压应选碳钢；高温高压临氢应升级到 2.25Cr-1Mo 或更高
        let low_ok = recommend_nelson_steel(180.0, 2.0)
            .map(|r| r.steel_grade)
            .is_some_and(|g| g.contains("碳钢"));
        assert!(low_ok);
        let high_ok = recommend_nelson_steel(430.0, 12.0)
            .map(|r| r.steel_grade)
            .is_some_and(|g| g.contains("2.25Cr") || g.contains("3Cr"));
        assert!(high_ok);
        assert!(recommend_nelson_steel(550.0, 18.0).is_some_and(|r| r.steel_grade.contains("300")));
        // 超收录上限工况必须返回 None（审计 P1 修正：禁止末行冒充推荐，2026-12-04）
        assert!(recommend_nelson_steel(700.0, 5.0).is_none());
        assert!(recommend_nelson_steel(f64::NAN, 5.0).is_none());
    }
}
