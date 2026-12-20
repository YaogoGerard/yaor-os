use yaor_ui::{CpuPainter, Painter, Rect, text::Weight};
fn main() {
    let (w, h) = (520, 120);
    let mut buf = vec![0u8; (w * h * 4) as usize];
    {
        let mut p = CpuPainter::new(&mut buf, w, h);
        p.fill_rect(Rect { x: 0, y: 0, w, h }, 0xFF1B1B22);
        p.text("Bonjour 😀 👍🏽 🚀 ★ ▾ λ", 12, 12, 22, Weight::Regular, 0xFFF2E8DC);
        p.text("日本語 漢字 中文 한", 12, 52, 22, Weight::Regular, 0xFFF2E8DC);
        p.text("Mixte : é à ç ✓ → ♥ 🎉", 12, 88, 18, Weight::Bold, 0xFFE8862E);
    }
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for px in buf.chunks(4) { out.extend_from_slice(&[px[2], px[1], px[0]]); }
    std::fs::write(std::env::args().nth(1).unwrap(), out).unwrap();
}
