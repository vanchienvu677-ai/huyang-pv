//! 补充人孔标准原表记录（接续 `component_tables`，避免单文件超棘轮行数上限）

use crate::component_tables::{ManholeHandholeRecord, mh_rec};

/// 补充收录的国标人孔规格（`HG/T 21521-2014 DN500 PN1.6 RF` 等）
pub(crate) const EXTRA_MANHOLE_RECORDS: &[ManholeHandholeRecord] = &[mh_rec(
    "HG/T 21521-2014",
    "垂直吊盖带颈对焊法兰人孔",
    "21521",
    "垂直吊盖",
    "RF",
    false,
    500,
    1.6,
    530.0,
    12.0,
    715.0,
    650.0,
    30.0,
    20,
    "M27×20",
    140.0,
    42.0,
    24.0,
    301.0,
    445.0,
    72.0,
    725.0,
    14.0,
    "HG/T 20610-2009",
    281.0,
)];

#[cfg(test)]
mod tests {
    use crate::component_tables::find_manhole_handhole_exact;

    #[test]
    fn finds_hgt21521_dn500_pn16_rf() -> Result<(), &'static str> {
        let rec = find_manhole_handhole_exact(false, Some("21521"), Some("RF"), 500, 1.6)
            .ok_or("HG/T 21521-2014 DN500 PN1.6 RF 应能精确检索")?;
        assert_eq!(rec.dn_mm, 500);
        assert!((rec.pn_mpa - 1.6).abs() < 1e-6);
        assert_eq!(rec.facing, "RF");
        assert!((rec.mass_kg - 281.0).abs() < 1e-6);
        Ok(())
    }
}
