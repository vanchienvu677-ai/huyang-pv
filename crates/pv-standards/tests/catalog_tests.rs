use pv_standards::*;

#[test]
fn test_total_flange_records_is_1866() {
    // 验证 4 大法兰标准库资产全量 1,866 条记录 100% 被反序列化加载
    assert_eq!(StandardsCatalog::raw_flange_count(), 1866);
}

#[test]
fn test_20592_full_9_categories_coverage() {
    // 覆盖欧标全部 9 大类法兰
    assert!(StandardsCatalog::find_flange(FlangeStandard::Hgt20592_2009, FlangeType::WeldNeck, 16.0, 100.0).is_some());
    assert!(StandardsCatalog::find_flange(FlangeStandard::Hgt20592_2009, FlangeType::SlipOn, 16.0, 100.0).is_some());
    assert!(StandardsCatalog::find_flange(FlangeStandard::Hgt20592_2009, FlangeType::PlateWeld, 10.0, 100.0).is_some());
    assert!(StandardsCatalog::find_flange(FlangeStandard::Hgt20592_2009, FlangeType::Blind, 16.0, 100.0).is_some());
    assert!(StandardsCatalog::find_flange(FlangeStandard::Hgt20592_2009, FlangeType::Integral, 25.0, 100.0).is_some());
    assert!(StandardsCatalog::find_flange(FlangeStandard::Hgt20592_2009, FlangeType::SocketWeld, 40.0, 50.0).is_some());
    assert!(StandardsCatalog::find_flange(FlangeStandard::Hgt20592_2009, FlangeType::Threaded, 16.0, 50.0).is_some());
    assert!(StandardsCatalog::find_flange(FlangeStandard::Hgt20592_2009, FlangeType::LooseRingWelded, 16.0, 100.0).is_some());
    assert!(StandardsCatalog::find_flange(FlangeStandard::Hgt20592_2009, FlangeType::LooseRingFlat, 10.0, 100.0).is_some());
}

#[test]
fn test_20615_classes_and_lwn_distinction() -> Result<(), &'static str> {
    // 验证美标 Class 150~2500 与 LWN 高颈差异
    let wn = StandardsCatalog::find_flange_20615_wn(150, 15.0).ok_or("WN Class 150 DN15 exists")?;
    let lwn = StandardsCatalog::find_flange_20615_lwn(150, 15.0).ok_or("LWN Class 150 DN15 exists")?;

    assert_eq!(wn.flange_od, lwn.flange_od);
    assert_eq!(wn.bolt_count, lwn.bolt_count);
    assert_eq!(wn.total_height, 46.0);
    assert_eq!(lwn.total_height, 229.0);
    assert!(lwn.total_height > wn.total_height, "LWN 总高度必须显著高于普通 WN 法兰");
    let lwn_mass = lwn.mass_kg.ok_or("LWN mass_kg exists")?;
    let wn_mass = wn.mass_kg.ok_or("WN mass_kg exists")?;
    assert!(lwn_mass > wn_mass);
    Ok(())
}

#[test]
fn test_20615_bl_alias_and_nps_resolution() -> Result<(), &'static str> {
    // 验证美标 BL 盲板压力别名与 NPS 查表
    let bl = StandardsCatalog::find_flange(FlangeStandard::Hgt20615_2009, FlangeType::Blind, 300.0, 100.0)
        .ok_or("BL DN100 Class 300 must resolve correctly")?;
    assert_eq!(bl.bolt_count, 8);
    assert_eq!(bl.nps_inch, Some(4.0));
    assert!(bl.flange_thickness > 0.0);
    Ok(())
}

#[test]
fn test_20623_large_diameter_series_a_b() -> Result<(), &'static str> {
    // 验证大口径 A/B 系列 WN 与 BL
    let flg_a = StandardsCatalog::find_flange_20623_large("A", "WN", 150, 1000.0).ok_or("20623A DN1000 exists")?;
    let flg_b = StandardsCatalog::find_flange_20623_large("B", "WN", 150, 1000.0).ok_or("20623B DN1000 exists")?;
    assert_eq!(flg_a.dn_mm, 1000.0);
    assert_eq!(flg_b.dn_mm, 1000.0);
    assert_eq!(flg_a.rf_height, Some(2.0)); // Class 150 突面高度 2mm
    assert_eq!(flg_a.bolt_count, 36);
    assert!(flg_a.flange_od > flg_b.flange_od, "A 系列法兰外径通常大于紧凑型 B 系列");

    let flg_a_600 = StandardsCatalog::find_flange_20623_large("A", "WN", 600, 1000.0).ok_or("20623A WN Class 600 exists")?;
    assert_eq!(flg_a_600.rf_height, Some(7.0)); // Class 600 突面高度 7mm

    let flg_b_bl = StandardsCatalog::find_flange_20623_large("B", "BL", 300, 750.0).ok_or("20623B BL DN750 exists")?;
    assert!(flg_b_bl.mass_kg.is_some(), "20623B BL 质量kg 别名必须正确解析");
    Ok(())
}

#[test]
fn test_head_eha_and_tha_specs() -> Result<(), &'static str> {
    // 验证封头规格与直边分界点
    let eha_2000 = StandardsCatalog::find_head_eha(2000).ok_or("EHA DN2000 exists")?;
    assert_eq!(eha_2000.straight_flange_h, 25.0);
    assert_eq!(eha_2000.inner_depth_hi, 500.0);
    assert_eq!(eha_2000.blank_diameter_d0, 2470.0);

    let eha_2200 = StandardsCatalog::find_head_eha(2200).ok_or("EHA DN2200 exists")?;
    assert_eq!(eha_2200.straight_flange_h, 40.0);
    assert_eq!(eha_2200.inner_depth_hi, 550.0);

    // 验证 EHA DN1000 表面积 (1.084 * 1.0^2 + pi * 1.0 * 0.025 ≈ 1.163 m2)
    let eha_1000 = StandardsCatalog::find_head_eha(1000).ok_or("EHA DN1000 exists")?;
    assert!(eha_1000.internal_surface_area_m2 > 1.15 && eha_1000.internal_surface_area_m2 < 1.18);

    let tha_1000 = StandardsCatalog::find_head_tha(1000).ok_or("THA DN1000 exists")?;
    assert_eq!(tha_1000.straight_flange_h, 25.0);
    // 碟形封头理论内深 (1 - sqrt(0.65)) * 1000 ≈ 193.77 mm
    assert!(tha_1000.inner_depth_hi > 193.0 && tha_1000.inner_depth_hi < 195.0);
    assert!(tha_1000.internal_volume_m3 > 0.0);
    // 碟形封头理论表面积 (0.925 * 1.0^2 + pi * 1.0 * 0.025 ≈ 1.004 m2)
    assert!(tha_1000.internal_surface_area_m2 > 0.99 && tha_1000.internal_surface_area_m2 < 1.02);

    // 验证理论重量计算 (12mm 碳钢理论重量：4.493 m2 * 0.012 m * 7850 kg/m3 ≈ 423.2 kg)
    let wt = eha_2000.theoretical_weight_kg(12.0, 7850.0);
    assert!(wt > 400.0 && wt < 450.0);
    Ok(())
}

#[test]
fn test_saddle_bi_and_bii_specs() -> Result<(), &'static str> {
    // 验证 NB/T 47065.1-2018 官方原表数据：A (表2) / BI (表6~9) / BII (表11~12)
    let s_a = StandardsCatalog::find_saddle("A", 120, 1000).ok_or("A DN1000 exists")?;
    assert_eq!(s_a.axis_height_h, 200.0);
    assert_eq!(s_a.base_plate_len_b1, 170.0);
    assert_eq!(s_a.base_plate_width_b2, 760.0);
    assert_eq!(s_a.allowable_load_kn, 158.0);
    assert_eq!(s_a.weight_kg, 48.0);

    let s_bi_300 = StandardsCatalog::find_saddle("BI", 120, 300).ok_or("BI DN300 exists")?;
    assert_eq!(s_bi_300.allowable_load_kn, 72.0);
    assert_eq!(s_bi_300.weight_kg, 11.0);

    let s_bi = StandardsCatalog::find_saddle("BI", 120, 1000).ok_or("BI DN1000 exists")?;
    assert_eq!(s_bi.axis_height_h, 200.0);
    assert_eq!(s_bi.base_plate_len_b1, 170.0);
    assert_eq!(s_bi.base_plate_width_b2, 760.0);
    assert_eq!(s_bi.bolt_spec, "M24");
    assert_eq!(s_bi.allowable_load_kn, 327.0);
    assert_eq!(s_bi.weight_kg, 77.0);

    let s_bii = StandardsCatalog::find_saddle("BII", 150, 1000).ok_or("BII DN1000 exists")?;
    assert_eq!(s_bii.axis_height_h, 200.0);
    assert_eq!(s_bii.base_plate_width_b2, 940.0);
    assert_eq!(s_bii.wrap_angle_deg, 150.0);
    assert_eq!(s_bii.bolt_spec, "M24");
    assert_eq!(s_bii.allowable_load_kn, 340.0);
    assert_eq!(s_bii.weight_kg, 89.0);
    assert!(s_bii.allowable_load_kn > s_bi.allowable_load_kn);

    let s_bii_2800 = StandardsCatalog::find_saddle("BII", 150, 2800).ok_or("BII DN2800 exists")?;
    assert_eq!(s_bii_2800.allowable_load_kn, 2015.0);
    assert_eq!(s_bii_2800.weight_kg, 723.0);
    Ok(())
}

#[test]
fn test_20592_pipe_od_b_series() -> Result<(), &'static str> {
    let wn100 = StandardsCatalog::find_flange_20592_wn(16.0, 100.0).ok_or("WN DN100 PN16 exists")?;
    assert_eq!(wn100.pipe_od, 114.3);
    assert_eq!(wn100.pipe_od_b, Some(108.0));
    assert_eq!(wn100.pipe_od_b(), Some(108.0));

    let wn50 = StandardsCatalog::find_flange_20592_wn(16.0, 50.0).ok_or("WN DN50 PN16 exists")?;
    assert_eq!(wn50.pipe_od, 60.3);
    assert_eq!(wn50.pipe_od_b, Some(57.0));

    let bl100 = StandardsCatalog::find_flange(FlangeStandard::Hgt20592_2009, FlangeType::Blind, 16.0, 100.0)
        .ok_or("BL DN100 PN16 exists")?;
    assert_eq!(bl100.pipe_od_b, None);
    Ok(())
}

#[test]
fn test_vessel_flanges_47021_to_47023() -> Result<(), &'static str> {
    assert_eq!(StandardsCatalog::list_vessel_flanges().len(), 10);

    let a500 = StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeAFlatWeld, 16, 500)
        .ok_or("NB/T 47021 A-DN500-16 exists")?;
    assert_eq!(a500.flange_od, 675.0);
    assert_eq!(a500.bolt_count, 20);
    assert_eq!(a500.to_flange_spec().flange_type, "A");

    let b800 = StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeBFlatWeld, 16, 800)
        .ok_or("NB/T 47022 B-DN800-16 exists")?;
    assert_eq!(b800.flange_od, 1025.0);
    assert_eq!(b800.total_height_h, 95.0);

    let wn1000 = StandardsCatalog::find_vessel_flange(VesselFlangeType::LongWeldNeck, 16, 1000)
        .ok_or("NB/T 47023 WN-DN1000-16 exists")?;
    assert_eq!(wn1000.flange_od, 1270.0);
    assert_eq!(wn1000.thickness_c, 94.0);
    assert_eq!(wn1000.bolt_count, 28);
    Ok(())
}

#[test]
fn test_sei_platform_standards() {
    // 验证 SEI 平台标准图全部子构件及类型契约
    let p: &'static SeiPlatformStandard = StandardsCatalog::get_sei_platform_standards();
    assert_eq!(p.standard, "D-CV510901C-2024");
    assert_eq!(p.ladder.width, 500.0);
    assert_eq!(p.ladder.rail_depth, 100.0);
    assert_eq!(p.ladder.rail_thick, 10.0);
    assert_eq!(p.ladder.handrail_height, 1050.0);
    assert_eq!(p.cage.width, 500.0);
    assert_eq!(p.cage.depth, 700.0);
    assert_eq!(p.cage.hoop_spacing, 900.0);
    assert_eq!(p.lug_center.pad_diameter, 230.0);
    assert_eq!(p.lug_center.tube_diameter, 168.0);
    assert_eq!(p.bracket.plate_width, 110.0);
    assert_eq!(p.platform.tread_depth, 900.0);
    assert_eq!(p.platform.grating_bar_pitch, 30.0);
    assert_eq!(p.gate.height, 700.0);
}

#[test]
fn test_forging_04_1484() -> Result<(), &'static str> {
    // 验证 04-1484 锻件接管
    let forg_100 = StandardsCatalog::find_forging_04_1484(100, 300).ok_or("Forging DN100 Class 300 exists")?;
    assert_eq!(forg_100.small_end_od, 114.3);
    assert_eq!(forg_100.large_end_od, 181.5);
    assert_eq!(forg_100.h_total, 300.0);
    assert_eq!(forg_100.taper_angle_deg, 45.0);

    let forg_600 = StandardsCatalog::find_forging_04_1484(600, 300).ok_or("Forging DN600 Class 300 exists")?;
    assert_eq!(forg_600.small_end_od, 610.0);
    assert_eq!(forg_600.h_total, 300.0);
    Ok(())
}

#[test]
fn test_invalid_parameters_safety() {
    // 验证非标参数安全返回 None，无 panic
    assert!(StandardsCatalog::find_flange_20592_wn(999.0, 999.0).is_none());
    assert!(StandardsCatalog::find_flange_20615_wn(8888, 50.0).is_none());
    assert!(StandardsCatalog::find_head_eha(777).is_none());
    assert!(StandardsCatalog::find_head_tha(888).is_none());
    assert!(StandardsCatalog::find_saddle("UNKNOWN", 180, 500).is_none());
    assert!(StandardsCatalog::find_forging_04_1484(999, 999).is_none());

    // 验证浮点极值防御 (NaN, Infinity, -Infinity)
    assert!(StandardsCatalog::find_flange(FlangeStandard::Hgt20592_2009, FlangeType::WeldNeck, f64::NAN, 100.0).is_none());
    assert!(StandardsCatalog::find_flange(FlangeStandard::Hgt20592_2009, FlangeType::WeldNeck, 16.0, f64::INFINITY).is_none());
    assert!(StandardsCatalog::find_flange(FlangeStandard::Hgt20592_2009, FlangeType::WeldNeck, f64::NEG_INFINITY, f64::NAN).is_none());
}

#[test]
fn test_to_flange_spec_compatibility() -> Result<(), &'static str> {
    let rec = StandardsCatalog::find_flange_20592_wn(16.0, 100.0).ok_or("20592 WN DN100 PN16 exists")?;
    let spec = rec.to_flange_spec();
    assert_eq!(spec.outer_diameter, rec.flange_od);
    assert_eq!(spec.bolt_count, rec.bolt_count);
    assert_eq!(spec.facing, "RF");

    // 验证向后兼容的 FlangeCatalog 门面
    let rec2 = FlangeCatalog::find_20592_wn(16.0, 100.0).ok_or("FlangeCatalog WN DN100 PN16 exists")?;
    assert_eq!(rec2.flange_od, rec.flange_od);
    Ok(())
}

#[test]
fn test_o1_instant_response_performance_assertion() {
    // 预热 LazyLock 全局单例
    let _ = StandardsCatalog::find_flange_20592_wn(16.0, 100.0);

    // 性能断言：预热后 10,000 次 O(1) 查询必须在 10 毫秒内完成（平均单次 < 1 微秒）
    let start = std::time::Instant::now();
    for _ in 0..10_000 {
        let f = StandardsCatalog::find_flange_20592_wn(16.0, 100.0);
        assert!(f.is_some());
    }
    let elapsed = start.elapsed();
    assert!(
        elapsed.as_millis() < 10,
        "10,000 queries took {:?}, exceeding 10ms threshold!",
        elapsed
    );
}

#[test]
fn test_all_standard_citations_have_year_and_full_title() -> Result<(), &'static str> {
    let all = StandardsCatalog::all_standard_citations();
    assert!(all.len() >= 20);
    for c in all {
        assert!(
            c.code_with_year.contains("-19") || c.code_with_year.contains("-20"),
            "标准编号必须包含完整年号: {}",
            c.code_with_year
        );
        assert!(!c.full_title.trim().is_empty(), "标准全称不能为空: {}", c.code_with_year);
        let full = c.display_full();
        assert!(full.contains('《') && full.contains('》'));
    }

    // 验证全部新增国标/行标原表查表 API
    let hha = StandardsCatalog::find_head_hha(1600).ok_or("HHA DN1600 exists")?;
    assert!(hha.full_standard().contains("GB/T 25198-2023"));
    let sdh = StandardsCatalog::find_head_sdh(1600).ok_or("SDH DN1600 exists")?;
    assert!(sdh.full_standard().contains("《压力容器封头》"));

    let leg = StandardsCatalog::find_leg_support("A", 140.0).ok_or("NB/T 47065.2 leg exists")?;
    assert!(leg.full_standard().contains("NB/T 47065.2-2018"));
    let ear = StandardsCatalog::find_ear_lug_support(50.0).ok_or("NB/T 47065.3 ear exists")?;
    assert!(ear.full_standard().contains("NB/T 47065.3-2018"));
    let lug = StandardsCatalog::find_lifting_lug("AX", 15.0).ok_or("HG/T 21574 AX exists")?;
    assert!(lug.full_standard().contains("HG/T 21574-2018"));
    let sg = StandardsCatalog::find_sight_glass(true, 100, 16).ok_or("HG/T 21620 oblong exists")?;
    assert!(sg.full_standard().contains("HG/T 21620-1986"));
    let stud = StandardsCatalog::calc_nbt47027_stud(24.0, 50.0, 4.5, 0.0);
    assert!(stud.full_standard().contains("NB/T 47027-2012"));
    assert!(stud.standard_length_mm >= 165.0);
    let ej = StandardsCatalog::find_expansion_joint(1600).ok_or("GB/T 16749 DN1600 exists")?;
    assert!(ej.full_standard().contains("GB/T 16749-2018"));
    let dem = StandardsCatalog::find_demister("SP").ok_or("HG/T 21618 SP exists")?;
    assert!(dem.full_standard().contains("HG/T 21618-1998"));
    Ok(())
}
