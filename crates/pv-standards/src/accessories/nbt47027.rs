//! NB/T 47027-2012 表 1（印刷 102 / PDF 92）和表 2（印刷 103 / PDF 93）。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StudBoltThreadSpec {
    pub diameter_mm: u32,
    pub thread: &'static str,
    /// 粗牙螺距按第 4.3 条所引 GB/T 196，细牙见原表规格。
    pub pitch_mm: f64,
    /// A、B 型每端螺纹长度 L0。
    pub threaded_length_mm: f64,
    pub chamfer_mm: f64,
    pub transition_radius_mm: f64,
    /// 螺母 da 最大、最小，dw 最小，e 最小，m 最大、最小，m' 最小，s 最大、最小。
    pub nut_dimensions_mm: [f64; 9],
}

impl StudBoltThreadSpec {
    pub fn max_nut_height_mm(&self) -> f64 {
        self.nut_dimensions_mm[4]
    }
}

const fn thread(
    diameter_mm: u32,
    thread: &'static str,
    pitch_mm: f64,
    threaded_length_mm: f64,
    chamfer_mm: f64,
    transition_radius_mm: f64,
    nut_dimensions_mm: [f64; 9],
) -> StudBoltThreadSpec {
    StudBoltThreadSpec {
        diameter_mm,
        thread,
        pitch_mm,
        threaded_length_mm,
        chamfer_mm,
        transition_radius_mm,
        nut_dimensions_mm,
    }
}

#[rustfmt::skip]
pub const NBT47027_THREAD_SPECS: &[StudBoltThreadSpec] = &[
    thread(16, "M16", 2.0, 40.0, 2.0, 6.0, [17.3, 16.0, 24.1, 29.3, 16.4, 15.7, 12.5, 27.0, 26.16]),
    thread(20, "M20", 2.5, 50.0, 2.5, 8.0, [21.6, 20.0, 30.5, 36.96, 20.4, 19.1, 13.9, 34.0, 33.0]),
    thread(24, "M24", 3.0, 60.0, 3.0, 8.0, [25.9, 24.0, 37.5, 44.8, 24.4, 23.1, 18.5, 41.0, 40.0]),
    thread(27, "M27", 3.0, 70.0, 3.0, 8.0, [29.1, 27.0, 42.5, 50.4, 27.4, 26.1, 20.9, 46.0, 45.0]),
    thread(30, "M30", 3.5, 75.0, 3.5, 10.0, [32.4, 30.0, 46.5, 54.88, 30.4, 28.8, 23.1, 50.0, 49.0]),
    thread(36, "M36×3", 3.0, 90.0, 3.0, 10.0, [38.9, 36.0, 55.8, 65.86, 36.5, 34.9, 27.9, 60.0, 58.8]),
    thread(42, "M42×3", 3.0, 105.0, 3.0, 12.0, [45.4, 42.0, 60.1, 70.67, 42.5, 40.9, 32.2, 65.0, 63.1]),
    thread(48, "M48×3", 3.0, 120.0, 3.0, 14.0, [51.8, 48.0, 70.1, 81.87, 48.5, 46.9, 37.5, 75.0, 73.1]),
];

pub fn find_nbt47027_thread(diameter_mm: u32) -> Option<&'static StudBoltThreadSpec> {
    NBT47027_THREAD_SPECS
        .iter()
        .find(|row| row.diameter_mm == diameter_mm)
}
