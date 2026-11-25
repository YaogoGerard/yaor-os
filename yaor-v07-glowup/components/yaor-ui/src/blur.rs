//! Flou « dual Kawase » de RÉFÉRENCE (CPU) — l'étalon des shaders GPU.
//!
//! Le flou du matériau verre (`glass.rs`) est aujourd'hui un flou boîte
//! séparable. Le chemin GPU (`yaor-gpu`) utilise le flou dual Kawase :
//! quelques passes de réduction ÷2 puis autant de passes d'agrandissement ×2
//! avec des noyaux à 5 et 8 prises bilinéaires — très peu de lectures de
//! texture pour un rayon large. Ce module est SA définition exacte :
//!
//! * échantillonnage bilinéaire, centres de texels à +0,5, bords « clamp » ;
//! * textures 8 bits par canal : chaque passe est ARRONDIE à l'octet
//!   (comme une texture RGBA8) ;
//! * noyaux et poids identiques aux fichiers `.frag` de `yaor-gpu`.
//!
//! Un test de parité (yaor-gpu) compare la sortie GPU à ce code. Le CPU reste
//! donc la référence fixe : le shader a tort tant qu'il s'en écarte.

/// Image Argb8888 (octets B,G,R,A par pixel), opaque ou non.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

impl Image {
    pub fn new(w: usize, h: usize, px: Vec<u8>) -> Image {
        assert_eq!(px.len(), w * h * 4, "taille de tampon incohérente");
        Image { w, h, px }
    }

    fn texel(&self, x: i64, y: i64) -> [f32; 4] {
        let xi = x.clamp(0, self.w as i64 - 1) as usize;
        let yi = y.clamp(0, self.h as i64 - 1) as usize;
        let i = (yi * self.w + xi) * 4;
        [self.px[i] as f32, self.px[i + 1] as f32, self.px[i + 2] as f32, self.px[i + 3] as f32]
    }

    /// Lecture bilinéaire en coordonnées normalisées (u, v), comme
    /// `texture2D` avec GL_LINEAR + CLAMP_TO_EDGE.
    pub fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let x = u * self.w as f32 - 0.5;
        let y = v * self.h as f32 - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (xi, yi) = (x0 as i64, y0 as i64);
        let (a, b, c, d) = (
            self.texel(xi, yi),
            self.texel(xi + 1, yi),
            self.texel(xi, yi + 1),
            self.texel(xi + 1, yi + 1),
        );
        let mut o = [0.0f32; 4];
        for k in 0..4 {
            let top = a[k] * (1.0 - fx) + b[k] * fx;
            let bot = c[k] * (1.0 - fx) + d[k] * fx;
            o[k] = top * (1.0 - fy) + bot * fy;
        }
        o
    }
}

fn quant(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

/// Passe de réduction ÷2 (noyau 5 prises : centre ×4 + 4 diagonales, /8).
/// `offset` : écartement des prises en texels source (1.0 = standard).
pub fn down(src: &Image, offset: f32) -> Image {
    let (dw, dh) = (src.w.div_ceil(2).max(1), src.h.div_ceil(2).max(1));
    let (tx, ty) = (offset / src.w as f32, offset / src.h as f32);
    let mut px = vec![0u8; dw * dh * 4];
    for j in 0..dh {
        for i in 0..dw {
            let (u, v) = ((i as f32 + 0.5) / dw as f32, (j as f32 + 0.5) / dh as f32);
            let c = src.sample(u, v);
            let t = [
                src.sample(u - tx, v - ty),
                src.sample(u + tx, v + ty),
                src.sample(u + tx, v - ty),
                src.sample(u - tx, v + ty),
            ];
            let o = (j * dw + i) * 4;
            for k in 0..4 {
                let s = c[k] * 4.0 + t[0][k] + t[1][k] + t[2][k] + t[3][k];
                px[o + k] = quant(s / 8.0);
            }
        }
    }
    Image { w: dw, h: dh, px }
}

/// Passe d'agrandissement ×2 vers `dw`×`dh` (noyau 8 prises, /12).
pub fn up(src: &Image, dw: usize, dh: usize, offset: f32) -> Image {
    // demi-texel source, en coordonnées normalisées
    let (hx, hy) = (0.5 * offset / src.w as f32, 0.5 * offset / src.h as f32);
    let mut px = vec![0u8; dw * dh * 4];
    for j in 0..dh {
        for i in 0..dw {
            let (u, v) = ((i as f32 + 0.5) / dw as f32, (j as f32 + 0.5) / dh as f32);
            let taps: [(f32, f32, f32); 8] = [
                (-2.0 * hx, 0.0, 1.0),
                (-hx, hy, 2.0),
                (0.0, 2.0 * hy, 1.0),
                (hx, hy, 2.0),
                (2.0 * hx, 0.0, 1.0),
                (hx, -hy, 2.0),
                (0.0, -2.0 * hy, 1.0),
                (-hx, -hy, 2.0),
            ];
            let mut s = [0.0f32; 4];
            for (dx, dy, wgt) in taps {
                let t = src.sample(u + dx, v + dy);
                for k in 0..4 {
                    s[k] += t[k] * wgt;
                }
            }
            let o = (j * dw + i) * 4;
            for k in 0..4 {
                px[o + k] = quant(s[k] / 12.0);
            }
        }
    }
    Image { w: dw, h: dh, px }
}

/// Flou dual Kawase complet : `passes` réductions puis `passes`
/// agrandissements jusqu'à la taille d'origine. Rayon effectif ≈
/// `offset · 2^passes` pixels.
pub fn dual_kawase(src: &Image, passes: u32, offset: f32) -> Image {
    let mut sizes = vec![(src.w, src.h)];
    let mut cur = src.clone();
    for _ in 0..passes {
        cur = down(&cur, offset);
        sizes.push((cur.w, cur.h));
    }
    for k in (0..passes as usize).rev() {
        let (w, h) = sizes[k];
        cur = up(&cur, w, h, offset);
    }
    cur
}

/// Couples (rayon, passes, écartement) CALIBRÉS pour que le dual Kawase
/// reproduise le flou boîte de production (`glass::Backdrop::new`) : écart
/// moyen mesuré < 1/255 sur la photo du bureau (exemple `blur_match`, grille
/// 1..5 passes × écartements 0,5..3). Le chemin GPU a ainsi le même aspect
/// que le chemin CPU, même si les algorithmes diffèrent.
const CALIBRATION: [(u32, u32, f32); 7] = [
    (4, 2, 1.25),
    (8, 3, 1.25),
    (12, 3, 2.00),
    (16, 3, 2.75),
    (24, 4, 2.00),
    (32, 5, 1.25),
    (48, 5, 2.00),
];

/// Choisit (passes, offset) pour un rayon de flou demandé en pixels (même
/// intention que `GlassParams::blur`) : le point calibré le plus proche.
pub fn plan_for_radius(radius_px: u32) -> (u32, f32) {
    if radius_px == 0 {
        return (0, 0.0);
    }
    let (_, passes, offset) = CALIBRATION
        .iter()
        .copied()
        .min_by_key(|(r, _, _)| (*r as i64 - radius_px as i64).abs())
        .unwrap();
    (passes, offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(w: usize, h: usize, bgra: [u8; 4]) -> Image {
        let mut px = Vec::with_capacity(w * h * 4);
        for _ in 0..w * h {
            px.extend_from_slice(&bgra);
        }
        Image::new(w, h, px)
    }

    #[test]
    fn un_aplat_reste_un_aplat_a_toutes_les_passes() {
        let img = flat(64, 40, [30, 90, 200, 255]);
        for passes in 1..=4 {
            let o = dual_kawase(&img, passes, 1.0);
            assert_eq!((o.w, o.h), (64, 40));
            for p in o.px.chunks_exact(4) {
                for k in 0..4 {
                    assert!((p[k] as i32 - [30, 90, 200, 255][k] as i32).abs() <= 1, "passes={passes}");
                }
            }
        }
    }

    #[test]
    fn tailles_des_passes_et_tailles_impaires() {
        let img = flat(33, 17, [1, 2, 3, 255]);
        let d = down(&img, 1.0);
        assert_eq!((d.w, d.h), (17, 9));
        let o = dual_kawase(&img, 3, 1.0);
        assert_eq!((o.w, o.h), (33, 17), "retour exact à la taille d'origine");
    }

    #[test]
    fn une_impulsion_s_etale_et_la_masse_se_conserve_a_peu_pres() {
        let (w, h) = (64usize, 64usize);
        let mut img = flat(w, h, [0, 0, 0, 255]);
        let c = (32 * w + 32) * 4;
        img.px[c] = 255;
        img.px[c + 1] = 255;
        img.px[c + 2] = 255;
        let o = dual_kawase(&img, 3, 1.0);
        let pic = o.px[c];
        assert!(pic < 80 && pic > 0, "pic abaissé : {pic}");
        let voisin = o.px[(32 * w + 36) * 4];
        assert!(voisin > 0, "énergie étalée à 4 px");
        let somme: u32 = o.px.chunks_exact(4).map(|p| p[0] as u32).sum();
        assert!((somme as i32 - 255).abs() < 140, "masse ≈ conservée : {somme}");
    }

    #[test]
    fn plus_de_passes_plus_de_flou() {
        let (w, h) = (64usize, 64usize);
        let mut img = flat(w, h, [0, 0, 0, 255]);
        for y in 28..36 {
            for x in 28..36 {
                let i = (y * w + x) * 4;
                img.px[i] = 255;
                img.px[i + 1] = 255;
                img.px[i + 2] = 255;
            }
        }
        let centre = |im: &Image| im.px[(32 * w + 32) * 4];
        assert!(centre(&dual_kawase(&img, 1, 1.0)) > centre(&dual_kawase(&img, 3, 1.0)));
    }

    #[test]
    fn symetrie_miroir_horizontale() {
        // image symétrique en x -> sortie symétrique (à 1 LSB près)
        let (w, h) = (32usize, 8usize);
        let mut img = flat(w, h, [0, 0, 0, 255]);
        for y in 0..h {
            for x in 0..w {
                let v = if x < 6 || x >= w - 6 { 255 } else { 0 };
                let i = (y * w + x) * 4;
                img.px[i] = v;
            }
        }
        let o = dual_kawase(&img, 2, 1.0);
        for x in 0..w / 2 {
            let a = o.px[(4 * w + x) * 4] as i32;
            let b = o.px[(4 * w + (w - 1 - x)) * 4] as i32;
            assert!((a - b).abs() <= 2, "x={x} : {a} vs {b}");
        }
    }

    #[test]
    fn plan_du_rayon_suit_la_calibration() {
        assert_eq!(plan_for_radius(0), (0, 0.0));
        assert_eq!(plan_for_radius(24), (4, 2.0), "point calibré exact");
        assert_eq!(plan_for_radius(22), (4, 2.0), "plus proche voisin");
        assert_eq!(plan_for_radius(500), (5, 2.0), "au-delà : dernier point");
        assert_eq!(plan_for_radius(1), (2, 1.25), "en deçà : premier point");
        // plus de rayon ne diminue jamais le nombre de passes
        let mut prev = 0;
        for r in 1..=60 {
            let (p, _) = plan_for_radius(r);
            assert!(p >= prev, "r={r}");
            prev = p;
        }
    }

    #[test]
    fn echantillonnage_bilineaire_aux_bords_et_au_centre() {
        // 2×1 : noir | blanc ; au milieu exact (u=0.5) la moyenne
        let img = Image::new(2, 1, vec![0, 0, 0, 255, 200, 200, 200, 255]);
        let m = img.sample(0.5, 0.5);
        assert!((m[0] - 100.0).abs() < 0.01);
        assert_eq!(img.sample(-1.0, 0.5)[0], 0.0, "clamp à gauche");
        assert_eq!(img.sample(2.0, 0.5)[0], 200.0, "clamp à droite");
    }
}
