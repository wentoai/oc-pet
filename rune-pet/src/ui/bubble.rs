use crate::constants::*;
use crate::platform;
use crate::prelude::*;
use crate::state::*;

impl PetState {
    pub(crate) fn show_bubble(&mut self, text: impl Into<String>, duration_ms: u64) {
        let txt = text.into();
        let trimmed = txt.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        self.bubble_seq = self.bubble_seq.wrapping_add(1);
        self.bubble_text = trimmed;
        self.bubble_image = None;
        self.bubble_until = Some(Instant::now() + Duration::from_millis(duration_ms));
        self.update_bubble_pos();
        if let Some(bw) = &self.bubble_window {
            bw.show();
        }
    }

    pub(crate) fn hide_bubble(&mut self) {
        self.bubble_seq = self.bubble_seq.wrapping_add(1);
        self.bubble_text.clear();
        self.bubble_image = None;
        self.bubble_until = None;
        if let Some(bw) = &self.bubble_window {
            bw.hide();
        }
    }

    pub(crate) fn load_bubble_meme(&mut self, name: String, seq: u64) {
        if name.is_empty() || !self.live {
            return;
        }
        let bridge = Arc::clone(&self.bridge);
        let app = self.app.clone();
        let encoded: String = name
            .bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect();
        let path = format!("{ROUTE}/pic/memes/main/{encoded}.png");
        std::thread::spawn(move || {
            let Ok(resp) = bridge.get(&path) else { return };
            let Some(file) = resp.file else { return };
            app.update(move |s, _| {
                if s.bubble_seq != seq {
                    return;
                }
                if let Some(cache) = &s.cache {
                    s.bubble_image = Some(cache.file(&file, 120.0, 2.0));
                    s.update_bubble_pos();
                }
            });
        });
    }

    pub(crate) fn load_bubble_image_url(&mut self, url: String, seq: u64) {
        if url.is_empty() {
            return;
        }
        let app = self.app.clone();
        std::thread::spawn(move || {
            let Ok(bytes) = platform::http_get(&url) else {
                return;
            };
            app.update(move |s, tx| {
                if s.bubble_seq != seq {
                    return;
                }
                if let Some(cache) = &s.cache {
                    s.bubble_image = Some(cache.load(bytes));
                    s.update_bubble_pos();
                    tx.instant();
                }
            });
        });
    }
}

pub(crate) fn bubble_view(s: &PetState, cx: &mut Cx<PetState>) -> El {
    let dark = cx.system_dark();
    let t = tok::theme(dark);
    if s.bubble_text.is_empty() {
        return el();
    }
    let mut card = col()
        .key("bubble-card")
        .gap(6.0)
        .items_center()
        .padding(space::S3)
        .radius(radius::LG)
        .fill(if dark {
            Color {
                r: 0.12,
                g: 0.13,
                b: 0.16,
                a: 0.94,
            }
        } else {
            Color {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.94,
            }
        })
        .border(1.0, t.card_border);
    if let Some(image) = &s.bubble_image {
        card = card.child(
            el().key("bubble-image")
                .size(140.0, 100.0)
                .radius(radius::SM)
                .pixels_fit(image.pixels(), SurfaceFit::Fit),
        );
    }
    card = card.child(
        text(s.bubble_text.clone())
            .font(type_::BODY)
            .color(t.text)
            .max_w(340.0),
    );
    col()
        .key("bubble-root")
        .w_full()
        .h_full()
        .center()
        .child(card)
}
