use crate::constants::*;
use crate::prelude::*;
use crate::state::*;

/// Q 弹挤压曲线（原版 squash.ts 同款）：u∈[0,1] → scaleY；下压段 ease-in，回弹段 easeOutBack 约 4% 过冲。
pub(crate) fn squash_scale(u: f64, squash: f64) -> f64 {
    if u < 0.45 {
        let p = u / 0.45;
        1.0 - (1.0 - squash) * p * p
    } else {
        let p = (u - 0.45) / 0.55;
        let c1 = 1.70158_f64;
        let c3 = c1 + 1.0;
        let f = 1.0 + c3 * (p - 1.0).powi(3) + c1 * (p - 1.0).powi(2);
        1.12_f64.min(squash + (1.0 - squash) * f.max(0.0))
    }
}

pub(crate) fn contact_normal(edge: &str) -> (f64, f64) {
    match edge {
        "left" => (1.0, 0.0),
        "right" => (-1.0, 0.0),
        "ceiling" => (0.0, 1.0),
        _ => (0.0, -1.0),
    }
}

pub(crate) fn resolve_contact(
    vx: f64,
    vy: f64,
    edge: &str,
    restitution: f64,
    friction: f64,
    dt: f64,
    scale: f64,
) -> (f64, f64) {
    let (nx, ny) = contact_normal(edge);
    let tx = -ny;
    let ty = nx;
    let vn = vx * nx + vy * ny;
    let vt = vx * tx + vy * ty;
    let normal = if vn.abs() < 40.0 * scale {
        0.0
    } else {
        vn.abs() * restitution
    };
    let tangent = vt * (1.0 - friction * dt).max(0.0);
    (normal * nx + tangent * tx, normal * ny + tangent * ty)
}

impl PetState {
    pub(crate) fn move_to_center(&mut self, rx: f64, ry: f64, mode: &str, duration_ms: f64) {
        let hull = self.desk.hull;
        let cx = hull.x + rx.clamp(0.0, 1.0) * hull.w;
        let cy = hull.y + ry.clamp(0.0, 1.0) * hull.h;
        let (cx, cy) = self.desk.clamp_point_to_region(cx, cy);
        let idx = self.desk.monitor_at(cx, cy);
        let scale = self.desk.monitors[idx].scale;
        let (pw, ph) = self.phys_size_for_scale(scale);
        let (tx, ty) = self.clamp_body_in_area(
            cx - pw / 2.0,
            cy - ph / 2.0,
            pw,
            ph,
            self.desk.monitors[idx].work,
            scale,
        );
        self.flying = false;
        self.velocity = (0.0, 0.0);
        self.scale = scale;
        if mode == "instant" || (mode == "line" && duration_ms <= 0.0) {
            self.pos_tween = None;
            self.set_window_pos_silent(tx.round() as i32, ty.round() as i32);
            self.custom_center = Some((tx + pw / 2.0, ty + ph / 2.0));
            return;
        }
        let from = (self.win_pos.0 as f64, self.win_pos.1 as f64);
        let now = Instant::now();
        self.pos_tween = Some(PosTween {
            from,
            to: (tx, ty),
            start: now,
            duration: (duration_ms / 1000.0).max(0.0),
            mode: if mode == "spring" {
                "spring".into()
            } else {
                "line".into()
            },
            vel: (0.0, 0.0),
            last_tick: now,
        });
    }

    pub(crate) fn throw_with(&mut self, angle_deg: f64, power: f64) {
        let scale = self.scale.max(0.1);
        let speed_logical = 3600.0 * (1.0 - (-(power * 1200.0) / 3600.0).exp());
        let speed = speed_logical * scale;
        let rad = angle_deg.to_radians();
        self.pos_tween = None;
        self.throw_pos = (self.win_pos.0 as f64, self.win_pos.1 as f64);
        self.velocity = (rad.cos() * speed, -rad.sin() * speed);
        self.throw_lock_screen = if self.config.confine {
            let (pw, ph) = self.phys_size();
            Some(
                self.desk
                    .monitor_at(self.throw_pos.0 + pw / 2.0, self.throw_pos.1 + ph / 2.0),
            )
        } else {
            None
        };
        self.throw_floor_prev = false;
        self.flying = true;
    }

    /// 逐屏抛掷物理：重力积分 + 逐屏工作区边界 + 屏缝/空洞判定 + 接触面弹力/摩擦。
    /// 返回 (是否已静止, 本帧地面撞击法向速度(物理px/s), 本帧最大撞击法向速度(物理px/s))。
    pub(crate) fn step_throw(&mut self, dt_total: f64) -> (bool, Option<f64>, f64) {
        let scale = self.scale.max(0.1);
        let (pw, ph) = self.phys_size_for_scale(scale);
        let side_allow = HIT_X0 * pw;
        let gravity = self.config.gravity() * scale;
        let restitution = self.config.restitution();
        let friction = self.config.ground_friction();
        let ceiling = self.config.ceiling_bounce();
        let dt = dt_total.clamp(0.0, 0.05);
        if dt <= 0.0 || self.desk.monitors.is_empty() {
            return (false, None, 0.0);
        }
        let mut max_hit = 0.0_f64;
        let mut floor_impact: Option<f64> = None;
        // 细分步数：一帧位移超过 8px（逻辑）就拆步，避免高速穿过地面/墙面（同原版 throwSubsteps）
        let travel = self.velocity.0.hypot(self.velocity.1) * dt;
        let steps = if travel > 8.0 * scale {
            ((travel / (8.0 * scale)).ceil() as usize).min(64)
        } else {
            1
        };
        let sub = dt / steps as f64;
        let mut at_rest = false;
        for _ in 0..steps {
            self.velocity.1 += gravity * sub;
            let mut x = self.throw_pos.0 + self.velocity.0 * sub;
            let mut y = self.throw_pos.1 + self.velocity.1 * sub;
            // 锁定屏索引越界（飞行途中拔掉显示器）即视为不锁定
            let locked = self
                .throw_lock_screen
                .filter(|i| *i < self.desk.monitors.len());
            let pick = |i: usize| locked.unwrap_or(i);
            let mut contacts: Vec<&'static str> = Vec::new();
            // 横向：边界取身体中心所在屏的工作区，越界侧有邻屏（面板探测）就放行
            let cur = self.desk.screen_of_box(x, y, pw, ph);
            let m = &self.desk.monitors[pick(cur)];
            let (work, panel) = (m.work, m.bounds);
            let min_x = work.x - side_allow;
            let max_x = work.right() - pw + side_allow;
            let cy = y + ph / 2.0;
            if x < min_x {
                if locked.is_some() || !self.desk.panel_at(panel.x - 1.0, cy) {
                    contacts.push("left");
                    max_hit = max_hit.max(self.velocity.0.abs());
                    x = min_x;
                    let (vx, vy) = resolve_contact(
                        self.velocity.0,
                        self.velocity.1,
                        "left",
                        restitution,
                        friction,
                        sub,
                        scale,
                    );
                    self.velocity = (vx, vy);
                }
            } else if x > max_x && (locked.is_some() || !self.desk.panel_at(panel.right(), cy)) {
                contacts.push("right");
                max_hit = max_hit.max(self.velocity.0.abs());
                x = max_x;
                let (vx, vy) = resolve_contact(
                    self.velocity.0,
                    self.velocity.1,
                    "right",
                    restitution,
                    friction,
                    sub,
                    scale,
                );
                self.velocity = (vx, vy);
            }
            // 纵向：横向若被夹回，身体中心可能已换屏，重新定位
            let cur = self.desk.screen_of_box(x, y, pw, ph);
            let m = &self.desk.monitors[pick(cur)];
            let (work, panel) = (m.work, m.bounds);
            let min_y = work.y;
            let max_y = work.bottom() - ph;
            let cx = x + pw / 2.0;
            if y < min_y {
                if ceiling && (locked.is_some() || !self.desk.panel_at(cx, panel.y - 1.0)) {
                    contacts.push("ceiling");
                    max_hit = max_hit.max(self.velocity.1.abs());
                    y = min_y;
                    let (vx, vy) = resolve_contact(
                        self.velocity.0,
                        self.velocity.1,
                        "ceiling",
                        restitution,
                        friction,
                        sub,
                        scale,
                    );
                    self.velocity = (vx, vy);
                }
            } else if y >= max_y {
                // 下方还有一块屏（上下排布）⇒ 不当地面，继续往下掉
                if locked.is_some() || !self.desk.panel_at(cx, panel.bottom()) {
                    contacts.push("floor");
                    let fall = self.velocity.1.abs();
                    max_hit = max_hit.max(fall);
                    floor_impact = Some(floor_impact.map_or(fall, |prev: f64| prev.max(fall)));
                    y = max_y;
                    let (vx, vy) = resolve_contact(
                        self.velocity.0,
                        self.velocity.1,
                        "floor",
                        restitution,
                        friction,
                        sub,
                        scale,
                    );
                    self.velocity = (vx, vy);
                }
            }
            self.throw_pos = (x, y);
            if !contacts.is_empty() {
                let rest = contacts.iter().all(|edge| {
                    let (nx, ny) = contact_normal(edge);
                    let normal = (self.velocity.0 * nx + self.velocity.1 * ny).abs();
                    let tangent = (self.velocity.0 * -ny + self.velocity.1 * nx).abs();
                    normal < scale && tangent < 15.0 * scale
                });
                if rest {
                    at_rest = true;
                    break;
                }
            }
        }
        (at_rest, floor_impact, max_hit)
    }

    pub(crate) fn estimate_release_velocity(&self, drag: &DragState) -> Option<(f64, f64)> {
        if drag.trail.is_empty() {
            return None;
        }
        let now = Instant::now();
        let last = drag.trail.last().copied()?;
        if now.saturating_duration_since(last.0) > Duration::from_millis(150) {
            return None;
        }
        let win: Vec<(Instant, f64, f64)> = drag
            .trail
            .iter()
            .copied()
            .filter(|s| now.saturating_duration_since(s.0) <= Duration::from_millis(150))
            .collect();
        if win.len() < 2 {
            return None;
        }
        let t0 = win[0].0;
        let t1 = win[win.len() - 1].0;
        let span_ms = t1.saturating_duration_since(t0).as_secs_f64() * 1000.0;
        if span_ms < 20.0 {
            return None;
        }
        let base_vx = ((win[win.len() - 1].1 - win[0].1) / span_ms) * 1000.0;
        let base_vy = ((win[win.len() - 1].2 - win[0].2) / span_ms) * 1000.0;
        let base_speed = base_vx.hypot(base_vy);
        if base_speed < 1e-6 {
            return None;
        }
        let mut segs: Vec<(f64, f64)> = Vec::new();
        let (mut px, mut py, mut pt) = (win[0].1, win[0].2, t0);
        for &(t, sx, sy) in win.iter().skip(1) {
            let dt_ms = t.saturating_duration_since(pt).as_secs_f64() * 1000.0;
            if dt_ms >= 8.0 {
                segs.push((
                    ((sx - px).hypot(sy - py) / dt_ms) * 1000.0,
                    t.saturating_duration_since(t0).as_secs_f64() * 1000.0,
                ));
                px = sx;
                py = sy;
                pt = t;
            }
        }
        let peak = segs.iter().map(|s| s.0).fold(base_speed, f64::max);
        let mut accel = 0.0;
        if segs.len() >= 2 {
            let last_seg = segs[segs.len() - 1];
            let first_seg = segs[0];
            accel = (last_seg.0 - first_seg.0) / ((last_seg.1 - first_seg.1) / 1000.0).max(0.02);
        }
        let scale = self.scale.max(0.1);
        let max_speed = 3600.0 * scale;
        let speed_before = ((1.0 - 0.5) * base_speed + 0.5 * peak)
            * (1.0 + (accel.max(0.0) / 8000.0).min(1.0) * 0.6);
        let speed =
            (max_speed * (1.0 - (-speed_before / max_speed).exp())) * self.config.throw_power();
        if speed < 500.0 * scale {
            return None;
        }
        Some((base_vx / base_speed * speed, base_vy / base_speed * speed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squash_curve_hits_key_points() {
        assert!((squash_scale(0.0, 0.55) - 1.0).abs() < 1e-9);
        assert!((squash_scale(0.45, 0.55) - 0.55).abs() < 1e-9);
        assert!((squash_scale(1.0, 0.55) - 1.0).abs() < 1e-9);
        assert!(squash_scale(0.8, 0.55) <= 1.12);
    }

    #[test]
    fn floor_contact_reflects_normal_and_applies_friction() {
        let (vx, vy) = resolve_contact(100.0, 500.0, "floor", 0.78, 2.5, 0.01, 1.0);
        assert!((vx - 100.0 * 0.975).abs() < 1e-9);
        assert!((vy + 500.0 * 0.78).abs() < 1e-9);
    }

    #[test]
    fn slow_normal_speed_sticks_to_surface() {
        let (_, vy) = resolve_contact(0.0, 30.0, "floor", 0.78, 2.5, 0.01, 1.0);
        assert_eq!(vy, 0.0);
        let (vx, _) = resolve_contact(-500.0, 0.0, "left", 0.78, 2.5, 0.01, 1.0);
        assert!((vx - 500.0 * 0.78).abs() < 1e-9);
    }

    #[test]
    fn contact_normals_point_away_from_surface() {
        assert_eq!(contact_normal("left"), (1.0, 0.0));
        assert_eq!(contact_normal("right"), (-1.0, 0.0));
        assert_eq!(contact_normal("ceiling"), (0.0, 1.0));
        assert_eq!(contact_normal("floor"), (0.0, -1.0));
    }
}
