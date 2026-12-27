use crate::prelude::*;
use crate::state::*;
use crate::ui::widgets::action_button;

pub(crate) fn panel_input_edit(s: &mut PetState) -> &mut TextEdit {
    &mut s.panel.input
}

pub(crate) fn panel_view(s: &PetState, cx: &mut Cx<PetState>) -> El {
    let dark = cx.system_dark();
    let t = tok::theme(dark);
    let accent = tok::accent(0, dark);
    let title = match s.panel.kind.as_str() {
        "chat" => "桌宠对话",
        "todo" => "待办事项",
        "note" => "笔记",
        _ => "桌宠",
    };
    let header = row()
        .key("panel-header")
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(8.0)
        .center_y()
        .fill(t.card)
        .border(1.0, t.card_border)
        .window_drag()
        .child(text(title).font(type_::TITLE).color(t.text))
        .child(spacer())
        .child(action_button(
            "panel-refresh",
            "刷新",
            false,
            |s| {
                let kind = s.panel.kind.clone();
                s.open_panel(&kind);
            },
            &t,
            accent,
        ))
        .child(action_button(
            "panel-close",
            "关闭",
            false,
            |s| {
                if let Some(w) = &s.panel_window {
                    w.hide();
                }
            },
            &t,
            accent,
        ));

    let mut content = col()
        .key("panel-scroll")
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .px(16.0)
        .py(space::S3)
        .gap(8.0);
    if s.panel.log.is_empty() {
        content = content.child(text("正在读取…").font(type_::BODY).color(t.text_secondary));
    } else {
        for line in s.panel.log.split('\n') {
            content = content.child(text(line.to_string()).font(type_::BODY).color(t.text));
        }
    }

    let mut root = col()
        .key("panel-root")
        .w_full()
        .h_full()
        .fill(t.bg)
        .child(header)
        .child(content);
    if s.panel.kind == "chat" {
        root = root.child(
            row()
                .key("chat-input-row")
                .w_full()
                .h(54.0)
                .px(16.0)
                .gap(8.0)
                .center_y()
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(
                    el().grow(1.0)
                        .h(36.0)
                        .px(space::S3)
                        .radius(radius::SM)
                        .fill(t.bg)
                        .border(1.0, t.card_border)
                        .center_y()
                        .child(
                            text_input(&s.panel.input, type_::BODY.lh(20.0))
                                .key("chat-input")
                                .label("对桌宠说点什么")
                                .color(t.text)
                                .w_full()
                                .h_full()
                                .single_line()
                                .align_y(Align::Center)
                                .on_edit(panel_input_edit)
                                .on_submit(|s: &mut PetState, _| s.send_chat()),
                        ),
                )
                .child(action_button(
                    "chat-send",
                    "发送",
                    true,
                    |s| s.send_chat(),
                    &t,
                    accent,
                ))
                .child(
                    text(s.panel.status.clone())
                        .font(type_::LABEL)
                        .color(t.text_secondary),
                ),
        );
    }
    root
}
