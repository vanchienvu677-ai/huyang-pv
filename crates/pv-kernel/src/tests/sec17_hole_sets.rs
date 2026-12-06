//! SEC-17 螺栓孔位实盘验算测试（自 tests/mod.rs 迁出，断言口径零变更）

use super::*;

/// SEC-17 实盘验算：`n = 6` 与 `n = 10` 的孔位集合与最小角裕度。
#[test]
fn sec17_known_hole_sets_for_n6_and_n10() {
    let holes6: Vec<f64> = (0..6).map(|m| bolt_hole_angle_deg(6, m)).collect();
    for expect in [15.0, 75.0, 135.0, 195.0, 255.0, 315.0] {
        assert!(
            holes6.iter().any(|h| (h - expect).abs() < 1e-9),
            "n=6 孔位应含 {expect}°，实际 {holes6:?}"
        );
    }
    assert!(
        (holes6
            .iter()
            .map(|h| h.rem_euclid(90.0))
            .fold(90.0, f64::min)
            - 15.0)
            .abs()
            < 1e-9
    );

    let holes10: Vec<f64> = (0..10).map(|m| bolt_hole_angle_deg(10, m)).collect();
    for expect in [
        9.0, 45.0, 81.0, 117.0, 153.0, 189.0, 225.0, 261.0, 297.0, 333.0,
    ] {
        assert!(
            holes10.iter().any(|h| (h - expect).abs() < 1e-9),
            "n=10 孔位应含 {expect}°，实际 {holes10:?}"
        );
    }
}
