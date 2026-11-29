//! 自定义工程计算器：词边界变量替换与零依赖递归下降四则/幂次表达式求值器

/// 按完整标识符词边界替换公式中的变量值（防止 `P` 误替换 `PI` 或 `PT`）
pub(super) fn substitute_identifier_tokens(expr: &str, vars: &[(String, f64)]) -> String {
    let bytes = expr.as_bytes();
    let mut out = String::with_capacity(expr.len() + 32);
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &expr[start..i];
            if let Some((_, val)) = vars.iter().find(|(k, _)| k.trim() == ident) {
                out.push_str(&format!("{val:.3}"));
            } else {
                out.push_str(ident);
            }
        } else {
            let ch = expr[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// 零依赖递归下降四则与幂次表达式求值器（供自定义工程计算器使用，支持变量名与括号）
pub(super) fn eval_custom_expr(expr: &str, vars: &[(String, f64)]) -> Result<f64, String> {
    let bytes = expr.as_bytes();
    let mut pos = 0_usize;
    let val = parse_add_sub(bytes, &mut pos, vars)?;
    skip_ws(bytes, &mut pos);
    if pos < bytes.len() {
        return Err(format!("第 {} 字符附近存在多余符号", pos + 1));
    }
    if !val.is_finite() {
        return Err("计算结果溢出或除以 0".to_string());
    }
    Ok(val)
}

fn skip_ws(b: &[u8], pos: &mut usize) {
    while *pos < b.len() && b[*pos].is_ascii_whitespace() {
        *pos += 1;
    }
}

fn parse_add_sub(b: &[u8], pos: &mut usize, vars: &[(String, f64)]) -> Result<f64, String> {
    let mut lhs = parse_mul_div(b, pos, vars)?;
    loop {
        skip_ws(b, pos);
        if *pos >= b.len() {
            break;
        }
        match b[*pos] {
            b'+' => {
                *pos += 1;
                lhs += parse_mul_div(b, pos, vars)?;
            }
            b'-' => {
                *pos += 1;
                lhs -= parse_mul_div(b, pos, vars)?;
            }
            _ => break,
        }
    }
    Ok(lhs)
}

fn parse_mul_div(b: &[u8], pos: &mut usize, vars: &[(String, f64)]) -> Result<f64, String> {
    let mut lhs = parse_power(b, pos, vars)?;
    loop {
        skip_ws(b, pos);
        if *pos >= b.len() {
            break;
        }
        match b[*pos] {
            b'*' => {
                *pos += 1;
                lhs *= parse_power(b, pos, vars)?;
            }
            b'/' => {
                *pos += 1;
                let rhs = parse_power(b, pos, vars)?;
                if rhs.abs() < 1e-12 {
                    return Err("除数不能为 0".to_string());
                }
                lhs /= rhs;
            }
            _ => break,
        }
    }
    Ok(lhs)
}

fn parse_power(b: &[u8], pos: &mut usize, vars: &[(String, f64)]) -> Result<f64, String> {
    let base = parse_unary(b, pos, vars)?;
    skip_ws(b, pos);
    if *pos < b.len() && b[*pos] == b'^' {
        *pos += 1;
        let exp = parse_power(b, pos, vars)?;
        Ok(base.powf(exp))
    } else {
        Ok(base)
    }
}

fn parse_unary(b: &[u8], pos: &mut usize, vars: &[(String, f64)]) -> Result<f64, String> {
    skip_ws(b, pos);
    if *pos < b.len() && b[*pos] == b'-' {
        *pos += 1;
        return Ok(-parse_unary(b, pos, vars)?);
    }
    if *pos < b.len() && b[*pos] == b'+' {
        *pos += 1;
        return parse_unary(b, pos, vars);
    }
    parse_primary(b, pos, vars)
}

fn parse_primary(b: &[u8], pos: &mut usize, vars: &[(String, f64)]) -> Result<f64, String> {
    skip_ws(b, pos);
    if *pos >= b.len() {
        return Err("表达式未完整结束".to_string());
    }
    if b[*pos] == b'(' {
        *pos += 1;
        let v = parse_add_sub(b, pos, vars)?;
        skip_ws(b, pos);
        if *pos >= b.len() || b[*pos] != b')' {
            return Err("缺少右括号 ')'".to_string());
        }
        *pos += 1;
        return Ok(v);
    }
    if b[*pos].is_ascii_digit() || b[*pos] == b'.' {
        let start = *pos;
        while *pos < b.len() && (b[*pos].is_ascii_digit() || b[*pos] == b'.') {
            *pos += 1;
        }
        let s = std::str::from_utf8(&b[start..*pos]).map_err(|_| "数字编码无效".to_string())?;
        return s.parse::<f64>().map_err(|_| format!("非法数字 '{s}'"));
    }
    if b[*pos].is_ascii_alphabetic() || b[*pos] == b'_' {
        let start = *pos;
        while *pos < b.len() && (b[*pos].is_ascii_alphanumeric() || b[*pos] == b'_') {
            *pos += 1;
        }
        let name =
            std::str::from_utf8(&b[start..*pos]).map_err(|_| "变量名编码无效".to_string())?;
        if name.eq_ignore_ascii_case("pi") {
            return Ok(std::f64::consts::PI);
        }
        if let Some((_, val)) = vars.iter().find(|(k, _)| k.trim() == name) {
            return Ok(*val);
        }
        return Err(format!("未定义变量 '{name}'"));
    }
    Err(format!("无法识别的字符 '{}'", b[*pos] as char))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn substitute_identifier_tokens_preserves_similar_prefixes() {
        let vars = vec![("P".to_string(), 1.6), ("PT".to_string(), 2.0)];
        let res = substitute_identifier_tokens("P * PI + PT", &vars);
        assert_eq!(res, "1.600 * PI + 2.000");
    }

    #[test]
    fn eval_custom_expr_evaluates_pressure_vessel_formula_and_catches_div_zero()
    -> Result<(), String> {
        let vars = vec![
            ("P".to_string(), 1.6),
            ("D".to_string(), 1200.0),
            ("S".to_string(), 170.0),
            ("phi".to_string(), 1.0),
            ("C".to_string(), 2.8),
        ];
        let val = eval_custom_expr("P * D / (2 * S * phi - P) + C", &vars)?;
        assert!((val - 8.4737).abs() < 0.01, "计算厚度偏差过大: {val}");
        assert!(eval_custom_expr("10 / (2 - 2)", &[]).is_err());
        Ok(())
    }
}
