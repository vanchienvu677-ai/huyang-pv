//! 快捷计算预填来源解析（票4 X1 去静默假设）
//!
//! Ribbon 快捷计算按钮不再隐含取值直接出数，而是先按当前模型实测值
//! （能取到的）或明确标注的默认假设预填输入弹窗，用户确认后才计算。
//! 本模块只承载纯函数：从文档扫描实测值、决定每个输入项的来源标注，
//! 供弹窗渲染与单元测试复用。

use pv_model::{MainComponentKind, PvDocument};

/// 预填输入项来源（弹窗中逐项标注）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefillSource {
    /// 取自当前模型实测值
    FromModel,
    /// 无模型依据的默认假设（弹窗中显式标出，供用户修改）
    DefaultAssumption,
}

impl PrefillSource {
    /// 中文标注（界面与提示统一用词，见 AGENTS.md 第 14 条）
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FromModel => "模型实测",
            Self::DefaultAssumption => "默认假设",
        }
    }

    /// 是否来自模型实测
    #[must_use]
    pub const fn is_from_model(self) -> bool {
        matches!(self, Self::FromModel)
    }
}

/// 带来源标注的预填数值
pub type Prefilled = (f64, PrefillSource);

/// 球罐计算设计压力预填：文档有正的设计压力 → 模型实测；否则 2.16 MPa 默认假设
///
/// （票4 X1：移除原 `max(1.0)` 静默抬压与无文档 2.16 兜底的静默取值）
#[must_use]
pub fn sphere_pressure_prefill(doc_pressure_mpa: Option<f64>) -> Prefilled {
    match doc_pressure_mpa {
        Some(p) if p > 0.0 => (p, PrefillSource::FromModel),
        _ => (2.16, PrefillSource::DefaultAssumption),
    }
}

/// 球罐计算内径预填：有文档 → 推荐衔接内径（模型实测）；无文档 → 6000 mm 默认假设
#[must_use]
pub fn sphere_diameter_prefill(suggested_di_mm: f64, has_document: bool) -> Prefilled {
    if has_document {
        (suggested_di_mm, PrefillSource::FromModel)
    } else {
        (6000.0, PrefillSource::DefaultAssumption)
    }
}

/// 从文档扫描壳体几何（票4 X1 通用预填扫描）
///
/// 返回 `(最大筒体内径, 筒体总长合计)`；扫不到时对应项为 `None`。
#[must_use]
pub fn scan_document_shell_geometry(doc: &PvDocument) -> (Option<f64>, Option<f64>) {
    let mut max_cyl_id: Option<f64> = None;
    let mut cyl_len_sum = 0.0_f64;
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            if let MainComponentKind::Cylinder {
                inner_diameter_mm,
                length_mm,
                ..
            } = &mc.kind
            {
                max_cyl_id = Some(match max_cyl_id {
                    Some(prev) => prev.max(*inner_diameter_mm),
                    None => *inner_diameter_mm,
                });
                cyl_len_sum += *length_mm;
            }
        }
    }
    (
        max_cyl_id,
        if cyl_len_sum > 0.0 {
            Some(cyl_len_sum)
        } else {
            None
        },
    )
}

/// 从文档扫描绕管束有效缠绕高度：取最大 TubeBundle 附属件管长
#[must_use]
pub fn scan_document_bundle_height_mm(doc: &PvDocument) -> Option<f64> {
    let mut max_len: Option<f64> = None;
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                if let pv_model::AttachmentKind::TubeBundle { length_mm, .. } = &att.kind {
                    max_len = Some(match max_len {
                        Some(prev) => prev.max(*length_mm),
                        None => *length_mm,
                    });
                }
            }
        }
    }
    max_len
}

/// 绕管换热器计算预填：壳体内径与缠绕高度，逐项标注来源
///
/// 有模型时取筒体实测内径与绕管束实测管长；否则 `Ø1600 × 6500` 明确标注为默认假设。
#[must_use]
pub fn wound_calc_prefill(doc: Option<&PvDocument>) -> (Prefilled, Prefilled) {
    let (di, height) = match doc {
        Some(doc) => {
            let (di, _) = scan_document_shell_geometry(doc);
            let height = scan_document_bundle_height_mm(doc);
            (
                di.map(|d| (d, PrefillSource::FromModel)),
                height.map(|h| (h, PrefillSource::FromModel)),
            )
        }
        None => (None, None),
    };
    (
        di.unwrap_or((1600.0, PrefillSource::DefaultAssumption)),
        height.unwrap_or((6500.0, PrefillSource::DefaultAssumption)),
    )
}

/// GB 50341 储罐计算预填：内径与罐壁总高，逐项标注来源
///
/// 有模型时优先取筒体实测内径与圈板实测总高（无筒体时回退推荐衔接内径）；
/// 无文档时 8000 mm 内径/总高明确标注为默认假设
/// （票4 X1：移除原 H=8000 与 `max(3000)` 的静默取值）。
#[must_use]
pub fn storage_tank_calc_prefill(
    suggested_di_mm: f64,
    doc: Option<&PvDocument>,
) -> (Prefilled, Prefilled) {
    let scanned = doc.map(scan_document_shell_geometry);
    let di = match scanned {
        Some((Some(d), _)) => (d, PrefillSource::FromModel),
        Some((None, _)) => (suggested_di_mm, PrefillSource::FromModel),
        None => (8000.0, PrefillSource::DefaultAssumption),
    };
    let height = match scanned {
        Some((_, Some(h))) => (h, PrefillSource::FromModel),
        _ => (8000.0, PrefillSource::DefaultAssumption),
    };
    (di, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::{Attachment, AttachmentKind, MainComponent, MfgStatus, PartVisual, presets};

    fn add_cylinder_with_bundle(doc: &mut PvDocument, di: f64, length: f64, bundle_len: f64) {
        let mc_id = doc.alloc_id();
        let att_id = doc.alloc_id();
        let Some(ap) = doc.assemblies.first_mut() else {
            return;
        };
        ap.main_chain.push(MainComponent {
            id: mc_id,
            name: "主壳体筒体".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: di,
                thickness_mm: 12.0,
                length_mm: length,
            },
            visual: PartVisual::rgb(80, 160, 220),
            mfg: MfgStatus::default(),
            attachments: vec![Attachment {
                id: att_id,
                name: "绕管束".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::TubeBundle {
                    bundle_kind: pv_model::TubeBundleKind::FixedTubesheet,
                    layout_pattern: pv_model::TubeLayoutPattern::Triangular30,
                    tube_od_mm: 14.0,
                    tube_wall_thickness_mm: 1.5,
                    pitch_mm: 28.0,
                    length_mm: bundle_len,
                    outer_limit_dia_mm: di - 80.0,
                    baffle_count: 10,
                    baffle_cut_ratio: 0.2,
                    tie_rod_count: 8,
                    tie_rod_dia_mm: 16.0,
                    pass_partition_lanes: 0,
                    u_bend_min_radius_mm: 0.0,
                    axial_start_mm: 0.0,
                    center_exclude_dia_mm: 0.0,
                    disabled_tube_indices: Vec::new(),
                    tie_rod_tube_indices: Vec::new(),
                    hx_assembly_group_id: None,
                },
                visual: PartVisual::rgb(210, 150, 70),
                mfg: MfgStatus::default(),
            }],
        });
    }

    #[test]
    fn sphere_pressure_prefill_marks_model_vs_default() {
        let (p, src) = sphere_pressure_prefill(Some(2.5));
        assert!((p - 2.5).abs() < 1e-9);
        assert_eq!(src, PrefillSource::FromModel);
        assert_eq!(src.label(), "模型实测");
        // 无文档 → 2.16 默认假设（不再静默）
        let (p, src) = sphere_pressure_prefill(None);
        assert!((p - 2.16).abs() < 1e-9);
        assert_eq!(src, PrefillSource::DefaultAssumption);
        assert_eq!(src.label(), "默认假设");
        // 文档压力 ≤ 0 → 默认假设，且不再静默 max(1.0) 抬压
        let (p, src) = sphere_pressure_prefill(Some(0.0));
        assert!((p - 2.16).abs() < 1e-9);
        assert_eq!(src, PrefillSource::DefaultAssumption);
    }

    #[test]
    fn sphere_diameter_prefill_uses_model_when_document_exists() {
        let (d, src) = sphere_diameter_prefill(8500.0, true);
        assert!((d - 8500.0).abs() < 1e-9);
        assert_eq!(src, PrefillSource::FromModel);
        let (d, src) = sphere_diameter_prefill(1200.0, false);
        assert!((d - 6000.0).abs() < 1e-9);
        assert_eq!(src, PrefillSource::DefaultAssumption);
    }

    #[test]
    fn wound_calc_prefill_reads_model_bundle() {
        let mut doc = presets::empty_document(0);
        add_cylinder_with_bundle(&mut doc, 1600.0, 7200.0, 6500.0);
        let (di, h) = wound_calc_prefill(Some(&doc));
        assert!((di.0 - 1600.0).abs() < 1e-9);
        assert_eq!(di.1, PrefillSource::FromModel);
        assert!((h.0 - 6500.0).abs() < 1e-9);
        assert_eq!(h.1, PrefillSource::FromModel);
    }

    #[test]
    fn wound_calc_prefill_falls_back_to_labelled_defaults() {
        let (di, h) = wound_calc_prefill(None);
        assert!((di.0 - 1600.0).abs() < 1e-9);
        assert_eq!(di.1, PrefillSource::DefaultAssumption);
        assert!((h.0 - 6500.0).abs() < 1e-9);
        assert_eq!(h.1, PrefillSource::DefaultAssumption);
    }

    #[test]
    fn storage_tank_prefill_reads_model_heights() {
        let mut doc = presets::empty_document(0);
        add_cylinder_with_bundle(&mut doc, 12000.0, 6000.0, 1000.0);
        let (di, h) = storage_tank_calc_prefill(12000.0, Some(&doc));
        assert!((di.0 - 12000.0).abs() < 1e-9);
        assert_eq!(di.1, PrefillSource::FromModel);
        assert!((h.0 - 6000.0).abs() < 1e-9);
        assert_eq!(h.1, PrefillSource::FromModel);
    }

    #[test]
    fn storage_tank_prefill_falls_back_to_labelled_defaults() {
        let (di, h) = storage_tank_calc_prefill(1200.0, None);
        assert!((di.0 - 8000.0).abs() < 1e-9);
        assert_eq!(di.1, PrefillSource::DefaultAssumption);
        assert!((h.0 - 8000.0).abs() < 1e-9);
        assert_eq!(h.1, PrefillSource::DefaultAssumption);
    }

    #[test]
    fn scan_shell_geometry_sums_courses_and_takes_max_diameter() {
        let mut doc = presets::empty_document(0);
        add_cylinder_with_bundle(&mut doc, 8000.0, 2000.0, 500.0);
        // 再加一节更大的罐壁圈板
        add_cylinder_with_bundle(&mut doc, 9000.0, 2000.0, 500.0);
        let (di, h) = scan_document_shell_geometry(&doc);
        assert_eq!(di, Some(9000.0));
        assert_eq!(h, Some(4000.0));
    }
}
