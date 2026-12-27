use crate::prelude::*;
use crate::state::*;
use crate::ui::widgets::*;

pub(super) fn page_pet(s: &PetState, t: &tok::Theme, accent: Color, mut body: El) -> El {
    let mut display_row = row().key("pet-display").gap(8.0);
    for (id, label) in [
        ("web", "仅浏览器"),
        ("desktop", "仅桌面"),
        ("both", "两者都显示"),
        ("none", "都不显示"),
    ] {
        let val = id.to_string();
        display_row = display_row.child(chip(
            format!("disp-{id}"),
            label.to_string(),
            s.pet_display == id,
            t,
            accent,
            move |s: &mut PetState| s.pet_display = val.clone(),
        ));
    }
    let mut corner_row = row().key("pet-corner").gap(8.0);
    for (id, label) in [
        ("top-left", "左上"),
        ("top-right", "右上"),
        ("bottom-left", "左下"),
        ("bottom-right", "右下"),
    ] {
        let val = id.to_string();
        corner_row = corner_row.child(chip(
            format!("corner-{id}"),
            label.to_string(),
            s.pet_corner == id,
            t,
            accent,
            move |s: &mut PetState| s.pet_corner = val.clone(),
        ));
    }
    body = body
        .child(section_card(
            "pet-card",
            "宠物",
            "画框大小与显示位置保存后桌面窗口会自动重启生效。",
            t,
            vec![
                row()
                    .key("pet-name-row")
                    .gap(12.0)
                    .w_full()
                    .items_start()
                    .child(input_row(
                        "显示名",
                        "pet-name",
                        &s.pet_name,
                        |s| &mut s.pet_name,
                        t,
                        "",
                    ))
                    .child(input_row(
                        "画框大小（px）",
                        "pet-size",
                        &s.pet_size,
                        |s| &mut s.pet_size,
                        t,
                        "基准宽度，高度按 9:16 比例",
                    ))
                    .child(input_row(
                        "占屏宽度（%）",
                        "pet-size-percent",
                        &s.pet_size_percent,
                        |s| &mut s.pet_size_percent,
                        t,
                        "留空表示按 px 显示",
                    )),
                row()
                    .key("pet-margin-row")
                    .gap(12.0)
                    .w_full()
                    .items_start()
                    .child(readonly_field(
                        "标识（id）",
                        "pet-id",
                        s.pet_id.clone(),
                        t,
                        "创建后不可修改",
                    ))
                    .child(input_row(
                        "水平边距（px）",
                        "pet-margin-x",
                        &s.pet_margin_x,
                        |s| &mut s.pet_margin_x,
                        t,
                        "距停靠角落的水平偏移",
                    ))
                    .child(input_row(
                        "垂直边距（px）",
                        "pet-margin-y",
                        &s.pet_margin_y,
                        |s| &mut s.pet_margin_y,
                        t,
                        "距停靠角落的垂直偏移",
                    )),
                choice_group("显示位置", display_row, t),
                choice_group("停靠角落", corner_row, t),
            ],
        ))
        .child(section_card(
            "pet-toggles-card",
            "桌宠开关",
            "只影响这一只桌宠。",
            t,
            vec![
                row()
                    .key("pet-toggle-row")
                    .gap(12.0)
                    .w_full()
                    .items_start()
                    .child(
                        col()
                            .key("pet-toggle-col1")
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(toggle_row(
                                "pet-balance",
                                "余额功能",
                                s.pet_balance,
                                |s| s.pet_balance = !s.pet_balance,
                                t,
                                accent,
                            ))
                            .child(toggle_row(
                                "pet-work",
                                "工作状态联动",
                                s.pet_work,
                                |s| s.pet_work = !s.pet_work,
                                t,
                                accent,
                            )),
                    )
                    .child(
                        col()
                            .key("pet-toggle-col2")
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(toggle_row(
                                "pet-whisper",
                                "碎碎念",
                                s.pet_whisper,
                                |s| s.pet_whisper = !s.pet_whisper,
                                t,
                                accent,
                            ))
                            .child(toggle_row(
                                "pet-fixed",
                                "固定不动",
                                s.pet_fixed,
                                |s| s.pet_fixed = !s.pet_fixed,
                                t,
                                accent,
                            )),
                    ),
            ],
        ));
    body
}

pub(super) fn page_pet_behavior(s: &PetState, t: &tok::Theme, accent: Color, mut body: El) -> El {
    body = body
        .child(section_card(
            "behavior-notify",
            "通知与交互",
            "控制系统通知、声音与鼠标交互反馈。",
            t,
            vec![
                row()
                    .key("behavior-row1")
                    .gap(12.0)
                    .w_full()
                    .items_start()
                    .child(
                        col()
                            .key("behavior-col1")
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(toggle_row(
                                "cfg-notify",
                                "系统通知",
                                s.cfg_notifications,
                                |s| s.cfg_notifications = !s.cfg_notifications,
                                t,
                                accent,
                            ))
                            .child(toggle_row(
                                "cfg-notify-focused",
                                "前台聚焦时也提醒",
                                s.cfg_notify_focused,
                                |s| s.cfg_notify_focused = !s.cfg_notify_focused,
                                t,
                                accent,
                            )),
                    )
                    .child(
                        col()
                            .key("behavior-col2")
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(toggle_row(
                                "cfg-click",
                                "点击音效",
                                s.cfg_click_sound,
                                |s| s.cfg_click_sound = !s.cfg_click_sound,
                                t,
                                accent,
                            ))
                            .child(toggle_row(
                                "cfg-name-tip",
                                "悬浮显示名字",
                                s.cfg_name_tooltip,
                                |s| s.cfg_name_tooltip = !s.cfg_name_tooltip,
                                t,
                                accent,
                            )),
                    ),
            ],
        ))
        .child(section_card(
            "behavior-content",
            "内容与气泡",
            "碎碎念、对话与配图相关开关。",
            t,
            vec![
                row()
                    .key("behavior-row2")
                    .gap(12.0)
                    .w_full()
                    .items_start()
                    .child(
                        col()
                            .key("behavior-col3")
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(toggle_row(
                                "cfg-whisper-img",
                                "碎碎念配图",
                                s.cfg_whisper_image,
                                |s| s.cfg_whisper_image = !s.cfg_whisper_image,
                                t,
                                accent,
                            ))
                            .child(toggle_row(
                                "cfg-chat-img",
                                "对话配图",
                                s.cfg_chat_image,
                                |s| s.cfg_chat_image = !s.cfg_chat_image,
                                t,
                                accent,
                            )),
                    )
                    .child(
                        col()
                            .key("behavior-col4")
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(toggle_row(
                                "cfg-chat-anim",
                                "对话动作联动",
                                s.cfg_chat_anim,
                                |s| s.cfg_chat_anim = !s.cfg_chat_anim,
                                t,
                                accent,
                            )),
                    ),
            ],
        ))
        .child(section_card(
            "behavior-desktop",
            "桌面行为",
            "窗口边界与系统托盘。",
            t,
            vec![
                toggle_row(
                    "cfg-confine",
                    "锁定在当前屏幕",
                    s.cfg_confine,
                    |s| s.cfg_confine = !s.cfg_confine,
                    t,
                    accent,
                ),
                toggle_row(
                    "cfg-tray",
                    "系统托盘图标（重启生效）",
                    s.cfg_tray,
                    |s| s.cfg_tray = !s.cfg_tray,
                    t,
                    accent,
                ),
            ],
        ));
    body
}

pub(super) fn page_pet_appearance(s: &PetState, t: &tok::Theme, accent: Color, mut body: El) -> El {
    let families = [
        ("candy", "软糖体"),
        ("yahei", "微软雅黑"),
        ("youyuan", "幼圆"),
        ("kaiti", "楷体"),
        ("simsun", "宋体"),
        ("comic", "Comic Sans"),
        ("system", "系统默认"),
    ];
    let mut font_row = row().key("pet-font").gap(8.0);
    for (id, label) in families {
        let val = id.to_string();
        font_row = font_row.child(chip(
            format!("font-{id}"),
            label.to_string(),
            s.cfg_font_family == id,
            t,
            accent,
            move |s: &mut PetState| s.cfg_font_family = val.clone(),
        ));
    }
    let mut note_row = row().key("note-scale").gap(8.0);
    for (id, label) in [("0.85", "紧凑"), ("1", "标准"), ("1.25", "宽松")] {
        let val = id.to_string();
        note_row = note_row.child(chip(
            format!("note-scale-{id}"),
            label.to_string(),
            s.cfg_note_scale == id,
            t,
            accent,
            move |s: &mut PetState| s.cfg_note_scale = val.clone(),
        ));
    }
    body = body
        .child(section_card(
            "pet-font-card",
            "字体",
            "气泡、面板与文字动画使用的字体族和字号。",
            t,
            vec![
                choice_group("字体族", font_row, t),
                row()
                    .key("font-size-row")
                    .gap(12.0)
                    .w_full()
                    .items_start()
                    .child(input_row(
                        "字号（px）",
                        "font-size",
                        &s.cfg_font_size,
                        |s| &mut s.cfg_font_size,
                        t,
                        "建议 14–32",
                    )),
                toggle_row(
                    "font-follow",
                    "字号随宠物大小缩放",
                    s.cfg_font_follow,
                    |s| s.cfg_font_follow = !s.cfg_font_follow,
                    t,
                    accent,
                ),
            ],
        ))
        .child(section_card(
            "note-card",
            "笔记面板",
            "笔记面板的显示密度。",
            t,
            vec![choice_group("笔记面板大小", note_row, t)],
        ));
    body
}
