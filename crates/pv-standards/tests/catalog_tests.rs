use pv_standards::*;

#[test]
fn test_total_flange_records_is_1866() {
    // JSON 必须完整解码，坏行不得把错误吞成空库。
    assert_eq!(StandardsCatalog::flange_data_status(), Ok(1866));
    assert_eq!(StandardsCatalog::raw_flange_count(), 1866);
}

#[test]
fn typed_flange_keys_keep_class_and_pn_distinct() -> Result<(), &'static str> {
    let class_150 = StandardsCatalog::find_flange_designated(
        FlangeStandard::Hgt20615_2009,
        FlangeType::WeldNeck,
        PressureDesignation::Class(150),
        100.0,
    )
    .ok_or("WN DN100 Class 150 must exist")?;
    let class_900 = StandardsCatalog::find_flange_designated(
        FlangeStandard::Hgt20615_2009,
        FlangeType::WeldNeck,
        PressureDesignation::Class(900),
        100.0,
    )
    .ok_or("WN DN100 Class 900 must exist")?;
    assert_eq!(class_150.flange_od, 230.0);
    assert_eq!(class_900.flange_od, 290.0);
    assert_eq!(
        PressureDesignation::for_standard(FlangeStandard::Hgt20615_2009, 150.0),
        Some(PressureDesignation::Class(150))
    );
    assert_eq!(
        PressureDesignation::for_standard(FlangeStandard::Hgt20592_2009, 2.5),
        Some(PressureDesignation::Pn(250))
    );
    assert!(FlangeStandard::from_standard_name("未识别标准", false).is_none());
    assert!(FlangeType::from_code("未识别型式").is_none());
    let pn_25 = StandardsCatalog::find_flange(
        FlangeStandard::Hgt20592_2009,
        FlangeType::PlateWeld,
        2.5,
        150.0,
    )
    .ok_or("PL DN150 PN2.5 must exist")?;
    assert_eq!(pn_25.pressure_str, "PN2.5");
    assert!(
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::PlateWeld,
            3.0,
            150.0,
        )
        .is_none()
    );
    Ok(())
}

#[test]
fn flange_records_satisfy_required_geometry_invariants() -> Result<(), String> {
    let (records, count) = flange::load_all_flanges_with_count()?;
    assert_eq!(count, 1866);
    assert_eq!(records.len(), count, "重复主键不得静默覆盖记录");
    for record in records.values() {
        assert!(record.flange_od > record.bolt_circle);
        assert!(record.bolt_circle > 0.0);
        assert!(record.bolt_hole_dia > 0.0);
        assert!(record.flange_thickness > 0.0);
        assert!(record.bolt_count > 0);
        assert!(record.total_height.is_none_or(|height| height > 0.0));
    }
    Ok(())
}

#[test]
fn test_20592_full_9_categories_coverage() {
    // 覆盖欧标全部 9 大类法兰
    assert!(
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::WeldNeck,
            16.0,
            100.0
        )
        .is_some()
    );
    assert!(
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::SlipOn,
            16.0,
            100.0
        )
        .is_some()
    );
    assert!(
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::PlateWeld,
            10.0,
            100.0
        )
        .is_some()
    );
    assert!(
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::Blind,
            16.0,
            100.0
        )
        .is_some()
    );
    assert!(
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::Integral,
            25.0,
            100.0
        )
        .is_some()
    );
    assert!(
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::SocketWeld,
            40.0,
            50.0
        )
        .is_some()
    );
    assert!(
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::Threaded,
            16.0,
            50.0
        )
        .is_some()
    );
    assert!(
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::LooseRingWelded,
            16.0,
            100.0
        )
        .is_some()
    );
    assert!(
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::LooseRingFlat,
            10.0,
            100.0
        )
        .is_some()
    );
}

#[test]
fn test_20615_classes_and_lwn_distinction() -> Result<(), &'static str> {
    // 验证美标 Class 150~2500 与 LWN 高颈差异
    let wn = StandardsCatalog::find_flange_20615_wn(150, 15.0).ok_or("WN Class 150 DN15 exists")?;
    let lwn =
        StandardsCatalog::find_flange_20615_lwn(150, 15.0).ok_or("LWN Class 150 DN15 exists")?;

    assert_eq!(wn.flange_od, lwn.flange_od);
    assert_eq!(wn.bolt_count, lwn.bolt_count);
    assert_eq!(wn.total_height, Some(46.0));
    assert_eq!(lwn.total_height, Some(229.0));
    assert!(
        lwn.total_height > wn.total_height,
        "LWN 总高度必须显著高于普通 WN 法兰"
    );
    let lwn_mass = lwn.mass_kg.ok_or("LWN mass_kg exists")?;
    let wn_mass = wn.mass_kg.ok_or("WN mass_kg exists")?;
    assert!(lwn_mass > wn_mass);
    Ok(())
}

#[test]
fn test_20615_bl_alias_and_nps_resolution() -> Result<(), &'static str> {
    // 验证美标 BL 盲板压力别名与 NPS 查表
    let bl = StandardsCatalog::find_flange(
        FlangeStandard::Hgt20615_2009,
        FlangeType::Blind,
        300.0,
        100.0,
    )
    .ok_or("BL DN100 Class 300 must resolve correctly")?;
    assert_eq!(bl.bolt_count, 8);
    assert_eq!(bl.nps_inch, Some(4.0));
    assert!(bl.flange_thickness > 0.0);
    Ok(())
}

#[test]
fn test_20623_large_diameter_series_a_b() -> Result<(), &'static str> {
    // 验证大口径 A/B 系列 WN 与 BL
    let flg_a = StandardsCatalog::find_flange_20623_large("A", "WN", 150, 1000.0)
        .ok_or("20623A DN1000 exists")?;
    let flg_b = StandardsCatalog::find_flange_20623_large("B", "WN", 150, 1000.0)
        .ok_or("20623B DN1000 exists")?;
    assert_eq!(flg_a.dn_mm, 1000.0);
    assert_eq!(flg_b.dn_mm, 1000.0);
    assert_eq!(flg_a.rf_height, Some(2.0)); // Class 150 突面高度 2mm
    assert_eq!(flg_a.bolt_count, 36);
    assert!(
        flg_a.flange_od > flg_b.flange_od,
        "A 系列法兰外径通常大于紧凑型 B 系列"
    );

    let flg_a_600 = StandardsCatalog::find_flange_20623_large("A", "WN", 600, 1000.0)
        .ok_or("20623A WN Class 600 exists")?;
    assert_eq!(flg_a_600.rf_height, None); // 原表该字段为空，保留缺失状态

    let flg_b_600_800 = StandardsCatalog::find_flange_20623_large("B", "WN", 600, 800.0)
        .ok_or("20623B WN Class 600 DN800 exists")?;
    assert_eq!(flg_b_600_800.bolt_circle, 984.2);
    assert!(flg_b_600_800.flange_od > flg_b_600_800.bolt_circle);

    let flg_b_bl = StandardsCatalog::find_flange_20623_large("B", "BL", 300, 750.0)
        .ok_or("20623B BL DN750 exists")?;
    assert!(
        flg_b_bl.mass_kg.is_some(),
        "20623B BL 质量kg 别名必须正确解析"
    );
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

    assert_eq!(
        HeadStandardType::from_code("EHB"),
        Some(HeadStandardType::EHB)
    );
    assert_eq!(
        HeadStandardType::EHB.diameter_basis(),
        HeadDiameterBasis::Outer
    );
    assert_eq!(
        HeadStandardType::THB.diameter_basis(),
        HeadDiameterBasis::Outer
    );
    assert_eq!(
        HeadStandardType::EHA.diameter_basis(),
        HeadDiameterBasis::Inner
    );
    assert!(StandardsCatalog::find_head_by_type(HeadStandardType::EHB, 1000).is_none());
    assert!(StandardsCatalog::find_head_by_type(HeadStandardType::THB, 1000).is_none());
    let eha_by_type = StandardsCatalog::find_head_by_type(HeadStandardType::EHA, 1000)
        .ok_or("strong type query must find EHA")?;
    assert_eq!(eha_by_type.head_type, HeadStandardType::EHA);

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

    if SADDLE_TRANSCRIPTION_REVIEWED {
        let s_bii_2800 = StandardsCatalog::find_saddle("BII", 150, 2800)
            .ok_or("signed-off BII DN2800 should be available")?;
        assert_eq!(s_bii_2800.allowable_load_kn, 2015.0);
        assert_eq!(s_bii_2800.weight_kg, 723.0);
    } else {
        assert!(StandardsCatalog::find_saddle("BII", 150, 2800).is_none());
    }
    assert!(StandardsCatalog::find_saddle("BI", 120, 2100).is_none());
    Ok(())
}

#[test]
fn test_20592_pipe_od_b_series() -> Result<(), &'static str> {
    let wn100 =
        StandardsCatalog::find_flange_20592_wn(16.0, 100.0).ok_or("WN DN100 PN16 exists")?;
    assert_eq!(wn100.pipe_od, Some(114.3));
    assert_eq!(wn100.pipe_od_b, Some(108.0));
    assert_eq!(wn100.pipe_od_b(), Some(108.0));

    let wn50 = StandardsCatalog::find_flange_20592_wn(16.0, 50.0).ok_or("WN DN50 PN16 exists")?;
    assert_eq!(wn50.pipe_od, Some(60.3));
    assert_eq!(wn50.pipe_od_b, Some(57.0));

    let bl100 = StandardsCatalog::find_flange(
        FlangeStandard::Hgt20592_2009,
        FlangeType::Blind,
        16.0,
        100.0,
    )
    .ok_or("BL DN100 PN16 exists")?;
    assert_eq!(bl100.pipe_od_b, None);
    Ok(())
}

#[test]
fn test_vessel_flanges_47021_to_47023() -> Result<(), &'static str> {
    if !VESSEL_FLANGE_TRANSCRIPTION_REVIEWED {
        assert!(StandardsCatalog::list_vessel_flanges().is_empty());
        assert!(
            StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeAFlatWeld, 16, 500)
                .is_none()
        );
        return Ok(());
    }
    assert!(StandardsCatalog::list_vessel_flanges().len() >= 100);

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

    // 验证扩容后的 DN300/DN2000 与 PN25/PN40 规格
    let a300 = StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeAFlatWeld, 6, 300)
        .ok_or("NB/T 47021 A-DN300-6 exists")?;
    assert_eq!(a300.flange_od, 420.0);
    let b2000 = StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeBFlatWeld, 16, 2000)
        .ok_or("NB/T 47022 B-DN2000-16 exists")?;
    assert_eq!(b2000.bolt_count, 48);
    let wn800_40 = StandardsCatalog::find_vessel_flange(VesselFlangeType::LongWeldNeck, 40, 800)
        .ok_or("NB/T 47023 WN-DN800-40 exists")?;
    assert_eq!(wn800_40.thickness_c, 112.0);

    // PN2.5 按 0.1 bar 整数刻度表示为 25，PN3 查询不得别名到 PN2.5
    let a500_pn25_raw =
        StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeAFlatWeld, 2, 500)
            .ok_or("NB/T 47021 A-DN500-2.5 via pn_bar=2 exists")?;
    let a500_pn25_round =
        StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeAFlatWeld, 25, 500)
            .ok_or("NB/T 47021 A-DN500-2.5 via pn_bar=25 exists")?;
    assert_eq!(a500_pn25_raw.spec_key, "A-DN500-2.5");
    assert_eq!(a500_pn25_raw, a500_pn25_round);
    assert!(
        StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeAFlatWeld, 30, 500).is_none()
    );
    assert_eq!(a500_pn25_raw.pn_label(), "PN2.5");
    assert_eq!(a500_pn25_raw.to_flange_spec().nominal_pressure, "PN2.5");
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
    assert!(!p.todo_fields.is_empty());
}

#[test]
fn test_hgt21543_and_platform_catalog_lookup() -> Result<(), &'static str> {
    let all = StandardsCatalog::list_platform_standards();
    assert!(all.len() >= 2, "平台标准库不应仅含单一条目");

    let hg = StandardsCatalog::find_platform_standard("HG/T 21543-2009")
        .ok_or("HG/T 21543-2009 should be found")?;
    assert_eq!(hg.standard, "HG/T 21543-2009");
    assert_eq!(hg.ladder.width, 450.0);
    assert_eq!(hg.lug_center.pad_diameter, 230.0);
    assert_eq!(hg.gate.height, 700.0);
    assert_eq!(hg.platform.max_bracket_chord_mm, Some(1600.0));
    assert!(
        hg.platform.supported_widths.contains(&900.0),
        "应包含常规 900mm 平台宽度"
    );
    assert!(
        !hg.todo_fields.is_empty(),
        "未持有原册逐页核定处须在 todoFields 诚实留痕"
    );

    let sei = StandardsCatalog::find_platform_standard("D-CV510901C-2024")
        .ok_or("D-CV510901C-2024 should be found")?;
    assert_eq!(sei.standard, "D-CV510901C-2024");
    assert_eq!(sei.ladder.width, 500.0);

    assert!(StandardsCatalog::find_platform_standard("GB 4053.1-2009").is_none());
    Ok(())
}

#[test]
fn test_forging_04_1484() -> Result<(), &'static str> {
    // 验证 04-1484 锻件接管
    let forg_100 =
        StandardsCatalog::find_forging_04_1484(100, 300).ok_or("Forging DN100 Class 300 exists")?;
    assert_eq!(forg_100.small_end_od, 114.3);
    assert_eq!(forg_100.large_end_od, 181.5);
    assert_eq!(forg_100.h_total, 300.0);
    assert_eq!(forg_100.taper_angle_deg, 45.0);

    let forg_600 =
        StandardsCatalog::find_forging_04_1484(600, 300).ok_or("Forging DN600 Class 300 exists")?;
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
    assert!(
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::WeldNeck,
            f64::NAN,
            100.0
        )
        .is_none()
    );
    assert!(
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::WeldNeck,
            16.0,
            f64::INFINITY
        )
        .is_none()
    );
    assert!(
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::WeldNeck,
            f64::NEG_INFINITY,
            f64::NAN
        )
        .is_none()
    );
}

#[test]
fn test_to_flange_spec_compatibility() -> Result<(), &'static str> {
    let rec =
        StandardsCatalog::find_flange_20592_wn(16.0, 100.0).ok_or("20592 WN DN100 PN16 exists")?;
    let spec = rec.to_flange_spec();
    assert_eq!(spec.outer_diameter, rec.flange_od);
    assert_eq!(spec.bolt_count, rec.bolt_count);
    assert_eq!(spec.facing, "RF");

    // 验证向后兼容的 FlangeCatalog 门面
    let rec2 =
        FlangeCatalog::find_20592_wn(16.0, 100.0).ok_or("FlangeCatalog WN DN100 PN16 exists")?;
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
        assert!(
            !c.full_title.trim().is_empty(),
            "标准全称不能为空: {}",
            c.code_with_year
        );
        let full = c.display_full();
        assert!(full.contains('《') && full.contains('》'));
    }

    // 验证全部新增国标/行标原表查表 API
    let hha = StandardsCatalog::find_head_hha(1600).ok_or("HHA DN1600 exists")?;
    assert!(hha.full_standard().contains("GB/T 25198-2023"));
    let sdh = StandardsCatalog::find_head_sdh(1600).ok_or("SDH DN1600 exists")?;
    assert!(sdh.full_standard().contains("《压力容器封头》"));

    let leg = StandardsCatalog::find_leg_support("B", 140.0)
        .ok_or("NB/T 47065.2 pipe-leg record exists")?;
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

#[test]
fn test_expanded_standard_parts_catalog_modules() -> Result<(), &'static str> {
    // 1. 管件全系列（GB/T 12459-2025 / GB/T 14383-2021）
    let e45 = StandardsCatalog::find_elbow_45(100).ok_or("45deg elbow DN100")?;
    assert!(e45.center_to_end_b_mm > 50.0);
    let tee = StandardsCatalog::find_tee(150, 100).ok_or("reducing tee 150x100")?;
    assert_eq!(tee.run_dn_mm, 150);
    assert_eq!(tee.branch_dn_mm, 100);
    let red = StandardsCatalog::find_reducer(200, 150).ok_or("reducer 200x150")?;
    assert!(red.length_h_mm > 100.0);
    let cap = StandardsCatalog::find_pipe_cap(150).ok_or("pipe cap DN150")?;
    assert!(cap.length_e_mm > 80.0);
    let hc = StandardsCatalog::find_forged_fitting(ForgedFittingKind::HalfCoupling, 25, 3000)
        .ok_or("half coupling DN25 Class3000")?;
    assert_eq!(hc.dn_mm, 25);
    assert!(
        StandardsCatalog::find_forged_fitting(ForgedFittingKind::HalfCoupling, 25, 6000).is_none()
    );

    // 2. 紧固件与地脚螺栓（HG/T 20613 / 20634 / GB/T 6170 / GB/T 799，超表压力上限禁降级）
    let bset =
        StandardsCatalog::find_flange_bolt_set("PN", 16, 150).ok_or("bolt set PN16 DN150")?;
    assert_eq!(bset.bolt_count, 8);
    assert!(bset.total_weight_kg() > 0.0);
    assert!(StandardsCatalog::find_flange_bolt_set("PN", 160, 150).is_none());
    assert!(StandardsCatalog::find_flange_bolt_set("Class", 2500, 150).is_none());
    assert!(StandardsCatalog::find_sp_lug_detail(201.0).is_none());
    assert!(StandardsCatalog::find_sp_lug_detail(200.0).is_some());
    let nw = StandardsCatalog::find_hex_nut_washer(24).ok_or("nut/washer M24")?;
    assert_eq!(nw.thread_dia_mm, 24);
    let ab = StandardsCatalog::find_anchor_bolt("M30").ok_or("anchor bolt M30")?;
    assert_eq!(ab.dia_mm, 30);

    // 3. 热轧型钢与钢管（GB/T 706 / GB/T 11263 / GB/T 9948）
    let ch = StandardsCatalog::find_structural_section("[16a").ok_or("channel 16a")?;
    assert_eq!(ch.kind, StructuralSectionKind::Channel);
    let ang_spaced =
        StandardsCatalog::find_structural_section("L 50 × 5").ok_or("spaced angle L50x5")?;
    assert_eq!(ang_spaced.designation, "L50x5");
    let stiff =
        StandardsCatalog::select_stiffening_section_by_ix(StructuralSectionKind::EqualAngle, 50.0)
            .ok_or("angle stiffening ring")?;
    assert!(stiff.ix_cm4 >= 50.0);
    assert!(
        StandardsCatalog::select_stiffening_section_by_ix(
            StructuralSectionKind::EqualAngle,
            9999.0
        )
        .is_none()
    );
    let pipe_a =
        StandardsCatalog::find_steel_pipe(100, PipeSeries::SeriesA).ok_or("pipe DN100 A")?;
    assert_eq!(pipe_a.od_mm, 114.3);
    let pipe_b =
        StandardsCatalog::find_steel_pipe(100, PipeSeries::SeriesB).ok_or("pipe DN100 B")?;
    assert_eq!(pipe_b.od_mm, 108.0);
    assert_eq!(
        StandardsCatalog::lookup_pipe_od_by_series(65, PipeSeries::SeriesA),
        Some(76.1)
    );
    assert_eq!(
        StandardsCatalog::lookup_pipe_od_by_series(65, PipeSeries::SeriesB),
        Some(76.0)
    );
    assert_eq!(
        lookup_pipe_od_by_series(65, PipeSeries::SeriesA),
        Some(76.1),
        "自由函数应与 StandardsCatalog 共享唯一查表实现"
    );
    assert!(
        StandardsCatalog::find_steel_pipe(65, PipeSeries::SeriesB).is_none(),
        "无精确钢管记录时不得回退到相邻 DN"
    );
    assert!(
        StandardsCatalog::find_steel_pipe(500, PipeSeries::SeriesB).is_none(),
        "未收录大口径不得命中最近 DN"
    );

    // 4. 湖阳防腐衬里专用件
    let lf = StandardsCatalog::find_lining_flange_spec(150).ok_or("lining flange DN150")?;
    assert!(lf.bolt_length_extra_mm >= 10.0);
    // 中间口径 DN350 必须向上归入 DN450（ΔL=25mm），避免螺柱偏短
    let lf_350 =
        StandardsCatalog::find_lining_flange_spec(350).ok_or("lining flange DN350 upward")?;
    assert_eq!(lf_350.dn_mm, 450);
    assert_eq!(lf_350.bolt_length_extra_mm, 25.0);
    let lined_len = StandardsCatalog::calc_lined_bolt_length_mm(100.0, 150);
    assert!(lined_len > 100.0);
    let vent_ptfe = StandardsCatalog::find_vent_hole_boss("PTFE").ok_or("vent PTFE")?;
    assert!(vent_ptfe.vent_hole_allowed);
    let vent_gf = StandardsCatalog::find_vent_hole_boss("GLASS_FLAKE").ok_or("vent GLASS_FLAKE")?;
    assert!(!vent_gf.vent_hole_allowed);

    // 5. 液位计、安全泄放、呼吸阻火器、储罐附件（含超压禁静默降级至 PN16 回归断言）
    let lg = StandardsCatalog::find_level_gauge(true, 16, 1200.0).ok_or("magnetic level gauge")?;
    assert!(lg.center_distance_mm >= 1000.0);
    assert!(StandardsCatalog::find_level_gauge(true, 63, 1000.0).is_none());
    let sv = StandardsCatalog::find_safety_valve(50, 16).ok_or("safety valve DN50")?;
    assert_eq!(sv.inlet_dn_mm, 50);
    assert!(StandardsCatalog::find_safety_valve(50, 63).is_none());
    let rd = StandardsCatalog::find_rupture_disc(80, 16).ok_or("rupture disc DN80")?;
    assert_eq!(rd.dn_mm, 80);
    assert!(StandardsCatalog::find_rupture_disc(80, 63).is_none());
    let br = StandardsCatalog::find_breather_arrestor("BREATHER", 100).ok_or("breather DN100")?;
    assert_eq!(br.dn_mm, 100);
    let th = StandardsCatalog::find_tank_hatch("LIGHT_HATCH", 500).ok_or("light hatch DN500")?;
    assert_eq!(th.dn_mm, 500);

    // 6. 设备法兰专用垫片与小附件（NB/T 47024~47026 / HG/T 20583）
    let vg = StandardsCatalog::find_vessel_gasket(VesselGasketKind::SpiralWound, 1000, None)
        .ok_or("vessel spiral gasket DN1000")?;
    assert_eq!(vg.dn_mm, 1000);
    let acc = StandardsCatalog::find_small_accessory("GROUND_LUG").ok_or("ground lug")?;
    assert!(!acc.standard.is_empty());

    // 7. GB/T 9124 & SH/T 3406 法兰兼容映射
    let gb_flg = StandardsCatalog::find_flange_by_alias(
        FlangeStandardAlias::Gbt9124Part1Pn,
        FlangeType::WeldNeck,
        16.0,
        100.0,
    )
    .ok_or("GB/T 9124.1 WN PN16 DN100")?;
    assert_eq!(gb_flg.target_standard, "GB/T 9124.1-2019");
    assert_eq!(gb_flg.record.dn_mm, 100.0);

    let sh_flg = StandardsCatalog::find_flange_by_alias(
        FlangeStandardAlias::Sht3406Class,
        FlangeType::WeldNeck,
        150.0,
        100.0,
    )
    .ok_or("SH/T 3406 Class150 DN100")?;
    assert_eq!(sh_flg.target_standard, "SH/T 3406-2022");
    assert_eq!(sh_flg.record.bolt_count, 8);

    // 8. NB/T 11025-2022 附录 A 表 A.1 补强圈只含 DN50–600 的 16 档
    let pad150 = StandardsCatalog::find_reinforcing_pad(150).ok_or("pad DN150")?;
    assert_eq!(pad150.standard, "NB/T 11025-2022");
    assert_eq!(pad150.pad_od_mm, 300.0);
    assert_eq!(pad150.mass_for_thickness(6.0), Some(2.35));
    assert_eq!(
        StandardsCatalog::find_reinforcing_pad(175).map(|r| r.pad_od_mm),
        Some(350.0)
    );
    assert_eq!(
        StandardsCatalog::find_reinforcing_pad(225).map(|r| r.pad_od_mm),
        Some(440.0)
    );
    assert!(StandardsCatalog::find_reinforcing_pad(700).is_none());
    for dn in [50, 150, 200, 600] {
        assert!(StandardsCatalog::find_reinforcing_pad(dn).is_some());
    }

    // 9. 全压力级扩容验证：PN64 设备法兰单重、PN100/Class1500 螺栓、密封面螺柱修正、Class 缠绕/齿形/RTJ 垫片
    if VESSEL_FLANGE_TRANSCRIPTION_REVIEWED {
        let vf64 = StandardsCatalog::find_vessel_flange(VesselFlangeType::LongWeldNeck, 64, 1000)
            .ok_or("WN-DN1000-64")?;
        assert!(vf64.estimated_mass_kg() > 500.0);
    }
    let b1500 =
        StandardsCatalog::find_flange_bolt_set("Class", 1500, 150).ok_or("CL1500 DN150 bolt")?;
    assert_eq!(b1500.bolt_count, 12);
    assert!(b1500.stud_length_for_facing("RJ") > b1500.stud_length_mm);
    let cs = StandardsCatalog::find_class_spiral_gasket(300, 150).ok_or("CL300 spiral gasket")?;
    assert_eq!(cs.standard, "HG/T 20631-2009");
    assert!(StandardsCatalog::find_class_spiral_gasket(900, 150).is_none());
    let kp = StandardsCatalog::find_kammprofile_gasket(200).ok_or("kammprofile DN200")?;
    assert_eq!(kp.standard, "HG/T 20611-2009");
    let rtj = StandardsCatalog::find_ring_joint_gasket("R37").ok_or("RTJ R37")?;
    assert_eq!(rtj.dn_mm, 100);
    Ok(())
}

#[test]
fn test_vcad_pdf_synced_groove_fastener_support_and_lug_tables() -> Result<(), &'static str> {
    // 1. GB/T 985.1 / 985.2 焊缝坡口原表查询（验证 beta -> 2*beta 角度转换）
    let rec_v =
        StandardsCatalog::find_gb985_groove_record(Some("GB/T 985.1-2008"), "SingleV", 20.0)
            .ok_or("GB/T 985.1 SingleV 20mm exists")?;
    assert_eq!(rec_v.mapped_groove_type, "SingleV");
    assert_eq!(rec_v.total_groove_angle_deg(), 60.0);
    let rec_u =
        StandardsCatalog::recommend_gb985_geometry(Some("GB/T 985.1-2008"), "DoubleU", 36.0)
            .ok_or("GB/T 985.1 DoubleU 36mm exists")?;
    assert_eq!(rec_u.total_groove_angle_deg, 20.0);
    assert!(
        StandardsCatalog::recommend_gb985_geometry(Some("GB/T 985.1-2008"), "DoubleU", 2.0)
            .is_none()
    );

    // 2. HG/T 20613-2009 螺柱标准长度系列向上查表圆整（含 280->290->300 跨步验证）
    assert_eq!(
        StandardsCatalog::round_hgt20613_stud_length_mm(122.0),
        Some(125.0)
    );
    assert_eq!(
        StandardsCatalog::round_hgt20613_stud_length_mm(282.0),
        Some(290.0)
    );
    assert_eq!(
        StandardsCatalog::round_hgt20613_stud_length_mm(295.0),
        Some(300.0)
    );
    assert!(StandardsCatalog::round_hgt20613_stud_length_mm(305.0).is_none());

    // 3. NB/T 47065.2-2018 腿式支座细部表与去经验公式对齐验证
    let leg_b3 = StandardsCatalog::find_leg_support("B", 140.0).ok_or("leg Φ140 exists")?;
    let (_pt, (pad_w, pad_h), _cap, (base_b, base_t), db) = leg_b3.detail_plate_dims();
    assert_eq!(
        (pad_w, pad_h, base_b, base_t, db),
        (200.0, 210.0, 200.0, 30.0, 26.0)
    );
    let leg_detail = StandardsCatalog::find_leg_support_detail("B", 1400).ok_or("leg B DN1400")?;
    assert_eq!(leg_detail.pad_width_mm, 200.0);
    assert_eq!(leg_detail.pad_length_mm, 210.0);

    // 4. NB/T 47065.3-2018 耳式支座全 24 档与 detail_dims 官方查表验证
    let ear_a1 = StandardsCatalog::find_ear_lug_detail_by_code("A1").ok_or("ear A1")?;
    assert_eq!(
        (ear_a1.allow_load_i_kn, ear_a1.base_l1_mm, ear_a1.mass_kg),
        (12.0, 100.0, 1.7)
    );
    let ear_c8 = StandardsCatalog::find_ear_lug_support(280.0).ok_or("ear >= 280kN")?;
    assert_eq!(ear_c8.model_code, "C8");
    let (_, d1, d2, (pb3, pl3, pd3), pitch) = ear_c8.detail_dims();
    assert_eq!(
        (d1, d2, pb3, pl3, pd3, pitch),
        (30.0, 18.0, 650.0, 750.0, 16.0, 280.0)
    );
    assert!(StandardsCatalog::find_ear_lug_support(350.0).is_none());

    // 5. HG/T 21574-2018 AX / TP / HP / AP 吊耳细部表及主表对齐验证
    let ax1 = StandardsCatalog::find_ax_lug_detail(10.0).ok_or("AXA-1")?;
    assert_eq!(
        (ax1.code, ax1.shaft_od_d0_mm, ax1.pad_od_d1_mm),
        ("AXA-1", 159.0, 310.0)
    );
    let ax_top = StandardsCatalog::find_ax_lug_detail(300.0).ok_or("AXC-12")?;
    assert_eq!(ax_top.code, "AXC-12");
    assert!(StandardsCatalog::find_ax_lug_detail(350.0).is_none());

    let tp7 = StandardsCatalog::find_tp_lug_detail(15.0).ok_or("TP-6/7")?;
    assert!(tp7.plate_s_mm >= 42.0);
    assert!(StandardsCatalog::find_tp_lug_detail(20.0).is_none());

    let hp4 = StandardsCatalog::find_hp_lug_detail(12.5).ok_or("HP-4")?;
    assert_eq!(
        (hp4.code, hp4.pad_len_mm, hp4.ref_mass_kg),
        ("HP-4", 440.0, 20.4)
    );

    let ap10 = StandardsCatalog::find_ap_lug_detail(300.0).ok_or("APB-10")?;
    assert_eq!(
        (ap10.code, ap10.plate_s_mm, ap10.mass_kg),
        ("APB-10", 120.0, 239.0)
    );
    assert!(StandardsCatalog::find_lifting_lug("AP", 150.0).is_some());
    assert!(StandardsCatalog::find_lifting_lug("HP", 10.0).is_some());
    Ok(())
}
