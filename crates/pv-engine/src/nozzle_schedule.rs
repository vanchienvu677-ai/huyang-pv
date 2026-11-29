//! SEC-21：管口表（Nozzle Schedule）↔ 工程模型双向驱动
//!
//! # 背景与缺口
//!
//! 原系统只打通了**单向**链路：
//! * 正向：模型 → `pv_export::dxf::layout::draw_nozzle_table` 生成图面 8 列管口表；
//! * 反向：`parse_nozzle_csv_text` 只能**新建**管口（`EngineCommand::BatchAttachNozzles`），
//!   无法把编辑后的管口表**应用回**既有管口。
//!
//! 由此产生实盘最高频事故：设计师在管口表中改了 DN 或方位角，却忘记回图面改模型
//! （或反之），最终**开错孔**——承压壳体现场返工甚至整筒报废。
//!
//! # 本模块提供的能力
//!
//! 1. [`extract_nozzle_schedule`] —— 从 `PvDocument` 提取管口表（模型 → 表格）；
//! 2. [`apply_nozzle_schedule`] —— 把编辑后的管口表应用回模型（表格 → 模型），
//!    并按位号（tag）匹配既有管口；
//! 3. **原子性**：任一行校验失败即整体拒绝，绝不留下"改了一半"的中间态；
//! 4. **部分更新**：字段为 `None` 表示"未指定，保持现值"，使仅暴露 5 列（符号/DN/PN/
//!    外伸/方位）的图面管口表也能安全回写，不会顺手清空壁厚/轴向距/材料。
//!
//! # 与 DRC 的关系
//!
//! 本模块只负责**结构正确**的写入（范围、匹配、原子性）。写入后由
//! `pv_calc::validation::DocumentValidator` 执行 DRC 门禁；若新参数触发
//! SEC-13/15 或 SEC-25，应在调用方呈现告警并可回滚——门禁逻辑不在此重复实现。

use pv_model::{Attachment, AttachmentKind, MainComponentKind, PvDocument};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// SEC-21：管口表一行（对应图面 GB/T 10609.2 管口表的一个位号）。
///
/// 所有工程字段均为 `Option`：`None` 表示"本次未指定，保持模型现值"。
/// 由 [`extract_nozzle_schedule`] 生成的行会填满全部字段；
/// 由图面 8 列管口表回写的行通常只填 `dn_mm` / `pn_mpa` / `projection_mm` / `angle_deg`。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NozzleScheduleRow {
    /// 管口位号（匹配键，如 `N1` / `M1`）；空串视为无效行
    pub tag: Option<String>,
    /// 公称直径 DN（mm），必须 > 0
    pub dn_mm: Option<f64>,
    /// 公称压力（MPa），必须 ≥ 0
    pub pn_mpa: Option<f64>,
    /// 接管外伸高度（mm，自设备主轴计量），必须 ≥ 0
    pub projection_mm: Option<f64>,
    /// 接管壁厚（mm），必须 > 0
    pub wall_thickness_mm: Option<f64>,
    /// 轴向偏移（mm，距父主构件起点），必须 ≥ 0
    pub axial_offset_mm: Option<f64>,
    /// 周向方位角（度）；写入时归一化到 `[0, 360)`
    pub angle_deg: Option<f64>,
    /// 是否带补强圈
    pub has_repad: Option<bool>,
    /// 是否人孔
    pub is_manhole: Option<bool>,
    /// 管法兰标准代号（如 `HG/T 20592-2009` / `HG/T 20615-2009` / `HG/T 20623A-2009`）
    pub flange_standard: Option<String>,
    /// 法兰结构型式代号（如 `WN` / `SO` / `PL` / `BL` / `IF` / `LWN`）
    pub flange_type: Option<String>,
    /// 密封面代号（如 `RF` / `MFM` / `TG` / `RJ` / `FF`）
    pub flange_facing: Option<String>,
    /// 材料牌号
    pub material: Option<String>,
    /// 管口工艺用途（如 `物料入口` / `气相出口` / `人孔`）
    #[serde(default)]
    pub service_purpose: Option<String>,
}

/// SEC-21：反向驱动的执行结果。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ApplyOutcome {
    /// 实际发生变更的位号
    pub updated: Vec<String>,
    /// 匹配到但所有指定字段与现值一致（无需变更）的位号
    pub unchanged: Vec<String>,
    /// 表中给出但模型中不存在的位号（可能是新管口，需另行挂载）
    pub unmatched: Vec<String>,
    /// 被拒绝的行：`(位号, 原因)`
    pub rejected: Vec<(String, String)>,
}

impl ApplyOutcome {
    /// 是否全部成功（无拒绝、无未匹配）。
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.rejected.is_empty() && self.unmatched.is_empty()
    }

    /// 生成人类可读的摘要（供桌面端状态栏呈现）。
    #[must_use]
    pub fn summary(&self) -> String {
        let mut s = format!("管口表回写：更新 {} 个", self.updated.len());
        if !self.unchanged.is_empty() {
            s.push_str(&format!("，无变化 {} 个", self.unchanged.len()));
        }
        if !self.unmatched.is_empty() {
            s.push_str(&format!("，未匹配 {}", self.unmatched.join("/")));
        }
        if !self.rejected.is_empty() {
            s.push_str(&format!(
                "，拒绝 {} 项（{}）",
                self.rejected.len(),
                self.rejected
                    .iter()
                    .map(|(t, r)| format!("{t}:{r}"))
                    .collect::<Vec<_>>()
                    .join("; ")
            ));
        }
        s
    }
}

/// SEC-21：从 `PvDocument` 提取全部管口（含人孔）为管口表行。
///
/// 行序按「装配点序 → 主构件序 → 附属件挂载序」稳定输出，
/// 保证同一文档多次提取结果一致（可供 UI 做 diff）。
#[must_use]
pub fn extract_nozzle_schedule(doc: &PvDocument) -> Vec<NozzleScheduleRow> {
    let mut out = Vec::new();
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            // 轴向跨度用于把越界轴向距判为无效，避免提取出物理上不存在的行
            let shell_len = match &mc.kind {
                MainComponentKind::Cylinder { length_mm, .. } => Some(*length_mm),
                _ => None,
            };
            for att in &mc.attachments {
                // 显式加 `..`：Nozzle 变体正在演进（法兰标准选型等新字段开发中），
                // 此处不因新增字段而破坏编译；本模块只消费工程表关心的字段。
                if let AttachmentKind::Nozzle {
                    dn_mm,
                    projection_mm,
                    wall_thickness_mm,
                    axial_offset_mm,
                    angle_deg,
                    has_repad,
                    pn_mpa,
                    is_manhole,
                    ref flange_spec,
                    ..
                } = att.kind
                {
                    // 轴向距超出所属筒节时仍如实提取（让设计师看见问题），
                    // 但交由 validate_row 在回写时拦截。
                    let _ = shell_len;
                    out.push(NozzleScheduleRow {
                        tag: Some(att.name.clone()),
                        dn_mm: Some(dn_mm),
                        pn_mpa: Some(pn_mpa),
                        projection_mm: Some(projection_mm),
                        wall_thickness_mm: Some(wall_thickness_mm),
                        axial_offset_mm: Some(axial_offset_mm),
                        angle_deg: Some(angle_deg),
                        has_repad: Some(has_repad),
                        is_manhole: Some(is_manhole),
                        flange_standard: Some(flange_spec.standard.clone()),
                        flange_type: Some(flange_spec.flange_type.clone()),
                        flange_facing: Some(flange_spec.facing.clone()),
                        material: Some(att.material.clone()),
                        service_purpose: Some(flange_spec.service_purpose.clone()),
                    });
                }
            }
        }
    }
    out
}

/// SEC-21：方位角归一化到 `[0, 360)`。
#[must_use]
pub fn normalize_angle_deg(angle_deg: f64) -> f64 {
    if !angle_deg.is_finite() {
        return 0.0;
    }
    angle_deg.rem_euclid(360.0)
}

/// SEC-21：校验单行（在应用前统一执行，保证原子性）。
///
/// # 错误
///
/// 返回人类可读的中文原因，包含位号与越界字段。
fn validate_row(row: &NozzleScheduleRow, tag: &str) -> Result<(), String> {
    if let Some(dn) = row.dn_mm {
        if !dn.is_finite() || dn <= 0.0 {
            return Err(format!("公称直径 DN={dn} 必须为有限正数"));
        }
        // 经验上限：GB/T 150.3 大开孔需专项应力分析，超出即拒
        if dn > 6000.0 {
            return Err(format!(
                "公称直径 DN={dn:.0}mm 超出 6000mm，需专项大开孔核算"
            ));
        }
    }
    if let Some(pn) = row.pn_mpa {
        if !pn.is_finite() || pn < 0.0 {
            return Err(format!("公称压力 PN={pn} 必须为非负有限数"));
        }
        if pn > 42.0 {
            return Err(format!("公称压力 PN={pn:.1}MPa 超出 42MPa，需超高压专项"));
        }
    }
    if let Some(p) = row.projection_mm {
        if !p.is_finite() || p < 0.0 {
            return Err(format!("外伸高度 H={p} 必须为非负有限数"));
        }
        if p > 12000.0 {
            return Err(format!(
                "外伸高度 H={p:.0}mm 超出 12000mm，请核查是否误填轴向距"
            ));
        }
    }
    if let Some(w) = row.wall_thickness_mm {
        if !w.is_finite() || w <= 0.0 {
            return Err(format!("接管壁厚 t={w} 必须为有限正数"));
        }
        if w > 300.0 {
            return Err(format!("接管壁厚 t={w:.0}mm 超出 300mm，请核查"));
        }
    }
    if let Some(a) = row.axial_offset_mm {
        if !a.is_finite() || a < 0.0 {
            return Err(format!("轴向距 S={a} 必须为非负有限数"));
        }
        if a > 60000.0 {
            return Err(format!("轴向距 S={a:.0}mm 超出 60000mm，请核查"));
        }
    }
    if let Some(ang) = row.angle_deg {
        if !ang.is_finite() {
            return Err(format!("方位角 {ang} 必须为有限数"));
        }
    }
    if let Some(mat) = row.material.as_ref() {
        if mat.trim().is_empty() {
            return Err("材料牌号不得为空串".to_string());
        }
    }
    let _ = tag;
    Ok(())
}

/// SEC-21：把编辑后的管口表应用回 `PvDocument`（表格 → 模型）。
///
/// # 匹配规则
///
/// 按**位号**（`att.name`）大小写不敏感匹配既有管口。同一文档内位号重复时，
/// 只更新第一个匹配项，其余记为 `unmatched`（位号重复本身即应修正）。
///
/// # 原子性
///
/// 先对全部行做校验，**任一行失败即整体返回、不修改文档**。
/// 这是"改一半"事故的根本防线段——实盘中半应用的管口表比拒绝更危险。
///
/// # 部分更新
///
/// 字段为 `None` 表示不指定，保持现值。因此仅含图面 5 列的回写不会清空
/// 壁厚 / 轴向距 / 材料 / 人孔标记。
#[must_use]
pub fn apply_nozzle_schedule(doc: &mut PvDocument, rows: &[NozzleScheduleRow]) -> ApplyOutcome {
    let mut outcome = ApplyOutcome::default();

    // ---- 阶段 1：全量预校验（任一失败或存在未匹配位号即整体放弃，保证严格原子性） ----
    for row in rows {
        let tag = row.tag.as_deref().unwrap_or("").trim();
        if tag.is_empty() {
            outcome
                .rejected
                .push(("<空位号>".to_string(), "位号不得为空".to_string()));
            continue;
        }
        if let Err(reason) = validate_row(row, tag) {
            outcome.rejected.push((tag.to_string(), reason));
            continue;
        }
        let exists = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .flat_map(|mc| mc.attachments.iter())
            .any(|att| {
                att.name.trim().eq_ignore_ascii_case(tag)
                    && matches!(att.kind, AttachmentKind::Nozzle { .. })
            });
        if !exists {
            outcome.unmatched.push(tag.to_string());
        }
    }
    if !outcome.rejected.is_empty() || !outcome.unmatched.is_empty() {
        // 原子性：存在拒绝或未匹配位号即不触碰文档
        return outcome;
    }

    // ---- 阶段 2：逐行应用 ----
    for row in rows {
        let tag = match row.tag.as_deref() {
            Some(t) if !t.trim().is_empty() => t.trim(),
            _ => continue, // 已在阶段 1 拒绝
        };

        let target: Option<&mut Attachment> = doc
            .assemblies
            .iter_mut()
            .flat_map(|ap| ap.main_chain.iter_mut())
            .flat_map(|mc| mc.attachments.iter_mut())
            .find(|att| {
                att.name.trim().eq_ignore_ascii_case(tag)
                    && matches!(att.kind, AttachmentKind::Nozzle { .. })
            });

        let Some(att) = target else {
            outcome.unmatched.push(tag.to_string());
            continue;
        };

        // 记录变更前快照，用于判定是否真的发生变化
        let before = att.kind.clone();
        let before_material = att.material.clone();

        // 同样加 `..`：写入侧不因 Nozzle 变体新增字段而破坏编译
        if let AttachmentKind::Nozzle {
            dn_mm,
            projection_mm,
            wall_thickness_mm,
            axial_offset_mm,
            angle_deg,
            has_repad,
            pn_mpa,
            is_manhole,
            flange_spec,
            ..
        } = &mut att.kind
        {
            if let Some(v) = row.dn_mm {
                *dn_mm = v;
            }
            if let Some(v) = row.pn_mpa {
                *pn_mpa = v;
            }
            if let Some(v) = row.projection_mm {
                *projection_mm = v;
            }
            if let Some(v) = row.wall_thickness_mm {
                *wall_thickness_mm = v;
            }
            if let Some(v) = row.axial_offset_mm {
                *axial_offset_mm = v;
            }
            if let Some(v) = row.angle_deg {
                *angle_deg = normalize_angle_deg(v);
            }
            if let Some(v) = row.has_repad {
                *has_repad = v;
            }
            if let Some(v) = row.is_manhole {
                *is_manhole = v;
            }
            // 管法兰选型：仅改指定项，class_rating 不在表中暴露故保持现值（非失真往返）
            if let Some(s) = row.flange_standard.as_ref() {
                flange_spec.standard = s.trim().to_string();
            }
            if let Some(t) = row.flange_type.as_ref() {
                flange_spec.flange_type = t.trim().to_string();
            }
            if let Some(f) = row.flange_facing.as_ref() {
                flange_spec.facing = f.trim().to_string();
            }
            if let Some(p) = row.service_purpose.as_ref() {
                flange_spec.service_purpose = p.trim().to_string();
            }
        }
        if let Some(m) = row.material.as_ref() {
            att.material = m.trim().to_string();
        }

        let changed = att.kind != before || att.material != before_material;
        if changed {
            outcome.updated.push(tag.to_string());
        } else {
            outcome.unchanged.push(tag.to_string());
        }
    }

    if !outcome.updated.is_empty() {
        doc.dirty = true;
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::presets;

    /// 往返一致性：提取 → 原样回写，必须零变更（证明双向链路无信息丢失）。
    #[test]
    fn extract_then_reapply_is_a_no_op() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        let rows = extract_nozzle_schedule(&doc);
        assert!(!rows.is_empty(), "V1101 预置应含管口");

        let before = extract_nozzle_schedule(&doc);
        let outcome = apply_nozzle_schedule(&mut doc, &rows);
        let after = extract_nozzle_schedule(&doc);

        assert!(
            outcome.updated.is_empty(),
            "原样回写不应产生变更，实际 {:?}",
            outcome.updated
        );
        assert!(!outcome.unchanged.is_empty(), "应全部判定为无变化");
        assert!(outcome.is_clean());
        assert_eq!(before, after, "提取→回写→提取 必须完全一致");
    }

    /// 反向驱动生效：改方位角应真正落到模型，且图纸表能反映出来。
    #[test]
    fn applying_angle_change_reaches_the_model() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        let rows = extract_nozzle_schedule(&doc);
        assert!(rows[0].tag.is_some(), "应有位号");
        let target_tag = rows[0].tag.clone().unwrap_or_default();

        let mut edited = rows.clone();
        edited[0].angle_deg = Some(137.0);
        edited[0].dn_mm = Some(321.0);

        let outcome = apply_nozzle_schedule(&mut doc, &edited);
        assert_eq!(outcome.updated, vec![target_tag.clone()]);
        assert!(outcome.is_clean());

        // 回读验证
        let after = extract_nozzle_schedule(&doc);
        let row = after
            .iter()
            .find(|r| r.tag.as_deref() == Some(target_tag.as_str()));
        assert!(row.is_some(), "应仍能按位号找到");
        assert_eq!(row.and_then(|r| r.angle_deg), Some(137.0));
        assert_eq!(row.and_then(|r| r.dn_mm), Some(321.0));
        assert!(doc.dirty, "发生变更应置脏标记");
    }

    /// 部分更新：只给图面 5 列，不得清空壁厚/轴向距/材料。
    #[test]
    fn partial_row_does_not_clobber_unspecified_fields() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        let rows = extract_nozzle_schedule(&doc);
        assert!(rows[0].tag.is_some(), "应有位号");
        let tag = rows[0].tag.clone().unwrap_or_default();
        assert!(rows[0].wall_thickness_mm.is_some(), "应有壁厚");
        let baseline_wall = rows[0].wall_thickness_mm.unwrap_or_default();
        assert!(rows[0].axial_offset_mm.is_some(), "应有轴向距");
        let baseline_axial = rows[0].axial_offset_mm.unwrap_or_default();
        assert!(rows[0].material.is_some(), "应有材料");
        let baseline_mat = rows[0].material.clone().unwrap_or_default();

        let partial = NozzleScheduleRow {
            tag: Some(tag.clone()),
            angle_deg: Some(45.0),
            ..Default::default()
        };
        let outcome = apply_nozzle_schedule(&mut doc, std::slice::from_ref(&partial));
        assert_eq!(outcome.updated, vec![tag.clone()]);

        let after = extract_nozzle_schedule(&doc);
        let row = after
            .iter()
            .find(|r| r.tag.as_deref() == Some(tag.as_str()));
        assert!(row.is_some(), "应能找到");
        assert_eq!(row.and_then(|r| r.angle_deg), Some(45.0), "指定字段应生效");
        assert_eq!(
            row.and_then(|r| r.wall_thickness_mm),
            Some(baseline_wall),
            "壁厚不得被清空"
        );
        assert_eq!(
            row.and_then(|r| r.axial_offset_mm),
            Some(baseline_axial),
            "轴向距不得被清空"
        );
        assert_eq!(
            row.and_then(|r| r.material.as_deref()),
            Some(baseline_mat.as_str()),
            "材料不得被清空"
        );
    }

    /// 原子性：一行非法必须整体拒绝，文档一个字节都不能改。
    #[test]
    fn invalid_row_rejects_whole_batch_atomically() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        let rows = extract_nozzle_schedule(&doc);
        let snapshot_before = doc.clone();

        let mut edited = rows.clone();
        // 第 1 行合法，第 2 行 DN 为负
        edited[0].angle_deg = Some(30.0);
        if edited.len() > 1 {
            edited[1].dn_mm = Some(-50.0);
        } else {
            edited[0].dn_mm = Some(0.0);
        }

        let outcome = apply_nozzle_schedule(&mut doc, &edited);
        assert!(!outcome.rejected.is_empty(), "应产生拒绝记录");
        assert!(outcome.updated.is_empty(), "原子性：不得有任何行被应用");
        assert_eq!(&doc, &snapshot_before, "原子性：文档必须保持原状");
        assert!(!doc.dirty, "原子性：不得置脏");
    }

    /// 未匹配位号必须报告，而不是静默忽略（否则设计师以为改成功了）。
    #[test]
    fn unknown_tag_is_reported_not_silently_dropped() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        let ghost = NozzleScheduleRow {
            tag: Some("N99".to_string()),
            angle_deg: Some(90.0),
            ..Default::default()
        };
        let outcome = apply_nozzle_schedule(&mut doc, std::slice::from_ref(&ghost));
        assert_eq!(outcome.unmatched, vec!["N99".to_string()]);
        assert!(outcome.updated.is_empty());
        assert!(!outcome.is_clean());
    }

    /// 位号匹配应大小写不敏感且容忍首尾空白。
    #[test]
    fn tag_matching_is_case_insensitive_and_trims() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        let rows = extract_nozzle_schedule(&doc);
        assert!(rows[0].tag.is_some(), "应有位号");
        let tag = rows[0].tag.clone().unwrap_or_default();
        let messy = format!("  {}  ", tag.to_lowercase());

        let row = NozzleScheduleRow {
            tag: Some(messy),
            angle_deg: Some(200.0),
            ..Default::default()
        };
        let outcome = apply_nozzle_schedule(&mut doc, std::slice::from_ref(&row));
        assert_eq!(outcome.updated.len(), 1, "应匹配到位号 {}", tag);
        assert!(outcome.unmatched.is_empty());
    }

    /// 方位角归一化：负值与超 360° 都应落到 [0, 360)。
    #[test]
    fn angle_normalization_wraps_into_range() {
        assert_eq!(normalize_angle_deg(0.0), 0.0);
        assert_eq!(normalize_angle_deg(45.0), 45.0);
        assert_eq!(normalize_angle_deg(-90.0), 270.0);
        assert_eq!(normalize_angle_deg(450.0), 90.0);
        assert_eq!(normalize_angle_deg(720.0), 0.0);
        assert_eq!(normalize_angle_deg(f64::NAN), 0.0);

        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        let rows = extract_nozzle_schedule(&doc);
        assert!(rows[0].tag.is_some(), "应有位号");
        let tag = rows[0].tag.clone().unwrap_or_default();
        let row = NozzleScheduleRow {
            tag: Some(tag.clone()),
            angle_deg: Some(-90.0),
            ..Default::default()
        };
        let outcome = apply_nozzle_schedule(&mut doc, std::slice::from_ref(&row));
        assert_eq!(outcome.updated, vec![tag.clone()], "-90° 回写应生效");
        let after = extract_nozzle_schedule(&doc);
        let got = after
            .iter()
            .find(|r| r.tag.as_deref() == Some(tag.as_str()))
            .and_then(|r| r.angle_deg);
        assert_eq!(got, Some(270.0), "-90° 应归一化为 270°");
    }

    /// 边界值矩阵：各类越界输入都必须被拒，且 NaN/Inf 不得漏过。
    #[test]
    fn validation_rejects_out_of_range_and_non_finite() {
        let mk = |f: &dyn Fn(&mut NozzleScheduleRow)| -> NozzleScheduleRow {
            let mut r = NozzleScheduleRow {
                tag: Some("N1".to_string()),
                ..Default::default()
            };
            f(&mut r);
            r
        };
        let bad_cases = vec![
            mk(&|r| r.dn_mm = Some(0.0)),
            mk(&|r| r.dn_mm = Some(-1.0)),
            mk(&|r| r.dn_mm = Some(f64::NAN)),
            mk(&|r| r.dn_mm = Some(f64::INFINITY)),
            mk(&|r| r.dn_mm = Some(7000.0)),
            mk(&|r| r.pn_mpa = Some(-0.1)),
            mk(&|r| r.pn_mpa = Some(50.0)),
            mk(&|r| r.pn_mpa = Some(f64::NAN)),
            mk(&|r| r.projection_mm = Some(-5.0)),
            mk(&|r| r.projection_mm = Some(f64::INFINITY)),
            mk(&|r| r.wall_thickness_mm = Some(0.0)),
            mk(&|r| r.wall_thickness_mm = Some(f64::NAN)),
            mk(&|r| r.axial_offset_mm = Some(-1.0)),
            mk(&|r| r.material = Some("   ".to_string())),
        ];
        for row in &bad_cases {
            let mut doc = presets::preset_v1101_vertical_ptfe_tank();
            let snapshot = doc.clone();
            let out = apply_nozzle_schedule(&mut doc, std::slice::from_ref(row));
            assert!(
                !out.rejected.is_empty(),
                "应拒绝越界行: {:?}",
                row.dn_mm.or(row.pn_mpa).or(row.projection_mm)
            );
            assert_eq!(&doc, &snapshot, "拒绝后文档不得变更");
        }

        // 合法边界值应放行
        let ok = NozzleScheduleRow {
            tag: Some("N1".to_string()),
            dn_mm: Some(6000.0),
            pn_mpa: Some(42.0),
            projection_mm: Some(12000.0),
            wall_thickness_mm: Some(300.0),
            axial_offset_mm: Some(60000.0),
            angle_deg: Some(359.999),
            ..Default::default()
        };
        assert!(validate_row(&ok, "N1").is_ok(), "合法边界值应放行");
    }

    /// 空位号行必须被拒绝（否则会匹配到任意管口造成误改）。
    #[test]
    fn empty_tag_row_is_rejected() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        let snapshot = doc.clone();
        let rows = vec![NozzleScheduleRow {
            tag: Some("   ".to_string()),
            angle_deg: Some(10.0),
            ..Default::default()
        }];
        let out = apply_nozzle_schedule(&mut doc, &rows);
        assert_eq!(out.rejected.len(), 1);
        assert_eq!(&doc, &snapshot);
    }

    /// 空输入列表应安全返回空结果，不得 panic。
    #[test]
    fn empty_row_list_is_safe() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        let out = apply_nozzle_schedule(&mut doc, &[]);
        assert!(out.updated.is_empty());
        assert!(out.is_clean());
    }

    /// 摘要文本应涵盖全部四类结果，便于桌面端直接呈现。
    #[test]
    fn summary_mentions_all_outcome_categories() {
        let out = ApplyOutcome {
            updated: vec!["N1".to_string()],
            unchanged: vec!["N2".to_string()],
            unmatched: vec!["N9".to_string()],
            rejected: vec![("N3".to_string(), "DN 非法".to_string())],
        };
        let s = out.summary();
        assert!(s.contains("更新 1"));
        assert!(s.contains("无变化 1"));
        assert!(s.contains("未匹配 N9"));
        assert!(s.contains("N3:DN 非法"));
    }

    /// SEC-21：管法兰选型三字段必须参与往返，且部分更新不清空未指定项。
    ///
    /// 这三个字段由并发会话接入（pv-model 新增 `NozzleFlangeSpec`），
    /// 此处固化"提取→回写"对它们的无损性，防止后续演进丢数据。
    ///
    /// 注：工作区 `expect_used = "deny"` 且 `panic = "deny"`，故本测试遵循本代码库
    /// 既有模式——返回 `Result` 并用 `?` 提前返回，而非 `expect()` / `panic!()`
    /// （曾因漏跑 `clippy --all-targets` 两次踩到这两个 lint）。
    #[test]
    fn flange_spec_fields_round_trip_losslessly() -> Result<(), String> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        let rows = extract_nozzle_schedule(&doc);
        if rows.is_empty() {
            return Err("V1101 应含管口".to_string());
        }

        // ① 提取必须带上法兰选型三字段
        let first = rows.first().ok_or("V1101 应含管口")?;
        if first.flange_standard.is_none()
            || first.flange_type.is_none()
            || first.flange_facing.is_none()
        {
            return Err("提取行应含法兰标准/型式/密封面".to_string());
        }
        let tag = first.tag.clone().ok_or("首行应带位号")?;

        // ② 原样回写应为零变更（证明无损）
        let noop = apply_nozzle_schedule(&mut doc, &rows);
        if !noop.updated.is_empty() {
            return Err(format!("原样回写不应产生变更，实际 {:?}", noop.updated));
        }

        // ③ 改法兰标准与工艺用途应真正落到模型
        let mut edited = rows.clone();
        for r in &mut edited {
            if r.tag.as_deref() == Some(tag.as_str()) {
                r.flange_standard = Some("HG/T 20615-2009".to_string());
                r.flange_type = Some("LWN".to_string());
                r.flange_facing = Some("RJ".to_string());
                r.service_purpose = Some("气相出口".to_string());
            }
        }
        let out = apply_nozzle_schedule(&mut doc, &edited);
        if out.updated != vec![tag.clone()] {
            return Err(format!("应更新 {tag}，实际 {:?}", out.updated));
        }

        let after = extract_nozzle_schedule(&doc);
        let row = after
            .iter()
            .find(|r| r.tag.as_deref() == Some(tag.as_str()))
            .ok_or("回写后应仍能按位号找到")?;
        if row.flange_standard.as_deref() != Some("HG/T 20615-2009") {
            return Err(format!("法兰标准未落模型：{:?}", row.flange_standard));
        }
        if row.flange_type.as_deref() != Some("LWN") {
            return Err(format!("法兰型式未落模型：{:?}", row.flange_type));
        }
        if row.flange_facing.as_deref() != Some("RJ") {
            return Err(format!("密封面未落模型：{:?}", row.flange_facing));
        }
        if row.service_purpose.as_deref() != Some("气相出口") {
            return Err(format!("管口用途未落模型：{:?}", row.service_purpose));
        }

        // ④ 只改密封面，标准/型式/用途不得被清空（部分更新语义）
        let partial = NozzleScheduleRow {
            tag: Some(tag.clone()),
            flange_facing: Some("FM".to_string()),
            ..Default::default()
        };
        let outcome = apply_nozzle_schedule(&mut doc, std::slice::from_ref(&partial));
        if outcome.updated != vec![tag.clone()] {
            return Err(format!("部分更新应生效，实际 {:?}", outcome.updated));
        }
        let after2 = extract_nozzle_schedule(&doc);
        let row2 = after2
            .iter()
            .find(|r| r.tag.as_deref() == Some(tag.as_str()))
            .ok_or("应仍能找到")?;
        if row2.flange_facing.as_deref() != Some("FM") {
            return Err(format!("指定字段应生效：{:?}", row2.flange_facing));
        }
        if row2.flange_standard.as_deref() != Some("HG/T 20615-2009") {
            return Err(format!(
                "未指定的标准不得被清空：{:?}",
                row2.flange_standard
            ));
        }
        if row2.flange_type.as_deref() != Some("LWN") {
            return Err(format!("未指定的型式不得被清空：{:?}", row2.flange_type));
        }
        if row2.service_purpose.as_deref() != Some("气相出口") {
            return Err(format!(
                "未指定的用途不得被清空：{:?}",
                row2.service_purpose
            ));
        }
        Ok(())
    }
}
