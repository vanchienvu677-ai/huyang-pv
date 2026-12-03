//! 统一「管口表管理工作台」纯逻辑内核（票 4 泳道 T4-B 六组合并之二）
//!
//! 合并原「批量管口导入」与「管口表双向联动」两弹窗为单一工作台：
//! - 既有管口表（模型提取 → 编辑 → 按位号回写）与新增行同台管理；
//! - CSV 粘贴 / 本地文件导入，带结构化预检报告——成功行与跳过行明细并列，绝不静默丢行；
//! - CSV 方位角列支持 `90*2`、`45+15` 等角度表达式求值；
//! - 一键同步 3D：新增行挂载 + 既有表回写合并为单条事务命令（单步撤销）。

use super::expr_eval::eval_custom_expr;
use pv_engine::{BatchNozzleParseOutcome, BatchNozzleRowParsed, BatchNozzleSkippedLine};

/// CSV 方位角列在 6~13 列格式中的 1 起始列序（与 `parse_nozzle_csv_text_outcome` 口径一致）
const ANGLE_COLUMN_INDEX: usize = 6;

/// 角度表达式 / 纯数值求值（如 `90`、`90*2`、`45+15`、`180/2`）；非法表达式返回错误文本
pub(crate) fn eval_angle_or_number(text: &str) -> Result<f64, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("方位角为空".to_string());
    }
    // 纯数字（含小数 / 负号）直接解析，避免表达式求值器的容错差异
    if let Ok(v) = trimmed.parse::<f64>() {
        return Ok(v);
    }
    eval_custom_expr(trimmed, &[])
}

/// CSV 文本方位角列表达式预处理：逐行定位第 6 列，非纯数值列尝试角度表达式求值并替换。
///
/// 求值失败的行**原样保留**，交由 `parse_nozzle_csv_text_outcome` 报告跳过原因（绝不静默丢行）。
#[must_use]
pub(crate) fn preprocess_angle_expressions(text: &str) -> String {
    let mut out_lines: Vec<String> = Vec::new();
    for raw_line in text.trim_start_matches('\u{feff}').lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            out_lines.push(raw_line.to_string());
            continue;
        }
        let parts: Vec<&str> = trimmed.split([',', '\t', ';']).map(str::trim).collect();
        if parts.len() < ANGLE_COLUMN_INDEX {
            out_lines.push(raw_line.to_string());
            continue;
        }
        let angle_cell = parts[ANGLE_COLUMN_INDEX - 1];
        if angle_cell.parse::<f64>().is_ok() {
            out_lines.push(raw_line.to_string());
            continue;
        }
        if let Ok(angle) = eval_angle_or_number(angle_cell) {
            let mut rebuilt: Vec<String> = parts.iter().map(|piece| (*piece).to_string()).collect();
            rebuilt[ANGLE_COLUMN_INDEX - 1] = format!("{angle:.3}");
            out_lines.push(rebuilt.join(","));
        } else {
            out_lines.push(raw_line.to_string());
        }
    }
    out_lines.join("\n")
}

/// 管口 CSV 导入结构化预检报告（成功行 + 跳过行明细并列，绝不静默丢行）
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NozzleCsvPrecheck {
    /// 本批成功解析并追加的行数
    pub appended: usize,
    /// 本批被跳过的行（原行号 + 可读原因）
    pub skipped: Vec<BatchNozzleSkippedLine>,
    /// 首个默认/推断单元格计数（提示核对，不阻断）
    pub flagged_cells: usize,
    /// 自动判为人孔的行数（可在总表逐行取消）
    pub inferred_manholes: usize,
}

impl NozzleCsvPrecheck {
    /// 由解析结果与工作台上下文汇总预检报告
    #[must_use]
    pub(crate) fn from_outcome(outcome: &BatchNozzleParseOutcome, existing_rows: usize) -> Self {
        let _ = existing_rows;
        let mut flagged_cells = 0_usize;
        let mut inferred_manholes = 0_usize;
        for r in &outcome.rows {
            let a = &r.annotations;
            flagged_cells += usize::from(a.projection_mm_is_default)
                + usize::from(a.wall_thickness_mm_is_inferred)
                + usize::from(a.axial_offset_mm_is_default)
                + usize::from(a.angle_deg_is_default)
                + usize::from(a.pn_mpa_is_default)
                + usize::from(a.material_is_default);
            if a.manhole_is_inferred {
                inferred_manholes += 1;
            }
        }
        let skipped = outcome
            .skipped
            .iter()
            .filter(|s| !(s.line_no == 1 && s.reason.contains("表头")))
            .cloned()
            .collect();
        Self {
            appended: outcome.rows.len(),
            skipped,
            flagged_cells,
            inferred_manholes,
        }
    }

    /// 报告是否完全干净（无跳过行且无默认/推断值）
    #[must_use]
    pub(crate) fn is_clean(&self) -> bool {
        self.skipped.is_empty() && self.flagged_cells == 0 && self.inferred_manholes == 0
    }
}

/// CSV 文本 → 新增行 + 预检报告（先做方位角表达式预处理，再交引擎解析）
#[must_use]
pub(crate) fn parse_csv_with_precheck(
    text: &str,
    default_material: &str,
    default_proj_mm: f64,
    existing_rows: usize,
) -> (Vec<BatchNozzleRowParsed>, NozzleCsvPrecheck) {
    let preprocessed = preprocess_angle_expressions(text);
    let mut angle_skipped: Vec<BatchNozzleSkippedLine> = Vec::new();
    let mut sanitized_lines: Vec<String> = Vec::new();
    for (idx, line) in preprocessed.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = line.trim();
        if !trimmed.is_empty() && !trimmed.starts_with('#') {
            let parts: Vec<&str> = trimmed.split([',', '\t', ';']).map(str::trim).collect();
            let looks_like_data_dn = parts.get(1).is_some_and(|dn| dn.parse::<f64>().is_ok());
            if looks_like_data_dn
                && parts.len() >= ANGLE_COLUMN_INDEX
                && !parts[ANGLE_COLUMN_INDEX - 1].is_empty()
                && parts[ANGLE_COLUMN_INDEX - 1].parse::<f64>().is_err()
            {
                let angle_err = eval_angle_or_number(parts[ANGLE_COLUMN_INDEX - 1])
                    .err()
                    .unwrap_or_else(|| "方位角格式错误".to_string());
                angle_skipped.push(BatchNozzleSkippedLine {
                    line_no,
                    reason: format!(
                        "方位角列「{}」无法求值（{angle_err}），已拦截防错孔",
                        parts[ANGLE_COLUMN_INDEX - 1]
                    ),
                });
                sanitized_lines.push("# skipped invalid angle expression".to_string());
                continue;
            }
        }
        sanitized_lines.push(line.to_string());
    }
    let cleaned = sanitized_lines.join("\n");
    let outcome =
        pv_engine::parse_nozzle_csv_text_outcome(&cleaned, default_material, default_proj_mm);
    let mut precheck = NozzleCsvPrecheck::from_outcome(&outcome, existing_rows);
    precheck.skipped.extend(angle_skipped);
    precheck.skipped.sort_by_key(|s| s.line_no);
    (outcome.rows, precheck)
}

/// 导出管口表导入模板 CSV（表头 + 显式值示例行 + DN450 人孔示例行）
#[must_use]
pub(crate) fn export_template_csv(default_pipe: &str, default_proj_mm: f64) -> String {
    format!(
        "位号,DN,外伸H,壁厚,轴向距,方位角,补强1/0,PN,材料,法兰标准,型式,密封面\nN1,150,{default_proj_mm:.0},8,500,0,1,1.6,{default_pipe},HG/T 20592-2009,WN,RF\nN2,150,{default_proj_mm:.0},8,1400,180,1,1.6,{default_pipe},HG/T 20592-2009,WN,RF\nM1,450,{default_proj_mm:.0},12,950,90,1,1.6,{default_pipe},HG/T 20592-2009,WN,RF\n"
    )
}

/// 一键同步 3D 命令构造：新增行批量挂载 + 既有表按位号回写合并为单条事务（单步撤销）。
///
/// 两类子命令均为空时返回 `None`（无可同步内容）。
#[must_use]
pub(crate) fn build_sync_command(
    parent_main_id: pv_model::NodeId,
    new_rows: &[BatchNozzleRowParsed],
    schedule_rows: &[pv_engine::nozzle_schedule::NozzleScheduleRow],
) -> Option<pv_engine::EngineCommand> {
    let attach_cmd = (!new_rows.is_empty()).then(|| pv_engine::EngineCommand::BatchAttachNozzles {
        parent_main_id,
        nozzles: new_rows.iter().map(|r| r.spec.clone()).collect(),
    });
    let schedule_cmd =
        (!schedule_rows.is_empty()).then(|| pv_engine::EngineCommand::ApplyNozzleSchedule {
            rows: schedule_rows.to_vec(),
        });
    match (attach_cmd, schedule_cmd) {
        (Some(a), Some(s)) => Some(pv_engine::EngineCommand::BatchTransaction {
            label: format!(
                "管口表工作台一键同步 3D（新增 {} + 回写 {}）",
                new_rows.len(),
                schedule_rows.len()
            ),
            commands: vec![a, s],
        }),
        (Some(a), None) => Some(a),
        (None, Some(s)) => Some(s),
        (None, None) => None,
    }
}

/// 提交前逐行校验：取消推断人孔的行不得再被强转为人孔或强制补强（取消即生效）
#[must_use]
pub(crate) fn cancelled_inferred_manhole_rows_not_reforced(
    rows: &[BatchNozzleRowParsed],
) -> Vec<String> {
    rows.iter()
        .filter(|r| {
            !r.annotations.manhole_is_inferred
                && !r.spec.is_manhole
                && r.annotations.repad_forced_by_manhole
        })
        .map(|r| r.spec.name.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CSV 预检：跳过行必须进入结构化报告（行号 + 原因），绝不静默丢行
    #[test]
    fn nozzle_csv_precheck_reports_skipped_lines_never_silently_drops() {
        let csv = "位号,DN,外伸H,壁厚,轴向距,方位角\nN1,150,700,8,500,0\n坏行,不是数字,700,8,500,0\nN2,80,660,6,1400,90\n只有一列\n";
        let (rows, precheck) = parse_csv_with_precheck(csv, "Q345R", 700.0, 0);
        assert_eq!(rows.len(), 2, "两行有效数据应全部解析成功");
        assert_eq!(precheck.appended, 2);
        assert_eq!(
            precheck.skipped.len(),
            2,
            "非法 DN 行与列数不足行都必须进入预检报告"
        );
        let line_nos: Vec<usize> = precheck.skipped.iter().map(|s| s.line_no).collect();
        assert!(
            line_nos.contains(&3) && line_nos.contains(&5),
            "跳过行号必须对应原始行: {line_nos:?}"
        );
        assert!(
            precheck.skipped.iter().all(|s| !s.reason.is_empty()),
            "每条跳过行都必须带可读原因"
        );
        assert!(!precheck.is_clean());
    }

    /// CSV 方位角列支持角度表达式求值（如 `90*2` = 180）
    #[test]
    fn angle_expression_column_evaluated_in_csv_preprocess() {
        let csv = "位号,DN,外伸H,壁厚,轴向距,方位角,补强1/0,PN,材料\nN1,150,700,8,500,90*2,1,1.6,Q345R\nN2,80,660,6,1400,45+15,0,1.6,Q345R\nN3,100,680,6,2000,270,0,1.6,Q345R\n";
        let pre = preprocess_angle_expressions(csv);
        let (rows, precheck) = parse_csv_with_precheck(csv, "Q345R", 700.0, 0);
        assert!(
            precheck.is_clean(),
            "全列显式表达式合法时不应产生任何跳过或告警: {precheck:?}"
        );
        assert_eq!(rows[0].spec.angle_deg, 180.0, "`90*2` 应求值为 180°");
        assert_eq!(rows[1].spec.angle_deg, 60.0, "`45+15` 应求值为 60°");
        assert_eq!(rows[2].spec.angle_deg, 270.0, "纯数值列应原样保留");
        assert!(pre.contains("180.000"), "预处理文本应包含求值结果: {pre}");
    }

    /// 方位角表达式非法：该行原样交给引擎并按跳过行报告（不静默丢行、不中断整批）
    #[test]
    fn angle_expression_invalid_keeps_original_and_reported_as_skip() {
        let csv =
            "位号,DN,外伸H,壁厚,轴向距,方位角\nN1,150,700,8,500,abc*def\nN2,80,660,6,1400,90\n";
        let (rows, precheck) = parse_csv_with_precheck(csv, "Q345R", 700.0, 0);
        assert_eq!(rows.len(), 1, "合法行不受非法表达式行影响");
        assert_eq!(precheck.skipped.len(), 1, "非法表达式行必须报告为跳过行");
        assert_eq!(precheck.skipped[0].line_no, 2);
    }

    /// 角度表达式求值器：空值 / 非表达式返回可读错误
    #[test]
    fn eval_angle_or_number_rejects_blank_and_garbage() {
        assert!(eval_angle_or_number("").is_err());
        assert!(eval_angle_or_number("   ").is_err());
        assert!(eval_angle_or_number("abc*def").is_err());
        assert_eq!(eval_angle_or_number(" 90 ").unwrap_or(0.0), 90.0);
        assert_eq!(eval_angle_or_number("30*3").unwrap_or(0.0), 90.0);
    }

    /// 导出模板：表头 + 显式值示例 + DN450 人孔示例行
    #[test]
    fn workbench_template_csv_contains_header_and_dn450_menhole_sample() {
        let tpl = export_template_csv("Q345R", 700.0);
        assert!(tpl.starts_with("位号,DN,外伸H,壁厚,轴向距,方位角"));
        assert!(tpl.contains("M1,450"), "模板应含 DN450 人孔示例行");
        assert!(tpl.contains("Q345R"), "模板材料列应回填默认接管材料");
        // 模板自身必须可被工作台解析器完整回读（自洽闭环）
        let (rows, precheck) = parse_csv_with_precheck(&tpl, "Q345R", 700.0, 0);
        assert_eq!(rows.len(), 3, "模板 3 行示例应全部可解析");
        assert!(
            precheck.skipped.is_empty() && precheck.flagged_cells == 0,
            "模板自解析不得出现跳过行或默认补齐: {precheck:?}"
        );
        assert_eq!(
            precheck.inferred_manholes, 1,
            "模板含 1 行 M1 人孔示例应准确识别"
        );
        assert!(
            rows.iter().any(|r| r.spec.is_manhole),
            "DN450 示例行应被自动判定为人孔（可在总表逐行取消）"
        );
    }

    /// 取消 dn>=450 自动判定人孔的行：提交校验不得再强转（取消即生效）
    #[test]
    fn cancelled_inferred_manhole_not_reforced_on_submit() {
        let (rows, _) = parse_csv_with_precheck(
            "位号,DN,外伸H,壁厚,轴向距,方位角\nM1,450,700,12,950,90\nN2,80,660,6,1400,0\n",
            "Q345R",
            700.0,
            0,
        );
        assert!(
            rows[0].annotations.manhole_is_inferred,
            "DN450 应自动判人孔"
        );
        // 模拟用户逐行取消自动判定（与总表 checkbox 行为一致：推断关闭 + 强制补强回退）
        let mut cancelled = rows.clone();
        cancelled[0].annotations.manhole_is_inferred = false;
        cancelled[0].annotations.manhole_reason = "";
        cancelled[0].spec.is_manhole = false;
        cancelled[0].spec.has_repad = false;
        cancelled[0].annotations.repad_forced_by_manhole = false;
        let violations = cancelled_inferred_manhole_rows_not_reforced(&cancelled);
        assert!(
            violations.is_empty(),
            "取消推断后提交不得再强转人孔/补强: {violations:?}"
        );
    }

    /// 一键同步 3D：新增挂载 + 既有表回写合并为单条事务命令（单步撤销）
    #[test]
    fn workbench_sync_command_merges_new_rows_and_schedule_writes_into_single_transaction() {
        let (new_rows, _) = parse_csv_with_precheck(
            "位号,DN,外伸H,壁厚,轴向距,方位角\nN9,100,680,6,2000,0\n",
            "Q345R",
            700.0,
            0,
        );
        let schedule_rows = vec![pv_engine::nozzle_schedule::NozzleScheduleRow {
            tag: Some("N1".to_string()),
            dn_mm: Some(150.0),
            ..Default::default()
        }];
        let cmd = build_sync_command(7, &new_rows, &schedule_rows);
        assert!(
            matches!(cmd, Some(pv_engine::EngineCommand::BatchTransaction { .. })),
            "新增行与既有表并存时应构造单条事务命令"
        );
        if let Some(pv_engine::EngineCommand::BatchTransaction { commands, label }) = cmd {
            assert_eq!(commands.len(), 2, "事务应包含挂载与回写两条子命令");
            assert!(
                commands
                    .iter()
                    .any(|c| matches!(c, pv_engine::EngineCommand::BatchAttachNozzles { .. })),
                "事务应含批量挂载子命令"
            );
            assert!(
                commands
                    .iter()
                    .any(|c| matches!(c, pv_engine::EngineCommand::ApplyNozzleSchedule { .. })),
                "事务应含管口表回写子命令"
            );
            assert!(label.contains("一键同步"), "事务标签应可读: {label}");
        }
        // 只有一类内容时不包事务壳
        let only_attach = build_sync_command(7, &new_rows, &[]).unwrap_or_else(|| {
            pv_engine::EngineCommand::BatchAttachNozzles {
                parent_main_id: 7,
                nozzles: Vec::new(),
            }
        });
        assert!(
            matches!(
                only_attach,
                pv_engine::EngineCommand::BatchAttachNozzles { .. }
            ),
            "仅新增行时应直接返回挂载命令"
        );
        assert!(
            build_sync_command(7, &[], &[]).is_none(),
            "两类内容皆空时不应产生命令"
        );
    }

    /// 预检告警统计：默认/推断单元格与人孔自动判定行数准确汇总
    #[test]
    fn nozzle_csv_precheck_counts_flagged_cells_and_inferred_manholes() {
        let (rows, precheck) =
            parse_csv_with_precheck("位号,DN\nN1,150\nM1,450\n", "Q345R", 700.0, 0);
        assert_eq!(rows.len(), 2);
        assert!(
            precheck.flagged_cells > 0,
            "缺列自动补齐的单元格应计入告警统计"
        );
        assert_eq!(precheck.inferred_manholes, 1, "M1 位号应自动判为人孔");
        assert_eq!(precheck.skipped.len(), 0);
        assert!(
            !precheck.is_clean(),
            "存在默认补齐/推断人孔时不应报告为 clean"
        );
    }
}
