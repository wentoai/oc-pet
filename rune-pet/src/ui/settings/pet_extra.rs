use crate::prelude::*;
use crate::state::*;
use crate::ui::widgets::*;

pub(super) fn page_pet_context(s: &PetState, t: &tok::Theme, _accent: Color, mut body: El) -> El {
    let persona = textarea_row(
        "这只的人设（可选）",
        "pet-persona",
        &s.pet_persona,
        |s| &mut s.pet_persona,
        t,
        "留空 = 跟随所属条目的人设；发给模型的 system 还会自动追加名字与时间背景。",
        112.0,
    );
    body = body
        .child(section_card(
            "cfg-context-card",
            "对话上下文",
            "控制桌宠与用户对话时携带的历史与配图。",
            t,
            vec![
                row()
                    .key("cfg-context-row")
                    .gap(12.0)
                    .w_full()
                    .items_start()
                    .child(input_row(
                        "对话记忆轮数",
                        "cfg-chat-rounds",
                        &s.cfg_chat_rounds,
                        |s| &mut s.cfg_chat_rounds,
                        t,
                        "0 表示不带历史",
                    ))
                    .child(input_row(
                        "配图张数上限",
                        "cfg-chat-image-limit",
                        &s.cfg_chat_image_limit,
                        |s| &mut s.cfg_chat_image_limit,
                        t,
                        "0 表示不限制",
                    )),
            ],
        ))
        .child(section_card(
            "cfg-persona-card",
            "人设",
            "只影响这只桌宠的说话风格。",
            t,
            vec![persona],
        ));
    body
}

pub(super) fn page_pet_env(s: &PetState, t: &tok::Theme, _accent: Color, mut body: El) -> El {
    body = body.child(section_card(
        "cfg-env-card",
        "余额与环境",
        "余额服务商留空时跟随当前对话服务商；城市留空时按出口 IP 自动定位。",
        t,
        vec![
            row()
                .key("cfg-env-row")
                .gap(12.0)
                .w_full()
                .items_start()
                .child(input_row(
                    "余额服务商",
                    "cfg-balance-provider",
                    &s.cfg_balance_provider,
                    |s| &mut s.cfg_balance_provider,
                    t,
                    "留空 = 跟随当前对话服务商",
                ))
                .child(input_row(
                    "天气城市",
                    "cfg-env-city",
                    &s.cfg_env_city,
                    |s| &mut s.cfg_env_city,
                    t,
                    "填了城市名就按它查天气",
                )),
        ],
    ));
    body
}

pub(super) fn page_pet_advanced(s: &PetState, t: &tok::Theme, accent: Color, mut body: El) -> El {
    let mut advanced_children: Vec<El> = Vec::new();
    if s.cfg_paths.is_empty() {
        advanced_children.push(
            text("读不到落盘位置信息。")
                .font(type_::LABEL)
                .color(t.text_secondary),
        );
    } else {
        for (label, path) in &s.cfg_paths {
            advanced_children.push(
                row()
                    .key(format!("path-{label}"))
                    .gap(12.0)
                    .w_full()
                    .items_start()
                    .child(
                        text(label.clone())
                            .font(type_::LABEL)
                            .color(t.text_secondary)
                            .w(110.0),
                    )
                    .child(
                        text(path.clone())
                            .font(type_::LABEL)
                            .color(t.text)
                            .grow(1.0)
                            .min_w(0.0),
                    ),
            );
        }
    }
    advanced_children.push(el().key("adv-sep").w_full().h(1.0).fill(t.separator));
    advanced_children.push(
        row()
            .key("cfg-restore-row")
            .w_full()
            .gap(12.0)
            .center_y()
            .child(action_button(
                "cfg-restore",
                "用内置默认覆盖用户配置",
                false,
                |s| s.restore_defaults(),
                t,
                accent,
            ))
            .child(
                text("现有用户配置会被整份替换，此操作不可撤销。")
                    .font(type_::LABEL)
                    .color(t.text_secondary),
            ),
    );
    body = body.child(section_card(
        "cfg-advanced-card",
        "配置文件与数据",
        "所有配置与数据都保存在本机；可在下方路径查看落盘位置。",
        t,
        advanced_children,
    ));
    body
}
