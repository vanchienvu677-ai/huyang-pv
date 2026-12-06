//! 万管级实例化渲染压测（第 2C-B 批自 tests/mod.rs 拆出的独立子模块）
//!
//! 与正式工程解耦：此类万管密度仅作为内核实例化管束能力的上限自检，
//! 不再出现在生产 Ribbon（见 stress_dev 隔离副本入口）。

use super::*;

#[test]
fn stress_tube_bundle_reaches_high_density_without_16mm_clamp() {
    let mut doc = preset_3e_128_kettle_exchanger();
    for ap in &mut doc.assemblies {
        for mc in &mut ap.main_chain {
            for att in &mut mc.attachments {
                if let AttachmentKind::TubeBundle {
                    tube_od_mm,
                    pitch_mm,
                    ..
                } = &mut att.kind
                {
                    *tube_od_mm = 7.0;
                    *pitch_mm = 8.4;
                }
            }
        }
    }
    let scene = evaluate_document(&doc);
    assert!(scene.summary.instance_count >= 15_000);
}
