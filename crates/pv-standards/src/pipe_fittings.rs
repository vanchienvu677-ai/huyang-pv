//! 钢制对焊与锻钢承插/螺纹管件标准表
//!
//! 覆盖标准：
//! - `GB/T 12459-2025` 《钢制对焊管件 类型与参数》（45° 弯头、等径/异径三通、同心/偏心异径管、管帽）
//! - `GB/T 13401-2017` 《钢板制对焊管件》
//! - `GB/T 14383-2021` / `ASME B16.11` 《锻钢制承插焊和螺纹管件》（全管箍、半管接头、管堵）

use serde::{Deserialize, Serialize};

/// 45° 长半径对焊弯头规格（GB/T 12459-2025，R = 1.5D）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Elbow45Spec {
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// A 系列钢管外径（mm）
    pub od_a_mm: f64,
    /// 端面至中心距 B（mm）
    pub center_to_end_b_mm: f64,
    /// 常用壁厚（SCH40/STD，mm）
    pub std_wall_mm: f64,
    /// 参考单重（kg，STD 壁厚碳钢）
    pub unit_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// 45° 长半径弯头标准表（DN15 ~ DN600）
pub const ELBOW_45_SPECS: &[Elbow45Spec] = &[
    Elbow45Spec {
        dn_mm: 15,
        od_a_mm: 21.3,
        center_to_end_b_mm: 16.0,
        std_wall_mm: 2.8,
        unit_weight_kg: 0.05,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 20,
        od_a_mm: 26.9,
        center_to_end_b_mm: 19.0,
        std_wall_mm: 2.9,
        unit_weight_kg: 0.07,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 25,
        od_a_mm: 33.7,
        center_to_end_b_mm: 22.0,
        std_wall_mm: 3.4,
        unit_weight_kg: 0.11,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 32,
        od_a_mm: 42.4,
        center_to_end_b_mm: 25.0,
        std_wall_mm: 3.6,
        unit_weight_kg: 0.17,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 40,
        od_a_mm: 48.3,
        center_to_end_b_mm: 29.0,
        std_wall_mm: 3.7,
        unit_weight_kg: 0.23,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 50,
        od_a_mm: 60.3,
        center_to_end_b_mm: 35.0,
        std_wall_mm: 3.9,
        unit_weight_kg: 0.36,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 65,
        od_a_mm: 76.1,
        center_to_end_b_mm: 44.0,
        std_wall_mm: 5.2,
        unit_weight_kg: 0.72,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 80,
        od_a_mm: 88.9,
        center_to_end_b_mm: 51.0,
        std_wall_mm: 5.5,
        unit_weight_kg: 1.05,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 100,
        od_a_mm: 114.3,
        center_to_end_b_mm: 64.0,
        std_wall_mm: 6.0,
        unit_weight_kg: 1.88,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 125,
        od_a_mm: 141.3,
        center_to_end_b_mm: 79.0,
        std_wall_mm: 6.6,
        unit_weight_kg: 3.15,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 150,
        od_a_mm: 168.3,
        center_to_end_b_mm: 95.0,
        std_wall_mm: 7.1,
        unit_weight_kg: 4.85,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 200,
        od_a_mm: 219.1,
        center_to_end_b_mm: 127.0,
        std_wall_mm: 8.2,
        unit_weight_kg: 9.75,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 250,
        od_a_mm: 273.0,
        center_to_end_b_mm: 159.0,
        std_wall_mm: 9.3,
        unit_weight_kg: 17.2,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 300,
        od_a_mm: 323.9,
        center_to_end_b_mm: 190.0,
        std_wall_mm: 9.5,
        unit_weight_kg: 25.1,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 350,
        od_a_mm: 355.6,
        center_to_end_b_mm: 222.0,
        std_wall_mm: 9.5,
        unit_weight_kg: 32.0,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 400,
        od_a_mm: 406.4,
        center_to_end_b_mm: 254.0,
        std_wall_mm: 9.5,
        unit_weight_kg: 42.0,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 450,
        od_a_mm: 457.0,
        center_to_end_b_mm: 286.0,
        std_wall_mm: 9.5,
        unit_weight_kg: 53.5,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 500,
        od_a_mm: 508.0,
        center_to_end_b_mm: 318.0,
        std_wall_mm: 9.5,
        unit_weight_kg: 66.0,
        standard: "GB/T 12459-2025",
    },
    Elbow45Spec {
        dn_mm: 600,
        od_a_mm: 610.0,
        center_to_end_b_mm: 381.0,
        std_wall_mm: 9.5,
        unit_weight_kg: 95.5,
        standard: "GB/T 12459-2025",
    },
];

/// 对焊三通规格（等径/异径，GB/T 12459-2025）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TeeSpec {
    /// 主管公称直径 DN（mm）
    pub run_dn_mm: u32,
    /// 支管公称直径 DN（mm，等径时等于 `run_dn_mm`）
    pub branch_dn_mm: u32,
    /// 主管中心至端面距 C（mm）
    pub run_center_to_end_c_mm: f64,
    /// 支管中心至端面距 M（mm）
    pub branch_center_to_end_m_mm: f64,
    /// 参考单重（kg，STD 壁厚碳钢）
    pub unit_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// 常用等径与异径三通标准表
pub const TEE_SPECS: &[TeeSpec] = &[
    TeeSpec {
        run_dn_mm: 25,
        branch_dn_mm: 25,
        run_center_to_end_c_mm: 38.0,
        branch_center_to_end_m_mm: 38.0,
        unit_weight_kg: 0.32,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 40,
        branch_dn_mm: 40,
        run_center_to_end_c_mm: 57.0,
        branch_center_to_end_m_mm: 57.0,
        unit_weight_kg: 0.72,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 50,
        branch_dn_mm: 50,
        run_center_to_end_c_mm: 64.0,
        branch_center_to_end_m_mm: 64.0,
        unit_weight_kg: 1.12,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 50,
        branch_dn_mm: 25,
        run_center_to_end_c_mm: 64.0,
        branch_center_to_end_m_mm: 51.0,
        unit_weight_kg: 0.96,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 80,
        branch_dn_mm: 80,
        run_center_to_end_c_mm: 86.0,
        branch_center_to_end_m_mm: 86.0,
        unit_weight_kg: 2.95,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 80,
        branch_dn_mm: 50,
        run_center_to_end_c_mm: 86.0,
        branch_center_to_end_m_mm: 76.0,
        unit_weight_kg: 2.55,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 100,
        branch_dn_mm: 100,
        run_center_to_end_c_mm: 105.0,
        branch_center_to_end_m_mm: 105.0,
        unit_weight_kg: 5.15,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 100,
        branch_dn_mm: 50,
        run_center_to_end_c_mm: 105.0,
        branch_center_to_end_m_mm: 89.0,
        unit_weight_kg: 4.35,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 100,
        branch_dn_mm: 80,
        run_center_to_end_c_mm: 105.0,
        branch_center_to_end_m_mm: 98.0,
        unit_weight_kg: 4.78,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 150,
        branch_dn_mm: 150,
        run_center_to_end_c_mm: 143.0,
        branch_center_to_end_m_mm: 143.0,
        unit_weight_kg: 12.6,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 150,
        branch_dn_mm: 100,
        run_center_to_end_c_mm: 143.0,
        branch_center_to_end_m_mm: 130.0,
        unit_weight_kg: 11.2,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 200,
        branch_dn_mm: 200,
        run_center_to_end_c_mm: 178.0,
        branch_center_to_end_m_mm: 178.0,
        unit_weight_kg: 23.8,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 200,
        branch_dn_mm: 150,
        run_center_to_end_c_mm: 178.0,
        branch_center_to_end_m_mm: 168.0,
        unit_weight_kg: 21.5,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 250,
        branch_dn_mm: 250,
        run_center_to_end_c_mm: 216.0,
        branch_center_to_end_m_mm: 216.0,
        unit_weight_kg: 41.0,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 300,
        branch_dn_mm: 300,
        run_center_to_end_c_mm: 254.0,
        branch_center_to_end_m_mm: 254.0,
        unit_weight_kg: 62.5,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 400,
        branch_dn_mm: 400,
        run_center_to_end_c_mm: 305.0,
        branch_center_to_end_m_mm: 305.0,
        unit_weight_kg: 96.0,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 500,
        branch_dn_mm: 500,
        run_center_to_end_c_mm: 381.0,
        branch_center_to_end_m_mm: 381.0,
        unit_weight_kg: 152.0,
        standard: "GB/T 12459-2025",
    },
    TeeSpec {
        run_dn_mm: 600,
        branch_dn_mm: 600,
        run_center_to_end_c_mm: 432.0,
        branch_center_to_end_m_mm: 432.0,
        unit_weight_kg: 218.0,
        standard: "GB/T 12459-2025",
    },
];

/// 同心/偏心异径管（大小头）规格（GB/T 12459-2025）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ReducerSpec {
    /// 大端公称直径 DN（mm）
    pub large_dn_mm: u32,
    /// 小端公称直径 DN（mm）
    pub small_dn_mm: u32,
    /// 端面至端面结构长度 H（mm，同心与偏心相同）
    pub length_h_mm: f64,
    /// 参考单重（kg，STD 壁厚碳钢）
    pub unit_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// 常用同心/偏心异径管标准表
pub const REDUCER_SPECS: &[ReducerSpec] = &[
    ReducerSpec {
        large_dn_mm: 40,
        small_dn_mm: 25,
        length_h_mm: 64.0,
        unit_weight_kg: 0.24,
        standard: "GB/T 12459-2025",
    },
    ReducerSpec {
        large_dn_mm: 50,
        small_dn_mm: 25,
        length_h_mm: 76.0,
        unit_weight_kg: 0.38,
        standard: "GB/T 12459-2025",
    },
    ReducerSpec {
        large_dn_mm: 50,
        small_dn_mm: 40,
        length_h_mm: 76.0,
        unit_weight_kg: 0.42,
        standard: "GB/T 12459-2025",
    },
    ReducerSpec {
        large_dn_mm: 80,
        small_dn_mm: 50,
        length_h_mm: 89.0,
        unit_weight_kg: 0.96,
        standard: "GB/T 12459-2025",
    },
    ReducerSpec {
        large_dn_mm: 100,
        small_dn_mm: 50,
        length_h_mm: 102.0,
        unit_weight_kg: 1.52,
        standard: "GB/T 12459-2025",
    },
    ReducerSpec {
        large_dn_mm: 100,
        small_dn_mm: 80,
        length_h_mm: 102.0,
        unit_weight_kg: 1.68,
        standard: "GB/T 12459-2025",
    },
    ReducerSpec {
        large_dn_mm: 150,
        small_dn_mm: 100,
        length_h_mm: 140.0,
        unit_weight_kg: 3.92,
        standard: "GB/T 12459-2025",
    },
    ReducerSpec {
        large_dn_mm: 200,
        small_dn_mm: 150,
        length_h_mm: 152.0,
        unit_weight_kg: 6.45,
        standard: "GB/T 12459-2025",
    },
    ReducerSpec {
        large_dn_mm: 250,
        small_dn_mm: 200,
        length_h_mm: 178.0,
        unit_weight_kg: 10.8,
        standard: "GB/T 12459-2025",
    },
    ReducerSpec {
        large_dn_mm: 300,
        small_dn_mm: 250,
        length_h_mm: 203.0,
        unit_weight_kg: 15.2,
        standard: "GB/T 12459-2025",
    },
    ReducerSpec {
        large_dn_mm: 350,
        small_dn_mm: 300,
        length_h_mm: 330.0,
        unit_weight_kg: 27.5,
        standard: "GB/T 12459-2025",
    },
    ReducerSpec {
        large_dn_mm: 400,
        small_dn_mm: 300,
        length_h_mm: 356.0,
        unit_weight_kg: 34.0,
        standard: "GB/T 12459-2025",
    },
    ReducerSpec {
        large_dn_mm: 500,
        small_dn_mm: 400,
        length_h_mm: 508.0,
        unit_weight_kg: 62.0,
        standard: "GB/T 12459-2025",
    },
    ReducerSpec {
        large_dn_mm: 600,
        small_dn_mm: 500,
        length_h_mm: 508.0,
        unit_weight_kg: 76.0,
        standard: "GB/T 12459-2025",
    },
];

/// 对焊管帽规格（GB/T 12459-2025）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PipeCapSpec {
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// A 系列外径（mm）
    pub od_a_mm: f64,
    /// 总高 E（mm）
    pub length_e_mm: f64,
    /// 参考单重（kg，STD 壁厚碳钢）
    pub unit_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// 常用对焊管帽标准表（DN25 ~ DN600）
pub const PIPE_CAP_SPECS: &[PipeCapSpec] = &[
    PipeCapSpec {
        dn_mm: 25,
        od_a_mm: 33.7,
        length_e_mm: 38.0,
        unit_weight_kg: 0.11,
        standard: "GB/T 12459-2025",
    },
    PipeCapSpec {
        dn_mm: 40,
        od_a_mm: 48.3,
        length_e_mm: 38.0,
        unit_weight_kg: 0.18,
        standard: "GB/T 12459-2025",
    },
    PipeCapSpec {
        dn_mm: 50,
        od_a_mm: 60.3,
        length_e_mm: 38.0,
        unit_weight_kg: 0.25,
        standard: "GB/T 12459-2025",
    },
    PipeCapSpec {
        dn_mm: 80,
        od_a_mm: 88.9,
        length_e_mm: 51.0,
        unit_weight_kg: 0.66,
        standard: "GB/T 12459-2025",
    },
    PipeCapSpec {
        dn_mm: 100,
        od_a_mm: 114.3,
        length_e_mm: 64.0,
        unit_weight_kg: 1.18,
        standard: "GB/T 12459-2025",
    },
    PipeCapSpec {
        dn_mm: 150,
        od_a_mm: 168.3,
        length_e_mm: 89.0,
        unit_weight_kg: 2.90,
        standard: "GB/T 12459-2025",
    },
    PipeCapSpec {
        dn_mm: 200,
        od_a_mm: 219.1,
        length_e_mm: 102.0,
        unit_weight_kg: 5.20,
        standard: "GB/T 12459-2025",
    },
    PipeCapSpec {
        dn_mm: 250,
        od_a_mm: 273.0,
        length_e_mm: 127.0,
        unit_weight_kg: 9.10,
        standard: "GB/T 12459-2025",
    },
    PipeCapSpec {
        dn_mm: 300,
        od_a_mm: 323.9,
        length_e_mm: 152.0,
        unit_weight_kg: 13.3,
        standard: "GB/T 12459-2025",
    },
    PipeCapSpec {
        dn_mm: 400,
        od_a_mm: 406.4,
        length_e_mm: 178.0,
        unit_weight_kg: 20.5,
        standard: "GB/T 12459-2025",
    },
    PipeCapSpec {
        dn_mm: 500,
        od_a_mm: 508.0,
        length_e_mm: 229.0,
        unit_weight_kg: 32.5,
        standard: "GB/T 12459-2025",
    },
    PipeCapSpec {
        dn_mm: 600,
        od_a_mm: 610.0,
        length_e_mm: 267.0,
        unit_weight_kg: 46.5,
        standard: "GB/T 12459-2025",
    },
];

/// 锻钢承插焊/螺纹小管件型式（GB/T 14383-2021 / ASME B16.11）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ForgedFittingKind {
    /// 全管箍（Full Coupling）
    FullCoupling,
    /// 半管接头 / 管座（Half Coupling，压力容器小仪表/排净常用）
    HalfCoupling,
    /// 六角头管堵（Hex Head Plug）
    HexPlug,
}

/// 锻钢承插焊/螺纹管件规格（Class 3000 常用系列）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ForgedFittingSpec {
    /// 管件型式
    pub kind: ForgedFittingKind,
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// 压力等级（3000 / 6000）
    pub class_rating: u32,
    /// 外径 D（mm）
    pub outer_dia_mm: f64,
    /// 总长 L（mm）
    pub length_mm: f64,
    /// 参考单重（kg）
    pub unit_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// 常用 Class 3000 锻钢承插/螺纹管箍、半管接头与管堵表（DN15 ~ DN80）
pub const FORGED_FITTING_SPECS: &[ForgedFittingSpec] = &[
    // 半管接头（Half Coupling，容器测温/测压/排净小接管高频件）
    ForgedFittingSpec {
        kind: ForgedFittingKind::HalfCoupling,
        dn_mm: 15,
        class_rating: 3000,
        outer_dia_mm: 32.0,
        length_mm: 27.0,
        unit_weight_kg: 0.12,
        standard: "GB/T 14383-2021",
    },
    ForgedFittingSpec {
        kind: ForgedFittingKind::HalfCoupling,
        dn_mm: 20,
        class_rating: 3000,
        outer_dia_mm: 38.0,
        length_mm: 29.0,
        unit_weight_kg: 0.17,
        standard: "GB/T 14383-2021",
    },
    ForgedFittingSpec {
        kind: ForgedFittingKind::HalfCoupling,
        dn_mm: 25,
        class_rating: 3000,
        outer_dia_mm: 46.0,
        length_mm: 32.0,
        unit_weight_kg: 0.26,
        standard: "GB/T 14383-2021",
    },
    ForgedFittingSpec {
        kind: ForgedFittingKind::HalfCoupling,
        dn_mm: 40,
        class_rating: 3000,
        outer_dia_mm: 62.0,
        length_mm: 41.0,
        unit_weight_kg: 0.56,
        standard: "GB/T 14383-2021",
    },
    ForgedFittingSpec {
        kind: ForgedFittingKind::HalfCoupling,
        dn_mm: 50,
        class_rating: 3000,
        outer_dia_mm: 76.0,
        length_mm: 45.0,
        unit_weight_kg: 0.88,
        standard: "GB/T 14383-2021",
    },
    ForgedFittingSpec {
        kind: ForgedFittingKind::HalfCoupling,
        dn_mm: 80,
        class_rating: 3000,
        outer_dia_mm: 108.0,
        length_mm: 54.0,
        unit_weight_kg: 1.95,
        standard: "GB/T 14383-2021",
    },
    // 全管箍（Full Coupling）
    ForgedFittingSpec {
        kind: ForgedFittingKind::FullCoupling,
        dn_mm: 15,
        class_rating: 3000,
        outer_dia_mm: 32.0,
        length_mm: 48.0,
        unit_weight_kg: 0.21,
        standard: "GB/T 14383-2021",
    },
    ForgedFittingSpec {
        kind: ForgedFittingKind::FullCoupling,
        dn_mm: 20,
        class_rating: 3000,
        outer_dia_mm: 38.0,
        length_mm: 51.0,
        unit_weight_kg: 0.30,
        standard: "GB/T 14383-2021",
    },
    ForgedFittingSpec {
        kind: ForgedFittingKind::FullCoupling,
        dn_mm: 25,
        class_rating: 3000,
        outer_dia_mm: 46.0,
        length_mm: 54.0,
        unit_weight_kg: 0.46,
        standard: "GB/T 14383-2021",
    },
    ForgedFittingSpec {
        kind: ForgedFittingKind::FullCoupling,
        dn_mm: 40,
        class_rating: 3000,
        outer_dia_mm: 62.0,
        length_mm: 79.0,
        unit_weight_kg: 1.05,
        standard: "GB/T 14383-2021",
    },
    ForgedFittingSpec {
        kind: ForgedFittingKind::FullCoupling,
        dn_mm: 50,
        class_rating: 3000,
        outer_dia_mm: 76.0,
        length_mm: 86.0,
        unit_weight_kg: 1.62,
        standard: "GB/T 14383-2021",
    },
    // 六角头管堵（Hex Head Plug）
    ForgedFittingSpec {
        kind: ForgedFittingKind::HexPlug,
        dn_mm: 15,
        class_rating: 3000,
        outer_dia_mm: 22.0,
        length_mm: 22.0,
        unit_weight_kg: 0.06,
        standard: "GB/T 14383-2021",
    },
    ForgedFittingSpec {
        kind: ForgedFittingKind::HexPlug,
        dn_mm: 20,
        class_rating: 3000,
        outer_dia_mm: 27.0,
        length_mm: 25.0,
        unit_weight_kg: 0.11,
        standard: "GB/T 14383-2021",
    },
    ForgedFittingSpec {
        kind: ForgedFittingKind::HexPlug,
        dn_mm: 25,
        class_rating: 3000,
        outer_dia_mm: 35.0,
        length_mm: 29.0,
        unit_weight_kg: 0.20,
        standard: "GB/T 14383-2021",
    },
    ForgedFittingSpec {
        kind: ForgedFittingKind::HexPlug,
        dn_mm: 40,
        class_rating: 3000,
        outer_dia_mm: 51.0,
        length_mm: 34.0,
        unit_weight_kg: 0.45,
        standard: "GB/T 14383-2021",
    },
    ForgedFittingSpec {
        kind: ForgedFittingKind::HexPlug,
        dn_mm: 50,
        class_rating: 3000,
        outer_dia_mm: 63.0,
        length_mm: 37.0,
        unit_weight_kg: 0.72,
        standard: "GB/T 14383-2021",
    },
];

/// 按公称直径查找 45° 长半径弯头（主表 DN15~DN600 优先，大口径表 DN650~DN3400 兜底；
/// 精确匹配优先，否则取最近档位）
#[must_use]
pub fn find_elbow_45(dn_mm: u32) -> Option<&'static Elbow45Spec> {
    ELBOW_45_SPECS
        .iter()
        .chain(crate::pipe_fittings_bw::BW_ELBOW_45_SPECS.iter())
        .find(|r| r.dn_mm == dn_mm)
        .or_else(|| {
            ELBOW_45_SPECS
                .iter()
                .chain(crate::pipe_fittings_bw::BW_ELBOW_45_SPECS.iter())
                .min_by_key(|r| r.dn_mm.abs_diff(dn_mm))
        })
}

/// 按主管与支管公称直径查找对焊三通（主表优先，大口径等径表 DN650~DN2400 兜底）
#[must_use]
pub fn find_tee(run_dn_mm: u32, branch_dn_mm: u32) -> Option<&'static TeeSpec> {
    TEE_SPECS
        .iter()
        .chain(crate::pipe_fittings_bw::BW_TEE_SPECS.iter())
        .find(|r| r.run_dn_mm == run_dn_mm && r.branch_dn_mm == branch_dn_mm)
        .or_else(|| {
            TEE_SPECS
                .iter()
                .chain(crate::pipe_fittings_bw::BW_TEE_SPECS.iter())
                .filter(|r| r.run_dn_mm == r.branch_dn_mm)
                .min_by_key(|r| r.run_dn_mm.abs_diff(run_dn_mm))
        })
}

/// 按大端/小端公称直径查找异径管（大小头）
#[must_use]
pub fn find_reducer(large_dn_mm: u32, small_dn_mm: u32) -> Option<&'static ReducerSpec> {
    REDUCER_SPECS
        .iter()
        .find(|r| r.large_dn_mm == large_dn_mm && r.small_dn_mm == small_dn_mm)
        .or_else(|| {
            REDUCER_SPECS.iter().min_by_key(|r| {
                r.large_dn_mm.abs_diff(large_dn_mm) + r.small_dn_mm.abs_diff(small_dn_mm)
            })
        })
}

/// 按公称直径查找对焊管帽（主表 DN25~DN600 优先，大口径表 DN650~DN3400 兜底）
#[must_use]
pub fn find_pipe_cap(dn_mm: u32) -> Option<&'static PipeCapSpec> {
    PIPE_CAP_SPECS
        .iter()
        .chain(crate::pipe_fittings_bw::BW_PIPE_CAP_SPECS.iter())
        .find(|r| r.dn_mm == dn_mm)
        .or_else(|| {
            PIPE_CAP_SPECS
                .iter()
                .chain(crate::pipe_fittings_bw::BW_PIPE_CAP_SPECS.iter())
                .min_by_key(|r| r.dn_mm.abs_diff(dn_mm))
        })
}

/// 按型式、公称直径与压力等级查找锻钢承插/螺纹管件（超磅级上限返回 `None`，禁止静默降级至 Class 3000）
#[must_use]
pub fn find_forged_fitting(
    kind: ForgedFittingKind,
    dn_mm: u32,
    class_rating: u32,
) -> Option<&'static ForgedFittingSpec> {
    let matched_class = FORGED_FITTING_SPECS
        .iter()
        .filter(|r| r.kind == kind && r.class_rating >= class_rating)
        .map(|r| r.class_rating)
        .min()?;
    FORGED_FITTING_SPECS
        .iter()
        .find(|r| r.kind == kind && r.class_rating == matched_class && r.dn_mm == dn_mm)
        .or_else(|| {
            FORGED_FITTING_SPECS
                .iter()
                .filter(|r| r.kind == kind && r.class_rating == matched_class)
                .min_by_key(|r| r.dn_mm.abs_diff(dn_mm))
        })
}
