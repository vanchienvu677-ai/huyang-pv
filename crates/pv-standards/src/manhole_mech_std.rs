//! HG/T 21514~21526-2014 人孔 / 手孔启闭机构分档机械尺寸表
//!
//! 依据化工部人孔标准系列对 DN350 ~ DN600（含 450×350 / 500×400 长圆人孔）建立铰链、
//! 吊盖套筒、悬臂管径、丝杆螺母、提手及快开手轮的分档工程机械尺寸表，消除写死魔数。

use serde::{Deserialize, Serialize};

/// 单档公称通径人孔启闭机构机械尺寸参数（mm）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ManholeMechDimRecord {
    /// 适用公称通径上限 DN（mm）
    pub max_dn_mm: u32,
    /// 回转盖铰链耳板径向伸长（mm）
    pub hinge_ear_len_mm: f64,
    /// 回转盖铰链耳板厚（mm）
    pub hinge_ear_thk_mm: f64,
    /// 回转盖铰链销轴中心相对法兰外缘偏移（mm）
    pub hinge_pin_offset_mm: f64,
    /// 回转盖铰链销轴直径 d0（mm）
    pub hinge_pin_dia_mm: f64,
    /// 吊盖套筒外径（mm）
    pub davit_sleeve_od_mm: f64,
    /// 吊盖悬臂转轴圆钢/钢管外径（mm）
    pub davit_arm_od_mm: f64,
    /// 吊盖顶升螺柱直径（mm）
    pub davit_screw_dia_mm: f64,
    /// 吊盖套筒轴线相对法兰外缘偏置（mm）
    pub davit_sleeve_offset_mm: f64,
    /// U 型提手/吊环跨距（mm）
    pub handle_span_mm: f64,
    /// U 型提手圆钢直径（mm）
    pub handle_rod_dia_mm: f64,
    /// 快开人孔手轮外径（mm）
    pub handwheel_od_mm: f64,
}

/// HG/T 21514~21526-2014 人孔启闭机构 DN 分档尺寸表
pub const MANHOLE_MECH_DIM_STANDARDS: &[ManholeMechDimRecord] = &[
    ManholeMechDimRecord {
        max_dn_mm: 350,
        hinge_ear_len_mm: 44.0,
        hinge_ear_thk_mm: 12.0,
        hinge_pin_offset_mm: 28.0,
        hinge_pin_dia_mm: 18.0,
        davit_sleeve_od_mm: 40.0,
        davit_arm_od_mm: 30.0,
        davit_screw_dia_mm: 16.0,
        davit_sleeve_offset_mm: 30.0,
        handle_span_mm: 44.0,
        handle_rod_dia_mm: 14.0,
        handwheel_od_mm: 200.0,
    },
    ManholeMechDimRecord {
        // TODO（2026-12 复核）：HG/T 21517-2014 图 2.0.1 DN450 回转盖原图销轴标注
        // d=24（轴销，勿与螺栓孔混读；轴耳 L=250 亦为机构标注非紧固件），本表
        // DN450 档录 20 且低于 DN500 档 22，待对机构附录原表逐档复核后统一修正。
        max_dn_mm: 450,
        hinge_ear_len_mm: 48.0,
        hinge_ear_thk_mm: 14.0,
        hinge_pin_offset_mm: 32.0,
        hinge_pin_dia_mm: 20.0,
        davit_sleeve_od_mm: 44.0,
        davit_arm_od_mm: 34.0,
        davit_screw_dia_mm: 18.0,
        davit_sleeve_offset_mm: 32.0,
        handle_span_mm: 48.0,
        handle_rod_dia_mm: 16.0,
        handwheel_od_mm: 240.0,
    },
    ManholeMechDimRecord {
        max_dn_mm: 500,
        hinge_ear_len_mm: 52.0,
        hinge_ear_thk_mm: 14.0,
        hinge_pin_offset_mm: 34.0,
        hinge_pin_dia_mm: 22.0,
        davit_sleeve_od_mm: 48.0,
        davit_arm_od_mm: 36.0,
        davit_screw_dia_mm: 20.0,
        davit_sleeve_offset_mm: 36.0,
        handle_span_mm: 50.0,
        handle_rod_dia_mm: 16.0,
        handwheel_od_mm: 280.0,
    },
    ManholeMechDimRecord {
        max_dn_mm: 800,
        hinge_ear_len_mm: 60.0,
        hinge_ear_thk_mm: 16.0,
        hinge_pin_offset_mm: 38.0,
        hinge_pin_dia_mm: 24.0,
        davit_sleeve_od_mm: 54.0,
        davit_arm_od_mm: 42.0,
        davit_screw_dia_mm: 24.0,
        davit_sleeve_offset_mm: 40.0,
        handle_span_mm: 56.0,
        handle_rod_dia_mm: 18.0,
        handwheel_od_mm: 320.0,
    },
];

/// 按公称通径 DN（mm）检索对应分档启闭机构机械尺寸
#[must_use]
pub fn find_manhole_mech_dims(dn_mm: u32) -> &'static ManholeMechDimRecord {
    MANHOLE_MECH_DIM_STANDARDS
        .iter()
        .find(|r| dn_mm <= r.max_dn_mm)
        .unwrap_or(&MANHOLE_MECH_DIM_STANDARDS[MANHOLE_MECH_DIM_STANDARDS.len() - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dn500_maps_to_expected_mech_dims() -> Result<(), &'static str> {
        let d = find_manhole_mech_dims(500);
        if d.max_dn_mm != 500 || (d.hinge_pin_dia_mm - 22.0).abs() > 0.1 {
            return Err("DN500 人孔机构分档参数应匹配 500 档");
        }
        Ok(())
    }
}
