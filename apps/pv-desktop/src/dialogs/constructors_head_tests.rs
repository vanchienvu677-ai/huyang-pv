use super::*;

#[test]
fn test_new_nozzle_and_saddle_inherit_project_defaults() {
    let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
    doc.meta.default_flange_standard = "HG/T 20615-2009".to_string();
    doc.meta.default_pn_mpa = 5.0;
    doc.meta.material_preset = pv_model::MaterialPreset {
        shell_plate: "S31603".to_string(),
        nozzle_pipe: "S31603".to_string(),
        flange_forging: "S31603(锻)".to_string(),
        fastener_bolt: "35CrMoA".to_string(),
        gasket: "PTFE包覆垫".to_string(),
        support_steel: "Q355B".to_string(),
        internal_part: "S31603".to_string(),
        clad_layer: "S31603".to_string(),
    };

    let mut nozzle = ActiveDialog::new_nozzle(false);
    nozzle.hydrate_from_doc(&doc);
    assert!(matches!(nozzle, ActiveDialog::Nozzle { .. }));
    if let ActiveDialog::Nozzle {
        material,
        flange_material,
        repad_material,
        flange_standard,
        flange_standard_code,
        class_rating,
        pn_mpa,
        ..
    } = nozzle
    {
        assert_eq!(material, "S31603");
        assert_eq!(flange_material, "S31603(锻)");
        assert_eq!(repad_material, "S31603");
        assert_eq!(flange_standard, FlangeStandard::Hgt20615_2009);
        assert_eq!(flange_standard_code, "HG/T 20615-2009");
        assert_eq!(class_rating, 300, "5.0MPa 美标应自动匹配 CL300");
        assert!((pn_mpa - 5.0).abs() < 1e-9);
    }

    // SH/T 3406-2022 必须归一化匹配下拉可选列表代码 "SH/T 3406-2022 (PN)"
    let (sh_code, _, sh_cls) = resolve_flange_standard_from_code("SH/T 3406-2022");
    assert_eq!(sh_code, "SH/T 3406-2022 (PN)");
    assert!(!sh_cls);

    let unknown_standard = "未知标准 123";
    let (unknown_code, _, unknown_is_class) = resolve_flange_standard_from_code(unknown_standard);
    assert_eq!(unknown_code, unknown_standard);
    assert!(!unknown_is_class);
    assert_eq!(
        flange_standard_label_by_code(&unknown_code, FlangeStandard::Hgt20592_2009),
        unknown_standard,
        "未知标准应显示原值，不得显示为 HG/T 20592"
    );
    assert!(flange_type_from_code("未知型式").is_none());

    let mut manhole = ActiveDialog::new_nozzle(true);
    manhole.hydrate_from_doc(&doc);
    assert!(matches!(manhole, ActiveDialog::Nozzle { .. }));
    if let ActiveDialog::Nozzle {
        material,
        flange_standard_code,
        ..
    } = manhole
    {
        assert_eq!(material, "S31603");
        assert_eq!(flange_standard_code, "HG/T 20615-2009");
    }

    let mut saddle = ActiveDialog::new_saddle(1600.0);
    saddle.hydrate_from_doc(&doc);
    assert!(matches!(saddle, ActiveDialog::Saddle { .. }));
    if let ActiveDialog::Saddle { material, .. } = saddle {
        assert_eq!(material, "Q355B");
    }

    let mut flange = ActiveDialog::new_flange(1600.0);
    flange.hydrate_from_doc(&doc);
    assert!(matches!(flange, ActiveDialog::EquipmentFlange { .. }));
    if let ActiveDialog::EquipmentFlange {
        material, pn_mpa, ..
    } = flange
    {
        assert_eq!(material, "S31603(锻)");
        assert!((pn_mpa - 5.0).abs() < 1e-9);
    }

    let mut gasket = ActiveDialog::new_gasket(1600.0);
    gasket.hydrate_from_doc(&doc);
    assert!(matches!(gasket, ActiveDialog::Gasket { .. }));
    if let ActiveDialog::Gasket { material, .. } = gasket {
        assert_eq!(material, "PTFE包覆垫");
    }

    for mut sup in [
        ActiveDialog::new_support_leg(),
        ActiveDialog::new_support_lug(),
        ActiveDialog::new_platform(false),
        ActiveDialog::new_ladder(false),
    ] {
        sup.hydrate_from_doc(&doc);
        let mat = match sup {
            ActiveDialog::SupportLeg { material, .. }
            | ActiveDialog::SupportLug { material, .. }
            | ActiveDialog::Platform { material, .. }
            | ActiveDialog::Ladder { material, .. } => material,
            _ => String::new(),
        };
        assert_eq!(mat, "Q355B");
    }
}
