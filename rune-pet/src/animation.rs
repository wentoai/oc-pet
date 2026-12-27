use crate::config::*;
use crate::constants::*;
use crate::platform;
use crate::prelude::*;
use crate::state::*;

impl PetState {
    pub(crate) fn anim_file(&self, name: &str) -> Option<PathBuf> {
        let safe: String = name
            .chars()
            .map(|c| {
                if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let path = self.assets_dir.join(format!("{safe}.webp"));
        if path.exists() {
            Some(path)
        } else {
            self.assets_dir
                .join("待机呼吸休闲.webp")
                .exists()
                .then(|| self.assets_dir.join("待机呼吸休闲.webp"))
        }
    }

    /// 把新动画切到前台（调用前须确认图像已解码且至少有 1 帧）。
    pub(crate) fn apply_anim_swap(&mut self, pending: PendingAnim) {
        if let Some(img) = pending.image {
            self.pet_image = Some(img);
        }
        self.anim_name = pending.name;
        self.anim_one_shot = pending.one_shot;
        self.anim_from_url = pending.from_url;
        self.anim_remote_loaded = true;
        self.anim_until = None;
        self.anim_started = Instant::now();
        self.playback_reported_playing = false;
        if self.pending_squash {
            self.pending_squash = false;
            self.squash_depth = 0.55;
            self.squash_start = Some(Instant::now());
        }
    }

    pub(crate) fn set_animation(&mut self, name: &str, one_shot: bool) -> bool {
        // 新动画顶掉上一段点播：原版先给旧 playbackId 上报 cancelled/superseded
        self.cancel_playback("superseded");
        let Some(path) = self.anim_file(name) else {
            return false;
        };
        let Some(cache) = &self.cache else {
            return false;
        };
        let (w, _) = self.logical_size();
        let img = cache.file(&path, w, 2.0);
        let ready = img.is_ready() && img.frame_count() > 0;
        let pending = PendingAnim {
            name: name.to_string(),
            one_shot,
            from_url: false,
            remote_loaded: false,
            image: Some(img),
        };
        if ready {
            // 缓存热命中：直接切换，零等待
            self.pending_anim = None;
            self.apply_anim_swap(pending);
        } else {
            // 后台解码：旧画面继续显示，等 poll 里就绪后再无缝切换
            self.pending_anim = Some(pending);
        }
        true
    }

    /// 第三方远程 URL 动画：WinHTTP 下载字节后交给 Rune ImageCache::load 解码（webp/gif/png/svg 等）。
    pub(crate) fn play_url_animation(&mut self, url: String, playback_id: Option<String>) {
        self.cancel_playback("superseded");
        self.pos_tween = None;
        self.playback_id = playback_id;
        self.playback_reported_playing = false;
        self.pending_anim = Some(PendingAnim {
            name: url.clone(),
            one_shot: true,
            from_url: true,
            remote_loaded: false,
            image: None,
        });
        let app = self.app.clone();
        std::thread::spawn(move || {
            match platform::http_get(&url) {
                Ok(bytes) => {
                    app.update(move |s, tx| {
                        if let Some(p) = s.pending_anim.as_mut()
                            && p.from_url
                            && p.name == url
                            && let Some(cache) = &s.cache
                        {
                            // 先放入 ImageCache，由 poll 等解码完成后再切换前台
                            p.image = Some(cache.load(bytes));
                            p.remote_loaded = true;
                            tx.instant();
                        }
                    });
                }
                Err(e) => {
                    app.update(move |s, tx| {
                        let matches = s
                            .pending_anim
                            .as_ref()
                            .is_some_and(|p| p.from_url && p.name == url);
                        if matches {
                            s.pending_anim = None;
                            s.pending_squash = false;
                            s.report_playback("failed", Some("asset-load"));
                            s.show_bubble(format!("远程动画加载失败：{e}"), 6000);
                            if !s.sleeping && (s.pet_image.is_none() || s.anim_name.is_empty()) {
                                s.play_idle();
                            }
                            tx.instant();
                        }
                    });
                }
            }
        });
    }

    pub(crate) fn play_click_sound(&mut self) {
        if !self.config.click_sound {
            return;
        }
        let now = Instant::now();
        if let Some(last) = self.last_click_sound
            && now.saturating_duration_since(last) < Duration::from_millis(100)
        {
            return;
        }
        self.last_click_sound = Some(now);
        if let Some(path) = &self.sound_path
            && path.exists()
        {
            platform::play_sound(path);
        }
    }

    pub(crate) fn post_playback(&self, id: &str, status: &str, reason: Option<&str>) {
        if !self.live || id.is_empty() {
            return;
        }
        let bridge = Arc::clone(&self.bridge);
        let body = match reason {
            Some(reason) => json!({ "status": status, "reason": reason }),
            None => json!({ "status": status }),
        };
        let path = format!("{ROUTE}/playback/{id}/report");
        std::thread::spawn(move || {
            let _ = bridge.post(&path, Some(body));
        });
    }

    /// 上报当前点播状态；终态（ended/failed/cancelled）上报后清掉编号，避免重复/后继误报。
    pub(crate) fn report_playback(&mut self, status: &str, reason: Option<&str>) {
        let Some(id) = self.playback_id.clone() else {
            return;
        };
        self.post_playback(&id, status, reason);
        if matches!(status, "ended" | "failed" | "cancelled") {
            self.playback_id = None;
            self.playback_reported_playing = false;
        }
    }

    /// 被新动画顶掉时取消尚未结束的点播（cancelled / superseded）。
    pub(crate) fn cancel_playback(&mut self, reason: &str) {
        if let Some(id) = self.playback_id.take() {
            self.playback_reported_playing = false;
            self.post_playback(&id, "cancelled", Some(reason));
        }
    }

    pub(crate) fn apply_sleep_names(
        &mut self,
        start: &str,
        loop_name: &str,
        end: &str,
        baseline: bool,
    ) {
        self.sleep_loop_name = loop_name.to_string();
        self.sleep_end_name = end.to_string();
        if baseline {
            self.sleeping = true;
            self.sleep_pending_loop = None;
            self.set_animation(loop_name, false);
            return;
        }
        if self.sleeping {
            // 已在睡：保持当前套，不重头播 start
            return;
        }
        self.sleeping = true;
        self.sleep_pending_loop = Some(loop_name.to_string());
        if start.is_empty() {
            self.set_animation(loop_name, false);
            self.sleep_pending_loop = None;
        } else {
            self.set_animation(start, true);
        }
    }

    pub(crate) fn wake_from_sleep(&mut self) {
        if !self.sleeping {
            return;
        }
        self.sleeping = false;
        self.sleep_pending_loop = None;
        let end = self.sleep_end_name.clone();
        if end.is_empty() {
            self.play_idle();
        } else {
            self.set_animation(&end, true);
        }
    }

    pub(crate) fn play_idle(&mut self) {
        let pool = self.config.pool("idle");
        let name = pick_random(&pool, "待机呼吸休闲");
        self.set_animation(&name, false);
    }
}
