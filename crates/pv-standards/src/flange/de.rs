use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// 宽松解析 Option<f64>：兼容 float, int, 字符串数字 ("1282.7"), "-" / "" / "None" (解析为 None), null (None)
pub fn de_lenient_opt_f64<'de, D>(deserializer: D) -> Result<Option<f64>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<Value>::deserialize(deserializer)?;
    match opt {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(num)) => Ok(num.as_f64()),
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() || trimmed == "-" || trimmed.eq_ignore_ascii_case("none") {
                Ok(None)
            } else if let Ok(v) = trimmed.parse::<f64>() {
                Ok(Some(v))
            } else if trimmed.matches(',').count() == 1 && !trimmed.contains('.') {
                trimmed
                    .replace(',', ".")
                    .parse::<f64>()
                    .map(Some)
                    .map_err(serde::de::Error::custom)
            } else {
                Err(serde::de::Error::custom(format!(
                    "invalid float literal: {trimmed}"
                )))
            }
        }
        _ => Ok(None),
    }
}

/// 宽松解析 f64：缺失或 "-" 时赋予默认值 0.0
pub fn de_lenient_f64<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: Deserializer<'de>,
{
    de_lenient_opt_f64(deserializer).map(|opt| opt.unwrap_or(0.0))
}

/// 宽松解析 Option<u32>
pub fn de_lenient_opt_u32<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: Deserializer<'de>,
{
    de_lenient_opt_f64(deserializer).map(|opt| opt.map(|f| f.round() as u32))
}

/// 宽松解析 u32
pub fn de_lenient_u32<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    de_lenient_opt_u32(deserializer).map(|opt| opt.unwrap_or(0))
}

/// 宽松解析 Option<String>：null、空字符串、"-"、"None" 均解析为 None
pub fn de_lenient_opt_string<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<Value>::deserialize(deserializer)?;
    match opt {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() || trimmed == "-" || trimmed.eq_ignore_ascii_case("none") {
                Ok(None)
            } else {
                Ok(Some(trimmed.to_string()))
            }
        }
        Some(Value::Number(n)) => Ok(Some(n.to_string())),
        _ => Ok(None),
    }
}

/// 宽松解析 String：null 或缺失时返回空字符串
pub fn de_lenient_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(de_lenient_opt_string(deserializer)?.unwrap_or_default())
}
