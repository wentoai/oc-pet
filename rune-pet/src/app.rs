use crate::bridge::Bridge;
use crate::config::*;
use crate::constants::*;
use crate::prelude::*;
use crate::runtime::*;
use crate::state::*;
use crate::tray::{tray_icon, tray_menu};
use crate::ui::bubble::bubble_view;
use crate::ui::panel::panel_view;
use crate::ui::pet::pet_view;
use crate::ui::settings::settings_view;

pub(crate) fn run() {
    let live = std::env::var("DSH_PET_BRIDGE")
        .map(|v| v == "1")
        .unwrap_or(false);
    let bridge = Bridge::connect();
    let assets_dir = std::env::var("OC_PET_RUNE_ASSETS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("assets/rune-anim"));

    let (config_value, ai_value) = if live {
        let cfg = bridge
            .get(&format!("{ROUTE}/config"))
            .ok()
            .and_then(|r| r.body)
            .unwrap_or(Value::Null);
        let ai = bridge
            .get(&format!("{ROUTE}/ai/settings"))
            .ok()
            .and_then(|r| r.body)
            .map(|body| body.get("settings").cloned().unwrap_or(body))
            .unwrap_or(Value::Null);
        (cfg, ai)
    } else {
        let demo_cfg = json!({
            "main": {
                "pets": [{
                    "id": "main", "name": "大肥鱼", "size": 462, "display": "both",
                    "position": { "corner": "top-right", "marginX": 60, "marginY": 120 },
                    "whisperEnabled": true, "workStatusEnabled": true, "fixedEnabled": false
                }],
                "animations": {
                    "idle": ["待机呼吸休闲"],
                    "drag": ["被鼠标拖拽悬空反馈"],
                    "clicks": ["点击回应-开心跃动", "点击回应-元气挥手"],
                    "events": {
                        "whisper": ["碎碎念-擦桌碎碎念", "碎碎念-发呆碎碎念"],
                        "balance": ["余额-钱袋满盈"]
                    },
                    "sleep": { "start": ["睡觉-开始"], "loop": ["睡觉-循环"], "end": ["睡觉-起来"] },
                    "categories": [ { "actions": ["悠闲哼歌", "超大伸懒腰", "原地小憩沉眠", "东张西望"] } ]
                },
                "physics": { "gravity": 1400, "restitution": 0.78 },
                "font": { "family": "candy", "size": 21, "followPet": true }
            }
        });
        (demo_cfg, Value::Null)
    };

    // 原生系统通知身份（Windows AppUserModelID + 图标；失败不影响桌宠本体）
    let icon_path = std::env::var("OC_PET_RUNE_ICON")
        .ok()
        .map(PathBuf::from)
        .or_else(|| {
            assets_dir
                .parent()
                .map(|p| p.join("logo.png"))
                .filter(|p| p.exists())
        });
    let mut identity = rune_notify::Identity::new("com.opencode.ocpet", "oc-pet");
    if let Some(icon) = icon_path {
        identity = identity.icon(icon);
    }
    if let Err(e) = rune_notify::register(&identity) {
        eprintln!("[rune-pet] notification identity unavailable: {e}");
    }

    let initial_cfg = PetConfig::from_value(&config_value);
    let initial_pet_w = if initial_cfg.size.is_finite() && initial_cfg.size >= 1.0 {
        initial_cfg.size.min(4000.0)
    } else {
        DEFAULT_PET_SIZE
    };
    let initial_pet_size = (initial_pet_w, initial_pet_w * 9.0 / 16.0);
    // 先隐藏建窗，等 on_ready 里按主屏角落摆好位再 show：
    // 建窗时 displays() 尚未就绪（Rune 在首个窗口出现前只有空列表），Win32 会先按 CW_USEDEFAULT
    // 放在屏幕中央，可见后就会「露一下再飞到角落」。隐藏到定位完成再显示，首帧即角落。
    let pet_options = WindowOptions::default()
        .transparent(true)
        .borderless(true)
        .click_through(false)
        .always_on_top(true)
        .resizable(false)
        .visible(false)
        .min_size((1.0, 1.0))
        .max_size((4000.0, 2250.0))
        .windows(|w| {
            w.no_activate(true)
                .tool_window(true)
                .skip_taskbar(true)
                .undecorated_shadow(false)
        });
    let mut app = App::new(AppSpec {
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new("rune-pet", initial_pet_size, || unreachable!(), pet_view)
    })
    .keep_running()
    .window_options(pet_options);

    let bubble_spec =
        SharedWindowSpec::new("bubble", "oc-pet-bubble", (BUBBLE_W, BUBBLE_H), bubble_view)
            .keep_running()
            .min_size((BUBBLE_W, BUBBLE_H))
            .options(
                WindowOptions::default()
                    .visible(false)
                    .transparent(true)
                    .borderless(true)
                    .click_through(true)
                    .always_on_top(true)
                    .resizable(false)
                    .min_size((BUBBLE_W, BUBBLE_H))
                    .max_size((BUBBLE_W, BUBBLE_H))
                    .windows(|w| {
                        w.no_activate(true)
                            .tool_window(true)
                            .skip_taskbar(true)
                            .undecorated_shadow(false)
                    }),
            );
    let bubble_handle = app.shared_window(bubble_spec);

    // 设置窗与面板窗都去掉原生标题栏：自绘标题栏（可拖动 + 自绘最小化/关闭），固定尺寸更规整
    let settings_spec = SharedWindowSpec::new(
        "settings",
        "桌宠设置",
        (SETTINGS_W, SETTINGS_H),
        settings_view,
    )
    .keep_running()
    .min_size((SETTINGS_W, SETTINGS_H))
    .options(
        WindowOptions::default()
            .visible(false)
            .borderless(true)
            .resizable(false)
            .min_size((SETTINGS_W, SETTINGS_H))
            .max_size((SETTINGS_W, SETTINGS_H))
            .windows(|w| w.undecorated_shadow(true)),
    );
    let settings_handle = app.shared_window(settings_spec);

    let panel_spec = SharedWindowSpec::new("panel", "桌宠面板", (PANEL_W, PANEL_H), panel_view)
        .keep_running()
        .min_size((PANEL_W, PANEL_H))
        .options(
            WindowOptions::default()
                .visible(false)
                .borderless(true)
                .resizable(false)
                .min_size((PANEL_W, PANEL_H))
                .max_size((PANEL_W, PANEL_H))
                .windows(|w| w.undecorated_shadow(true)),
        );
    let panel_handle = app.shared_window(panel_spec);

    let app_handle = app.handle();
    let quit_handle = app_handle.clone();
    bridge.set_quit_handler(move || quit_handle.quit());
    let win_handle = app_handle.clone();
    let init_handle = app_handle.clone();
    let ready_handle = app_handle.clone();
    let displays_handle = app_handle.clone();
    let ready_bridge = Arc::clone(&bridge);

    app = app
        .on_displays(move |_event, _displays| {
            displays_handle.update(|s: &mut PetState, tx| {
                s.on_displays_changed();
                tx.instant();
            });
        })
        .on_window(move |window: &WindowHandle| {
            let w = window.clone();
            win_handle.update(move |s: &mut PetState, _| {
                s.window = Some(w.clone());
            });
        })
        .on_ready(move |window: &WindowHandle| {
            let w = window.clone();
            let h = ready_handle.clone();
            h.update(move |s: &mut PetState, _| {
                s.window = Some(w.clone());
                s.init_geometry();
                // 摆好初始位置后再显示，避免在系统默认位置闪现
                if let Some(win) = &s.window {
                    win.show();
                }
            });
            if live {
                let poll_handle = ready_handle.clone();
                let poll_bridge = Arc::clone(&ready_bridge);
                std::thread::Builder::new()
                    .name("oc-pet-state-poll".into())
                    .spawn(move || state_poll_loop(poll_bridge, poll_handle))
                    .ok();
            }
            // Tray
            let tray_slot = ready_handle.clone();
            let tray_app = ready_handle.clone();
            let shown = Arc::new(AtomicBool::new(true));
            let shown_cb = Arc::clone(&shown);
            let spec = TraySpec::new("oc.pet.rune", "Rune 桌宠", tray_icon())
                .tooltip("桌宠")
                .menu(tray_menu(true));
            match Tray::new(spec, move |event| {
                if let TrayEvent::Menu(id) = event {
                    match id.as_str() {
                        "show" => {
                            let flag = Arc::clone(&shown_cb);
                            tray_app.update(move |s: &mut PetState, _| {
                                let next = !flag.fetch_xor(true, Ordering::Relaxed);
                                if let Some(w) = &s.window {
                                    if next {
                                        w.show();
                                    } else {
                                        w.hide();
                                    }
                                }
                            });
                        }
                        "settings" => tray_app.update(|s: &mut PetState, _| s.open_settings()),
                        "home" => tray_app.update(|s: &mut PetState, _| s.action_home()),
                        "quit" => tray_app.quit(),
                        _ => {}
                    }
                }
            }) {
                Ok(tray) => {
                    tray_slot.update(move |s: &mut PetState, _| s.tray = Some(tray));
                }
                Err(e) => eprintln!("[rune-pet] tray unavailable: {e}"),
            }
        })
        .init(move || {
            PetState::new(
                bridge,
                live,
                init_handle,
                PetWindows {
                    bubble: bubble_handle,
                    settings: settings_handle,
                    panel: panel_handle,
                },
                config_value,
                ai_value,
                assets_dir,
            )
        });

    app.run();
    let _ = OverlayPlacement::AtPointer { offset: (0.0, 0.0) };
    let _ = ColorScheme::System;
    let _ = PointerButton::Primary;
    let _ = CloseResponse::Close;
}
