use crate::config::*;
use crate::constants::*;
use crate::prelude::*;
use crate::state::*;
use crate::status::balance_text;

impl PetState {
    pub(crate) fn discover_ai_models(&mut self) {
        if !self.live {
            self.ai_test_status = "演示模式：未连接宿主".into();
            return;
        }
        let payload = json!({
            "service": self.ai_service.clone(),
            "protocol": self.ai_protocol.clone(),
            "baseUrl": self.ai_base_url.text.trim().to_string(),
            "model": self.ai_model.text.trim().to_string(),
            "apiKey": self.ai_api_key.text.trim().to_string(),
        });
        let bridge = Arc::clone(&self.bridge);
        let app = self.app.clone();
        self.ai_test_status = "正在拉取模型列表…".into();
        std::thread::spawn(move || {
            match bridge.post(&format!("{ROUTE}/ai/settings/models"), Some(payload)) {
                Ok(resp) => {
                    let body = resp.body.unwrap_or(Value::Null);
                    if get_bool(&body, "ok", false) {
                        let models: Vec<(String, String)> = body
                            .get("models")
                            .and_then(Value::as_array)
                            .map(|items| {
                                items
                                    .iter()
                                    .filter_map(|m| {
                                        let id = get_str(m, "id")?;
                                        let name = get_str(m, "name").unwrap_or_else(|| id.clone());
                                        Some((id, name))
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        let count = models.len();
                        app.update(move |s, _| {
                            s.ai_models = models;
                            s.ai_test_status =
                                format!("已拉取 {count} 个模型，点击模型名即可填入。");
                        });
                    } else {
                        let msg = get_str(&body, "message").unwrap_or_else(|| "拉取失败".into());
                        app.update(move |s, _| s.ai_test_status = format!("✗ {msg}"));
                    }
                }
                Err(e) => app.update(move |s, _| s.ai_test_status = format!("✗ {e}")),
            }
        });
    }

    pub(crate) fn query_ai_balance(&mut self) {
        if !self.live {
            self.ai_balance_status = "演示模式：未连接宿主".into();
            return;
        }
        let payload = json!({ "service": self.ai_service.clone() });
        let bridge = Arc::clone(&self.bridge);
        let app = self.app.clone();
        self.ai_balance_status = "正在查询余额…".into();
        std::thread::spawn(move || {
            match bridge.post(&format!("{ROUTE}/ai/settings/balance"), Some(payload)) {
                Ok(resp) => {
                    let body = resp.body.unwrap_or(Value::Null);
                    let msg = if get_bool(&body, "ok", false) {
                        balance_text(&body).unwrap_or_else(|| "余额已返回".into())
                    } else {
                        format!(
                            "查询失败：{}",
                            get_str(&body, "message")
                                .or_else(|| get_str(&body, "reason"))
                                .unwrap_or_else(|| "不可用".into())
                        )
                    };
                    app.update(move |s, _| s.ai_balance_status = msg);
                }
                Err(e) => app.update(move |s, _| s.ai_balance_status = format!("查询失败：{e}")),
            }
        });
    }

    pub(crate) fn ai_save_result(
        &mut self,
        resp: Result<Value, String>,
        ok_msg: &str,
        clear_secrets: bool,
    ) {
        match resp {
            Ok(resp) => {
                if let Some(settings) = resp.get("settings") {
                    self.ai = AiData::from_value(settings);
                }
                if clear_secrets {
                    self.ai_api_key = TextEdit::new("");
                    self.ai_deepseek_key = TextEdit::new("");
                    self.ai_key_drafts.clear();
                }
                self.settings_status = ok_msg.to_string();
            }
            Err(e) => self.settings_status = format!("保存失败：{e}"),
        }
    }

    pub(crate) fn save_ai_mode(&mut self) {
        let body = json!({ "mode": self.ai_mode.clone() });
        let resp = self.request_json("POST", "/ai/settings", Some(body));
        self.ai_save_result(resp, "已保存：模型来源。", false);
    }

    pub(crate) fn save_ai_connection(&mut self) {
        let service = self.ai_service.clone();
        let profile = ServiceProfile {
            protocol: self.ai_protocol.clone(),
            base_url: self.ai_base_url.text.trim().to_string(),
            model: self.ai_model.text.trim().to_string(),
        };
        let mut profiles: Vec<(String, Value)> = self
            .ai
            .profiles
            .iter()
            .filter(|(id, _)| id != &service)
            .map(|(id, p)| {
                (
                    id.clone(),
                    json!({ "protocol": p.protocol.clone(), "baseUrl": p.base_url.clone(), "model": p.model.clone() }),
                )
            })
            .collect();
        profiles.push((
            service.clone(),
            json!({ "protocol": profile.protocol, "baseUrl": profile.base_url, "model": profile.model }),
        ));
        let mut key_drafts = self.ai_key_drafts.clone();
        let key_name = self
            .ai
            .services
            .iter()
            .find(|s| s.id == service)
            .map(|s| s.key_name.clone())
            .unwrap_or_else(|| "CUSTOM_API_KEY".into());
        let typed_key = self.ai_api_key.text.trim().to_string();
        if !typed_key.is_empty() {
            key_drafts.insert(key_name, typed_key);
        }
        let keys: Vec<(String, Value)> = key_drafts
            .into_iter()
            .filter(|(_, value)| !value.is_empty())
            .map(|(name, value)| (name, Value::String(value)))
            .collect();
        let mut payload: Vec<(String, Value)> = vec![
            ("mode".into(), Value::String(self.ai_mode.clone())),
            ("service".into(), Value::String(service)),
            ("profiles".into(), Value::Object(profiles)),
        ];
        if !keys.is_empty() {
            payload.push(("keys".into(), Value::Object(keys)));
        }
        // DeepSeek 语音密钥仅用于原版语音合成，oc-pet 未接入语音，不再提交。
        let resp = self.request_json("POST", "/ai/settings", Some(Value::Object(payload)));
        self.ai_save_result(resp, "已保存：模型连接与密钥。", true);
    }

    pub(crate) fn save_ai_generation(&mut self) {
        let body = json!({
            "automaticWhispers": self.ai_auto_whisper,
            "whisperIntervalSec": self.ai_interval.text.trim().parse::<f64>().unwrap_or(300.0),
            "maxTokens": self.ai_max_tokens.text.trim().parse::<f64>().unwrap_or(1024.0),
            "timeoutMs": self.ai_timeout.text.trim().parse::<f64>().unwrap_or(30000.0),
        });
        let resp = self.request_json("POST", "/ai/settings", Some(body));
        self.ai_save_result(resp, "已保存：碎碎念与生成设置。", false);
    }

    pub(crate) fn test_ai(&mut self) {
        let service = self.ai_service.clone();
        let payload = json!({
            "mode": self.ai_mode.clone(),
            "service": service,
            "protocol": self.ai_protocol.clone(),
            "baseUrl": self.ai_base_url.text.trim(),
            "model": self.ai_model.text.trim(),
            "apiKey": self.ai_api_key.text.trim(),
        });
        let bridge = Arc::clone(&self.bridge);
        let app = self.app.clone();
        let live = self.live;
        self.ai_test_status = "正在测试连接…".into();
        std::thread::spawn(move || {
            let msg = if !live {
                "演示模式：未连接宿主".to_string()
            } else {
                match bridge.post(&format!("{ROUTE}/ai/settings/test"), Some(payload)) {
                    Ok(resp) => {
                        let body = resp.body.unwrap_or(Value::Null);
                        if get_bool(&body, "ok", false) {
                            let m = get_str(&body, "message").unwrap_or_else(|| "连接成功".into());
                            let reply = get_str(&body, "reply")
                                .or_else(|| get_str(&body, "text"))
                                .unwrap_or_default();
                            if reply.is_empty() {
                                format!("✓ {m}")
                            } else {
                                format!("✓ {m}（回复：{reply}）")
                            }
                        } else {
                            format!(
                                "✗ {}",
                                get_str(&body, "message").unwrap_or_else(|| "测试失败".into())
                            )
                        }
                    }
                    Err(e) => format!("✗ {e}"),
                }
            };
            app.update(move |s, _| s.ai_test_status = msg);
        });
    }
}
