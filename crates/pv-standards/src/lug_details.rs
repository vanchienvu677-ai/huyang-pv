//! HG/T 21574-2018《化工设备吊耳设计选用规范》AX / TP / HP / AP 细部几何原表
//!
//! 数据真源：官方出版扫描件 `HG/T 21574-2018`（2018 年新版）逐格录入，并与 VCAD `data/lug/` 交叉比对：
//! - 第 7 章 表 7.0.2 / 7.0.5-1：顶部板式吊耳（TPA/TPB-1 ~ TP-7）
//! - 第 8 章 表 8.0.2 / 8.0.4：卧式设备板式吊耳（HP-1 ~ HP-6）
//! - 第 10 章 表 10.0.2 / 10.0.4：轴式吊耳（AXA-1~4 / AXB-5~6 / AXC-7~12）
//! - 第 11 章 表 11.0.2 / 11.0.3：尾部吊耳（APA-1~5 / APB-6~10）

use serde::{Deserialize, Serialize};

/// HG/T 21574-2018 轴式吊耳（AXA / AXB / AXC）细部尺寸记录（表 10.0.2 & 表 10.0.4）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AxLugDetailRecord {
    /// 执行标准号
    pub standard: &'static str,
    /// 系列代号（如 `"AXA-1"`、`"AXB-5"`、`"AXC-7"`）
    pub code: &'static str,
    /// 公称吊重（t）
    pub rated_load_ton: f64,
    /// 管轴公称直径 DN（mm）
    pub pipe_dn_mm: u32,
    /// AXC 型筋板外廓方宽 T（mm，AXA/AXB 为 0）
    pub rib_span_t_mm: f64,
    /// 管轴外径 D0（mm）
    pub shaft_od_d0_mm: f64,
    /// 垫板外径 D1（mm）
    pub pad_od_d1_mm: f64,
    /// 挡板外径 D2（mm）
    pub baffle_od_d2_mm: f64,
    /// 外伸总长 L（mm）
    pub projection_l_mm: f64,
    /// 管轴壁厚 S（mm）
    pub shaft_thk_s_mm: f64,
    /// 挡板厚度 S2（mm）
    pub baffle_thk_s2_mm: f64,
    /// 参考质量（按标准基准垫板厚 S1=10 mm 计，kg）
    pub ref_mass_s1_10_kg: f64,
}

/// HG/T 21574-2018 表 10.0.2 / 表 10.0.4 轴式吊耳全系列 12 档（10t ~ 300t）
pub const AX_LUG_DETAIL_STANDARDS: &[AxLugDetailRecord] = &[
    AxLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "AXA-1",
        rated_load_ton: 10.0,
        pipe_dn_mm: 150,
        rib_span_t_mm: 0.0,
        shaft_od_d0_mm: 159.0,
        pad_od_d1_mm: 310.0,
        baffle_od_d2_mm: 260.0,
        projection_l_mm: 120.0,
        shaft_thk_s_mm: 12.0,
        baffle_thk_s2_mm: 16.0,
        ref_mass_s1_10_kg: 16.7,
    },
    AxLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "AXA-2",
        rated_load_ton: 12.5,
        pipe_dn_mm: 180,
        rib_span_t_mm: 0.0,
        shaft_od_d0_mm: 194.0,
        pad_od_d1_mm: 370.0,
        baffle_od_d2_mm: 300.0,
        projection_l_mm: 130.0,
        shaft_thk_s_mm: 12.0,
        baffle_thk_s2_mm: 18.0,
        ref_mass_s1_10_kg: 23.6,
    },
    AxLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "AXA-3",
        rated_load_ton: 17.5,
        pipe_dn_mm: 200,
        rib_span_t_mm: 0.0,
        shaft_od_d0_mm: 219.0,
        pad_od_d1_mm: 410.0,
        baffle_od_d2_mm: 320.0,
        projection_l_mm: 140.0,
        shaft_thk_s_mm: 14.0,
        baffle_thk_s2_mm: 20.0,
        ref_mass_s1_10_kg: 30.7,
    },
    AxLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "AXA-4",
        rated_load_ton: 30.0,
        pipe_dn_mm: 250,
        rib_span_t_mm: 0.0,
        shaft_od_d0_mm: 273.0,
        pad_od_d1_mm: 510.0,
        baffle_od_d2_mm: 400.0,
        projection_l_mm: 150.0,
        shaft_thk_s_mm: 16.0,
        baffle_thk_s2_mm: 20.0,
        ref_mass_s1_10_kg: 47.4,
    },
    AxLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "AXB-5",
        rated_load_ton: 45.0,
        pipe_dn_mm: 300,
        rib_span_t_mm: 0.0,
        shaft_od_d0_mm: 325.0,
        pad_od_d1_mm: 580.0,
        baffle_od_d2_mm: 450.0,
        projection_l_mm: 160.0,
        shaft_thk_s_mm: 16.0,
        baffle_thk_s2_mm: 22.0,
        ref_mass_s1_10_kg: 63.8,
    },
    AxLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "AXB-6",
        rated_load_ton: 60.0,
        pipe_dn_mm: 350,
        rib_span_t_mm: 0.0,
        shaft_od_d0_mm: 377.0,
        pad_od_d1_mm: 680.0,
        baffle_od_d2_mm: 530.0,
        projection_l_mm: 180.0,
        shaft_thk_s_mm: 18.0,
        baffle_thk_s2_mm: 24.0,
        ref_mass_s1_10_kg: 93.5,
    },
    AxLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "AXC-7",
        rated_load_ton: 75.0,
        pipe_dn_mm: 400,
        rib_span_t_mm: 150.0,
        shaft_od_d0_mm: 426.0,
        pad_od_d1_mm: 760.0,
        baffle_od_d2_mm: 570.0,
        projection_l_mm: 200.0,
        shaft_thk_s_mm: 18.0,
        baffle_thk_s2_mm: 24.0,
        ref_mass_s1_10_kg: 136.2,
    },
    AxLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "AXC-8",
        rated_load_ton: 85.0,
        pipe_dn_mm: 450,
        rib_span_t_mm: 160.0,
        shaft_od_d0_mm: 480.0,
        pad_od_d1_mm: 840.0,
        baffle_od_d2_mm: 650.0,
        projection_l_mm: 220.0,
        shaft_thk_s_mm: 18.0,
        baffle_thk_s2_mm: 24.0,
        ref_mass_s1_10_kg: 170.0,
    },
    AxLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "AXC-9",
        rated_load_ton: 130.0,
        pipe_dn_mm: 600,
        rib_span_t_mm: 210.0,
        shaft_od_d0_mm: 630.0,
        pad_od_d1_mm: 1000.0,
        baffle_od_d2_mm: 800.0,
        projection_l_mm: 250.0,
        shaft_thk_s_mm: 18.0,
        baffle_thk_s2_mm: 24.0,
        ref_mass_s1_10_kg: 240.5,
    },
    AxLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "AXC-10",
        rated_load_ton: 160.0,
        pipe_dn_mm: 700,
        rib_span_t_mm: 240.0,
        shaft_od_d0_mm: 720.0,
        pad_od_d1_mm: 1200.0,
        baffle_od_d2_mm: 900.0,
        projection_l_mm: 250.0,
        shaft_thk_s_mm: 18.0,
        baffle_thk_s2_mm: 24.0,
        ref_mass_s1_10_kg: 292.5,
    },
    AxLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "AXC-11",
        rated_load_ton: 260.0,
        pipe_dn_mm: 800,
        rib_span_t_mm: 260.0,
        shaft_od_d0_mm: 832.0,
        pad_od_d1_mm: 1400.0,
        baffle_od_d2_mm: 1000.0,
        projection_l_mm: 250.0,
        shaft_thk_s_mm: 20.0,
        baffle_thk_s2_mm: 26.0,
        ref_mass_s1_10_kg: 378.2,
    },
    AxLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "AXC-12",
        rated_load_ton: 300.0,
        pipe_dn_mm: 900,
        rib_span_t_mm: 300.0,
        shaft_od_d0_mm: 948.0,
        pad_od_d1_mm: 1800.0,
        baffle_od_d2_mm: 1200.0,
        projection_l_mm: 300.0,
        shaft_thk_s_mm: 24.0,
        baffle_thk_s2_mm: 32.0,
        ref_mass_s1_10_kg: 659.8,
    },
];

/// HG/T 21574-2018 顶部板式吊耳（TPA / TPB）与卧式板式吊耳（HP）细部几何记录（表 7.0.2 / 表 8.0.2）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlateLugDetailRecord {
    /// 执行标准号
    pub standard: &'static str,
    /// 系列代号（如 `"TP-1"`~`"TP-7"`、`"HP-1"`~`"HP-6"`）
    pub code: &'static str,
    /// 公称吊重（t）
    pub rated_load_ton: f64,
    /// 吊耳板厚 S（mm）
    pub plate_s_mm: f64,
    /// 销孔直径 D（mm）
    pub pin_hole_dia_mm: f64,
    /// 外伸/板高 L（mm）
    pub height_l_mm: f64,
    /// 顶部圆弧半径 R（mm）
    pub radius_r_mm: f64,
    /// 垫板长 L_TP（mm）
    pub pad_len_mm: f64,
    /// 垫板宽 H_TP（mm）
    pub pad_width_mm: f64,
    /// 参考质量（TPA 无垫板，或 HP 按 S1=10 mm，kg）
    pub ref_mass_kg: f64,
}

/// HG/T 21574-2018 表 7.0.2 / 表 7.0.5-1 顶部板式吊耳（TPA/TPB）全系列 7 档
pub const TP_LUG_DETAIL_STANDARDS: &[PlateLugDetailRecord] = &[
    PlateLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "TP-1",
        rated_load_ton: 1.0,
        plate_s_mm: 16.0,
        pin_hole_dia_mm: 50.0,
        height_l_mm: 80.0,
        radius_r_mm: 50.0,
        pad_len_mm: 120.0,
        pad_width_mm: 60.0,
        ref_mass_kg: 1.7,
    },
    PlateLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "TP-2",
        rated_load_ton: 3.5,
        plate_s_mm: 18.0,
        pin_hole_dia_mm: 50.0,
        height_l_mm: 140.0,
        radius_r_mm: 65.0,
        pad_len_mm: 220.0,
        pad_width_mm: 140.0,
        ref_mass_kg: 4.4,
    },
    PlateLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "TP-3",
        rated_load_ton: 7.5,
        plate_s_mm: 24.0,
        pin_hole_dia_mm: 80.0,
        height_l_mm: 140.0,
        radius_r_mm: 95.0,
        pad_len_mm: 310.0,
        pad_width_mm: 200.0,
        ref_mass_kg: 8.4,
    },
    PlateLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "TP-4",
        rated_load_ton: 10.0,
        plate_s_mm: 32.0,
        pin_hole_dia_mm: 100.0,
        height_l_mm: 140.0,
        radius_r_mm: 105.0,
        pad_len_mm: 400.0,
        pad_width_mm: 200.0,
        ref_mass_kg: 12.0,
    },
    PlateLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "TP-5",
        rated_load_ton: 12.5,
        plate_s_mm: 34.0,
        pin_hole_dia_mm: 100.0,
        height_l_mm: 140.0,
        radius_r_mm: 105.0,
        pad_len_mm: 440.0,
        pad_width_mm: 220.0,
        ref_mass_kg: 12.8,
    },
    PlateLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "TP-6",
        rated_load_ton: 15.0,
        plate_s_mm: 42.0,
        pin_hole_dia_mm: 105.0,
        height_l_mm: 150.0,
        radius_r_mm: 115.0,
        pad_len_mm: 500.0,
        pad_width_mm: 250.0,
        ref_mass_kg: 18.9,
    },
    PlateLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "TP-7",
        rated_load_ton: 15.0,
        plate_s_mm: 44.0,
        pin_hole_dia_mm: 105.0,
        height_l_mm: 150.0,
        radius_r_mm: 115.0,
        pad_len_mm: 560.0,
        pad_width_mm: 280.0,
        ref_mass_kg: 19.8,
    },
];

/// HG/T 21574-2018 表 8.0.2 / 表 8.0.4 卧式设备板式吊耳（HP）全系列 6 档
pub const HP_LUG_DETAIL_STANDARDS: &[PlateLugDetailRecord] = &[
    PlateLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "HP-1",
        rated_load_ton: 3.5,
        plate_s_mm: 18.0,
        pin_hole_dia_mm: 50.0,
        height_l_mm: 140.0,
        radius_r_mm: 65.0,
        pad_len_mm: 220.0,
        pad_width_mm: 140.0,
        ref_mass_kg: 7.3,
    },
    PlateLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "HP-2",
        rated_load_ton: 7.5,
        plate_s_mm: 24.0,
        pin_hole_dia_mm: 80.0,
        height_l_mm: 140.0,
        radius_r_mm: 95.0,
        pad_len_mm: 310.0,
        pad_width_mm: 200.0,
        ref_mass_kg: 13.6,
    },
    PlateLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "HP-3",
        rated_load_ton: 10.0,
        plate_s_mm: 32.0,
        pin_hole_dia_mm: 100.0,
        height_l_mm: 140.0,
        radius_r_mm: 105.0,
        pad_len_mm: 400.0,
        pad_width_mm: 200.0,
        ref_mass_kg: 18.3,
    },
    PlateLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "HP-4",
        rated_load_ton: 12.5,
        plate_s_mm: 34.0,
        pin_hole_dia_mm: 100.0,
        height_l_mm: 140.0,
        radius_r_mm: 105.0,
        pad_len_mm: 440.0,
        pad_width_mm: 220.0,
        ref_mass_kg: 20.4,
    },
    PlateLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "HP-5",
        rated_load_ton: 15.0,
        plate_s_mm: 36.0,
        pin_hole_dia_mm: 100.0,
        height_l_mm: 140.0,
        radius_r_mm: 105.0,
        pad_len_mm: 500.0,
        pad_width_mm: 250.0,
        ref_mass_kg: 23.4,
    },
    PlateLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "HP-6",
        rated_load_ton: 15.0,
        plate_s_mm: 38.0,
        pin_hole_dia_mm: 100.0,
        height_l_mm: 140.0,
        radius_r_mm: 105.0,
        pad_len_mm: 560.0,
        pad_width_mm: 280.0,
        ref_mass_kg: 26.6,
    },
];

/// HG/T 21574-2018 尾部吊耳（APA / APB）细部尺寸记录（表 11.0.2 & 表 11.0.3）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ApLugDetailRecord {
    /// 执行标准号
    pub standard: &'static str,
    /// 系列代号（`"APA-1"`~`"APA-5"`、`"APB-6"`~`"APB-10"`）
    pub code: &'static str,
    /// 公称吊重（t）
    pub rated_load_ton: f64,
    /// 耳板厚 S（mm）
    pub plate_s_mm: f64,
    /// 加强板/副板厚 S1（mm）
    pub side_plate_s1_mm: f64,
    /// 销孔直径 D（mm）
    pub pin_hole_dia_mm: f64,
    /// 加强环外径 D1（mm）
    pub boss_od_d1_mm: f64,
    /// 端部圆弧半径 R（mm）
    pub radius_r_mm: f64,
    /// 销孔中心距底端长度 L（mm）
    pub length_l_mm: f64,
    /// 单套理论质量（kg；APB 为两块吊耳板总质量）
    pub mass_kg: f64,
}

/// HG/T 21574-2018 表 11.0.2 / 表 11.0.3 尾部吊耳全系列 10 档（10t ~ 300t）
pub const AP_LUG_DETAIL_STANDARDS: &[ApLugDetailRecord] = &[
    ApLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "APA-1",
        rated_load_ton: 10.0,
        plate_s_mm: 12.0,
        side_plate_s1_mm: 8.0,
        pin_hole_dia_mm: 80.0,
        boss_od_d1_mm: 160.0,
        radius_r_mm: 100.0,
        length_l_mm: 240.0,
        mass_kg: 6.3,
    },
    ApLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "APA-2",
        rated_load_ton: 15.0,
        plate_s_mm: 16.0,
        side_plate_s1_mm: 10.0,
        pin_hole_dia_mm: 80.0,
        boss_od_d1_mm: 160.0,
        radius_r_mm: 100.0,
        length_l_mm: 240.0,
        mass_kg: 8.3,
    },
    ApLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "APA-3",
        rated_load_ton: 25.0,
        plate_s_mm: 24.0,
        side_plate_s1_mm: 10.0,
        pin_hole_dia_mm: 90.0,
        boss_od_d1_mm: 200.0,
        radius_r_mm: 125.0,
        length_l_mm: 245.0,
        mass_kg: 15.5,
    },
    ApLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "APA-4",
        rated_load_ton: 35.0,
        plate_s_mm: 30.0,
        side_plate_s1_mm: 10.0,
        pin_hole_dia_mm: 100.0,
        boss_od_d1_mm: 220.0,
        radius_r_mm: 125.0,
        length_l_mm: 250.0,
        mass_kg: 19.0,
    },
    ApLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "APA-5",
        rated_load_ton: 50.0,
        plate_s_mm: 40.0,
        side_plate_s1_mm: 10.0,
        pin_hole_dia_mm: 110.0,
        boss_od_d1_mm: 220.0,
        radius_r_mm: 125.0,
        length_l_mm: 255.0,
        mass_kg: 23.5,
    },
    ApLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "APB-6",
        rated_load_ton: 75.0,
        plate_s_mm: 36.0,
        side_plate_s1_mm: 10.0,
        pin_hole_dia_mm: 120.0,
        boss_od_d1_mm: 250.0,
        radius_r_mm: 150.0,
        length_l_mm: 260.0,
        mass_kg: 54.6,
    },
    ApLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "APB-7",
        rated_load_ton: 100.0,
        plate_s_mm: 40.0,
        side_plate_s1_mm: 12.0,
        pin_hole_dia_mm: 120.0,
        boss_od_d1_mm: 250.0,
        radius_r_mm: 150.0,
        length_l_mm: 260.0,
        mass_kg: 61.7,
    },
    ApLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "APB-8",
        rated_load_ton: 150.0,
        plate_s_mm: 60.0,
        side_plate_s1_mm: 20.0,
        pin_hole_dia_mm: 120.0,
        boss_od_d1_mm: 250.0,
        radius_r_mm: 150.0,
        length_l_mm: 260.0,
        mass_kg: 94.9,
    },
    ApLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "APB-9",
        rated_load_ton: 200.0,
        plate_s_mm: 100.0,
        side_plate_s1_mm: 20.0,
        pin_hole_dia_mm: 120.0,
        boss_od_d1_mm: 250.0,
        radius_r_mm: 150.0,
        length_l_mm: 260.0,
        mass_kg: 142.3,
    },
    ApLugDetailRecord {
        standard: "HG/T 21574-2018",
        code: "APB-10",
        rated_load_ton: 300.0,
        plate_s_mm: 120.0,
        side_plate_s1_mm: 20.0,
        pin_hole_dia_mm: 140.0,
        boss_od_d1_mm: 300.0,
        radius_r_mm: 200.0,
        length_l_mm: 270.0,
        mass_kg: 239.0,
    },
];

/// 按额定起重量（t）查询轴式吊耳（AX）细部几何（超 300 t 表上限返回 `None`）
#[must_use]
pub fn find_ax_lug_detail(rated_load_ton: f64) -> Option<&'static AxLugDetailRecord> {
    if !rated_load_ton.is_finite() || rated_load_ton <= 0.0 {
        return None;
    }
    AX_LUG_DETAIL_STANDARDS
        .iter()
        .find(|r| r.rated_load_ton + 1e-9 >= rated_load_ton)
}

/// 按额定起重量（t）查询顶部板式吊耳（TP）细部几何（超 15 t 表上限返回 `None`）
#[must_use]
pub fn find_tp_lug_detail(rated_load_ton: f64) -> Option<&'static PlateLugDetailRecord> {
    if !rated_load_ton.is_finite() || rated_load_ton <= 0.0 {
        return None;
    }
    TP_LUG_DETAIL_STANDARDS
        .iter()
        .find(|r| r.rated_load_ton + 1e-9 >= rated_load_ton)
}

/// 按额定起重量（t）查询卧式设备板式吊耳（HP）细部几何（超 15 t 表上限返回 `None`）
#[must_use]
pub fn find_hp_lug_detail(rated_load_ton: f64) -> Option<&'static PlateLugDetailRecord> {
    if !rated_load_ton.is_finite() || rated_load_ton <= 0.0 {
        return None;
    }
    HP_LUG_DETAIL_STANDARDS
        .iter()
        .find(|r| r.rated_load_ton + 1e-9 >= rated_load_ton)
}

/// 按额定起重量（t）查询尾部吊耳（AP）细部几何（超 300 t 表上限返回 `None`）
#[must_use]
pub fn find_ap_lug_detail(rated_load_ton: f64) -> Option<&'static ApLugDetailRecord> {
    if !rated_load_ton.is_finite() || rated_load_ton <= 0.0 {
        return None;
    }
    AP_LUG_DETAIL_STANDARDS
        .iter()
        .find(|r| r.rated_load_ton + 1e-9 >= rated_load_ton)
}
