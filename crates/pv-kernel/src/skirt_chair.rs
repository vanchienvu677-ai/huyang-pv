//! 裙座螺栓座钢材量与 3D 内核计重的差分验证（计算本体已下沉至 `pv_model::skirt_chair`）。

#[cfg(test)]
mod tests {
    use pv_model::presets::preset_y101_spray_tower;
    use pv_model::{MainComponentKind, SkirtChairSteel};

    #[test]
    fn kernel_skirt_weight_includes_exactly_this_chair_steel() {
        // 同一份文档把螺栓座改成无筋板盖板的“单环板”，3D 裙座实体的体积 / 重量差
        // 必须恰好等于本函数给出的钢材量——证明内核计重调的就是这个函数
        let doc = preset_y101_spray_tower();
        let with_chair = crate::evaluate_document(&doc);
        let mut bare_doc = preset_y101_spray_tower();
        if let Some(skirt) = bare_doc
            .assemblies
            .iter_mut()
            .flat_map(|a| &mut a.main_chain)
            .find(|m| matches!(m.kind, MainComponentKind::Skirt { .. }))
            && let MainComponentKind::Skirt { chair_spec, .. } = &mut skirt.kind
        {
            chair_spec.chair_type = "单环板".to_string();
        }
        let bare = crate::evaluate_document(&bare_doc);

        let mut checked = false;
        if let Some(skirt) = doc
            .assemblies
            .iter()
            .flat_map(|a| &a.main_chain)
            .find(|m| matches!(m.kind, MainComponentKind::Skirt { .. }))
            && let MainComponentKind::Skirt {
                bottom_diameter_mm,
                thickness_mm,
                base_ring_od_mm,
                base_ring_thickness_mm,
                anchor_bolt_count,
                anchor_bolt_size,
                anchor_bolt_circle_mm,
                chair_spec,
                ..
            } = &skirt.kind
            && let (Some(p_full), Some(p_bare)) = (
                with_chair.props_by_id.get(&skirt.id),
                bare.props_by_id.get(&skirt.id),
            )
        {
            checked = true;
            let steel = pv_model::skirt_chair_steel_for_bolt(
                *bottom_diameter_mm,
                *bottom_diameter_mm + 2.0 * *thickness_mm,
                *base_ring_od_mm,
                *base_ring_thickness_mm,
                *anchor_bolt_count,
                *anchor_bolt_circle_mm,
                Some(anchor_bolt_size.as_str()),
                chair_spec,
            );
            assert!(
                steel.is_some_and(|s| s.total_volume_m3() > 0.0),
                "Y-101 预设裙座应带筋板盖板"
            );
            let expected_vol = steel.map_or(0.0, SkirtChairSteel::total_volume_m3);
            let rho = p_bare.weight_kg / p_bare.solid_volume_m3;
            let vol_diff = p_full.solid_volume_m3 - p_bare.solid_volume_m3;
            assert!(
                (vol_diff - expected_vol).abs() < 1.0e-9 * expected_vol,
                "3D 裙座体积差 {vol_diff} 应等于螺栓座钢材量 {expected_vol}"
            );
            let weight_diff = p_full.weight_kg - p_bare.weight_kg;
            assert!(
                (weight_diff - expected_vol * rho).abs() < 1.0e-6,
                "3D 裙座重量差 {weight_diff} 应等于螺栓座钢材量 × 密度"
            );
        }
        assert!(checked, "Y-101 预设应含裙座，且场景中能取到其物理属性");
    }
}
