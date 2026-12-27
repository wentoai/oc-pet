use crate::platform;
use crate::prelude::*;
use crate::state::*;
use crate::ui::widgets::*;

mod ai;
mod pet;
mod pet_extra;
mod physics;

pub(crate) fn settings_view(s: &PetState, cx: &mut Cx<PetState>) -> El {
    let dark = cx.system_dark();
    let t = tok::theme(dark);
    let accent = tok::accent(0, dark);
    let panel_bg = mix_color(t.bg, t.card, 0.42);

    let mut page = s.settings_page.as_str();
    if page == "ai-connection" && s.ai_mode != "custom" {
        page = "ai-source";
    }
    if !matches!(
        page,
        "ai-source"
            | "ai-connection"
            | "ai-whisper"
            | "pet"
            | "pet-behavior"
            | "pet-appearance"
            | "pet-physics"
            | "pet-motion"
            | "pet-context"
            | "pet-env"
            | "pet-advanced"
    ) {
        page = "ai-source";
    }

    // 自定义标题栏（无原生 Windows 操作栏）：整条可拖动，右侧自绘最小化 / 关闭按钮
    let titlebar = row()
        .key("settings-titlebar")
        .w_full()
        .h(42.0)
        .px(14.0)
        .gap(8.0)
        .center_y()
        .fill(panel_bg)
        .window_drag()
        .child(
            el().key("titlebar-dot")
                .size(8.0, 8.0)
                .radius(4.0)
                .fill(accent),
        )
        .child(text("桌宠设置").font(type_::BODY).color(t.text_secondary))
        .child(spacer())
        .child(title_button(
            "win-min",
            "—",
            false,
            |s: &mut PetState| {
                if let Some(win) = &s.settings_window {
                    let _ = win.with_raw_handle(|handle| {
                        if let RawWindowHandle::Win32(w32) = handle.as_raw() {
                            platform::minimize_window(w32.hwnd.get());
                        }
                    });
                }
            },
            &t,
        ))
        .child(title_button(
            "win-close",
            "×",
            true,
            |s: &mut PetState| {
                if let Some(w) = &s.settings_window {
                    w.hide();
                }
            },
            &t,
        ));

    // 左侧分组导航
    let mut side = col()
        .key("settings-sidebar")
        .w(196.0)
        .h_full()
        .px(10.0)
        .py(12.0)
        .gap(2.0)
        .fill(panel_bg);
    side = side.child(side_group("nav-group-ai", "AI 设置", &t, accent));
    side = side.child(nav_item(
        "nav-ai-source".into(),
        "模型来源",
        page == "ai-source",
        &t,
        accent,
        "ai-source",
    ));
    if s.ai_mode == "custom" {
        side = side.child(nav_item(
            "nav-ai-conn".into(),
            "模型连接",
            page == "ai-connection",
            &t,
            accent,
            "ai-connection",
        ));
    }
    side = side.child(nav_item(
        "nav-ai-whisper".into(),
        "碎碎念与生成",
        page == "ai-whisper",
        &t,
        accent,
        "ai-whisper",
    ));
    side = side.child(side_divider("nav-divider", &t));
    side = side.child(side_group("nav-group-pet", "桌宠配置", &t, accent));
    for (id, label) in [
        ("pet", "宠物与位置"),
        ("pet-behavior", "行为与开关"),
        ("pet-appearance", "外观与字体"),
        ("pet-physics", "拖拽与手感"),
        ("pet-motion", "动作频率"),
        ("pet-context", "对话与记忆"),
        ("pet-env", "余额与环境"),
        ("pet-advanced", "高级"),
    ] {
        side = side.child(nav_item(
            format!("nav-{id}"),
            label,
            page == id,
            &t,
            accent,
            id,
        ));
    }

    // 页面标题与本页独立的保存动作
    type SaveFn = fn(&mut PetState);
    let (title, desc, save_label, save_action): (
        &'static str,
        &'static str,
        Option<&'static str>,
        Option<SaveFn>,
    ) = match page {
        "ai-source" => (
            "模型来源",
            "选择桌宠调用模型的方式；默认跟随 OpenCode，自定义服务商配置单独保存。",
            Some("保存模型来源"),
            Some(|s| s.save_ai_mode()),
        ),
        "ai-connection" => (
            "模型连接",
            "自定义服务商、接口协议、模型名称与 API 密钥；密钥只保存在本机，不回显。",
            Some("保存连接设置"),
            Some(|s| s.save_ai_connection()),
        ),
        "ai-whisper" => (
            "碎碎念与生成",
            "自动碎碎念节奏与模型输出参数。",
            Some("保存生成设置"),
            Some(|s| s.save_ai_generation()),
        ),
        "pet" => (
            "宠物与位置",
            "桌宠名称、画框尺寸、显示位置与这只桌宠的开关。",
            Some("保存宠物与位置"),
            Some(|s| s.save_pet_section("pet")),
        ),
        "pet-behavior" => (
            "行为与开关",
            "系统通知、点击音效、气泡配图与桌面行为。",
            Some("保存行为开关"),
            Some(|s| s.save_pet_section("behavior")),
        ),
        "pet-appearance" => (
            "外观与字体",
            "字体族、字号与笔记面板大小。",
            Some("保存外观字体"),
            Some(|s| s.save_pet_section("appearance")),
        ),
        "pet-physics" => (
            "拖拽与手感",
            "重力、弹性、摩擦与拖拽/抛掷手感。",
            Some("保存手感设置"),
            Some(|s| s.save_pet_section("physics")),
        ),
        "pet-motion" => (
            "动作频率",
            "待机、转向、移动三类动作的随机权重。",
            Some("保存动作频率"),
            Some(|s| s.save_pet_section("motion")),
        ),
        "pet-context" => (
            "对话与上下文",
            "对话历史、配图上限与这只宠物的人设。",
            Some("保存对话与上下文"),
            Some(|s| s.save_pet_section("context")),
        ),
        "pet-env" => (
            "余额与环境",
            "余额服务商覆盖与天气城市。",
            Some("保存余额与环境"),
            Some(|s| s.save_pet_section("env")),
        ),
        _ => (
            "高级",
            "配置文件与数据存放位置；恢复默认会整份覆盖用户配置。",
            None,
            None,
        ),
    };
    let mut head_col = col()
        .key("settings-page-title")
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(text(title).font(type_::TITLE).color(t.text))
        .child(text(desc).font(type_::LABEL).color(t.text_secondary).wrap());
    if !s.settings_status.is_empty() {
        let failed = s.settings_status.contains("失败");
        let status_color = if failed {
            Color {
                r: 0.93,
                g: 0.42,
                b: 0.42,
                a: 1.0,
            }
        } else {
            accent
        };
        head_col = head_col.child(
            text(s.settings_status.clone())
                .font(type_::LABEL)
                .color(status_color)
                .wrap(),
        );
    }
    let mut page_header = row()
        .key("settings-page-header")
        .w_full()
        .items_start()
        .gap(12.0)
        .child(head_col);
    if let (Some(save_label), Some(save_action)) = (save_label, save_action) {
        page_header = page_header.child(action_button(
            "settings-save-current",
            save_label,
            true,
            save_action,
            &t,
            accent,
        ));
    }

    let mut body = col().key("settings-page-body").w_full().gap(16.0);

    match page {
        "ai-source" => body = ai::page_ai_source(s, &t, accent, body),
        "ai-connection" => body = ai::page_ai_connection(s, &t, accent, body),
        "ai-whisper" => body = ai::page_ai_whisper(s, &t, accent, body),
        "pet" => body = pet::page_pet(s, &t, accent, body),
        "pet-behavior" => body = pet::page_pet_behavior(s, &t, accent, body),
        "pet-appearance" => body = pet::page_pet_appearance(s, &t, accent, body),
        "pet-physics" => body = physics::page_pet_physics(s, &t, accent, body),
        "pet-motion" => body = physics::page_pet_motion(s, &t, accent, body),
        "pet-context" => body = pet_extra::page_pet_context(s, &t, accent, body),
        "pet-env" => body = pet_extra::page_pet_env(s, &t, accent, body),
        "pet-advanced" => body = pet_extra::page_pet_advanced(s, &t, accent, body),
        _ => {}
    }

    body = body.child(el().key("settings-body-bottom").h(10.0));

    col()
        .key("settings-root")
        .w_full()
        .h_full()
        .fill(t.bg)
        .child(titlebar)
        .child(
            row()
                .key("settings-main")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(side)
                .child(
                    col()
                        .key("settings-content")
                        .grow(1.0)
                        .min_w(0.0)
                        .h_full()
                        .child(
                            row()
                                .key("settings-content-head")
                                .w_full()
                                .px(24.0)
                                .py(18.0)
                                .child(page_header),
                        )
                        .child(
                            col()
                                .key("settings-scroll")
                                .grow(1.0)
                                .min_h(0.0)
                                .scroll(ScrollSpec::default())
                                .px(24.0)
                                .py(2.0)
                                .child(body),
                        ),
                ),
        )
}
