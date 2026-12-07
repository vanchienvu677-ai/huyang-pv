//! `tubesheet_face` 单元测试（孔数口径 / 门禁核 / U 形管镜像腿数等）

use super::*;

/// 合法固定管板管束样本（30° 正三角，pitch 32 / od 25，孔桥 7）
fn legal_bundle() -> AttachmentKind {
    AttachmentKind::TubeBundle {
        bundle_kind: crate::attachments::TubeBundleKind::FixedTubesheet,
        layout_pattern: TubeLayoutPattern::Triangular30,
        tube_od_mm: 25.0,
        tube_wall_thickness_mm: 2.5,
        pitch_mm: 32.0,
        length_mm: 4000.0,
        outer_limit_dia_mm: 600.0,
        baffle_count: 8,
        baffle_cut_ratio: 0.25,
        tie_rod_count: 6,
        tie_rod_dia_mm: 12.0,
        pass_partition_lanes: 1,
        u_bend_min_radius_mm: 0.0,
        axial_start_mm: 0.0,
        center_exclude_dia_mm: 0.0,
        disabled_tube_indices: Vec::new(),
        tie_rod_tube_indices: Vec::new(),
        hx_assembly_group_id: None,
    }
}

#[test]
fn legal_bundle_passes_gate() {
    assert!(tube_bundle_gate_issues(&legal_bundle()).is_empty());
}

#[test]
fn negative_bridge_is_blocked() {
    let mut kind = legal_bundle();
    if let AttachmentKind::TubeBundle {
        pitch_mm,
        tube_od_mm,
        ..
    } = &mut kind
    {
        *pitch_mm = 18.0;
        *tube_od_mm = 25.0;
    }
    let issues = tube_bundle_gate_issues(&kind);
    assert!(
        issues.iter().any(|s| s.contains("孔桥为负值")),
        "孔桥为负必须阻断：{issues:?}"
    );
}

#[test]
fn missing_params_are_blocked() {
    let mut kind = legal_bundle();
    if let AttachmentKind::TubeBundle { pitch_mm, .. } = &mut kind {
        *pitch_mm = 0.0;
    }
    assert!(!tube_bundle_gate_issues(&kind).is_empty());
}

#[test]
fn zero_effective_tubes_are_blocked_by_tiny_limit() {
    let mut kind = legal_bundle();
    if let AttachmentKind::TubeBundle {
        outer_limit_dia_mm, ..
    } = &mut kind
    {
        // 限定圆小到容不下任何孔位（孔有效域半径 5 − od/2 12.5 为负 → 0 孔）
        *outer_limit_dia_mm = 10.0;
    }
    let issues = tube_bundle_gate_issues(&kind);
    assert!(
        issues.iter().any(|s| s.contains("有效换热管数为 0")),
        "零有效管孔必须阻断：{issues:?}"
    );
}

#[test]
fn deleting_all_holes_is_blocked() {
    let mut kind = legal_bundle();
    let total = lane_aware_base_count();
    assert!(total > 0, "限定圆 600 内必有孔位");
    if let AttachmentKind::TubeBundle {
        disabled_tube_indices,
        ..
    } = &mut kind
    {
        *disabled_tube_indices = (0..total).collect();
    }
    let issues = tube_bundle_gate_issues(&kind);
    assert!(
        issues.iter().any(|s| s.contains("有效换热管数为 0")),
        "手动删光全部孔位必须阻断：{issues:?}"
    );
}

#[test]
fn non_bundle_kind_passes_gate() {
    let kind = AttachmentKind::NameplateBracket {
        axial_offset_mm: 1000.0,
        angle_deg: 120.0,
        insulation_thickness_mm: 60.0,
        plate_width_mm: 200.0,
        plate_height_mm: 140.0,
        standoff_mm: 0.0,
        axial_datum: crate::attachments::AxialDatum::HeadTangent,
    };
    assert!(tube_bundle_gate_issues(&kind).is_empty());
}

#[test]
fn hole_count_is_symmetric_and_positive() {
    let total = count_holes_within(275.0, TubeLayoutPattern::Triangular30, 32.0);
    assert!(total > 0);
    // 对称性：半径加大孔数单调不减
    let bigger = count_holes_within(300.0, TubeLayoutPattern::Triangular30, 32.0);
    assert!(bigger >= total);
}

/// 逐点枚举参考实现（独立于 `count_holes_within` 的行内区间代数，逐孔判定圆域）
fn brute_force_count(radius_mm: f64, layout: TubeLayoutPattern, pitch_mm: f64) -> usize {
    let (row_pitch, col_pitch) = layout_grid_pitches(layout, pitch_mm);
    let row_max = (radius_mm / row_pitch).ceil() as i64;
    let col_max = (radius_mm / col_pitch).ceil() as i64;
    let mut n = 0usize;
    for row in -row_max..=row_max {
        let y = row as f64 * row_pitch;
        for k in -col_max..=col_max {
            let x = row_stagger_offset(layout, pitch_mm, row) + k as f64 * col_pitch;
            if x * x + y * y <= radius_mm * radius_mm {
                n += 1;
            }
        }
    }
    n
}

/// 区间代数与逐点枚举在四种排列 × 多组工程参数下逐一相等
#[test]
fn interval_algebra_matches_pointwise_enumeration() {
    const LAYOUTS: [TubeLayoutPattern; 4] = [
        TubeLayoutPattern::Triangular30,
        TubeLayoutPattern::RotatedTriangular60,
        TubeLayoutPattern::Square90,
        TubeLayoutPattern::RotatedSquare45,
    ];
    for &layout in &LAYOUTS {
        for &(radius, pitch) in &[
            (287.5_f64, 32.0_f64),
            (175.3, 25.4),
            (512.7, 32.0),
            (96.5, 25.0),
            (343.9, 48.0),
        ] {
            assert_eq!(
                count_holes_within(radius, layout, pitch),
                brute_force_count(radius, layout, pitch),
                "排列 {layout:?} 半径 {radius} 管心距 {pitch} 区间代数与逐点枚举不一致"
            );
        }
    }
}

/// 下半圆负行号必须计入：600 管板、30° 三角、p=32、od=25 的限定圆内
/// 修复前每行只数 1 根且漏掉全部负行号；修复后与逐点枚举一致且远大于行数
#[test]
fn lower_half_rows_are_counted() {
    let total = count_holes_within(287.5, TubeLayoutPattern::Triangular30, 32.0);
    // 逐点参考：正负行号全部计入
    assert_eq!(
        total,
        brute_force_count(287.5, TubeLayoutPattern::Triangular30, 32.0)
    );
    // 有效行 21 行（row ∈ [−10, 10]），每行至少 1 孔且行内远多于 1 根
    assert!(
        total > 40,
        "修复前（每行 1 根 + 漏负行号）总量不足；当前 total = {total}"
    );
    // 单行验证：中心行 w = 287.5、offset = 0，x = k·32 ∈ [−287.5, 287.5] → k ∈ [−8, 8] 共 17 根
    assert_eq!(17, (2.0 * (287.5_f64 / 32.0).floor() + 1.0) as usize);
}

/// 交错行（offset = p/2）行内计数独立推导：w = 286.16、p = 32 → k ∈ [−9, 8] 共 18 根
#[test]
fn staggered_row_offset_counting() {
    let w = (287.5_f64 * 287.5 - 32.0 * 0.866_025_4 * (32.0 * 0.866_025_4)).sqrt();
    let offset = 32.0 * 0.5;
    let k_min = ((-w - offset) / 32.0).ceil() as i64;
    let k_max = ((w - offset) / 32.0).floor() as i64;
    assert_eq!(k_min, -9);
    assert_eq!(k_max, 8);
    assert_eq!((k_max - k_min + 1) as usize, 18);
}

/// 门禁核同口径基准网格数（30° 正三角 / p32 / od25 / 双管程槽道避让）
fn lane_aware_base_count() -> usize {
    let lane = crate::tube_hole_table::pass_lane_half_width_mm(
        crate::attachments::TubeBundleKind::FixedTubesheet,
        32.0,
        25.0,
        1,
        0.0,
    );
    crate::tube_hole_table::generate_grid_points(&crate::tube_hole_table::TubeGridSpec {
        pattern: TubeLayoutPattern::Triangular30,
        pitch_mm: 32.0,
        outer_limit_dia_mm: 600.0,
        tube_od_mm: 25.0,
        lane_half_y_mm: lane,
        pass_lanes: 1,
    })
    .len()
}

/// disabled_tube_indices 边界：删除 total−1 根仍放行，删除 total 根才阻断
#[test]
fn deleting_all_but_one_tube_passes_gate() {
    let mut kind = legal_bundle();
    let total = lane_aware_base_count();
    assert!(total > 1, "限定圆 600 内至少 2 个孔位（当前 {total}）");
    if let AttachmentKind::TubeBundle {
        disabled_tube_indices,
        ..
    } = &mut kind
    {
        *disabled_tube_indices = (0..total - 1).collect();
    }
    assert!(
        tube_bundle_gate_issues(&kind).is_empty(),
        "删除 total−1 根后仍有 1 根有效管，不应阻断"
    );
}

/// U 形管门禁口径：展开双腿后，删除上半平面数量（一半腿）仍放行，删光全部直管腿才阻断
#[test]
fn u_tube_gate_counts_mirrored_legs() -> Result<(), String> {
    let mut kind = legal_bundle();
    if let AttachmentKind::TubeBundle {
        bundle_kind,
        u_bend_min_radius_mm,
        ..
    } = &mut kind
    {
        *bundle_kind = crate::attachments::TubeBundleKind::UTube;
        *u_bend_min_radius_mm = 80.0;
    }
    let spec =
        crate::tube_hole_table::TubeHoleTableSpec::from_bundle(&kind).ok_or("样本应为管束")?;
    let table = crate::tube_hole_table::build_tube_hole_table(&spec);
    let full_legs = table.hole_count();
    let half_legs = full_legs / 2;
    assert!(full_legs >= 2 && full_legs.is_multiple_of(2));
    if let AttachmentKind::TubeBundle {
        disabled_tube_indices,
        ..
    } = &mut kind
    {
        *disabled_tube_indices = (0..half_legs).collect();
    }
    assert!(
        tube_bundle_gate_issues(&kind).is_empty(),
        "U 形管只删一半腿时仍有下半平面，不应误判为 0"
    );
    if let AttachmentKind::TubeBundle {
        disabled_tube_indices,
        ..
    } = &mut kind
    {
        *disabled_tube_indices = (0..full_legs).collect();
    }
    assert!(
        !tube_bundle_gate_issues(&kind).is_empty(),
        "U 形管删光全部直管腿时必须阻断"
    );
    Ok(())
}

#[test]
fn hx_face_spec_roundtrip_and_empty_cleanup() {
    let mut doc = crate::presets::preset_3e_128_kettle_exchanger();
    // 空载荷写入即清理（键不落盘）
    doc.set_hx_face(7, &HxFaceSpec::default());
    assert!(!doc.meta.extra_params.contains_key("__hx_face.7"));
    // 非空载荷写入后可读回且逐字段一致
    let spec = HxFaceSpec {
        tubesheet_face: TubesheetFaceSpec {
            edge_connection: TubesheetEdgeConnection::DoubleTubesheet,
            flange_standard_key: "NB/T 47023-2012".to_string(),
            tubeside_facing: "MFM".to_string(),
            tubeside_partition_groove: true,
            tube_joint_kind: "weld_expand".to_string(),
            tube_projection_mm: 3.0,
            tubeside_clad_thk_mm: 3.0,
            shellside_neck_kind: "wn".to_string(),
            neck_height_mm: 60.0,
            neck_fillet_r_mm: 8.0,
            tie_rod_blind_hole_depth_mm: 40.0,
            shellside_clad_thk_mm: 2.0,
        },
        hx_assembly_group_id: Some("HX-A-01".to_string()),
        saddle_pair_group_id: Some("SADDLE-A".to_string()),
        saddle_role: SaddlePairRole::Fixed,
    };
    doc.set_hx_face(7, &spec);
    let loaded = doc.get_hx_face(7);
    assert_eq!(loaded, spec);
    // 旧档无该键时返回默认值
    let fresh = doc.get_hx_face(99);
    assert!(fresh.is_empty());
    assert_eq!(fresh.saddle_role, SaddlePairRole::Independent);
    // 管束节点组 ID 单独走变体字段（此处验证侧表组 ID 可独立于端面存在）
    let group_only = HxFaceSpec {
        hx_assembly_group_id: Some("HX-B-02".to_string()),
        ..HxFaceSpec::default()
    };
    assert!(!group_only.is_empty());
    doc.set_hx_face(8, &group_only);
    assert_eq!(
        doc.get_hx_face(8).hx_assembly_group_id.as_deref(),
        Some("HX-B-02")
    );
}
