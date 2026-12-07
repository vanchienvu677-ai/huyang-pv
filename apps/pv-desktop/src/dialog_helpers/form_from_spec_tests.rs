//! 标准驱动表单骨架（`form_from_spec` + `std_dropdown`）单元测试

use super::*;
use crate::dialog_helpers::std_dropdown::{
    apply_cascade_transaction_to_form, is_valid_gb150_pad_material, override_confirm_panel_ui,
};
use pv_standards::{
    FieldSpec, FieldSpecGroup, FieldValue, FlangeStandard, FlangeType,
    nozzle_flange_field_spec_group, saddle_field_spec_group,
};

/// 联动刷新：覆盖字段不刷、未覆盖字段刷新组默认值
#[test]
fn linkage_refresh_skips_overridden_and_refreshes_untouched() -> Result<(), String> {
    let g1 = saddle_field_spec_group("BI", 120, 1000, 1000.0);
    let mut st = SpecFormState::new(&g1);
    st.values.set_num("base_width_b1", 400.0);
    st.touched.insert("base_width_b1".to_string());
    let g2 = saddle_field_spec_group("BI", 120, 1400, 1400.0);
    let refreshed = st.apply_linkage_refresh(&g2);
    assert!(
        refreshed.iter().any(|c| c == "center_height_h"),
        "未覆盖字段中心高应被刷新: {refreshed:?}"
    );
    assert!(
        !refreshed.iter().any(|c| c == "base_width_b1"),
        "覆盖字段底板宽不得被刷新: {refreshed:?}"
    );
    let h2_std = num_default(&g2, "center_height_h").ok_or("缺中心高默认值")?;
    assert!(
        (st.num("center_height_h").ok_or("缺中心高当前值")? - h2_std).abs() < 1e-6,
        "中心高应刷新为新组标准默认值 ({h2_std})"
    );
    assert!(
        (st.num("base_width_b1").ok_or("缺底板宽当前值")? - 400.0).abs() < 1e-6,
        "覆盖字段保持用户值"
    );
    Ok(())
}

/// 未触控且偏离默认值的字段（如反建带入的历史非标值）不算用户覆盖，但联动刷新会重取标准值
#[test]
fn untouched_deviating_value_is_refreshed_by_linkage() -> Result<(), String> {
    let g1 = saddle_field_spec_group("BI", 120, 1000, 1000.0);
    let mut st = SpecFormState::new(&g1);
    st.values.set_num("center_height_h", 950.0);
    let g2 = saddle_field_spec_group("BI", 120, 1200, 1200.0);
    let refreshed = st.apply_linkage_refresh(&g2);
    assert!(
        refreshed.iter().any(|c| c == "center_height_h"),
        "未触控字段随联动重取标准默认值: {refreshed:?}"
    );
    Ok(())
}

/// 骨架 UI 无头渲染不 panic，且状态经 ctx 持久化往返保留
#[test]
fn spec_form_ui_renders_and_persists_state() -> Result<(), String> {
    let ctx = egui::Context::default();
    let g = saddle_field_spec_group("BI", 120, 1000, 1000.0);
    let key = egui::Id::NULL.with("pv_spec_form_test");
    for _frame in 0..3 {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(900.0, 620.0),
            )),
            ..Default::default()
        };
        let mut loaded = spec_form_load(&ctx, key, &g);
        let mut out = ctx.run_ui(raw, |ui| {
            let _ = spec_param_form_ui(ui, &g, &mut loaded, true);
        });
        out.textures_delta.clear();
        spec_form_save(&ctx, key, &loaded);
    }
    let st = spec_form_load(&ctx, key, &g);
    let b1 = num_default(&g, "base_width_b1").ok_or("缺底板宽默认值")?;
    assert!(
        (st.num("base_width_b1").ok_or("状态未持久化")? - b1).abs() < 1e-6,
        "持久化往返后默认值保留"
    );
    Ok(())
}

/// 持久化状态在字段编码变化时保持兼容：缺字段按默认补齐，已存字段保留用户值
#[test]
fn spec_form_load_fills_missing_codes_with_defaults() -> Result<(), String> {
    let ctx = egui::Context::default();
    let key = egui::Id::NULL.with("pv_spec_form_fill_test");
    let mut st = SpecFormState::default();
    st.values.set_num("base_width_b1", 300.0);
    spec_form_save(&ctx, key, &st);
    let g2 = saddle_field_spec_group("BI", 120, 1200, 1200.0);
    let loaded = spec_form_load(&ctx, key, &g2);
    let b1 = loaded.num("base_width_b1").ok_or("已存字段应保留")?;
    assert!((b1 - 300.0).abs() < 1e-6, "已存字段保留用户值 {b1}");
    let h2_std = num_default(&g2, "center_height_h").ok_or("缺中心高默认值")?;
    let h = loaded.num("center_height_h").ok_or("缺字段应按默认补齐")?;
    assert!(
        (h - h2_std).abs() < 1e-6,
        "缺字段按新组默认补齐 {h} ≠ {h2_std}"
    );
    Ok(())
}

/// 规格组校验：越界值产出含字段标签的错误文案
#[test]
fn spec_form_validation_errors_from_group() -> Result<(), String> {
    let g = saddle_field_spec_group("BI", 120, 1000, 1000.0);
    let mut st = SpecFormState::new(&g);
    st.values.set_num("base_width_b1", 50.0);
    st.touched.insert("base_width_b1".to_string());
    let errs = g.validate(&st.values);
    assert!(!errs.is_empty(), "越界值应产出校验错误");
    assert!(errs[0].contains("底板宽"), "错误文案应含字段标签: {errs:?}");
    Ok(())
}

/// 枚举集字段（视镜玻璃材质）经骨架渲染与触控后按选项集写入
#[test]
fn choice_field_values_roundtrip_via_state() -> Result<(), String> {
    let g = pv_standards::sight_glass_field_spec_group(false, 80, 6);
    let mut st = SpecFormState::new(&g);
    st.values.set_text("glass_material", "石英玻璃");
    st.touched.insert("glass_material".to_string());
    assert_eq!(st.text("glass_material"), Some("石英玻璃"));
    assert_eq!(st.overrides(&g).len(), 1, "所选枚举值应保存在表单状态");
    let choices = g
        .spec("glass_material")
        .ok_or("缺玻璃材质字段")?
        .allowed_text_values();
    assert!(choices.iter().any(|value| value == "石英玻璃"));
    Ok(())
}

/// 会话接入件：播种覆盖旧值、联动标记被消费且只刷新未覆盖字段
#[test]
fn spec_form_session_seeds_and_consumes_trigger() -> Result<(), String> {
    let ctx = egui::Context::default();
    let key = egui::Id::NULL.with("pv_session_test_form");
    let trig = egui::Id::NULL.with("pv_session_test_trig");
    let g1 = saddle_field_spec_group("BI", 120, 1000, 1000.0);
    let mut st = spec_form_session(&ctx, key, Some(trig), &g1, &[("base_width_b1", 300.0)]);
    st.touched.insert("base_width_b1".to_string());
    spec_form_save(&ctx, key, &st);
    ctx.data_mut(|d| d.insert_temp(trig, true));
    let g2 = saddle_field_spec_group("BI", 120, 1400, 1400.0);
    let st2 = spec_form_session(&ctx, key, Some(trig), &g2, &[("base_width_b1", 300.0)]);
    let h2_std = num_default(&g2, "center_height_h").ok_or("缺中心高默认值")?;
    assert!(
        (st2.num("center_height_h").ok_or("缺中心高")? - h2_std).abs() < 1e-6,
        "未覆盖字段随标记刷新"
    );
    assert!(
        (st2.num("base_width_b1").unwrap_or(0.0) - 300.0).abs() < 1e-6,
        "覆盖字段保持"
    );
    let pending = ctx.data_mut(|d| d.get_temp::<bool>(trig)).unwrap_or(false);
    assert!(!pending, "联动标记应被消费");
    Ok(())
}

/// 对齐标准接入件：镜像标准值并解除覆盖标记
#[test]
fn spec_form_align_standard_mirrors_and_clears_touched() -> Result<(), String> {
    let g = saddle_field_spec_group("BI", 120, 1000, 1000.0);
    let mut st = SpecFormState::new(&g);
    st.values.set_num("base_width_b1", 400.0);
    st.touched.insert("base_width_b1".to_string());
    let b1_std = num_default(&g, "base_width_b1").ok_or("缺底板宽默认值")?;
    spec_form_align_standard(
        &mut st,
        &[("base_width_b1", b1_std)],
        &["base_width_b1", "center_height_h"],
    );
    assert!((st.num("base_width_b1").unwrap_or(0.0) - b1_std).abs() < 1e-6);
    assert!(!st.touched.contains("base_width_b1"), "覆盖标记应解除");
    assert!(st.overrides(&g).is_empty(), "无覆盖残留");
    Ok(())
}

/// 非标覆盖判定：触控且偏离默认值 → 覆盖；恢复标准值 → 自动退回
#[test]
fn override_detected_then_cleared_on_restore() -> Result<(), String> {
    let g = saddle_field_spec_group("BI", 120, 1000, 1000.0);
    let mut st = SpecFormState::new(&g);
    st.values.set_num("base_width_b1", 400.0);
    st.touched.insert("base_width_b1".to_string());
    let diffs = st.overrides(&g);
    assert_eq!(diffs.len(), 1);
    assert!(st.override_banner_text(&g).is_some());
    assert!(st.restore_field_to_standard(&g, "base_width_b1"));
    assert!(st.overrides(&g).is_empty(), "一键恢复标准值后覆盖应清零");
    assert!(st.override_banner_text(&g).is_none());
    Ok(())
}

/// 覆盖横幅文案与 UI 渲染验证
#[test]
fn override_banner_and_confirm_panel_gate_save() -> Result<(), String> {
    let ctx = egui::Context::default();
    let g = saddle_field_spec_group("BI", 120, 1000, 1000.0);
    let mut st = SpecFormState::new(&g);
    st.values.set_num("base_width_b1", 400.0);
    st.touched.insert("base_width_b1".to_string());
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(900.0, 620.0),
        )),
        ..Default::default()
    };
    let mut allow_before = true;
    let mut out = ctx.run_ui(raw, |ui| {
        allow_before = override_confirm_panel_ui(ui, &g, &mut st).allow_save;
    });
    out.textures_delta.clear();
    assert!(!allow_before, "存在未确认非标覆写时必须阻断保存");

    st.override_confirmed = true;
    let mut allow_after = false;
    let raw2 = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(900.0, 620.0),
        )),
        ..Default::default()
    };
    let mut out2 = ctx.run_ui(raw2, |ui| {
        allow_after = override_confirm_panel_ui(ui, &g, &mut st).allow_save;
    });
    out2.textures_delta.clear();
    assert!(allow_after, "勾选非标覆写确认后应放行保存");
    Ok(())
}

/// 布尔字段复选框读写、覆盖判定与无头渲染
#[test]
fn bool_field_spec_renders_and_tracks_override() -> Result<(), String> {
    let group = FieldSpecGroup::new("布尔测试组", "NB/T 11025-2022")
        .with_field(
            FieldSpec::bool_flag(
                "repad_tell_hole",
                "M10 检漏信号孔",
                false,
                "标准开关",
                "std",
            )
            .with_diagram_anchor("repad_tell_hole"),
        )
        .with_field(
            FieldSpec::choice("mode", "模式", "A", &["A", "B", "C"], "标准枚举", "std")
                .with_diagram_anchor("mode"),
        );
    let mut st = SpecFormState::new(&group);
    assert_eq!(st.bool_val("repad_tell_hole"), Some(false));
    st.values.set_bool("repad_tell_hole", true);
    st.touched.insert("repad_tell_hole".to_string());
    assert_eq!(st.overrides(&group).len(), 1);
    assert_eq!(FieldValue::Bool(true).render(), "是");

    let ctx = egui::Context::default();
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(900.0, 620.0),
        )),
        ..Default::default()
    };
    let mut out = ctx.run_ui(raw, |ui| {
        let _ = spec_param_form_ui(ui, &group, &mut st, true);
    });
    out.textures_delta.clear();
    Ok(())
}

/// 一次性级联刷新事务：切换标准体系后，非法的旧法兰型式覆写（如 PL 在 20623A 下不支持）应显式清除并复位，合法覆写（如 MFM 密封面）应保留
#[test]
fn cascade_transaction_clears_invalid_override_and_keeps_valid_override() -> Result<(), String> {
    let g_20592 = nozzle_flange_field_spec_group(
        FlangeStandard::Hgt20592_2009,
        "HG/T 20592-2009",
        FlangeType::PlateWeld,
        16.0,
        100,
        "20#",
    );
    let mut st = SpecFormState::new(&g_20592);
    st.values.set_text("flange_type", "PL");
    st.touched.insert("flange_type".to_string());
    st.values.set_text("facing", "MFM");
    st.touched.insert("facing".to_string());

    // 切换到 HG/T 20623A-2009（仅允许 WN / BL，不支持 PL，但允许 MFM 密封面）
    let g_20623a = nozzle_flange_field_spec_group(
        FlangeStandard::Hgt20623A_2009,
        "HG/T 20623A-2009",
        FlangeType::WeldNeck,
        150.0,
        700,
        "20#",
    );
    let res = apply_cascade_transaction_to_form(&mut st, &g_20623a);
    assert_eq!(
        st.text("flange_type"),
        Some("WN"),
        "非法型式 PL 应复位为 WN"
    );
    assert!(
        res.cleared_invalid_overrides
            .iter()
            .any(|(lbl, old)| lbl.contains("法兰型式") && old == "PL"),
        "应明确回报被清除的非法覆写: {:?}",
        res.cleared_invalid_overrides
    );
    assert_eq!(
        st.text("facing"),
        Some("MFM"),
        "仍合法的密封面覆写 MFM 应保留"
    );
    assert!(res.kept_valid_overrides.iter().any(|c| c == "facing"));
    Ok(())
}

/// GB/T 150 垫板材质下拉校验：空串（随主体）与标准牌号合法，任意自由输入牌号非法
#[test]
fn gb150_pad_material_validation_rejects_arbitrary_grade() {
    assert!(is_valid_gb150_pad_material(""));
    assert!(is_valid_gb150_pad_material("Q345R"));
    assert!(is_valid_gb150_pad_material("S30408"));
    assert!(!is_valid_gb150_pad_material("XYZ-999-FAKE"));
}

fn num_default(group: &FieldSpecGroup, code: &str) -> Option<f64> {
    group.spec(code).and_then(|f| match &f.default {
        FieldValue::Num(v) => Some(*v),
        _ => None,
    })
}
