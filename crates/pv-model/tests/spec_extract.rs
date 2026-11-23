//! DesignSpec 反提（document → spec）与字段级差异的契约。
use pv_model::presets;
use pv_model::spec::{
    DesignSpec, EquipmentKind, Provenance, diff_specs, extract_spec,
};

/// 立式内衬储罐 V-1101 反提：型式、壳体、内衬、条件可取回
#[test]
fn extract_vertical_tank_with_lining() -> Result<(), String> {
    let doc = presets::preset_v1101_vertical_ptfe_tank();
    let spec = extract_spec(&doc, Some(EquipmentKind::VerticalVessel))
        .map_err(|e| format!("反提失败: {e:?}"))?;
    assert_eq!(spec.kind, EquipmentKind::VerticalVessel);
    assert!(spec.shell.di_mm.value > 0.0);
    assert!(spec.shell.straight_length_mm.value > 0.0);
    assert!(spec.lining.is_some(), "V-1101 带内衬，反提应保留");
    assert!(spec.conditions.design_pressure_a_mpa.value >= 0.0);
    assert!(validate_quiet(&spec).is_empty(), "反提产物应通过静态校验");
    Ok(())
}

/// 换热器 3E-128 反提：主壳体必须取最大内径圆筒（而非管箱小筒体）
#[test]
fn extract_heat_exchanger_picks_largest_cylinder_as_shell() -> Result<(), String> {
    let doc = presets::preset_3e_128_kettle_exchanger();
    let spec = extract_spec(&doc, Some(EquipmentKind::FixedHeatExchanger))
        .map_err(|e| format!("反提失败: {e:?}"))?;
    // 3E-128 主壳体 Di=2100（筒体2），管箱 Di=1300
    assert!(
        (spec.shell.di_mm.value - 2100.0).abs() < 1.0,
        "换热器主壳体应取最大内径圆筒，实际 Di={}",
        spec.shell.di_mm.value
    );
    // 接管反提非空（3E-128 有多个接管）
    assert!(!spec.nozzles.is_empty());
    Ok(())
}

/// 常压储罐 T-301：多圈筒段合并为单一直段（Di 取首圈，长度求和）
#[test]
fn extract_storage_tank_merges_shell_rings() -> Result<(), String> {
    let doc = presets::preset_t301_atmospheric_storage_tank();
    let spec = extract_spec(&doc, Some(EquipmentKind::AtmosphericStorageTank))
        .map_err(|e| format!("反提失败: {e:?}"))?;
    assert!(
        (spec.shell.di_mm.value - 9000.0).abs() < 1.0,
        "首圈内径 9000，实际 {}",
        spec.shell.di_mm.value
    );
    assert!(
        spec.shell.straight_length_mm.value >= 4000.0,
        "多圈合并长度应≥两圈之和，实际 {}",
        spec.shell.straight_length_mm.value
    );
    Ok(())
}

/// 反提来源一律标 TemplateInherited{document}（模型即事实源）
#[test]
fn extract_marks_document_provenance() -> Result<(), String> {
    let doc = presets::preset_v1101_vertical_ptfe_tank();
    let spec = extract_spec(&doc, None).map_err(|e| format!("反提失败: {e:?}"))?;
    assert!(matches!(
        spec.shell.di_mm.provenance,
        Provenance::TemplateInherited { .. }
    ));
    Ok(())
}

/// 差异：同一 spec 无差异；改一个字段恰报一条该路径差异；数值容差内不报
#[test]
fn diff_specs_field_level_and_tolerance() -> Result<(), String> {
    let doc = presets::preset_v1101_vertical_ptfe_tank();
    let a = extract_spec(&doc, None).map_err(|e| format!("反提失败: {e:?}"))?;
    let mut b = a.clone();
    assert!(diff_specs(&a, &b).is_empty(), "同一规格应无差异");

    b.shell.di_mm.value += 500.0;
    let diffs = diff_specs(&a, &b);
    assert_eq!(diffs.len(), 1, "只应报一处差异: {diffs:?}");
    assert!(diffs[0].field_path.contains("di_mm"));

    // 0.05mm 在 0.1mm 容差内不报
    let mut c = a.clone();
    c.shell.thickness_mm.value += 0.05;
    assert!(diff_specs(&a, &c).is_empty(), "0.05mm 应在容差内");
    Ok(())
}

/// 反提产物应能过自身静态校验（round-trip 基本盘）
fn validate_quiet(spec: &DesignSpec) -> Vec<String> {
    pv_model::spec::validate_spec(spec)
        .into_iter()
        .map(|i| i.message)
        .collect()
}
