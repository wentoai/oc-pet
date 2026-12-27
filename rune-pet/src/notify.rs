use crate::config::get_str;
use crate::prelude::*;

pub(crate) fn clip_chars(text: &str, max: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        return text.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut out: String = chars[..max - 1].iter().collect();
    out.push('…');
    out
}

pub(crate) fn collapse_ws(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn notify_plain(text: &str) -> String {
    let mut lines = Vec::new();
    let mut in_fence = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || line.is_empty() || line.starts_with('|') {
            continue;
        }
        let cleaned = line
            .trim_start_matches(['#', '>', '-', '*', '+', ' '])
            .replace("**", "")
            .replace("__", "")
            .replace('`', "")
            .replace("~~", "");
        if !cleaned.trim().is_empty() {
            lines.push(cleaned.trim().to_string());
        }
    }
    collapse_ws(&lines.join(" "))
}

pub(crate) fn reply_notify_body(text: &str) -> String {
    let plain = notify_plain(text);
    let body = plain
        .strip_prefix("好的，")
        .or_else(|| plain.strip_prefix("好的,"))
        .or_else(|| plain.strip_prefix("收到，"))
        .or_else(|| plain.strip_prefix("OK，"))
        .unwrap_or(&plain);
    if body.is_empty() {
        return "回合已完成".into();
    }
    let first = body
        .find(['。', '！', '？', '!', '?'])
        .map(|i| {
            let len = body[i..].chars().next().map(char::len_utf8).unwrap_or(1);
            &body[..i + len]
        })
        .unwrap_or(body);
    let chosen = if first.chars().count() < 12 {
        body
    } else {
        first
    };
    let out = clip_chars(chosen, 80);
    if out.is_empty() {
        "回合已完成".into()
    } else {
        out
    }
}

pub(crate) fn toast_text(data: &Value) -> Option<(String, String)> {
    let kind = get_str(data, "type")?;
    let app_name = "DeepSeek Harness";
    match kind.as_str() {
        "session/event" => {
            let event = data.get("event")?;
            if get_str(event, "type").as_deref() != Some("turn/end") {
                return None;
            }
            let event_data = event.get("data").cloned().unwrap_or(Value::Null);
            let reason = event_data.get("reason").cloned().unwrap_or(Value::Null);
            let reason_kind = get_str(&reason, "kind").unwrap_or_default();
            match reason_kind.as_str() {
                "completed" => {
                    let text = get_str(&event_data, "text").unwrap_or_default();
                    Some((app_name.to_string(), reply_notify_body(&text)))
                }
                "error" => {
                    let message = reason
                        .get("error")
                        .and_then(|e| get_str(e, "message"))
                        .unwrap_or_default();
                    let msg = collapse_ws(&message);
                    let body = if msg.is_empty() {
                        "生成失败".to_string()
                    } else {
                        clip_chars(&format!("生成失败：{msg}"), 80)
                    };
                    Some(("生成失败".into(), body))
                }
                "max-tokens" => Some(("输出被截断".into(), "已达到输出 token 上限".into())),
                _ => None,
            }
        }
        "approval/requested" => {
            let tool = collapse_ws(&get_str(data, "toolName").unwrap_or_default());
            let reason = collapse_ws(&get_str(data, "reason").unwrap_or_default());
            let detail = if !tool.is_empty() && !reason.is_empty() {
                format!("工具「{tool}」：{reason}")
            } else if !tool.is_empty() {
                format!("工具「{tool}」")
            } else {
                reason
            };
            let body = if detail.is_empty() {
                "需要你批准".to_string()
            } else {
                clip_chars(&format!("需要批准：{detail}"), 80)
            };
            Some(("正在申请权限".into(), body))
        }
        "question/requested" => {
            let question = data
                .get("questions")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(|q| get_str(q, "question"))
                .unwrap_or_default();
            let plain = notify_plain(&question);
            let body = if plain.is_empty() {
                "需要你回答".to_string()
            } else {
                clip_chars(&format!("待回答：{plain}"), 80)
            };
            Some(("模型在等你回答".into(), body))
        }
        "host/agent-error" => {
            let message = get_str(data, "message").unwrap_or_default();
            Some(("生成失败".into(), clip_chars(&collapse_ws(&message), 80)))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clips_by_unicode_scalar_and_squashes_whitespace() {
        assert_eq!(clip_chars("abcdef", 4), "abc…");
        assert_eq!(clip_chars("中文测试", 2), "中…");
        assert_eq!(clip_chars("short", 10), "short");
        assert_eq!(collapse_ws("  a \n  b\tc "), "a b c");
    }

    #[test]
    fn reply_body_drops_filler_and_takes_first_sentence() {
        assert_eq!(
            reply_notify_body("好的，这是第一句比较长的话呀。第二句。"),
            "这是第一句比较长的话呀。"
        );
        // 首句不足 12 字（原版 MIN_BODY）时顺延到整段
        assert_eq!(
            reply_notify_body("好的，这是第一句。第二句。"),
            "这是第一句。第二句。"
        );
        assert_eq!(reply_notify_body("```\ncode\n```"), "回合已完成");
    }

    #[test]
    fn maps_approval_question_and_error_frames() {
        let (title, body) = toast_text(&json!({
            "type": "approval/requested",
            "toolName": "bash",
            "reason": "ls"
        }))
        .expect("approval toast");
        assert_eq!(title, "正在申请权限");
        assert_eq!(body, "需要批准：工具「bash」：ls");

        let (title, body) = toast_text(&json!({
            "type": "question/requested",
            "questions": [{ "question": "选哪一个？" }]
        }))
        .expect("question toast");
        assert_eq!(title, "模型在等你回答");
        assert!(body.starts_with("待回答：选哪一个？"));

        let (title, body) = toast_text(&json!({
            "type": "host/agent-error",
            "message": "boom"
        }))
        .expect("error toast");
        assert_eq!(title, "生成失败");
        assert_eq!(body, "boom");
    }

    #[test]
    fn ignores_non_terminal_turn_end_reasons() {
        let frame = json!({
            "type": "session/event",
            "event": { "type": "turn/end", "data": { "reason": { "kind": "aborted" } } }
        });
        assert!(toast_text(&frame).is_none());
    }
}
