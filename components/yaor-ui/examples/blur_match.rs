// Calibrage (dev) : quel couple (passes, écartement) du dual Kawase imite le
// flou boîte de production (`Backdrop::new`) pour un rayon donné ?
//   cargo run --release -p yaor-ui --example blur_match -- fond.bgra 1280 720
use yaor_ui::blur::{dual_kawase, Image};
use yaor_ui::glass::Backdrop;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (path, w, h) = (a[0].clone(), a[1].parse::<i32>().unwrap(), a[2].parse::<i32>().unwrap());
    let wall = std::fs::read(&path).expect("fond");
    let img = Image::new(w as usize, h as usize, wall.clone());
    for r in [4u32, 8, 12, 16, 24, 32, 48] {
        let bd = Backdrop::new(&wall, w, h, r, 1.0);
        let mut best: Option<(f64, u32, f32)> = None;
        for passes in 1..=5u32 {
            for k in 2..=12 {
                let off = k as f32 * 0.25;
                let kw = dual_kawase(&img, passes, off);
                let mut sum = 0u64;
                let mut n = 0u64;
                for y in (0..h).step_by(7) { for x in (0..w).step_by(7) {
                    let c = bd.sample(x, y);
                    let i = ((y * w + x) * 4) as usize;
                    for k in 0..3 { sum += (c[k] - kw.px[i + k] as f32).abs() as u64; n += 1; }
                } }
                let d = sum as f64 / n as f64;
                if best.map_or(true, |b| d < b.0) { best = Some((d, passes, off)); }
            }
        }
        let b = best.unwrap();
        println!("rayon {r:>2} : meilleur = passes {} offset {:.2} (écart moyen {:.2} / 255)", b.1, b.2, b.0);
    }
}
