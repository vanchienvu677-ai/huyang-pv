use super::types::{VesselFlangeNeck, VesselFlangeRecord, VesselFlangeType};

// 按原表列顺序保留一行。页码以归档合订本封面为第 1 页。
macro_rules! flange {
    ($std:literal, $kind:ident, $code:literal, $dn:literal, $pn:literal, $pn_label:literal,
     [$d:literal,$d1:literal,$d2:literal,$d3:literal,$d4:literal,$t:literal,$h:literal],
     [$hole:literal,$stud:literal,$count:literal], $neck:expr, $tg:expr,
     $body:expr, $lining:expr, [$p1:literal,$pdf1:literal,$p2:literal,$pdf2:literal]) => {
        VesselFlangeRecord {
            standard: $std,
            spec_key: concat!($code, "-DN", stringify!($dn), "-", $pn_label),
            flange_type: VesselFlangeType::$kind,
            dn_mm: $dn,
            pn_bar: $pn,
            flange_od: $d as f64,
            bolt_circle: $d1 as f64,
            bolt_hole_dia: $hole as f64,
            bolt_count: $count,
            thickness_c: $t as f64,
            total_height_h: $h as f64,
            rf_dia_d: $d3 as f64,
            // 各册图 1（印刷 25/38/54，PDF 23/35/49），平密封面台阶 3 mm。
            rf_height_f1: 3.0,
            concave_rim_od_mm: $d2 as f64,
            convex_od_mm: $d4 as f64,
            stud_diameter_mm: $stud,
            stud_thread: match $stud {
                36 => "M36×3",
                42 => "M42×3",
                48 => "M48×3",
                _ => concat!("M", stringify!($stud)),
            },
            neck: $neck,
            tongue_groove_width_mm: $tg,
            nominal_masses_kg: $body,
            lining_ring_masses_kg: $lining,
            source: concat!(
                $std,
                " 表 1（印刷 ",
                stringify!($p1),
                " / PDF ",
                stringify!($pdf1),
                "），表 2（印刷 ",
                stringify!($p2),
                " / PDF ",
                stringify!($pdf2),
                "）"
            ),
        }
    };
}

mod nbt47021;
mod nbt47022;
mod nbt47023;

const SERIES: [&[VesselFlangeRecord]; 3] = [nbt47021::ROWS, nbt47022::ROWS, nbt47023::ROWS];
const COUNT: usize = SERIES[0].len() + SERIES[1].len() + SERIES[2].len();

/// 已核对的 NB/T 47021~47023-2012 表 1 与表 2 数据。
pub const VESSEL_FLANGE_STANDARDS: &[VesselFlangeRecord] = &{
    let mut records = [SERIES[0][0]; COUNT];
    let mut series = 0;
    let mut dest = 0;
    while series < SERIES.len() {
        let mut row = 0;
        while row < SERIES[series].len() {
            records[dest] = SERIES[series][row];
            row += 1;
            dest += 1;
        }
        series += 1;
    }
    records
};
