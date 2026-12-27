use crate::prelude::*;
use crate::state::*;
use crate::ui::widgets::*;

pub(super) fn page_pet_physics(s: &PetState, t: &tok::Theme, accent: Color, mut body: El) -> El {
    body = body.child(section_card(
        "cfg-physics-card",
        "拖拽与抛掷手感",
        "与桌宠抛掷、碰撞和拖拽相关的手感参数。",
        t,
        vec![
            row()
                .key("cfg-physics-row1")
                .gap(12.0)
                .w_full()
                .items_start()
                .child(input_row(
                    "重力加速度（px/s²）",
                    "cfg-gravity",
                    &s.cfg_gravity,
                    |s| &mut s.cfg_gravity,
                    t,
                    "默认 1400",
                ))
                .child(input_row(
                    "碰壁弹性（0–1）",
                    "cfg-restitution",
                    &s.cfg_restitution,
                    |s| &mut s.cfg_restitution,
                    t,
                    "默认 0.78",
                )),
            row()
                .key("cfg-physics-row2")
                .gap(12.0)
                .w_full()
                .items_start()
                .child(input_row(
                    "接触面摩擦（/s）",
                    "cfg-friction",
                    &s.cfg_friction,
                    |s| &mut s.cfg_friction,
                    t,
                    "默认 2.5",
                ))
                .child(input_row(
                    "总力度",
                    "cfg-throw-power",
                    &s.cfg_throw_power,
                    |s| &mut s.cfg_throw_power,
                    t,
                    "默认 1.0",
                )),
            row()
                .key("cfg-physics-toggles")
                .gap(12.0)
                .w_full()
                .items_start()
                .child(
                    col()
                        .key("physics-col1")
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(toggle_row(
                            "cfg-ceiling",
                            "顶部反弹",
                            s.cfg_ceiling,
                            |s| s.cfg_ceiling = !s.cfg_ceiling,
                            t,
                            accent,
                        ))
                        .child(toggle_row(
                            "cfg-spring",
                            "弹簧跟手",
                            s.cfg_spring,
                            |s| s.cfg_spring = !s.cfg_spring,
                            t,
                            accent,
                        )),
                )
                .child(
                    col()
                        .key("physics-col2")
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(toggle_row(
                            "cfg-collide",
                            "宠物互相碰撞",
                            s.cfg_collide,
                            |s| s.cfg_collide = !s.cfg_collide,
                            t,
                            accent,
                        ))
                        .child(toggle_row(
                            "cfg-tilt",
                            "飞行倾斜",
                            s.cfg_tilt,
                            |s| s.cfg_tilt = !s.cfg_tilt,
                            t,
                            accent,
                        )),
                ),
        ],
    ));
    body
}

pub(super) fn page_pet_motion(s: &PetState, t: &tok::Theme, _accent: Color, mut body: El) -> El {
    body = body.child(section_card(
        "cfg-motion-card",
        "动作频率",
        "随机动作权重 = 100 − 待机 − 转向 − 移动；三项合计不应超过 100。",
        t,
        vec![
            row()
                .key("cfg-weights-row")
                .gap(12.0)
                .w_full()
                .items_start()
                .child(input_row(
                    "待机（%）",
                    "cfg-w-idle",
                    &s.cfg_w_idle,
                    |s| &mut s.cfg_w_idle,
                    t,
                    "默认 10",
                ))
                .child(input_row(
                    "转向（%）",
                    "cfg-w-turn",
                    &s.cfg_w_turn,
                    |s| &mut s.cfg_w_turn,
                    t,
                    "默认 5",
                ))
                .child(input_row(
                    "移动（%）",
                    "cfg-w-move",
                    &s.cfg_w_move,
                    |s| &mut s.cfg_w_move,
                    t,
                    "默认 5",
                )),
        ],
    ));
    body
}
