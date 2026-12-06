//! 中英文混合字形测宽 / 智能断行 / 表格尺寸测算（layout_ir 度量层）

use crate::layout_ir::paper::{MeasuredTable, TableColumn, TableInput, TableStyle};

/// 表格行距系数：数据行行高 = 字高 × 该系数
const LINE_SPACING_FACTOR: f64 = 1.35;

/// 宽字符（按 1.0×字高计宽）：CJK 表意文字、全角标点、全角形式与工程符号
#[must_use]
fn is_wide_char(c: char) -> bool {
    if matches!(c, 'Φ' | '±' | '×' | '°' | 'δ' | '≤' | '≥') {
        return true;
    }
    let cp = c as u32;
    (0x4E00..=0x9FFF).contains(&cp)
        || (0x3000..=0x303F).contains(&cp)
        || (0xFF00..=0xFFEF).contains(&cp)
}

/// 单字符宽度系数：宽字符 1.0 / ASCII 字母数字 0.62 / ASCII 空格 0.35 / 其余半角 0.40
#[must_use]
fn char_width_factor(c: char) -> f64 {
    if is_wide_char(c) {
        return 1.0;
    }
    if c == ' ' {
        return 0.35;
    }
    if c.is_ascii_alphanumeric() {
        return 0.62;
    }
    0.40
}

/// 可自由断行的 CJK 文本字符（工程符号不在其列，保持规格词完整不断开）
#[must_use]
fn is_cjk_breakable(c: char) -> bool {
    let cp = c as u32;
    (0x4E00..=0x9FFF).contains(&cp)
        || (0x3000..=0x303F).contains(&cp)
        || (0xFF00..=0xFFEF).contains(&cp)
}

/// 软断行分隔符：空格、逗号、句号、分号、顿号、冒号、括号、斜杠、连字符（含全角变体）
#[must_use]
fn is_break_separator(c: char) -> bool {
    matches!(
        c,
        ' ' | ','
            | '.'
            | ';'
            | ':'
            | '('
            | ')'
            | '/'
            | '-'
            | '，'
            | '。'
            | '、'
            | '；'
            | '：'
            | '（'
            | '）'
    )
}

/// 行首禁排的右标点（闭合类标点不得出现在行首）
#[must_use]
fn is_forbidden_line_start(c: char) -> bool {
    matches!(
        c,
        '。' | '，'
            | '、'
            | '；'
            | '：'
            | '？'
            | '！'
            | '）'
            | '》'
            | '】'
            | '」'
            | '』'
            | '"'
            | '\''
            | '%'
            | '℃'
            | '‰'
            | ','
            | '.'
            | ';'
            | ':'
            | ')'
            | ']'
            | '}'
            | '!'
            | '?'
    )
}

/// 相邻字符 `prev|next` 之间是否允许软断行：分隔符后可断；禁首标点前不可断；CJK 文本任意断
#[must_use]
fn can_break_between(prev: char, next: char) -> bool {
    if is_break_separator(prev) {
        return true;
    }
    if is_forbidden_line_start(next) {
        return false;
    }
    is_cjk_breakable(prev) || is_cjk_breakable(next)
}

/// 估算单行文本渲染宽度（mm）：中文/全角（含 Φ±×°δ≤≥ 等工程符号）按 1.0×字高，
/// ASCII 字母数字 0.62×、空格 0.35×、其余半角 0.40×；逐 char 累加，字高 ≤0 返回 0。
#[must_use]
pub fn measure_line_width_mm(text: &str, font_height_mm: f64) -> f64 {
    if font_height_mm <= 0.0 {
        return 0.0;
    }
    let factor_sum: f64 = text.chars().map(char_width_factor).sum();
    factor_sum * font_height_mm
}

/// 按显式 `\n` 切分为独立段落（保留空段以维持空行语义）
#[must_use]
fn split_paragraphs(text: &str) -> Vec<Vec<char>> {
    let mut paras: Vec<Vec<char>> = Vec::new();
    let mut cur: Vec<char> = Vec::new();
    for c in text.chars() {
        if c == '\n' {
            paras.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    paras.push(cur);
    paras
}

/// 单段贪心断行：先按宽度求硬上限，再回扫软断点；行首禁首标点处断点前移一位
fn wrap_segment(chars: &[char], max_width_mm: f64, font_height_mm: f64, out: &mut Vec<String>) {
    let mut start = 0;
    while start < chars.len() {
        let mut end = start;
        let mut w = 0.0;
        while end < chars.len() {
            let cw = char_width_factor(chars[end]) * font_height_mm;
            if w + cw > max_width_mm {
                break;
            }
            w += cw;
            end += 1;
        }
        if end == start {
            // 首字符即超宽：硬切单字符防溢出
            end = start + 1;
        } else if end < chars.len() {
            let mut brk = end;
            let mut j = end;
            while j > start {
                if can_break_between(chars[j - 1], chars[j]) {
                    brk = j;
                    break;
                }
                j -= 1;
            }
            // 禁首标点：断点前移一位（保证当前行非空的前提下）
            if brk > start && is_forbidden_line_start(chars[brk]) && brk - 1 > start {
                brk -= 1;
            }
            end = brk;
        }
        out.push(chars[start..end].iter().collect());
        start = end;
    }
}

/// 智能断行：保留显式 `\n`；英文/规格词在分隔符处断；超长串硬切；中文行首避开禁首标点。
/// 退化：空文本返回空向量；宽度非法按单字符硬切；字高 ≤0 时每段自然占一行。
#[must_use]
pub fn wrap_text_to_width(text: &str, max_width_mm: f64, font_height_mm: f64) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let paras = split_paragraphs(text);
    if max_width_mm <= 0.0 {
        // 宽度非法：按单字符硬切（分段与空行仍保留）
        let mut out: Vec<String> = Vec::new();
        for para in &paras {
            if para.is_empty() {
                out.push(String::new());
            } else {
                for c in para {
                    out.push(c.to_string());
                }
            }
        }
        return out;
    }
    let mut out: Vec<String> = Vec::new();
    for para in &paras {
        if para.is_empty() {
            out.push(String::new());
        } else {
            wrap_segment(para, max_width_mm, font_height_mm, &mut out);
        }
    }
    out
}

/// 单列有效下限宽：显式 min 与「至少能放下表头最宽单字符（可折行）」取较大者
#[must_use]
fn column_effective_min(col: &TableColumn, header_font: f64, pad_x: f64) -> f64 {
    let widest: f64 = col
        .header
        .chars()
        .map(char_width_factor)
        .fold(0.0_f64, f64::max);
    let header_need = 2.0 * pad_x + widest * header_font;
    col.min_width_mm.max(header_need)
}

/// 确定性列宽分配：首选宽起排；总宽超限时按 (preferred−min) 可压缩空间分摊收缩；
/// 无可压缩空间时全局等比；min 总和仍超限时等比压到 max；`max_total <= 0` 视为不限宽。
#[must_use]
fn allocate_column_widths(mins: &[f64], prefs: &[f64], max_total: f64) -> Vec<f64> {
    let sum_pref: f64 = prefs.iter().sum();
    if max_total <= 0.0 || sum_pref <= max_total {
        return prefs.to_vec();
    }
    let excess = sum_pref - max_total;
    let sum_min: f64 = mins.iter().sum();
    let sum_compress = (sum_pref - sum_min).max(0.0);
    if sum_compress <= 1e-12 {
        // 无可压缩空间：全局等比收缩
        return prefs.iter().map(|w| w * max_total / sum_pref).collect();
    }
    if excess <= sum_compress {
        let keep = 1.0 - excess / sum_compress;
        return mins
            .iter()
            .zip(prefs.iter())
            .map(|(mn, pf)| mn + (pf - mn) * keep)
            .collect();
    }
    // min 总和仍超限：等比压到 max
    if sum_min > 1e-12 {
        return mins.iter().map(|mn| mn * max_total / sum_min).collect();
    }
    let n = prefs.len();
    vec![max_total / n as f64; n]
}

/// 表格尺寸测算：列宽自动分配（表头参与下限校验）；表头高 = 表头字高 + 2×padding_y；
/// 每格折行到 (列宽 − 2×padding_x)，行高 = 最大折行行数 × (格字高 × 1.35) + 2×padding_y。
/// 退化：0 列仅保留表头高；0 行返回空行高；行列不齐缺格按空处理；宽度 ≤0 不限宽。
#[must_use]
pub fn measure_table_layout(
    table: &TableInput,
    max_table_width_mm: f64,
    style: &TableStyle,
) -> MeasuredTable {
    let pad_x = style.cell_padding_x_mm.max(0.0);
    let pad_y = style.cell_padding_y_mm.max(0.0);
    let header_font = style.header_font_height_mm.max(0.0);
    let cell_font = style.cell_font_height_mm.max(0.0);
    let header_height = header_font + 2.0 * pad_y;
    let ncols = table.columns.len();

    if ncols == 0 {
        return MeasuredTable {
            name: table.name.clone(),
            column_widths: Vec::new(),
            total_width: 0.0,
            header_height,
            row_heights: Vec::new(),
            wrapped_rows: Vec::new(),
            total_height: header_height,
        };
    }

    let mins: Vec<f64> = table
        .columns
        .iter()
        .map(|c| column_effective_min(c, header_font, pad_x))
        .collect();
    let prefs: Vec<f64> = table
        .columns
        .iter()
        .zip(mins.iter())
        .map(|(c, mn)| c.preferred_width_mm.max(*mn).max(0.0))
        .collect();
    let column_widths = allocate_column_widths(&mins, &prefs, max_table_width_mm);
    let total_width: f64 = column_widths.iter().sum();

    let line_height = cell_font * LINE_SPACING_FACTOR;
    let min_row_height = cell_font + 2.0 * pad_y;
    let mut row_heights: Vec<f64> = Vec::with_capacity(table.rows.len());
    let mut wrapped_rows: Vec<Vec<Vec<String>>> = Vec::with_capacity(table.rows.len());
    for row in &table.rows {
        let mut wrapped_row: Vec<Vec<String>> = Vec::with_capacity(ncols);
        let mut max_lines = 0usize;
        for (c, width) in column_widths.iter().enumerate().take(ncols) {
            let cell = row.get(c).map_or("", String::as_str);
            let avail = (*width - 2.0 * pad_x).max(0.0);
            let lines = wrap_text_to_width(cell, avail, cell_font);
            max_lines = max_lines.max(lines.len());
            wrapped_row.push(lines);
        }
        let h = (max_lines as f64 * line_height + 2.0 * pad_y).max(min_row_height);
        row_heights.push(h);
        wrapped_rows.push(wrapped_row);
    }
    let total_height = header_height + row_heights.iter().sum::<f64>();

    MeasuredTable {
        name: table.name.clone(),
        column_widths,
        total_width,
        header_height,
        row_heights,
        wrapped_rows,
        total_height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 测宽：字符分类系数、中文整宽、空串与非正字高退化
    #[test]
    fn line_width_by_char_class() {
        assert!(measure_line_width_mm("", 3.5) < 1e-9);
        assert!(measure_line_width_mm("中文", -1.0) < 1e-9);
        assert!((measure_line_width_mm("筒体直径", 3.5) - 14.0).abs() < 1e-9);
        let mixed = measure_line_width_mm("Φ57×3.5", 3.5);
        let ascii = measure_line_width_mm("a57b3.5", 3.5);
        assert!(mixed > ascii, "工程符号应比纯 ASCII 更宽");
        assert!(measure_line_width_mm("a b", 3.5) > measure_line_width_mm("ab", 3.5));
    }

    /// 断行：显式换行分段与空行保留
    #[test]
    fn wrap_preserves_explicit_newlines() {
        assert!(wrap_text_to_width("", 100.0, 3.5).is_empty());
        let lines = wrap_text_to_width("第一段内容\n\n第二段内容", 500.0, 3.5);
        assert_eq!(lines, vec!["第一段内容", "", "第二段内容"]);
    }

    /// 断行：中文宽度上界与禁首标点回避（断点前移一位）
    #[test]
    fn wrap_chinese_respects_width_and_line_start() {
        let text = "一二三四五六七八九十。，后续内容继续填写用于验证断行与禁首标点处理逻辑是否正确生效完毕";
        let lines = wrap_text_to_width(text, 35.0, 3.5);
        assert!(lines.len() > 1);
        assert_eq!(lines[0].chars().count(), 9, "断点应前移避开行首句号");
        assert!(lines[1].starts_with('十'));
        for line in &lines {
            assert!(measure_line_width_mm(line, 3.5) <= 35.0 + 1e-6);
            assert!(!line.chars().next().is_some_and(is_forbidden_line_start));
        }
    }

    /// 断行：超长无空格 ASCII 硬切不丢字不溢出；非法宽度按单字符退化
    #[test]
    fn wrap_hard_cuts_and_degrades() {
        let word = "X".repeat(50);
        let lines = wrap_text_to_width(&word, 30.0, 3.5);
        assert!(lines.len() > 1);
        assert_eq!(lines.concat(), word, "硬切不得丢字");
        for line in &lines {
            assert!(measure_line_width_mm(line, 3.5) <= 30.0 + 1e-6);
        }
        assert_eq!(wrap_text_to_width("筒体", 0.0, 3.5), vec!["筒", "体"]);
        assert_eq!(wrap_text_to_width("abc", -2.0, 3.5), vec!["a", "b", "c"]);
    }

    /// 表格：列宽收缩分摊、行高随折行增长、切片与总高一致
    #[test]
    fn table_layout_allocates_columns_and_measures_rows() {
        let style = TableStyle::default();
        let long_cell = "筒体材料选用钢板卷制焊接接头经无损检测合格出具质量证明书并存档备查内容较长用于验证折行";
        let table = TableInput {
            name: "设计数据表".into(),
            columns: vec![
                TableColumn::new("项目", 12.0, 30.0),
                TableColumn::new("参数说明", 12.0, 30.0),
            ],
            rows: vec![
                vec!["设计压力".into(), "0.35".into()],
                vec!["介质".into(), long_cell.into()],
                vec!["设计温度".into(), "100".into()],
            ],
            allow_pagination: true,
        };
        let m = measure_table_layout(&table, 40.0, &style);
        assert!((m.total_width - 40.0).abs() < 1e-6, "超限列宽应收缩到上限");
        for w in &m.column_widths {
            assert!(*w >= 12.0 - 1e-6, "列宽不得低于 min");
            assert!((w - 20.0).abs() < 1e-6, "等空间压缩应各分摊一半");
        }
        assert!((m.header_height - 5.9).abs() < 1e-9);
        assert!(m.row_heights[1] > m.row_heights[0]);
        assert!(m.wrapped_rows[1][1].len() >= 5);
        for h in &m.row_heights {
            assert!(*h >= 3.5 + 2.4 - 1e-9, "行高不低于单行下限");
        }
        let slice = m.header_height + m.row_heights[0] + m.row_heights[1];
        assert!((m.slice_height(0, 2, true) - slice).abs() < 1e-6);
        let rows_sum: f64 = m.row_heights.iter().sum();
        assert!((m.total_height - (m.header_height + rows_sum)).abs() < 1e-6);
        assert_eq!(m.wrapped_rows.len(), 3);
        assert!(m.wrapped_rows.iter().all(|r| r.len() == 2));
    }

    /// 表格：空表、0 行、行列数不齐的安全退化
    #[test]
    fn table_layout_degrades_safely() {
        let style = TableStyle::default();
        let empty = TableInput {
            name: "空表".into(),
            columns: Vec::new(),
            rows: Vec::new(),
            allow_pagination: false,
        };
        let m = measure_table_layout(&empty, 100.0, &style);
        assert!(m.column_widths.is_empty() && m.row_heights.is_empty());
        assert!(m.total_height > 0.0);
        let no_rows = TableInput {
            name: "仅表头".into(),
            columns: vec![TableColumn::new("甲", 10.0, 20.0)],
            rows: Vec::new(),
            allow_pagination: false,
        };
        let m2 = measure_table_layout(&no_rows, 100.0, &style);
        assert!(m2.row_heights.is_empty());
        assert!((m2.total_height - m2.header_height).abs() < 1e-9);
        assert_eq!(m2.column_widths.len(), 1);
        let ragged = TableInput {
            name: "缺格".into(),
            columns: vec![TableColumn::new("甲", 10.0, 20.0)],
            rows: vec![vec!["内容".into()], vec![]],
            allow_pagination: false,
        };
        let m3 = measure_table_layout(&ragged, 100.0, &style);
        assert_eq!(m3.row_heights.len(), 2);
        assert!(m3.row_heights[0] > m3.row_heights[1], "有内容行应高于空行");
    }
}
