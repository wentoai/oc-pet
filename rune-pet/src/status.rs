use crate::config::{get_bool, get_f64, get_str};
use crate::prelude::*;

pub(crate) fn env_text(data: &Value) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(city) = get_str(data, "city") {
        parts.push(city);
    }
    if let Some(weather) = data.get("weather") {
        if let Some(summary) = get_str(weather, "summary") {
            parts.push(summary);
        }
        if let Some(temp) = get_f64(weather, "temperatureC") {
            parts.push(format!("{temp:.0}°C"));
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" · "))
    }
}

pub(crate) fn balance_text(data: &Value) -> Option<String> {
    if !get_bool(data, "ok", false) {
        return None;
    }
    let shape = get_str(data, "shape").unwrap_or_default();
    // 宿主叶子可能是原始 queryBalance 结果（data 嵌套）或 shared 归一化后的扁平形状
    let payload = data.get("data").unwrap_or(data);
    match shape.as_str() {
        "windows" => {
            let monthly = get_f64(payload, "monthly").or_else(|| get_f64(data, "monthly"))?;
            if let Some(usage) = payload.get("usage").or_else(|| data.get("usage")) {
                let used = get_f64(usage, "usedUsd").or_else(|| get_f64(usage, "used"));
                if let Some(used) = used {
                    return Some(format!("月度已用 {monthly:.0}% · ${used:.2}"));
                }
            }
            Some(format!("月度已用 {monthly:.0}%"))
        }
        "money" => {
            let wallets = payload
                .get("wallets")
                .or_else(|| data.get("wallets"))
                .and_then(Value::as_array)?;
            let parts: Vec<String> = wallets
                .iter()
                .filter_map(|w| {
                    Some(format!(
                        "{} {}",
                        get_str(w, "currency")?,
                        get_str(w, "total")?
                    ))
                })
                .collect();
            if parts.is_empty() {
                None
            } else {
                Some(parts.join(" / "))
            }
        }
        "points" => {
            let total = get_f64(payload, "total").or_else(|| get_f64(data, "total"))?;
            let unit = get_str(payload, "unit")
                .or_else(|| get_str(data, "unit"))
                .unwrap_or_default();
            Some(format!("{total:.0} {unit}"))
        }
        _ => None,
    }
}

pub(crate) fn balance_anim_index(data: &Value, len: usize) -> usize {
    let shape = get_str(data, "shape").unwrap_or_default();
    if shape == "windows" {
        let payload = data.get("data").unwrap_or(data);
        let p = get_f64(payload, "monthly")
            .or_else(|| get_f64(data, "monthly"))
            .unwrap_or(0.0);
        if p >= 100.0 {
            return len.saturating_sub(1);
        }
        return ((p / 20.0).floor() as usize).min(len.saturating_sub(1));
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_environment_weather_and_city() {
        let data = json!({
            "city": "上海",
            "weather": { "summary": "晴", "temperatureC": 23.4 }
        });
        assert_eq!(env_text(&data).as_deref(), Some("上海 · 晴 · 23°C"));
        assert!(env_text(&json!({})).is_none());
    }

    #[test]
    fn formats_balance_shapes() {
        let money = json!({
            "ok": true,
            "shape": "money",
            "data": { "wallets": [
                { "currency": "USD", "total": "12.34" },
                { "currency": "CNY", "total": "56.78" }
            ] }
        });
        assert_eq!(
            balance_text(&money).as_deref(),
            Some("USD 12.34 / CNY 56.78")
        );

        let points =
            json!({ "ok": true, "shape": "points", "data": { "total": 1234.6, "unit": "积分" } });
        assert_eq!(balance_text(&points).as_deref(), Some("1235 积分"));

        let windows = json!({
            "ok": true,
            "shape": "windows",
            "data": { "monthly": 42.0, "usage": { "usedUsd": 3.5 } }
        });
        assert_eq!(
            balance_text(&windows).as_deref(),
            Some("月度已用 42% · $3.50")
        );
        assert_eq!(balance_anim_index(&windows, 6), 2);
        assert!(balance_text(&json!({ "ok": false })).is_none());
    }
}
