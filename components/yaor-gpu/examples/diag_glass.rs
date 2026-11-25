// Diagnostic du verre (dev) : où le GPU peint-il le rectangle ?
use yaor_config::presets;
use yaor_gpu::headless::{bgra_to_rgba, rgba_to_bgra, Headless};
use yaor_gpu::{glass, GlassRect};
use yaor_ui::glass::{paint, Backdrop, GlassParams, Rect};

fn bbox(px: &[u8], w: usize, h: usize) -> (usize, usize, usize, usize) {
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h { for x in 0..w {
        if px[(y * w + x) * 4 + 3] > 8 { x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y); }
    } }
    (x0, y0, x1, y1)
}

fn main() {
    let (w, h) = (256usize, 160usize);
    let mut px = vec![0u8; w * h * 4];
    for y in 0..h { for x in 0..w {
        let i = (y * w + x) * 4;
        px[i] = (x * 255 / w) as u8; px[i + 1] = (y * 255 / h) as u8; px[i + 2] = 120; px[i + 3] = 255;
    } }
    let mut gpu = Headless::new().expect("EGL");
    let tex = gpu.upload(&bgra_to_rgba(&px), w as i32, h as i32).unwrap();
    let mut p = GlassParams::from_config(&presets::glass_braise()).unwrap();
    p.grain = 0.0;
    let g = GlassRect { x: 24, y: 12, w: 160, h: 56, radius: 12, origin: (0, 0) };
    let bd = Backdrop::from_blurred(&px, w as i32, h as i32, p.saturation);
    let mut cv = vec![0u8; w * h * 4];
    paint(&mut cv, w as i32, h as i32, Rect { x: g.x, y: g.y, w: g.w, h: g.h }, g.radius, g.origin, &bd, &p, true);
    let out = glass(&mut gpu.renderer, &gpu.programs, &tex, (w as i32, h as i32), (w as i32, h as i32), g, &p).unwrap();
    let back = rgba_to_bgra(&gpu.download(&out, w as i32, h as i32).unwrap());
    println!("bbox CPU (x0,y0,x1,y1) = {:?}", bbox(&cv, w, h));
    println!("bbox GPU (x0,y0,x1,y1) = {:?}", bbox(&back, w, h));
    for &(x, y) in &[(100usize, 40usize), (100, 12), (100, 67), (24, 40), (183, 40)] {
        let i = (y * w + x) * 4;
        println!("({x:3},{y:3}) cpu {:?} gpu {:?}", &cv[i..i + 4], &back[i..i + 4]);
    }
}
