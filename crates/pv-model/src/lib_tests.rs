//! `lib` 单元测试（壁厚提取 / 覆盖持久化等模型级断言）

use super::*;

/// E1 前置：名义壁厚提取覆盖带壁厚构件；设备法兰总高为结构高度，不得当作壁厚
#[test]
fn nominal_thickness_mm_extracts_wall_and_rejects_flange_height() {
    assert_eq!(
        MainComponentKind::Cylinder {
            inner_diameter_mm: 1000.0,
            thickness_mm: 34.0,
            length_mm: 2000.0,
        }
        .nominal_thickness_mm(),
        Some(34.0)
    );
    assert_eq!(
        MainComponentKind::TankBottom {
            diameter_mm: 8500.0,
            plate_thickness_mm: 8.0,
            annular_ring_thickness_mm: 10.0,
            slope_ratio: 0.015,
        }
        .nominal_thickness_mm(),
        Some(8.0)
    );
    assert_eq!(
        MainComponentKind::EquipmentFlange {
            inner_diameter_mm: 1000.0,
            outer_diameter_mm: 1140.0,
            height_mm: 130.0,
            bolt_count: 36,
            facing: "RF".to_string(),
            pn_mpa: 1.6,
            flipped: false,
        }
        .nominal_thickness_mm(),
        None,
        "设备法兰总高为结构高度，不得误作壁厚参与查表"
    );
}

#[test]
fn backward_compatible_deserialization_handles_color_rgba_and_pending_stage() {
    let json_part = r#"{"color_rgba": [198, 206, 214, 255], "visible": true}"#;
    let vis: Result<PartVisual, _> = serde_json::from_str(json_part);
    assert!(vis.is_ok());
    if let Ok(v) = vis {
        assert_eq!(v.r, 198);
        assert_eq!(v.g, 206);
        assert_eq!(v.b, 214);
        assert_eq!(v.alpha, 255);
        assert!(v.visible);
    }
    let json_stage = r#""Pending""#;
    let st: Result<MfgStage, _> = serde_json::from_str(json_stage);
    assert!(st.is_ok());
    if let Ok(s) = st {
        assert_eq!(s, MfgStage::NotStarted);
    }
    let json_lining = r#"{"kind": "None", "thickness_mm": 0.0, "spark_test_kv": 0.0}"#;
    let lining: Result<LiningSpec, _> = serde_json::from_str(json_lining);
    assert!(lining.is_ok());
    if let Ok(l) = lining {
        assert!(!l.vent_hole);
        assert!(!l.extend_bolts);
    }
}

/// E2 垫片径向扩展落模型：serde 往返保留 radial_expand_mm，旧数据缺省为 0
#[test]
fn gasket_radial_expand_round_trips_and_defaults_to_zero() -> Result<(), String> {
    let gasket = MainComponentKind::Gasket {
        inner_diameter_mm: 1010.0,
        outer_diameter_mm: 1080.0,
        thickness_mm: 6.0,
        radial_expand_mm: 8.0,
    };
    let json = serde_json::to_string(&gasket).map_err(|_| "序列化失败".to_string())?;
    assert!(
        json.contains("radial_expand_mm"),
        "序列化应携带径向扩大: {json}"
    );
    let back: MainComponentKind =
        serde_json::from_str(&json).map_err(|e| format!("反序列化失败: {e}"))?;
    let MainComponentKind::Gasket {
        radial_expand_mm, ..
    } = back
    else {
        return Err("应为垫片构件".to_string());
    };
    assert!((radial_expand_mm - 8.0).abs() < 1e-9);

    // 旧版 JSON 无该字段 → serde(default) 回退 0.0，有效直径等于基准直径
    let legacy = r#"{"Gasket": {"inner_diameter_mm": 600.0, "outer_diameter_mm": 660.0, "thickness_mm": 3.0}}"#;
    let legacy_kind: MainComponentKind =
        serde_json::from_str(legacy).map_err(|e| format!("旧数据反序列化失败: {e}"))?;
    let MainComponentKind::Gasket {
        radial_expand_mm, ..
    } = legacy_kind
    else {
        return Err("旧数据应为垫片构件".to_string());
    };
    assert!(radial_expand_mm.abs() < 1e-9);
    let Some((eff_in, eff_out)) = legacy_kind.gasket_effective_diameters_mm() else {
        return Err("有效直径应为 Some".to_string());
    };
    assert!((eff_in - 600.0).abs() < 1e-9);
    assert!((eff_out - 660.0).abs() < 1e-9);
    Ok(())
}

#[test]
fn diameter_cascade_links_heads_flanges_and_nozzles() {
    let doc = presets::preset_v1101_vertical_ptfe_tank();
    let cyl = doc
        .assemblies
        .first()
        .and_then(|ap| {
            ap.main_chain
                .iter()
                .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
        })
        .map(|m| (m.id, m.kind.clone()));
    let Some((
        cyl_id,
        MainComponentKind::Cylinder {
            thickness_mm,
            length_mm,
            ..
        },
    )) = cyl
    else {
        return;
    };
    let new_cyl_kind = MainComponentKind::Cylinder {
        inner_diameter_mm: 1600.0,
        thickness_mm,
        length_mm,
    };
    let (main_updates, att_updates) = doc.plan_diameter_cascade(cyl_id, &new_cyl_kind);
    assert!(
        !main_updates.is_empty(),
        "筒体扩径后应联动同装配点内的同径封头/法兰"
    );
    for (_, _, _, k) in &main_updates {
        if let Some(d) = k.primary_inner_diameter_mm() {
            assert!((d - 1600.0).abs() < 1e-6);
        }
    }
    assert!(
        !att_updates.is_empty(),
        "筒体扩径后应补偿接管外伸/鞍座中心高等寄生附属件尺寸"
    );
}

#[test]
fn flippable_head_supports_elliptical_and_spherical_dished() {
    let sdh = MainComponentKind::SphericalDishedHead {
        head_kind: SphericalHeadKind::Torispherical,
        inner_diameter_mm: 1200.0,
        thickness_mm: 12.0,
        crown_radius_mm: 1080.0,
        knuckle_radius_mm: 120.0,
        straight_flange_mm: 40.0,
        flipped: false,
        standard: "GB/T 25198-2023".to_string(),
    };
    assert!(sdh.is_flippable_head());
    let flipped = sdh.with_flipped_head();
    assert!(matches!(
        flipped,
        Some(MainComponentKind::SphericalDishedHead { flipped: true, .. })
    ));
}

#[test]
fn tube_wall_thickness_effective_and_serde_default() {
    assert!((effective_tube_wall_thickness_mm(25.0, 0.0) - 2.0).abs() < 1e-9);
    assert!((effective_tube_wall_thickness_mm(14.0, 0.0) - 1.4).abs() < 1e-9);
    assert!((effective_tube_wall_thickness_mm(25.0, 3.0) - 3.0).abs() < 1e-9);
    assert!((effective_tube_wall_thickness_mm(25.0, 20.0) - 10.0).abs() < 1e-9);

    let legacy_json = r#"{"TubeBundle":{"tube_od_mm":25.0,"pitch_mm":32.0,"length_mm":4000.0,"outer_limit_dia_mm":900.0,"baffle_count":6,"axial_start_mm":0.0}}"#;
    let parsed: Result<AttachmentKind, _> = serde_json::from_str(legacy_json);
    assert!(parsed.is_ok());
    if let Ok(AttachmentKind::TubeBundle {
        tube_od_mm,
        tube_wall_thickness_mm,
        ..
    }) = parsed
    {
        assert_eq!(tube_wall_thickness_mm, 0.0);
        assert!(
            (effective_tube_wall_thickness_mm(tube_od_mm, tube_wall_thickness_mm) - 2.0).abs()
                < 1e-9
        );
    }
}

#[test]
fn project_meta_default_and_ghpv_industry_defaults_populate_standards() {
    let mut meta = ProjectMeta::default();
    assert_eq!(
        meta.extra_params.get("焊接规程").map(String::as_str),
        Some("NB/T 47015-2023")
    );
    assert_eq!(
        meta.extra_params.get("油漆包装运输").map(String::as_str),
        Some("NB/T 10558-2021")
    );
    meta.extra_params
        .insert("基本风压Po(Pa)".to_string(), "850".to_string());
    meta.apply_ghpv_industry_defaults();
    assert_eq!(meta.corr_allow_a_mm, 3.0);
    assert_eq!(meta.weld_joint_efficiency, 1.0);
    assert_eq!(
        meta.extra_params.get("无损检测要求").map(String::as_str),
        Some("RT 100% | NB/T 47013.2-2015 AB级 II级合格")
    );
    // 既有风压设定不被覆盖
    assert_eq!(
        meta.extra_params.get("基本风压Po(Pa)").map(String::as_str),
        Some("850")
    );
    // 第二阶段参考底模新增默认工程配置键完整到位
    assert_eq!(
        meta.extra_params.get("场地类别").map(String::as_str),
        Some("Ⅱ类")
    );
    assert_eq!(
        meta.extra_params.get("基本雪压(Pa)").map(String::as_str),
        Some("450")
    );
    assert_eq!(
        meta.extra_params.get("充装系数").map(String::as_str),
        Some("0.9")
    );
    assert_eq!(
        meta.extra_params.get("焊后热处理").map(String::as_str),
        Some("不需要")
    );
    assert_eq!(
        meta.extra_params.get("介质特性").map(String::as_str),
        Some("无毒不易爆")
    );
    assert!(
        meta.extra_params
            .get("安全技术规范")
            .is_some_and(|v| v.contains("TSG 21"))
    );
}

#[test]
fn saddle_detail_spec_angle_deg_defaults_to_bottom_180_and_deserializes() {
    let def = SaddleDetailSpec::default();
    assert!((def.angle_deg - 180.0).abs() < 1e-9);
    let legacy_json = r#"{"saddle_type":"BI","is_sliding":true,"web_on_left":true,"repad_material":"Q345R","is_transport_saddle":false}"#;
    let parsed: Result<SaddleDetailSpec, _> = serde_json::from_str(legacy_json);
    assert!(parsed.is_ok());
    if let Ok(spec) = parsed {
        assert!((spec.angle_deg - 180.0).abs() < 1e-9);
    }
}

/// E2 吊装细部：新字段序列化往返不丢值，旧版 JSON（无 5 字段）反序列化回退默认
#[test]
fn lifting_lug_detail_fields_round_trip_and_legacy_defaults() {
    let kind = AttachmentKind::LiftingLug {
        lug_kind: LiftingLugKind::PlateSide,
        count: 2,
        rated_load_ton: 10.0,
        axial_offset_mm: 1000.0,
        start_angle_deg: 45.0,
        projection_mm: 220.0,
        sling_angle_deg: 30.0,
        device_dn_mm: 2000.0,
        head_thk_mm: 18.0,
        pin_shaft_dia_mm: 72.0,
        head_kind_idx: 1,
    };
    let json = serde_json::to_string(&kind).unwrap_or_default();
    assert!(!json.is_empty(), "序列化不应失败");
    let back: Result<AttachmentKind, _> = serde_json::from_str(&json);
    assert!(
        back.as_ref().is_ok_and(|v| *v == kind),
        "吊装细部字段往返应保持一致"
    );

    // 旧版文档：5 字段缺失 → 反序列化回退（吊索角 0 / DN 0 / 封头厚 16 / 销轴 0 / 椭圆封头）
    let legacy_json = r#"{"LiftingLug":{"lug_kind":"PlateSide","count":2,"rated_load_ton":10.0,"axial_offset_mm":1000.0,"start_angle_deg":45.0,"projection_mm":220.0}}"#;
    let parsed: Result<AttachmentKind, _> = serde_json::from_str(legacy_json);
    assert!(parsed.is_ok(), "旧版吊耳 JSON 应可反序列化");
    if let Ok(AttachmentKind::LiftingLug {
        sling_angle_deg,
        device_dn_mm,
        head_thk_mm,
        pin_shaft_dia_mm,
        head_kind_idx,
        ..
    }) = parsed
    {
        assert!((sling_angle_deg - 0.0).abs() < 1e-9);
        assert!((device_dn_mm - 0.0).abs() < 1e-9);
        assert!((head_thk_mm - 16.0).abs() < 1e-9, "封头厚度旧档回退 16");
        assert!((pin_shaft_dia_mm - 0.0).abs() < 1e-9);
        assert_eq!(head_kind_idx, 0);
    }
}

/// 旧版 .pvdoc / ProjectMeta 缺省前置标准、标高基准与风震/MDMT字段时 100% 兼容反序列化
#[test]
fn test_legacy_pvdoc_deserializes_with_new_project_meta_defaults() -> Result<(), String> {
    let mut doc = presets::preset_v1101_vertical_ptfe_tank();
    let mut val = serde_json::to_value(&doc).map_err(|e| format!("序列化失败: {e}"))?;
    if let Some(meta_obj) = val.get_mut("meta").and_then(|m| m.as_object_mut()) {
        for key in [
            "default_flange_standard",
            "default_pn_mpa",
            "default_pipe_standard",
            "elevation_datum",
            "site_wind_pressure_kpa",
            "seismic_intensity",
            "site_soil_class",
            "mdmt_c",
        ] {
            meta_obj.remove(key);
        }
        if let Some(mp_obj) = meta_obj
            .get_mut("material_preset")
            .and_then(|p| p.as_object_mut())
        {
            mp_obj.remove("clad_layer");
        }
    }
    let json = serde_json::to_string(&val).map_err(|e| format!("转 JSON 失败: {e}"))?;
    let parsed: PvDocument =
        serde_json::from_str(&json).map_err(|e| format!("旧版 .pvdoc 反序列化失败: {e}"))?;
    assert_eq!(parsed.meta.default_flange_standard, "HG/T 20592-2009");
    assert!((parsed.meta.default_pn_mpa - 1.6).abs() < 1e-9);
    assert_eq!(parsed.meta.default_pipe_standard, "GB/T 8163-2018");
    assert_eq!(parsed.meta.elevation_datum, "下封头切线 T.L.");
    assert!(parsed.meta.site_wind_pressure_kpa.is_none());
    assert!(parsed.meta.seismic_intensity.is_none());
    assert!(parsed.meta.site_soil_class.is_none());
    assert!(parsed.meta.mdmt_c.is_none());
    assert!(parsed.meta.material_preset.clad_layer.is_empty());

    let node_id = doc.assemblies[0].main_chain[0].id;
    let ov = StandardDimOverride {
        outer_diameter_mm: Some(230.0),
        custom_drawing_no: Some("HY-FL-001".to_string()),
        ..Default::default()
    };
    doc.set_standard_override(node_id, Some(&ov));
    let got = doc
        .get_standard_override(node_id)
        .ok_or_else(|| "应可读回 StandardDimOverride".to_string())?;
    assert_eq!(got.outer_diameter_mm, Some(230.0));
    assert_eq!(got.custom_drawing_no.as_deref(), Some("HY-FL-001"));

    let gasket_ov = StandardDimOverride {
        outer_diameter_mm: Some(165.0),
        ..Default::default()
    };
    doc.set_sub_standard_override(node_id, "gasket", Some(&gasket_ov));
    assert_eq!(
        doc.get_sub_standard_override(node_id, "gasket")
            .and_then(|v| v.outer_diameter_mm),
        Some(165.0)
    );
    assert!(doc.get_sub_standard_override(node_id, "blind").is_none());
    assert_eq!(
        doc.get_standard_override(node_id)
            .and_then(|v| v.outer_diameter_mm),
        Some(230.0)
    );
    doc.set_sub_standard_override(node_id, "gasket", None);
    doc.set_standard_override(node_id, None);
    assert!(doc.get_standard_override(node_id).is_none());
    Ok(())
}

/// 鞍座显示名端型清洗回归：手填名旧端型尾缀必须剥离并按实际端型重拼，
/// 避免「鞍座1(固定) (滑动端S)」式自相矛盾标注（v2.5.1 实机复现）。
#[test]
fn saddle_display_name_strips_stale_role_suffix_and_appends_actual_role() {
    // 手填名带旧「(固定)」尾缀、实选滑动端 → 保留主体 + 实际端型
    assert_eq!(saddle_display_name("鞍座1(固定)", true), "鞍座1(S 滑动端)");
    // 全角括号旧尾缀同样清洗
    assert_eq!(
        saddle_display_name("鞍座2（滑动）", false),
        "鞍座2(F 固定端)"
    );
    // 「固定端 / 滑动端」长尾缀与无尾缀手填名
    assert_eq!(
        saddle_display_name("鞍座A(固定端)", true),
        "鞍座A(S 滑动端)"
    );
    assert_eq!(saddle_display_name("鞍座B", false), "鞍座B(F 固定端)");
    // 非端型尾缀不误伤
    assert_eq!(
        saddle_display_name("鞍座C-基础", true),
        "鞍座C-基础(S 滑动端)"
    );
}
