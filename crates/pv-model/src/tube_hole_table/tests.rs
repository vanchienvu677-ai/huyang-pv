//! `tube_hole_table` 单元测试（四排列对拍 / 删孔留痕 / 槽道避让 / U 形管镜像等）

use super::*;

fn grid(pattern: TubeLayoutPattern, pitch: f64, limit: f64) -> Vec<TubeHolePoint> {
    generate_grid_points(&TubeGridSpec {
        pattern,
        pitch_mm: pitch,
        outer_limit_dia_mm: limit,
        tube_od_mm: 25.0,
        lane_half_y_mm: 0.0,
        pass_lanes: 0,
    })
}

/// 逐点参考实现（独立推导，与生成器逐孔判定圆域）
fn brute_force(pattern: TubeLayoutPattern, pitch: f64, limit: f64) -> usize {
    // 与生成器同口径：管心距不得小于 od + 0.5（本参考固定 od=25），须在所有派生量之前钳制
    let pitch = pitch.max(25.0 + 0.5);
    let (row_dy, col_dx): (f64, f64) = match pattern {
        TubeLayoutPattern::Triangular30 => (pitch * 0.866_025_4, pitch),
        TubeLayoutPattern::RotatedTriangular60 => (pitch, pitch * 0.866_025_4),
        TubeLayoutPattern::Square90 => (pitch, pitch),
        TubeLayoutPattern::RotatedSquare45 => (
            pitch * std::f64::consts::FRAC_1_SQRT_2,
            pitch * std::f64::consts::SQRT_2,
        ),
    };
    let stagger = |line: i64| -> f64 {
        match pattern {
            TubeLayoutPattern::Triangular30 | TubeLayoutPattern::RotatedTriangular60
                if line.rem_euclid(2) == 1 =>
            {
                pitch * 0.5
            }
            _ => 0.0,
        }
    };
    let r = (limit * 0.5 - 12.5).max(0.0);
    let mut n = 0_usize;
    match pattern {
        TubeLayoutPattern::RotatedSquare45 => {
            let step = pitch * std::f64::consts::FRAC_1_SQRT_2;
            let max_n = (r / step).ceil() as i64;
            for row in -max_n..=max_n {
                for col in -max_n..=max_n {
                    if (row + col).rem_euclid(2) != 0 {
                        continue;
                    }
                    let x = col as f64 * step;
                    let y = row as f64 * step;
                    if x.hypot(y) <= r {
                        n += 1;
                    }
                }
            }
        }
        TubeLayoutPattern::RotatedTriangular60 => {
            let max_cols = (r / col_dx).ceil() as i64;
            let max_rows = (r / pitch).ceil() as i64;
            for col in -max_cols..=max_cols {
                let x = col as f64 * col_dx;
                let shift = stagger(col);
                for row in -max_rows..=max_rows {
                    let y = row as f64 * pitch + shift;
                    if x.hypot(y) <= r {
                        n += 1;
                    }
                }
            }
        }
        _ => {
            let max_rows = (r / row_dy).ceil() as i64;
            let max_cols = (r / col_dx).ceil() as i64;
            for row in -max_rows..=max_rows {
                let y = row as f64 * row_dy;
                let shift = stagger(row);
                for col in -max_cols..=max_cols {
                    let x = col as f64 * col_dx + shift;
                    if x.hypot(y) <= r {
                        n += 1;
                    }
                }
            }
        }
    }
    n
}

/// 四种排列 × 多组工程参数：共享生成器与逐点枚举逐一相等（删孔/拉杆覆盖前的基准网格）
#[test]
fn grid_generator_matches_brute_force_on_four_patterns() {
    const LAYOUTS: [TubeLayoutPattern; 4] = [
        TubeLayoutPattern::Triangular30,
        TubeLayoutPattern::RotatedTriangular60,
        TubeLayoutPattern::Square90,
        TubeLayoutPattern::RotatedSquare45,
    ];
    for &layout in &LAYOUTS {
        for &(pitch, limit) in &[
            (32.0_f64, 600.0_f64),
            (25.0, 500.0),
            (19.0, 300.0),
            (48.0, 1000.0),
        ] {
            assert_eq!(
                grid(layout, pitch, limit).len(),
                brute_force(layout, pitch, limit),
                "排列 {layout:?} 管心距 {pitch} 限定圆 {limit} 与逐点枚举不一致"
            );
        }
    }
}

/// 与内核口径一致性：限定圆 600 / p32 / od25 的 30° 正三角与
/// `count_holes_within`（行内区间代数）孔数逐一相等
#[test]
fn grid_matches_count_holes_within() {
    let pts = grid(TubeLayoutPattern::Triangular30, 32.0, 600.0);
    assert_eq!(
        pts.len(),
        crate::count_holes_within(600.0 * 0.5 - 12.5, TubeLayoutPattern::Triangular30, 32.0)
    );
}

fn bundle_kind_sample(
    pattern: TubeLayoutPattern,
    center_exclude: f64,
    disabled: Vec<usize>,
    tie_rods: Vec<usize>,
) -> AttachmentKind {
    AttachmentKind::TubeBundle {
        bundle_kind: TubeBundleKind::FixedTubesheet,
        layout_pattern: pattern,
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
        center_exclude_dia_mm: center_exclude,
        disabled_tube_indices: disabled,
        tie_rod_tube_indices: tie_rods,
        hx_assembly_group_id: None,
    }
}

/// 删孔 / 拉杆 / 中心禁布三类覆盖：孔表口径 = 基准 − 中心禁布 − 删孔，拉杆单列用途
#[test]
fn table_applies_center_exclude_delete_and_tie_rod_overlays() -> Result<(), String> {
    // 样本规格含双管程分程槽道（pass_partition_lanes=1），基准网格须同样带槽道避让
    let lane = pass_lane_half_width_mm(TubeBundleKind::FixedTubesheet, 32.0, 25.0, 1, 0.0);
    let base_pts = generate_grid_points(&TubeGridSpec {
        pattern: TubeLayoutPattern::Triangular30,
        pitch_mm: 32.0,
        outer_limit_dia_mm: 600.0,
        tube_od_mm: 25.0,
        lane_half_y_mm: lane,
        pass_lanes: 1,
    });
    let base = base_pts.len();
    // 中心禁布 80：孔心落入 r<40 的孔位全部剔除
    let excluded_idx: Vec<usize> = (0..base)
        .filter(|i| base_pts[*i].x_mm.hypot(base_pts[*i].y_mm) < 40.0)
        .collect();
    assert!(!excluded_idx.is_empty(), "80 禁布圆内必有孔位");
    // 拉杆与删孔下标取禁布圈外的基准孔位，保证覆盖彼此独立
    let free_idx: Vec<usize> = (0..base).filter(|i| !excluded_idx.contains(i)).collect();
    assert!(free_idx.len() > 6, "禁布圈外孔位应足够选取覆盖下标");
    let tie_rods = vec![free_idx[0], free_idx[2], free_idx[5]];
    let disabled = vec![free_idx[1], free_idx[3]];
    let kind = bundle_kind_sample(TubeLayoutPattern::Triangular30, 80.0, disabled, tie_rods);
    let spec = TubeHoleTableSpec::from_bundle(&kind).ok_or("样本应为管束")?;
    let table = build_tube_hole_table(&spec);
    assert_eq!(
        table.hole_count(),
        base - excluded_idx.len() - 2,
        "孔表总数 = 基准 − 中心禁布 − 删孔"
    );
    assert_eq!(table.deleted.len(), 2, "删孔留痕数应与删孔数一致");
    assert_eq!(table.tie_rod_count(), 3, "拉杆孔应单列用途");
    assert_eq!(table.tube_pass_count(), table.hole_count() - 3);
    // 稳定孔号：自 1 连续递增
    assert_eq!(table.entries.first().map(|e| e.hole_id), Some(1));
    assert_eq!(
        table.entries.last().map(|e| e.hole_id),
        Some(table.hole_count() as u32)
    );
    Ok(())
}

/// 分程槽道避让：双管程（1 条水平槽道）孔表应少于无槽道口径，且中线附近无孔
#[test]
fn pass_lane_exclusion_keeps_center_band_free() {
    let with_lane = generate_grid_points(&TubeGridSpec {
        pattern: TubeLayoutPattern::Triangular30,
        pitch_mm: 32.0,
        outer_limit_dia_mm: 600.0,
        tube_od_mm: 25.0,
        lane_half_y_mm: pass_lane_half_width_mm(TubeBundleKind::FixedTubesheet, 32.0, 25.0, 1, 0.0),
        pass_lanes: 1,
    });
    assert!(
        with_lane.iter().all(|p| p.y_mm.abs()
            >= pass_lane_half_width_mm(TubeBundleKind::FixedTubesheet, 32.0, 25.0, 1, 0.0) - 1e-3),
        "双管程中线槽道带内不得布孔"
    );
    let no_lane = grid(TubeLayoutPattern::Triangular30, 32.0, 600.0);
    assert!(
        with_lane.len() < no_lane.len(),
        "槽道避让后的孔数必须少于无槽道口径"
    );
}

/// 最小孔桥：规则网格下孔桥 = 管心距 − 成孔直径（30° 行距方向略大于行内孔桥）
#[test]
fn min_ligament_equals_pitch_minus_drilled_dia() -> Result<(), String> {
    let kind = bundle_kind_sample(TubeLayoutPattern::Triangular30, 0.0, Vec::new(), Vec::new());
    let spec = TubeHoleTableSpec::from_bundle(&kind).ok_or("样本应为管束")?;
    let table = build_tube_hole_table(&spec);
    // GB/T 151 表 Φ25 换热管的成孔直径为查表值；孔桥 = 管心距 − 成孔直径
    let expect = table.pitch_mm - table.drilled_dia_mm;
    assert!(
        (table.min_ligament_mm - expect).abs() < 0.51,
        "30° 正三角网格最小孔桥应在行内孔桥附近：实测 {} 期望 {expect}",
        table.min_ligament_mm
    );
    assert!(!table.has_negative_ligament());
    Ok(())
}

#[test]
fn p44_tubesheet_geometry_reports_18_7_mm_actual_hole_ligament() -> Result<(), String> {
    let mut kind = bundle_kind_sample(TubeLayoutPattern::Triangular30, 0.0, Vec::new(), Vec::new());
    let AttachmentKind::TubeBundle {
        pitch_mm,
        outer_limit_dia_mm,
        pass_partition_lanes,
        ..
    } = &mut kind
    else {
        return Err("样本应为管束".to_string());
    };
    *pitch_mm = 44.0;
    *outer_limit_dia_mm = 1180.0;
    *pass_partition_lanes = 0;
    let spec = TubeHoleTableSpec::from_bundle(&kind).ok_or("样本应为管束")?;
    let table = build_tube_hole_table(&spec);

    assert_eq!(table.entries.len(), 637);
    assert!((table.drilled_dia_mm - 25.3).abs() < 1e-6);
    assert!((table.min_ligament_mm - 18.7).abs() < 1e-3);
    Ok(())
}

/// 成孔直径溯源：Φ25 命中 GB/T 151 表（来源=查表、上偏差>0）；表外规格标记待核且不编造偏差
#[test]
fn hole_dia_source_is_traceable() -> Result<(), String> {
    let std_kind = bundle_kind_sample(TubeLayoutPattern::Square90, 0.0, Vec::new(), Vec::new());
    let std_spec = TubeHoleTableSpec::from_bundle(&std_kind).ok_or("样本应为管束")?;
    let t_std = build_tube_hole_table(&std_spec);
    assert_eq!(t_std.hole_dia_source, HoleDiaSource::Gb151Table);
    assert!(t_std.hole_upper_dev_mm > 0.0, "查表值必须带标准上偏差");
    assert!(t_std.hole_dia_note().contains("GB/T 151"));

    let mut odd = std_spec;
    odd.tube_od_mm = 24.3;
    let t_odd = build_tube_hole_table(&odd);
    assert_eq!(t_odd.hole_dia_source, HoleDiaSource::PendingCheck);
    assert_eq!(t_odd.hole_upper_dev_mm, 0.0);
    assert!(t_odd.hole_dia_note().contains("待核"));
    Ok(())
}

/// U 形管口径：孔表展开直管腿数 = 上半平面布点 × 2，且关于 y=0 对称
#[test]
fn u_tube_mirrors_upper_half_to_full_legs() -> Result<(), String> {
    let mut kind = bundle_kind_sample(TubeLayoutPattern::Triangular30, 0.0, Vec::new(), Vec::new());
    if let AttachmentKind::TubeBundle {
        bundle_kind,
        u_bend_min_radius_mm,
        ..
    } = &mut kind
    {
        *bundle_kind = TubeBundleKind::UTube;
        *u_bend_min_radius_mm = 80.0;
    }
    let spec = TubeHoleTableSpec::from_bundle(&kind).ok_or("样本应为管束")?;
    let table = build_tube_hole_table(&spec);
    assert_eq!(table.hole_count() % 2, 0, "U 形管展开腿数必为偶数");
    let lane = table.lane_half_y_mm;
    assert!(
        table.entries.iter().all(|e| e.y_mm.abs() >= lane - 1e-3),
        "U 形管中线弯管带内不得布直管腿"
    );
    // 对称性：每个 (x, |y|) 恰好出现两次
    let mut half: Vec<(i64, i64)> = table
        .entries
        .iter()
        .map(|e| ((e.x_mm * 10.0) as i64, (e.y_mm.abs() * 10.0) as i64))
        .collect();
    half.sort_unstable();
    let uniq = half
        .iter()
        .filter(|k| half.iter().filter(|j| j == k).count() != 2)
        .count();
    assert_eq!(uniq, 0, "每个上半平面孔位必须恰有上下两腿");
    Ok(())
}

/// 文档级入口：预设换热器可构建孔表且口径与门禁核一致
#[test]
fn preset_doc_builds_table_consistent_with_gate() -> Result<(), String> {
    let doc = crate::presets::preset_3e_128_kettle_exchanger();
    let table = doc.first_tube_hole_table().ok_or("预设换热器应有管束")?;
    assert!(table.hole_count() > 0);
    let bundle = doc
        .assemblies
        .iter()
        .flat_map(|ap| ap.main_chain.iter())
        .flat_map(|mc| mc.attachments.iter())
        .find_map(|att| TubeHoleTableSpec::from_bundle(&att.kind))
        .ok_or("预设应有管束规格")?;
    let rebuilt = build_tube_hole_table(&bundle);
    assert_eq!(table, rebuilt, "文档入口与直接构建口径必须一致");
    Ok(())
}
