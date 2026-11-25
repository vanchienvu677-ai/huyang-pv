//! HG/T 21639-2005《塔顶吊柱》表 3.0.2-1 ~ 表 3.0.2-4（基本参数及标准图号）
//!
//! 录入依据：官方出版扫描件 `HG-T 21639-2005.pdf`（中国计划出版社，2006-07-01 实施），原文第 4~7 页，
//! 逐格录入 80 行；与 VCAD `data/davit/davit1~4.dat` 及官方原文扫描件逐格交叉比对 880 格，0 处差异。
//! 核对表见 `docs/standards/标准录入核对_吊柱_刚性环支座.xlsx`。
//!
//! 符号（条文说明 3.0.2 / 图 3.0.1）：S 吊柱悬臂长度；L 吊柱总高；H 上下支座间的距离；
//! φ×δ 吊杆钢管外径×壁厚；R 吊杆轴线弯曲半径；e 吊柱中心线距塔体外壁的距离；
//! l 图 3.0.1 吊杆端部尺寸（条文说明未单独定义）；W 起吊质量（起重物与铅垂线夹角 α≤15°）。

use serde::{Deserialize, Serialize};

/// 本表录入是否已经对照官方原文签核（已依据 HG/T 21639-2005 原版扫描件逐格核对 0 差异）
pub const DAVIT_TRANSCRIPTION_REVIEWED: bool = true;

/// 执行标准
pub const DAVIT_STANDARD: &str = "HG/T 21639-2005";

/// 起重物与铅垂线最大夹角 α（°）：超过时起吊质量应减小（条文说明 3.0.2-1）
pub const DAVIT_MAX_SWING_ANGLE_DEG: f64 = 15.0;

/// 吊杆上手把焊接位置尺寸 h 推荐值（mm，第 5.0.1 条）
pub const DAVIT_HANDLE_HEIGHT_RECOMMENDED_MM: f64 = 1200.0;

/// 使用温度分类
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DavitService {
    /// 常温吊柱（使用温度大于 -20℃）
    Normal,
    /// 低温吊柱（使用温度小于或等于 -20℃）
    Low,
}

impl DavitService {
    /// 按使用温度（℃）判定类别
    #[must_use]
    pub fn from_service_temp_c(temp_c: f64) -> Self {
        if temp_c > -20.0 { Self::Normal } else { Self::Low }
    }

    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Normal => "常温（>-20℃）",
            Self::Low => "低温（≤-20℃）",
        }
    }
}

/// HG/T 21639-2005 塔顶吊柱规格记录（一行对应一个标准图号）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DavitRecord {
    /// 使用温度类别
    pub service: DavitService,
    /// 起吊质量 W（kg，500 或 1000）
    pub load_w_kg: u32,
    /// 表内序号
    pub seq: u32,
    /// 悬臂长度 S（mm）
    pub reach_s_mm: f64,
    /// 吊柱总高 L（mm）
    pub total_height_l_mm: f64,
    /// 上下支座间距离 H（mm）
    pub support_span_h_mm: f64,
    /// 吊杆钢管外径 φ（mm）
    pub pipe_od_mm: f64,
    /// 吊杆钢管壁厚 δ（mm）
    pub pipe_wall_mm: f64,
    /// 吊杆轴线弯曲半径 R（mm）
    pub bend_radius_r_mm: f64,
    /// 吊柱中心线距塔体外壁距离 e（mm）
    pub offset_e_mm: f64,
    /// 图 3.0.1 吊杆端部尺寸 l（mm）
    pub tip_l_mm: f64,
    /// 质量（kg）
    pub mass_kg: f64,
    /// 标准图号序号（HG/T 21639-N 的 N）
    pub drawing_no: u32,
}

impl DavitRecord {
    /// 标准图号，如 `HG/T 21639-7`
    #[must_use]
    pub fn drawing_code(&self) -> String {
        format!("HG/T 21639-{}", self.drawing_no)
    }

    /// 标记（第 5.0.3 条），如 `塔顶吊柱 W=500 S=1400 HG/T 21639-7`
    #[must_use]
    pub fn marking(&self) -> String {
        format!(
            "塔顶吊柱 W={} S={:.0} {}",
            self.load_w_kg,
            self.reach_s_mm,
            self.drawing_code()
        )
    }

    /// 所在原文表号
    #[must_use]
    pub const fn table_no(&self) -> &'static str {
        match (self.service, self.load_w_kg) {
            (DavitService::Normal, 500) => "表 3.0.2-1",
            (DavitService::Normal, _) => "表 3.0.2-2",
            (DavitService::Low, 500) => "表 3.0.2-3",
            (DavitService::Low, _) => "表 3.0.2-4",
        }
    }
}

#[allow(clippy::too_many_arguments)]
const fn dv(
    service: DavitService,
    load_w_kg: u32,
    seq: u32,
    reach_s_mm: f64,
    total_height_l_mm: f64,
    support_span_h_mm: f64,
    pipe_od_mm: f64,
    pipe_wall_mm: f64,
    bend_radius_r_mm: f64,
    offset_e_mm: f64,
    tip_l_mm: f64,
    mass_kg: f64,
    drawing_no: u32,
) -> DavitRecord {
    DavitRecord {
        service,
        load_w_kg,
        seq,
        reach_s_mm,
        total_height_l_mm,
        support_span_h_mm,
        pipe_od_mm,
        pipe_wall_mm,
        bend_radius_r_mm,
        offset_e_mm,
        tip_l_mm,
        mass_kg,
        drawing_no,
    }
}

/// HG/T 21639-2005 表 3.0.2-1 ~ 3.0.2-4 全部 80 个规格（标准图号 HG/T 21639-1 ~ -80）
pub const DAVIT_HG21639_2005: &[DavitRecord] = &[
    // 表 3.0.2-1  常温(>-20℃)  W=500kg（α≤15°）  原文第4页(PDF第10页)
    dv(DavitService::Normal, 500, 1, 800.0, 3150.0, 900.0, 168.0, 10.0, 740.0, 250.0, 110.0, 236.0, 1),
    dv(DavitService::Normal, 500, 2, 900.0, 3400.0, 1000.0, 168.0, 10.0, 740.0, 250.0, 110.0, 250.0, 2),
    dv(DavitService::Normal, 500, 3, 1000.0, 3400.0, 1000.0, 168.0, 10.0, 740.0, 250.0, 110.0, 254.0, 3),
    dv(DavitService::Normal, 500, 4, 1100.0, 3400.0, 1000.0, 168.0, 10.0, 740.0, 250.0, 110.0, 258.0, 4),
    dv(DavitService::Normal, 500, 5, 1200.0, 3400.0, 1000.0, 168.0, 10.0, 740.0, 250.0, 110.0, 261.0, 5),
    dv(DavitService::Normal, 500, 6, 1300.0, 3900.0, 1100.0, 168.0, 10.0, 740.0, 250.0, 110.0, 285.0, 6),
    dv(DavitService::Normal, 500, 7, 1400.0, 3900.0, 1100.0, 168.0, 10.0, 740.0, 250.0, 110.0, 289.0, 7),
    dv(DavitService::Normal, 500, 8, 1500.0, 3900.0, 1100.0, 168.0, 10.0, 740.0, 250.0, 110.0, 293.0, 8),
    dv(DavitService::Normal, 500, 9, 1600.0, 4250.0, 1250.0, 168.0, 10.0, 740.0, 250.0, 110.0, 310.0, 9),
    dv(DavitService::Normal, 500, 10, 1800.0, 4250.0, 1250.0, 168.0, 12.0, 740.0, 250.0, 110.0, 359.0, 10),
    dv(DavitService::Normal, 500, 11, 2000.0, 4250.0, 1250.0, 168.0, 12.0, 740.0, 250.0, 110.0, 368.0, 11),
    dv(DavitService::Normal, 500, 12, 2200.0, 4850.0, 1350.0, 219.0, 10.0, 935.0, 300.0, 120.0, 480.0, 12),
    dv(DavitService::Normal, 500, 13, 2400.0, 4850.0, 1350.0, 219.0, 10.0, 935.0, 300.0, 120.0, 491.0, 13),
    dv(DavitService::Normal, 500, 14, 2600.0, 4850.0, 1350.0, 219.0, 10.0, 935.0, 300.0, 120.0, 501.0, 14),
    dv(DavitService::Normal, 500, 15, 2800.0, 5450.0, 1450.0, 219.0, 10.0, 935.0, 300.0, 120.0, 544.0, 15),
    dv(DavitService::Normal, 500, 16, 3000.0, 5450.0, 1450.0, 219.0, 12.0, 935.0, 300.0, 120.0, 632.0, 16),
    dv(DavitService::Normal, 500, 17, 3200.0, 5450.0, 1450.0, 219.0, 12.0, 935.0, 300.0, 120.0, 644.0, 17),
    dv(DavitService::Normal, 500, 18, 3400.0, 6050.0, 1550.0, 219.0, 12.0, 935.0, 300.0, 120.0, 693.0, 18),
    dv(DavitService::Normal, 500, 19, 3600.0, 6050.0, 1550.0, 219.0, 12.0, 935.0, 300.0, 120.0, 705.0, 19),
    dv(DavitService::Normal, 500, 20, 3800.0, 6050.0, 1550.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 904.0, 20),
    dv(DavitService::Normal, 500, 21, 4000.0, 6550.0, 1700.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 958.0, 21),
    dv(DavitService::Normal, 500, 22, 4200.0, 6550.0, 1700.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 973.0, 22),
    dv(DavitService::Normal, 500, 23, 4400.0, 6550.0, 1700.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 989.0, 23),
    dv(DavitService::Normal, 500, 24, 4600.0, 7150.0, 1800.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 1050.0, 24),
    dv(DavitService::Normal, 500, 25, 4800.0, 7150.0, 1800.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 1066.0, 25),
    dv(DavitService::Normal, 500, 26, 5000.0, 7150.0, 1800.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 1087.0, 26),
    // 表 3.0.2-2  常温(>-20℃)  W=1000kg（α≤15°）  原文第4~5页(PDF第11页)
    dv(DavitService::Normal, 1000, 1, 1000.0, 3400.0, 1000.0, 219.0, 10.0, 935.0, 300.0, 120.0, 348.0, 27),
    dv(DavitService::Normal, 1000, 2, 1100.0, 3400.0, 1000.0, 219.0, 10.0, 935.0, 300.0, 120.0, 353.0, 28),
    dv(DavitService::Normal, 1000, 3, 1200.0, 3400.0, 1000.0, 219.0, 10.0, 935.0, 300.0, 120.0, 358.0, 29),
    dv(DavitService::Normal, 1000, 4, 1300.0, 3900.0, 1100.0, 219.0, 10.0, 935.0, 300.0, 120.0, 389.0, 30),
    dv(DavitService::Normal, 1000, 5, 1400.0, 3900.0, 1100.0, 219.0, 10.0, 935.0, 300.0, 120.0, 393.0, 31),
    dv(DavitService::Normal, 1000, 6, 1500.0, 3900.0, 1100.0, 219.0, 10.0, 935.0, 300.0, 120.0, 399.0, 32),
    dv(DavitService::Normal, 1000, 7, 1600.0, 4250.0, 1250.0, 219.0, 12.0, 935.0, 300.0, 120.0, 475.0, 33),
    dv(DavitService::Normal, 1000, 8, 1800.0, 4250.0, 1250.0, 219.0, 12.0, 935.0, 300.0, 120.0, 487.0, 34),
    dv(DavitService::Normal, 1000, 9, 2000.0, 4250.0, 1250.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 612.0, 35),
    dv(DavitService::Normal, 1000, 10, 2200.0, 4850.0, 1350.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 691.0, 36),
    dv(DavitService::Normal, 1000, 11, 2400.0, 4850.0, 1350.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 706.0, 37),
    dv(DavitService::Normal, 1000, 12, 2600.0, 4850.0, 1350.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 722.0, 38),
    dv(DavitService::Normal, 1000, 13, 2800.0, 5450.0, 1450.0, 273.0, 14.0, 1300.0, 350.0, 130.0, 877.0, 39),
    dv(DavitService::Normal, 1000, 14, 3000.0, 5450.0, 1450.0, 273.0, 14.0, 1300.0, 350.0, 130.0, 895.0, 40),
    // 表 3.0.2-3  低温(≤-20℃)  W=500kg（α≤15°）  原文第5~6页(PDF第11~12页)
    dv(DavitService::Low, 500, 1, 800.0, 3150.0, 900.0, 168.0, 10.0, 740.0, 250.0, 110.0, 236.0, 41),
    dv(DavitService::Low, 500, 2, 900.0, 3400.0, 1000.0, 168.0, 10.0, 740.0, 250.0, 110.0, 250.0, 42),
    dv(DavitService::Low, 500, 3, 1000.0, 3400.0, 1000.0, 168.0, 10.0, 740.0, 250.0, 110.0, 254.0, 43),
    dv(DavitService::Low, 500, 4, 1100.0, 3400.0, 1000.0, 168.0, 10.0, 740.0, 250.0, 110.0, 258.0, 44),
    dv(DavitService::Low, 500, 5, 1200.0, 3400.0, 1000.0, 168.0, 10.0, 740.0, 250.0, 110.0, 261.0, 45),
    dv(DavitService::Low, 500, 6, 1300.0, 3900.0, 1100.0, 168.0, 10.0, 740.0, 250.0, 110.0, 285.0, 46),
    dv(DavitService::Low, 500, 7, 1400.0, 3900.0, 1100.0, 168.0, 10.0, 740.0, 250.0, 110.0, 289.0, 47),
    dv(DavitService::Low, 500, 8, 1500.0, 3900.0, 1100.0, 168.0, 10.0, 740.0, 250.0, 110.0, 293.0, 48),
    dv(DavitService::Low, 500, 9, 1600.0, 4250.0, 1250.0, 168.0, 10.0, 740.0, 250.0, 110.0, 310.0, 49),
    dv(DavitService::Low, 500, 10, 1800.0, 4250.0, 1250.0, 168.0, 12.0, 740.0, 250.0, 110.0, 359.0, 50),
    dv(DavitService::Low, 500, 11, 2000.0, 4250.0, 1250.0, 168.0, 12.0, 740.0, 250.0, 110.0, 368.0, 51),
    dv(DavitService::Low, 500, 12, 2200.0, 4850.0, 1350.0, 219.0, 10.0, 935.0, 300.0, 120.0, 480.0, 52),
    dv(DavitService::Low, 500, 13, 2400.0, 4850.0, 1350.0, 219.0, 10.0, 935.0, 300.0, 120.0, 491.0, 53),
    dv(DavitService::Low, 500, 14, 2600.0, 4850.0, 1350.0, 219.0, 10.0, 935.0, 300.0, 120.0, 501.0, 54),
    dv(DavitService::Low, 500, 15, 2800.0, 5450.0, 1450.0, 219.0, 10.0, 935.0, 300.0, 120.0, 544.0, 55),
    dv(DavitService::Low, 500, 16, 3000.0, 5450.0, 1450.0, 219.0, 12.0, 935.0, 300.0, 120.0, 632.0, 56),
    dv(DavitService::Low, 500, 17, 3200.0, 5450.0, 1450.0, 219.0, 12.0, 935.0, 300.0, 120.0, 644.0, 57),
    dv(DavitService::Low, 500, 18, 3400.0, 6050.0, 1550.0, 219.0, 12.0, 935.0, 300.0, 120.0, 693.0, 58),
    dv(DavitService::Low, 500, 19, 3600.0, 6050.0, 1550.0, 219.0, 12.0, 935.0, 300.0, 120.0, 705.0, 59),
    dv(DavitService::Low, 500, 20, 3800.0, 6050.0, 1550.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 904.0, 60),
    dv(DavitService::Low, 500, 21, 4000.0, 6550.0, 1700.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 958.0, 61),
    dv(DavitService::Low, 500, 22, 4200.0, 6550.0, 1700.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 973.0, 62),
    dv(DavitService::Low, 500, 23, 4400.0, 6550.0, 1700.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 989.0, 63),
    dv(DavitService::Low, 500, 24, 4600.0, 7150.0, 1800.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 1050.0, 64),
    dv(DavitService::Low, 500, 25, 4800.0, 7150.0, 1800.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 1066.0, 65),
    dv(DavitService::Low, 500, 26, 5000.0, 7150.0, 1800.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 1087.0, 66),
    // 表 3.0.2-4  低温(≤-20℃)  W=1000kg（α≤15°）  原文第6~7页(PDF第12~13页)
    dv(DavitService::Low, 1000, 1, 1000.0, 3400.0, 1000.0, 219.0, 10.0, 935.0, 300.0, 120.0, 348.0, 67),
    dv(DavitService::Low, 1000, 2, 1100.0, 3400.0, 1000.0, 219.0, 10.0, 935.0, 300.0, 120.0, 353.0, 68),
    dv(DavitService::Low, 1000, 3, 1200.0, 3400.0, 1000.0, 219.0, 10.0, 935.0, 300.0, 120.0, 358.0, 69),
    dv(DavitService::Low, 1000, 4, 1300.0, 3900.0, 1100.0, 219.0, 10.0, 935.0, 300.0, 120.0, 389.0, 70),
    dv(DavitService::Low, 1000, 5, 1400.0, 3900.0, 1100.0, 219.0, 10.0, 935.0, 300.0, 120.0, 393.0, 71),
    dv(DavitService::Low, 1000, 6, 1500.0, 3900.0, 1100.0, 219.0, 10.0, 935.0, 300.0, 120.0, 399.0, 72),
    dv(DavitService::Low, 1000, 7, 1600.0, 4250.0, 1250.0, 219.0, 12.0, 935.0, 300.0, 120.0, 475.0, 73),
    dv(DavitService::Low, 1000, 8, 1800.0, 4250.0, 1250.0, 219.0, 12.0, 935.0, 300.0, 120.0, 487.0, 74),
    dv(DavitService::Low, 1000, 9, 2000.0, 4250.0, 1250.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 612.0, 75),
    dv(DavitService::Low, 1000, 10, 2200.0, 4850.0, 1350.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 691.0, 76),
    dv(DavitService::Low, 1000, 11, 2400.0, 4850.0, 1350.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 706.0, 77),
    dv(DavitService::Low, 1000, 12, 2600.0, 4850.0, 1350.0, 273.0, 12.0, 1300.0, 350.0, 130.0, 722.0, 78),
    dv(DavitService::Low, 1000, 13, 2800.0, 5450.0, 1450.0, 273.0, 14.0, 1300.0, 350.0, 130.0, 877.0, 79),
    dv(DavitService::Low, 1000, 14, 3000.0, 5450.0, 1450.0, 273.0, 14.0, 1300.0, 350.0, 130.0, 895.0, 80),
];

/// 按使用温度类别、所需起吊质量（kg）与所需悬臂长度（mm）选取标准吊柱。
///
/// 起吊质量按 500 / 1000 kg 两级向上取档（大于 1000 kg 无标准规格，返回 `None`）；
/// 在该档内取悬臂长度 S 不小于所需值的最小规格（超出最大 S 返回 `None`，不外推）。
#[must_use]
pub fn find_davit(
    service: DavitService,
    required_load_kg: f64,
    required_reach_mm: f64,
) -> Option<&'static DavitRecord> {
    if !required_load_kg.is_finite()
        || required_load_kg <= 0.0
        || !required_reach_mm.is_finite()
        || required_reach_mm <= 0.0
    {
        return None;
    }
    let class_kg = if required_load_kg <= 500.0 {
        500
    } else if required_load_kg <= 1000.0 {
        1000
    } else {
        return None;
    };
    DAVIT_HG21639_2005
        .iter()
        .filter(|r| r.service == service && r.load_w_kg == class_kg)
        .filter(|r| r.reach_s_mm + 1e-9 >= required_reach_mm)
        .min_by(|a, b| a.reach_s_mm.total_cmp(&b.reach_s_mm))
}

/// 第 5.0.2 条：尺寸 l1 应大于 3S1 且不小于 50 mm（S1 为塔器壁或直立设备的壳体厚度），返回下限值
#[must_use]
pub fn davit_l1_lower_bound_mm(shell_thickness_mm: f64) -> f64 {
    (3.0 * shell_thickness_mm.max(0.0)).max(50.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_has_80_rows_with_contiguous_drawing_numbers() {
        assert_eq!(DAVIT_HG21639_2005.len(), 80);
        for (i, r) in DAVIT_HG21639_2005.iter().enumerate() {
            assert_eq!(r.drawing_no as usize, i + 1, "图号须为 1~80 连续");
        }
    }

    /// 第 5.0.3 条标记示例：常温 W=500 S=1400 → HG/T 21639-7；低温同规格 → HG/T 21639-47
    #[test]
    fn marking_examples_match_clause_5_0_3() -> Result<(), &'static str> {
        let normal = find_davit(DavitService::Normal, 500.0, 1400.0).ok_or("normal")?;
        assert_eq!(normal.marking(), "塔顶吊柱 W=500 S=1400 HG/T 21639-7");
        let low = find_davit(DavitService::Low, 500.0, 1400.0).ok_or("low")?;
        assert_eq!(low.marking(), "塔顶吊柱 W=500 S=1400 HG/T 21639-47");
        Ok(())
    }

    #[test]
    fn lookup_rounds_load_and_reach_up_and_refuses_extrapolation() -> Result<(), &'static str> {
        let r = find_davit(DavitService::Normal, 600.0, 1250.0).ok_or("1000kg")?;
        assert_eq!((r.load_w_kg, r.reach_s_mm, r.drawing_no), (1000, 1300.0, 30));
        assert!(find_davit(DavitService::Normal, 1200.0, 1000.0).is_none(), ">1000kg 无标准规格");
        assert!(find_davit(DavitService::Normal, 1000.0, 3200.0).is_none(), "W=1000 最大 S=3000");
        assert_eq!(DavitService::from_service_temp_c(-20.0), DavitService::Low);
        assert_eq!(DavitService::from_service_temp_c(-19.0), DavitService::Normal);
        Ok(())
    }

    /// 低温表与常温表同档逐行尺寸相同（原文如此），仅标准图号不同
    #[test]
    fn low_temp_tables_mirror_normal_tables_dimensionally() {
        for w in [500, 1000] {
            let n: Vec<_> = DAVIT_HG21639_2005.iter().filter(|r| r.service == DavitService::Normal && r.load_w_kg == w).collect();
            let l: Vec<_> = DAVIT_HG21639_2005.iter().filter(|r| r.service == DavitService::Low && r.load_w_kg == w).collect();
            assert_eq!(n.len(), l.len());
            for (a, b) in n.iter().zip(l.iter()) {
                assert_eq!((a.reach_s_mm, a.total_height_l_mm, a.mass_kg), (b.reach_s_mm, b.total_height_l_mm, b.mass_kg));
            }
        }
    }

    #[test]
    fn l1_lower_bound_follows_clause_5_0_2() {
        assert_eq!(davit_l1_lower_bound_mm(10.0), 50.0);
        assert_eq!(davit_l1_lower_bound_mm(20.0), 60.0);
    }
}
