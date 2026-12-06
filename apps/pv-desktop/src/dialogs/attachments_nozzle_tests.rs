use super::*;

#[test]
fn test_manhole_entry_opens_tab3() {
    // 1) 从 Ribbon/菜单点「法兰人孔」(is_manhole=true, 无外部种子) 必须直达 Tab 3（人孔/手孔）
    assert_eq!(
        initial_nozzle_dialog_tab(None, true),
        3,
        "法兰人孔入口必须直达页签 3（人孔/手孔）"
    );
    // 2) 普通工艺接管默认打开 Tab 0
    assert_eq!(initial_nozzle_dialog_tab(None, false), 0);
    // 3) 显式种子页签（如双击树构造子件跳转弯头/配对法兰盖）保留并限幅于 0..=3
    assert_eq!(initial_nozzle_dialog_tab(Some(2), true), 2);
    assert_eq!(initial_nozzle_dialog_tab(Some(9), false), 3);
    // 4) 校验 5 类 VCAD 内附件及多种弯头标准选项齐全
    assert_eq!(VCAD_NOZZLE_INTERNALS.len(), 5);
    assert!(ELBOW_STANDARD_OPTIONS.len() >= 3);
}

#[test]
fn test_nonstandard_elbow_and_flange_header_sync() {
    let std_el = pv_standards::find_elbow(100);
    let gb_conf = effective_elbow_conformance(std_el, "GB/T 12459-2017", false, 152.0);
    assert!(!gb_conf.is_non_standard());

    let ent_conf = effective_elbow_conformance(std_el, "企标衬氟/PO弯头", false, 152.0);
    assert!(ent_conf.is_non_standard());
    assert_eq!(ent_conf.format_standard_column(), "非标(按图)");

    let mut code = "HG/T 20592-2009".to_string();
    let mut flg_std = FlangeStandard::Hgt20592_2009;
    let mut flg_type = FlangeType::WeldNeck;
    let mut flg_type_raw = "WN".to_string();
    let mut pn = 0.0;
    sync_pipe_flange_standard_from_code(
        "HG/T 20615-2009",
        &mut code,
        &mut flg_std,
        &mut flg_type,
        &mut flg_type_raw,
        &mut pn,
        300,
    );
    assert_eq!(code, "HG/T 20615-2009");
    assert_eq!(flg_std, FlangeStandard::Hgt20615_2009);
    assert!(pn > 0.0);
}
