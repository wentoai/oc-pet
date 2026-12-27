use crate::prelude::*;
use crate::state::*;

pub(crate) fn mix_color(a: Color, b: Color, k: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * k,
        g: a.g + (b.g - a.g) * k,
        b: a.b + (b.b - a.b) * k,
        a: a.a + (b.a - a.a) * k,
    }
}

pub(crate) fn field_box(
    key: String,
    field: &TextEdit,
    label: &'static str,
    accessor: fn(&mut PetState) -> &mut TextEdit,
    t: &tok::Theme,
) -> El {
    el().key(key)
        .h(40.0)
        .w_full()
        .radius(radius::SM)
        .fill(t.bg)
        .border(1.0, t.card_border)
        .child(
            text_input(field, type_::BODY.lh(20.0))
                .label(label)
                .color(t.text)
                .w_full()
                .h_full()
                .px(space::S3)
                .single_line()
                .align_y(Align::Center)
                .on_edit(accessor),
        )
}

pub(crate) fn input_row(
    label: &'static str,
    key: &'static str,
    field: &TextEdit,
    accessor: fn(&mut PetState) -> &mut TextEdit,
    t: &tok::Theme,
    hint: impl Into<String>,
) -> El {
    let hint: String = hint.into();
    let mut col = col()
        .key(format!("{key}-field"))
        .gap(6.0)
        .grow(1.0)
        .min_w(0.0)
        .child(text(label).font(type_::LABEL).color(t.text_secondary))
        .child(field_box(format!("{key}-box"), field, label, accessor, t));
    if !hint.is_empty() {
        col = col.child(text(hint).font(type_::LABEL).color(t.text_secondary).wrap());
    }
    col
}

pub(crate) fn textarea_row(
    label: &'static str,
    key: &'static str,
    field: &TextEdit,
    accessor: fn(&mut PetState) -> &mut TextEdit,
    t: &tok::Theme,
    hint: impl Into<String>,
    height: f32,
) -> El {
    let mut col = col()
        .key(format!("{key}-field"))
        .gap(6.0)
        .w_full()
        .child(text(label).font(type_::LABEL).color(t.text_secondary))
        .child(
            el().key(format!("{key}-box"))
                .w_full()
                .h(height)
                .radius(radius::SM)
                .fill(t.bg)
                .border(1.0, t.card_border)
                .child(
                    text_input(field, type_::BODY.lh(20.0))
                        .key(key)
                        .label(label)
                        .color(t.text)
                        .w_full()
                        .h_full()
                        .px(space::S3)
                        .py(space::S2)
                        .on_edit(accessor),
                ),
        );
    let hint: String = hint.into();
    if !hint.is_empty() {
        col = col.child(text(hint).font(type_::LABEL).color(t.text_secondary).wrap());
    }
    col
}

pub(crate) fn readonly_field(
    label: &'static str,
    key: &'static str,
    value: String,
    t: &tok::Theme,
    hint: impl Into<String>,
) -> El {
    let mut col = col()
        .key(format!("{key}-field"))
        .gap(6.0)
        .grow(1.0)
        .min_w(0.0)
        .child(text(label).font(type_::LABEL).color(t.text_secondary))
        .child(
            row()
                .key(format!("{key}-box"))
                .w_full()
                .h(40.0)
                .px(space::S3)
                .radius(radius::SM)
                .fill(t.bg)
                .border(1.0, t.card_border)
                .center_y()
                .child(text(value).font(type_::BODY).color(t.text_secondary)),
        );
    let hint: String = hint.into();
    if !hint.is_empty() {
        col = col.child(text(hint).font(type_::LABEL).color(t.text_secondary).wrap());
    }
    col
}

pub(crate) fn toggle_row(
    key: &'static str,
    label: &'static str,
    on: bool,
    flip: fn(&mut PetState),
    t: &tok::Theme,
    accent: Color,
) -> El {
    let (w, h, k) = (40.0, 22.0, 18.0);
    let inset = (h - k) / 2.0;
    row()
        .key(key)
        .w_full()
        .h(42.0)
        .px(12.0)
        .center_y()
        .justify_between()
        .radius(radius::SM)
        .hover(t.hover)
        .focusable(true)
        .on_press(flip)
        .child(text(label).font(type_::BODY).color(t.text))
        .child(
            el().key("switch")
                .size(w, h)
                .radius(h / 2.0)
                .fill(if on { accent } else { t.control_off })
                .motion(motion::SNAPPY)
                .child(
                    el().key("knob")
                        .size(k, k)
                        .absolute(if on { w - k - inset } else { inset }, inset)
                        .radius(k / 2.0)
                        .fill(t.knob),
                ),
        )
}

pub(crate) fn chip(
    key: String,
    label: String,
    selected: bool,
    t: &tok::Theme,
    accent: Color,
    press: impl Fn(&mut PetState) + 'static,
) -> El {
    el().key(key)
        .px(13.0)
        .h(34.0)
        .center()
        .radius(radius::SM)
        .fill(if selected {
            accent.alpha(0.16)
        } else {
            mix_color(t.bg, t.card, 0.25)
        })
        .border(1.0, if selected { accent } else { t.card_border })
        .hover(t.hover)
        .focusable(true)
        .on_press(press)
        .child(text(label).font(type_::LABEL).color(t.text))
}

pub(crate) fn action_button(
    key: &'static str,
    label: &'static str,
    primary: bool,
    press: impl Fn(&mut PetState) + 'static,
    t: &tok::Theme,
    accent: Color,
) -> El {
    el().key(key)
        .h(36.0)
        .px(16.0)
        .center()
        .radius(radius::SM)
        .fill(if primary {
            accent
        } else {
            mix_color(t.bg, t.card, 0.25)
        })
        .border(1.0, if primary { accent } else { t.card_border })
        .hover(if primary { accent.alpha(0.86) } else { t.hover })
        .focusable(true)
        .motion(motion::SNAPPY)
        .on_press(press)
        .child(
            text(label)
                .font(type_::LABEL)
                .color(if primary { Color::WHITE } else { t.text }),
        )
}

pub(crate) fn section_card(
    key: &'static str,
    title: &'static str,
    desc: &'static str,
    t: &tok::Theme,
    children: Vec<El>,
) -> El {
    let mut card = col()
        .key(key)
        .w_full()
        .gap(12.0)
        .px(20.0)
        .py(18.0)
        .fill(t.card)
        .radius(radius::LG)
        .border(1.0, t.card_border);
    let mut head = col()
        .key("card-head")
        .gap(3.0)
        .child(text(title).font(type_::SECTION).color(t.text));
    if !desc.is_empty() {
        head = head.child(text(desc).font(type_::LABEL).color(t.text_secondary).wrap());
    }
    card = card.child(head);
    for child in children {
        card = card.child(child);
    }
    card
}

pub(crate) fn choice_group(label: &str, content: El, t: &tok::Theme) -> El {
    col()
        .key(format!("choice-{label}"))
        .w_full()
        .gap(6.0)
        .child(
            text(label.to_string())
                .font(type_::LABEL)
                .color(t.text_secondary),
        )
        .child(content)
}

pub(crate) fn nav_item(
    key: String,
    label: &'static str,
    selected: bool,
    t: &tok::Theme,
    accent: Color,
    page: &'static str,
) -> El {
    el().key(key)
        .w_full()
        .h(34.0)
        .px(12.0)
        .center_y()
        .radius(radius::SM)
        .fill(if selected {
            accent.alpha(0.16)
        } else {
            Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }
        })
        .hover(t.hover)
        .focusable(true)
        .on_press(move |s: &mut PetState| {
            s.settings_page = page.to_string();
            s.settings_status.clear();
        })
        .child(text(label).font(type_::LABEL).color(if selected {
            t.text
        } else {
            t.text_secondary
        }))
}

pub(crate) fn side_group(
    key: &'static str,
    label: &'static str,
    t: &tok::Theme,
    accent: Color,
) -> El {
    row()
        .key(key)
        .w_full()
        .px(10.0)
        .py(8.0)
        .gap(6.0)
        .center_y()
        .child(
            el().key("group-bar")
                .w(3.0)
                .h(12.0)
                .radius(2.0)
                .fill(accent),
        )
        .child(
            text(label)
                .font(type_::LABEL)
                .color(mix_color(t.text_secondary, t.text, 0.35)),
        )
}

pub(crate) fn side_divider(key: &'static str, t: &tok::Theme) -> El {
    row()
        .key(key)
        .w_full()
        .px(10.0)
        .py(6.0)
        .child(el().key("divider").w_full().h(1.0).fill(t.separator))
}

pub(crate) fn title_button(
    key: &'static str,
    glyph: &'static str,
    danger: bool,
    press: impl Fn(&mut PetState) + 'static,
    t: &tok::Theme,
) -> El {
    el().key(key)
        .size(34.0, 28.0)
        .center()
        .radius(radius::SM)
        .hover(if danger {
            Color {
                r: 0.82,
                g: 0.24,
                b: 0.24,
                a: 0.9,
            }
        } else {
            t.hover
        })
        .focusable(true)
        .on_press(press)
        .child(text(glyph).font(type_::BODY).color(t.text_secondary))
}
