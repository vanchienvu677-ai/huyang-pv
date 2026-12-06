//! GB/T 16749-2018 附录 A（资料性），表 A.1、A.2。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BellowsForm {
    Zx,
    Zd,
    Hz,
    /// 表 A.2 注 3 允许两种结构共用该行。
    ZdOrHz,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ExpansionJointStandardRecord {
    pub standard: &'static str,
    pub table: &'static str,
    pub printed_page: u16,
    pub pdf_page: u16,
    pub form: BellowsForm,
    pub dn_mm: u32,
    /// DN ≥ 450 时用 DN + 2nt，需输入层数和名义厚度。
    pub root_od_mm: Option<f64>,
    pub wave_height_mm: f64,
    pub arc_radius_mm: f64,
    /// 表 A.2 按 0.25 sqrt(D_b * t_p) 计算。
    pub straight_end_mm: Option<f64>,
    pub max_plies: u32,
}

const fn row(
    form: BellowsForm,
    printed_page: u16,
    dn_mm: u32,
    wave_height_mm: f64,
    arc_radius_mm: f64,
    straight_end_mm: Option<f64>,
) -> ExpansionJointStandardRecord {
    let zx = matches!(form, Zx);
    ExpansionJointStandardRecord {
        standard: "GB/T 16749-2018",
        table: if zx { "A.1" } else { "A.2" },
        printed_page,
        pdf_page: printed_page + 4,
        form,
        dn_mm,
        root_od_mm: match dn_mm {
            150 => Some(159.0),
            200 => Some(219.0),
            250 => Some(273.0),
            300 => Some(325.0),
            350 => Some(377.0),
            400 => Some(426.0),
            _ => None,
        },
        wave_height_mm,
        arc_radius_mm,
        straight_end_mm,
        max_plies: if zx { 5 } else { 1 },
    }
}

use BellowsForm::{Hz, Zd, ZdOrHz, Zx};

pub const EXPANSION_JOINT_STANDARDS: &[ExpansionJointStandardRecord] = &[
    row(Zx, 48, 150, 25.0, 5.5, Some(20.0)),
    row(Zx, 48, 200, 40.0, 9.5, Some(20.0)),
    row(Zx, 48, 250, 40.0, 9.5, Some(25.0)),
    row(Zx, 48, 300, 40.0, 9.5, Some(25.0)),
    row(Zx, 48, 350, 50.0, 11.5, Some(25.0)),
    row(Zx, 48, 400, 50.0, 11.5, Some(30.0)),
    row(Zx, 48, 450, 50.0, 11.5, Some(30.0)),
    row(Zx, 48, 500, 50.0, 11.5, Some(30.0)),
    row(Zx, 48, 550, 50.0, 11.5, Some(30.0)),
    row(Zx, 48, 600, 60.0, 14.25, Some(30.0)),
    row(Zx, 48, 650, 60.0, 14.25, Some(30.0)),
    row(Zx, 48, 700, 60.0, 14.25, Some(30.0)),
    row(Zx, 48, 750, 60.0, 14.25, Some(30.0)),
    row(Zx, 48, 800, 60.0, 14.25, Some(30.0)),
    row(Zx, 48, 900, 60.0, 14.25, Some(30.0)),
    row(Zx, 48, 1000, 60.0, 14.25, Some(30.0)),
    row(Zx, 48, 1100, 60.0, 14.25, Some(30.0)),
    row(Zx, 48, 1200, 60.0, 14.25, Some(30.0)),
    row(Zx, 48, 1300, 60.0, 14.25, Some(30.0)),
    row(Zx, 48, 1400, 60.0, 14.25, Some(30.0)),
    row(Zx, 48, 1500, 60.0, 14.25, Some(30.0)),
    row(Zx, 48, 1600, 60.0, 14.25, Some(30.0)),
    row(Zx, 48, 1700, 80.0, 17.5, Some(40.0)),
    row(Zx, 48, 1800, 80.0, 17.5, Some(40.0)),
    row(Zx, 48, 1900, 80.0, 17.5, Some(40.0)),
    row(Zx, 48, 2000, 80.0, 17.5, Some(40.0)),
    row(Zx, 48, 2100, 80.0, 17.75, Some(40.0)),
    row(Zx, 48, 2200, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 2300, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 2400, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 2500, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 2600, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 2700, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 2800, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 2900, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 3000, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 3100, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 3200, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 3300, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 3400, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 3500, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 3600, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 3700, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 3800, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 3900, 80.0, 17.75, Some(40.0)),
    row(Zx, 49, 4000, 90.0, 18.0, Some(50.0)),
    row(Zd, 49, 150, 30.0, 12.0, None),
    row(Hz, 49, 150, 45.0, 20.0, None),
    row(Zd, 49, 200, 40.0, 15.0, None),
    row(Hz, 49, 200, 55.0, 20.0, None),
    row(Zd, 49, 250, 50.0, 20.0, None),
    row(Hz, 50, 250, 65.0, 25.0, None),
    row(Zd, 50, 300, 60.0, 20.0, None),
    row(Hz, 50, 300, 80.0, 30.0, None),
    row(Zd, 50, 350, 70.0, 25.0, None),
    row(Hz, 50, 350, 80.0, 30.0, None),
    row(Zd, 50, 400, 70.0, 30.0, None),
    row(Hz, 50, 400, 95.0, 30.0, None),
    row(Zd, 50, 450, 80.0, 30.0, None),
    row(Hz, 50, 450, 105.0, 30.0, None),
    row(Hz, 50, 500, 105.0, 30.0, None),
    row(Zd, 50, 500, 85.0, 30.0, None),
    row(Zd, 50, 550, 95.0, 35.0, None),
    row(Hz, 50, 550, 105.0, 35.0, None),
    row(Zd, 50, 600, 105.0, 35.0, None),
    row(Hz, 50, 600, 125.0, 35.0, None),
    row(Hz, 50, 650, 125.0, 35.0, None),
    row(Zd, 50, 650, 115.0, 35.0, None),
    row(ZdOrHz, 50, 700, 125.0, 35.0, None),
    row(ZdOrHz, 50, 750, 125.0, 35.0, None),
    row(ZdOrHz, 50, 800, 125.0, 35.0, None),
    row(ZdOrHz, 50, 900, 125.0, 35.0, None),
    row(ZdOrHz, 50, 1000, 150.0, 45.0, None),
    row(ZdOrHz, 50, 1100, 150.0, 45.0, None),
    row(ZdOrHz, 50, 1200, 150.0, 45.0, None),
    row(ZdOrHz, 50, 1300, 150.0, 45.0, None),
    row(ZdOrHz, 50, 1400, 150.0, 45.0, None),
    row(ZdOrHz, 50, 1500, 150.0, 45.0, None),
    row(ZdOrHz, 50, 1600, 150.0, 45.0, None),
    row(ZdOrHz, 50, 1700, 150.0, 45.0, None),
    row(ZdOrHz, 50, 1800, 150.0, 45.0, None),
    row(ZdOrHz, 50, 1900, 180.0, 45.0, None),
    row(ZdOrHz, 50, 2000, 180.0, 45.0, None),
    row(ZdOrHz, 50, 2100, 180.0, 45.0, None),
    row(ZdOrHz, 51, 2200, 180.0, 45.0, None),
    row(ZdOrHz, 51, 2300, 180.0, 45.0, None),
    row(ZdOrHz, 51, 2400, 180.0, 45.0, None),
    row(ZdOrHz, 51, 2500, 180.0, 45.0, None),
    row(ZdOrHz, 51, 2600, 180.0, 45.0, None),
    row(ZdOrHz, 51, 2700, 180.0, 45.0, None),
    row(ZdOrHz, 51, 2800, 180.0, 45.0, None),
    row(ZdOrHz, 51, 2900, 180.0, 45.0, None),
    row(ZdOrHz, 51, 3000, 200.0, 50.0, None),
    row(ZdOrHz, 51, 3100, 200.0, 50.0, None),
    row(ZdOrHz, 51, 3200, 200.0, 50.0, None),
    row(ZdOrHz, 51, 3300, 200.0, 50.0, None),
    row(ZdOrHz, 51, 3400, 200.0, 50.0, None),
    row(ZdOrHz, 51, 3500, 200.0, 50.0, None),
    row(ZdOrHz, 51, 3600, 200.0, 50.0, None),
    row(ZdOrHz, 51, 3700, 200.0, 50.0, None),
    row(ZdOrHz, 51, 3800, 200.0, 50.0, None),
    row(ZdOrHz, 51, 3900, 200.0, 50.0, None),
    row(ZdOrHz, 51, 4000, 220.0, 55.0, None),
];

/// 兼容无型式参数的 ZX 系列查表，按公称直径精确匹配。
pub fn find_expansion_joint(dn_mm: u32) -> Option<&'static ExpansionJointStandardRecord> {
    find_bellows_wave(Zx, dn_mm)
}

pub fn find_bellows_wave(
    form: BellowsForm,
    dn_mm: u32,
) -> Option<&'static ExpansionJointStandardRecord> {
    EXPANSION_JOINT_STANDARDS.iter().find(|row| {
        row.dn_mm == dn_mm && (row.form == form || (row.form == ZdOrHz && matches!(form, Zd | Hz)))
    })
}
