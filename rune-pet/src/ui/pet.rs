use crate::config::*;
use crate::physics::*;
use crate::platform;
use crate::prelude::*;
use crate::state::*;

pub(crate) fn pet_view(s: &PetState, _: &mut Cx<PetState>) -> El {
    let mut root = col().key("pet-root").w_full().h_full();
    if let Some(image) = &s.pet_image {
        let squash_y = s
            .squash_start
            .map(|t0| {
                let u =
                    (Instant::now().saturating_duration_since(t0).as_secs_f64() / 0.22).min(1.0);
                squash_scale(u, s.squash_depth) as f32
            })
            .unwrap_or(1.0);
        let mut image_el = el()
            .key("pet-image")
            .w_full()
            .h_full()
            .pixels_fit(image.pixels(), SurfaceFit::Fit);
        if (squash_y - 1.0).abs() > 0.0005 {
            // 与原版 Q 弹一致：脚底锚定（窗口底部）垂直压扁再回弹
            image_el = image_el.origin(0.5, 1.0).scale_xy(1.0, squash_y);
        }
        root = root.child(
            image_el
                .on_press(|s: &mut PetState| {
                    if s.locked {
                        s.unlock_by_user();
                    }
                    if let Some(until) = s.just_dragged_until
                        && Instant::now() < until
                    {
                        return;
                    }
                    s.play_click_sound();
                    if s.sleeping {
                        // 点睡着的宠物 = 叫醒：照样压一下当前帧并请求 /wake
                        s.squash_depth = 0.55;
                        s.squash_start = Some(Instant::now());
                        s.action_sleep(false);
                        return;
                    }
                    let pool = s.config.pool("clicks");
                    if !pool.is_empty() {
                        let name = pick_random(&pool, "点击回应-开心跃动");
                        // 新点击动画切到前台的瞬间 Q 弹一下（与原版 pendingSquash 一致）
                        s.pending_squash = true;
                        if !s.set_animation(&name, true) {
                            s.pending_squash = false;
                        }
                    }
                })
                .on_drag(
                    |s: &mut PetState, d: &mut Drag, tx: &mut Tx| match d.phase {
                        Phase::Down => {
                            if s.locked {
                                s.unlock_by_user();
                            }
                            s.flying = false;
                            s.velocity = (0.0, 0.0);
                            s.throw_lock_screen = None;
                            s.pos_tween = None;
                            let cur = platform::cursor_position()
                                .or(d.screen)
                                .unwrap_or((s.win_pos.0, s.win_pos.1));
                            let now = Instant::now();
                            let sling = s
                                .last_press_at
                                .map(|t| {
                                    now.saturating_duration_since(t) < Duration::from_millis(200)
                                })
                                .unwrap_or(false);
                            s.last_press_at = if sling { None } else { Some(now) };
                            let (pw, ph) = s.phys_size();
                            s.drag = Some(DragState {
                                press_screen: cur,
                                press_win_pos: s.win_pos,
                                dragging: false,
                                sling,
                                anchor_center: (
                                    s.win_pos.0 as f64 + pw / 2.0,
                                    s.win_pos.1 as f64 + ph / 2.0,
                                ),
                                trail: vec![(now, cur.0 as f64, cur.1 as f64)],
                                last_time: now,
                                last_screen: (cur.0 as f64, cur.1 as f64),
                            });
                            s.update_hover_shared();
                        }
                        Phase::Move => {
                            let Some(cur) = platform::cursor_position().or(d.screen) else {
                                return;
                            };
                            let now = Instant::now();
                            let scale = s.scale.max(0.1);
                            let mut begin_drag = false;
                            {
                                let Some(drag) = s.drag.as_mut() else { return };
                                if !drag.dragging {
                                    let dx = (cur.0 - drag.press_screen.0) as f64;
                                    let dy = (cur.1 - drag.press_screen.1) as f64;
                                    if dx.hypot(dy) < 5.0 * scale {
                                        return;
                                    }
                                    drag.dragging = true;
                                    begin_drag = true;
                                }
                                drag.trail.push((now, cur.0 as f64, cur.1 as f64));
                                drag.trail.retain(|(t, _, _)| {
                                    now.saturating_duration_since(*t) <= Duration::from_millis(200)
                                });
                                drag.last_time = now;
                                drag.last_screen = (cur.0 as f64, cur.1 as f64);
                            }
                            if begin_drag {
                                if !s.sleeping {
                                    let pool = s.config.pool("drag");
                                    if !pool.is_empty() {
                                        let name = pick_random(&pool, "被鼠标拖拽悬空反馈");
                                        s.set_animation(&name, true);
                                    }
                                }
                                tx.instant();
                            }
                            let (press_screen, press_win_pos) = {
                                let Some(drag) = s.drag.as_ref() else { return };
                                (drag.press_screen, drag.press_win_pos)
                            };
                            let target_x = press_win_pos.0 as f64 + (cur.0 - press_screen.0) as f64;
                            let target_y = press_win_pos.1 as f64 + (cur.1 - press_screen.1) as f64;
                            let (nx, ny, new_scale) = s.clamp_body_to_desk(target_x, target_y);
                            s.scale = new_scale;
                            s.set_window_pos_silent(nx.round() as i32, ny.round() as i32);
                        }
                        Phase::Up => {
                            let Some(drag) = s.drag.take() else { return };
                            s.update_hover_shared();
                            if d.cancelled() {
                                s.apply_window_pos();
                                tx.instant();
                                return;
                            }
                            if !drag.dragging {
                                return;
                            }
                            s.just_dragged_until =
                                Some(Instant::now() + Duration::from_millis(100));
                            let (pw, ph) = s.phys_size();
                            let center =
                                (s.win_pos.0 as f64 + pw / 2.0, s.win_pos.1 as f64 + ph / 2.0);
                            let mut threw = false;
                            if drag.sling {
                                let pull_x = center.0 - drag.anchor_center.0;
                                let pull_y = center.1 - drag.anchor_center.1;
                                let dist = pull_x.hypot(pull_y);
                                let (lw, _) = s.logical_size();
                                let ref_dist = f64::from(lw) * 0.6 * s.scale.max(0.1);
                                let raw_power = if ref_dist > 0.0 { dist / ref_dist } else { 0.0 };
                                if raw_power > 0.0 && dist > 0.0 {
                                    // 弹弓：方向 = 拉的反方向；速度 = 1200 × 拉距倍率 × throwPower（无软上限）
                                    let speed = 1200.0
                                        * raw_power
                                        * s.config.throw_power().max(0.0)
                                        * s.scale.max(0.1);
                                    s.velocity = (-pull_x / dist * speed, -pull_y / dist * speed);
                                    s.throw_pos = (s.win_pos.0 as f64, s.win_pos.1 as f64);
                                    s.throw_lock_screen = if s.config.confine {
                                        Some(s.desk.monitor_at(center.0, center.1))
                                    } else {
                                        None
                                    };
                                    s.throw_floor_prev = false;
                                    s.flying = true;
                                    threw = true;
                                }
                            } else if let Some((vx, vy)) = s.estimate_release_velocity(&drag) {
                                s.velocity = (vx, vy);
                                s.throw_pos = (s.win_pos.0 as f64, s.win_pos.1 as f64);
                                s.throw_lock_screen = if s.config.confine {
                                    Some(s.desk.monitor_at(center.0, center.1))
                                } else {
                                    None
                                };
                                s.throw_floor_prev = false;
                                s.flying = true;
                                threw = true;
                            }
                            if !threw {
                                s.custom_center = Some(center);
                            }
                            if !s.sleeping {
                                s.play_idle();
                            }
                            tx.instant();
                        }
                    },
                )
                .on_secondary_press(|s: &mut PetState, p: PointerPress, tx: &mut Tx| {
                    s.open_context_menu(p, tx);
                }),
        );
    }
    root
}
