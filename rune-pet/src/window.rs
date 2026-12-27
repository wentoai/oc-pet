use crate::constants::*;
use crate::geometry::*;
use crate::platform;
use crate::prelude::*;
use crate::state::*;

impl PetState {
    pub(crate) fn logical_size(&self) -> (f32, f32) {
        let w = if self.config.size.is_finite() && self.config.size >= 1.0 {
            self.config.size.min(4000.0)
        } else {
            DEFAULT_PET_SIZE
        };
        (w, w * 9.0 / 16.0)
    }

    pub(crate) fn phys_size_for_scale(&self, scale: f64) -> (f64, f64) {
        let (w, h) = self.logical_size();
        (f64::from(w) * scale, f64::from(h) * scale)
    }

    pub(crate) fn phys_size(&self) -> (f64, f64) {
        self.phys_size_for_scale(self.scale)
    }

    pub(crate) fn sync_window_size(&mut self) {
        let (w, h) = self.logical_size();
        if (w - self.applied_size.0).abs() > 0.01 || (h - self.applied_size.1).abs() > 0.01 {
            self.applied_size = (w, h);
            if let Some(win) = &self.window {
                win.resize_instant((w, h));
            }
        }
    }

    pub(crate) fn clamp_body_in_area(
        &self,
        x: f64,
        y: f64,
        pw: f64,
        ph: f64,
        area: Rect,
        scale: f64,
    ) -> (f64, f64) {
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
        )
    }

    /// 按身体中心所在屏的缩放与工作区夹取本体左上角，返回 (x, y, 目标屏缩放)。
    pub(crate) fn clamp_body_to_desk(&self, x: f64, y: f64) -> (f64, f64, f64) {
        let (pw0, ph0) = self.phys_size();
        let idx = self.desk.monitor_at(x + pw0 / 2.0, y + ph0 / 2.0);
        let scale = self.desk.monitors[idx].scale;
        let (pw, ph) = self.phys_size_for_scale(scale);
        let cx = x + pw0 / 2.0;
        let cy = y + ph0 / 2.0;
        let idx2 = self.desk.monitor_at(cx, cy);
        let scale2 = self.desk.monitors[idx2].scale;
        let (pw2, ph2) = self.phys_size_for_scale(scale2);
        let (cx, cy) = self.desk.clamp_point_to_region(cx, cy);
        let (x2, y2) = self.clamp_body_in_area(
            cx - pw2 / 2.0,
            cy - ph2 / 2.0,
            pw2,
            ph2,
            self.desk.monitors[idx2].work,
            scale2,
        );
        let _ = (pw, ph);
        (x2, y2, scale2)
    }

    pub(crate) fn corner_position(&self) -> (f64, f64, f64) {
        corner_for_config(&self.config, &self.desk)
    }

    pub(crate) fn apply_corner_position(&mut self) {
        let (x, y, scale) = self.corner_position();
        self.custom_center = None;
        self.scale = scale;
        self.win_pos = (x.round() as i32, y.round() as i32);
        self.apply_window_pos();
    }

    pub(crate) fn move_center_abs(&mut self, cx: f64, cy: f64) {
        let (cx, cy) = self.desk.clamp_point_to_region(cx, cy);
        let idx = self.desk.monitor_at(cx, cy);
        let scale = self.desk.monitors[idx].scale;
        let (pw, ph) = self.phys_size_for_scale(scale);
        let (x, y) = self.clamp_body_in_area(
            cx - pw / 2.0,
            cy - ph / 2.0,
            pw,
            ph,
            self.desk.monitors[idx].work,
            scale,
        );
        self.scale = scale;
        self.win_pos = (x.round() as i32, y.round() as i32);
        self.apply_window_pos();
    }

    pub(crate) fn init_geometry(&mut self) {
        let Some(win) = &self.window else { return };
        let list = rune::displays();
        if let Some(desk) = Desk::from_displays(&list) {
            self.desk = desk;
        }
        self.scale = win.scale().unwrap_or_else(|| self.desk.primary_scale());
        self.sync_window_size();
        self.apply_corner_position();
        self.setup_pointer_observer();
    }

    pub(crate) fn on_displays_changed(&mut self) {
        let list = rune::displays();
        if let Some(desk) = Desk::from_displays(&list) {
            self.desk = desk;
        }
        if self.drag.is_none() && !self.flying && self.pos_tween.is_none() {
            if let Some((cx, cy)) = self.custom_center {
                self.move_center_abs(cx, cy);
            } else {
                self.apply_corner_position();
            }
        }
        self.update_hover_shared();
    }

    pub(crate) fn update_hover_shared(&mut self) {
        let Some(win) = &self.window else { return };
        let (pw, ph) = self.phys_size();
        let x = self.win_pos.0 as f64;
        let y = self.win_pos.1 as f64;
        let rect = (
            (x + HIT_X0 * pw).floor() as i32,
            (y + HIT_Y0 * ph).floor() as i32,
            (x + HIT_X1 * pw).ceil() as i32,
            (y + HIT_Y1 * ph).ceil() as i32,
        );
        let busy = self.drag.is_some();
        let cursor = platform::cursor_position();
        let mut hs = self.hover.lock().unwrap_or_else(|e| e.into_inner());
        hs.hit_rect = Some(rect);
        hs.busy = busy;
        hs.window = Some(win.clone());
        let inside = cursor
            .map(|(cx, cy)| cx >= rect.0 && cx <= rect.2 && cy >= rect.1 && cy <= rect.3)
            .unwrap_or(false);
        let want = busy || inside;
        if !hs.known || want != hs.interactive {
            hs.known = true;
            hs.interactive = want;
            let _ = win.set_click_through(!want);
        }
    }

    pub(crate) fn setup_pointer_observer(&mut self) {
        if self.pointer_sub.is_some() {
            return;
        }
        let shared = Arc::clone(&self.hover);
        match self.app.observe_desktop_pointer(move |_ev| {
            let Some((cx, cy)) = platform::cursor_position() else {
                return;
            };
            let (win, want) = {
                let mut hs = shared.lock().unwrap_or_else(|e| e.into_inner());
                let inside = hs
                    .hit_rect
                    .map(|r| cx >= r.0 && cx <= r.2 && cy >= r.1 && cy <= r.3)
                    .unwrap_or(false);
                let want = hs.busy || inside;
                let changed = !hs.known || want != hs.interactive;
                if changed {
                    hs.known = true;
                    hs.interactive = want;
                }
                ((changed).then(|| hs.window.clone()).flatten(), want)
            };
            if let Some(win) = win {
                let _ = win.set_click_through(!want);
            }
        }) {
            Ok(sub) => self.pointer_sub = Some(sub),
            Err(e) => eprintln!("[rune-pet] desktop pointer observer unavailable: {e}"),
        }
        self.update_hover_shared();
    }

    pub(crate) fn set_window_pos_silent(&mut self, x: i32, y: i32) {
        self.win_pos = (x, y);
        if let Some(win) = &self.window {
            win.set_position((x, y));
        }
        self.update_bubble_pos();
        self.update_hover_shared();
    }

    pub(crate) fn apply_window_pos(&mut self) {
        let (x, y) = self.win_pos;
        self.set_window_pos_silent(x, y);
    }

    pub(crate) fn update_bubble_pos(&mut self) {
        let Some(bw) = &self.bubble_window else {
            return;
        };
        let (pw, ph) = self.phys_size();
        let center_x = self.win_pos.0 as f64 + pw / 2.0;
        let center_y = self.win_pos.1 as f64 + ph / 2.0;
        let idx = self.desk.monitor_at(center_x, center_y);
        let scale = self.desk.monitors[idx].scale;
        let area = self.desk.monitors[idx].work;
        let bw_w = (BUBBLE_W as f64 * scale).round() as i32;
        let bw_h = (BUBBLE_H as f64 * scale).round() as i32;
        let bw_hf = bw_h as f64;
        let has_img = self.bubble_image.is_some();
        let mut px = self.win_pos.0 as f64 + (pw / 2.0).round() - bw_w as f64 / 2.0;
        px = px.clamp(area.x, (area.right() - bw_w as f64).max(area.x));
        let above = self.win_pos.1 as f64 - bw_hf * if has_img { 0.92 } else { 0.65 };
        let mut py = if above >= area.y + 4.0 {
            above
        } else {
            // 宠物贴近屏幕顶部：气泡翻到宠物下方
            let pet_bottom = self.win_pos.1 as f64 + ph;
            pet_bottom - bw_hf * if has_img { 0.10 } else { 0.37 }
        };
        py = py.clamp(area.y, (area.bottom() - bw_hf).max(area.y));
        bw.set_position((px.round() as i32, py.round() as i32));
    }
}
