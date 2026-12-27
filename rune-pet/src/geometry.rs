use crate::config::PetConfig;
use crate::constants::*;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Rect {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) w: f64,
    pub(crate) h: f64,
}

impl Rect {
    pub(crate) fn right(&self) -> f64 {
        self.x + self.w
    }
    pub(crate) fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub(crate) fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub(crate) fn dist_sq(&self, x: f64, y: f64) -> f64 {
        let dx = if x < self.x {
            self.x - x
        } else if x > self.right() {
            x - self.right()
        } else {
            0.0
        };
        let dy = if y < self.y {
            self.y - y
        } else if y > self.bottom() {
            y - self.bottom()
        } else {
            0.0
        };
        dx * dx + dy * dy
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Monitor {
    pub(crate) bounds: Rect,
    pub(crate) work: Rect,
    pub(crate) scale: f64,
    pub(crate) primary: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Desk {
    pub(crate) monitors: Vec<Monitor>,
    pub(crate) hull: Rect,
    pub(crate) primary_idx: usize,
}

impl Desk {
    pub(crate) fn fallback() -> Self {
        let r = Rect {
            x: 0.0,
            y: 0.0,
            w: 1920.0,
            h: 1080.0,
        };
        Self {
            monitors: vec![Monitor {
                bounds: r,
                work: r,
                scale: 1.0,
                primary: true,
            }],
            hull: r,
            primary_idx: 0,
        }
    }

    pub(crate) fn from_displays(displays: &[rune::Display]) -> Option<Self> {
        let mut monitors = Vec::new();
        for d in displays {
            let ((wx, wy), (ww, wh)) = d.work_area();
            let bounds = Rect {
                x: d.position.0 as f64,
                y: d.position.1 as f64,
                w: d.size.0 as f64,
                h: d.size.1 as f64,
            };
            if bounds.w <= 0.0 || bounds.h <= 0.0 {
                continue;
            }
            let work = Rect {
                x: wx as f64,
                y: wy as f64,
                w: ww as f64,
                h: wh as f64,
            };
            monitors.push(Monitor {
                bounds,
                work: if work.w > 0.0 && work.h > 0.0 {
                    work
                } else {
                    bounds
                },
                scale: if d.scale.is_finite() && d.scale > 0.1 {
                    d.scale
                } else {
                    1.0
                },
                primary: d.primary,
            });
        }
        Self::from_monitors(monitors)
    }

    pub(crate) fn from_monitors(monitors: Vec<Monitor>) -> Option<Self> {
        if monitors.is_empty() {
            return None;
        }
        let x = monitors
            .iter()
            .map(|m| m.work.x)
            .fold(f64::INFINITY, f64::min);
        let y = monitors
            .iter()
            .map(|m| m.work.y)
            .fold(f64::INFINITY, f64::min);
        let r = monitors
            .iter()
            .map(|m| m.work.right())
            .fold(f64::NEG_INFINITY, f64::max);
        let b = monitors
            .iter()
            .map(|m| m.work.bottom())
            .fold(f64::NEG_INFINITY, f64::max);
        let primary_idx = monitors.iter().position(|m| m.primary).unwrap_or(0);
        Some(Self {
            hull: Rect {
                x,
                y,
                w: (r - x).max(0.0),
                h: (b - y).max(0.0),
            },
            primary_idx,
            monitors,
        })
    }

    pub(crate) fn nearest_work(&self, x: f64, y: f64) -> usize {
        let mut best = 0usize;
        let mut best_d = f64::INFINITY;
        for (i, m) in self.monitors.iter().enumerate() {
            let d = m.work.dist_sq(x, y);
            if d < best_d {
                best_d = d;
                best = i;
            }
        }
        best
    }

    /// 点所在屏（优先工作区；落在任务栏/接缝时退回屏幕面板），否则取最近工作区。
    pub(crate) fn monitor_at(&self, x: f64, y: f64) -> usize {
        if let Some(i) = self.monitors.iter().position(|m| m.work.contains(x, y)) {
            return i;
        }
        if let Some(i) = self.monitors.iter().position(|m| m.bounds.contains(x, y)) {
            return i;
        }
        self.nearest_work(x, y)
    }

    /// 身体中心所在屏（按工作区判定，落在空洞/任务栏条带时取最近工作区）——与原版 screenOfBox 同口径。
    pub(crate) fn screen_of_box(&self, x: f64, y: f64, pw: f64, ph: f64) -> usize {
        let cx = x + pw / 2.0;
        let cy = y + ph / 2.0;
        if let Some(i) = self.monitors.iter().position(|m| m.work.contains(cx, cy)) {
            return i;
        }
        self.nearest_work(cx, cy)
    }

    pub(crate) fn panel_at(&self, x: f64, y: f64) -> bool {
        self.monitors.iter().any(|m| m.bounds.contains(x, y))
    }

    pub(crate) fn work_union_contains(&self, x: f64, y: f64) -> bool {
        self.monitors.iter().any(|m| m.work.contains(x, y))
    }

    pub(crate) fn clamp_point_to_region(&self, x: f64, y: f64) -> (f64, f64) {
        if self.work_union_contains(x, y) {
            return (x, y);
        }
        let i = self.nearest_work(x, y);
        let r = self.monitors[i].work;
        (
            x.clamp(r.x, (r.right() - 1.0).max(r.x)),
            y.clamp(r.y, (r.bottom() - 1.0).max(r.y)),
        )
    }

    pub(crate) fn primary_scale(&self) -> f64 {
        self.monitors
            .get(self.primary_idx)
            .map(|m| m.scale)
            .unwrap_or(1.0)
    }
}

pub(crate) fn clamp_axis(want: f64, min: f64, max: f64) -> f64 {
    want.min(max.max(min)).max(min)
}

/// 角落定位（主屏工作区 + 配置边距；命中区至少留 24px 在屏内）——供启动建窗前与运行时共用。
pub(crate) fn corner_for_config(cfg: &PetConfig, desk: &Desk) -> (f64, f64, f64) {
    let m = desk
        .monitors
        .get(desk.primary_idx)
        .unwrap_or(&desk.monitors[0]);
    let scale = m.scale;
    let w = if cfg.size.is_finite() && cfg.size >= 1.0 {
        cfg.size.min(4000.0)
    } else {
        DEFAULT_PET_SIZE
    };
    let h = w * 9.0 / 16.0;
    let pw = f64::from(w) * scale;
    let ph = f64::from(h) * scale;
    let area = m.work;
    let mx = cfg.margin_x * scale;
    let my = cfg.margin_y * scale;
    let (x, y) = match cfg.corner.as_str() {
        "top-left" => (area.x + mx, area.y + my),
        "bottom-left" => (area.x + mx, area.bottom() - ph - my),
        "bottom-right" => (area.right() - pw - mx, area.bottom() - ph - my),
        _ => (area.right() - pw - mx, area.y + my),
    };
    let keep = MIN_REACHABLE_PX * scale;
    let hx = HIT_X0 * pw;
    let hy = HIT_Y0 * ph;
    let hit_w = (HIT_X1 - HIT_X0) * pw;
    let hit_h = (HIT_Y1 - HIT_Y0) * ph;
    let reach_l = hx + hit_w - keep;
    let reach_r = pw - hx - keep;
    let reach_t = hy + hit_h - keep;
    let reach_b = ph - hy - keep;
    (
        clamp_axis(x, area.x - reach_l, area.right() - pw + reach_r),
        clamp_axis(y, area.y - reach_t, area.bottom() - ph + reach_b),
        scale,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PetConfig;

    fn two_screen_desk() -> Desk {
        Desk::from_monitors(vec![
            Monitor {
                bounds: Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 2880.0,
                    h: 1800.0,
                },
                work: Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 2880.0,
                    h: 1728.0,
                },
                scale: 1.5,
                primary: true,
            },
            Monitor {
                bounds: Rect {
                    x: 2880.0,
                    y: -273.0,
                    w: 3840.0,
                    h: 2160.0,
                },
                work: Rect {
                    x: 2880.0,
                    y: -273.0,
                    w: 3840.0,
                    h: 2100.0,
                },
                scale: 1.25,
                primary: false,
            },
        ])
        .expect("non-empty desk")
    }

    #[test]
    fn hull_covers_all_work_areas() {
        let desk = two_screen_desk();
        assert_eq!(desk.hull.x, 0.0);
        assert_eq!(desk.hull.y, -273.0);
        assert_eq!(desk.hull.w, 6720.0);
        assert_eq!(desk.hull.h, 2100.0);
        assert_eq!(desk.primary_idx, 0);
    }

    #[test]
    fn point_in_hull_hole_clamps_to_nearest_work_area() {
        let desk = two_screen_desk();
        // (100,-200) 位于外接矩形里，但不属于任何一块工作区（主屏上方、副屏左侧）
        let (x, y) = desk.clamp_point_to_region(100.0, -200.0);
        assert_eq!((x, y), (100.0, 0.0));
        // 已落在任一块工作区内的点保持不动
        assert_eq!(desk.clamp_point_to_region(3000.0, 100.0), (3000.0, 100.0));
    }

    #[test]
    fn monitor_at_prefers_work_area_then_bounds() {
        let desk = two_screen_desk();
        assert_eq!(desk.monitor_at(100.0, 100.0), 0);
        assert_eq!(desk.monitor_at(3000.0, 100.0), 1);
        // 主屏任务栏条带（工作区外、面板内）仍归属主屏
        assert_eq!(desk.monitor_at(100.0, 1750.0), 0);
    }

    #[test]
    fn top_right_corner_uses_primary_scale_and_margins() {
        let desk = two_screen_desk();
        let cfg = PetConfig {
            corner: "top-right".into(),
            margin_x: 24.0,
            margin_y: 100.0,
            size: 462.0,
            ..PetConfig::default()
        };
        let (x, y, scale) = corner_for_config(&cfg, &desk);
        assert_eq!(scale, 1.5);
        assert!((x - (2880.0 - 462.0 * 1.5 - 24.0 * 1.5)).abs() < 1e-6);
        assert!((y - 150.0).abs() < 1e-6);
    }
}
