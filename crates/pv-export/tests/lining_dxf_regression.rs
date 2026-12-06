//! 第 3D-1 批回归单测：DXF 部件图内衬加长螺栓、翻边有效通径与通气检漏孔同源对齐
//!
//! 覆盖验收项：
//! 1. 典型钢衬四氟（PTFE 4mm）与耐酸橡胶（6mm）管口（DN50 PN16 / DN100 PN16 / DN200 PN25）：
//!    DXF 衬里法兰翻边加工图中的螺栓规格与加长长度严格等于 `pv-lining` 实算值（与 BOM 100% 同源），
//!    彻底消灭 80.0mm 硬编码与 2.8×C 经验倍数；
//! 2. 接管翻边有效内径（Di-2t）、圆角 R 与通气检漏孔（橡胶 Φ4 / 其余 Φ6、总孔数）严格一致；
//! 3. 玻璃鳞片内衬在 DXF 中输出通气检漏孔豁免；无标准法兰参数时显式标注「待溯源」，绝不回退 80.0。

use pv_export::dxf::part_drawings::{PartDrawingKind, collect_part_drawings};
use pv_export::dxf::sheet::Entity2D;
use pv_kernel::evaluate_document;
use pv_lining::{
    LiningSystem, NozzleFlaringDetailInput, VentNozzleEntry, VentWeepHoleInput,
    compute_extended_bolt_length, compute_nozzle_flaring_detail, derive_vent_weep_holes,
};
use pv_model::presets::preset_v1101_vertical_ptfe_tank;
use pv_model::{
    Attachment, AttachmentKind, LiningKind, LiningSpec, MainComponentKind, MfgStatus,
    NozzleFlangeSpec, PartVisual, PvDocument,
};
use pv_standards::{FlangeStandard, FlangeType, StandardsCatalog};

/// 构造挂载 DN50 PN16 / DN100 PN16 / DN200 PN25 WN RF 管口的内衬设备文档（与 BOM 回归夹具同源）
fn build_lined_nozzle_doc(lining_kind: LiningKind, thickness_mm: f64) -> Option<PvDocument> {
    let mut doc = preset_v1101_vertical_ptfe_tank();
    doc.lining = LiningSpec {
        kind: lining_kind,
        thickness_mm,
        spark_test_kv: 15.0,
        vent_hole: lining_kind != LiningKind::GlassFlake,
        extend_bolts: true,
    };
    let specs = [
        ("N_DN50_PN16", 50.0_f64, 1.6_f64, 4.0_f64),
        ("N_DN100_PN16", 100.0_f64, 1.6_f64, 5.0_f64),
        ("N_DN200_PN25", 200.0_f64, 2.5_f64, 8.0_f64),
    ];
    let ids = [doc.alloc_id(), doc.alloc_id(), doc.alloc_id()];
    // 清空所有主构件既有管口，保证本测试只受控于 3 根典型管口
    for ap in &mut doc.assemblies {
        for mc in &mut ap.main_chain {
            mc.attachments.clear();
        }
    }
    let shell = doc
        .assemblies
        .iter_mut()
        .flat_map(|a| a.main_chain.iter_mut())
        .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))?;

    for ((name, dn, pn_mpa, wt), id) in specs.into_iter().zip(ids) {
        shell.attachments.push(Attachment {
            id,
            name: name.to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: dn,
                projection_mm: 200.0,
                wall_thickness_mm: wt,
                angle_deg: 0.0,
                axial_offset_mm: 300.0,
                pn_mpa,
                has_repad: false,
                is_manhole: false,
                flange_spec: NozzleFlangeSpec {
                    standard: "HG/T 20592-2009".to_string(),
                    flange_type: "WN".to_string(),
                    facing: "RF".to_string(),
                    has_mating_fasteners: true,
                    ..NozzleFlangeSpec::default()
                },
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
        });
    }
    Some(doc)
}

/// 抽取单张 DXF 部件图中的全部文本内容
fn extract_sheet_texts(sheet: &pv_export::dxf::sheet::DrawingSheet) -> Vec<&str> {
    sheet
        .entities
        .iter()
        .filter_map(|e| match e {
            Entity2D::Text { content, .. } => Some(content.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn dxf_lining_flange_sheet_matches_pv_lining_for_dn50_dn100_dn200_pn16_pn25() {
    let cases = [
        (LiningKind::Ptfe, 4.0_f64, 6.0_f64),
        (LiningKind::Rubber, 6.0_f64, 4.0_f64),
    ];
    let nozzles = [
        ("N_DN50_PN16", 50.0_f64, 16.0_f64, 4.0_f64),
        ("N_DN100_PN16", 100.0_f64, 16.0_f64, 5.0_f64),
        ("N_DN200_PN25", 200.0_f64, 25.0_f64, 8.0_f64),
    ];

    for (kind, lining_t, expected_vent_dia) in cases {
        let doc_opt = build_lined_nozzle_doc(kind, lining_t);
        assert!(doc_opt.is_some(), "测试文档构造失败");
        let Some(doc) = doc_opt else {
            return;
        };
        let scene = evaluate_document(&doc);
        let entries = collect_part_drawings(&doc, &scene);
        let lining_entry = entries.iter().find(|e| {
            e.kind == PartDrawingKind::CustomOrLining && e.title.contains("衬里法兰翻边")
        });
        assert!(lining_entry.is_some(), "应生成衬里法兰翻边加工图");
        let Some(entry) = lining_entry else {
            return;
        };
        let texts = extract_sheet_texts(&entry.sheet);
        let joined = texts.join("\n");

        // 1. 严禁残留原 80.0 硬编码痕迹
        assert!(
            !joined.contains("原80+"),
            "DXF 衬里翻边加工图严禁再使用 80.0mm 硬编码基准，实际文本：\n{joined}"
        );

        // 2. 逐管口校验加长螺栓规格与长度 = pv-lining 实算值（与 BOM 100% 同源）
        for (tag, dn, pn_bar, wt) in nozzles {
            let frec = StandardsCatalog::find_flange(
                FlangeStandard::Hgt20592_2009,
                FlangeType::WeldNeck,
                pn_bar,
                dn,
            );
            assert!(frec.is_some(), "标准表应命中 DN{dn} PN{pn_bar}");
            if let Some(frec) = frec
                && let Some(base) = frec.stud_length_for_facing("RF")
            {
                let ext = compute_extended_bolt_length(base, lining_t, 2);
                let token = format!(
                    "{tag} {}×{:.0}",
                    frec.bolt_spec, ext.recommended_bolt_length_mm
                );
                assert!(
                    joined.contains(&token),
                    "DXF 明细表应包含同源实算条目「{token}」，实际文本：\n{joined}"
                );
            }

            // 3. 逐管口校验翻边有效内径（Di - 2t）与 pv-lining 实算一致
            let flg_spec = NozzleFlangeSpec {
                standard: "HG/T 20592-2009".to_string(),
                flange_type: "WN".to_string(),
                facing: "RF".to_string(),
                ..NozzleFlangeSpec::default()
            };
            let (ri, _) = flg_spec.effective_pipe_radii_mm(dn, wt, false);
            let detail = compute_nozzle_flaring_detail(&NozzleFlaringDetailInput {
                nozzle_tag: tag.to_string(),
                inner_diameter_mm: ri * 2.0,
                flange_seal_face_od_mm: ri * 2.0 + 40.0,
                flange_seal_face_width_mm: 20.0,
                lining_thickness_mm: lining_t,
                flaring_radius_mm: None,
            });
            assert!(detail.is_some());
            if let Some(d) = detail {
                let bore_token = format!("{tag} 有效内径 Φ{:.1}", d.effective_bore_mm);
                assert!(
                    joined.contains(&bore_token),
                    "DXF 翻边表应含有效内径「{bore_token}」，实际文本：\n{joined}"
                );
            }
        }

        // 4. 校验通气检漏孔总数与孔径（PTFE Φ6 / 橡胶 Φ4）与 pv-lining 一致
        let shell_courses = doc
            .assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .filter(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
            .count() as u32;
        let heads = doc
            .assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .filter(|m| {
                matches!(
                    m.kind,
                    MainComponentKind::EllipticalHead { .. }
                        | MainComponentKind::SphericalDishedHead { .. }
                        | MainComponentKind::FlatCover { .. }
                        | MainComponentKind::SphereShell { .. }
                )
            })
            .count() as u32;
        let lining_sys = match kind {
            LiningKind::Rubber => LiningSystem::SingleLayerAcidRubber {
                rubber_type: "耐酸胶".to_string(),
                thickness_mm: lining_t,
                spark_voltage_kv: 15.0,
            },
            _ => LiningSystem::PtfeSheetBonded {
                thickness_mm: lining_t,
                adhesive_type: "钠化处理".to_string(),
                spark_voltage_kv: 15.0,
            },
        };
        let vent = derive_vent_weep_holes(&VentWeepHoleInput {
            shell_course_count: shell_courses,
            head_count: heads,
            lining: lining_sys,
            nozzles: nozzles
                .iter()
                .map(|(tag, dn, _, _)| VentNozzleEntry {
                    tag: (*tag).to_string(),
                    dn_mm: *dn,
                    projection_len_mm: 200.0,
                })
                .collect(),
        });
        let vent_token = format!(
            "通气检漏孔：共 {} 处（孔径 Φ{:.0}）",
            vent.total_count, expected_vent_dia
        );
        assert!(
            joined.contains(&vent_token),
            "DXF 技术要求应含通气检漏孔实算标注「{vent_token}」，实际文本：\n{joined}"
        );
    }
}

#[test]
fn dxf_glass_flake_exempts_vent_holes_and_missing_flange_never_falls_back_to_80mm() {
    let mut doc = preset_v1101_vertical_ptfe_tank();
    doc.lining = LiningSpec {
        kind: LiningKind::GlassFlake,
        thickness_mm: 3.0,
        spark_test_kv: 10.0,
        vent_hole: false,
        extend_bolts: true,
    };
    // 清空所有管口与设备法兰，验证失源不回退 80.0
    for ap in &mut doc.assemblies {
        ap.main_chain
            .retain(|m| !matches!(m.kind, MainComponentKind::EquipmentFlange { .. }));
        for mc in &mut ap.main_chain {
            mc.attachments.clear();
        }
    }
    let scene = evaluate_document(&doc);
    let entries = collect_part_drawings(&doc, &scene);
    let lining_entry = entries
        .iter()
        .find(|e| e.kind == PartDrawingKind::CustomOrLining && e.title.contains("衬里法兰翻边"));
    assert!(lining_entry.is_some());
    if let Some(entry) = lining_entry {
        assert!(
            entry.cutting_size.contains("待溯源"),
            "无标准法兰参数时下料规格应显式标注待溯源，实际：{}",
            entry.cutting_size
        );
        let joined = extract_sheet_texts(&entry.sheet).join("\n");
        assert!(joined.contains("待溯源"), "图面应显式标注待溯源");
        assert!(!joined.contains("原80+"), "失源时绝不可回退 80.0mm 硬编码");
        assert!(
            joined.contains("通气检漏孔豁免") && joined.contains("玻璃鳞片"),
            "玻璃鳞片内衬应输出通气检漏孔豁免文案，实际：\n{joined}"
        );
    }
}
