use crate::prelude::*;

pub(crate) fn tray_icon() -> TrayIcon {
    let path = std::env::var("OC_PET_RUNE_ICON").ok();
    if let Some(p) = path
        && let Ok(bytes) = std::fs::read(p)
        && let Ok(icon) = TrayIcon::from_png(&bytes)
    {
        return icon;
    }
    let size = 32u32;
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let d = (dx * dx + dy * dy).sqrt();
            let alpha = ((10.0 - (d - 8.0).abs()).clamp(0.0, 1.0) * 255.0) as u8;
            let idx = ((y * size + x) * 4) as usize;
            pixels[idx..idx + 4].copy_from_slice(&[96, 143, 255, alpha]);
        }
    }
    TrayIcon::rgba(size, size, pixels)
}

pub(crate) fn tray_menu(shown: bool) -> Vec<TrayItem> {
    vec![
        TrayItem::action(
            "show",
            if shown {
                "隐藏桌宠"
            } else {
                "显示桌宠"
            },
        ),
        TrayItem::action("settings", "AI 设置"),
        TrayItem::action("home", "回到初始位置"),
        TrayItem::Separator,
        TrayItem::action("quit", "退出桌宠"),
    ]
}
