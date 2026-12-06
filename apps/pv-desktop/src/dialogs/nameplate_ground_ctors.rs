//! 独立铭牌支架 / 独立静电接地板 / 旧组合节点弹窗构造器（第 2C 批彻底拆分）
//!
//! 默认尺寸真值与 `pv_model` 统一常量同源：支架立板 200×140、外伸自动（保温 + 40）、
//! 接地板 110×50×δ10 双孔 φ11、接地螺栓 `M10×30`。

use super::*;

impl ActiveDialog {
    /// 新建铭牌座与静电接地极弹窗（旧档兼容入口，TSG 21-2016）
    #[must_use]
    pub fn new_nameplate_and_ground() -> Self {
        Self::NameplateAndGround {
            edit_id: None,
            name: "铭牌座与接地极".to_string(),
            material: "S30408".to_string(),
            axial_offset_mm: 550.0,
            angle_deg: 90.0,
            insulation_thickness_mm: 80.0,
            has_ground_lug: true,
        }
    }

    /// 新建独立铭牌支架弹窗（TSG 21-2016）
    #[must_use]
    pub fn new_nameplate_bracket() -> Self {
        Self::NameplateBracket {
            edit_id: None,
            name: "铭牌支架".to_string(),
            material: "S30408".to_string(),
            axial_offset_mm: 550.0,
            angle_deg: 90.0,
            insulation_thickness_mm: 80.0,
            plate_width_mm: pv_model::NAMEPLATE_BRACKET_PLATE_WIDTH_MM,
            plate_height_mm: pv_model::NAMEPLATE_BRACKET_PLATE_HEIGHT_MM,
            // 0 = 按保温厚度 + 40 焊脚余量自动推导（与模型层同源）
            standoff_mm: 0.0,
        }
    }

    /// 新建独立静电接地板弹窗（SH/T 3097-2017）
    #[must_use]
    pub fn new_ground_lug() -> Self {
        Self::GroundLug {
            edit_id: None,
            name: "静电接地板".to_string(),
            material: "S30408".to_string(),
            axial_offset_mm: 300.0,
            angle_deg: 120.0,
            count: pv_model::default_ground_lug_count(),
            effective_length_mm: pv_model::GROUND_LUG_EFFECTIVE_LEN_INSULATED_MM,
            plate_width_mm: pv_model::GROUND_LUG_PLATE_WIDTH_MM,
            plate_thickness_mm: pv_model::GROUND_LUG_PLATE_THICKNESS_MM,
            bolt_spec: pv_model::GROUND_LUG_BOLT_SPEC.to_string(),
            insulation_thickness_mm: 60.0,
        }
    }
}

#[cfg(test)]
mod ctor_tests {
    use super::*;

    /// 拆分后两个独立构造器默认值必须与三端统一真值严格一致
    #[test]
    fn split_constructors_use_unified_truth_defaults() -> Result<(), Box<dyn std::error::Error>> {
        let bracket = ActiveDialog::new_nameplate_bracket();
        let ActiveDialog::NameplateBracket {
            plate_width_mm,
            plate_height_mm,
            standoff_mm,
            ..
        } = bracket
        else {
            return Err("new_nameplate_bracket 必须产出独立铭牌支架弹窗".into());
        };
        assert_eq!(plate_width_mm, pv_model::NAMEPLATE_BRACKET_PLATE_WIDTH_MM);
        assert_eq!(plate_height_mm, pv_model::NAMEPLATE_BRACKET_PLATE_HEIGHT_MM);
        assert_eq!(standoff_mm, 0.0, "外伸默认自动推导");

        let lug = ActiveDialog::new_ground_lug();
        let ActiveDialog::GroundLug {
            count,
            effective_length_mm,
            plate_width_mm,
            plate_thickness_mm,
            bolt_spec,
            ..
        } = lug
        else {
            return Err("new_ground_lug 必须产出独立静电接地板弹窗".into());
        };
        assert_eq!(
            effective_length_mm,
            pv_model::GROUND_LUG_EFFECTIVE_LEN_INSULATED_MM
        );
        assert_eq!(plate_width_mm, pv_model::GROUND_LUG_PLATE_WIDTH_MM);
        assert_eq!(plate_thickness_mm, pv_model::GROUND_LUG_PLATE_THICKNESS_MM);
        assert_eq!(bolt_spec, pv_model::GROUND_LUG_BOLT_SPEC);
        assert!(count >= 1);
        Ok(())
    }
}
