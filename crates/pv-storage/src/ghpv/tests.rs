//! R6 单元测试：内嵌 JSON 构造 document.json ZIP 夹具，覆盖真实键命中 / 未知类型告警 / 元数据往返

use super::import::{convert_attachment_node, convert_component_node};
use super::*;
use pv_model::{
    AttachmentKind, LegType, MainComponentKind, NodeId, Orientation, TankRoofKind,
    TechSpecMediumGroup, TechSpecMediumPhase, TubeBundleKind, TubeLayoutPattern,
};
use std::io::Write;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

/// 以内嵌 JSON 构造仅含 `document.json` 的 `.ghpv`（ZIP）夹具（含 3190 迁移回归共用）
pub(super) fn fixture_zip(root_json: serde_json::Value) -> Result<Vec<u8>, StorageError> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("document.json", SimpleFileOptions::default())
        .map_err(|e| StorageError::Ghpv(format!("创建夹具条目失败: {e}")))?;
    zip.write_all(root_json.to_string().as_bytes())
        .map_err(|e| StorageError::Io(format!("写入夹具失败: {e}")))?;
    let cursor = zip
        .finish()
        .map_err(|e| StorageError::Ghpv(format!("封装夹具失败: {e}")))?;
    Ok(cursor.into_inner())
}

/// 构造 GHPV 节点 JSON（additionalData 值形如 `{name, value}`，与原生格式一致）
pub(super) fn node(
    part_type: u32,
    kind: u32,
    name: &str,
    part_key: &str,
    additional: &[(&str, &str)],
    contrast: &[(&str, &str)],
    children: Vec<serde_json::Value>,
) -> serde_json::Value {
    let ad: serde_json::Map<String, serde_json::Value> = additional
        .iter()
        .map(|(k, v)| {
            (
                (*k).to_string(),
                serde_json::json!({ "name": k, "value": v }),
            )
        })
        .collect();
    let ct: serde_json::Map<String, serde_json::Value> = contrast
        .iter()
        .map(|(k, v)| ((*k).to_string(), serde_json::json!(v)))
        .collect();
    serde_json::json!({
        "name": name,
        "partType": part_type,
        "kind": kind,
        "partKey": part_key,
        "additionalData": ad,
        "contrast": ct,
        "children": children,
    })
}

pub(super) fn chain(
    name: &str,
    main: serde_json::Value,
    attachments: Vec<serde_json::Value>,
) -> serde_json::Value {
    let mut children = vec![main];
    children.extend(attachments);
    serde_json::json!({ "name": name, "partType": 1000, "kind": 1, "children": children })
}

pub(super) fn document(chains: Vec<serde_json::Value>) -> serde_json::Value {
    serde_json::json!({
        "header": {
            "appVersion": "2.0.0",
            "createdBy": "GHPV v2.0",
            "formatVersion": "2.0",
            "created": "2026-10-02T08:45:21",
            "modified": "2026-10-02T09:11:51",
        },
        "geometry": {
            "encoding": "occt-bin-v4-slotted-compound-v1",
            "entry": "geometry/document.brepbin",
            "meshPolicy": "display",
            "sha256": "fixture",
            "shapeCount": 7,
        },
        "root": {
            "name": "GHPV Document",
            "partType": 1000,
            "kind": 0,
            "contrast": {
                "itemno": "3100-D-8040",
                "Title": "测试容器",
                "EquipmentType": "GB卧式容器",
                "DesignPressureA": "0.2",
            },
            "children": [{
                "name": "装配点1(X:0 Y:0 Z:0 立)",
                "partType": 1000,
                "kind": 0,
                "children": chains,
            }],
        },
    })
}

/// T104-1 真实键样例夹具：裙座 / 接管法兰 / 设备法兰 / 平盖 / 罐底 / 罐壁 / 罐顶 / 管板 / 管排
fn real_keys_document() -> serde_json::Value {
    let skirt = chain(
        "裙座1",
        node(
            1080,
            2,
            "裙座1",
            "Skirt",
            &[
                ("g_ID", "4000"),
                ("h_topID", "3000"),
                ("i_SkirtH", "5040"),
                ("j_SkirtTHK", "30"),
                ("l_boltSeatType", "圈座"),
                ("m_boltSize", "M56×5.5"),
                ("n_boltNumber", "32"),
                ("o_BCD", "4230"),
                ("p_basePlateID", "3820"),
                ("q_basePlateOD", "4380"),
                ("r_basePlateTHK", "40"),
            ],
            &[
                ("skirt_topid", "3000"),
                ("skirt_baseod", "4380"),
                ("skirt_basebcd", "4230"),
            ],
            vec![],
        ),
        vec![],
    );
    let detail_child = node(1000, 5, "螺母1", "", &[], &[], vec![]);
    let n1 = node(
        3030,
        3,
        "N1",
        "NozzleFlange",
        &[
            ("dn", "50"),
            ("pn", "600"),
            ("stand", "HG/T 20615-2009"),
            ("L1", "1815"),
            ("L2", "0"),
            ("alf", "115"),
        ],
        &[
            ("sso_dns", "50"),
            ("sso_pn", "600"),
            ("att_gbfl_stand", "HG/T 20615-2009"),
            ("att_gbfl_tpandface", "WN+RF"),
            ("att_gbfl_inl", "0"),
            ("att_gbfl_e", "0"),
            ("att_gbfl_withbl", "0"),
            ("att_gbfl_eblowna", "0"),
            ("flange_mt", "16Mn"),
            ("att_gbfl_outl", "1815"),
            ("att_gbfl_startl", "1375"),
            ("att_gbfl_alf", "115"),
            ("abt", "8"),
        ],
        vec![detail_child],
    );
    let n2 = node(
        3030,
        3,
        "N2",
        "NozzleFlange",
        &[("dn", "600"), ("pn", "300")],
        &[
            ("sso_dns", "600"),
            ("sso_pn", "300"),
            ("att_gbfl_stand", "HG/T 20623-2009 (B)"),
            ("att_gbfl_tpandface", "大直径B系列WN+FF"),
            ("att_gbfl_inl", "300"),
            ("att_gbfl_e", "600"),
            ("att_gbfl_withbl", "1"),
            ("att_gbfl_eblowna", "1"),
            ("ReinforcingPad_mt", "Q345R"),
            ("att_gbfl_reintp", "1"),
            ("att_gbfl_padod", "200"),
            ("flange_mt", "16Mn"),
            ("att_gbfl_alf", "90"),
            ("att_gbfl_outl", "1350"),
            ("att_gbfl_startl", "1375"),
            ("abt", "10"),
        ],
        vec![],
    );
    let shell = chain(
        "筒体1",
        node(
            1070,
            2,
            "筒体1",
            "Shell",
            &[
                ("f_shelldiameter", "3000"),
                ("g_shellthickness", "44"),
                ("h_shelllength", "8000"),
            ],
            &[],
            vec![],
        ),
        vec![n1, n2],
    );
    let eq_flange = chain(
        "设备法兰1",
        node(
            1040,
            2,
            "设备法兰1",
            "EquipmentFlange",
            &[
                ("p_Bdflid", "500"),
                ("q_Bdflod", "640"),
                ("s_TotalHeight", "100"),
                ("j_Bdflstdpn", "1.0"),
                ("n_Bdflfacetype", "RF"),
            ],
            &[
                ("bdflboltnumb", "36"),
                ("bdflid", "500"),
                ("bdflod", "640"),
                ("bdflthk", "100"),
            ],
            vec![],
        ),
        vec![],
    );
    let flat_cover = chain(
        "平盖1",
        node(
            1130,
            2,
            "平盖1",
            "FlatHead",
            &[],
            &[
                ("fh_deth", "12"),
                ("fh_Dc", "1200"),
                ("fh_Tp", "0"),
                ("fh_Dp", "0"),
                ("fh_detailed", "Φ1200X12"),
            ],
            vec![],
        ),
        vec![],
    );
    let tank_bottom = chain(
        "罐底1",
        node(
            1170,
            2,
            "罐底1",
            "TankBottom",
            &[("f_bottomD", "3620")],
            &[
                ("tkbt_D", "3620"),
                ("tkbt_BottomTHK", "10"),
                ("tkbt_AnnularTHK", "9"),
            ],
            vec![],
        ),
        vec![],
    );
    let tank_shell = chain(
        "罐壁1",
        node(
            1180,
            2,
            "罐壁1",
            "TankShell",
            &[("ID", "3500"), ("Height", "4485"), ("thkList", "8*8")],
            &[
                ("tankShell_thki", "10"),
                ("tankShell_TankID", "3500"),
                ("tankShell_PalteH", "4485"),
            ],
            vec![],
        ),
        vec![],
    );
    let tank_roof = chain(
        "罐顶1",
        node(
            1190,
            2,
            "罐顶1",
            "TankRoof",
            &[],
            &[
                ("TankRoof_Dome_D1", "3500"),
                ("TankRoof_Type", "锥顶-不带肋"),
                ("TankRoof_Dome_t1", "8"),
                ("TankRoof_Dome_t2", "6"),
            ],
            vec![],
        ),
        vec![],
    );
    let tube_layout = node(
        3140,
        3,
        "管排2",
        "TubeLayout",
        &[("f_tubeNumber", "559")],
        &[
            ("tube_od", "19.05"),
            ("tube_pitch", "25.4"),
            ("tubelimitcircle", "695"),
            ("tierod_number", "6*5"),
            ("tie_od", "12"),
            ("tblayouts", "正三角形"),
            ("TubeType", "直管"),
        ],
        vec![
            node(
                1000,
                6,
                "换热管",
                "",
                &[("f_TubeOd", "19.05"), ("h_TubeLength", "3048")],
                &[],
                vec![],
            ),
            node(1000, 6, "折流板", "", &[("g_BaffleTHK", "8")], &[], vec![]),
        ],
    );
    let tubesheet = chain(
        "固定管板2",
        node(
            1090,
            2,
            "固定管板2",
            "TubeSheet",
            &[("uc_", "69")],
            &[("k_", "880"), ("tube_holes_number", "0")],
            vec![],
        ),
        vec![tube_layout],
    );
    let welded = chain(
        "焊接管板1",
        node(
            1120,
            2,
            "焊接管板1",
            "WeldedTubeSheet",
            &[("uc_", "115")],
            &[("wts_d1", "2200"), ("tube_holes_number", "1557")],
            vec![],
        ),
        vec![],
    );
    document(vec![
        skirt,
        shell,
        eq_flange,
        flat_cover,
        tank_bottom,
        tank_shell,
        tank_roof,
        tubesheet,
        welded,
    ])
}

fn parse_node(value: serde_json::Value) -> Result<GhpvNode, StorageError> {
    serde_json::from_value(value)
        .map_err(|e| StorageError::Deserialize(format!("夹具节点解析失败: {e}")))
}

fn field_defaulted(report: &GhpvImportReport, chain: &str) -> usize {
    report
        .warnings
        .iter()
        .filter(|w| w.kind == GhpvImportWarningKind::FieldDefaulted && w.node_path.contains(chain))
        .count()
}

/// R6-1：真实键命中——裙座 / 接管法兰 / 设备法兰 / 平盖 / 罐底 / 罐壁 / 罐顶 / 管板 / 管排取到数据真值，且对应字段无默认值告警
#[test]
fn ghpv_real_keys_take_precedence_over_defaults() -> Result<(), StorageError> {
    let bytes = fixture_zip(real_keys_document())?;
    let (doc, report) = parse_ghpv_bytes_with_report(&bytes, "真实键样例")?;
    let ap = &doc.assemblies[0];

    // 裙座：T104-1 真值 4380 / 4230 / 40 / 32，螺栓座型式取 l_boltSeatType
    let skirt = ap
        .main_chain
        .iter()
        .find(|mc| mc.name == "裙座1")
        .ok_or_else(|| StorageError::Ghpv("缺少裙座1".into()))?;
    let MainComponentKind::Skirt {
        bottom_diameter_mm,
        top_diameter_mm,
        thickness_mm,
        height_mm,
        base_ring_od_mm,
        base_ring_thickness_mm,
        anchor_bolt_count,
        anchor_bolt_size,
        anchor_bolt_circle_mm,
        chair_spec,
        ..
    } = &skirt.kind
    else {
        return Err(StorageError::Ghpv("裙座1 应为 Skirt".into()));
    };
    assert_eq!(
        *base_ring_od_mm, 4380.0,
        "基础环外径应为 q_basePlateOD 真值 4380"
    );
    assert_eq!(
        *anchor_bolt_circle_mm, 4230.0,
        "地脚螺栓分布圆应为 o_BCD 真值 4230"
    );
    assert_eq!(
        *base_ring_thickness_mm, 40.0,
        "基础环厚度应为 r_basePlateTHK 真值 40"
    );
    assert_eq!(
        *anchor_bolt_count, 32,
        "地脚螺栓数量应为 n_boltNumber 真值 32"
    );
    assert_eq!(
        (
            *bottom_diameter_mm,
            *top_diameter_mm,
            *thickness_mm,
            *height_mm
        ),
        (4000.0, 3000.0, 30.0, 5040.0)
    );
    assert_eq!(anchor_bolt_size, "M56×5.5");
    assert_eq!(
        chair_spec.chair_type, "圈座",
        "螺栓座型式应取 l_boltSeatType"
    );

    // 接管：法兰标准/型式/密封面/Class/内伸/偏心/盲板/弯头/法兰材料
    let shell = ap
        .main_chain
        .iter()
        .find(|mc| mc.name == "筒体1")
        .ok_or_else(|| StorageError::Ghpv("缺少筒体1".into()))?;
    let n1 = shell
        .attachments
        .iter()
        .find(|att| att.name == "N1")
        .ok_or_else(|| StorageError::Ghpv("缺少 N1".into()))?;
    let AttachmentKind::Nozzle {
        dn_mm,
        pn_mpa,
        flange_spec,
        angle_deg,
        ..
    } = &n1.kind
    else {
        return Err(StorageError::Ghpv("N1 应为 Nozzle".into()));
    };
    assert_eq!(*dn_mm, 50.0);
    assert!(
        (*pn_mpa - 600.0 * 0.006_895).abs() < 1e-9,
        "Class 600 按既有近似换算"
    );
    assert_eq!(*angle_deg, 115.0);
    assert_eq!(
        flange_spec.standard, "HG/T 20615-2009",
        "法兰标准应取 att_gbfl_stand"
    );
    assert_eq!(
        flange_spec.flange_type, "WN",
        "法兰型式应取 att_gbfl_tpandface 前半"
    );
    assert_eq!(
        flange_spec.facing, "RF",
        "密封面应取 att_gbfl_tpandface 后半"
    );
    assert_eq!(
        flange_spec.class_rating,
        Some(600),
        "Class 等级应取 sso_pn=600"
    );
    assert_eq!(flange_spec.internal_projection_mm, 0.0);
    assert_eq!(flange_spec.eccentricity_mm, 0.0);
    assert!(!flange_spec.has_blind_flange);
    assert!(!flange_spec.has_elbow);
    assert_eq!(
        flange_spec.flange_material, "16Mn",
        "法兰材料应取 flange_mt"
    );

    let n2 = shell
        .attachments
        .iter()
        .find(|att| att.name == "N2")
        .ok_or_else(|| StorageError::Ghpv("缺少 N2".into()))?;
    let AttachmentKind::Nozzle { flange_spec, .. } = &n2.kind else {
        return Err(StorageError::Ghpv("N2 应为 Nozzle".into()));
    };
    assert_eq!(flange_spec.standard, "HG/T 20623-2009 (B)");
    assert_eq!(flange_spec.flange_type, "WN", "大直径B系列 前缀应被剥离");
    assert_eq!(flange_spec.facing, "FF");
    assert_eq!(flange_spec.class_rating, Some(300));
    assert_eq!(
        flange_spec.internal_projection_mm, 300.0,
        "内伸应取 att_gbfl_inl"
    );
    assert_eq!(flange_spec.eccentricity_mm, 600.0, "偏心应取 att_gbfl_e");
    assert!(flange_spec.has_blind_flange, "盲板应取 att_gbfl_withbl=1");
    assert!(flange_spec.has_elbow, "弯头应取 att_gbfl_eblowna=1");
    assert_eq!(
        flange_spec.repad_material, "Q345R",
        "补强圈材料应取 ReinforcingPad_mt"
    );

    // 设备法兰：螺栓数取 bdflboltnumb
    let eq = ap
        .main_chain
        .iter()
        .find(|mc| mc.name == "设备法兰1")
        .ok_or_else(|| StorageError::Ghpv("缺少设备法兰1".into()))?;
    let MainComponentKind::EquipmentFlange {
        inner_diameter_mm,
        outer_diameter_mm,
        height_mm: h,
        bolt_count,
        pn_mpa,
        ..
    } = &eq.kind
    else {
        return Err(StorageError::Ghpv("设备法兰1 应为 EquipmentFlange".into()));
    };
    assert_eq!(*bolt_count, 36, "螺栓数应取 bdflboltnumb");
    assert_eq!(
        (*inner_diameter_mm, *outer_diameter_mm, *h),
        (500.0, 640.0, 100.0)
    );
    assert_eq!(*pn_mpa, 1.0);

    // 平盖：fh_deth/fh_Dc（fh_Tp/fh_Dp 为 0，不可用）
    let cover = ap
        .main_chain
        .iter()
        .find(|mc| mc.name == "平盖1")
        .ok_or_else(|| StorageError::Ghpv("缺少平盖1".into()))?;
    let MainComponentKind::FlatCover {
        outer_diameter_mm,
        thickness_mm,
    } = &cover.kind
    else {
        return Err(StorageError::Ghpv("平盖1 应为 FlatCover".into()));
    };
    assert_eq!(
        (*outer_diameter_mm, *thickness_mm),
        (1200.0, 12.0),
        "平盖应取 fh_Dc/fh_deth"
    );

    // 罐底 / 罐壁 / 罐顶
    let bottom = ap
        .main_chain
        .iter()
        .find(|mc| mc.name == "罐底1")
        .ok_or_else(|| StorageError::Ghpv("缺少罐底1".into()))?;
    let MainComponentKind::TankBottom {
        diameter_mm,
        plate_thickness_mm,
        annular_ring_thickness_mm,
        ..
    } = &bottom.kind
    else {
        return Err(StorageError::Ghpv("罐底1 应为 TankBottom".into()));
    };
    assert_eq!(
        (
            *diameter_mm,
            *plate_thickness_mm,
            *annular_ring_thickness_mm
        ),
        (3620.0, 10.0, 9.0),
        "罐底应取 tkbt_D/BottomTHK/AnnularTHK"
    );
    let tshell = ap
        .main_chain
        .iter()
        .find(|mc| mc.name == "罐壁1")
        .ok_or_else(|| StorageError::Ghpv("缺少罐壁1".into()))?;
    let MainComponentKind::Cylinder {
        inner_diameter_mm: id,
        thickness_mm: t,
        length_mm: l,
    } = &tshell.kind
    else {
        return Err(StorageError::Ghpv("罐壁1 应为 Cylinder".into()));
    };
    assert_eq!(
        (*id, *t, *l),
        (3500.0, 10.0, 4485.0),
        "罐壁厚度应回退 tankShell_thki（thkList=8*8 解析失败）"
    );
    let roof = ap
        .main_chain
        .iter()
        .find(|mc| mc.name == "罐顶1")
        .ok_or_else(|| StorageError::Ghpv("缺少罐顶1".into()))?;
    let MainComponentKind::TankRoof {
        diameter_mm: rd,
        roof_kind,
        ..
    } = &roof.kind
    else {
        return Err(StorageError::Ghpv("罐顶1 应为 TankRoof".into()));
    };
    assert_eq!(*rd, 3500.0, "罐顶内径应取 TankRoof_Dome_D1");
    assert!(
        matches!(roof_kind, TankRoofKind::Cone),
        "TankRoof_Type=锥顶-不带肋 应映射 Cone"
    );

    // 管板 / 管排
    let ts = ap
        .main_chain
        .iter()
        .find(|mc| mc.name == "固定管板2")
        .ok_or_else(|| StorageError::Ghpv("缺少固定管板2".into()))?;
    let MainComponentKind::Tubesheet {
        outer_diameter_mm,
        thickness_mm: tth,
        tube_od_mm,
        tube_pitch_mm,
        hole_count,
    } = &ts.kind
    else {
        return Err(StorageError::Ghpv("固定管板2 应为 Tubesheet".into()));
    };
    assert_eq!((*outer_diameter_mm, *tth), (880.0, 69.0));
    assert_eq!(*tube_od_mm, 19.05, "换热管外径应取同链管排 tube_od");
    assert_eq!(*tube_pitch_mm, 25.4, "管心距应取同链管排 tube_pitch");
    assert_eq!(
        *hole_count, 559,
        "孔数应回退同链管排 f_tubeNumber（tube_holes_number=0）"
    );
    let tube_att = ts
        .attachments
        .iter()
        .find(|att| att.name == "管排2")
        .ok_or_else(|| StorageError::Ghpv("缺少管排2".into()))?;
    let AttachmentKind::TubeBundle {
        tube_od_mm: bod,
        pitch_mm,
        length_mm,
        outer_limit_dia_mm,
        tie_rod_count,
        tie_rod_dia_mm,
        layout_pattern,
        bundle_kind,
        ..
    } = &tube_att.kind
    else {
        return Err(StorageError::Ghpv("管排2 应为 TubeBundle".into()));
    };
    assert_eq!((*bod, *pitch_mm, *length_mm), (19.05, 25.4, 3048.0));
    assert_eq!(*outer_limit_dia_mm, 695.0, "布管限定圆应取 tubelimitcircle");
    assert_eq!(*tie_rod_count, 6, "拉杆数量应取 tierod_number=6*5 的首值");
    assert_eq!(*tie_rod_dia_mm, 12.0);
    assert!(matches!(layout_pattern, TubeLayoutPattern::Triangular30));
    assert!(matches!(bundle_kind, TubeBundleKind::FixedTubesheet));

    // 审计：真实键命中的链不应再报字段落默认值；裙座仅剩数据中本就缺失的 overlap_bottom_head（搭接下封头默认 true）
    let skirt_defaults: Vec<&str> = report
        .warnings
        .iter()
        .filter(|w| {
            w.kind == GhpvImportWarningKind::FieldDefaulted && w.node_path.contains("/裙座1")
        })
        .map(|w| w.detail.as_str())
        .collect();
    assert_eq!(
        skirt_defaults.len(),
        1,
        "裙座应仅剩搭接下封头一项默认值告警，实际: {skirt_defaults:?}"
    );
    assert!(
        skirt_defaults[0].contains("搭接下封头"),
        "实际: {}",
        skirt_defaults[0]
    );
    for chain_name in ["/筒体1", "/设备法兰1", "/平盖1", "/罐底1", "/罐壁1"] {
        let defaults: Vec<&str> = report
            .warnings
            .iter()
            .filter(|w| {
                w.kind == GhpvImportWarningKind::FieldDefaulted && w.node_path.contains(chain_name)
            })
            .map(|w| w.detail.as_str())
            .collect();
        assert!(
            defaults.is_empty(),
            "{chain_name} 字段应全部命中真实键，实际: {defaults:?}"
        );
    }
    // 固定管板2 / 管排2：管板与管排参数全部命中；仅折流板数为数据中本就缺失（Baffle*_number 全空）的默认值
    let ts_defaults: Vec<&str> = report
        .warnings
        .iter()
        .filter(|w| {
            w.kind == GhpvImportWarningKind::FieldDefaulted && w.node_path.contains("/固定管板2")
        })
        .map(|w| w.detail.as_str())
        .collect();
    assert_eq!(
        ts_defaults.len(),
        1,
        "固定管板2 链应仅剩折流板数默认值告警，实际: {ts_defaults:?}"
    );
    assert!(
        ts_defaults[0].contains("折流板数"),
        "实际: {}",
        ts_defaults[0]
    );
    assert!(
        field_defaulted(&report, "/焊接管板1") >= 2,
        "无管排兄弟的管板应报出换热管参数默认值"
    );
    assert_eq!(
        report.count_by_kind(GhpvImportWarningKind::UnknownPartType),
        0
    );
    assert_eq!(
        report.stats.detail_node_count_dropped, 3,
        "螺母1/换热管/折流板 三个明细节点应计入丢弃"
    );
    assert!(
        report.stats.brep_shape_count_dropped == 7,
        "夹具 geometry.shapeCount 应计入统计"
    );
    Ok(())
}

/// R6-2：未知 partType 不伪装——占位几何 + 构件名后缀 + 告警
#[test]
fn ghpv_unknown_part_types_keep_placeholder_and_warn() -> Result<(), StorageError> {
    let doc_json = document(vec![chain(
        "神秘件",
        node(
            1999,
            2,
            "神秘件",
            "Mystery",
            &[],
            &[("f_shelldiameter", "400")],
            vec![],
        ),
        vec![node(
            3999,
            3,
            "水1",
            "Liquid",
            &[("H", "325")],
            &[("liq_height", "325")],
            vec![],
        )],
    )]);
    let bytes = fixture_zip(doc_json)?;
    let (doc, report) = parse_ghpv_bytes_with_report(&bytes, "未知类型样例")?;
    let mc = &doc.assemblies[0].main_chain[0];
    assert_eq!(
        mc.name, "神秘件[未识别 partType=1999 partKey=Mystery]",
        "主构件名应带未识别后缀"
    );
    assert!(
        matches!(
            mc.kind,
            MainComponentKind::Cylinder {
                inner_diameter_mm: 1000.0,
                thickness_mm: 14.0,
                length_mm: 500.0
            }
        ),
        "未知主构件保留占位筒体 Ø1000×14×500"
    );
    let att = mc
        .attachments
        .iter()
        .find(|a| a.name.starts_with("水1"))
        .ok_or_else(|| StorageError::Ghpv("缺少占位附件".into()))?;
    assert_eq!(
        att.name, "水1[未识别 partType=3999 partKey=Liquid]",
        "附件名应带未识别后缀"
    );
    let AttachmentKind::Nozzle { dn_mm, pn_mpa, .. } = &att.kind else {
        return Err(StorageError::Ghpv("未知附件应为占位 Nozzle".into()));
    };
    assert_eq!(
        (*dn_mm, *pn_mpa),
        (50.0, 2.5),
        "未知附件保留占位 DN50 PN2.5"
    );
    assert_eq!(
        report.count_by_kind(GhpvImportWarningKind::UnknownPartType),
        2
    );
    assert_eq!(report.stats.unknown_main_count, 1);
    assert_eq!(report.stats.unknown_attachment_count, 1);
    Ok(())
}

/// R6-3：元数据往返——itemno / appVersion / createdBy / created / modified 写入 GHPV.* 并在导出时读回，不被文件名覆盖
#[test]
fn ghpv_metadata_roundtrip_preserves_itemno_and_header() -> Result<(), StorageError> {
    let bytes = fixture_zip(document(vec![chain(
        "筒体1",
        node(
            1070,
            2,
            "筒体1",
            "Shell",
            &[
                ("f_shelldiameter", "1000"),
                ("g_shellthickness", "6"),
                ("h_shelllength", "2200"),
            ],
            &[],
            vec![],
        ),
        vec![],
    )]))?;
    let (doc, report) = parse_ghpv_bytes_with_report(&bytes, "文件名stem")?;
    assert_eq!(
        doc.meta.equipment_tag, "文件名stem",
        "equipment_tag 仍取文件名（既有行为不变）"
    );
    assert_eq!(
        doc.meta.extra_params.get("GHPV.itemno"),
        Some(&"3100-D-8040".to_string()),
        "itemno 应保留于 GHPV.itemno"
    );
    assert_eq!(
        doc.meta.extra_params.get("GHPV.appVersion"),
        Some(&"2.0.0".to_string())
    );
    assert_eq!(
        doc.meta.extra_params.get("GHPV.createdBy"),
        Some(&"GHPV v2.0".to_string())
    );
    assert_eq!(
        doc.meta.extra_params.get("GHPV.created"),
        Some(&"2026-10-02T08:45:21".to_string())
    );
    assert_eq!(
        doc.meta.extra_params.get("GHPV.modified"),
        Some(&"2026-10-02T09:11:51".to_string())
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.kind == GhpvImportWarningKind::MetadataOverwritten
                && w.detail.contains("3100-D-8040"))
    );

    // 导出 → 读回 document.json 校验，不被导出文件名覆盖
    let exported = export_ghpv_bytes(&doc)?;
    let mut zip = ZipArchive::new(Cursor::new(&exported))
        .map_err(|e| StorageError::Ghpv(format!("打开导出夹具失败: {e}")))?;
    let mut json_text = String::new();
    zip.by_name("document.json")
        .map_err(|e| StorageError::Ghpv(format!("导出包缺 document.json: {e}")))?
        .read_to_string(&mut json_text)
        .map_err(|e| StorageError::Io(format!("读取导出包失败: {e}")))?;
    let parsed: serde_json::Value = serde_json::from_str(&json_text)
        .map_err(|e| StorageError::Deserialize(format!("导出包解析失败: {e}")))?;
    assert_eq!(
        parsed["root"]["contrast"]["itemno"], "3100-D-8040",
        "导出 itemno 应读回 GHPV.itemno"
    );
    assert_eq!(parsed["header"]["appVersion"], "2.0.0");
    assert_eq!(parsed["header"]["createdBy"], "GHPV v2.0");
    assert_eq!(parsed["header"]["created"], "2026-10-02T08:45:21");
    assert_eq!(parsed["header"]["modified"], "2026-10-02T09:11:51");

    // 再导入（换默认标题）→ GHPV.* 仍在，导出幂等
    let (back, _) = parse_ghpv_bytes_with_report(&exported, "另一个文件名")?;
    assert_eq!(back.meta.equipment_tag, "另一个文件名");
    assert_eq!(
        back.meta.extra_params.get("GHPV.itemno"),
        Some(&"3100-D-8040".to_string())
    );
    let re_exported = export_ghpv_bytes(&back)?;
    let mut zip2 = ZipArchive::new(Cursor::new(&re_exported))
        .map_err(|e| StorageError::Ghpv(format!("打开二次导出失败: {e}")))?;
    let mut json2 = String::new();
    zip2.by_name("document.json")
        .map_err(|e| StorageError::Ghpv(format!("二次导出缺 document.json: {e}")))?
        .read_to_string(&mut json2)
        .map_err(|e| StorageError::Io(format!("读取二次导出失败: {e}")))?;
    assert!(
        json2.contains("\"itemno\": \"3100-D-8040\""),
        "二次导出仍应保留 itemno"
    );
    Ok(())
}

/// 已知 partType 常量表与转换器 match 分支同步：全部可转换且不带未识别后缀
#[test]
fn ghpv_known_part_type_constants_cover_converter_arms() -> Result<(), StorageError> {
    for &pt in KNOWN_MAIN_PART_TYPES {
        let chain_json = chain(
            "主构件",
            node(pt, 2, "主构件", "Known", &[], &[], vec![]),
            vec![],
        );
        let chain_node = parse_node(chain_json)?;
        let mut next_id: NodeId = 1;
        let mut alloc = || {
            let cur = next_id;
            next_id += 1;
            cur
        };
        let main = convert_component_node(&chain_node, 0, 1, &mut alloc)
            .ok_or_else(|| StorageError::Ghpv(format!("partType={pt} 应可转换")))?;
        assert!(
            !main.name.contains(UNKNOWN_PART_NAME_MARK),
            "partType={pt} 为已知类型，不应带未识别后缀"
        );
    }
    for &pt in KNOWN_ATTACHMENT_PART_TYPES {
        let att_node = parse_node(node(pt, 3, "附件", "Known", &[], &[], vec![]))?;
        let mut next_id: NodeId = 1;
        let mut alloc = || {
            let cur = next_id;
            next_id += 1;
            cur
        };
        let att = convert_attachment_node(&att_node, None, None, false, 0, &mut alloc)
            .ok_or_else(|| StorageError::Ghpv(format!("partType={pt} 应可转换")))?;
        assert!(
            !att.name.contains(UNKNOWN_PART_NAME_MARK),
            "partType={pt} 为已知附件，不应带未识别后缀"
        );
    }
    Ok(())
}

/// `att_gbfl_tpandface` 拆分（含「大直径B系列」前缀）
#[test]
fn ghpv_split_flange_type_and_face_variants() {
    assert_eq!(
        split_flange_type_and_face("WN+RF"),
        Some(("WN".to_string(), "RF".to_string()))
    );
    assert_eq!(
        split_flange_type_and_face("大直径B系列WN+RF"),
        Some(("WN".to_string(), "RF".to_string()))
    );
    assert_eq!(
        split_flange_type_and_face("LWN+FF"),
        Some(("LWN".to_string(), "FF".to_string()))
    );
    assert_eq!(
        split_flange_type_and_face("PL+MFM"),
        Some(("PL".to_string(), "MFM".to_string()))
    );
    assert_eq!(split_flange_type_and_face("WN"), None);
    assert_eq!(split_flange_type_and_face("+RF"), None);
}

/// P0 回归：倒立立式 `(0,0,-1)` 与水平面旋转卧式 `(0.4983,-0.867,0)` 装配点须完整保留并无损往返
#[test]
fn ghpv_custom_assembly_frames_roundtrip_losslessly() -> Result<(), StorageError> {
    let root_json = serde_json::json!({
        "root": {
            "name": "GHPV Document",
            "partType": 1000,
            "kind": 0,
            "children": [
                {
                    "name": "装配点1(X:0 Y:0 Z:0 卧)",
                    "partType": 1000,
                    "kind": 0,
                    "ax3_Loc": { "x": 0.0, "y": 0.0, "z": 0.0 },
                    "ax3_Dir": { "x": 1.0, "y": 0.0, "z": 0.0 },
                    "ax3_XDir": { "x": 0.0, "y": 1.0, "z": 0.0 },
                    "children": [chain("筒体1", node(1070, 2, "筒体1", "Shell", &[("f_shelldiameter", "1000"), ("g_shellthickness", "10"), ("h_shelllength", "2000")], &[], vec![]), vec![])]
                },
                {
                    "name": "装配点2(X:1000 Y:0 Z:0 立)",
                    "partType": 1000,
                    "kind": 0,
                    "ax3_Loc": { "x": 1000.0, "y": 0.0, "z": 0.0 },
                    "ax3_Dir": { "x": 0.0, "y": 0.0, "z": -1.0 },
                    "ax3_XDir": { "x": 1.0, "y": 0.0, "z": 0.0 },
                    "children": [chain("液包筒体", node(1070, 2, "液包筒体", "Shell", &[("f_shelldiameter", "400"), ("g_shellthickness", "8"), ("h_shelllength", "800")], &[], vec![]), vec![])]
                },
                {
                    "name": "装配点3(X:-325 Y:563 Z:13160 卧)",
                    "partType": 1000,
                    "kind": 0,
                    "ax3_Loc": { "x": -325.0, "y": 563.0, "z": 13160.0 },
                    "ax3_Dir": { "x": 0.4983, "y": -0.867, "z": 0.0 },
                    "ax3_XDir": { "x": 0.867, "y": 0.4983, "z": 0.0 },
                    "children": [chain("斜向接管筒", node(1070, 2, "斜向接管筒", "Shell", &[("f_shelldiameter", "500"), ("g_shellthickness", "12"), ("h_shelllength", "1200")], &[], vec![]), vec![])]
                }
            ]
        }
    });

    let bytes = fixture_zip(root_json)?;
    let (doc, _) = parse_ghpv_bytes(&bytes, "FRAME-TEST")?;
    assert_eq!(doc.assemblies.len(), 3);

    // AP0: 标准卧式 → custom_frame = None
    assert_eq!(doc.assemblies[0].orientation, Orientation::Horizontal);
    assert!(doc.assemblies[0].custom_frame.is_none());

    // AP1: 倒立立式 → axis_dir = (0,0,-1), zero_angle_dir = (1,0,0)
    assert_eq!(doc.assemblies[1].orientation, Orientation::Vertical);
    let f1 = doc.assemblies[1]
        .custom_frame
        .ok_or_else(|| StorageError::Ghpv("倒立立式应保留 custom_frame".into()))?;
    assert!((f1.axis_dir[2] + 1.0).abs() < 1e-4);
    assert!((f1.zero_angle_dir[0] - 1.0).abs() < 1e-4);

    // AP2: 旋转卧式 → axis_dir ≈ (0.4983,-0.867,0), zero_angle_dir ≈ (0,0,1)
    assert_eq!(doc.assemblies[2].orientation, Orientation::Horizontal);
    let f2 = doc.assemblies[2]
        .custom_frame
        .ok_or_else(|| StorageError::Ghpv("水平旋转卧式应保留 custom_frame".into()))?;
    assert!((f2.axis_dir[0] - 0.4983).abs() < 1e-3);
    assert!((f2.axis_dir[1] + 0.867).abs() < 1e-3);
    assert!(
        (f2.zero_angle_dir[2] - 1.0).abs() < 1e-3,
        "卧式 0° 必须指向 +Z"
    );

    // 导出后再导入：ax3_Dir / ax3_XDir 与 custom_frame 均无损保留
    let exported = export_ghpv_bytes(&doc)?;
    let (back, _) = parse_ghpv_bytes(&exported, "FRAME-TEST")?;
    assert!(back.assemblies[0].custom_frame.is_none());
    let b1 = back.assemblies[1]
        .custom_frame
        .ok_or_else(|| StorageError::Ghpv("倒立立式往返后丢失 custom_frame".into()))?;
    assert!((b1.axis_dir[2] + 1.0).abs() < 1e-4);
    let b2 = back.assemblies[2]
        .custom_frame
        .ok_or_else(|| StorageError::Ghpv("旋转卧式往返后丢失 custom_frame".into()))?;
    assert!((b2.axis_dir[0] - 0.4983).abs() < 1e-3);
    assert!((b2.axis_dir[1] + 0.867).abs() < 1e-3);
    assert!((b2.zero_angle_dir[2] - 1.0).abs() < 1e-3);
    let (dir2, xdir2) = back.assemblies[2].ghpv_ax3_vectors();
    assert!((dir2[0] - 0.4983).abs() < 1e-3);
    assert!((xdir2[0] - 0.867).abs() < 1e-3);
    assert!((xdir2[1] - 0.4983).abs() < 1e-3);
    Ok(())
}

/// P0 回归：高惠首件外翻封头与相邻筒体共享切线 ax3_Loc=(0,0,0) 时，导入自动回退 origin_mm 且往返幂等不双偏移
#[test]
fn ghpv_leading_flipped_head_tangent_alignment_is_idempotent() -> Result<(), StorageError> {
    let mut head = node(
        1020,
        2,
        "椭圆封头1",
        "EllipHead",
        &[
            ("head_diameter", "1000"),
            ("head_nominal_thk", "10"),
            ("ellipskirtlen", "25"),
        ],
        &[("isOverturn", "1")],
        vec![],
    );
    head["ax3_Loc"] = serde_json::json!({ "x": 0.0, "y": 0.0, "z": 0.0 });
    let mut shell = node(
        1070,
        2,
        "筒体1",
        "Shell",
        &[
            ("f_shelldiameter", "1000"),
            ("g_shellthickness", "10"),
            ("h_shelllength", "3000"),
        ],
        &[],
        vec![],
    );
    shell["ax3_Loc"] = serde_json::json!({ "x": 0.0, "y": 0.0, "z": 0.0 });

    let root_json = serde_json::json!({
        "root": {
            "name": "GHPV Document",
            "partType": 1000,
            "kind": 0,
            "children": [{
                "name": "装配点1(X:0 Y:0 Z:0 卧)",
                "partType": 1000,
                "kind": 0,
                "ax3_Loc": { "x": 0.0, "y": 0.0, "z": 0.0 },
                "ax3_Dir": { "x": 1.0, "y": 0.0, "z": 0.0 },
                "ax3_XDir": { "x": 0.0, "y": 1.0, "z": 0.0 },
                "children": [
                    chain("椭圆封头1", head, vec![]),
                    chain("筒体1", shell, vec![])
                ]
            }]
        }
    });

    let bytes = fixture_zip(root_json)?;
    let (doc, _) = parse_ghpv_bytes(&bytes, "TANGENT-TEST")?;
    let ap = &doc.assemblies[0];
    let head_adv = ap.main_chain[0].kind.axial_advance_mm();
    assert!((head_adv - 275.0).abs() < 1e-6);
    assert!(
        (ap.origin_mm[0] + head_adv).abs() < 1e-6,
        "首件外翻封头切线在 X=0，origin_mm.x 应回退至 -{head_adv}，实际 {}",
        ap.origin_mm[0]
    );

    // 导出后再导入：不得二次回退 origin_mm
    let exported = export_ghpv_bytes(&doc)?;
    let (back, _) = parse_ghpv_bytes(&exported, "TANGENT-TEST")?;
    assert!(
        (back.assemblies[0].origin_mm[0] - ap.origin_mm[0]).abs() < 1e-6,
        "再导入不应二次偏移 origin_mm：初次={}，二次={}",
        ap.origin_mm[0],
        back.assemblies[0].origin_mm[0]
    );
    Ok(())
}

#[test]
fn ghpv_nozzle_l2_inner_projection_does_not_hijack_axial_startl() -> Result<(), StorageError> {
    let mut l11b = node(
        3030,
        3,
        "L11B",
        "NozzleFlange",
        &[("dn", "80"), ("pn", "600")],
        &[
            ("att_gbfl_startl", "41060"),
            ("att_gbfl_alf", "160"),
            ("att_gbfl_outl", "1815"),
            ("sso_dns", "80"),
            ("sso_pn", "600"),
        ],
        vec![],
    );
    // 高惠原生 JSON 中 additionalData.L2 中文名是「内伸长度」且值为 0
    if let Some(ad) = l11b["additionalData"].as_object_mut() {
        ad.insert(
            "L2".to_string(),
            serde_json::json!({ "name": "内伸长度", "value": "0" }),
        );
    }
    let doc_json = document(vec![chain(
        "筒体1",
        node(
            1070,
            2,
            "筒体1",
            "Shell",
            &[
                ("f_shelldiameter", "3000"),
                ("g_shellthickness", "44"),
                ("h_shelllength", "57620"),
            ],
            &[],
            vec![],
        ),
        vec![l11b],
    )]);
    let bytes = fixture_zip(doc_json)?;
    let (doc, report) = parse_ghpv_bytes_with_report(&bytes, "L2-FIX")?;
    let att = &doc.assemblies[0].main_chain[0].attachments[0];
    let AttachmentKind::Nozzle {
        axial_offset_mm,
        flange_spec,
        ..
    } = &att.kind
    else {
        return Err(StorageError::Ghpv("L11B 应为 Nozzle".into()));
    };
    assert_eq!(
        *axial_offset_mm, 41060.0,
        "接管轴向定位不得被 L2=0(内伸长度) 劫持"
    );
    assert_eq!(flange_spec.internal_projection_mm, 0.0);
    assert!(
        !report.warnings.iter().any(|w| {
            w.kind == GhpvImportWarningKind::FieldDefaulted && w.detail.contains("接管轴向定位")
        }),
        "att_gbfl_startl 已命中，不应再报接管轴向定位落默认值"
    );
    Ok(())
}

#[test]
fn ghpv_explicit_design_pressure_not_overwritten_and_meta_attachments_handled()
-> Result<(), StorageError> {
    let eq = chain(
        "设备法兰1",
        node(
            1040,
            2,
            "设备法兰1",
            "EquipmentFlange",
            &[
                ("p_Bdflid", "1000"),
                ("q_Bdflod", "1150"),
                ("s_TotalHeight", "120"),
                ("j_Bdflstdpn", "1.6"),
            ],
            &[],
            vec![],
        ),
        vec![],
    );
    let liq = node(
        3570,
        3,
        "水1",
        "Liquid",
        &[("H", "1200")],
        &[
            ("liq_name", "水"),
            ("liq_height", "1200"),
            ("liq_density", "1.0"),
        ],
        vec![],
    );
    let insul = node(
        3580,
        3,
        "INSUL1",
        "Insulation",
        &[],
        &[("insul_thk", "50"), ("insul_density", "0.16")],
        vec![],
    );
    let lvl = node(
        3660,
        3,
        "液位1",
        "Liquidlevel",
        &[],
        &[("Lqdl_hhll", "1800"), ("Lqdl_nll", "1300")],
        vec![],
    );
    let weld = node(
        3130,
        3,
        "焊缝1",
        "WeldedJoint",
        &[("g_sunLength", "23.4")],
        &[],
        vec![],
    );
    let sg = node(
        3600,
        3,
        "视镜1",
        "CircularSightGlass",
        &[],
        &[("CSG_DN", "150"), ("CSG_PN", "0.6"), ("CSG_angle", "90")],
        vec![],
    );
    let shell = chain(
        "筒体1",
        node(
            1070,
            2,
            "筒体1",
            "Shell",
            &[
                ("f_shelldiameter", "1000"),
                ("g_shellthickness", "10"),
                ("h_shelllength", "2000"),
            ],
            &[],
            vec![],
        ),
        vec![liq, insul, lvl, weld, sg],
    );
    let mut root_json = document(vec![eq, shell]);
    root_json["root"]["contrast"] = serde_json::json!({
        "itemno": "E-101",
        "Title": "测试塔",
        "DesignPressureA": "0.6",
        "JOINTEFFA": "0.85（筒体）/1.0（封头）",
        "BASEWINDPRESSURE": "0.85",
        "GROUNDROUGHNESSCLASS": "A",
        "SEISMICINTENSITY": "8",
        "WELDMATERIALSPEC1": "NB/T 47018",
        "WELDMATERIALSPEC2": "NB/T 47015-2023",
        "NDEmethod1A": "RT",
        "NDEpercent1A": "100%",
        "NDEstd1A": "NB/T 47013.2-2015",
        "NDEtechgrd1A": "AB",
        "NDEaccecrit1A": "II",
        "PAINTINGTRANSPORTATION": "NB/T 10558-2021"
    });
    let bytes = fixture_zip(root_json)?;
    let (doc, report) = parse_ghpv_bytes_with_report(&bytes, "E-101")?;
    assert!(
        (doc.meta.design_pressure_a_mpa - 0.6).abs() < 1e-6,
        "显式 DesignPressureA=0.6 不得被 PN=1.6 覆盖"
    );
    assert!(
        (doc.meta.weld_joint_efficiency - 0.85).abs() < 1e-6,
        "JOINTEFFA 复合字符串应解析出 0.85"
    );
    assert_eq!(
        doc.meta
            .extra_params
            .get("基本风压Po(Pa)")
            .map(String::as_str),
        Some("850")
    );
    assert_eq!(
        doc.meta
            .extra_params
            .get("地面粗糙度类别")
            .map(String::as_str),
        Some("A类")
    );
    assert_eq!(
        doc.meta
            .extra_params
            .get("保温层厚度(mm)")
            .map(String::as_str),
        Some("50")
    );
    assert_eq!(
        doc.meta.extra_params.get("焊接规程").map(String::as_str),
        Some("NB/T 47015-2023")
    );
    assert!(doc.meta.extra_params.contains_key("高惠.工作液位.水1"));
    assert!(doc.meta.extra_params.contains_key("高惠.五级液位(mm)"));
    assert!(doc.meta.extra_params.contains_key("高惠.焊缝汇总.焊缝1"));
    // 元数据型附件不应变成虚假接管，筒体上仅保留视镜1
    let shell_atts = &doc.assemblies[0].main_chain[1].attachments;
    assert_eq!(shell_atts.len(), 1);
    assert!(
        matches!(shell_atts[0].kind, AttachmentKind::SightGlass { dn_mm, .. } if (dn_mm - 150.0).abs() < 1e-6)
    );
    assert_eq!(
        report.count_by_kind(GhpvImportWarningKind::UnknownPartType),
        0
    );
    assert!(
        !report
            .warnings
            .iter()
            .any(|w| w.kind == GhpvImportWarningKind::MetadataOverwritten
                && w.detail.contains("设计压力")),
        "显式 DesignPressureA 存在时不得报设计压力覆盖告警"
    );
    Ok(())
}

#[test]
fn ghpv_right_entry_platform_computes_correct_sweep_and_inside_ladder_stays_internal()
-> Result<(), StorageError> {
    let pf_right = node(
        3250,
        3,
        "PF2",
        "TowerPlatform",
        &[
            ("ec_inType", "部分平台-右侧进"),
            ("ed_angle", "225"),
            ("eda_endAngle", "135"),
            ("g_startHeight", "4500"),
            ("i_W", "1000"),
        ],
        &[],
        vec![],
    );
    let inside_ladder = node(
        3460,
        3,
        "内部斜梯1",
        "InsideLadder",
        &[],
        &[
            ("InsideLadder_startL", "2500"),
            ("InsideLadder_alf", "30"),
            ("DInsideLadder_W1", "450"),
            ("InsideLadder_MT", "10"),
        ],
        vec![],
    );
    let doc_json = document(vec![chain(
        "筒体1",
        node(
            1070,
            2,
            "筒体1",
            "Shell",
            &[
                ("f_shelldiameter", "2200"),
                ("g_shellthickness", "16"),
                ("h_shelllength", "8000"),
            ],
            &[],
            vec![],
        ),
        vec![pf_right, inside_ladder],
    )]);
    let bytes = fixture_zip(doc_json)?;
    let (doc, _) = parse_ghpv_bytes_with_report(&bytes, "PLAT-LADDER")?;
    let atts = &doc.assemblies[0].main_chain[0].attachments;
    let AttachmentKind::Platform {
        start_angle_deg,
        sweep_angle_deg,
        ..
    } = &atts[0].kind
    else {
        return Err(StorageError::Ghpv("PF2 应为 Platform".into()));
    };
    assert_eq!(
        (*start_angle_deg, *sweep_angle_deg),
        (135.0, 90.0),
        "右侧进平台包角不得反向计算成 270°"
    );
    assert!(
        matches!(
            atts[1].kind,
            AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: pv_model::InternalBaffleKind::InternalSlopeLadder,
                axial_offset_mm: 2500.0,
                angle_deg: 0.0,
                ..
            }
        ),
        "3460 内部斜梯应映射为容器内件，不得生成壳体外壁梯子"
    );
    assert_eq!(
        doc.get_attachment_extra(atts[1].id).slope_deg,
        30.0,
        "InsideLadder_alf 应存入斜梯倾角 slope_deg"
    );
    Ok(())
}

/// 第二阶段回归：根 contrast 主材预设与工况参数桥接、鞍座方位角/吊耳顶高/封头偏心外伸/平台护栏与梯子安全笼真值对齐
#[test]
fn ghpv_phase2_root_preset_saddles_lugs_heads_and_platform_real_keys() -> Result<(), StorageError> {
    let head = chain(
        "椭圆封头2",
        node(
            1020,
            2,
            "椭圆封头2",
            "EllipHead",
            &[
                ("head_diameter", "2000"),
                ("head_nominal_thk", "16"),
                ("ellipskirtlen", "25"),
            ],
            &[],
            vec![],
        ),
        vec![node(
            3030,
            3,
            "N6",
            "NozzleFlange",
            &[("dn", "100"), ("pn", "25"), ("L1", "666"), ("alf", "270")],
            &[
                ("att_gbfl_outl", "666"),
                ("att_gbfl_e", "600"),
                ("att_gbfl_alf", "270"),
            ],
            vec![],
        )],
    );
    let cyl = chain(
        "筒体1",
        node(
            1070,
            2,
            "筒体1",
            "Shell",
            &[
                ("f_shelldiameter", "2000"),
                ("g_shellthickness", "16"),
                ("h_shelllength", "3800"),
            ],
            &[],
            vec![],
        ),
        vec![
            node(
                3060,
                3,
                "侧壁式吊耳1",
                "SideLug",
                &[],
                &[
                    ("sp_LiftingLoad", "10"),
                    ("sp_shh", "3800"),
                    ("sp_h", "200"),
                    ("sp_start_angle", "0"),
                    ("sp_l2", "197"),
                ],
                vec![],
            ),
            node(
                3050,
                3,
                "顶鞍座1",
                "Saddle",
                &[("p_SaddleLoc", "600"), ("j_BaseplateWidth", "170")],
                &[
                    ("az_angle", "0"),
                    ("az_coverang", "120"),
                    ("g_Specification", "BI 273-F"),
                ],
                vec![],
            ),
            node(
                3520,
                3,
                "卧式容器平台1",
                "HorizPlatform",
                &[("f_Distance", "700")],
                &[
                    ("HCP_H", "700"),
                    (
                        "HCP_platformInformation",
                        "0|750|1*4000|750|1*4000|-750|1*0|-750|1",
                    ),
                    ("ld_hrHeight", "1190"),
                ],
                vec![],
            ),
            node(
                3240,
                3,
                "L1",
                "Ladder",
                &[
                    ("g_startHeight", "0"),
                    ("h_endHeight", "3000"),
                    ("ed_angle", "90"),
                    ("pv_ladder_standard", "GB 4053.1-2025"),
                    ("pv_ladder_fall_arrester", "1"),
                    ("pv_ladder_platforms", "1200,2400"),
                ],
                &[("ld_W", "500"), ("ld_isHavePCH", "0")],
                vec![],
            ),
            node(
                3010,
                3,
                "A型支腿1",
                "Leg",
                &[],
                &[
                    ("LegType", "C"),
                    ("leg_H0", "950"),
                    ("leg_num", "6"),
                    ("leg_aq", "200"),
                    ("leg_toweldline", "50"),
                    ("leg_startangle", "30"),
                    ("leg_withPad", "1"),
                ],
                vec![],
            ),
            node(
                3020,
                3,
                "耳座1",
                "EarLug",
                &[],
                &[
                    ("ear_lug_position", "2350"),
                    ("ear_lug_count", "2"),
                    ("ear_lug_start_angle", "90"),
                ],
                vec![],
            ),
        ],
    );

    let mut root_json = document(vec![head, cyl]);
    root_json["root"]["contrast"] = serde_json::json!({
        "itemno": "V-202",
        "Title": "精馏塔",
        "DesignPressureA": "1.2",
        "SEISMICINTENSITY": "不设防",
        "InsulationLayerA": "1",
        "insuthicknessA": "60",
        "siteclass": "Ⅱ",
        "SNOWLOAD": "450",
        "WorkingPressureA": "0.9",
        "WorkingTemperatureA": "85",
        "fillfactorA": "0.88",
        "pwhtA": "需要",
        "FLUIDPROPERTYANDTYPEA": "轻度危害，易爆",
        "REGULATIONCN": "TSG 21-2016",
        "mtplatenameA": "S30408",
        "mtpipenameA": "S30408",
        "mtforgingnameA": "16Mn",
        "mtforgingclassA": "Ⅲ",
        "mtstudnameA": "35CrMoA",
        "mtgasketnameA": "缠绕垫S30408+柔性石墨",
        "mtstructureplatenameA": "Q235B",
        "mtTube_Name": "S31603"
    });
    let bytes = fixture_zip(root_json)?;
    let (doc, report) = parse_ghpv_bytes_with_report(&bytes, "V-202")?;

    // 1. 根 contrast 主材预设与扩展工程键
    assert_eq!(doc.meta.material_preset.shell_plate, "S30408");
    assert_eq!(doc.meta.material_preset.flange_forging, "16MnⅢ");
    assert_eq!(doc.meta.material_preset.internal_part, "S31603");
    assert_eq!(
        doc.meta
            .extra_params
            .get("保温层厚度(mm)")
            .map(String::as_str),
        Some("60")
    );
    assert_eq!(
        doc.meta.extra_params.get("场地类别").map(String::as_str),
        Some("Ⅱ类")
    );
    assert_eq!(
        doc.meta.extra_params.get("充装系数").map(String::as_str),
        Some("0.88")
    );
    assert_eq!(
        doc.meta.extra_params.get("介质特性").map(String::as_str),
        Some("轻度危害，易爆")
    );

    // 2. 封头接管 N6 不误加母壳半径 (1016)
    let n6 = &doc.assemblies[0].main_chain[0].attachments[0];
    assert!(
        matches!(n6.kind, AttachmentKind::Nozzle { projection_mm, .. } if (projection_mm - 666.0).abs() < 1e-6),
        "封头接管 N6 外伸应保持 666mm：{:?}",
        n6.kind
    );

    // 3. 筒体附件真值：吊耳 / 顶鞍座 / 卧式平台 / 梯子 / 支腿 / 耳座
    let atts = &doc.assemblies[0].main_chain[1].attachments;
    assert!(matches!(
        atts[0].kind,
        AttachmentKind::LiftingLug { axial_offset_mm, .. } if (axial_offset_mm - 3600.0).abs() < 1e-6
    ));
    assert!(matches!(
        &atts[1].kind,
        AttachmentKind::Saddle { spec, .. } if (spec.angle_deg - 0.0).abs() < 1e-6
    ));
    assert!(matches!(
        atts[2].kind,
        AttachmentKind::Platform { width_mm, guardrail_height_mm, is_horizontal_vessel: true, .. }
            if (width_mm - 1500.0).abs() < 1e-6 && (guardrail_height_mm - 1190.0).abs() < 1e-6
    ));
    assert!(matches!(
        &atts[3].kind,
        AttachmentKind::Ladder {
            has_safety_cage: false,
            has_fall_arrester: true,
            intermediate_platform_elevations_mm,
            standard_code,
            ..
        } if *intermediate_platform_elevations_mm == vec![675.0, 1875.0]
            && standard_code == "GB 4053.1-2025"
    ));
    assert!(matches!(
        atts[4].kind,
        AttachmentKind::SupportLeg { leg_type: LegType::TypeC, count: 6, leg_height_mm, .. }
            if (leg_height_mm - 950.0).abs() < 1e-6
    ));
    assert!(matches!(
        atts[5].kind,
        AttachmentKind::SupportLug { axial_offset_mm, count: 2, start_angle_deg, .. }
            if (axial_offset_mm - 2350.0).abs() < 1e-6 && (start_angle_deg - 90.0).abs() < 1e-6
    ));

    // 审计：上述附件均已命中真实高惠键，不应再报对应字段默认/护栏高度/安全笼假定常数
    assert!(
        !report
            .warnings
            .iter()
            .any(|w| w.detail.contains("平台护栏高度固定 1050"))
    );
    assert!(
        !report
            .warnings
            .iter()
            .any(|w| w.detail.contains("吊耳定位/角度/外伸"))
    );
    assert!(
        !report
            .warnings
            .iter()
            .any(|w| w.detail.contains("梯子角度或安全笼"))
    );

    // 导出往返保留顶鞍座 0° / 护栏 1190 / 梯子无安全笼 / 主材预设
    let exported = export_ghpv_bytes(&doc)?;
    let (back, _) = parse_ghpv_bytes_with_report(&exported, "V-202")?;
    let back_atts = &back.assemblies[0].main_chain[1].attachments;
    assert!(matches!(
        &back_atts[1].kind,
        AttachmentKind::Saddle { spec, .. } if spec.angle_deg.abs() < 1e-6
    ));
    assert!(matches!(
        back_atts[2].kind,
        AttachmentKind::Platform { guardrail_height_mm, is_horizontal_vessel: true, .. }
            if (guardrail_height_mm - 1190.0).abs() < 1e-6
    ));
    assert!(matches!(
        &back_atts[3].kind,
        AttachmentKind::Ladder {
            has_safety_cage: false,
            has_fall_arrester: true,
            intermediate_platform_elevations_mm,
            standard_code,
            ..
        } if *intermediate_platform_elevations_mm == vec![675.0, 1875.0]
            && standard_code == "GB 4053.1-2025"
    ));

    // 端盖/平盖 (1130) 与罐顶 (1190) 轴向接管导入导出对称保持外伸不误加/扣母壳半径
    let cover_head = chain(
        "平盖1",
        node(
            1130,
            2,
            "平盖1",
            "FlatCover",
            &[("fh_Dc", "1200"), ("fh_deth", "20")],
            &[],
            vec![],
        ),
        vec![node(
            3030,
            3,
            "N_COVER",
            "Nozzle",
            &[("dn", "100"), ("att_gbfl_outl", "450")],
            &[("att_gbfl_outl", "450"), ("att_gbfl_startl", "0")],
            vec![],
        )],
    );
    let roof_head = chain(
        "罐顶1",
        node(
            1190,
            2,
            "罐顶1",
            "TankRoof",
            &[
                ("TankRoof_Dome_D1", "2400"),
                ("TankRoof_Type", "自支撑拱顶"),
            ],
            &[],
            vec![],
        ),
        vec![node(
            3030,
            3,
            "N_ROOF",
            "Nozzle",
            &[("dn", "150"), ("att_gbfl_outl", "520")],
            &[("att_gbfl_outl", "520"), ("att_gbfl_startl", "0")],
            vec![],
        )],
    );
    let cap_bytes = fixture_zip(document(vec![cover_head, roof_head]))?;
    let (cap_doc, _) = parse_ghpv_bytes_with_report(&cap_bytes, "CAP-SYM")?;
    let cover_noz = &cap_doc.assemblies[0].main_chain[0].attachments[0];
    let roof_noz = &cap_doc.assemblies[0].main_chain[1].attachments[0];
    assert!(
        matches!(cover_noz.kind, AttachmentKind::Nozzle { projection_mm, .. } if (projection_mm - 450.0).abs() < 1e-6),
        "平盖接管导入应保持 450mm：{:?}",
        cover_noz.kind
    );
    assert!(
        matches!(roof_noz.kind, AttachmentKind::Nozzle { projection_mm, .. } if (projection_mm - 520.0).abs() < 1e-6),
        "罐顶接管导入应保持 520mm：{:?}",
        roof_noz.kind
    );
    let cap_exported = export_ghpv_bytes(&cap_doc)?;
    let (cap_back, _) = parse_ghpv_bytes_with_report(&cap_exported, "CAP-SYM")?;
    assert!(matches!(
        cap_back.assemblies[0].main_chain[0].attachments[0].kind,
        AttachmentKind::Nozzle { projection_mm, .. } if (projection_mm - 450.0).abs() < 1e-6
    ));
    assert!(matches!(
        cap_back.assemblies[0].main_chain[1].attachments[0].kind,
        AttachmentKind::Nozzle { projection_mm, .. } if (projection_mm - 520.0).abs() < 1e-6
    ));
    Ok(())
}

#[test]
fn roundtrip_preserves_skew_tilt_user_params_and_node_design_cond()
-> Result<(), Box<dyn std::error::Error>> {
    let mut doc = pv_model::presets::preset_3e_128_kettle_exchanger();
    doc.meta
        .extra_params
        .insert("__user.项目装置".to_string(), "120万吨加氢裂化".to_string());

    let (mc_idx, att_idx) = doc.assemblies[0]
        .main_chain
        .iter()
        .enumerate()
        .find_map(|(mi, mc)| {
            mc.attachments
                .iter()
                .position(|a| matches!(a.kind, AttachmentKind::Nozzle { .. }))
                .map(|ai| (mi, ai))
        })
        .ok_or("预设文档中未找到带接管的主构件")?;

    let mc_id = doc.assemblies[0].main_chain[mc_idx].id;
    let mut cond = pv_model::ComponentDesignCondition::from_project_meta(&doc.meta);
    cond.override_enabled = true;
    cond.design_internal_p_mpa = 3.25;
    cond.mill_tolerance_mm = 0.8;
    cond.long_weld_phi = 1.0;
    doc.set_design_cond(mc_id, &cond);

    if let AttachmentKind::Nozzle { flange_spec, .. } =
        &mut doc.assemblies[0].main_chain[mc_idx].attachments[att_idx].kind
    {
        flange_spec.eccentricity_mm = 125.0;
        flange_spec.tilt_angle_deg = 120.0;
    }

    let ghpv_bytes = export_ghpv_bytes(&doc)?;
    let (back, _) = parse_ghpv_bytes_with_report(&ghpv_bytes, "ROUNDTRIP-EX")?;

    assert_eq!(
        back.meta
            .extra_params
            .get("__user.项目装置")
            .map(String::as_str),
        Some("120万吨加氢裂化")
    );
    let back_mc_id = back.assemblies[0].main_chain[mc_idx].id;
    let back_cond = back.get_design_cond(back_mc_id);
    assert!(back_cond.override_enabled);
    assert!((back_cond.design_internal_p_mpa - 3.25).abs() < 1e-6);
    assert!((back_cond.mill_tolerance_mm - 0.8).abs() < 1e-6);
    assert!((back_cond.long_weld_phi - 1.0).abs() < 1e-6);

    let back_noz = &back.assemblies[0].main_chain[mc_idx].attachments[att_idx].kind;
    assert!(matches!(
        back_noz,
        AttachmentKind::Nozzle { flange_spec, .. }
            if (flange_spec.eccentricity_mm - 125.0).abs() < 1e-6
                && (flange_spec.tilt_angle_deg - 120.0).abs() < 1e-6
    ));
    Ok(())
}

fn is_valid_ghpv_point3(val: Option<&serde_json::Value>) -> bool {
    let Some(v) = val else {
        return false;
    };
    if let Some(obj) = v.as_object() {
        return ["x", "y", "z"]
            .into_iter()
            .all(|axis| obj.get(axis).and_then(serde_json::Value::as_f64).is_some());
    }
    v.as_array()
        .is_some_and(|arr| arr.len() == 3 && arr.iter().all(|item| item.as_f64().is_some()))
}

fn validate_native_node_json(
    node: &serde_json::Value,
    sibling_main_id: Option<&str>,
    file_tag: &str,
) -> Result<(), String> {
    let pt = node.get("partType").and_then(serde_json::Value::as_u64);
    let kind = node.get("kind").and_then(serde_json::Value::as_u64);
    let node_name = node
        .get("name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("<unnamed>");
    if pt != Some(1000) {
        let pk = node
            .get("partKey")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        if pk.is_empty() {
            return Err(format!(
                "{file_tag} 节点 {node_name} (pt={pt:?}) 缺少 partKey"
            ));
        }
        let guid = node
            .get("partGUID")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        if guid.len() != 36 || !guid.contains('-') {
            return Err(format!(
                "{file_tag} 节点 {node_name} partGUID 非合法 UUID: {guid}"
            ));
        }
        let mid = node
            .get("moduleId")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        if mid.is_empty() {
            return Err(format!("{file_tag} 节点 {node_name} 缺少 moduleId"));
        }
        for ax_key in ["displayAx3_Loc", "displayAx3_Dir", "displayAx3_XDir"] {
            if !is_valid_ghpv_point3(node.get(ax_key)) {
                return Err(format!("{file_tag} 节点 {node_name} 缺少三维向量 {ax_key}"));
            }
        }
        if kind == Some(3) {
            let owner = node
                .get("ownerId")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            if owner.is_empty() {
                return Err(format!("{file_tag} 附件节点 {node_name} 缺少 ownerId"));
            }
            if let Some(exp) = sibling_main_id
                && owner != exp
            {
                return Err(format!(
                    "{file_tag} 附件节点 {node_name} ownerId={owner} 不匹配同级主构件 {exp}"
                ));
            }
        }
        let ct = node
            .get("contrast")
            .and_then(serde_json::Value::as_object)
            .ok_or_else(|| format!("{file_tag} 节点 {node_name} 缺少 contrast 对象"))?;
        if ct.get("hasValue").and_then(serde_json::Value::as_str) != Some("1") {
            return Err(format!(
                "{file_tag} 节点 {node_name} contrast 缺少 hasValue=1"
            ));
        }
        for k in ct.keys() {
            if k.starts_with("__") || k.starts_with("PV_") {
                return Err(format!(
                    "{file_tag} 节点 {node_name} contrast 泄露内部键: {k}"
                ));
            }
        }
    }
    if let Some(children) = node.get("children").and_then(serde_json::Value::as_array) {
        let child_main_id = children
            .iter()
            .find(|c| c.get("kind").and_then(serde_json::Value::as_u64) == Some(2))
            .and_then(|c| c.get("id"))
            .and_then(serde_json::Value::as_str);
        for ch in children {
            validate_native_node_json(ch, child_main_id, file_tag)?;
        }
    }
    Ok(())
}

fn find_first_node_by_pt(
    nodes: &[serde_json::Value],
    target_pt: u64,
) -> Option<&serde_json::Value> {
    for n in nodes {
        if n.get("partType").and_then(serde_json::Value::as_u64) == Some(target_pt) {
            return Some(n);
        }
        if let Some(children) = n.get("children").and_then(serde_json::Value::as_array)
            && let Some(found) = find_first_node_by_pt(children, target_pt)
        {
            return Some(found);
        }
    }
    None
}

fn collect_part_types(nodes: &[serde_json::Value], out: &mut std::collections::BTreeSet<u64>) {
    for n in nodes {
        if let Some(pt) = n.get("partType").and_then(serde_json::Value::as_u64)
            && pt != 1000
        {
            out.insert(pt);
        }
        if let Some(children) = n.get("children").and_then(serde_json::Value::as_array) {
            collect_part_types(children, out);
        }
    }
}

#[test]
fn ghpv_native_export_schema_contract_and_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Read;

    let mut doc = pv_model::presets::preset_3e_128_kettle_exchanger();
    doc.meta
        .extra_params
        .insert("__user.工程项目".to_string(), "百万吨乙烯装置".to_string());

    let (mc_idx, att_idx) = doc.assemblies[0]
        .main_chain
        .iter()
        .enumerate()
        .find_map(|(mi, mc)| {
            mc.attachments
                .iter()
                .position(|a| matches!(a.kind, AttachmentKind::Nozzle { .. }))
                .map(|ai| (mi, ai))
        })
        .ok_or("预设文档中未找到带接管的主构件")?;

    let mc_id = doc.assemblies[0].main_chain[mc_idx].id;
    let mut cond = pv_model::ComponentDesignCondition::from_project_meta(&doc.meta);
    cond.override_enabled = true;
    cond.design_internal_p_mpa = 2.85;
    doc.set_design_cond(mc_id, &cond);

    if let AttachmentKind::Nozzle {
        flange_spec,
        has_repad,
        ..
    } = &mut doc.assemblies[0].main_chain[mc_idx].attachments[att_idx].kind
    {
        flange_spec.eccentricity_mm = 80.0;
        flange_spec.tilt_angle_deg = 115.0;
        *has_repad = true;
    }

    let custom_id = doc.alloc_id();
    doc.assemblies[0].main_chain[mc_idx]
        .attachments
        .push(pv_model::Attachment {
            id: custom_id,
            name: "现场控制箱".to_string(),
            kind: AttachmentKind::CustomPart {
                part_no: "STD-BOX-99".to_string(),
                shape: pv_model::CustomPartShape::Box {
                    length_mm: 240.0,
                    width_mm: 180.0,
                    height_mm: 120.0,
                },
                axial_offset_mm: 600.0,
                angle_deg: 45.0,
                radial_offset_mm: 0.0,
                rot_deg: [0.0; 3],
                override_weight_kg: Some(15.5),
                is_purchased: true,
                remark: "外购仪表箱".to_string(),
            },
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            visual: pv_model::PartVisual::rgb(90, 140, 200),
            mfg: pv_model::MfgStatus::default(),
        });

    let fake_png = b"\x89PNG\r\n\x1a\nNATIVE_PREVIEW_TEST_BYTES";
    let ghpv_bytes = export_ghpv_bytes_with_preview(&doc, Some(fake_png))?;

    let mut archive = ZipArchive::new(Cursor::new(&ghpv_bytes))?;
    let mut png_bytes = Vec::new();
    archive
        .by_name("preview/viewport.png")?
        .read_to_end(&mut png_bytes)?;
    assert_eq!(png_bytes.as_slice(), fake_png);

    let mut json_raw = String::new();
    archive
        .by_name("document.json")?
        .read_to_string(&mut json_raw)?;
    assert!(
        !json_raw.contains("\"customData\""),
        "原生导出不得再输出 customData 字段"
    );
    assert!(
        json_raw.contains("\"userDefData\""),
        "原生导出必须使用 userDefData 字段"
    );

    let root_val: serde_json::Value = serde_json::from_str(&json_raw)?;
    assert_eq!(root_val["geometry"]["format"].as_str(), Some("none"));
    assert_eq!(root_val["geometry"]["shapeCount"].as_u64(), Some(0));

    let root_node = root_val
        .get("root")
        .ok_or("缺少 document.json 顶层 root 节点")?;
    let root_ct = root_node["contrast"]
        .as_object()
        .ok_or("缺少 root.contrast")?;
    assert!(
        root_ct.len() >= 200,
        "root.contrast 应包含 200+ 高惠标准工程键，实际为 {}",
        root_ct.len()
    );
    for k in root_ct.keys() {
        assert!(
            !k.starts_with("__") && !k.starts_with("PV_"),
            "root.contrast 不得泄露内部键: {k}"
        );
    }
    assert_eq!(
        root_node["userDefData"]["__user.工程项目"].as_str(),
        Some("百万吨乙烯装置")
    );

    let assemblies = root_node["children"]
        .as_array()
        .ok_or("缺少 root.children 装配列表")?;
    for ap in assemblies {
        validate_native_node_json(ap, None, "NATIVE-CONTRACT")?;
    }

    let ts_node = find_first_node_by_pt(assemblies, 1090).ok_or("缺少管板(1090)节点")?;
    let ts_ct = ts_node["contrast"].as_object().ok_or("管板缺少 contrast")?;
    for key in ["bem_od", "bem_tbsh_thk", "k_", "j_"] {
        assert!(ts_ct.contains_key(key), "管板 contrast 缺少 {key}");
    }

    let tb_node = find_first_node_by_pt(assemblies, 3140).ok_or("缺少管束(3140)节点")?;
    let tb_ct = tb_node["contrast"].as_object().ok_or("管束缺少 contrast")?;
    for key in [
        "tubelimitcircle",
        "bem_tube_len",
        "tube_thk",
        "BaffleA_number",
    ] {
        assert!(tb_ct.contains_key(key), "管束 contrast 缺少 {key}");
    }

    let noz_node = find_first_node_by_pt(assemblies, 3030).ok_or("缺少接管(3030)节点")?;
    let noz_ct = noz_node["contrast"]
        .as_object()
        .ok_or("接管缺少 contrast")?;
    for key in ["att_gbfl_alf", "att_gbfl_reintp", "center_projection_mm"] {
        assert!(noz_ct.contains_key(key), "接管 contrast 缺少 {key}");
    }

    let (back, _) = parse_ghpv_bytes_with_report(&ghpv_bytes, "NATIVE-RT")?;
    assert_eq!(
        back.meta
            .extra_params
            .get("__user.工程项目")
            .map(String::as_str),
        Some("百万吨乙烯装置")
    );
    let back_mc_id = back.assemblies[0].main_chain[mc_idx].id;
    let back_cond = back.get_design_cond(back_mc_id);
    assert!(back_cond.override_enabled);
    assert!((back_cond.design_internal_p_mpa - 2.85).abs() < 1e-6);

    let has_custom = back.assemblies[0].main_chain[mc_idx]
        .attachments
        .iter()
        .any(|a| {
            matches!(
                &a.kind,
                AttachmentKind::CustomPart {
                    part_no,
                    override_weight_kg: Some(w),
                    ..
                } if part_no == "STD-BOX-99" && (*w - 15.5).abs() < 1e-6
            )
        });
    assert!(has_custom, "扩展 CustomPart 经过原生导出重导后应无损还原");
    Ok(())
}

#[test]
fn ghpv_all_reference_models_export_native_schema_preserved()
-> Result<(), Box<dyn std::error::Error>> {
    use std::io::Read;

    let ref_dir =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../高惠资料/2.1模型参考");
    if !ref_dir.is_dir() {
        return Ok(());
    }
    let mut entries: Vec<std::path::PathBuf> = std::fs::read_dir(&ref_dir)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("ghpv"))
        })
        .collect();
    entries.sort();

    let special_main_pts: [u64; 7] = [1060, 1100, 1120, 1210, 1260, 1270, 1280];
    let mut checked = 0usize;
    for path in entries {
        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown.ghpv");
        let orig_bytes = std::fs::read(&path)?;
        if orig_bytes.len() < 4 || &orig_bytes[..2] != b"PK" {
            continue;
        }
        let mut orig_zip = ZipArchive::new(Cursor::new(&orig_bytes))?;
        let mut orig_json_raw = String::new();
        orig_zip
            .by_name("document.json")?
            .read_to_string(&mut orig_json_raw)?;
        let orig_val: serde_json::Value = serde_json::from_str(&orig_json_raw)?;
        let mut orig_pts = std::collections::BTreeSet::new();
        if let Some(aps) = orig_val
            .get("root")
            .and_then(|r| r.get("children"))
            .and_then(serde_json::Value::as_array)
        {
            collect_part_types(aps, &mut orig_pts);
        }

        let doc = load_ghpv(&path)?;
        let exported = export_ghpv_bytes(&doc)?;
        let mut exp_zip = ZipArchive::new(Cursor::new(&exported))?;
        let mut exp_json_raw = String::new();
        exp_zip
            .by_name("document.json")?
            .read_to_string(&mut exp_json_raw)?;
        assert!(
            !exp_json_raw.contains("\"customData\""),
            "{fname} 导出仍然包含 customData"
        );
        let exp_val: serde_json::Value = serde_json::from_str(&exp_json_raw)?;
        let exp_root = exp_val
            .get("root")
            .ok_or_else(|| format!("{fname} 导出缺少顶层 root"))?;
        let root_ct = exp_root["contrast"]
            .as_object()
            .ok_or_else(|| format!("{fname} 导出缺少 root.contrast"))?;
        assert!(
            root_ct.len() >= 200,
            "{fname} root.contrast 键数不足 200: {}",
            root_ct.len()
        );
        for k in root_ct.keys() {
            assert!(
                !k.starts_with("__") && !k.starts_with("PV_"),
                "{fname} root.contrast 泄露内部键: {k}"
            );
        }
        let exp_aps = exp_root["children"]
            .as_array()
            .ok_or_else(|| format!("{fname} 导出缺少 root.children"))?;
        for ap in exp_aps {
            validate_native_node_json(ap, None, fname)?;
        }

        let mut exp_pts = std::collections::BTreeSet::new();
        collect_part_types(exp_aps, &mut exp_pts);
        for pt in special_main_pts {
            if orig_pts.contains(&pt) {
                assert!(
                    exp_pts.contains(&pt),
                    "{fname} 原生细分主构件 partType={pt} 导出后丢失/退化！exp_pts={exp_pts:?}"
                );
            }
        }
        checked += 1;
    }
    assert!(checked >= 50, "预期至少校验 50 个参考包，实际 {checked}");
    Ok(())
}

#[test]
fn nozzle_mating_fasteners_and_manhole_blind_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    use pv_model::{
        AssemblyPoint, Attachment, AttachmentKind, LiningSpec, MainComponent, MainComponentKind,
        NozzleFlangeSpec, Orientation, PartVisual, ProjectMeta, PvDocument, WorkMode,
    };

    let mut doc = PvDocument {
        schema_version: 1,
        title: "FASTENER-GHPV-RT".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta::default(),
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 1,
        standard_snapshot: None,
    };
    let ap_id = doc.alloc_id();
    let shell_id = doc.alloc_id();
    let n1_id = doc.alloc_id();
    let m1_id = doc.alloc_id();

    let shell = MainComponent {
        id: shell_id,
        name: "筒体1".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 1200.0,
            thickness_mm: 12.0,
            length_mm: 2400.0,
        },
        visual: PartVisual::default(),
        mfg: pv_model::MfgStatus::default(),
        attachments: vec![
            Attachment {
                id: n1_id,
                name: "N1".to_string(),
                kind: AttachmentKind::Nozzle {
                    dn_mm: 150.0,
                    projection_mm: 850.0,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 600.0,
                    angle_deg: 0.0,
                    has_repad: false,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    flange_spec: NozzleFlangeSpec {
                        has_blind_flange: false,
                        has_mating_fasteners: true,
                        ..NozzleFlangeSpec::default()
                    },
                },
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                visual: PartVisual::rgb(78, 188, 118),
                mfg: pv_model::MfgStatus::default(),
            },
            Attachment {
                id: m1_id,
                name: "M1".to_string(),
                kind: AttachmentKind::Nozzle {
                    dn_mm: 450.0,
                    projection_mm: 850.0,
                    wall_thickness_mm: 12.0,
                    axial_offset_mm: 1400.0,
                    angle_deg: 180.0,
                    has_repad: true,
                    pn_mpa: 1.6,
                    is_manhole: true,
                    flange_spec: NozzleFlangeSpec {
                        has_blind_flange: false,
                        has_mating_fasteners: false,
                        ..NozzleFlangeSpec::default()
                    },
                },
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                visual: PartVisual::rgb(78, 188, 118),
                mfg: pv_model::MfgStatus::default(),
            },
        ],
    };
    doc.assemblies = vec![AssemblyPoint {
        id: ap_id,
        name: "主装配点".to_string(),
        origin_mm: [0.0; 3],
        orientation: Orientation::Vertical,
        custom_frame: None,
        main_chain: vec![shell],
    }];

    let bytes = export_ghpv_bytes(&doc)?;
    let (back, _) = parse_ghpv_bytes_with_report(&bytes, "FASTENER-GHPV-RT")?;
    let back_shell = &back.assemblies[0].main_chain[0];
    let back_n1 = back_shell
        .attachments
        .iter()
        .find(|a| a.name == "N1")
        .ok_or("缺少 N1")?;
    let AttachmentKind::Nozzle {
        flange_spec: n1_fs,
        is_manhole: n1_mh,
        ..
    } = &back_n1.kind
    else {
        return Err("N1 应为接管".into());
    };
    assert!(!n1_mh);
    assert!(!n1_fs.has_blind_flange);
    assert!(
        n1_fs.has_mating_fasteners,
        "pv_mating_fasteners 应完整往返保真"
    );
    assert!(n1_fs.has_effective_gasket_and_bolts(*n1_mh));

    let back_m1 = back_shell
        .attachments
        .iter()
        .find(|a| a.name == "M1")
        .ok_or("缺少 M1")?;
    let AttachmentKind::Nozzle {
        flange_spec: m1_fs,
        is_manhole: m1_mh,
        ..
    } = &back_m1.kind
    else {
        return Err("M1 应为接管".into());
    };
    assert!(*m1_mh);
    assert!(m1_fs.has_effective_blind_flange(*m1_mh));
    assert!(m1_fs.has_effective_gasket_and_bolts(*m1_mh));
    Ok(())
}

#[test]
fn ghpv_rejects_solidcraft_sc_archive_with_clear_message() -> Result<(), Box<dyn std::error::Error>>
{
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default();
        zip.start_file("container.json", opts)?;
        zip.write_all(br#"{"format":"solidcraft-container/1"}"#)?;
        zip.start_file("document.json", opts)?;
        zip.write_all(br#"{"format":"solidcraft/69","name":"test"}"#)?;
        zip.finish()?;
    }

    let err = parse_ghpv_bytes_with_report(&cursor.into_inner(), "test.sc")
        .err()
        .ok_or("应当拒绝 SolidCraft .sc 归档")?;
    let msg = err.to_string();
    assert!(
        msg.contains("SolidCraft") && !msg.contains("缺少根节点 root"),
        "应返回明确的 SolidCraft 格式提示而非缺少 root：{msg}"
    );
    Ok(())
}

/// T0/T1：GHPV 原生英文键经 typed accessor 导入，导出后再次导入值不漂移
#[test]
fn tech_spec_ghpv_english_keys_roundtrip_via_accessor() -> Result<(), StorageError> {
    let mut root_json = document(vec![chain(
        "筒体1",
        node(
            1070,
            2,
            "筒体1",
            "Shell",
            &[
                ("f_shelldiameter", "1000"),
                ("g_shellthickness", "6"),
                ("h_shelllength", "2200"),
            ],
            &[],
            vec![],
        ),
        vec![],
    )]);
    root_json["root"]["contrast"] = serde_json::json!({
        "WorkingPressureA": "0.9",
        "WorkingTemperatureA": "85",
        "pwhtA": "需要",
        "LEAKAGETESTINGA": "气密性试验 0.6MPa",
        "insumaterialA": "岩棉",
        "insuthicknessA": "90",
        "MEDIUMPHASE": "liquid_below_boiling_point",
        "MEDIUMGROUP": "group2",
        "DESIGNLIFENOTE": "15年（不含衬里）",
        "SUPERVISIONNOTE": "按压力容器设计制造，但不属于压力容器",
        "FILLERINFO": "金属丝网填料",
        "NDEmethod1A": "RT",
        "NDEpercent1A": "20%",
        "NDEstd1A": "NB/T 47013.2-2015",
        "NDEtechgrd1A": "AB",
        "NDEaccecrit1A": "II"
    });
    let bytes = fixture_zip(root_json)?;
    let (doc, _) = parse_ghpv_bytes_with_report(&bytes, "T-301")?;

    assert_eq!(doc.meta.working_pressure_mpa(), Some(0.9));
    assert_eq!(doc.meta.working_temp_c(), Some(85.0));
    assert_eq!(doc.meta.pwht(), Some("需要"));
    assert_eq!(doc.meta.leak_test(), Some("气密性试验 0.6MPa"));
    assert_eq!(doc.meta.insulation_material(), Some("岩棉"));
    assert_eq!(doc.meta.insulation_thickness_mm(), Some(90.0));
    assert_eq!(
        doc.meta.medium_phase(),
        Some(TechSpecMediumPhase::LiquidBelowBoilingPoint)
    );
    assert_eq!(
        doc.meta.tsg21_medium_group(),
        Some(TechSpecMediumGroup::Group2General)
    );
    assert_eq!(doc.meta.design_life_note(), Some("15年（不含衬里）"));
    assert_eq!(
        doc.meta.supervision_note(),
        Some("按压力容器设计制造，但不属于压力容器")
    );
    assert_eq!(doc.meta.filler_info(), Some("金属丝网填料"));
    let ndt = doc.meta.ndt_requirement().unwrap_or("");
    assert!(
        ndt.contains("RT") && ndt.contains("20%"),
        "NDT 组合键: {ndt}"
    );
    assert_eq!(
        doc.meta.extra_params.get("无损检测").map(String::as_str),
        Some(ndt),
        "图纸读取的「无损检测」键应与弹窗键同值"
    );

    // 标准中文键由 accessor 同步写出，旧消费者无需改动
    assert_eq!(
        doc.meta
            .extra_params
            .get("工作压力(MPa)")
            .map(String::as_str),
        Some("0.9")
    );

    let exported = export_ghpv_bytes(&doc)?;
    let (back, _) = parse_ghpv_bytes_with_report(&exported, "T-301")?;
    assert_eq!(back.meta.working_pressure_mpa(), Some(0.9));
    assert_eq!(back.meta.working_temp_c(), Some(85.0));
    assert_eq!(back.meta.pwht(), Some("需要"));
    assert_eq!(back.meta.leak_test(), Some("气密性试验 0.6MPa"));
    assert_eq!(back.meta.insulation_material(), Some("岩棉"));
    assert_eq!(back.meta.insulation_thickness_mm(), Some(90.0));
    assert_eq!(
        back.meta.medium_phase(),
        Some(TechSpecMediumPhase::LiquidBelowBoilingPoint)
    );
    assert_eq!(
        back.meta.tsg21_medium_group(),
        Some(TechSpecMediumGroup::Group2General)
    );
    assert_eq!(back.meta.filler_info(), Some("金属丝网填料"));
    Ok(())
}

/// T0/T1：仅有旧中文键的文档（无类型化字段）导出 .ghpv 后，GHPV 英文键有值且回读一致
#[test]
fn legacy_chinese_tech_spec_keys_survive_ghpv_export() -> Result<(), StorageError> {
    let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
    doc.meta.working_pressure_mpa = None;
    doc.meta.working_temp_c = None;
    doc.meta.extra_params.remove("无损检测要求");
    doc.meta
        .extra_params
        .insert("工作压力(MPa)".into(), "0.75".into());
    doc.meta
        .extra_params
        .insert("工作温度(℃)".into(), "110".into());
    doc.meta
        .extra_params
        .insert("无损检测".into(), "RT 100% II级".into());
    doc.meta
        .extra_params
        .insert("泄漏试验".into(), "盛水试漏 48h".into());
    doc.meta
        .extra_params
        .insert("保温材料".into(), "岩棉".into());
    doc.meta
        .extra_params
        .insert("设计年限备注".into(), "15年（不含衬里）".into());
    doc.meta.extra_params.insert(
        "监检说明".into(),
        "按压力容器设计制造但不属于压力容器".into(),
    );
    doc.meta
        .extra_params
        .insert("填料信息".into(), "阶梯环填料".into());

    assert_eq!(doc.meta.working_pressure_mpa(), Some(0.75));
    assert_eq!(doc.meta.ndt_requirement(), Some("RT 100% II级"));

    let exported = export_ghpv_bytes(&doc)?;
    let (back, _) = parse_ghpv_bytes_with_report(&exported, "V-401")?;
    assert_eq!(back.meta.working_pressure_mpa(), Some(0.75));
    assert_eq!(back.meta.working_temp_c(), Some(110.0));
    // GHPV 根 contrast 始终携带 NDE 原生字段（schema 骨架默认 RT / 100% /
    // NB/T 47013.2-2015 / AB / II）。导入时 bridge_ghpv_root_engineering_params
    // 按规范把多键合并为单一 NDT 键，旧中文键「RT 100% II级」的信息（检测比例与等级） 被保留并补充了检测标准/验收级别，故回读值是合并后的规范形式而非原样字节串。
    assert_eq!(
        back.meta.ndt_requirement(),
        Some("RT 100% | NB/T 47013.2-2015 AB级 II级合格")
    );
    assert!(
        back.meta
            .ndt_requirement()
            .is_some_and(|v| v.contains("RT 100%") && v.contains("II级合格")),
        "旧中文键的检测比例与等级须在合并后保留"
    );
    assert_eq!(back.meta.leak_test(), Some("盛水试漏 48h"));
    assert_eq!(back.meta.insulation_material(), Some("岩棉"));
    assert_eq!(back.meta.design_life_note(), Some("15年（不含衬里）"));
    assert_eq!(
        back.meta.supervision_note(),
        Some("按压力容器设计制造但不属于压力容器")
    );
    assert_eq!(back.meta.filler_info(), Some("阶梯环填料"));
    assert_eq!(
        back.meta
            .extra_params
            .get("WorkingPressureA")
            .map(String::as_str),
        Some("0.75"),
        "旧中文键应在导出时写入 GHPV 英文键"
    );
    assert_eq!(
        back.meta
            .extra_params
            .get("LEAKAGETESTINGA")
            .map(String::as_str),
        Some("盛水试漏 48h")
    );
    Ok(())
}
