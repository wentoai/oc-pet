use crate::config::*;
use crate::constants::*;
use crate::prelude::*;
use crate::state::*;

pub(crate) mod ai;
pub(crate) mod pet;

impl PetState {
    pub(crate) fn request_json(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, String> {
        if !self.live {
            return Err("未连接 OpenCode 宿主（演示模式）".into());
        }
        let resp = self
            .bridge
            .request(method, &format!("{ROUTE}{path}"), body)?;
        let body = resp.body.unwrap_or(Value::Null);
        if body.get("ok") == Some(&Value::Bool(false)) {
            let msg = get_str(&body, "message")
                .or_else(|| get_str(&body, "reason"))
                .unwrap_or_else(|| "宿主拒绝请求".into());
            return Err(msg);
        }
        Ok(body)
    }

    pub(crate) fn refresh_ai(&mut self) {
        if !self.live {
            return;
        }
        if let Ok(resp) = self.bridge.get(&format!("{ROUTE}/ai/settings"))
            && let Some(body) = resp.json()
        {
            let settings = body.get("settings").unwrap_or(body);
            self.ai = AiData::from_value(settings);
            self.load_ai_form_from_data();
        }
    }

    pub(crate) fn refresh_config(&mut self) {
        if !self.live {
            return;
        }
        if let Ok(resp) = self.bridge.get(&format!("{ROUTE}/config"))
            && let Some(body) = resp.json()
            && body.get("ok") != Some(&Value::Bool(false))
        {
            self.config = PetConfig::from_value(body);
            self.load_pet_form_from_config();
            if self.anim_name.is_empty() {
                self.play_idle();
            }
        }
    }

    pub(crate) fn refresh_meta(&mut self) {
        if !self.live {
            return;
        }
        let Ok(resp) = self.bridge.get(&format!("{ROUTE}/config/meta")) else {
            return;
        };
        let Some(body) = resp.json() else { return };
        if body.get("ok") == Some(&Value::Bool(false)) {
            return;
        }
        let mut rows = Vec::new();
        // 只展示 oc-pet / Rune 桌面端实际会落盘并被用户手改的位置；
        // 「内置默认」随安装包更新、Electron 运行时/缓存目录在 Rune 原生端已不再使用，均不再展示。
        for (label, key) in [
            ("用户配置", "user"),
            ("自定义动画", "animations"),
            ("表情包", "memes"),
            ("待办数据", "todos"),
            ("笔记数据", "notes"),
            ("日志", "logs"),
        ] {
            if let Some(path) = get_str(body, key)
                && !path.is_empty()
            {
                rows.push((label.to_string(), path));
            }
        }
        if let Some(storage) = body.get("storage").and_then(Value::as_array) {
            for item in storage {
                if get_str(item, "key").as_deref() != Some("package") {
                    continue;
                }
                let path = get_str(item, "path").unwrap_or_default();
                if !path.is_empty() {
                    rows.push(("插件目录".to_string(), path));
                }
            }
        }
        self.cfg_paths = rows;
    }

    pub(crate) fn restore_defaults(&mut self) {
        if !self.live {
            self.settings_status = "演示模式：没有可恢复的宿主配置".into();
            return;
        }
        match self.request_json("POST", "/config", None) {
            Ok(resp) => {
                self.config = PetConfig::from_value(&resp);
                self.load_pet_form_from_config();
                self.settings_status = "已用内置默认覆盖用户配置（桌面窗口将重启生效）。".into();
            }
            Err(e) => self.settings_status = format!("恢复默认失败：{e}"),
        }
    }

    pub(crate) fn open_settings(&mut self) {
        self.refresh_ai();
        self.refresh_config();
        self.refresh_meta();
        if self.settings_page == "ai-connection" && self.ai_mode != "custom" {
            self.settings_page = "ai-source".into();
        }
        if let Some(win) = &self.settings_window {
            // 跟随宠物当前位置：优先放在宠物左侧，放不下放右侧，再夹进宠物所在屏工作区。
            let idx = self
                .desk
                .monitor_at(self.win_pos.0 as f64, self.win_pos.1 as f64);
            let (work, scale) = self
                .desk
                .monitors
                .get(idx)
                .map(|m| (m.work, m.scale))
                .unwrap_or((self.desk.hull, self.scale.max(0.5)));
            let (pw, ph) = self.phys_size_for_scale(scale);
            let sw = f64::from(SETTINGS_W) * scale;
            let sh = f64::from(SETTINGS_H) * scale;
            let gap = 14.0 * scale;
            let pet_x = self.win_pos.0 as f64;
            let pet_y = self.win_pos.1 as f64;
            let mut x = pet_x - sw - gap;
            if x < work.x {
                x = pet_x + pw + gap;
            }
            if x + sw > work.right() {
                x = work.right() - sw;
            }
            if x < work.x {
                x = work.x;
            }
            let max_y = (work.bottom() - sh).max(work.y);
            let y = (pet_y + (ph - sh) / 2.0).clamp(work.y, max_y);
            win.set_position((x.round() as i32, y.round() as i32));
            win.open();
        }
    }
}
