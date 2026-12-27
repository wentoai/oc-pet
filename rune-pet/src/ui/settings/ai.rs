use crate::config::*;
use crate::prelude::*;
use crate::state::*;
use crate::ui::widgets::*;

pub(super) fn page_ai_source(s: &PetState, t: &tok::Theme, accent: Color, mut body: El) -> El {
    let mut modes = row().key("ai-mode-cards").w_full().gap(12.0).items_start();
    for (id, mtitle, mdesc) in [
        (
            "follow",
            "跟随 OpenCode（推荐）",
            "使用当前会话 / 默认模型与 OpenCode 凭证，无需在本页填写连接信息。",
        ),
        (
            "custom",
            "自定义服务商",
            "使用单独配置的服务商接口、模型与 API 密钥，适合接入第三方中转或本地模型。",
        ),
    ] {
        let active = s.ai_mode == id;
        let id_owned = id.to_string();
        modes = modes.child(
            col()
                .key(format!("mode-card-{id}"))
                .grow(1.0)
                .min_w(0.0)
                .gap(6.0)
                .px(16.0)
                .py(14.0)
                .radius(radius::LG)
                .fill(if active { accent.alpha(0.14) } else { t.card })
                .border(
                    if active { 2.0 } else { 1.0 },
                    if active { accent } else { t.card_border },
                )
                .hover(t.hover)
                .focusable(true)
                .on_press(move |s: &mut PetState| {
                    s.ai_mode = id_owned.clone();
                    if id_owned == "custom" {
                        s.settings_page = "ai-connection".into();
                    } else if id_owned == "follow" {
                        s.settings_page = "ai-source".into();
                    }
                    s.settings_status.clear();
                })
                .child(text(mtitle).font(type_::BODY).color(t.text).wrap())
                .child(
                    text(mdesc)
                        .font(type_::LABEL)
                        .color(t.text_secondary)
                        .wrap(),
                ),
        );
    }
    body = body.child(section_card(
        "ai-source-card",
        "选择方式",
        "切换模型来源后请点击右上角「保存模型来源」；选择自定义会自动进入「模型连接」。",
        t,
        vec![modes],
    ));
    if s.ai_mode == "follow" {
        body = body.child(section_card(
            "ai-follow-note",
            "已跟随 OpenCode",
            "模型选择与凭证全部由 OpenCode 负责，不需要填写服务商地址或密钥；下方连接表单已隐藏。",
            t,
            vec![],
        ));
    } else {
        body = body.child(section_card(
            "ai-custom-hint",
            "自定义服务商已启用",
            "请在左侧「模型连接」中填写服务商、接口地址、模型与 API 密钥，并单独保存。",
            t,
            vec![],
        ));
    }
    body
}

pub(super) fn page_ai_connection(s: &PetState, t: &tok::Theme, accent: Color, mut body: El) -> El {
    let mut service_row = row().key("ai-services").gap(8.0).w_full();
    for svc in &s.ai.services {
        let id = svc.id.clone();
        service_row = service_row.child(chip(
            format!("svc-{}", svc.id),
            svc.label.clone(),
            s.ai_service == svc.id,
            t,
            accent,
            move |s: &mut PetState| {
                if s.ai_service == id {
                    return;
                }
                let old_key_name =
                    s.ai.services
                        .iter()
                        .find(|svc| svc.id == s.ai_service)
                        .map(|svc| svc.key_name.clone())
                        .unwrap_or_else(|| "CUSTOM_API_KEY".into());
                let typed_key = s.ai_api_key.text.trim().to_string();
                if !typed_key.is_empty() {
                    s.ai_key_drafts.insert(old_key_name, typed_key);
                }
                let current_profile = ServiceProfile {
                    protocol: s.ai_protocol.clone(),
                    base_url: s.ai_base_url.text.trim().to_string(),
                    model: s.ai_model.text.trim().to_string(),
                };
                if let Some((_, p)) =
                    s.ai.profiles
                        .iter_mut()
                        .find(|(sid, _)| sid == &s.ai_service)
                {
                    *p = current_profile.clone();
                } else {
                    let old = s.ai_service.clone();
                    s.ai.profiles.push((old, current_profile));
                }
                s.ai_service = id.clone();
                let profile =
                    s.ai.profiles
                        .iter()
                        .find(|(sid, _)| sid == &id)
                        .map(|(_, p)| p.clone())
                        .unwrap_or_default();
                s.ai_protocol = if profile.protocol == "anthropic" {
                    "anthropic".into()
                } else {
                    "openai-compatible".into()
                };
                s.ai_base_url = TextEdit::new(profile.base_url.clone());
                s.ai_model = TextEdit::new(profile.model.clone());
                let new_key_name =
                    s.ai.services
                        .iter()
                        .find(|svc| svc.id == id)
                        .map(|svc| svc.key_name.clone())
                        .unwrap_or_else(|| "CUSTOM_API_KEY".into());
                s.ai_api_key = TextEdit::new(
                    s.ai_key_drafts
                        .get(&new_key_name)
                        .cloned()
                        .unwrap_or_default(),
                );
            },
        ));
    }
    let mut protocol_row = row().key("ai-protocol").gap(8.0);
    for (id, label) in [
        ("openai-compatible", "OpenAI 兼容"),
        ("anthropic", "Anthropic"),
    ] {
        let val = id.to_string();
        protocol_row = protocol_row.child(chip(
            format!("proto-{id}"),
            label.to_string(),
            s.ai_protocol == id,
            t,
            accent,
            move |s: &mut PetState| s.ai_protocol = val.clone(),
        ));
    }
    let key_state = if s.ai.saved_keys.iter().any(|k| {
        s.ai.services
            .iter()
            .find(|svc| svc.id == s.ai_service)
            .map(|svc| k == &svc.key_name)
            .unwrap_or(false)
    }) || s.ai.has_key
    {
        "已保存 · 不回显"
    } else {
        "尚未设置"
    };
    let mut test_row = row()
        .key("ai-test-row")
        .gap(8.0)
        .w_full()
        .center_y()
        .child(action_button(
            "ai-test",
            "测试连接",
            false,
            |s| s.test_ai(),
            t,
            accent,
        ))
        .child(action_button(
            "ai-models",
            "拉取模型",
            false,
            |s| s.discover_ai_models(),
            t,
            accent,
        ))
        .child(action_button(
            "ai-balance",
            "查询余额",
            false,
            |s| s.query_ai_balance(),
            t,
            accent,
        ));
    if !s.ai_test_status.is_empty() {
        test_row = test_row.child(
            text(s.ai_test_status.clone())
                .font(type_::LABEL)
                .color(t.text_secondary)
                .max_w(260.0),
        );
    }
    let mut test_children: Vec<El> = vec![test_row];
    if !s.ai_balance_status.is_empty() {
        test_children.push(
            text(format!("余额：{}", s.ai_balance_status))
                .font(type_::LABEL)
                .color(t.text_secondary),
        );
    }
    if !s.ai_models.is_empty() {
        let total = s.ai_models.len();
        let mut list = col().key("ai-models-list").gap(8.0).w_full().child(
            text(format!("模型列表（{total}）"))
                .font(type_::LABEL)
                .color(t.text_secondary),
        );
        let mut chips = row().key("ai-model-chips").gap(8.0).w_full();
        let mut per_row = 0;
        for (id, name) in s.ai_models.iter().take(24) {
            if per_row >= 5 {
                list = list.child(chips);
                chips = row()
                    .key(format!("ai-model-chips-{per_row}"))
                    .gap(8.0)
                    .w_full();
                per_row = 0;
            }
            let id_owned = id.clone();
            let label = if name == id {
                id.clone()
            } else {
                format!("{name}（{id}）")
            };
            chips = chips.child(chip(
                format!("model-{id}"),
                label,
                s.ai_model.text.trim() == id,
                t,
                accent,
                move |s: &mut PetState| {
                    s.ai_model = TextEdit::new(id_owned.clone());
                    s.ai_test_status = format!("已选择模型：{id_owned}");
                },
            ));
            per_row += 1;
        }
        if per_row > 0 {
            list = list.child(chips);
        }
        if total > 24 {
            list = list.child(
                text(format!(
                    "还有 {} 个模型未显示，可直接手动输入模型名",
                    total - 24
                ))
                .font(type_::LABEL)
                .color(t.text_secondary),
            );
        }
        test_children.push(list);
    }
    body = body
        .child(section_card(
            "ai-connection-form",
            "连接参数",
            "保存后仅更新自定义连接与密钥，不影响其他设置。",
            t,
            vec![
                choice_group("服务商", service_row, t),
                choice_group("接口协议", protocol_row, t),
                row()
                    .key("ai-conn-row1")
                    .gap(12.0)
                    .w_full()
                    .items_start()
                    .child(input_row(
                        "接口地址（Base URL）",
                        "ai-base-url",
                        &s.ai_base_url,
                        |s| &mut s.ai_base_url,
                        t,
                        "支持 HTTP / HTTPS，通常以 /v1 结尾",
                    ))
                    .child(input_row(
                        "模型名称",
                        "ai-model",
                        &s.ai_model,
                        |s| &mut s.ai_model,
                        t,
                        "可手动输入，或点下方「拉取模型」选择",
                    )),
                row()
                    .key("ai-conn-row2")
                    .gap(12.0)
                    .w_full()
                    .items_start()
                    .child(input_row(
                        "API 密钥",
                        "ai-api-key",
                        &s.ai_api_key,
                        |s| &mut s.ai_api_key,
                        t,
                        format!("{} · {key_state}", s.ai.service_label(&s.ai_service)),
                    )),
            ],
        ))
        .child(section_card(
            "ai-connection-test",
            "连接测试与模型",
            "测试与拉取模型使用当前表单中的参数，无需先保存。",
            t,
            test_children,
        ));
    body
}

pub(super) fn page_ai_whisper(s: &PetState, t: &tok::Theme, accent: Color, mut body: El) -> El {
    body = body.child(section_card(
        "ai-whisper-card",
        "自动碎碎念",
        "控制桌宠主动说话的频率与模型输出上限。",
        t,
        vec![
            toggle_row(
                "ai-auto-whisper",
                "允许自动碎碎念",
                s.ai_auto_whisper,
                |s| s.ai_auto_whisper = !s.ai_auto_whisper,
                t,
                accent,
            ),
            row()
                .key("ai-nums")
                .gap(12.0)
                .w_full()
                .items_start()
                .child(input_row(
                    "间隔（秒）",
                    "ai-interval",
                    &s.ai_interval,
                    |s| &mut s.ai_interval,
                    t,
                    "建议不少于 30 秒",
                ))
                .child(input_row(
                    "最大 Token",
                    "ai-max-tokens",
                    &s.ai_max_tokens,
                    |s| &mut s.ai_max_tokens,
                    t,
                    "单次回复上限",
                ))
                .child(input_row(
                    "超时（毫秒）",
                    "ai-timeout",
                    &s.ai_timeout,
                    |s| &mut s.ai_timeout,
                    t,
                    "请求超时时间",
                )),
        ],
    ));
    body
}
