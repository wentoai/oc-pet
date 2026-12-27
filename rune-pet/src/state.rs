use crate::config::*;
use crate::constants::*;
use crate::geometry::*;
use crate::prelude::*;

/// 由主进程在 `init` 时创建好的共享窗口句柄组。
pub(crate) struct PetWindows {
    pub(crate) bubble: WindowHandle,
    pub(crate) settings: WindowHandle,
    pub(crate) panel: WindowHandle,
}

pub(crate) struct DragState {
    pub(crate) press_screen: (i32, i32),
    pub(crate) press_win_pos: (i32, i32),
    pub(crate) dragging: bool,
    pub(crate) sling: bool,
    pub(crate) anchor_center: (f64, f64),
    pub(crate) trail: Vec<(Instant, f64, f64)>,
    pub(crate) last_time: Instant,
    pub(crate) last_screen: (f64, f64),
}

#[derive(Default)]
pub(crate) struct HoverShared {
    pub(crate) hit_rect: Option<(i32, i32, i32, i32)>,
    pub(crate) interactive: bool,
    pub(crate) busy: bool,
    pub(crate) known: bool,
    pub(crate) window: Option<WindowHandle>,
}

/// 等待解码完成后才切到前台的下一段动画（原版视频双缓冲：解码/加载期间保留上一段画面，避免闪空）。
pub(crate) struct PendingAnim {
    pub(crate) name: String,
    pub(crate) one_shot: bool,
    pub(crate) from_url: bool,
    pub(crate) remote_loaded: bool,
    pub(crate) image: Option<Image>,
}

pub(crate) struct PosTween {
    pub(crate) from: (f64, f64),
    pub(crate) to: (f64, f64),
    pub(crate) start: Instant,
    pub(crate) duration: f64,
    pub(crate) mode: String,
    pub(crate) vel: (f64, f64),
    pub(crate) last_tick: Instant,
}

pub(crate) struct PanelWindow {
    pub(crate) kind: String,
    pub(crate) log: String,
    pub(crate) status: String,
    pub(crate) input: TextEdit,
}

pub(crate) struct PetState {
    pub(crate) bridge: Arc<Bridge>,
    pub(crate) live: bool,
    pub(crate) app: AppHandle<PetState>,
    pub(crate) assets_dir: PathBuf,
    pub(crate) cache: Option<ImageCache>,
    pub(crate) pet_image: Option<Image>,
    pub(crate) anim_name: String,
    pub(crate) anim_one_shot: bool,
    pub(crate) anim_until: Option<Instant>,
    pub(crate) anim_started: Instant,
    pub(crate) anim_from_url: bool,
    pub(crate) anim_remote_loaded: bool,
    pub(crate) pending_anim: Option<PendingAnim>,
    pub(crate) pending_squash: bool,
    pub(crate) squash_start: Option<Instant>,
    pub(crate) squash_depth: f64,
    pub(crate) throw_floor_prev: bool,
    pub(crate) playback_id: Option<String>,
    pub(crate) playback_reported_playing: bool,
    pub(crate) pos_tween: Option<PosTween>,
    pub(crate) locked: bool,
    pub(crate) lock_expires_at: f64,
    pub(crate) applied_size: (f32, f32),
    pub(crate) sound_path: Option<PathBuf>,
    pub(crate) last_click_sound: Option<Instant>,
    pub(crate) last_press_at: Option<Instant>,
    pub(crate) just_dragged_until: Option<Instant>,

    pub(crate) config: PetConfig,
    pub(crate) ai: AiData,

    pub(crate) window: Option<WindowHandle>,
    pub(crate) bubble_window: Option<WindowHandle>,
    pub(crate) settings_window: Option<WindowHandle>,
    pub(crate) panel_window: Option<WindowHandle>,

    pub(crate) scale: f64,
    pub(crate) win_pos: (i32, i32),
    pub(crate) desk: Desk,
    pub(crate) custom_center: Option<(f64, f64)>,
    pub(crate) drag: Option<DragState>,
    pub(crate) flying: bool,
    pub(crate) throw_pos: (f64, f64),
    pub(crate) throw_lock_screen: Option<usize>,
    pub(crate) velocity: (f64, f64),
    pub(crate) last_tick: Instant,
    pub(crate) hover: Arc<Mutex<HoverShared>>,
    pub(crate) pointer_sub: Option<DesktopPointerSubscription>,

    pub(crate) bubble_text: String,
    pub(crate) bubble_until: Option<Instant>,
    pub(crate) bubble_image: Option<Image>,
    pub(crate) bubble_seq: u64,

    pub(crate) sleeping: bool,
    pub(crate) sleep_loop_name: String,
    pub(crate) sleep_end_name: String,
    pub(crate) sleep_pending_loop: Option<String>,
    pub(crate) state_ready: bool,
    pub(crate) counters: HashMap<String, u64>,
    pub(crate) tray: Option<Tray>,

    pub(crate) settings_page: String,
    pub(crate) settings_status: String,
    pub(crate) ai_test_status: String,
    pub(crate) panel: PanelWindow,

    // AI form
    pub(crate) ai_mode: String,
    pub(crate) ai_service: String,
    pub(crate) ai_protocol: String,
    pub(crate) ai_base_url: TextEdit,
    pub(crate) ai_model: TextEdit,
    pub(crate) ai_api_key: TextEdit,
    pub(crate) ai_deepseek_key: TextEdit,
    pub(crate) ai_interval: TextEdit,
    pub(crate) ai_max_tokens: TextEdit,
    pub(crate) ai_timeout: TextEdit,
    pub(crate) ai_auto_whisper: bool,
    pub(crate) ai_key_drafts: HashMap<String, String>,

    // Pet config form
    pub(crate) pet_name: TextEdit,
    pub(crate) pet_id: String,
    pub(crate) pet_size: TextEdit,
    pub(crate) pet_size_percent: TextEdit,
    pub(crate) pet_corner: String,
    pub(crate) pet_margin_x: TextEdit,
    pub(crate) pet_margin_y: TextEdit,
    pub(crate) pet_balance: bool,
    pub(crate) pet_persona: TextEdit,
    pub(crate) pet_display: String,
    pub(crate) pet_whisper: bool,
    pub(crate) pet_work: bool,
    pub(crate) pet_fixed: bool,
    pub(crate) cfg_notifications: bool,
    pub(crate) cfg_notify_focused: bool,
    pub(crate) cfg_click_sound: bool,
    pub(crate) cfg_name_tooltip: bool,
    pub(crate) cfg_auto_silent: bool,
    pub(crate) cfg_whisper_image: bool,
    pub(crate) cfg_chat_image: bool,
    pub(crate) cfg_chat_anim: bool,
    pub(crate) cfg_tray: bool,
    pub(crate) cfg_confine: bool,
    pub(crate) cfg_voice_enabled: bool,
    pub(crate) cfg_voice_name: TextEdit,
    pub(crate) cfg_voice_volume: TextEdit,
    pub(crate) cfg_voice_whisper: bool,
    pub(crate) cfg_voice_todo: bool,
    pub(crate) cfg_voice_notify: bool,
    pub(crate) cfg_speech_provider: TextEdit,
    pub(crate) cfg_balance_provider: TextEdit,
    pub(crate) cfg_env_city: TextEdit,
    pub(crate) cfg_font_family: String,
    pub(crate) cfg_font_size: TextEdit,
    pub(crate) cfg_font_follow: bool,
    pub(crate) cfg_note_scale: String,
    pub(crate) cfg_gravity: TextEdit,
    pub(crate) cfg_restitution: TextEdit,
    pub(crate) cfg_friction: TextEdit,
    pub(crate) cfg_throw_power: TextEdit,
    pub(crate) cfg_ceiling: bool,
    pub(crate) cfg_collide: bool,
    pub(crate) cfg_spring: bool,
    pub(crate) cfg_tilt: bool,
    pub(crate) cfg_w_idle: TextEdit,
    pub(crate) cfg_w_turn: TextEdit,
    pub(crate) cfg_w_move: TextEdit,
    pub(crate) cfg_chat_rounds: TextEdit,
    pub(crate) cfg_chat_image_limit: TextEdit,
    pub(crate) cfg_memory_provider: String,
    pub(crate) cfg_pc_endpoint: TextEdit,
    pub(crate) cfg_pc_token: TextEdit,
    pub(crate) cfg_pc_optimize: bool,
    pub(crate) cfg_paths: Vec<(String, String)>,
    pub(crate) ai_models: Vec<(String, String)>,
    pub(crate) ai_balance_status: String,
}

impl PetState {
    pub(crate) fn new(
        bridge: Arc<Bridge>,
        live: bool,
        app: AppHandle<PetState>,
        windows: PetWindows,
        config_value: Value,
        ai_value: Value,
        assets_dir: PathBuf,
    ) -> Self {
        let config = PetConfig::from_value(&config_value);
        let ai = AiData::from_value(&ai_value);
        let cw = if config.size.is_finite() && config.size >= 1.0 {
            config.size
        } else {
            DEFAULT_PET_SIZE
        };
        let ch = cw * 9.0 / 16.0;
        let sound_path = assets_dir
            .parent()
            .map(|p| p.join("sound").join("click-duck.wav"));
        let mut state = Self {
            bridge,
            live,
            app,
            assets_dir,
            cache: None,
            pet_image: None,
            anim_name: String::new(),
            anim_one_shot: false,
            anim_until: None,
            anim_started: Instant::now(),
            anim_from_url: false,
            anim_remote_loaded: false,
            pending_anim: None,
            pending_squash: false,
            squash_start: None,
            squash_depth: 0.55,
            throw_floor_prev: false,
            playback_id: None,
            playback_reported_playing: false,
            pos_tween: None,
            locked: false,
            lock_expires_at: 0.0,
            applied_size: (cw, ch),
            sound_path,
            last_click_sound: None,
            last_press_at: None,
            just_dragged_until: None,
            ai_mode: ai.mode.clone(),
            ai_service: ai.service.clone(),
            ai_protocol: ai.protocol.clone(),
            ai_base_url: TextEdit::new(ai.base_url.clone()),
            ai_model: TextEdit::new(ai.model.clone()),
            ai_api_key: TextEdit::new(""),
            ai_deepseek_key: TextEdit::new(""),
            ai_interval: TextEdit::new(format!("{:.0}", ai.whisper_interval_sec)),
            ai_max_tokens: TextEdit::new(format!("{:.0}", ai.max_tokens)),
            ai_timeout: TextEdit::new(format!("{:.0}", ai.timeout_ms)),
            ai_auto_whisper: ai.automatic_whispers,
            ai_key_drafts: HashMap::new(),
            config,
            ai,
            window: None,
            bubble_window: Some(windows.bubble),
            settings_window: Some(windows.settings),
            panel_window: Some(windows.panel),
            scale: 1.0,
            win_pos: (0, 0),
            desk: Desk::fallback(),
            custom_center: None,
            drag: None,
            flying: false,
            throw_pos: (0.0, 0.0),
            throw_lock_screen: None,
            velocity: (0.0, 0.0),
            last_tick: Instant::now(),
            hover: Arc::new(Mutex::new(HoverShared::default())),
            pointer_sub: None,
            bubble_text: String::new(),
            bubble_until: None,
            bubble_image: None,
            bubble_seq: 0,
            sleeping: false,
            sleep_loop_name: String::new(),
            sleep_end_name: String::new(),
            sleep_pending_loop: None,
            state_ready: false,
            counters: HashMap::new(),
            tray: None,
            settings_page: "ai-source".into(),
            settings_status: String::new(),
            ai_test_status: String::new(),
            panel: PanelWindow {
                kind: String::new(),
                log: String::new(),
                status: String::new(),
                input: TextEdit::new(""),
            },
            pet_name: TextEdit::new(""),
            pet_id: String::new(),
            pet_size: TextEdit::new(""),
            pet_size_percent: TextEdit::new(""),
            pet_corner: "top-right".into(),
            pet_margin_x: TextEdit::new("24"),
            pet_margin_y: TextEdit::new("100"),
            pet_balance: true,
            pet_persona: TextEdit::new(""),
            pet_display: String::new(),
            pet_whisper: true,
            pet_work: true,
            pet_fixed: false,
            cfg_notifications: true,
            cfg_notify_focused: false,
            cfg_click_sound: true,
            cfg_name_tooltip: true,
            cfg_auto_silent: false,
            cfg_whisper_image: true,
            cfg_chat_image: true,
            cfg_chat_anim: true,
            cfg_tray: true,
            cfg_confine: false,
            cfg_voice_enabled: false,
            cfg_voice_name: TextEdit::new("edge/zh-CN-XiaoyiNeural"),
            cfg_voice_volume: TextEdit::new("1"),
            cfg_voice_whisper: true,
            cfg_voice_todo: true,
            cfg_voice_notify: false,
            cfg_speech_provider: TextEdit::new(""),
            cfg_balance_provider: TextEdit::new(""),
            cfg_env_city: TextEdit::new(""),
            cfg_font_family: "candy".into(),
            cfg_font_size: TextEdit::new("21"),
            cfg_font_follow: true,
            cfg_note_scale: "1".into(),
            cfg_gravity: TextEdit::new("1400"),
            cfg_restitution: TextEdit::new("0.78"),
            cfg_friction: TextEdit::new("2.5"),
            cfg_throw_power: TextEdit::new("1"),
            cfg_ceiling: true,
            cfg_collide: true,
            cfg_spring: true,
            cfg_tilt: true,
            cfg_w_idle: TextEdit::new("10"),
            cfg_w_turn: TextEdit::new("5"),
            cfg_w_move: TextEdit::new("5"),
            cfg_chat_rounds: TextEdit::new("0"),
            cfg_chat_image_limit: TextEdit::new("0"),
            cfg_memory_provider: "native".into(),
            cfg_pc_endpoint: TextEdit::new(""),
            cfg_pc_token: TextEdit::new(""),
            cfg_pc_optimize: false,
            cfg_paths: Vec::new(),
            ai_models: Vec::new(),
            ai_balance_status: String::new(),
        };
        state.load_ai_form_from_data();
        state.load_pet_form_from_config();
        state
    }

    pub(crate) fn load_ai_form_from_data(&mut self) {
        let ai = self.ai.clone();
        let profile = ai
            .profiles
            .iter()
            .find(|(id, _)| id == &ai.service)
            .map(|(_, p)| p.clone())
            .unwrap_or_default();
        self.ai_mode = ai.mode.clone();
        self.ai_service = ai.service.clone();
        self.ai_protocol = profile.protocol.clone();
        self.ai_base_url = TextEdit::new(profile.base_url.clone());
        self.ai_model = TextEdit::new(profile.model.clone());
        self.ai_api_key = TextEdit::new("");
        self.ai_deepseek_key = TextEdit::new("");
        self.ai_interval = TextEdit::new(format!("{:.0}", ai.whisper_interval_sec));
        self.ai_max_tokens = TextEdit::new(format!("{:.0}", ai.max_tokens));
        self.ai_timeout = TextEdit::new(format!("{:.0}", ai.timeout_ms));
        self.ai_auto_whisper = ai.automatic_whispers;
        self.ai_key_drafts.clear();
    }

    pub(crate) fn load_pet_form_from_config(&mut self) {
        let c = &self.config;
        let main = &c.main_raw;
        self.pet_name = TextEdit::new(c.name.clone());
        self.pet_id = c.pet_id.clone();
        self.pet_size = TextEdit::new(format!("{:.0}", c.size));
        self.pet_corner = c.corner.clone();
        self.pet_margin_x = TextEdit::new(format!("{:.0}", c.margin_x));
        self.pet_margin_y = TextEdit::new(format!("{:.0}", c.margin_y));
        self.pet_display = c.display.clone();
        self.pet_whisper = c.whisper_enabled;
        self.pet_work = c.work_enabled;
        self.pet_fixed = c.fixed_enabled;
        let pet = main
            .get("pets")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .cloned()
            .unwrap_or(Value::Null);
        self.pet_balance = get_bool(&pet, "balanceEnabled", true);
        self.pet_size_percent = TextEdit::new(
            get_f64(&pet, "sizePercent")
                .map(|v| format!("{v}"))
                .unwrap_or_default(),
        );
        self.pet_persona = TextEdit::new(get_str(&pet, "whisperPrompt").unwrap_or_default());
        self.cfg_notifications = c.notifications;
        self.cfg_notify_focused = get_bool(main, "notifyWhenFocused", false);
        self.cfg_click_sound = c.click_sound;
        self.cfg_name_tooltip = c.name_tooltip;
        self.cfg_auto_silent = get_bool(main, "automationSilent", false);
        self.cfg_whisper_image = c.whisper_image;
        self.cfg_chat_image = c.chat_image;
        self.cfg_chat_anim = c.chat_anim;
        self.cfg_tray = c.tray;
        self.cfg_confine = c.confine;
        self.cfg_voice_enabled = get_bool(main, "voiceEnabled", false);
        self.cfg_voice_name = TextEdit::new(
            get_str(main, "voiceName").unwrap_or_else(|| "edge/zh-CN-XiaoyiNeural".into()),
        );
        self.cfg_voice_volume =
            TextEdit::new(format!("{}", get_f64(main, "voiceVolume").unwrap_or(1.0)));
        self.cfg_voice_whisper = get_bool(main, "voiceWhisperEnabled", true);
        self.cfg_voice_todo = get_bool(main, "voiceTodoEnabled", true);
        self.cfg_voice_notify = get_bool(main, "voiceNotifyEnabled", false);
        self.cfg_speech_provider =
            TextEdit::new(get_str(main, "speechProvider").unwrap_or_default());
        self.cfg_balance_provider =
            TextEdit::new(get_str(main, "balanceProvider").unwrap_or_default());
        self.cfg_env_city = TextEdit::new(get_str(main, "environmentCity").unwrap_or_default());
        self.cfg_font_family = c.font_family.clone();
        self.cfg_font_size = TextEdit::new(format!("{:.0}", c.font_size));
        self.cfg_font_follow = c.font_follow;
        let note_scale = get_f64(main, "notePanelScale")
            .filter(|v| *v > 0.0)
            .unwrap_or(1.0);
        self.cfg_note_scale = if (note_scale - 0.85).abs() < 0.01 {
            "0.85".into()
        } else if (note_scale - 1.25).abs() < 0.01 {
            "1.25".into()
        } else {
            "1".into()
        };
        let physics = c.physics.clone();
        self.cfg_gravity = TextEdit::new(format!(
            "{}",
            get_f64(&physics, "gravity").unwrap_or(1400.0)
        ));
        self.cfg_restitution = TextEdit::new(format!(
            "{}",
            get_f64(&physics, "restitution").unwrap_or(0.78)
        ));
        self.cfg_friction = TextEdit::new(format!(
            "{}",
            get_f64(&physics, "groundFriction").unwrap_or(2.5)
        ));
        self.cfg_throw_power = TextEdit::new(format!(
            "{}",
            get_f64(&physics, "throwPower").unwrap_or(1.0)
        ));
        self.cfg_ceiling = get_bool(&physics, "ceilingBounce", true);
        self.cfg_collide = get_bool(&physics, "petCollision", true);
        self.cfg_spring = get_bool(&physics, "dragSpring", true);
        self.cfg_tilt = get_bool(&physics, "flightTilt", true);
        let weights = main.get("animationWeights").cloned().unwrap_or(Value::Null);
        self.cfg_w_idle = TextEdit::new(format!("{}", get_f64(&weights, "idle").unwrap_or(10.0)));
        self.cfg_w_turn = TextEdit::new(format!("{}", get_f64(&weights, "turn").unwrap_or(5.0)));
        self.cfg_w_move = TextEdit::new(format!("{}", get_f64(&weights, "move").unwrap_or(5.0)));
        self.cfg_chat_rounds = TextEdit::new(format!(
            "{}",
            get_f64(main, "chatMemoryRounds").unwrap_or(0.0)
        ));
        self.cfg_chat_image_limit = TextEdit::new(format!(
            "{}",
            get_f64(main, "chatImageLimit").unwrap_or(0.0)
        ));
        let memory = main.get("memory").cloned().unwrap_or(Value::Null);
        self.cfg_memory_provider = get_str(&memory, "provider").unwrap_or_else(|| "native".into());
        let pc = memory.get("powercontext").cloned().unwrap_or(Value::Null);
        self.cfg_pc_endpoint = TextEdit::new(get_str(&pc, "endpoint").unwrap_or_default());
        self.cfg_pc_token = TextEdit::new(get_str(&pc, "token").unwrap_or_default());
        self.cfg_pc_optimize = get_bool(&pc, "optimizeQuery", false);
    }
}
