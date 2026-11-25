// Échantillon typographique (dev) : cargo run -p yaor-ui --example zoom -- out.ppm
use yaor_ui::text::{self, Weight};
fn main() {
    let out_path = std::env::args().nth(1).unwrap_or_else(|| "zoom.ppm".into());
    let (w, h) = (760, 160);
    let mut px = vec![0u8; (w * h * 4) as usize];
    for p in px.chunks_exact_mut(4) {
        p[0] = 20; p[1] = 16; p[2] = 14; p[3] = 255;
    }
    text::draw_text(&mut px, w, h, "YAOR OS  Réglages Éditeur", 8, 6, 34, Weight::Bold, 0xFFFFFFFF);
    text::draw_text(&mut px, w, h, "Rechercher une application… oOeaB8%0@ gjpqy", 8, 56, 15, Weight::Regular, 0xFFF4F1EC);
    text::draw_text(&mut px, w, h, "Notifications · Centre de contrôle · Luminosité 82 %", 8, 84, 12, Weight::Regular, 0xFF98A0B3);
    text::draw_text(&mut px, w, h, "ÉPINGLÉES  RÉCENTS  SYSTÈME", 8, 108, 10, Weight::Bold, 0xFF98A0B3);
    text::draw_text(&mut px, w, h, "Le bureau YAOR — rapide, hors-ligne. çà ù ô ï « »", 8, 128, 13, Weight::Regular, 0xFFFFFFFF);
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for p in px.chunks_exact(4) { out.extend_from_slice(&[p[2], p[1], p[0]]); }
    std::fs::write(out_path, out).unwrap();
}
