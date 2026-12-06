//! Rev 设计变更对比字段级比较与格式化辅助

use super::types::FieldChange;
use crate::bom_workbook::ExcelBomLine;
use crate::dxf::ShellWeldSeamEntry;

/// 数值格式化（固定小数位去尾零；`-0` 归零）
pub(crate) fn fmt_num(v: f64, decimals: usize) -> String {
    let mut s = format!("{v:.decimals$}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        s = "0".to_string();
    }
    s
}

/// 浮点比较（1e-6 容差）
fn feq(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Option<f64> 展示（`None` → `—`）
fn opt_num(v: Option<f64>, decimals: usize) -> String {
    v.map_or_else(|| "—".to_string(), |x| fmt_num(x, decimals))
}

/// 文本比较辅助
fn text_field(field: &str, base: &str, target: &str) -> Option<FieldChange> {
    (base.trim() != target.trim()).then(|| FieldChange {
        field: field.to_string(),
        base: base.trim().to_string(),
        target: target.trim().to_string(),
    })
}

/// Option 文本比较（`None` → `—`）
fn opt_text_field(field: &str, base: Option<&str>, target: Option<&str>) -> Option<FieldChange> {
    let b = base.map_or("—", str::trim);
    let t = target.map_or("—", str::trim);
    (b != t).then(|| FieldChange {
        field: field.to_string(),
        base: b.to_string(),
        target: t.to_string(),
    })
}

/// 数值比较（容差 1e-6；展示 3 位小数）
fn num_field(field: &str, base: f64, target: f64) -> Option<FieldChange> {
    (!feq(base, target)).then(|| FieldChange {
        field: field.to_string(),
        base: fmt_num(base, 3),
        target: fmt_num(target, 3),
    })
}

/// Option 数值比较（容差 1e-6；`None` → `—`）
fn opt_num_field(field: &str, base: Option<f64>, target: Option<f64>) -> Option<FieldChange> {
    match (base, target) {
        (None, None) => None,
        (Some(b), Some(t)) if feq(b, t) => None,
        (Some(b), Some(t)) => Some(FieldChange {
            field: field.to_string(),
            base: fmt_num(b, 3),
            target: fmt_num(t, 3),
        }),
        (b, t) => Some(FieldChange {
            field: field.to_string(),
            base: opt_num(b, 3),
            target: opt_num(t, 3),
        }),
    }
}

/// 两条对齐 BOM 行的字段级差异（空切片 = 未变化）
pub(crate) fn diff_bom_fields(base: &ExcelBomLine, target: &ExcelBomLine) -> Vec<FieldChange> {
    let mut out = Vec::new();
    let mut push = |fc: Option<FieldChange>| {
        if let Some(fc) = fc {
            out.push(fc);
        }
    };
    if base.item_no != target.item_no {
        push(Some(FieldChange {
            field: "件号".to_string(),
            base: base.item_no.to_string(),
            target: target.item_no.to_string(),
        }));
    }
    push(opt_text_field(
        "位号",
        base.nozzle_tag.as_deref(),
        target.nozzle_tag.as_deref(),
    ));
    push(text_field(
        "类别",
        &base.category_label,
        &target.category_label,
    ));
    push(text_field("名称", &base.name, &target.name));
    push(text_field(
        "标准/型号",
        &base.standard_or_drawing,
        &target.standard_or_drawing,
    ));
    push(text_field("规格", &base.spec, &target.spec));
    push(text_field(
        "下料尺寸",
        &base.cutting_size,
        &target.cutting_size,
    ));
    push(text_field("材质", &base.material, &target.material));
    if base.quantity != target.quantity {
        push(Some(FieldChange {
            field: "数量".to_string(),
            base: base.quantity.to_string(),
            target: target.quantity.to_string(),
        }));
    }
    if base.spare_quantity != target.spare_quantity {
        push(Some(FieldChange {
            field: "备件数".to_string(),
            base: base.spare_quantity.to_string(),
            target: target.spare_quantity.to_string(),
        }));
    }
    push(num_field(
        "单重(kg)",
        base.unit_weight_kg,
        target.unit_weight_kg,
    ));
    push(num_field(
        "净重(kg)",
        base.total_weight_kg,
        target.total_weight_kg,
    ));
    push(opt_num_field(
        "投料重(kg)",
        base.blank_weight_kg,
        target.blank_weight_kg,
    ));
    push(opt_num_field(
        "净长(m)",
        base.net_length_m,
        target.net_length_m,
    ));
    if base.procurement_source != target.procurement_source {
        push(Some(FieldChange {
            field: "采购来源".to_string(),
            base: base.procurement_source.label().to_string(),
            target: target.procurement_source.label().to_string(),
        }));
    }
    if base.standard_mark != target.standard_mark {
        push(Some(FieldChange {
            field: "标准符合性".to_string(),
            base: base.standard_mark.label().to_string(),
            target: target.standard_mark.label().to_string(),
        }));
    }
    push(text_field("备注", &base.remarks, &target.remarks));
    out
}

/// 两条对齐焊缝的字段级差异
pub(crate) fn diff_weld_fields(
    base: &ShellWeldSeamEntry,
    target: &ShellWeldSeamEntry,
) -> Vec<FieldChange> {
    let mut out = Vec::new();
    let mut push = |fc: Option<FieldChange>| {
        if let Some(fc) = fc {
            out.push(fc);
        }
    };
    push(text_field("焊缝类别", &base.seam_class, &target.seam_class));
    push(text_field(
        "所属筒节",
        &base.course_name,
        &target.course_name,
    ));
    push(text_field("材质", &base.material, &target.material));
    push(num_field(
        "厚度(mm)",
        base.thickness_mm,
        target.thickness_mm,
    ));
    push(num_field("长度(mm)", base.length_mm, target.length_mm));
    push(text_field(
        "位置",
        &base.position_label,
        &target.position_label,
    ));
    if base.stagger_ok != target.stagger_ok {
        push(Some(FieldChange {
            field: "错缝校核".to_string(),
            base: if base.stagger_ok {
                "满足"
            } else {
                "不满足"
            }
            .to_string(),
            target: if target.stagger_ok {
                "满足"
            } else {
                "不满足"
            }
            .to_string(),
        }));
    }
    if base.near_opening_rt100 != target.near_opening_rt100 {
        push(Some(FieldChange {
            field: "邻近开孔 100% RT".to_string(),
            base: if base.near_opening_rt100 {
                "是"
            } else {
                "否"
            }
            .to_string(),
            target: if target.near_opening_rt100 {
                "是"
            } else {
                "否"
            }
            .to_string(),
        }));
    }
    out
}
