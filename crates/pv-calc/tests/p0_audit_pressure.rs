//! P0 复核修复回归：非有限设计压力必须标记为非法输入，绝不可降级成「常压设备」。
//!
//! 独立集成测试文件（`crates/pv-calc/tests/`），避免生产模块 `compliance.rs` 行数棘轮回升。

use pv_calc::compliance::{PressureTestBasis, PressureTestEngine};

#[test]
fn non_finite_design_pressure_is_invalid_not_atmospheric() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let r = PressureTestEngine::calculate(bad, 150.0, 150.0, PressureTestBasis::GbT150Vessel);
        assert!(r.invalid_input, "p={bad} 应标记 invalid_input");
        assert!(!r.is_atmospheric, "p={bad} 不得判为常压设备");
        assert!(
            r.describe().contains("非法"),
            "p={bad} 说明应明确提示非法: {}",
            r.describe()
        );
    }
    // 真正常压（p=0）仍是常压，不受影响
    let atm = PressureTestEngine::calculate(0.0, 150.0, 150.0, PressureTestBasis::GbT150Vessel);
    assert!(atm.is_atmospheric);
    assert!(!atm.invalid_input);
    assert!(atm.describe().contains("常压"));
}
