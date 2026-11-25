// Planche des icônes v0.7 (dev) : cargo run -p yaor-ui --example icon_sheet -- out.ppm
use yaor_ui::icons::{app_style, draw_icon, draw_tile, Icon};
use yaor_ui::text::{self, Weight};
fn main() {
    let out_path = std::env::args().nth(1).unwrap_or_else(|| "icons.ppm".into());
    let all: [(Icon, &str); 30] = [
        (Icon::Folder, "Folder"), (Icon::Terminal, "Terminal"), (Icon::Globe, "Globe"), (Icon::Document, "Document"),
        (Icon::Gear, "Gear"), (Icon::Layers, "Layers"), (Icon::Music, "Music"), (Icon::Calc, "Calc"),
        (Icon::Wifi, "Wifi"), (Icon::WifiOff, "WifiOff"), (Icon::Volume, "Volume"), (Icon::VolumeMute, "Mute"),
        (Icon::Sun, "Sun"), (Icon::Battery(70), "Battery"), (Icon::Bell, "Bell"), (Icon::Moon, "Moon"),
        (Icon::Search, "Search"), (Icon::Power, "Power"), (Icon::Lock, "Lock"), (Icon::Close, "Close"),
        (Icon::Plus, "Plus"), (Icon::Check, "Check"), (Icon::ChevronRight, "ChevR"), (Icon::ChevronDown, "ChevD"),
        (Icon::Grid, "Grid"), (Icon::Window, "Window"), (Icon::Sliders, "Sliders"), (Icon::User, "User"),
        (Icon::Home, "Home"), (Icon::Image, "Image"),
    ];
    let (cols, cell) = (10, 96);
    let (w, h) = (cols * cell, 3 * cell + 130);
    let mut px = vec![0u8; (w * h * 4) as usize];
    for p in px.chunks_exact_mut(4) { p[0] = 18; p[1] = 14; p[2] = 11; p[3] = 255; }
    for (i, (ic, name)) in all.iter().enumerate() {
        let (cx, cy) = ((i as i32 % cols) * cell, (i as i32 / cols) * cell);
        draw_icon(&mut px, w, h, *ic, cx + 24, cy + 10, 48, 0xFFF4F1EC);
        let tw = text::text_width(name, 10, Weight::Regular);
        text::draw_text(&mut px, w, h, name, cx + (cell - tw) / 2, cy + 68, 10, Weight::Regular, 0xFF98A0B3);
    }
    // tuiles d'application + tailles
    let y0 = 3 * cell + 6;
    for (i, id) in ["yaor-files", "yaor-term", "yaor-settings", "yaor-center", "yaor-launcher", "firefox", "gimp", "vlc"].iter().enumerate() {
        draw_tile(&mut px, w, h, 14 + i as i32 * 74, y0, 64, app_style(id), 0xFFFFFFFF);
    }
    for (i, s) in [14, 16, 20, 24, 32].iter().enumerate() {
        draw_icon(&mut px, w, h, Icon::Wifi, 640 + i as i32 * 44, y0 + 6, *s, 0xFFF4F1EC);
        draw_icon(&mut px, w, h, Icon::Bell, 640 + i as i32 * 44, y0 + 46, *s, 0xFFFF7A1A);
    }
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for p in px.chunks_exact(4) { out.extend_from_slice(&[p[2], p[1], p[0]]); }
    std::fs::write(out_path, out).unwrap();
}
