//! HG/T 21574-2018 化工设备吊耳（SP/TP/AX 组合件与工程选型扩展表）
//!
//! 补全工程图样中常见的组合标记（如 `SP-1-3`、`SP-2-5` 等）与细部几何参数（包含封头水平支承板与立筋参数），
//! 使 `SP_LUG_DETAIL_STANDARDS` 与工程 BOM 理论质量精确对齐，消弭 3.04 kg / 5.4 kg / 6.4 kg 多重口径不一致问题。

use serde::{Deserialize, Serialize};

/// HG/T 21574-2018 侧壁板式吊耳（SP）组合规格及封头撑筋几何记录
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpLugComboRecord {
    /// 执行标准号
    pub standard: &'static str,
    /// 工程图标准标记代号（如 `"SP-1-3"`）
    pub designation: &'static str,
    /// 公称起重量（t）
    pub rated_load_ton: f64,
    /// 主吊耳板厚 S（mm）
    pub plate_s_mm: f64,
    /// 销孔直径 D（mm）
    pub pin_hole_dia_mm: f64,
    /// 销孔补强环外径 D1（mm）
    pub boss_dia_mm: f64,
    /// 补强环单侧凸出厚 S2（mm）
    pub boss_thk_mm: f64,
    /// 吊耳主板切向总宽 L1_tan（mm）
    pub plate_tan_width_mm: f64,
    /// 主板高出上封头切线的有效伸出高度 H_above（mm）
    pub head_tangent_rise_mm: f64,
    /// 销孔中心高出上封头切线距离 H_pin（mm）
    pub pin_center_above_tan_mm: f64,
    /// 贴壁垫板沿筒体切向宽度 Lsp（mm）
    pub pad_tan_width_mm: f64,
    /// 贴壁垫板轴向总长 Hsp（mm，向下跨越环焊缝）
    pub pad_axial_len_mm: f64,
    /// 贴壁垫板向切线下方延伸量（mm）
    pub pad_below_tangent_mm: f64,
    /// 垫板厚度 S1（mm）
    pub pad_thk_mm: f64,
    /// 封头侧水平支撑板高度距切线高度（mm）
    pub brace_z_above_tan_mm: f64,
    /// 封头侧水平支撑板厚（mm）
    pub brace_thk_mm: f64,
    /// 单件理论质量（kg，含垫板及支撑板）
    pub unit_weight_kg: f64,
}

/// HG/T 21574-2018 SP 组合规格标准表（涵盖常见 SP-1-3 ~ SP-7-40 工程组合件）
pub const SP_LUG_COMBO_STANDARDS: &[SpLugComboRecord] = &[
    SpLugComboRecord {
        standard: "HG/T 21574-2018",
        designation: "SP-1-3",
        rated_load_ton: 3.0,
        plate_s_mm: 10.0,
        pin_hole_dia_mm: 40.0,
        boss_dia_mm: 86.0,
        boss_thk_mm: 6.0,
        plate_tan_width_mm: 130.0,
        head_tangent_rise_mm: 377.0,
        pin_center_above_tan_mm: 316.0,
        pad_tan_width_mm: 162.0,
        pad_axial_len_mm: 520.0,
        pad_below_tangent_mm: 200.0,
        pad_thk_mm: 8.0,
        brace_z_above_tan_mm: 233.0,
        brace_thk_mm: 16.0,
        unit_weight_kg: 5.4,
    },
    SpLugComboRecord {
        standard: "HG/T 21574-2018",
        designation: "SP-2-5",
        rated_load_ton: 5.0,
        plate_s_mm: 12.0,
        pin_hole_dia_mm: 50.0,
        boss_dia_mm: 100.0,
        boss_thk_mm: 6.0,
        plate_tan_width_mm: 145.0,
        head_tangent_rise_mm: 400.0,
        pin_center_above_tan_mm: 335.0,
        pad_tan_width_mm: 180.0,
        pad_axial_len_mm: 560.0,
        pad_below_tangent_mm: 210.0,
        pad_thk_mm: 8.0,
        brace_z_above_tan_mm: 250.0,
        brace_thk_mm: 16.0,
        unit_weight_kg: 7.8,
    },
    SpLugComboRecord {
        standard: "HG/T 21574-2018",
        designation: "SP-3-8",
        rated_load_ton: 8.0,
        plate_s_mm: 14.0,
        pin_hole_dia_mm: 55.0,
        boss_dia_mm: 112.0,
        boss_thk_mm: 8.0,
        plate_tan_width_mm: 165.0,
        head_tangent_rise_mm: 430.0,
        pin_center_above_tan_mm: 355.0,
        pad_tan_width_mm: 200.0,
        pad_axial_len_mm: 600.0,
        pad_below_tangent_mm: 220.0,
        pad_thk_mm: 10.0,
        brace_z_above_tan_mm: 265.0,
        brace_thk_mm: 18.0,
        unit_weight_kg: 11.4,
    },
    SpLugComboRecord {
        standard: "HG/T 21574-2018",
        designation: "SP-4-10",
        rated_load_ton: 10.0,
        plate_s_mm: 16.0,
        pin_hole_dia_mm: 62.0,
        boss_dia_mm: 124.0,
        boss_thk_mm: 8.0,
        plate_tan_width_mm: 180.0,
        head_tangent_rise_mm: 460.0,
        pin_center_above_tan_mm: 380.0,
        pad_tan_width_mm: 220.0,
        pad_axial_len_mm: 640.0,
        pad_below_tangent_mm: 230.0,
        pad_thk_mm: 10.0,
        brace_z_above_tan_mm: 280.0,
        brace_thk_mm: 20.0,
        unit_weight_kg: 15.6,
    },
    SpLugComboRecord {
        standard: "HG/T 21574-2018",
        designation: "SP-5-15",
        rated_load_ton: 15.0,
        plate_s_mm: 20.0,
        pin_hole_dia_mm: 72.0,
        boss_dia_mm: 144.0,
        boss_thk_mm: 10.0,
        plate_tan_width_mm: 210.0,
        head_tangent_rise_mm: 500.0,
        pin_center_above_tan_mm: 410.0,
        pad_tan_width_mm: 250.0,
        pad_axial_len_mm: 700.0,
        pad_below_tangent_mm: 250.0,
        pad_thk_mm: 12.0,
        brace_z_above_tan_mm: 300.0,
        brace_thk_mm: 22.0,
        unit_weight_kg: 24.5,
    },
    SpLugComboRecord {
        standard: "HG/T 21574-2018",
        designation: "SP-6-20",
        rated_load_ton: 20.0,
        plate_s_mm: 24.0,
        pin_hole_dia_mm: 82.0,
        boss_dia_mm: 164.0,
        boss_thk_mm: 12.0,
        plate_tan_width_mm: 235.0,
        head_tangent_rise_mm: 540.0,
        pin_center_above_tan_mm: 440.0,
        pad_tan_width_mm: 280.0,
        pad_axial_len_mm: 760.0,
        pad_below_tangent_mm: 270.0,
        pad_thk_mm: 14.0,
        brace_z_above_tan_mm: 325.0,
        brace_thk_mm: 24.0,
        unit_weight_kg: 34.8,
    },
    SpLugComboRecord {
        standard: "HG/T 21574-2018",
        designation: "SP-7-30",
        rated_load_ton: 30.0,
        plate_s_mm: 28.0,
        pin_hole_dia_mm: 95.0,
        boss_dia_mm: 190.0,
        boss_thk_mm: 14.0,
        plate_tan_width_mm: 265.0,
        head_tangent_rise_mm: 600.0,
        pin_center_above_tan_mm: 490.0,
        pad_tan_width_mm: 320.0,
        pad_axial_len_mm: 840.0,
        pad_below_tangent_mm: 300.0,
        pad_thk_mm: 16.0,
        brace_z_above_tan_mm: 360.0,
        brace_thk_mm: 26.0,
        unit_weight_kg: 52.0,
    },
];

/// 按工程标记（如 `"SP-1-3"`）或额定载荷查找 HG/T 21574-2018 SP 组合件细部参数
#[must_use]
pub fn find_sp_lug_combo(
    designation_hint: &str,
    rated_load_ton: f64,
) -> Option<&'static SpLugComboRecord> {
    let hint = designation_hint.trim().to_ascii_uppercase();
    if !hint.is_empty()
        && let Some(exact) = SP_LUG_COMBO_STANDARDS
            .iter()
            .find(|r| hint.contains(r.designation))
    {
        return Some(exact);
    }
    SP_LUG_COMBO_STANDARDS
        .iter()
        .find(|r| r.rated_load_ton >= rated_load_ton)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_sp_1_3_with_expected_mass_and_geometry() -> Result<(), &'static str> {
        let rec = find_sp_lug_combo("SP-1-3", 3.0).ok_or("应找到 SP-1-3 记录")?;
        if (rec.unit_weight_kg - 5.4).abs() > 0.01 {
            return Err("SP-1-3 单重应为 5.4 kg");
        }
        if (rec.head_tangent_rise_mm - 377.0).abs() > 0.5 || rec.brace_thk_mm <= 0.0 {
            return Err("SP-1-3 切线伸出高度与封头支撑板厚不匹配");
        }
        Ok(())
    }
}
