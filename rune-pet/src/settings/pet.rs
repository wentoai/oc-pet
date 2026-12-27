use crate::config::*;
use crate::prelude::*;
use crate::state::*;

impl PetState {
    pub(crate) fn save_pet_section(&mut self, section: &str) {
        let num = |text: &str, fallback: f64| -> f64 {
            text.trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .unwrap_or(fallback)
        };
        let mut main = self.config.main_raw.clone();
        if !main.is_object() {
            main = json!({});
        }
        // 宿主 PUT /config 始终要求完整 pets 数组：只有「宠物与位置」页写回宠物字段，
        // 「对话与记忆」页更新本宠物的人设覆盖；其余页保持磁盘上已有 pets 原样。
        if matches!(section, "pet" | "context")
            && let Some(pets) = main.get_mut("pets").and_then(Value::as_array_mut)
            && let Some(pet) = pets.first_mut()
        {
            if section == "pet" {
                pet["name"] = Value::String(self.pet_name.text.trim().to_string());
                pet["size"] = Value::Float(num(&self.pet_size.text, 462.0));
                pet["display"] = Value::String(self.pet_display.clone());
                pet["balanceEnabled"] = Value::Bool(self.pet_balance);
                pet["whisperEnabled"] = Value::Bool(self.pet_whisper);
                pet["workStatusEnabled"] = Value::Bool(self.pet_work);
                pet["fixedEnabled"] = Value::Bool(self.pet_fixed);
                pet["position"] = json!({
                    "corner": self.pet_corner.clone(),
                    "marginX": num(&self.pet_margin_x.text, 24.0),
                    "marginY": num(&self.pet_margin_y.text, 100.0),
                });
                let size_percent_text = self.pet_size_percent.text.trim().to_string();
                if size_percent_text.is_empty() {
                    pet["sizePercent"] = Value::Null;
                } else {
                    pet["sizePercent"] = Value::Float(num(&size_percent_text, 100.0).max(1.0));
                }
            }
            if section == "context" {
                let persona = self.pet_persona.text.trim().to_string();
                pet["whisperPrompt"] = if persona.is_empty() {
                    Value::Null
                } else {
                    Value::String(persona)
                };
            }
        }
        let pets_value = main.get("pets").cloned().unwrap_or(Value::Array(vec![]));
        let mut fields: Vec<(String, Value)> = vec![("pets".into(), pets_value)];
        match section {
            "pet" => {}
            "behavior" => {
                fields.push((
                    "notificationsEnabled".into(),
                    Value::Bool(self.cfg_notifications),
                ));
                fields.push((
                    "notifyWhenFocused".into(),
                    Value::Bool(self.cfg_notify_focused),
                ));
                fields.push((
                    "clickSoundEnabled".into(),
                    Value::Bool(self.cfg_click_sound),
                ));
                fields.push((
                    "nameTooltipEnabled".into(),
                    Value::Bool(self.cfg_name_tooltip),
                ));
                fields.push((
                    "whisperImageEnabled".into(),
                    Value::Bool(self.cfg_whisper_image),
                ));
                fields.push(("chatImageEnabled".into(), Value::Bool(self.cfg_chat_image)));
                fields.push((
                    "chatAnimationEnabled".into(),
                    Value::Bool(self.cfg_chat_anim),
                ));
                fields.push(("trayEnabled".into(), Value::Bool(self.cfg_tray)));
                fields.push(("confineToScreen".into(), Value::Bool(self.cfg_confine)));
            }
            "appearance" => {
                fields.push((
                    "font".into(),
                    json!({
                        "family": self.cfg_font_family.clone(),
                        "size": num(&self.cfg_font_size.text, 21.0).clamp(4.0, 200.0),
                        "followPet": self.cfg_font_follow,
                    }),
                ));
                fields.push((
                    "notePanelScale".into(),
                    Value::Float(num(&self.cfg_note_scale, 1.0).max(0.01)),
                ));
            }
            "voice" => {
                // 已废弃：oc-pet 宿主 voice/speech 为 stub（未接入语音合成/识别）
            }
            "physics" => {
                fields.push((
                    "physics".into(),
                    json!({
                        "gravity": num(&self.cfg_gravity.text, 1400.0).max(0.0),
                        "restitution": num(&self.cfg_restitution.text, 0.78).clamp(0.0, 1.0),
                        "groundFriction": num(&self.cfg_friction.text, 2.5).max(0.0),
                        "throwPower": num(&self.cfg_throw_power.text, 1.0).clamp(0.1, 5.0),
                        "ceilingBounce": self.cfg_ceiling,
                        "petCollision": self.cfg_collide,
                        "dragSpring": self.cfg_spring,
                        "flightTilt": self.cfg_tilt,
                    }),
                ));
            }
            "motion" => {
                fields.push((
                    "animationWeights".into(),
                    json!({
                        "idle": num(&self.cfg_w_idle.text, 10.0).clamp(0.0, 100.0),
                        "turn": num(&self.cfg_w_turn.text, 5.0).clamp(0.0, 100.0),
                        "move": num(&self.cfg_w_move.text, 5.0).clamp(0.0, 100.0),
                    }),
                ));
            }
            "context" => {
                fields.push((
                    "chatMemoryRounds".into(),
                    Value::Float(num(&self.cfg_chat_rounds.text, 0.0).max(0.0).round()),
                ));
                fields.push((
                    "chatImageLimit".into(),
                    Value::Float(num(&self.cfg_chat_image_limit.text, 0.0).max(0.0).round()),
                ));
            }
            "memory" => {
                // 已废弃：oc-pet 只注册内置 native 记忆，不提供 PowerContext
            }
            "env" => {
                fields.push((
                    "balanceProvider".into(),
                    Value::String(self.cfg_balance_provider.text.trim().to_string()),
                ));
                fields.push((
                    "environmentCity".into(),
                    Value::String(self.cfg_env_city.text.trim().to_string()),
                ));
            }
            _ => {}
        }
        let label = match section {
            "pet" => "宠物与位置",
            "behavior" => "行为与开关",
            "appearance" => "外观与字体",
            "physics" => "拖拽与手感",
            "motion" => "动作频率",
            "context" => "对话与记忆",
            "env" => "余额与环境",
            _ => "当前区块",
        };
        let body = Value::Object(fields);
        match self.request_json("PUT", "/config", Some(body)) {
            Ok(resp) => {
                if resp.get("ok") != Some(&Value::Bool(false)) {
                    self.config = PetConfig::from_value(&resp);
                }
                self.settings_status = format!("已保存：{label}（桌面窗口会自动重启生效）。");
            }
            Err(e) => self.settings_status = format!("保存失败：{e}"),
        }
    }
}
