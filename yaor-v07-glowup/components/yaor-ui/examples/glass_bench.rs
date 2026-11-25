// Mesure du coût CPU du flou de fond (dev) :
//   cargo run --release -p yaor-ui --example glass_bench -- [largeur hauteur rayon]
// Affiche temps et pic de mémoire résidente (VmHWM) de chaque variante.
use std::time::Instant;
use yaor_ui::blur::{dual_kawase, plan_for_radius, Image};
use yaor_ui::glass::{procedural_backdrop, Backdrop};

fn hwm_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmHWM")).map(|l| l.to_string()))
        .and_then(|l| l.split_whitespace().nth(1).and_then(|v| v.parse().ok()))
        .unwrap_or(0)
}
fn rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmRSS")).map(|l| l.to_string()))
        .and_then(|l| l.split_whitespace().nth(1).and_then(|v| v.parse().ok()))
        .unwrap_or(0)
}

fn main() {
    let a: Vec<i32> = std::env::args().skip(1).filter_map(|s| s.parse().ok()).collect();
    let (w, h, r) = (a.first().copied().unwrap_or(1920), a.get(1).copied().unwrap_or(1080), a.get(2).copied().unwrap_or(24) as u32);
    let wall = procedural_backdrop(w, h, 0xFFFF7A1A);
    println!("fond {w}x{h} ({} Mo), rayon {r}; RSS de départ {} Mo", wall.len() / 1_048_576, rss_kb() / 1024);

    let t = Instant::now();
    let bd = Backdrop::new(&wall, w, h, r, 1.4);
    println!("Backdrop::new (flou boîte, ÷4)  : {:>7.1} ms ; RSS {} Mo, pic {} Mo", t.elapsed().as_secs_f64() * 1e3, rss_kb() / 1024, hwm_kb() / 1024);
    let _ = bd.sample(10, 10);
    drop(bd);

    let (passes, offset) = plan_for_radius(r);
    let img = Image::new(w as usize, h as usize, wall.clone());
    let t = Instant::now();
    let out = dual_kawase(&img, passes, offset);
    println!("dual_kawase passes={passes} off={offset:.2} : {:>7.1} ms ; RSS {} Mo, pic {} Mo", t.elapsed().as_secs_f64() * 1e3, rss_kb() / 1024, hwm_kb() / 1024);
    std::hint::black_box(&out);
}
