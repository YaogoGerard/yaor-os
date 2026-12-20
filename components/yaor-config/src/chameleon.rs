//! Moteur « Caméléon » : dérive toute la palette du bureau depuis une image
//! (le fond d'écran) ou depuis un accent imposé.
//!
//! Calcul pur (aucune dépendance image) : l'appelant fournit des pixels RGBA.
//! Espace de travail Oklab/OKLCH (teinte perceptuelle), rampes tonales façon
//! « Material You », et **contraste WCAG garanti** pour le texte et l'accent.
//!
//! Chaîne : pixels → [`analyze_rgba`] → [`Analysis`] → [`derive`] → [`Tokens`]
//! → [`Tokens::apply`] (écrase les couleurs de `[theme]` en mémoire ; le
//! fichier de l'utilisateur n'est jamais réécrit).

use crate::ThemeConfig;

/// Teinte (degrés OKLCH) de repli : l'ambre « Braise » de la marque, utilisé
/// quand l'image est neutre (niveaux de gris) ou illisible.
pub const FALLBACK_HUE: f64 = 58.0;
/// Chroma d'accent de repli.
const FALLBACK_CHROMA: f64 = 0.15;

/// Mode demandé (`[chameleon] mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Clair si le fond d'écran est lumineux, sombre sinon.
    Auto,
    Dark,
    Light,
}

impl Mode {
    pub fn parse(s: &str) -> Mode {
        match s.trim().to_ascii_lowercase().as_str() {
            "dark" | "sombre" => Mode::Dark,
            "light" | "clair" => Mode::Light,
            _ => Mode::Auto,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Auto => "auto",
            Mode::Dark => "dark",
            Mode::Light => "light",
        }
    }
}

// ---------------------------------------------------------------------------
// Couleur : sRGB <-> Oklab / OKLCH
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lch {
    pub l: f64,
    pub c: f64,
    /// Degrés 0..360.
    pub h: f64,
}

fn to_lin(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn from_lin(v: f64) -> f64 {
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// sRGB 8 bits → OKLCH.
pub fn rgb_to_lch(r: u8, g: u8, b: u8) -> Lch {
    let (r, g, b) = (to_lin(r as f64 / 255.0), to_lin(g as f64 / 255.0), to_lin(b as f64 / 255.0));
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let ll = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let bb = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    let c = (a * a + bb * bb).sqrt();
    let mut h = bb.atan2(a).to_degrees();
    if h < 0.0 {
        h += 360.0;
    }
    Lch { l: ll, c, h }
}

/// OKLCH → sRGB linéaire (non borné) ; sert au test de gamut.
fn lch_to_lin(c: Lch) -> [f64; 3] {
    let (a, b) = (c.c * c.h.to_radians().cos(), c.c * c.h.to_radians().sin());
    let l = (c.l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m = (c.l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s = (c.l - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    ]
}

fn in_gamut(c: Lch) -> bool {
    lch_to_lin(c).iter().all(|v| *v >= -0.0005 && *v <= 1.0005)
}

/// OKLCH → 0xFFRRGGBB, chroma réduite si nécessaire pour rester dans le
/// gamut sRGB (la teinte et la clarté sont conservées).
pub fn lch_to_argb(mut c: Lch) -> u32 {
    c.l = c.l.clamp(0.0, 1.0);
    if !in_gamut(c) {
        let (mut lo, mut hi) = (0.0, c.c);
        for _ in 0..24 {
            let mid = (lo + hi) / 2.0;
            if in_gamut(Lch { c: mid, ..c }) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        c.c = lo;
    }
    let lin = lch_to_lin(c);
    let q = |v: f64| (from_lin(v.clamp(0.0, 1.0)) * 255.0).round() as u32;
    0xFF00_0000 | (q(lin[0]) << 16) | (q(lin[1]) << 8) | q(lin[2])
}

/// Luminance relative WCAG d'une couleur 0xAARRGGBB.
pub fn luminance(c: u32) -> f64 {
    let ch = |s: u32| to_lin(((c >> s) & 0xFF) as f64 / 255.0);
    0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
}

/// Rapport de contraste WCAG 2.x (1..21).
pub fn contrast(a: u32, b: u32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn lch_of(c: u32) -> Lch {
    rgb_to_lch((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// Ajuste la clarté de `fg` (teinte/chroma gardées) jusqu'à atteindre
/// `min` contre **chaque** fond de `bgs`, en s'éloignant des fonds.
pub fn ensure_contrast(fg: u32, bgs: &[u32], min: f64) -> u32 {
    let ok = |c: u32| bgs.iter().all(|b| contrast(c, *b) >= min);
    if ok(fg) {
        return fg;
    }
    let base = lch_of(fg);
    let avg_bg: f64 = bgs.iter().map(|b| luminance(*b)).sum::<f64>() / bgs.len().max(1) as f64;
    let dir = if avg_bg < 0.4 { 1.0 } else { -1.0 };
    let mut l = base.l;
    for _ in 0..120 {
        l += dir * 0.01;
        if !(0.0..=1.0).contains(&l) {
            break;
        }
        let cand = lch_to_argb(Lch { l, ..base });
        if ok(cand) {
            return cand;
        }
    }
    // Dernier recours : noir ou blanc, selon le fond.
    if dir > 0.0 { 0xFFFF_FFFF } else { 0xFF00_0000 }
}

fn hex(c: u32) -> String {
    format!("#{:06X}", c & 0x00FF_FFFF)
}

// ---------------------------------------------------------------------------
// Analyse d'image
// ---------------------------------------------------------------------------

/// Résumé d'une image : ce dont la dérivation a besoin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Analysis {
    /// Teinte dominante (degrés OKLCH).
    pub hue: f64,
    /// Chroma représentatif des pixels de la teinte dominante.
    pub chroma: f64,
    /// Clarté Oklab moyenne (0 noir … 1 blanc).
    pub mean_l: f64,
    /// Vrai si l'image est assez colorée pour imposer sa teinte.
    pub colorful: bool,
}

impl Analysis {
    /// Analyse de repli (image absente/illisible/neutre) : ambre de marque,
    /// fond sombre.
    pub const NEUTRAL: Analysis = Analysis {
        hue: FALLBACK_HUE,
        chroma: FALLBACK_CHROMA,
        mean_l: 0.30,
        colorful: false,
    };

    /// Sérialisation compacte pour le cache disque.
    pub fn to_line(&self) -> String {
        format!("{:.3} {:.4} {:.4} {}", self.hue, self.chroma, self.mean_l, self.colorful as u8)
    }

    pub fn from_line(s: &str) -> Option<Analysis> {
        let mut it = s.split_whitespace();
        let hue: f64 = it.next()?.parse().ok()?;
        let chroma: f64 = it.next()?.parse().ok()?;
        let mean_l: f64 = it.next()?.parse().ok()?;
        let colorful = it.next()? == "1";
        if !(hue.is_finite() && chroma.is_finite() && mean_l.is_finite()) {
            return None;
        }
        Some(Analysis { hue, chroma, mean_l, colorful })
    }
}

const BINS: usize = 36;
/// Nombre cible d'échantillons par image (grille régulière).
const SAMPLES: usize = 4096;

/// Analyse une image RGBA8 (`w*h*4` octets). Robuste : image vide ou
/// transparente → [`Analysis::NEUTRAL`].
pub fn analyze_rgba(w: u32, h: u32, data: &[u8]) -> Analysis {
    let (w, h) = (w as usize, h as usize);
    if w == 0 || h == 0 || data.len() < w * h * 4 {
        return Analysis::NEUTRAL;
    }
    let step = (((w * h) as f64 / SAMPLES as f64).sqrt().ceil() as usize).max(1);
    let mut weight = [0.0f64; BINS];
    let mut sx = [0.0f64; BINS];
    let mut sy = [0.0f64; BINS];
    let mut sc = [0.0f64; BINS];
    let (mut sum_l, mut n) = (0.0, 0usize);
    let mut y = step / 2;
    while y < h {
        let mut x = step / 2;
        while x < w {
            let i = (y * w + x) * 4;
            if data[i + 3] >= 128 {
                let lch = rgb_to_lch(data[i], data[i + 1], data[i + 2]);
                sum_l += lch.l;
                n += 1;
                // Les tons moyens et saturés portent la « couleur » de l'image.
                let mid = (1.0 - ((lch.l - 0.62) / 0.5).powi(2)).max(0.0);
                let wgt = lch.c * lch.c * mid;
                let b = ((lch.h / 360.0 * BINS as f64) as usize).min(BINS - 1);
                weight[b] += wgt;
                sx[b] += wgt * lch.h.to_radians().cos();
                sy[b] += wgt * lch.h.to_radians().sin();
                sc[b] += wgt * lch.c;
            }
            x += step;
        }
        y += step;
    }
    if n == 0 {
        return Analysis::NEUTRAL;
    }
    let mean_l = sum_l / n as f64;
    // Pic de l'histogramme lissé (noyau 3 bins, circulaire).
    let smooth = |b: usize| weight[(b + BINS - 1) % BINS] + 2.0 * weight[b] + weight[(b + 1) % BINS];
    let peak = (0..BINS).max_by(|a, b| smooth(*a).total_cmp(&smooth(*b))).unwrap_or(0);
    let (mut vx, mut vy, mut vw, mut vc) = (0.0, 0.0, 0.0, 0.0);
    for d in [BINS - 1, 0, 1] {
        let b = (peak + d) % BINS;
        vx += sx[b];
        vy += sy[b];
        vw += weight[b];
        vc += sc[b];
    }
    let total: f64 = weight.iter().sum();
    // Seuil : colorfulness moyenne pondérée (≈ chroma² moyen).
    let colorful = vw > 0.0 && total / n as f64 > 0.0006;
    if !colorful {
        return Analysis { mean_l, ..Analysis::NEUTRAL };
    }
    let mut hue = vy.atan2(vx).to_degrees();
    if hue < 0.0 {
        hue += 360.0;
    }
    Analysis { hue, chroma: vc / vw, mean_l, colorful: true }
}

// ---------------------------------------------------------------------------
// Dérivation de la palette
// ---------------------------------------------------------------------------

/// Résultat : tous les jetons du thème, en 0xFFRRGGBB.
#[derive(Debug, Clone, PartialEq)]
pub struct Tokens {
    pub light: bool,
    pub accent: u32,
    pub accent_light: u32,
    pub accent_dark: u32,
    pub accent_deep: u32,
    pub panel_bg: u32,
    pub button_bg: u32,
    pub surface: u32,
    pub surface_content: u32,
    pub surface_elevated: u32,
    pub surface_card: u32,
    pub text_fg: u32,
    pub text_gray: u32,
    pub text_muted: u32,
    pub separator: u32,
    pub ok: u32,
    pub warn: u32,
    pub danger: u32,
    pub glass_tint: u32,
}

/// Mode effectif (clair ?) pour une demande et une analyse.
pub fn resolve_light(mode: Mode, a: &Analysis) -> bool {
    match mode {
        Mode::Light => true,
        Mode::Dark => false,
        Mode::Auto => a.mean_l >= 0.70,
    }
}

/// Dérive la palette. `vibrance` multiplie la chroma de l'accent (0..1.5).
/// `accent_override` impose la couleur d'accent (teinte, chroma) à la place
/// de celle de l'image.
pub fn derive(a: &Analysis, light: bool, vibrance: f64, accent_override: Option<u32>) -> Tokens {
    let vib = if vibrance.is_finite() { vibrance.clamp(0.0, 1.5) } else { 1.0 };
    let (hue, chroma) = match accent_override {
        Some(c) => {
            let l = lch_of(c);
            // Un accent gris n'a pas de teinte exploitable : repli marque.
            if l.c < 0.02 { (FALLBACK_HUE, FALLBACK_CHROMA) } else { (l.h, l.c) }
        }
        None => (a.hue, a.chroma),
    };
    let ac = if accent_override.is_some() {
        (chroma * vib).clamp(0.06, 0.20)
    } else {
        (chroma * 1.15 * vib).clamp(0.09, 0.19)
    };
    // Neutres légèrement teintés par l'accent.
    let nc = 0.008 + 0.012 * (ac / 0.15).min(1.0);
    let n = |l: f64, k: f64| lch_to_argb(Lch { l, c: nc * k, h: hue });
    let acc = |l: f64, k: f64| lch_to_argb(Lch { l, c: ac * k, h: hue });

    let (panel_bg, surface_content, surface, surface_card, button_bg, surface_elevated, separator);
    let (mut text_fg, mut text_gray, mut text_muted);
    let (mut accent, accent_light, accent_dark, accent_deep);
    let (ok, warn, danger, glass_tint);
    if light {
        panel_bg = n(0.955, 1.0);
        surface = n(0.980, 0.8);
        surface_content = n(0.999, 0.3);
        surface_elevated = n(0.999, 0.3);
        surface_card = n(0.970, 0.9);
        button_bg = n(0.930, 1.1);
        separator = n(0.890, 1.2);
        text_fg = n(0.22, 1.2);
        text_gray = n(0.45, 1.0);
        text_muted = n(0.55, 1.0);
        accent = acc(0.52, 1.0);
        accent_light = acc(0.66, 0.95);
        accent_dark = acc(0.45, 0.95);
        accent_deep = acc(0.36, 0.8);
        ok = 0xFF3E_7A3C;
        warn = 0xFFB8_860B;
        danger = 0xFFB0_3A2E;
        glass_tint = n(0.965, 1.0);
    } else {
        panel_bg = n(0.150, 1.0);
        surface_content = n(0.170, 1.0);
        surface = n(0.205, 1.0);
        surface_card = n(0.225, 1.0);
        button_bg = n(0.225, 1.0);
        surface_elevated = n(0.240, 1.0);
        separator = n(0.300, 1.1);
        text_fg = n(0.940, 1.2);
        text_gray = n(0.770, 1.0);
        text_muted = n(0.640, 1.0);
        accent = acc(0.74, 1.0);
        accent_light = acc(0.83, 0.85);
        accent_dark = acc(0.62, 0.95);
        accent_deep = acc(0.42, 0.75);
        ok = 0xFF8B_D17C;
        warn = 0xFFFB_BF24;
        danger = 0xFFE8_5C4A;
        glass_tint = n(0.160, 1.3);
    }
    // Garanties de lisibilité (WCAG) sur les fonds réellement utilisés.
    let grounds = [panel_bg, surface, surface_card, surface_content];
    text_fg = ensure_contrast(text_fg, &grounds, 7.0);
    text_gray = ensure_contrast(text_gray, &grounds, 4.5);
    text_muted = ensure_contrast(text_muted, &grounds, 4.5);
    // L'accent sert de fond de bouton primaire (texte = panel_bg) et de
    // trait/texte sur les surfaces : contraste ≥ 4.5 avec le panneau.
    accent = ensure_contrast(accent, &[panel_bg], 4.5);
    accent = ensure_contrast(accent, &[surface], 3.0);
    let danger = ensure_contrast(danger, &[panel_bg], 3.0);
    let warn = ensure_contrast(warn, &[panel_bg], 3.0);
    let ok = ensure_contrast(ok, &[panel_bg], 3.0);

    Tokens {
        light,
        accent,
        accent_light,
        accent_dark,
        accent_deep,
        panel_bg,
        button_bg,
        surface,
        surface_content,
        surface_elevated,
        surface_card,
        text_fg,
        text_gray,
        text_muted,
        separator,
        ok,
        warn,
        danger,
        glass_tint,
    }
}

impl Tokens {
    /// Écrase en mémoire les couleurs (et la matière verre adaptée au mode)
    /// d'un `[theme]`. Le nom devient « chameleon ».
    pub fn apply(&self, t: &mut ThemeConfig) {
        t.name = crate::CHAMELEON_NAME.to_string();
        t.accent = hex(self.accent);
        t.accent_light = hex(self.accent_light);
        t.accent_dark = hex(self.accent_dark);
        t.accent_deep = hex(self.accent_deep);
        t.panel_bg = hex(self.panel_bg);
        t.button_bg = hex(self.button_bg);
        t.surface = hex(self.surface);
        t.surface_content = hex(self.surface_content);
        t.surface_elevated = hex(self.surface_elevated);
        t.surface_card = hex(self.surface_card);
        t.text_fg = hex(self.text_fg);
        t.text_gray = hex(self.text_gray);
        t.text_muted = hex(self.text_muted);
        t.separator = hex(self.separator);
        t.ok = hex(self.ok);
        t.warn = hex(self.warn);
        t.danger = hex(self.danger);
        t.glass_tint = hex(self.glass_tint);
        if self.light {
            t.glass_border = "#0000001F".to_string();
            t.glass_opacity = t.glass_opacity.max(0.72);
            t.glass_highlight = t.glass_highlight.min(0.35);
            t.shadow = t.shadow.min(0.45);
        } else {
            t.glass_border = "#FFFFFF1A".to_string();
        }
    }
}

// ---------------------------------------------------------------------------
// Palette du terminal (16 couleurs ANSI) accordée au thème
// ---------------------------------------------------------------------------

/// 16 couleurs ANSI : teintes sémantiques fixes (rouge, vert…) ajustées en
/// clarté/chroma pour le fond du terminal, contraste ≥ 4.5 garanti (≥ 3 pour
/// le « noir » et le « blanc », qui servent aussi de fonds).
pub fn ansi_palette(bg: u32, fg: u32, light: bool) -> [u32; 16] {
    // (teinte OKLCH approximative) noir rouge vert jaune bleu magenta cyan blanc
    const HUES: [f64; 8] = [0.0, 29.0, 142.0, 95.0, 262.0, 328.0, 195.0, 0.0];
    let mut out = [0u32; 16];
    for i in 0..16 {
        let bright = i >= 8;
        let k = i % 8;
        let col = match k {
            0 => lch_to_argb(Lch {
                l: if light { if bright { 0.45 } else { 0.30 } } else if bright { 0.52 } else { 0.40 },
                c: 0.02,
                h: lch_of(fg).h,
            }),
            7 => lch_to_argb(Lch {
                l: if light { if bright { 0.35 } else { 0.50 } } else if bright { 0.95 } else { 0.82 },
                c: 0.01,
                h: lch_of(fg).h,
            }),
            _ => {
                let l = match (light, bright) {
                    (false, false) => 0.72,
                    (false, true) => 0.80,
                    (true, false) => 0.50,
                    (true, true) => 0.58,
                };
                lch_to_argb(Lch { l, c: 0.15, h: HUES[k] })
            }
        };
        let min = if k == 0 || k == 7 { 3.0 } else { 4.5 };
        out[i] = ensure_contrast(col, &[bg], min);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(r: u8, g: u8, b: u8) -> (u32, u32, Vec<u8>) {
        (16, 16, [r, g, b, 255].repeat(256))
    }

    #[test]
    fn roundtrip_srgb_oklch() {
        for c in [0xFFE8862Eu32, 0xFF5AB8FF, 0xFF101010, 0xFFF0F0F0, 0xFF3DDC97] {
            let l = lch_of(c);
            let back = lch_to_argb(l);
            for s in [16, 8, 0] {
                let d = ((c >> s) & 0xFF) as i32 - ((back >> s) & 0xFF) as i32;
                assert!(d.abs() <= 1, "{c:08X} -> {back:08X}");
            }
        }
    }

    #[test]
    fn gamut_mapping_garde_une_couleur_valide() {
        let c = lch_to_argb(Lch { l: 0.95, c: 0.35, h: 140.0 });
        assert_eq!(c >> 24, 0xFF);
        assert!(luminance(c) > 0.7);
    }

    #[test]
    fn teinte_dominante_bleue() {
        let (w, h, d) = solid(40, 110, 230);
        let a = analyze_rgba(w, h, &d);
        assert!(a.colorful);
        assert!((a.hue - 262.0).abs() < 15.0, "hue {}", a.hue);
    }

    #[test]
    fn image_grise_ou_vide_replie_sur_la_marque() {
        let (w, h, d) = solid(128, 128, 128);
        let a = analyze_rgba(w, h, &d);
        assert!(!a.colorful);
        assert_eq!(a.hue, FALLBACK_HUE);
        assert_eq!(analyze_rgba(0, 0, &[]), Analysis::NEUTRAL);
        assert_eq!(analyze_rgba(4, 4, &[0; 3]), Analysis::NEUTRAL);
        assert_eq!(analyze_rgba(2, 2, &[0; 16]), Analysis::NEUTRAL, "transparent");
    }

    #[test]
    fn mode_auto_suit_la_luminosite() {
        let (w, h, d) = solid(240, 235, 225);
        assert!(resolve_light(Mode::Auto, &analyze_rgba(w, h, &d)));
        let (w, h, d) = solid(20, 25, 40);
        assert!(!resolve_light(Mode::Auto, &analyze_rgba(w, h, &d)));
        assert!(resolve_light(Mode::Light, &Analysis::NEUTRAL));
        assert!(!resolve_light(Mode::Dark, &Analysis { mean_l: 1.0, ..Analysis::NEUTRAL }));
    }

    #[test]
    fn contraste_garanti_pour_toutes_les_teintes_et_modes() {
        for light in [false, true] {
            for hue in (0..360).step_by(15) {
                for chroma in [0.02, 0.10, 0.19] {
                    let a = Analysis { hue: hue as f64, chroma, mean_l: 0.5, colorful: true };
                    let t = derive(&a, light, 1.0, None);
                    let ctx = format!("light={light} hue={hue} c={chroma}");
                    for bg in [t.panel_bg, t.surface, t.surface_card, t.surface_content] {
                        assert!(contrast(t.text_fg, bg) >= 7.0, "fg {ctx}");
                        assert!(contrast(t.text_gray, bg) >= 4.5, "gray {ctx}");
                        assert!(contrast(t.text_muted, bg) >= 4.5, "muted {ctx}");
                    }
                    assert!(contrast(t.accent, t.panel_bg) >= 4.5, "accent/panel {ctx}");
                    assert!(contrast(t.accent, t.surface) >= 3.0, "accent/surface {ctx}");
                    assert_eq!(t.light, light);
                }
            }
        }
    }

    #[test]
    fn mode_sombre_est_sombre_et_clair_est_clair() {
        let a = Analysis { hue: 200.0, chroma: 0.12, mean_l: 0.5, colorful: true };
        assert!(luminance(derive(&a, false, 1.0, None).panel_bg) < 0.05);
        assert!(luminance(derive(&a, true, 1.0, None).panel_bg) > 0.8);
    }

    #[test]
    fn accent_impose_remplace_celui_de_l_image() {
        let a = Analysis { hue: 30.0, chroma: 0.15, mean_l: 0.3, colorful: true };
        let t = derive(&a, false, 1.0, Some(0xFF3DDC97));
        let h = lch_of(t.accent).h;
        assert!((h - lch_of(0xFF3DDC97).h).abs() < 8.0, "teinte {h}");
        // Accent gris imposé : repli marque, pas de plantage.
        let g = derive(&a, false, 1.0, Some(0xFF808080));
        assert!((lch_of(g.accent).h - FALLBACK_HUE).abs() < 10.0);
    }

    #[test]
    fn derive_est_deterministe_et_vibrance_bornee() {
        let a = Analysis { hue: 100.0, chroma: 0.1, mean_l: 0.4, colorful: true };
        assert_eq!(derive(&a, false, 1.0, None), derive(&a, false, 1.0, None));
        let _ = derive(&a, false, f64::NAN, None);
        let hi = derive(&a, false, 99.0, None);
        let cap = derive(&a, false, 1.5, None);
        assert_eq!(hi, cap);
    }

    #[test]
    fn apply_ecrase_le_theme_et_nomme_chameleon() {
        let mut t = ThemeConfig::default();
        let a = Analysis { hue: 262.0, chroma: 0.12, mean_l: 0.8, colorful: true };
        let tok = derive(&a, true, 1.0, None);
        tok.apply(&mut t);
        assert_eq!(t.name, "chameleon");
        assert_eq!(crate::parse_color(&t.panel_bg), Some(tok.panel_bg));
        assert!(t.glass_opacity >= 0.72, "verre clair lisible");
        assert!(t.glass_border.starts_with("#000000"));
    }

    #[test]
    fn ansi_lisible_sur_fond_sombre_et_clair() {
        for (bg, fg, light) in [(0xFF17171Du32, 0xFFF0ECE4u32, false), (0xFFFBF8F3, 0xFF1B1712, true)] {
            let p = ansi_palette(bg, fg, light);
            for (i, c) in p.iter().enumerate() {
                let min = if i % 8 == 0 || i % 8 == 7 { 3.0 } else { 4.5 };
                assert!(contrast(*c, bg) >= min, "ansi {i} light={light}");
            }
            assert_ne!(p[1], p[2], "rouge ≠ vert");
        }
    }

    #[test]
    fn analysis_ligne_roundtrip() {
        let a = Analysis { hue: 123.456, chroma: 0.1234, mean_l: 0.5678, colorful: true };
        let b = Analysis::from_line(&a.to_line()).unwrap();
        assert!((a.hue - b.hue).abs() < 1e-2 && b.colorful);
        assert!(Analysis::from_line("x y").is_none());
        assert!(Analysis::from_line("nan 1 1 1").is_none());
    }
}
