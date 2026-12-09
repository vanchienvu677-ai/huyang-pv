//! 封头水密回归测试：无极孔标准封头内壁与底部直边端面环面补齐后必须闭合。

#[allow(unused_imports)]
use crate::main_parts::*;
#[allow(unused_imports)]
use crate::mesh_builders::*;
use pv_model::SphericalHeadKind;
/// 缺陷回归：无极孔标准封头曾缺内壁与底部直边端面环面导致 `NON_WATERTIGHT_SOLID`。
/// 内壁始终发射 + 底环封口 + 极孔孔壁与内外切口环逐位对齐后，各型封头必须水密闭合。
#[test]
fn solid_heads_without_openings_are_watertight_closed_solids() {
    let empty: Vec<ShellOpening> = Vec::new();
    for flipped in [false, true] {
        let elliptical = make_elliptical_head(800.0, 12.0, 40.0, flipped, 48, 24, 0.0, &empty);
        assert!(
            elliptical.is_watertight_closed(),
            "无极孔标准椭圆封头 flipped={flipped} 必须水密闭合（缺内壁/底环面曾致非水密）"
        );
        let dished = make_spherical_dished_head(
            SphericalHeadKind::Torispherical,
            800.0,
            12.0,
            350.0,
            1600.0,
            120.0,
            40.0,
            flipped,
            48,
            24,
            0.0,
            &empty,
        );
        assert!(
            dished.is_watertight_closed(),
            "无极孔碟形封头 flipped={flipped} 必须水密闭合"
        );
    }
    let polar = make_elliptical_head(800.0, 12.0, 40.0, false, 48, 24, 220.0, &empty);
    assert!(
        polar.is_watertight_closed(),
        "带极孔椭圆封头必须水密闭合（孔壁须与内外壁切口环逐位对齐闭合）"
    );
}
