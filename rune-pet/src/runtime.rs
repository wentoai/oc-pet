use crate::bridge::Bridge;
use crate::config::*;
use crate::constants::*;
use crate::prelude::*;
use crate::state::*;

pub(crate) fn state_poll_loop(bridge: Arc<Bridge>, app: AppHandle<PetState>) {
    let mut since: Option<u64> = None;
    loop {
        let path = match since {
            Some(s) => format!("{ROUTE}/state?since={s}&timeout=8000"),
            None => format!("{ROUTE}/state"),
        };
        match bridge.get(&path) {
            Ok(resp) => {
                if let Some(body) = resp.body
                    && body.get("ok") != Some(&Value::Bool(false))
                {
                    if let Some(counter) = body.get("counter").and_then(Value::as_u64) {
                        since = Some(counter);
                    }
                    let value = body.clone();
                    app.update(move |s, tx| {
                        let changed = s.apply_state(&value);
                        if changed {
                            tx.instant();
                        }
                    });
                }
            }
            Err(e) => {
                eprintln!("[rune-pet] state poll failed: {e}");
                std::thread::sleep(Duration::from_secs(2));
            }
        }
        if !since.is_some() {
            std::thread::sleep(Duration::from_millis(800));
        }
    }
}

pub(crate) fn setup(state: &mut PetState, waker: Waker) {
    // 动画全部走流式播放（首帧 + 编码字节 + 最多 2 帧解码缓存），避免整段 24fps 帧集常驻内存
    state.cache = Some(
        ImageCache::new(waker)
            .with_default_limits(ImageLimits::new().with_stream_animations_over(0)),
    );
    state.last_tick = Instant::now();
    state.play_idle();
}

pub(crate) fn poll(s: &mut PetState, _: f64, tx: &mut Tx) -> bool {
    let now = Instant::now();
    let dt = now
        .saturating_duration_since(s.last_tick)
        .as_secs_f64()
        .min(0.05);
    s.last_tick = now;
    let mut changed = false;

    if s.locked && s.lock_expires_at > 0.0 {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as f64)
            .unwrap_or(0.0);
        if now_ms >= s.lock_expires_at {
            s.locked = false;
            s.lock_expires_at = 0.0;
            changed = true;
        } else {
            tx.wake_after(Duration::from_millis(1000));
        }
    }

    if let Some(until) = s.bubble_until {
        if now >= until {
            s.hide_bubble();
            changed = true;
        } else {
            tx.wake_after(Duration::from_millis(80));
        }
    }

    if s.pos_tween.is_some() {
        let mut done = false;
        let mut new_pos: Option<(f64, f64)> = None;
        if let Some(t) = s.pos_tween.as_mut() {
            if t.mode == "spring" {
                let tick = Instant::now();
                let sdt = tick
                    .saturating_duration_since(t.last_tick)
                    .as_secs_f64()
                    .clamp(0.001, 0.033);
                t.last_tick = tick;
                let x = s.win_pos.0 as f64;
                let y = s.win_pos.1 as f64;
                t.vel.0 += ((t.to.0 - x) * 200.0 - t.vel.0 * 30.0) * sdt;
                t.vel.1 += ((t.to.1 - y) * 200.0 - t.vel.1 * 30.0) * sdt;
                let nx = x + t.vel.0 * sdt;
                let ny = y + t.vel.1 * sdt;
                if (t.to.0 - nx).abs() < 0.5
                    && (t.to.1 - ny).abs() < 0.5
                    && t.vel.0.abs() < 1.0
                    && t.vel.1.abs() < 1.0
                {
                    new_pos = Some(t.to);
                    done = true;
                } else {
                    new_pos = Some((nx, ny));
                }
            } else {
                let elapsed = t.start.elapsed().as_secs_f64();
                let p = if t.duration <= 0.0 {
                    1.0
                } else {
                    (elapsed / t.duration).min(1.0)
                };
                let nx = t.from.0 + (t.to.0 - t.from.0) * p;
                let ny = t.from.1 + (t.to.1 - t.from.1) * p;
                new_pos = Some((nx, ny));
                if p >= 1.0 {
                    done = true;
                }
            }
        }
        if let Some((nx, ny)) = new_pos {
            s.set_window_pos_silent(nx.round() as i32, ny.round() as i32);
        }
        if done {
            if let Some(t) = s.pos_tween.take() {
                let (pw, ph) = s.phys_size();
                s.custom_center = Some((t.to.0 + pw / 2.0, t.to.1 + ph / 2.0));
            }
        } else {
            tx.wake_after(Duration::from_millis(16));
        }
        changed = true;
    }

    // 双缓冲切换：新动画在后台解码，就绪后无缝替换前台画面（等待期间旧动画继续播）
    let mut pending_waiting = false;
    if let Some(p) = &s.pending_anim {
        match &p.image {
            None => pending_waiting = true,
            Some(img) => {
                if !img.is_ready() {
                    pending_waiting = true;
                } else if img.frame_count() == 0 {
                    let from_url = p.from_url;
                    let reason = if from_url {
                        "decode-error"
                    } else {
                        "asset-load"
                    };
                    s.pending_anim = None;
                    s.pending_squash = false;
                    s.report_playback("failed", Some(reason));
                    if from_url {
                        s.show_bubble("远程动画解码失败（仅支持图片格式动画）", 6000);
                    }
                    if !s.sleeping
                        && (s.pet_image.is_none() || s.anim_name.is_empty() || s.anim_one_shot)
                    {
                        s.play_idle();
                    }
                    changed = true;
                } else {
                    let p = s.pending_anim.take().unwrap();
                    s.apply_anim_swap(p);
                    changed = true;
                }
            }
        }
    }
    if pending_waiting {
        tx.wake_after(Duration::from_millis(16));
    }

    // 点击/落地 Q 弹挤压进度（220ms 曲线）
    if let Some(t0) = s.squash_start {
        if now.saturating_duration_since(t0).as_secs_f64() >= 0.22 {
            s.squash_start = None;
        } else {
            tx.wake_after(Duration::from_millis(16));
        }
        changed = true;
    }

    // 一次性动画（本地/远程）：先等 HTTP 到达与解码就绪，再上报 playing/failed 并启动时长计时
    if s.anim_one_shot {
        let mut ready = 0u8; // 0 等待，1 就绪，2 解码失败
        if s.anim_from_url && !s.anim_remote_loaded {
            ready = 0;
        } else if let Some(img) = &s.pet_image
            && img.is_ready()
        {
            ready = if img.frame_count() == 0 { 2 } else { 1 };
        }
        match ready {
            2 => {
                if s.pending_anim.is_none() {
                    let reason = if s.anim_from_url {
                        "decode-error"
                    } else {
                        "asset-load"
                    };
                    s.report_playback("failed", Some(reason));
                    if s.anim_from_url {
                        s.show_bubble("远程动画解码失败（仅支持图片格式动画）", 6000);
                    }
                    if !s.sleeping {
                        s.play_idle();
                    }
                    changed = true;
                }
            }
            1 => {
                if s.pending_anim.is_none()
                    && s.playback_id.is_some()
                    && !s.playback_reported_playing
                {
                    s.playback_reported_playing = true;
                    s.report_playback("playing", None);
                    changed = true;
                }
                if s.anim_until.is_none() {
                    let duration = s.pet_image.as_ref().and_then(|img| img.duration());
                    if let Some(dur) = duration.filter(|d| *d > 0.0) {
                        s.anim_until = Some(s.anim_started + Duration::from_secs_f64(dur));
                    } else if now.saturating_duration_since(s.anim_started)
                        > Duration::from_secs(14)
                    {
                        s.anim_until = Some(now);
                    }
                }
            }
            _ => {}
        }
        if ready == 0 {
            tx.wake_after(Duration::from_millis(50));
        }
    }
    if let Some(until) = s.anim_until {
        if now >= until {
            s.anim_until = None;
            if s.sleeping {
                if let Some(loop_name) = s.sleep_pending_loop.take() {
                    s.set_animation(&loop_name, false);
                    changed = true;
                } else {
                    s.anim_one_shot = false;
                }
            } else {
                s.anim_one_shot = false;
                s.report_playback("ended", None);
                // 若有下一段动画正在解码，先等它无缝接管，别把它的请求覆盖成 idle
                if s.pending_anim.is_none() {
                    s.play_idle();
                }
                changed = true;
            }
        } else {
            tx.wake_after(Duration::from_millis(50));
        }
    }

    if s.flying {
        let phys_scale = s.scale.max(0.1);
        let (at_rest, floor_impact, max_hit) = s.step_throw(dt.max(0.001));
        // 落地 Q 弹：只在空中→地面接触帧触发一次（按落地速度决定压扁深度）
        let hit_floor = floor_impact.is_some();
        if let Some(fall) = floor_impact
            && !s.throw_floor_prev
        {
            let css = fall / phys_scale;
            let t = ((css - 300.0) / (1500.0 - 300.0)).clamp(0.0, 1.0);
            s.squash_depth = (1.0 - t * (1.0 - 0.55)).min(0.8);
            s.squash_start = Some(Instant::now());
        }
        s.throw_floor_prev = hit_floor;
        // 撞击动画：法向撞击速度达到 1200 CSS px/s 才播；正在播撞击动画时不打断
        let hit_css = max_hit / phys_scale;
        if hit_css >= 1200.0 && s.config.impact_anim_enabled() {
            let pool = s.config.pool("impacts");
            if !pool.is_empty() && !pool.contains(&s.anim_name) {
                let name = pick_random(&pool, "碰撞回应-眩晕扶额");
                s.set_animation(&name, true);
            }
        }
        let (pw, ph) = s.phys_size();
        let idx = s
            .desk
            .monitor_at(s.throw_pos.0 + pw / 2.0, s.throw_pos.1 + ph / 2.0);
        let new_scale = s.desk.monitors[idx].scale;
        if (new_scale - s.scale).abs() > 0.001 {
            s.scale = new_scale;
        }
        let (pw, ph) = s.phys_size();
        let nx = s.throw_pos.0.round() as i32;
        let ny = s.throw_pos.1.round() as i32;
        s.win_pos = (nx, ny);
        s.apply_window_pos();
        if at_rest {
            s.flying = false;
            s.velocity = (0.0, 0.0);
            s.throw_lock_screen = None;
            s.custom_center = Some((s.throw_pos.0 + pw / 2.0, s.throw_pos.1 + ph / 2.0));
            if !s.sleeping {
                s.play_idle();
            }
        } else {
            tx.wake_after(Duration::from_millis(16));
        }
        changed = true;
    }

    if s.pet_image.is_some() {
        // 保证动画/定时器有节拍（有气泡或一次性动画时已单独 wake_after）
        if s.bubble_until.is_some() || s.flying || (s.anim_from_url && !s.anim_remote_loaded) {
            tx.wake_after(Duration::from_millis(30));
        }
    }
    changed
}

pub(crate) fn on_key(s: &mut PetState, event: &KeyEvent, tx: &mut Tx) -> bool {
    if event.key == Key::Escape {
        if let Some(win) = &s.panel_window {
            win.hide();
        }
        let _ = tx;
        return true;
    }
    false
}
