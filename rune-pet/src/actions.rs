use crate::config::*;
use crate::constants::*;
use crate::prelude::*;
use crate::state::*;

impl PetState {
    pub(crate) fn unlock_by_user(&mut self) {
        if !self.locked {
            return;
        }
        self.locked = false;
        self.lock_expires_at = 0.0;
        if !self.live {
            return;
        }
        let bridge = Arc::clone(&self.bridge);
        let pet_id = self.config.pet_id.clone();
        std::thread::spawn(move || {
            let path = format!("{ROUTE}/lock/release?pet={}", pet_id.replace(' ', "%20"));
            let _ = bridge.post(&path, Some(json!({ "force": true })));
        });
    }

    pub(crate) fn open_panel(&mut self, kind: &str) {
        self.panel.kind = kind.to_string();
        self.panel.status.clear();
        self.panel.log.clear();
        let bridge = Arc::clone(&self.bridge);
        let app = self.app.clone();
        let live = self.live;
        let kind_owned = kind.to_string();
        if let Some(win) = &self.panel_window {
            win.open();
        }
        if !live {
            self.panel.log = "未连接 OpenCode 宿主（演示模式）".into();
            return;
        }
        std::thread::spawn(move || {
            let text = match kind_owned.as_str() {
                "todo" => match bridge.get(&format!("{ROUTE}/todos")) {
                    Ok(resp) => {
                        let body = resp.body.unwrap_or(Value::Null);
                        let items = body
                            .get("todos")
                            .and_then(Value::as_array)
                            .map(|a| a.to_vec())
                            .unwrap_or_default();
                        if items.is_empty() {
                            "暂无待办事项".to_string()
                        } else {
                            let mut out = String::new();
                            for item in items {
                                let done = get_bool(&item, "done", false);
                                let text = get_str(&item, "text").unwrap_or_default();
                                out.push_str(if done { "☑ " } else { "☐ " });
                                out.push_str(&text);
                                out.push('\n');
                            }
                            out
                        }
                    }
                    Err(e) => format!("读取待办失败：{e}"),
                },
                "note" => match bridge.get(&format!("{ROUTE}/notes")) {
                    Ok(resp) => {
                        let body = resp.body.unwrap_or(Value::Null);
                        let items = body
                            .get("notes")
                            .and_then(Value::as_array)
                            .map(|a| a.to_vec())
                            .unwrap_or_default();
                        if items.is_empty() {
                            "暂无笔记".to_string()
                        } else {
                            let mut out = String::new();
                            for item in items {
                                let title =
                                    get_str(&item, "title").unwrap_or_else(|| "未命名笔记".into());
                                let body_text = get_str(&item, "body").unwrap_or_default();
                                out.push('【');
                                out.push_str(&title);
                                out.push_str("】\n");
                                out.push_str(&body_text);
                                out.push_str("\n\n");
                            }
                            out
                        }
                    }
                    Err(e) => format!("读取笔记失败：{e}"),
                },
                "chat" => match bridge.get(&format!("{ROUTE}/chat?pet=main")) {
                    Ok(resp) => {
                        let body = resp.body.unwrap_or(Value::Null);
                        let messages = body
                            .get("messages")
                            .and_then(Value::as_array)
                            .map(|a| a.to_vec())
                            .unwrap_or_default();
                        if messages.is_empty() {
                            "和桌宠说点什么吧。".to_string()
                        } else {
                            let mut out = String::new();
                            for m in messages {
                                let role = get_str(&m, "role").unwrap_or_default();
                                let content = get_str(&m, "content").unwrap_or_default();
                                out.push_str(if role == "user" {
                                    "你："
                                } else {
                                    "桌宠："
                                });
                                out.push_str(&content);
                                out.push_str("\n\n");
                            }
                            out
                        }
                    }
                    Err(e) => format!("读取对话失败：{e}"),
                },
                _ => String::new(),
            };
            app.update(move |s, _| s.panel.log = text);
        });
    }

    pub(crate) fn send_chat(&mut self) {
        let text = self.panel.input.text.trim().to_string();
        if text.is_empty() {
            return;
        }
        self.panel.input = TextEdit::new("");
        self.panel.status = "正在回复…".into();
        let payload = json!({ "text": text });
        let bridge = Arc::clone(&self.bridge);
        let app = self.app.clone();
        let live = self.live;
        std::thread::spawn(move || {
            let msg = if !live {
                "演示模式：未连接宿主".to_string()
            } else {
                match bridge.post(
                    &format!("{ROUTE}/chat?pet=main&surface=desktop"),
                    Some(payload),
                ) {
                    Ok(resp) => {
                        let body = resp.body.unwrap_or(Value::Null);
                        if get_bool(&body, "ok", false) {
                            let reply = get_str(&body, "text").unwrap_or_default();
                            format!("桌宠：{reply}")
                        } else {
                            format!(
                                "失败：{}",
                                get_str(&body, "message").unwrap_or_else(|| "unknown".into())
                            )
                        }
                    }
                    Err(e) => format!("失败：{e}"),
                }
            };
            app.update(move |s, _| {
                s.panel.log.push_str("\n\n");
                s.panel.log.push_str(&msg);
                s.panel.status.clear();
            });
        });
    }

    pub(crate) fn action_whisper(&mut self) {
        if !self.live {
            let pool = self.config.pool("whisper");
            if pool.is_empty() {
                self.show_bubble("演示模式：碎碎念", 5000);
            } else {
                let name = pick_random(&pool, "碎碎念-发呆碎碎念");
                self.set_animation(&name, true);
                self.show_bubble("演示模式：碎碎念", 5000);
            }
            return;
        }
        let bridge = Arc::clone(&self.bridge);
        let app = self.app.clone();
        self.show_bubble("……", 3000);
        std::thread::spawn(move || {
            match bridge.post(
                &format!("{ROUTE}/whisper?pet=main&surface=desktop"),
                Some(json!({})),
            ) {
                Ok(resp) => {
                    let body = resp.body.unwrap_or(Value::Null);
                    if !get_bool(&body, "ok", false) {
                        let msg = get_str(&body, "message")
                            .or_else(|| get_str(&body, "reason"))
                            .unwrap_or_else(|| "生成失败".into());
                        app.update(move |s, _| s.show_bubble(format!("碎碎念失败：{msg}"), 8000));
                    }
                }
                Err(e) => app.update(move |s, _| s.show_bubble(format!("碎碎念失败：{e}"), 8000)),
            }
        });
    }

    pub(crate) fn action_weather(&mut self) {
        if !self.live {
            self.show_bubble("演示模式：晴 · 22°C", 5000);
            return;
        }
        let bridge = Arc::clone(&self.bridge);
        let app = self.app.clone();
        std::thread::spawn(move || {
            match bridge.post(
                &format!("{ROUTE}/environment?pet=main&fresh=1"),
                Some(json!({})),
            ) {
                Ok(resp) => {
                    let body = resp.body.unwrap_or(Value::Null);
                    if !get_bool(&body, "ok", true) {
                        let msg = get_str(&body, "message")
                            .or_else(|| get_str(&body, "reason"))
                            .unwrap_or_else(|| "查询失败".into());
                        app.update(move |s, _| s.show_bubble(format!("天气查询失败：{msg}"), 8000));
                    }
                }
                Err(e) => app.update(move |s, _| s.show_bubble(format!("天气查询失败：{e}"), 8000)),
            }
        });
    }

    pub(crate) fn action_sleep(&mut self, sleep: bool) {
        if !self.live {
            if sleep {
                let start = self.config.pool("sleep_start");
                let loop_name = self.config.pool("sleep_loop");
                let end = self.config.pool("sleep_end");
                self.apply_sleep_names(
                    start.first().map(String::as_str).unwrap_or(""),
                    loop_name.first().map(String::as_str).unwrap_or("睡觉-循环"),
                    end.first().map(String::as_str).unwrap_or(""),
                    false,
                );
            } else {
                self.wake_from_sleep();
            }
            return;
        }
        let path = if sleep {
            "/sleep?pet=main"
        } else {
            "/wake?pet=main"
        };
        let bridge = Arc::clone(&self.bridge);
        let app = self.app.clone();
        std::thread::spawn(
            move || match bridge.post(&format!("{ROUTE}{path}"), Some(json!({}))) {
                Ok(resp) => {
                    let body = resp.body.unwrap_or(Value::Null);
                    if !get_bool(&body, "ok", false) {
                        let msg = get_str(&body, "message")
                            .or_else(|| get_str(&body, "reason"))
                            .unwrap_or_else(|| "操作失败".into());
                        app.update(move |s, _| {
                            s.show_bubble(
                                format!("{}失败：{msg}", if sleep { "睡觉" } else { "叫醒" }),
                                8000,
                            );
                        });
                    }
                }
                Err(e) => app.update(move |s, _| {
                    s.show_bubble(
                        format!("{}失败：{e}", if sleep { "睡觉" } else { "叫醒" }),
                        8000,
                    );
                }),
            },
        );
    }

    pub(crate) fn action_home(&mut self) {
        self.flying = false;
        self.velocity = (0.0, 0.0);
        self.pos_tween = None;
        self.custom_center = None;
        self.apply_corner_position();
    }

    pub(crate) fn action_reload(&mut self) {
        self.refresh_config();
        self.play_idle();
        self.show_bubble("配置已重载", 3000);
    }

    pub(crate) fn handle_menu_pick(&mut self, picked: Option<&str>, tx: &mut Tx) {
        let Some(id) = picked else { return };
        match id {
            "ai" => self.open_settings(),
            "todo" => self.open_panel("todo"),
            "note" => self.open_panel("note"),
            "chat" => self.open_panel("chat"),
            "weather" => self.action_weather(),
            "whisper" => self.action_whisper(),
            "sleep" => self.action_sleep(true),
            "wake" => self.action_sleep(false),
            "home" => self.action_home(),
            "reload" => self.action_reload(),
            "quit" => self.app.quit(),
            "hide" => {
                if let Some(win) = &self.window {
                    win.hide();
                }
            }
            other if other.starts_with("anim:") => {
                let name = other.trim_start_matches("anim:");
                self.set_animation(name, true);
            }
            _ => {}
        }
        let _ = tx;
    }

    pub(crate) fn open_context_menu(&mut self, press: PointerPress, tx: &mut Tx) {
        let mut menu = PopupMenu::new()
            .item(PopupItem::new("ai", "打开 AI 设置"))
            .separator()
            .item(PopupItem::new("weather", "查询天气"))
            .item(PopupItem::new("todo", "待办事项"))
            .item(PopupItem::new("note", "笔记"))
            .item(PopupItem::new("whisper", "碎碎念"))
            .item(PopupItem::new("chat", "对话"));
        let mut actions = PopupMenu::new();
        let pool = self.config.pool("category");
        let mut count = 0;
        for name in pool {
            actions = actions.item(PopupItem::new(format!("anim:{name}"), name));
            count += 1;
            if count >= 22 {
                break;
            }
        }
        if count > 0 {
            menu = menu.submenu("动作", actions);
        }
        menu = menu
            .separator()
            .item(PopupItem::new(
                if self.sleeping { "wake" } else { "sleep" },
                if self.sleeping { "起来" } else { "睡觉" },
            ))
            .item(PopupItem::new("reload", "重载配置"))
            .item(PopupItem::new("home", "回到初始位置"))
            .item(PopupItem::new("hide", "隐藏桌宠"))
            .separator()
            .item(PopupItem::new("quit", "退出桌宠"));
        tx.popup_menu(menu, press, |s: &mut PetState, picked, tx| {
            s.handle_menu_pick(picked, tx)
        });
    }
}
