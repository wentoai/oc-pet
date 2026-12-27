use crate::config::*;
use crate::constants::*;
use crate::notify::*;
use crate::platform;
use crate::prelude::*;
use crate::state::*;
use crate::status::*;

impl PetState {
    pub(crate) fn apply_state(&mut self, value: &Value) -> bool {
        let mut changed = false;
        let initial = !self.state_ready;
        if let Some(sections) = value.get("sections").and_then(Value::as_object) {
            for (name, leaf) in sections {
                let counter = leaf.get("counter").and_then(Value::as_u64).unwrap_or(0);
                let key = format!("sections.{name}");
                if self.counters.get(&key) == Some(&counter) {
                    continue;
                }
                self.counters.insert(key, counter);
                let data = leaf.get("data").cloned().unwrap_or(Value::Null);
                if initial {
                    continue;
                }
                // 与原版 helper 首拉后的变更消费同口径：data=null 表示「尚无数据」而不是空指令。
                // 宿主首次写某只宠物的任一叶子时会一次性建出 say/anim/position/throw/lock/sleep 全部槽位，
                // 其余槽位此时是 {counter:0,data:null}；不跳过 null 会把它们当指令执行（位置回中心 + 抛飞）。
                if matches!(data, Value::Null) {
                    continue;
                }
                match name.as_str() {
                    "settings" => {
                        if get_str(&data, "action").as_deref() == Some("open") {
                            self.open_settings();
                        }
                    }
                    "config" => {
                        let bridge = Arc::clone(&self.bridge);
                        let app = self.app.clone();
                        std::thread::spawn(move || {
                            if let Ok(resp) = bridge.get(&format!("{ROUTE}/config"))
                                && let Some(body) = resp.body
                                && body.get("ok") != Some(&Value::Bool(false))
                            {
                                app.update(move |s, tx| {
                                    s.config = PetConfig::from_value(&body);
                                    s.load_pet_form_from_config();
                                    s.sync_window_size();
                                    if s.drag.is_none() && !s.flying {
                                        if let Some((cx, cy)) = s.custom_center {
                                            s.move_center_abs(cx, cy);
                                        } else {
                                            s.apply_corner_position();
                                        }
                                    }
                                    if s.anim_name.is_empty() || !s.anim_one_shot {
                                        s.play_idle();
                                    }
                                    tx.instant();
                                });
                            }
                        });
                    }
                    "notify" => {
                        if let Some((title, body)) = toast_text(&data) {
                            let skip_focused =
                                !self.config.notify_when_focused && platform::foreground_is_self();
                            if self.config.notifications && !skip_focused {
                                let id = format!(
                                    "oc-pet-{}",
                                    std::time::SystemTime::now()
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .map(|d| d.as_millis())
                                        .unwrap_or(0)
                                );
                                let n = rune_notify::Notification::new(id, title)
                                    .body(body)
                                    .sound(true);
                                if !rune_notify::post(&n) {
                                    eprintln!("[rune-pet] native notification unavailable");
                                }
                            }
                        }
                    }
                    "workStatus" => {
                        let state_name = get_str(&data, "state").unwrap_or_default();
                        let task = get_str(&data, "task").unwrap_or_default();
                        let idx = match state_name.as_str() {
                            "thinking" => 0,
                            "working" => 1,
                            "result" => 2,
                            "waiting" => 3,
                            "success" => 4,
                            "error" => 5,
                            _ => 99,
                        };
                        let pool = self.config.pool("workStatus");
                        if !pool.is_empty() && !self.sleeping {
                            if idx < pool.len() && state_name != "idle" {
                                let one_shot = state_name == "success"
                                    || state_name == "error"
                                    || state_name == "result";
                                let anim = pool[idx].clone();
                                self.set_animation(&anim, one_shot);
                                changed = true;
                            } else if state_name == "idle" {
                                self.play_idle();
                                changed = true;
                            }
                        }
                        let mut bubble = task;
                        if bubble.is_empty() && idx < 6 && state_name != "idle" {
                            bubble = self.config.work_text(idx);
                        }
                        if !bubble.is_empty()
                            && self
                                .bubble_until
                                .map(|t| t <= Instant::now())
                                .unwrap_or(true)
                        {
                            self.show_bubble(bubble, 8000);
                            changed = true;
                        }
                    }
                    "balance" => {
                        let pet_ok = get_str(&data, "petId")
                            .map(|id| id == self.config.pet_id)
                            .unwrap_or(true);
                        if pet_ok && !self.sleeping {
                            if get_bool(&data, "ok", false) {
                                if let Some(text) = balance_text(&data) {
                                    self.show_bubble(text, 10000);
                                    let pool = self.config.pool("balance");
                                    if !pool.is_empty() {
                                        let idx = balance_anim_index(&data, pool.len());
                                        let name = pool[idx.min(pool.len() - 1)].clone();
                                        self.set_animation(&name, false);
                                    }
                                    changed = true;
                                }
                            } else if get_bool(&data, "manual", false) {
                                let msg = get_str(&data, "message")
                                    .or_else(|| get_str(&data, "reason"))
                                    .unwrap_or_else(|| "暂不可用".into());
                                self.show_bubble(format!("余额查询失败：{msg}"), 10000);
                                changed = true;
                            }
                        }
                    }
                    "env" => {
                        let pet_ok = get_str(&data, "petId")
                            .map(|id| id == self.config.pet_id)
                            .unwrap_or(true);
                        if pet_ok
                            && !self.sleeping
                            && let Some(text) = env_text(&data)
                        {
                            self.show_bubble(text, 10000);
                            changed = true;
                        }
                    }
                    _ => {}
                }
            }
        }
        if let Some(pets) = value.get("pets").and_then(Value::as_object) {
            for (pet_id, leaves) in pets {
                if pet_id != &self.config.pet_id {
                    continue;
                }
                if let Some(leaves) = leaves.as_object() {
                    for (name, leaf) in leaves {
                        let counter = leaf.get("counter").and_then(Value::as_u64).unwrap_or(0);
                        let key = format!("pets.{pet_id}.{name}");
                        if self.counters.get(&key) == Some(&counter) {
                            continue;
                        }
                        self.counters.insert(key, counter);
                        let data = leaf.get("data").cloned().unwrap_or(Value::Null);
                        if initial {
                            match name.as_str() {
                                "sleep" => {
                                    if get_bool(&data, "sleeping", false) {
                                        let start = get_str(&data, "start").unwrap_or_default();
                                        let loop_name =
                                            get_str(&data, "loop").unwrap_or_else(|| {
                                                self.config
                                                    .pool("sleep_loop")
                                                    .first()
                                                    .cloned()
                                                    .unwrap_or_else(|| "睡觉-循环".into())
                                            });
                                        let end = get_str(&data, "end").unwrap_or_default();
                                        self.apply_sleep_names(&start, &loop_name, &end, true);
                                    }
                                }
                                "lock" if get_bool(&data, "locked", false) => {
                                    self.locked = true;
                                    self.lock_expires_at =
                                        get_f64(&data, "expiresAt").unwrap_or(0.0);
                                }
                                _ => {}
                            }
                            continue;
                        }
                        // data=null = 尚无数据（宿主新建宠物槽位时其他叶子都是 {counter:0,data:null}），
                        // 不是待执行指令；必须跳过，否则会按默认值执行 position/throw 让宠物自己飞走。
                        if matches!(data, Value::Null) {
                            continue;
                        }
                        match name.as_str() {
                            "say" => {
                                if get_bool(&data, "clear", false) {
                                    self.hide_bubble();
                                    changed = true;
                                } else if let Some(text) = get_str(&data, "text") {
                                    let duration = get_f64(&data, "duration")
                                        .map(|d| d.max(0.0) as u64)
                                        .unwrap_or(10000);
                                    let anim_enabled = get_bool(&data, "anim", true);
                                    if duration > 0 {
                                        self.show_bubble(text, duration.max(1000));
                                        if let Some(image) = get_str(&data, "image") {
                                            let seq = self.bubble_seq;
                                            self.load_bubble_meme(image, seq);
                                        } else if let Some(url) = get_str(&data, "url") {
                                            let seq = self.bubble_seq;
                                            self.load_bubble_image_url(url, seq);
                                        }
                                    } else {
                                        self.hide_bubble();
                                    }
                                    if anim_enabled && !self.sleeping {
                                        let pool = self.config.pool("whisper");
                                        if !pool.is_empty() {
                                            let name = pick_random(&pool, "碎碎念-发呆碎碎念");
                                            self.set_animation(&name, true);
                                        }
                                    }
                                    changed = true;
                                }
                            }
                            "anim" => {
                                let playback_id = get_str(&data, "playbackId");
                                if let Some(name) = get_str(&data, "name") {
                                    let ok = self.set_animation(&name, true);
                                    self.playback_id = playback_id;
                                    self.playback_reported_playing = false;
                                    if !ok {
                                        // 素材不存在：有回执编号就如实回 failed/asset-load
                                        self.report_playback("failed", Some("asset-load"));
                                    }
                                    // 点播动画/睡眠等：确保从待机切过去后能被 poll 计时收尾
                                    self.anim_until = None;
                                    changed = true;
                                } else if let Some(url) = get_str(&data, "url") {
                                    self.play_url_animation(url, playback_id);
                                    changed = true;
                                }
                            }
                            "position" => {
                                let rx = get_f64(&data, "x").unwrap_or(0.5);
                                let ry = get_f64(&data, "y").unwrap_or(0.5);
                                let mode =
                                    get_str(&data, "mode").unwrap_or_else(|| "instant".into());
                                let duration = get_f64(&data, "duration").unwrap_or(0.0);
                                if self.drag.is_none() {
                                    self.move_to_center(rx, ry, &mode, duration);
                                    changed = true;
                                }
                            }
                            "throw" => {
                                let angle = get_f64(&data, "angle").unwrap_or(0.0);
                                let power = get_f64(&data, "power").unwrap_or(1.0);
                                if self.drag.is_none() {
                                    self.throw_with(angle, power);
                                    changed = true;
                                }
                            }
                            "lock" => {
                                if get_bool(&data, "locked", false) {
                                    self.locked = true;
                                    self.lock_expires_at =
                                        get_f64(&data, "expiresAt").unwrap_or(0.0);
                                    self.drag = None;
                                    self.flying = false;
                                    self.throw_lock_screen = None;
                                    self.velocity = (0.0, 0.0);
                                    self.pos_tween = None;
                                    self.update_hover_shared();
                                    changed = true;
                                } else if self.locked {
                                    self.locked = false;
                                    self.lock_expires_at = 0.0;
                                    changed = true;
                                }
                            }
                            "sleep" => {
                                let sleeping = get_bool(&data, "sleeping", false);
                                if sleeping {
                                    let start = get_str(&data, "start").unwrap_or_default();
                                    let loop_name = get_str(&data, "loop").unwrap_or_else(|| {
                                        self.config
                                            .pool("sleep_loop")
                                            .first()
                                            .cloned()
                                            .unwrap_or_else(|| "睡觉-循环".into())
                                    });
                                    let end = get_str(&data, "end").unwrap_or_default();
                                    if !start.is_empty() && !loop_name.is_empty() && !end.is_empty()
                                    {
                                        let was_sleeping = self.sleeping;
                                        self.apply_sleep_names(&start, &loop_name, &end, false);
                                        if !was_sleeping {
                                            changed = true;
                                        }
                                    }
                                } else {
                                    let was_sleeping = self.sleeping;
                                    self.wake_from_sleep();
                                    if was_sleeping {
                                        changed = true;
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        self.state_ready = true;
        changed
    }
}
