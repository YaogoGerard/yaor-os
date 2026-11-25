// Banc GPU (spike) : temps du flou dual Kawase + verre, sur le GL disponible.
//   cargo run --release -p yaor-gpu --example gpu_bench -- [largeur hauteur rayon]
// ATTENTION : sur llvmpipe (CPU logiciel) les temps NE SONT PAS représentatifs
// d'un GPU — ils servent seulement à détecter une régression grossière et à
// vérifier que la chaîne tourne. Mesurer sur le matériel cible pour décider.
use std::time::Instant;
use yaor_config::presets;
use yaor_gpu::headless::{bgra_to_rgba, Headless};
use yaor_gpu::{blur, glass, GlassRect};
use yaor_ui::blur::plan_for_radius;
use yaor_ui::glass::{procedural_backdrop, GlassParams};

fn rss_mb() -> u64 {
    std::fs::read_to_string("/proc/self/status").ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmRSS")).map(|l| l.to_string()))
        .and_then(|l| l.split_whitespace().nth(1).and_then(|v| v.parse::<u64>().ok()))
        .unwrap_or(0) / 1024
}

fn main() {
    let a: Vec<i32> = std::env::args().skip(1).filter_map(|s| s.parse().ok()).collect();
    let (w, h, r) = (a.first().copied().unwrap_or(1920), a.get(1).copied().unwrap_or(1080), a.get(2).copied().unwrap_or(24) as u32);
    let mut gpu = match Headless::new() {
        Ok(g) => g,
        Err(e) => { println!("GPU-BENCH: SKIP ({e})"); return; }
    };
    println!("GPU-BENCH: {w}x{h} rayon {r} sur périphérique {}", if gpu.software { "LOGICIEL (llvmpipe) - non représentatif" } else { "matériel" });
    let wall = bgra_to_rgba(&procedural_backdrop(w, h, 0xFFFF7A1A));
    let (passes, offset) = plan_for_radius(r);
    let params = GlassParams::from_config(&presets::glass_braise()).unwrap();
    let rss0 = rss_mb();

    let t = Instant::now();
    let tex = gpu.upload(&wall, w, h).unwrap();
    println!("GPU-BENCH: upload fond           : {:>7.1} ms", t.elapsed().as_secs_f64() * 1e3);
    for run in 0..3 {
        let t = Instant::now();
        let b = blur(&mut gpu.renderer, &gpu.programs, &tex, (w, h), passes, offset).unwrap();
        let _ = gpu.download(&b, 1, 1); // force la fin du travail GPU
        println!("GPU-BENCH: flou {passes}x{offset:.2} (essai {run}) : {:>7.1} ms", t.elapsed().as_secs_f64() * 1e3);
        if run == 2 {
            let t = Instant::now();
            let g = GlassRect { x: 0, y: h - 72, w, h: 72, radius: 14, origin: (0, 0) };
            let o = glass(&mut gpu.renderer, &gpu.programs, &b, (w, h), (w, h), g, &params).unwrap();
            let _ = gpu.download(&o, 1, 1);
            println!("GPU-BENCH: verre pleine largeur 72 px : {:>7.1} ms", t.elapsed().as_secs_f64() * 1e3);
        }
    }
    println!("GPU-BENCH: RSS {} Mo -> {} Mo (le fond CPU peut être libéré après l'upload)", rss0, rss_mb());
}
