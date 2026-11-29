//! GB/T 985.1-2008 / GB/T 985.2-2008 推荐焊缝坡口尺寸标准表
//!
//! 数据真源：`assets/standards/gb985_grooves.json`，逐条录入自官方标准原文：
//! - `GB/T 985.1-2008` 《气焊、焊条电弧焊、气体保护焊和高能束焊的推荐坡口》（表1~表4）
//! - `GB/T 985.2-2008` 《埋弧焊的推荐坡口》（表1~表2）

use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

const GB985_GROOVES_JSON: &str = include_str!("../../../assets/standards/gb985_grooves.json");

#[derive(Debug, Clone, Deserialize)]
struct Gb985GroovesFile {
    #[serde(default)]
    records: Vec<Gb985GrooveRecord>,
}

/// GB/T 985.1 / 985.2 推荐坡口尺寸单条标准记录
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gb985GrooveRecord {
    /// 执行标准号（`"GB/T 985.1-2008"` 或 `"GB/T 985.2-2008"`）
    pub standard: String,
    /// 标准所在表名（如 `"表1 单面对接焊坡口"`）
    pub table: String,
    /// 表中序号
    pub item_no: u32,
    /// 细分类代号
    pub groove_kind: String,
    /// 映射至内部积分模型型式（`"SquareI"` / `"SingleV"` / `"DoubleX"` / `"SingleU"` / `"DoubleU"` / `"FilletSingle"` / `"FilletDouble"`）
    pub mapped_groove_type: String,
    /// 是否为双面焊坡口
    pub double_sided: bool,
    /// 坡口标准名称
    pub name: String,
    /// 适用最小母材厚度（mm）
    pub thickness_min_mm: f64,
    /// 最小厚度边界是否闭合（`>=`）
    pub thickness_min_inclusive: bool,
    /// 适用最大母材厚度（mm，`None` 表示无上限）
    pub thickness_max_mm: Option<f64>,
    /// 最大厚度边界是否闭合（`<=`）
    pub thickness_max_inclusive: bool,
    /// 原表角度记法：`"alpha"`（总角 α）或 `"beta"`（坡口面角 β）
    pub angle_kind: Option<String>,
    /// 坡口角/面角下限（度）
    pub angle_min_deg: Option<f64>,
    /// 坡口角/面角上限（度）
    pub angle_max_deg: Option<f64>,
    /// 推荐角度值（度，按原表注记 notation）
    pub angle_recommended_deg: Option<f64>,
    /// 根部间隙 b 下限（mm）
    pub root_gap_min_mm: Option<f64>,
    /// 根部间隙 b 上限（mm）
    pub root_gap_max_mm: Option<f64>,
    /// 推荐根部间隙 b（mm）
    pub root_gap_recommended_mm: Option<f64>,
    /// 钝边 c 下限（mm）
    pub root_face_min_mm: Option<f64>,
    /// 钝边 c 上限（mm）
    pub root_face_max_mm: Option<f64>,
    /// 推荐钝边 c（mm）
    pub root_face_recommended_mm: Option<f64>,
    /// U 形坡口根部圆弧半径 R 下限（mm）
    pub u_root_radius_min_mm: Option<f64>,
    /// U 形坡口根部圆弧半径 R 上限（mm）
    pub u_root_radius_max_mm: Option<f64>,
    /// 推荐 U 形坡口根部圆弧半径 R（mm）
    pub u_root_radius_recommended_mm: Option<f64>,
    /// 原文坡口深度或间隙补充表达式
    pub groove_depth_expr: Option<String>,
    /// 适用的焊接方法代号（ISO 4063 代号：111/12/13/141 等）
    pub welding_methods: Vec<String>,
    /// 标准原文备注
    pub notes: Option<String>,
}

/// 按“推荐值 > 上下限中点 > 单边界 > 0.0”解析标准范围参数
fn resolve_range_midpoint(recommended: Option<f64>, min: Option<f64>, max: Option<f64>) -> f64 {
    if let Some(v) = recommended {
        return v;
    }
    match (min, max) {
        (Some(a), Some(b)) => 0.5 * (a + b),
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => 0.0,
    }
}

impl Gb985GrooveRecord {
    /// 判断给定母材厚度（mm）是否落在该记录的标准适用区间内
    #[must_use]
    pub fn matches_thickness(&self, thickness_mm: f64) -> bool {
        if !thickness_mm.is_finite() || thickness_mm <= 0.0 {
            return false;
        }
        let min_ok = if self.thickness_min_inclusive {
            thickness_mm >= self.thickness_min_mm - 1e-9
        } else {
            thickness_mm > self.thickness_min_mm + 1e-9
        };
        let max_ok = match self.thickness_max_mm {
            None => true,
            Some(max_t) => {
                if self.thickness_max_inclusive {
                    thickness_mm <= max_t + 1e-9
                } else {
                    thickness_mm < max_t - 1e-9
                }
            }
        };
        min_ok && max_ok
    }

    /// 换算为积分器所需的坡口**总夹角**（度）：`alpha` 原样返回，`beta` 按 `2 * beta` 换算
    #[must_use]
    pub fn total_groove_angle_deg(&self) -> f64 {
        let raw = resolve_range_midpoint(
            self.angle_recommended_deg,
            self.angle_min_deg,
            self.angle_max_deg,
        );
        if self.angle_kind.as_deref() == Some("beta") {
            raw * 2.0
        } else {
            raw
        }
    }

    /// 结合母材厚度返回推荐根部间隙 b（mm）
    #[must_use]
    pub fn resolved_root_gap_mm(&self, thickness_mm: f64) -> f64 {
        if let Some(b) = self.root_gap_recommended_mm {
            return b;
        }
        if self.mapped_groove_type == "SquareI" {
            let max_b = self.root_gap_max_mm.unwrap_or(4.0);
            if self.double_sided {
                return (thickness_mm * 0.5).min(max_b);
            }
            return thickness_mm.min(max_b);
        }
        resolve_range_midpoint(None, self.root_gap_min_mm, self.root_gap_max_mm)
    }

    /// 返回推荐钝边高度 c（mm）
    #[must_use]
    pub fn resolved_root_face_mm(&self) -> f64 {
        resolve_range_midpoint(
            self.root_face_recommended_mm,
            self.root_face_min_mm,
            self.root_face_max_mm,
        )
    }

    /// 返回推荐 U 形坡口根部圆弧半径 R（mm）
    #[must_use]
    pub fn resolved_u_root_radius_mm(&self) -> f64 {
        resolve_range_midpoint(
            self.u_root_radius_recommended_mm,
            self.u_root_radius_min_mm,
            self.u_root_radius_max_mm,
        )
    }
}

static GB985_GROOVE_RECORDS: LazyLock<Vec<Gb985GrooveRecord>> = LazyLock::new(|| {
    serde_json::from_str::<Gb985GroovesFile>(GB985_GROOVES_JSON)
        .map(|f| f.records)
        .unwrap_or_default()
});

/// 查表解析出的标准坡口几何推荐值（mm / deg）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gb985RecommendedGeometry {
    /// 命中的标准号（如 `"GB/T 985.1-2008"`）
    pub standard: &'static str,
    /// 命中的标准表名与条目序号说明
    pub citation: String,
    /// 是否双面焊
    pub double_sided: bool,
    /// 根部间隙 b（mm）
    pub root_gap_mm: f64,
    /// 钝边高度 c（mm）
    pub root_face_mm: f64,
    /// 坡口总夹角 α 或 2β（度）
    pub total_groove_angle_deg: f64,
    /// U 形坡口根部圆弧半径 R（mm，非 U 形为 0.0）
    pub u_root_radius_mm: f64,
}

/// 返回加载的 GB/T 985.1/.2 全部坡口标准记录切片
#[must_use]
pub fn all_gb985_groove_records() -> &'static [Gb985GrooveRecord] {
    &GB985_GROOVE_RECORDS
}

/// 按标准号（可选，如 `"985.1"` 或 `"985.2"`）、坡口型式代号与母材厚度（mm）查找最匹配的原表记录
#[must_use]
pub fn find_gb985_groove_record(
    standard_filter: Option<&str>,
    mapped_groove_type: &str,
    thickness_mm: f64,
) -> Option<&'static Gb985GrooveRecord> {
    let std_q = standard_filter.map(str::trim).filter(|s| !s.is_empty());
    let matches: Vec<&'static Gb985GrooveRecord> = GB985_GROOVE_RECORDS
        .iter()
        .filter(|r| {
            std_q.is_none_or(|q| r.standard.contains(q))
                && r.mapped_groove_type
                    .eq_ignore_ascii_case(mapped_groove_type)
                && r.matches_thickness(thickness_mm)
        })
        .collect();

    if matches.is_empty() {
        return None;
    }

    // 优先选择具有带钝边常规工艺且厚度区间更窄/更贴合的记录
    matches.into_iter().min_by(|a, b| {
        let a_span = a.thickness_max_mm.unwrap_or(1000.0) - a.thickness_min_mm;
        let b_span = b.thickness_max_mm.unwrap_or(1000.0) - b.thickness_min_mm;
        a_span
            .total_cmp(&b_span)
            .then_with(|| a.item_no.cmp(&b.item_no))
    })
}

/// 按坡口型式代号与母材厚度（mm）解析 GB/T 985 标准几何推荐参数
#[must_use]
pub fn recommend_gb985_geometry(
    standard_filter: Option<&str>,
    mapped_groove_type: &str,
    thickness_mm: f64,
) -> Option<Gb985RecommendedGeometry> {
    let rec = find_gb985_groove_record(standard_filter, mapped_groove_type, thickness_mm)?;
    Some(Gb985RecommendedGeometry {
        standard: if rec.standard.contains("985.2") {
            "GB/T 985.2-2008"
        } else {
            "GB/T 985.1-2008"
        },
        citation: format!("{} {} 序号{}", rec.standard, rec.table, rec.item_no),
        double_sided: rec.double_sided,
        root_gap_mm: rec.resolved_root_gap_mm(thickness_mm),
        root_face_mm: rec.resolved_root_face_mm(),
        total_groove_angle_deg: rec.total_groove_angle_deg(),
        u_root_radius_mm: rec.resolved_u_root_radius_mm(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gb985_json_loads_and_matches_thickness_ranges() -> Result<(), &'static str> {
        assert!(all_gb985_groove_records().len() >= 20);

        // 单 V 坡口：8mm 命中 GB/T 985.1 表1（3<t<=10 或 5<=t<=40）
        let v8 = recommend_gb985_geometry(Some("985.1"), "SingleV", 8.0)
            .ok_or("SingleV 8mm should match 985.1")?;
        assert!(v8.total_groove_angle_deg >= 40.0 && v8.total_groove_angle_deg <= 60.0);
        assert!(v8.root_gap_mm >= 0.0 && v8.root_gap_mm <= 4.0);

        // 单 V 坡口：20mm 命中带钝边 V 形（5<=t<=40，α≈60°）
        let v20 = recommend_gb985_geometry(Some("985.1"), "SingleV", 20.0)
            .ok_or("SingleV 20mm should match 985.1")?;
        assert_eq!(v20.total_groove_angle_deg, 60.0);
        assert!(v20.root_face_mm >= 2.0 && v20.root_face_mm <= 4.0);

        // 双 U 坡口：36mm 命中表2 序号7（t>=30，β=8~12° -> 总角 20°, R=6）
        let du36 = recommend_gb985_geometry(Some("985.1"), "DoubleU", 36.0)
            .ok_or("DoubleU 36mm should match 985.1")?;
        assert_eq!(du36.total_groove_angle_deg, 20.0);
        assert_eq!(du36.u_root_radius_mm, 6.0);
        assert!(du36.double_sided);

        // 埋弧焊 DoubleX：24mm 命中 GB/T 985.2 表2 序号4（t>=16）
        let saw_x = recommend_gb985_geometry(Some("985.2"), "DoubleX", 24.0)
            .ok_or("Saw DoubleX 24mm should match 985.2")?;
        assert_eq!(saw_x.standard, "GB/T 985.2-2008");
        assert!(saw_x.root_face_mm >= 4.0 && saw_x.root_face_mm <= 10.0);

        // 超出适用范围（例如 2mm 查 DoubleU）返回 None
        assert!(recommend_gb985_geometry(Some("985.1"), "DoubleU", 2.0).is_none());
        Ok(())
    }
}
