//! Banc de PARITÉ CPU ↔ GPU : exécute les shaders pour de vrai (EGL headless)
//! et les compare au code CPU de référence de `yaor-ui`.
//!
//! Sans EGL utilisable, le test s'IGNORE en imprimant « GPU-PARITY: SKIP » —
//! jamais un vert silencieux. Avec EGL (llvmpipe ou GPU), il imprime
//! « GPU-PARITY: PASS » et les écarts mesurés (jetons pour la QA).

use yaor_gpu::headless::{bgra_to_rgba, rgba_to_bgra, Headless};
use yaor_gpu::{blur, glass, GlassRect};
use yaor_ui::blur as cpu_blur;
use yaor_ui::glass::{paint, Backdrop, GlassParams, Rect};
use yaor_config::presets;

const W: usize = 256;
const H: usize = 160;

/// Image de test ASYMÉTRIQUE (dégradé + aplats + point + diagonale) : un
/// retournement vertical/horizontal ou une erreur de coordonnées se voit.
fn test_image() -> cpu_blur::Image {
    let mut px = vec![0u8; W * H * 4];
    for y in 0..H {
        for x in 0..W {
            let i = (y * W + x) * 4;
            let (b, g, r) = (
                (x * 255 / W) as u8,
                (y * 255 / H) as u8,
                (255 - (x + y) * 255 / (W + H)) as u8,
            );
            px[i] = b;
            px[i + 1] = g;
            px[i + 2] = r;
            px[i + 3] = 255;
        }
    }
    let mut fill = |x0: usize, y0: usize, w: usize, h: usize, bgr: [u8; 3]| {
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                let i = (y * W + x) * 4;
                px[i..i + 3].copy_from_slice(&bgr);
            }
        }
    };
    fill(20, 14, 60, 30, [20, 40, 240]); // rouge en haut à gauche
    fill(170, 100, 50, 40, [240, 200, 30]); // cyan en bas à droite
    fill(120, 70, 6, 6, [255, 255, 255]); // point blanc
    for k in 0..90 {
        let i = ((10 + k) * W + (150 + k / 2)) * 4;
        px[i..i + 3].copy_from_slice(&[0, 255, 0]);
    }
    cpu_blur::Image::new(W, H, px)
}

struct Diff {
    mean: f64,
    max: i32,
}

fn diff(a: &[u8], b: &[u8]) -> Diff {
    assert_eq!(a.len(), b.len());
    let mut sum = 0u64;
    let mut max = 0;
    for (x, y) in a.iter().zip(b) {
        let d = (*x as i32 - *y as i32).abs();
        sum += d as u64;
        max = max.max(d);
    }
    Diff { mean: sum as f64 / a.len() as f64, max }
}

#[test]
fn le_gpu_reproduit_le_cpu() {
    let mut gpu = match Headless::new() {
        Ok(g) => g,
        Err(e) => {
            println!("GPU-PARITY: SKIP ({e})");
            return;
        }
    };
    println!(
        "GPU-PARITY: périphérique {}",
        if gpu.software { "logiciel (llvmpipe)" } else { "matériel" }
    );
    let img = test_image();
    let src_tex = gpu.upload(&bgra_to_rgba(&img.px), W as i32, H as i32).expect("upload");

    // --- 1) flou dual Kawase : GPU vs CPU --------------------------------
    for (passes, offset) in [(1u32, 1.0f32), (2, 1.0), (3, 1.5), (4, 1.0)] {
        let cpu = cpu_blur::dual_kawase(&img, passes, offset);
        let out = blur(&mut gpu.renderer, &gpu.programs, &src_tex, (W as i32, H as i32), passes, offset)
            .expect("blur gpu");
        let back = rgba_to_bgra(&gpu.download(&out, W as i32, H as i32).expect("download"));
        let d = diff(&cpu.px, &back);
        println!("GPU-PARITY: blur passes={passes} offset={offset} : moyen {:.3} max {}", d.mean, d.max);
        // Tolérance PAR PASSE (2·passes passes de rendu au total). Le CPU
        // filtre en flottant ; le pilote filtre en virgule fixe 8 bits et
        // arrondit autrement : ~0,2 niveau de biais par passe (mesuré sur
        // llvmpipe), cumulatif. Une erreur de LOGIQUE (noyau, poids, bords,
        // orientation) donne des dizaines de niveaux — jamais 1 ou 2. Pour
        // éliminer l'accumulation en production : textures intermédiaires
        // RGBA16F (GL_EXT_color_buffer_half_float) — voir docs/GL-PREPARATION.md.
        let n = (2 * passes) as f64;
        assert!(d.mean <= 0.25 * n + 0.3, "blur passes={passes} : écart moyen {:.3}", d.mean);
        assert!(d.max as f64 <= 1.5 * n + 2.0, "blur passes={passes} : écart max {}", d.max);
    }

    // --- 2) verre : même fond flouté en entrée des deux côtés -------------
    let blurred = cpu_blur::dual_kawase(&img, 3, 1.5);
    let bd_tex = gpu.upload(&bgra_to_rgba(&blurred.px), W as i32, H as i32).expect("upload fond");
    let cfg = presets::glass_braise();
    let mut params = GlassParams::from_config(&cfg).expect("verre");
    params.grain = 0.0; // le grain GPU utilise un autre hash (documenté)

    let cas: [(&str, GlassRect); 4] = [
        ("plein cadre", GlassRect { x: 0, y: 0, w: W as i32, h: H as i32, radius: 14, origin: (0, 0) }),
        ("encart", GlassRect { x: 24, y: 12, w: 160, h: 56, radius: 12, origin: (0, 0) }),
        ("origine décalée", GlassRect { x: 10, y: 8, w: 120, h: 40, radius: 16, origin: (40, 30) }),
        ("barre fine", GlassRect { x: 0, y: 100, w: W as i32, h: 28, radius: 14, origin: (0, 0) }),
    ];
    for (nom, g) in cas {
        let bd = Backdrop::from_blurred(&blurred.px, W as i32, H as i32, params.saturation);
        let mut cv = vec![0u8; W * H * 4];
        paint(
            &mut cv, W as i32, H as i32,
            Rect { x: g.x, y: g.y, w: g.w, h: g.h },
            g.radius, g.origin, &bd, &params, true,
        );
        let out = glass(&mut gpu.renderer, &gpu.programs, &bd_tex, (W as i32, H as i32), (W as i32, H as i32), g, &params)
            .expect("glass gpu");
        let back = rgba_to_bgra(&gpu.download(&out, W as i32, H as i32).expect("download"));
        let d = diff(&cv, &back);
        println!("GPU-PARITY: verre « {nom} » : moyen {:.3} max {}", d.mean, d.max);
        assert!(d.mean < 0.6, "verre {nom} : écart moyen {:.3}", d.mean);
        assert!(d.max <= 8, "verre {nom} : écart max {}", d.max);
    }

    // --- 3) ASPECT : chemin GPU complet vs chemin CPU de PRODUCTION --------
    // (flou boîte `Backdrop::new` + `paint`), avec le couple Kawase calibré.
    // Les algorithmes diffèrent : on exige un aspect équivalent, pas l'égalité.
    for radius in [12u32, 24] {
        let (passes, offset) = cpu_blur::plan_for_radius(radius);
        let mut p = params;
        p.blur = radius;
        let g = GlassRect { x: 24, y: 20, w: 200, h: 90, radius: 14, origin: (0, 0) };
        let bd = Backdrop::new(&img.px, W as i32, H as i32, p.blur, p.saturation);
        let mut cv = vec![0u8; W * H * 4];
        paint(&mut cv, W as i32, H as i32, Rect { x: g.x, y: g.y, w: g.w, h: g.h }, g.radius, g.origin, &bd, &p, true);
        let blurred_gpu = blur(&mut gpu.renderer, &gpu.programs, &src_tex, (W as i32, H as i32), passes, offset).expect("blur");
        let out = glass(&mut gpu.renderer, &gpu.programs, &blurred_gpu, (W as i32, H as i32), (W as i32, H as i32), g, &p).expect("glass");
        let back = rgba_to_bgra(&gpu.download(&out, W as i32, H as i32).expect("download"));
        let d = diff(&cv, &back);
        println!("GPU-PARITY: aspect rayon {radius} (kawase {passes}x{offset}) : moyen {:.3} max {}", d.mean, d.max);
        assert!(d.mean < 2.5, "aspect rayon {radius} : écart moyen {:.3}", d.mean);
    }
    println!("GPU-PARITY: PASS");
}
