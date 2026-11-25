// Diagnostic de parité (dev) : où le GPU s'écarte-t-il du CPU ?
// cargo run -p yaor-gpu --example diag
use yaor_gpu::headless::{bgra_to_rgba, rgba_to_bgra, Headless};
use yaor_ui::blur as cb;

fn main() {
    let (w, h) = (256usize, 160usize);
    let mut px = vec![0u8; w * h * 4];
    for y in 0..h { for x in 0..w {
        let i = (y * w + x) * 4;
        px[i] = (x * 255 / w) as u8; px[i + 1] = (y * 255 / h) as u8; px[i + 2] = (255 - (x + y) * 255 / (w + h)) as u8; px[i + 3] = 255;
    } }
    for k in 0..90 { let i = ((10 + k) * w + (150 + k / 2)) * 4; px[i..i + 3].copy_from_slice(&[0, 255, 0]); }
    let img = cb::Image::new(w, h, px);
    let mut gpu = Headless::new().expect("EGL");
    let tex = gpu.upload(&bgra_to_rgba(&img.px), w as i32, h as i32).unwrap();
    let passes: u32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let cpu = cb::dual_kawase(&img, passes, 1.0);
    let out = yaor_gpu::blur(&mut gpu.renderer, &gpu.programs, &tex, (w as i32, h as i32), passes, 1.0).unwrap();
    let back = rgba_to_bgra(&gpu.download(&out, w as i32, h as i32).unwrap());
    let mut errs: Vec<(i32, usize, usize, usize)> = Vec::new();
    let mut hist = [0usize; 8];
    for y in 0..h { for x in 0..w { for c in 0..3 {
        let i = (y * w + x) * 4 + c;
        let d = (cpu.px[i] as i32 - back[i] as i32).abs();
        hist[(d as usize).min(7)] += 1;
        if d > 8 { errs.push((d, x, y, c)); }
    } } }
    let (mut sg, mut n) = (0i64, 0i64);
    for i in 0..cpu.px.len() { if i % 4 != 3 { sg += back[i] as i64 - cpu.px[i] as i64; n += 1; } }
    println!("biais signé moyen (gpu - cpu) : {:.4}", sg as f64 / n as f64);
    println!("histogramme |d| 0..7+ : {:?}", hist);
    errs.sort_by(|a, b| b.cmp(a));
    for e in errs.iter().take(12) { println!("d={} x={} y={} canal={} cpu={} gpu={}", e.0, e.1, e.2, e.3, cpu.px[(e.2 * w + e.1) * 4 + e.3], back[(e.2 * w + e.1) * 4 + e.3]); }
    println!("nb erreurs >8 : {}", errs.len());
    for &(x, y) in &[(0usize, 80usize), (1, 80), (2, 80), (3, 80), (126 / 2, 80), (254, 80), (255, 80), (128, 0), (128, 1), (128, 159), (128, 158)] {
        let i = (y * w + x) * 4;
        println!("({x:3},{y:3}) cpu BGRA {:?}  gpu {:?}  src {:?}", &cpu.px[i..i + 4], &back[i..i + 4], &img.px[i..i + 4]);
    }
}
