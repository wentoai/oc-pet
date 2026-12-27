use crate::prelude::*;

pub(crate) fn get_str(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(|s| s.to_string())
}

pub(crate) fn get_f64(v: &Value, key: &str) -> Option<f64> {
    match v.get(key) {
        Some(Value::Float(f)) => Some(*f),
        Some(Value::Int(i)) => Some(*i as f64),
        Some(Value::Uint(u)) => Some(*u as f64),
        _ => None,
    }
}

pub(crate) fn get_bool(v: &Value, key: &str, fallback: bool) -> bool {
    match v.get(key) {
        Some(Value::Bool(b)) => *b,
        _ => fallback,
    }
}

pub(crate) fn strings_of(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::String(s)) if !s.is_empty() => vec![s.clone()],
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn rand_u64() -> u64 {
    // Windows 的 SystemTime 精度是 100ns，subsec_nanos 永远是 100 的倍数；
    // 直接拿它取模会让长度 5 的池（点击回应动画）永远命中索引 0，必须做位混合 + 计数器。
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let seq = COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    let mut x = nanos ^ seq ^ (u64::from(std::process::id()) << 32);
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    x
}

pub(crate) fn pick_random(pool: &[String], fallback: &str) -> String {
    if pool.is_empty() {
        return fallback.to_string();
    }
    pool[(rand_u64() % pool.len() as u64) as usize].clone()
}

/// animations.sleep 同时兼容对象形态 {start,loop,end} 与数组形态 [{start,loop,end}, ...]。
pub(crate) fn sleep_pool(anims: &Value, key: &str) -> Vec<String> {
    let Some(sleep) = anims.get("sleep") else {
        return Vec::new();
    };
    if sleep.as_object().is_some() {
        return strings_of(sleep.get(key));
    }
    let mut out = Vec::new();
    if let Some(sets) = sleep.as_array() {
        for set in sets {
            out.extend(strings_of(set.get(key)));
        }
    }
    out
}

#[derive(Clone)]
pub(crate) struct ServiceDef {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) key_name: String,
}

#[derive(Clone, Default)]
pub(crate) struct ServiceProfile {
    pub(crate) protocol: String,
    pub(crate) base_url: String,
    pub(crate) model: String,
}

#[derive(Clone)]
pub(crate) struct PetConfig {
    pub(crate) name: String,
    pub(crate) pet_id: String,
    pub(crate) size: f32,
    pub(crate) display: String,
    pub(crate) corner: String,
    pub(crate) margin_x: f64,
    pub(crate) margin_y: f64,
    pub(crate) animations: Value,
    pub(crate) physics: Value,
    pub(crate) main_raw: Value,
    pub(crate) work_texts: Vec<Vec<String>>,
    pub(crate) whisper_enabled: bool,
    pub(crate) work_enabled: bool,
    pub(crate) fixed_enabled: bool,
    pub(crate) notifications: bool,
    pub(crate) notify_when_focused: bool,
    pub(crate) click_sound: bool,
    pub(crate) name_tooltip: bool,
    pub(crate) whisper_image: bool,
    pub(crate) chat_image: bool,
    pub(crate) chat_anim: bool,
    pub(crate) tray: bool,
    pub(crate) confine: bool,
    pub(crate) font_family: String,
    pub(crate) font_size: f64,
    pub(crate) font_follow: bool,
}

impl Default for PetConfig {
    fn default() -> Self {
        Self {
            name: "大肥鱼".into(),
            pet_id: "main".into(),
            size: 462.0,
            display: "both".into(),
            corner: "top-right".into(),
            margin_x: 24.0,
            margin_y: 100.0,
            animations: Value::Null,
            physics: Value::Null,
            main_raw: Value::Null,
            work_texts: Vec::new(),
            whisper_enabled: true,
            work_enabled: true,
            fixed_enabled: false,
            notifications: true,
            notify_when_focused: false,
            click_sound: true,
            name_tooltip: true,
            whisper_image: true,
            chat_image: true,
            chat_anim: true,
            tray: true,
            confine: false,
            font_family: "candy".into(),
            font_size: 21.0,
            font_follow: true,
        }
    }
}

impl PetConfig {
    pub(crate) fn from_value(value: &Value) -> Self {
        let mut cfg = Self::default();
        let Some(main) = value.get("main") else {
            return cfg;
        };
        cfg.main_raw = main.clone();
        cfg.animations = main.get("animations").cloned().unwrap_or(Value::Null);
        cfg.physics = main.get("physics").cloned().unwrap_or(Value::Null);
        if let Some(groups) = main.get("workStatusTexts").and_then(Value::as_array) {
            for group in groups {
                cfg.work_texts.push(strings_of(Some(group)));
            }
        }
        if let Some(pets) = main.get("pets").and_then(Value::as_array)
            && let Some(pet) = pets.first()
        {
            if let Some(name) = get_str(pet, "name") {
                cfg.name = name;
            }
            if let Some(id) = get_str(pet, "id") {
                cfg.pet_id = id;
            }
            if let Some(size) = get_f64(pet, "size") {
                cfg.size = size as f32;
            }
            if let Some(display) = get_str(pet, "display") {
                cfg.display = display;
            }
            if let Some(pos) = pet.get("position") {
                if let Some(corner) = get_str(pos, "corner") {
                    cfg.corner = corner;
                }
                if let Some(mx) = get_f64(pos, "marginX") {
                    cfg.margin_x = mx;
                }
                if let Some(my) = get_f64(pos, "marginY") {
                    cfg.margin_y = my;
                }
            }
            cfg.whisper_enabled = get_bool(pet, "whisperEnabled", true);
            cfg.work_enabled = get_bool(pet, "workStatusEnabled", true);
            cfg.fixed_enabled = get_bool(pet, "fixedEnabled", false);
        }
        cfg.notifications = get_bool(main, "notificationsEnabled", true);
        cfg.notify_when_focused = get_bool(main, "notifyWhenFocused", false);
        cfg.click_sound = get_bool(main, "clickSoundEnabled", true);
        cfg.name_tooltip = get_bool(main, "nameTooltipEnabled", true);
        cfg.whisper_image = get_bool(main, "whisperImageEnabled", true);
        cfg.chat_image = get_bool(main, "chatImageEnabled", true);
        cfg.chat_anim = get_bool(main, "chatAnimationEnabled", true);
        cfg.tray = get_bool(main, "trayEnabled", true);
        cfg.confine = get_bool(main, "confineToScreen", false);
        if let Some(font) = main.get("font") {
            if let Some(family) = get_str(font, "family") {
                cfg.font_family = family;
            }
            if let Some(size) = get_f64(font, "size") {
                cfg.font_size = size;
            }
            cfg.font_follow = get_bool(font, "followPet", true);
        }
        cfg
    }

    pub(crate) fn pool(&self, name: &str) -> Vec<String> {
        let anims = &self.animations;
        match name {
            "idle" => strings_of(anims.get("idle")),
            "drag" => strings_of(anims.get("drag")),
            "clicks" => strings_of(anims.get("clicks")),
            "impacts" => strings_of(anims.get("impacts")),
            "whisper" => strings_of(anims.get("events").and_then(|e| e.get("whisper"))),
            "balance" => strings_of(anims.get("events").and_then(|e| e.get("balance"))),
            "workStatus" => strings_of(anims.get("events").and_then(|e| e.get("workStatus"))),
            "sleep_loop" => sleep_pool(anims, "loop"),
            "sleep_start" => sleep_pool(anims, "start"),
            "sleep_end" => sleep_pool(anims, "end"),
            "category" => {
                let mut out = Vec::new();
                if let Some(cats) = anims.get("categories").and_then(Value::as_array) {
                    for cat in cats {
                        out.extend(strings_of(cat.get("actions")));
                    }
                }
                out
            }
            _ => Vec::new(),
        }
    }

    pub(crate) fn work_text(&self, idx: usize) -> String {
        self.work_texts
            .get(idx)
            .map(|group| pick_random(group, ""))
            .unwrap_or_default()
    }

    pub(crate) fn gravity(&self) -> f64 {
        get_f64(&self.physics, "gravity").unwrap_or(1400.0)
    }

    pub(crate) fn restitution(&self) -> f64 {
        get_f64(&self.physics, "restitution").unwrap_or(0.78)
    }

    pub(crate) fn ground_friction(&self) -> f64 {
        get_f64(&self.physics, "groundFriction").unwrap_or(2.5)
    }

    pub(crate) fn throw_power(&self) -> f64 {
        get_f64(&self.physics, "throwPower").unwrap_or(1.0)
    }

    pub(crate) fn ceiling_bounce(&self) -> bool {
        get_bool(&self.physics, "ceilingBounce", true)
    }

    pub(crate) fn impact_anim_enabled(&self) -> bool {
        get_bool(&self.physics, "impactAnimEnabled", true)
    }
}

#[derive(Clone)]
pub(crate) struct AiData {
    pub(crate) mode: String,
    pub(crate) service: String,
    pub(crate) protocol: String,
    pub(crate) base_url: String,
    pub(crate) model: String,
    pub(crate) profiles: Vec<(String, ServiceProfile)>,
    pub(crate) services: Vec<ServiceDef>,
    pub(crate) saved_keys: Vec<String>,
    pub(crate) has_key: bool,
    pub(crate) has_deepseek_key: bool,
    pub(crate) automatic_whispers: bool,
    pub(crate) whisper_interval_sec: f64,
    pub(crate) max_tokens: f64,
    pub(crate) timeout_ms: f64,
}

impl Default for AiData {
    fn default() -> Self {
        Self {
            mode: "follow".into(),
            service: "custom".into(),
            protocol: "openai-compatible".into(),
            base_url: String::new(),
            model: String::new(),
            profiles: Vec::new(),
            services: vec![
                ServiceDef {
                    id: "custom".into(),
                    label: "自定义".into(),
                    key_name: "CUSTOM_API_KEY".into(),
                },
                ServiceDef {
                    id: "deepseek-official".into(),
                    label: "DeepSeek 官方".into(),
                    key_name: "DEEPSEEK_API_KEY".into(),
                },
                ServiceDef {
                    id: "opencode-go".into(),
                    label: "opencode Go".into(),
                    key_name: "OPENCODE_GO_API_KEY".into(),
                },
                ServiceDef {
                    id: "commandcode".into(),
                    label: "commandcode".into(),
                    key_name: "COMMANDCODE_API_KEY".into(),
                },
            ],
            saved_keys: Vec::new(),
            has_key: false,
            has_deepseek_key: false,
            automatic_whispers: true,
            whisper_interval_sec: 300.0,
            max_tokens: 1024.0,
            timeout_ms: 30000.0,
        }
    }
}

impl AiData {
    pub(crate) fn from_value(settings: &Value) -> Self {
        let mut data = Self::default();
        if let Some(mode) = get_str(settings, "mode") {
            data.mode = if mode == "custom" {
                "custom".into()
            } else {
                "follow".into()
            };
        }
        if let Some(service) = get_str(settings, "service") {
            data.service = service;
        }
        if let Some(protocol) = get_str(settings, "protocol") {
            data.protocol = protocol;
        }
        if let Some(base_url) = get_str(settings, "baseUrl") {
            data.base_url = base_url;
        }
        if let Some(model) = get_str(settings, "model") {
            data.model = model;
        }
        if let Some(services) = settings.get("services").and_then(Value::as_array) {
            let parsed: Vec<ServiceDef> = services
                .iter()
                .filter_map(|s| {
                    Some(ServiceDef {
                        id: get_str(s, "id")?,
                        label: get_str(s, "label").unwrap_or_default(),
                        key_name: get_str(s, "keyName").unwrap_or_default(),
                    })
                })
                .collect();
            if !parsed.is_empty() {
                data.services = parsed;
            }
        }
        if let Some(profiles) = settings.get("profiles")
            && let Some(entries) = profiles.as_object()
        {
            let mut list = Vec::new();
            for (id, profile) in entries {
                list.push((
                    id.clone(),
                    ServiceProfile {
                        protocol: get_str(profile, "protocol")
                            .unwrap_or_else(|| "openai-compatible".into()),
                        base_url: get_str(profile, "baseUrl").unwrap_or_default(),
                        model: get_str(profile, "model").unwrap_or_default(),
                    },
                ));
            }
            data.profiles = list;
        }
        data.saved_keys = strings_of(settings.get("savedKeys"));
        data.has_key = get_bool(settings, "hasKey", false);
        data.has_deepseek_key = get_bool(settings, "hasDeepseekKey", false);
        data.automatic_whispers = get_bool(settings, "automaticWhispers", true);
        data.whisper_interval_sec = get_f64(settings, "whisperIntervalSec").unwrap_or(300.0);
        data.max_tokens = get_f64(settings, "maxTokens").unwrap_or(1024.0);
        data.timeout_ms = get_f64(settings, "timeoutMs").unwrap_or(30000.0);
        data
    }

    pub(crate) fn service_label(&self, id: &str) -> String {
        self.services
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.label.clone())
            .unwrap_or_else(|| id.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_config_pools_physics_and_position() {
        let value = json!({
            "main": {
                "pets": [{
                    "id": "p1",
                    "name": "测试宠",
                    "size": 500,
                    "display": "desktop",
                    "position": { "corner": "bottom-left", "marginX": 10, "marginY": 20 },
                    "balanceEnabled": false,
                    "whisperEnabled": false
                }],
                "animations": {
                    "idle": ["a", "b"],
                    "clicks": ["c1", "c2", "c3"],
                    "sleep": [{ "start": "s", "loop": "l", "end": "e" }]
                },
                "physics": { "gravity": 1200, "restitution": 0.5, "groundFriction": 1.5 },
                "notificationsEnabled": false,
                "confineToScreen": true
            }
        });
        let cfg = PetConfig::from_value(&value);
        assert_eq!(cfg.pet_id, "p1");
        assert_eq!(cfg.name, "测试宠");
        assert_eq!(cfg.size, 500.0);
        assert_eq!(cfg.corner, "bottom-left");
        assert_eq!(cfg.margin_x, 10.0);
        assert_eq!(cfg.margin_y, 20.0);
        assert!(!cfg.notifications);
        assert!(cfg.confine);
        assert_eq!(cfg.pool("idle"), vec!["a", "b"]);
        assert_eq!(cfg.pool("clicks"), vec!["c1", "c2", "c3"]);
        assert_eq!(cfg.pool("sleep_loop"), vec!["l"]);
        assert_eq!(cfg.gravity(), 1200.0);
        assert_eq!(cfg.restitution(), 0.5);
    }

    #[test]
    fn random_pick_handles_empty_and_non_empty_pools() {
        assert_eq!(pick_random(&[], "fallback"), "fallback");
        let pool: Vec<String> = (0..5).map(|i| i.to_string()).collect();
        let mut seen = std::collections::HashSet::new();
        for _ in 0..200 {
            let picked = pick_random(&pool, "");
            assert!(pool.contains(&picked));
            seen.insert(picked);
        }
        assert_eq!(seen.len(), 5, "五元素池应能被随机覆盖到");
    }
}
