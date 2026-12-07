//! `paper_gaps` 纸面避让打断引擎专项单测：
//! 直线/圆弧避让文字框与交叉尺寸线、虚线相位距离累积连续、
//! 超大障碍预算熔断、对齐/旋转文字外接框、整页收口幂等回归。

use super::paper_gaps::*;
use crate::dxf::sheet::{DrawingSheet, Entity2D, TextAlign};
use crate::layout_ir::paper::Rect2D;

/// 水平线穿过文字框：在框两侧按 margin 断开为两段，相位距离单调划分原线长
#[test]
fn segment_cut_at_text_box_keeps_margin() {
    let mut obs = GapObstacles::new(PAPER_GAP_MARGIN_MM);
    obs.push_text_box(Rect2D::new(40.0, 45.0, 20.0, 10.0));
    let mut cutter = GapCutter::new(obs);
    let frags = cutter.cut_segment(0.0, 50.0, 100.0, 50.0);
    assert_eq!(frags.len(), 2, "穿框线必须断成两段");
    assert!((frags[0].x2 - (40.0 - PAPER_GAP_MARGIN_MM)).abs() < 1e-6);
    assert!((frags[1].x1 - (60.0 + PAPER_GAP_MARGIN_MM)).abs() < 1e-6);
    assert!((frags[0].distance_mm - 0.0).abs() < 1e-9);
    assert!((frags[1].distance_mm - 61.0).abs() < 1e-6);
    // 相位连续语义：distance_mm 距原始起点累积（含断口空档），即
    // distance ≈ |片段起点 − 原起点|，distance + length ≈ |片段终点 − 原起点|
    for f in &frags {
        let d_start = (f.x1 - 0.0).hypot(f.y1 - 50.0);
        let d_end = (f.x2 - 0.0).hypot(f.y2 - 50.0);
        assert!((f.distance_mm - d_start).abs() < 1e-6, "距离须自原起点累积");
        assert!(
            (f.distance_mm + f.length_mm() - d_end).abs() < 1e-6,
            "片段终点累积距离须等于自身长度加起点距离（虚线相位不断相）"
        );
    }
}

/// 竖直中心线垂直穿过尺寸线：交点两侧各留 margin
#[test]
fn segment_cut_at_crossing_dimension_line() {
    let mut obs = GapObstacles::new(PAPER_GAP_MARGIN_MM);
    obs.push_line(0.0, 50.0, 100.0, 50.0);
    let mut cutter = GapCutter::new(obs);
    let frags = cutter.cut_segment(50.0, 0.0, 50.0, 100.0);
    assert_eq!(frags.len(), 2, "交叉尺寸线处必须断开");
    assert!((frags[0].y2 - 49.0).abs() < 1e-6, "断口下沿应留 1mm");
    assert!((frags[1].y1 - 51.0).abs() < 1e-6, "断口上沿应留 1mm");
    assert!((frags[1].distance_mm - 51.0).abs() < 1e-6);
}

/// 与尺寸线近平行的受裁线不裁（防留白沿受裁线发散），整线保留
#[test]
fn near_parallel_line_obstacle_not_cut() {
    let mut obs = GapObstacles::new(PAPER_GAP_MARGIN_MM);
    obs.push_line(50.0, -100.0, 50.0, 200.0);
    let mut cutter = GapCutter::new(obs);
    let frags = cutter.cut_segment(50.0, 0.0, 50.0, 100.0);
    assert_eq!(frags.len(), 1, "近平行障碍不得触发裁剪");
    assert!((frags[0].length_mm() - 100.0).abs() < 1e-6);
    assert!(frags[0].distance_mm.abs() < 1e-9);
}

/// 已裁片段再次送入同一打断器幂等不变（断口两侧片段均不重复裁剪）
#[test]
fn recut_of_fragment_is_idempotent() {
    let build = || {
        let mut obs = GapObstacles::new(PAPER_GAP_MARGIN_MM);
        obs.push_text_box(Rect2D::new(40.0, 45.0, 20.0, 10.0));
        GapCutter::new(obs)
    };
    let mut cutter = build();
    let frags = cutter.cut_segment(0.0, 50.0, 100.0, 50.0);
    assert_eq!(frags.len(), 2);
    let mut cutter2 = build();
    for f in &frags {
        let again = cutter2.cut_segment(f.x1, f.y1, f.x2, f.y2);
        assert_eq!(again.len(), 1, "片段不得被二次裁剪");
        assert!((again[0].length_mm() - f.length_mm()).abs() < 1e-6);
        assert!(again[0].distance_mm.abs() < 1e-9);
    }
}

/// 圆弧穿盒：角度域精确区间裁剪（0°..90° 单位弧穿 [0.5,2]×[0.5,2] → 挖去 30°..60°）
#[test]
fn arc_cut_exact_angle_intervals() {
    let mut obs = GapObstacles::new(0.0);
    obs.push_text_box(Rect2D::new(0.5, 0.5, 1.5, 1.5));
    let mut cutter = GapCutter::new(obs);
    let frags = cutter.cut_arc(0.0, 0.0, 1.0, 0.0, 90.0);
    assert_eq!(frags.len(), 2, "必须精确挖去 30°..60° 入盒区间");
    assert!((frags[0].start_deg - 0.0).abs() < 1e-6 && (frags[0].end_deg - 30.0).abs() < 1e-4);
    assert!((frags[1].start_deg - 60.0).abs() < 1e-4 && (frags[1].end_deg - 90.0).abs() < 1e-6);
    // 相位距离按弧长累积：r=1 时 distance_mm = 弧度角
    assert!((frags[1].distance_mm - 60.0_f64.to_radians()).abs() < 1e-4);
    // 挖去区间中点（45°）确实入盒、保留段中点确实出盒
    let inside_pt = (45.0_f64.to_radians().cos(), 45.0_f64.to_radians().sin());
    assert!(inside_pt.0 > 0.5 && inside_pt.1 > 0.5);
    for f in &frags {
        let mid = (0.5 * (f.start_deg + f.end_deg)).to_radians();
        let (px, py) = (mid.cos(), mid.sin());
        assert!(
            !(px > 0.5 && py > 0.5),
            "保留片段中点不得落在障碍盒内（θ={mid}）"
        );
    }
}

/// 跨零圆弧（350°→370°）精确裁剪且距离从原弧起点累积
#[test]
fn arc_cut_wrapped_across_zero() {
    let mut obs = GapObstacles::new(0.0);
    obs.push_text_box(Rect2D::new(0.99, -0.3, 1.01, 0.6));
    let mut cutter = GapCutter::new(obs);
    let frags = cutter.cut_arc(0.0, 0.0, 1.0, 350.0, 370.0);
    assert_eq!(frags.len(), 2, "跨零弧挖去 |θ|≤8.11° 入盒区间后剩首尾两段");
    assert!((frags[0].start_deg - 350.0).abs() < 1e-6);
    assert!((frags[0].end_deg - 351.8904).abs() < 1e-3);
    assert!((frags[1].start_deg - 368.1096).abs() < 1e-3);
    assert!((frags[1].end_deg - 370.0).abs() < 1e-6);
    assert!(frags[0].distance_mm.abs() < 1e-9);
    assert!((frags[1].distance_mm - 18.1096_f64.to_radians()).abs() < 1e-3);
}

/// 圆弧被交叉尺寸线走廊精确截断（含留白）
#[test]
fn arc_cut_by_crossing_dim_line_corridor() {
    let mut obs = GapObstacles::new(0.2);
    obs.push_line(-2.0, 0.7, 2.0, 0.7);
    let mut cutter = GapCutter::new(obs);
    let frags = cutter.cut_arc(0.0, 0.0, 1.0, 0.0, 90.0);
    assert_eq!(frags.len(), 2, "|sinθ−0.7|≤0.2 ⇒ 挖去 30°..64.16°");
    assert!((frags[0].end_deg - 30.0).abs() < 1e-3);
    assert!((frags[1].start_deg - 64.158).abs() < 1e-2);
    assert!((frags[1].end_deg - 90.0).abs() < 1e-6);
}

/// 超大障碍集触发 MAX_GAP_WORK 预算熔断：熔断后余下受裁线原样保留，不卡顿不崩溃
#[test]
fn budget_fuse_on_massive_obstacle_cluster() {
    let mut obs = GapObstacles::new(PAPER_GAP_MARGIN_MM);
    for i in 0..5_000_u32 {
        let x = 500.0 + f64::from(i % 100) * 0.1;
        let y = 500.0 + f64::from(i / 100) * 0.1;
        obs.push_text_box(Rect2D::new(x, y, 0.6, 0.6));
    }
    let mut cutter = GapCutter::new(obs);
    let mut fused_at = 0_usize;
    for seg in 0..120 {
        let frags = cutter.cut_segment(400.0, 500.0, 600.0, 500.0);
        if cutter.budget_exhausted() {
            fused_at = seg;
            break;
        }
        assert!(!frags.is_empty());
    }
    assert!(cutter.budget_exhausted(), "超大障碍必须触发预算熔断");
    assert!(cutter.work_used() <= MAX_GAP_WORK + 1);
    assert!(fused_at < 120, "熔断应在遍历中途生效");
    // 熔断后的裁剪直接放行（候选遍历短路），不产生新断口也不阻塞
    let after = cutter.cut_segment(400.0, 500.0, 600.0, 500.0);
    assert_eq!(after.len(), 1);
    assert!((after[0].length_mm() - 200.0).abs() < 1e-6);
}

/// 文字外接框对齐与 90° 旋转感知（保证尺寸自带数字不误裁自身尺寸线）
#[test]
fn text_obstacle_rect_align_and_rotation() {
    let mut sheet = DrawingSheet::new(400.0, 300.0, 1.0);
    sheet.add_text("PV_TEXT", 10.0, 10.0, 3.0, 0.0, TextAlign::Left, "MM");
    let obs = GapObstacles::from_sheet(&sheet);
    assert_eq!(obs.boxes.len(), 1);
    let b = obs.boxes[0];
    // "MM" 宽 ≈ 2×0.62×3 = 3.72，框 (10,10)-(13.72,13) 外扩 1mm
    assert!((b.x - 9.0).abs() < 1e-6 && (b.y - 9.0).abs() < 1e-6);
    assert!((b.w - (3.72 + 2.0)).abs() < 1e-6);

    let mut sheet2 = DrawingSheet::new(400.0, 300.0, 1.0);
    sheet2.add_text("PV_DIM", 50.0, 50.0, 3.0, 90.0, TextAlign::Center, "A");
    let obs2 = GapObstacles::from_sheet(&sheet2);
    let b2 = obs2.boxes[0];
    // 90° 居中：字宽 1.86 沿 y 展开，字高沿 −x 展开；外扩后仍不得越过锚点 x=50+margin
    assert!(
        b2.x + b2.w < 50.0 + PAPER_GAP_MARGIN_MM + 1e-6,
        "旋转字框不得包住自身锚点右侧（垂直尺寸线侧）"
    );
}

/// 中心线延出规范 helper：两端各延长 overshoot，零长线原样返回
#[test]
fn centerline_overshoot_extends_both_ends() {
    let (ax, ay, bx, by) =
        extend_centerline_overshoot(0.0, 0.0, 30.0, 0.0, CENTERLINE_OVERSHOOT_MM);
    assert!((ax - (-CENTERLINE_OVERSHOOT_MM)).abs() < 1e-9);
    assert!((bx - (30.0 + CENTERLINE_OVERSHOOT_MM)).abs() < 1e-9);
    assert!(ay.abs() < 1e-9 && by.abs() < 1e-9);
    let same = extend_centerline_overshoot(1.0, 1.0, 1.0, 1.0, 5.0);
    assert_eq!(same, (1.0, 1.0, 1.0, 1.0));
}

/// 盲孔侧视底面虚线统一表达：两壁 + 孔底均按 dash/gap 节拍离散
#[test]
fn blind_hole_hidden_segments_structure() {
    let segs = blind_hole_side_hidden_segments(100.0, 50.0, 20.0, 6.0);
    assert!(!segs.is_empty());
    let left_wall: Vec<_> = segs.iter().filter(|s| s.0 == 94.0 && s.2 == 94.0).collect();
    let right_wall: Vec<_> = segs
        .iter()
        .filter(|s| s.0 == 106.0 && s.2 == 106.0)
        .collect();
    let bottom: Vec<_> = segs.iter().filter(|s| s.1 == 20.0 && s.3 == 20.0).collect();
    assert!(
        !left_wall.is_empty() && !right_wall.is_empty(),
        "两侧孔壁必须有虚线段"
    );
    assert!(!bottom.is_empty(), "盲孔必须有孔底虚线");
    // 壁虚线自孔口（y=50）起画短划
    assert!((left_wall[0].1 - 50.0).abs() < 1e-9);
    // 全部片段均在孔壁/孔底线上且有限
    for s in &segs {
        assert!([s.0, s.1, s.2, s.3].iter().all(|v| v.is_finite()));
        assert!(s.1 <= 50.0 && s.3 <= 50.0 && s.1 >= 20.0 && s.3 >= 20.0);
    }
    // 盲孔参数非法（孔底不低于孔口）时返回空
    assert!(blind_hole_side_hidden_segments(0.0, 50.0, 50.0, 6.0).is_empty());
    assert!(blind_hole_side_hidden_segments(0.0, 50.0, 20.0, -1.0).is_empty());
}

/// 整页收口：只有受裁图层（PV_CENTER/PV_SECTION）被打断，其他图层原样保留
#[test]
fn apply_relief_only_cuts_subject_layers() {
    let mut sheet = DrawingSheet::new(400.0, 300.0, 1.0);
    // 两个文字障碍：一个压住 PV_CENTER 横线（y=150），一个压住 PV_SECTION 竖线（x=200）
    sheet.add_text(
        "PV_TEXT",
        180.0,
        148.0,
        3.0,
        0.0,
        TextAlign::Center,
        "障碍文字",
    );
    sheet.add_text(
        "PV_NOZZLE_TAG",
        200.0,
        200.0,
        3.0,
        0.0,
        TextAlign::Center,
        "压",
    );
    sheet.add_line("PV_CENTER", 50.0, 150.0, 350.0, 150.0);
    sheet.add_line("PV_OUTLINE", 50.0, 150.0, 350.0, 150.0);
    sheet.add_line("PV_SECTION", 200.0, 50.0, 200.0, 250.0);
    let entities_before = sheet.entity_count();
    let stats = apply_paper_gap_relief(&mut sheet);
    assert_eq!(stats.lines_before, 2, "只有受裁图层的两条线计入");
    assert_eq!(stats.arcs_before, 0);
    assert!(stats.cuts_applied >= 2, "中心线与剖切线各应至少 1 个断口");
    assert!(!stats.budget_exhausted);
    assert!(sheet.entity_count() > entities_before, "断开后实体数只增");

    let mut center_kept = 0;
    let mut outline_kept = 0;
    for e in &sheet.entities {
        match e.layer() {
            "PV_OUTLINE" => outline_kept += 1,
            "PV_CENTER" | "PV_SECTION" => center_kept += 1,
            _ => {}
        }
    }
    assert_eq!(outline_kept, 1, "PV_OUTLINE 穿字也不得被打断（非受裁图层）");
    assert!(center_kept >= 4, "两条受裁线各断为两段以上");
}

/// 双轨整册回归：三台代表设备全部页面的 PV_CENTER 直线均零穿字、零压尺寸线
/// （对断开后的图元重新送入同一障碍集裁剪必须完全幂等），机检保持零违规。
#[test]
fn dual_track_bundle_centerlines_zero_crossing_after_relief() {
    use crate::layout_ir::{DualTrackBuildOptions, DualTrackSheetKind, build_dual_track_bundle};
    use pv_kernel::evaluate_document;
    use pv_model::presets::{
        preset_aes_floating_head_exchanger, preset_pressure_transfer_drum_10m3,
        preset_v1101_vertical_ptfe_tank,
    };

    let cases: Vec<(&str, pv_model::PvDocument)> = vec![
        ("立式", preset_v1101_vertical_ptfe_tank()),
        ("卧式", preset_pressure_transfer_drum_10m3()),
        ("换热器", preset_aes_floating_head_exchanger()),
    ];
    let mut checked_lines = 0_usize;
    for (label, doc) in cases {
        let scene = evaluate_document(&doc);
        let bundle = build_dual_track_bundle(&doc, &scene, &DualTrackBuildOptions::default());
        assert!(
            bundle.all_audit_clean,
            "{label}: 双轨机检必须 0 越界 0 碰撞 0 叠字"
        );
        for sheet in bundle
            .engineering_sheets
            .iter()
            .chain(bundle.shop_sheets.iter())
        {
            assert!(
                sheet.audit.is_clean(),
                "{label} [{}] 机检必须干净",
                sheet.id
            );
            for drawing in &sheet.page_drawings {
                let mut cutter = GapCutter::new(GapObstacles::from_sheet(drawing));
                for e in &drawing.entities {
                    if let Entity2D::Line {
                        layer,
                        x1,
                        y1,
                        x2,
                        y2,
                        ..
                    } = e
                        && *layer == "PV_CENTER"
                    {
                        let again = cutter.cut_segment(*x1, *y1, *x2, *y2);
                        assert_eq!(
                            (again.len(), again.first().map(|f| (f.x1, f.y1, f.x2, f.y2)),),
                            (1_usize, Some((*x1, *y1, *x2, *y2))),
                            "{label} [{}] 幂等裁剪改变了片段几何（断开后不得再裁）",
                            sheet.id
                        );
                        checked_lines += 1;
                    }
                }
            }
        }
        // 品类完整性：断开收口不得丢页/丢册
        assert_eq!(
            bundle.engineering_sheets.len() + bundle.shop_sheets.len(),
            DualTrackSheetKind::ENGINEERING_KINDS.len() + DualTrackSheetKind::SHOP_KINDS.len(),
            "{label}: 图册品类数不得变化"
        );
    }
    assert!(
        checked_lines > 20,
        "回归必须实际覆盖足够多的中心线：{checked_lines}"
    );
}
