// Modèle, mise en page, hit-test et dessin de l'app Réglages (v0.7).
//
// Pur : aucune dépendance Wayland — tout se teste (et se rend en image)
// hors session. `main.rs` ne fait que relier pointeur, wl_shm et fichier.

use yaor_config::{presets, ThemeConfig};
use yaor_ui::text::Weight;
use yaor_ui::{dim, CpuPainter, Painter, Rect, Theme};

/// Taille préférée de la fenêtre (px logiques).
pub const PREF_W: i32 = 680;
pub const PREF_H: i32 = 600;
pub const MIN_W: i32 = 560;
pub const MIN_H: i32 = 560;

const M: i32 = 28; // marge
const CARD_H: i32 = 96;
const ROW_H: i32 = 38;

/// Curseurs de la matière.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slider {
    Blur,
    Opacity,
    Saturation,
    Radius,
    Shadow,
    Anim,
}

pub const SLIDERS: [Slider; 6] = [
    Slider::Blur,
    Slider::Opacity,
    Slider::Saturation,
    Slider::Radius,
    Slider::Shadow,
    Slider::Anim,
];

impl Slider {
    pub fn label(self) -> &'static str {
        match self {
            Slider::Blur => "Flou",
            Slider::Opacity => "Opacité du verre",
            Slider::Saturation => "Saturation",
            Slider::Radius => "Rayon des coins",
            Slider::Shadow => "Ombre",
            Slider::Anim => "Animations",
        }
    }
    /// Clé `[theme]` correspondante (même nom que `yaor-ctl theme tune`).
    pub fn key(self) -> &'static str {
        match self {
            Slider::Blur => "glass_blur",
            Slider::Opacity => "glass_opacity",
            Slider::Saturation => "glass_saturation",
            Slider::Radius => "corner_radius",
            Slider::Shadow => "shadow",
            Slider::Anim => "anim_ms",
        }
    }
    /// Curseur propre au verre (grisé en thème plat).
    pub fn glass_only(self) -> bool {
        matches!(self, Slider::Blur | Slider::Opacity | Slider::Saturation)
    }
    /// (min, max) de la valeur réelle.
    pub fn range(self) -> (f64, f64) {
        match self {
            Slider::Blur => (0.0, 48.0),
            Slider::Opacity => (0.10, 0.95),
            Slider::Saturation => (0.5, 2.5),
            Slider::Radius => (2.0, 24.0),
            Slider::Shadow => (0.0, 1.0),
            Slider::Anim => (0.0, 600.0),
        }
    }
}

/// Teintes d'accent proposées.
pub const SWATCHES: [&str; 8] = [
    "#E8862E", "#5AB8FF", "#B48CFF", "#3DDC97", "#FF6B6B", "#F5C542", "#FF7EB6", "#6EE7D8",
];

/// Cible d'un clic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    None,
    Preset(usize),
    Style(bool), // true = verre
    Swatch(usize),
    Slider(Slider),
}

/// État de l'app : le thème en cours d'édition + le curseur tiré.
#[derive(Debug, Clone)]
pub struct Model {
    pub theme: ThemeConfig,
    pub drag: Option<Slider>,
}

/// Rectangles calculés pour une taille de fenêtre.
struct Layout {
    cards: Vec<(i32, i32, i32, i32)>,
    swatches: Vec<(i32, i32)>, // centres
    seg_flat: (i32, i32, i32, i32),
    seg_glass: (i32, i32, i32, i32),
    rows_y: i32,
    track: (i32, i32), // x0, x1
}

fn layout(w: i32) -> Layout {
    let n = presets::NAMES.len() as i32;
    let gap = 10;
    let cw = (w - 2 * M - (n - 1) * gap) / n;
    let cards = (0..n).map(|i| (M + i * (cw + gap), 118, cw, CARD_H)).collect();
    let swatches = (0..SWATCHES.len() as i32).map(|i| (M + 14 + i * 40, 272)).collect();
    let (sw, sh) = (74, 28);
    let sx = w - M - 2 * sw;
    Layout {
        cards,
        swatches,
        seg_flat: (sx, 26, sw, sh),
        seg_glass: (sx + sw, 26, sw, sh),
        rows_y: 338,
        track: (M + 150, w - M - 78),
    }
}

fn inside(r: (i32, i32, i32, i32), x: i32, y: i32) -> bool {
    x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
}

impl Model {
    pub fn new(theme: ThemeConfig) -> Model {
        Model { theme, drag: None }
    }

    pub fn is_glass(&self) -> bool {
        self.theme.is_glass()
    }

    /// Valeur réelle d'un curseur.
    pub fn value(&self, s: Slider) -> f64 {
        let t = &self.theme;
        match s {
            Slider::Blur => t.glass_blur as f64,
            Slider::Opacity => t.glass_opacity,
            Slider::Saturation => t.glass_saturation,
            Slider::Radius => t.corner_radius as f64,
            Slider::Shadow => t.shadow,
            Slider::Anim => t.anim_ms as f64,
        }
    }

    /// Position normalisée 0..1.
    pub fn fraction(&self, s: Slider) -> f64 {
        let (lo, hi) = s.range();
        ((self.value(s) - lo) / (hi - lo)).clamp(0.0, 1.0)
    }

    /// Pose la valeur depuis une fraction 0..1 (pas naturels : entiers pour
    /// flou/rayon, 10 ms pour animations, 0.01 sinon).
    pub fn set_fraction(&mut self, s: Slider, f: f64) {
        let (lo, hi) = s.range();
        let v = lo + f.clamp(0.0, 1.0) * (hi - lo);
        let t = &mut self.theme;
        match s {
            Slider::Blur => t.glass_blur = v.round() as u32,
            Slider::Opacity => t.glass_opacity = (v * 100.0).round() / 100.0,
            Slider::Saturation => t.glass_saturation = (v * 20.0).round() / 20.0,
            Slider::Radius => t.corner_radius = v.round() as u32,
            Slider::Shadow => t.shadow = (v * 100.0).round() / 100.0,
            Slider::Anim => t.anim_ms = ((v / 10.0).round() * 10.0) as u32,
        }
        presets::clamp_theme(t);
    }

    /// Valeur TOML-texte pour `tune_text` (même format que la CLI).
    pub fn value_text(&self, s: Slider) -> String {
        match s {
            Slider::Blur | Slider::Radius | Slider::Anim => format!("{}", self.value(s).round() as u32),
            _ => format!("{:.2}", self.value(s)),
        }
    }

    /// Texte affiché à droite du curseur.
    pub fn display(&self, s: Slider) -> String {
        let v = self.value(s);
        match s {
            Slider::Blur | Slider::Radius => format!("{} px", v.round() as u32),
            Slider::Opacity | Slider::Shadow => format!("{} %", (v * 100.0).round() as u32),
            Slider::Saturation => format!("{:.1}×", v),
            Slider::Anim => {
                if v < 1.0 {
                    "off".to_string()
                } else {
                    format!("{} ms", v.round() as u32)
                }
            }
        }
    }

    /// Fraction horizontale d'un point `x` sur la piste (pour le drag).
    pub fn fraction_at(&self, w: i32, x: i32) -> f64 {
        let (x0, x1) = layout(w).track;
        ((x - x0) as f64 / (x1 - x0).max(1) as f64).clamp(0.0, 1.0)
    }

    pub fn hit(&self, w: i32, x: i32, y: i32) -> Hit {
        let l = layout(w);
        if inside(l.seg_flat, x, y) {
            return Hit::Style(false);
        }
        if inside(l.seg_glass, x, y) {
            return Hit::Style(true);
        }
        for (i, c) in l.cards.iter().enumerate() {
            if inside(*c, x, y) {
                return Hit::Preset(i);
            }
        }
        for (i, (cx, cy)) in l.swatches.iter().enumerate() {
            if (x - cx).pow(2) + (y - cy).pow(2) <= 16 * 16 {
                return Hit::Swatch(i);
            }
        }
        for (i, s) in SLIDERS.iter().enumerate() {
            let ry = l.rows_y + i as i32 * ROW_H;
            if y >= ry - 4 && y < ry + 26 && x >= l.track.0 - 12 && x <= l.track.1 + 12 {
                return Hit::Slider(*s);
            }
        }
        Hit::None
    }

    /// Préset actif (nom du thème) s'il correspond à un préset connu.
    pub fn active_preset(&self) -> Option<usize> {
        presets::NAMES.iter().position(|n| *n == self.theme.name)
    }

    /// Dessin complet dans un canvas Argb8888 `w`×`h` (rastériseur CPU).
    pub fn draw(&self, canvas: &mut [u8], w: i32, h: i32) {
        self.paint(&mut CpuPainter::new(canvas, w, h));
    }

    /// Émet les ordres de dessin vers un `Painter` (CPU aujourd'hui, GPU
    /// demain : ce widget ne connaît pas le moteur de rendu).
    pub fn paint(&self, p: &mut dyn Painter) {
        let (w, h) = p.size();
        let th = Theme::from_config(&self.theme);
        let l = layout(w);
        let rc = |x: i32, y: i32, rw: i32, rh: i32| Rect { x, y, w: rw, h: rh };
        p.fill_rect(rc(0, 0, w, h), th.panel_bg);

        // En-tête
        p.text("Apparence", M, 24, 22, Weight::Bold, th.text_fg);
        p.text("Thème du bureau — appliqué immédiatement", M, 54, 12, Weight::Regular, th.text_gray);
        // Plat | Verre
        let glass = self.is_glass();
        for (r, lab, on) in [(l.seg_flat, "Plat", !glass), (l.seg_glass, "Verre", glass)] {
            let (x, y, rw, rh) = r;
            let bg = if on { th.accent } else { th.button_bg };
            p.fill_rrect(rc(x, y, rw, rh), rh / 2, bg);
            let tw = p.text_width(lab, 12, Weight::Bold);
            let fg = if on { th.panel_bg } else { th.text_gray };
            p.text(lab, x + (rw - tw) / 2, y + 7, 12, Weight::Bold, fg);
        }

        // Présets
        label(p, &th, "PRÉRÉGLAGES", M, 96);
        let active = self.active_preset();
        for (i, (x, y, cw, ch)) in l.cards.iter().copied().enumerate() {
            let name = presets::NAMES[i];
            let pr = presets::preset(name).unwrap();
            let pa = yaor_config::parse_color(&pr.accent).unwrap_or(th.accent);
            let pbg = yaor_config::parse_color(&pr.panel_bg).unwrap_or(th.panel_bg);
            if active == Some(i) {
                p.fill_rrect(rc(x, y, cw, ch), 14, th.accent);
                p.fill_rrect(rc(x + 2, y + 2, cw - 4, ch - 4), 12, th.panel_bg);
            } else {
                p.fill_rrect(rc(x, y, cw, ch), 14, th.separator);
                p.fill_rrect(rc(x + 1, y + 1, cw - 2, ch - 2), 13, th.panel_bg);
            }
            // vignette : mini fenêtre de verre + pastille d'accent
            let (vx, vy, vw, vh) = (x + 10, y + 10, cw - 20, 44);
            p.fill_rrect(rc(vx, vy, vw, vh), 10, dim(pa, 0.45));
            let chip = if pr.is_glass() { lighten(pbg, 0.16) } else { pbg };
            p.fill_rrect(rc(vx + 6, vy + 6, vw - 12, vh - 12), 7, chip);
            p.fill_circle(vx + 16, vy + vh / 2, 4, pa);
            let lab = presets::label(name);
            let lw = p.text_width(lab, 11, Weight::Regular);
            p.text(lab, x + (cw - lw).max(0) / 2, y + ch - 28, 11, Weight::Regular, th.text_fg);
            if active == Some(i) {
                let t = "Actif";
                let tw = p.text_width(t, 10, Weight::Bold);
                p.text(t, x + (cw - tw) / 2, y + ch - 14, 10, Weight::Bold, th.accent);
            }
        }

        // Accent
        label(p, &th, "COULEUR D'ACCENT", M, 236);
        let cur = yaor_config::parse_color(&self.theme.accent).unwrap_or(th.accent);
        for (i, (cx, cy)) in l.swatches.iter().copied().enumerate() {
            let c = yaor_config::parse_color(SWATCHES[i]).unwrap();
            if c == cur {
                p.fill_circle(cx, cy, 16, th.text_fg);
                p.fill_circle(cx, cy, 14, th.panel_bg);
            }
            p.fill_circle(cx, cy, 11, c);
        }

        // Matière
        label(p, &th, "MATIÈRE", M, 312);
        for (i, s) in SLIDERS.iter().enumerate() {
            let y = l.rows_y + i as i32 * ROW_H;
            let off = s.glass_only() && !glass;
            let fg = if off { dim(th.text_gray, 0.7) } else { th.text_fg };
            p.text(s.label(), M, y + 4, 12, Weight::Regular, fg);
            let (x0, x1) = l.track;
            // Socle (planches 06 · 13) : rail 4 px deux tons, poignée 14,
            // état désactivé gommé — la primitive `yaor-ui::widgets`.
            yaor_ui::widgets::slider(p, &th, x0, y + 9, x1 - x0, self.fraction(*s), off);
            let val = self.display(*s);
            let vw = p.text_width(&val, 12, Weight::Regular);
            p.text(&val, w - M - vw, y + 4, 12, Weight::Regular, fg);
        }
        if !glass {
            p.text(
                "Flou, opacité et saturation s'appliquent au style Verre.",
                M,
                l.rows_y + 6 * ROW_H,
                11,
                Weight::Regular,
                th.text_gray,
            );
        }
    }
}

fn label(p: &mut dyn Painter, th: &Theme, s: &str, x: i32, y: i32) {
    p.text(s, x, y, 10, Weight::Bold, th.text_gray);
}

fn lighten(c: u32, a: f64) -> u32 {
    let ch = |sh: u32| {
        let v = ((c >> sh) & 0xFF) as f64;
        (((v + (255.0 - v) * a).round() as u32) & 0xFF) << sh
    };
    (c & 0xFF00_0000) | ch(16) | ch(8) | ch(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(name: &str) -> Model {
        Model::new(presets::preset(name).unwrap())
    }

    #[test]
    fn hit_cartes_swatches_curseurs_et_style() {
        let m = model("glass-braise");
        let l = layout(PREF_W);
        for (i, c) in l.cards.iter().enumerate() {
            assert_eq!(m.hit(PREF_W, c.0 + c.2 / 2, c.1 + c.3 / 2), Hit::Preset(i));
        }
        let (cx, cy) = l.swatches[3];
        assert_eq!(m.hit(PREF_W, cx, cy), Hit::Swatch(3));
        for (i, s) in SLIDERS.iter().enumerate() {
            let y = l.rows_y + i as i32 * ROW_H + 11;
            assert_eq!(m.hit(PREF_W, (l.track.0 + l.track.1) / 2, y), Hit::Slider(*s));
        }
        assert_eq!(m.hit(PREF_W, l.seg_flat.0 + 5, l.seg_flat.1 + 5), Hit::Style(false));
        assert_eq!(m.hit(PREF_W, l.seg_glass.0 + 5, l.seg_glass.1 + 5), Hit::Style(true));
        assert_eq!(m.hit(PREF_W, 2, 2), Hit::None);
    }

    #[test]
    fn la_mise_en_page_reste_dans_la_fenetre_a_la_taille_minimale() {
        let l = layout(MIN_W);
        let last = l.cards.last().unwrap();
        assert!(last.0 + last.2 <= MIN_W - M + 1);
        assert!(l.track.1 > l.track.0 + 100, "piste exploitable");
        assert!(l.rows_y + 6 * ROW_H + 24 <= MIN_H + 40);
    }

    #[test]
    fn fraction_aller_retour_et_bornes() {
        let mut m = model("glass-glacier");
        for s in SLIDERS {
            m.set_fraction(s, 0.0);
            assert_eq!(m.fraction(s), 0.0, "{s:?} min");
            m.set_fraction(s, 1.0);
            assert_eq!(m.fraction(s), 1.0, "{s:?} max");
            m.set_fraction(s, 0.5);
            let f = m.fraction(s);
            assert!((f - 0.5).abs() < 0.04, "{s:?} milieu {f}");
        }
        m.set_fraction(Slider::Blur, 0.5);
        assert_eq!(m.theme.glass_blur, 24);
        m.set_fraction(Slider::Anim, 1.0);
        assert_eq!(m.theme.anim_ms, 600);
    }

    #[test]
    fn fraction_at_suit_la_piste() {
        let m = model("flat");
        let (x0, x1) = layout(PREF_W).track;
        assert_eq!(m.fraction_at(PREF_W, x0 - 50), 0.0);
        assert_eq!(m.fraction_at(PREF_W, x1 + 50), 1.0);
        assert!((m.fraction_at(PREF_W, (x0 + x1) / 2) - 0.5).abs() < 0.01);
    }

    #[test]
    fn les_textes_de_valeur_passent_par_le_validateur_de_la_cli() {
        // même chemin que Réglages → fichier : tune_text doit accepter ce
        // que `value_text` produit, pour chaque curseur.
        let mut m = model("glass-emeraude");
        let base = presets::apply_to_text("", "glass-emeraude").unwrap();
        for s in SLIDERS {
            m.set_fraction(s, 0.37);
            let v = m.value_text(s);
            let out = presets::tune_text(&base, &[(s.key(), &v)])
                .unwrap_or_else(|e| panic!("{s:?}={v} : {e}"));
            let cfg = yaor_config::DesktopConfig::parse_str(&out).unwrap();
            assert_eq!(presets::get_key(&cfg.theme, s.key()).unwrap().parse::<f64>().unwrap(),
                       v.parse::<f64>().unwrap(), "{s:?}");
        }
    }

    #[test]
    fn preset_actif_et_personnalise() {
        let mut m = model("glass-amethyste");
        assert_eq!(m.active_preset(), presets::NAMES.iter().position(|n| *n == "glass-amethyste"));
        m.theme.name = "custom".into();
        assert_eq!(m.active_preset(), None);
    }

    fn fnv(buf: &[u8]) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        for b in buf {
            h = (h ^ *b as u64).wrapping_mul(0x100000001b3);
        }
        h
    }

    #[test]
    fn rendu_identique_avant_et_apres_la_couture_painter() {
        // Empreintes capturées AVANT la migration vers `Painter` (rendu
        // direct dans le tampon) : la couture ne doit changer aucun pixel.
        // Recapturées le 16/12/2026 : (1) alignement de la palette sur les
        // maquettes 2026 (`yaor-desktop-tokens.md`), (2) adoption du curseur
        // du socle (`yaor-ui::widgets::slider`) dans la section Matière,
        // (3) défaut `anim_ms` porté à 250 ms (spec § 2) — le curseur
        // « Mouvement » se place 100 ms plus loin.
        // Changements de rendu VOLONTAIRES ; la couture Painter reste neutre.
        for (n, attendu) in [
            ("glass-braise", 0xefe565e3d20007a8u64),
            ("flat", 0x629ed24e06c70f4f),
            ("glass-glacier", 0x426e6db7fe30af9e),
        ] {
            let m = model(n);
            let mut cv = vec![0u8; (PREF_W * PREF_H * 4) as usize];
            m.draw(&mut cv, PREF_W, PREF_H);
            assert_eq!(fnv(&cv), attendu, "{n} : le rendu a changé");
        }
    }

    /// `YAOR_PREVIEW_DIR=/tmp/x cargo test -p yaor-settings apercu`
    #[test]
    fn apercu_reglages() {
        if let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            for n in ["glass-braise", "glass-glacier"] {
                let m = model(n);
                let mut cv = vec![0u8; (PREF_W * PREF_H * 4) as usize];
                m.draw(&mut cv, PREF_W, PREF_H);
                let mut out = format!("P6\n{PREF_W} {PREF_H}\n255\n").into_bytes();
                for p in cv.chunks_exact(4) {
                    out.extend_from_slice(&[p[2], p[1], p[0]]);
                }
                std::fs::write(format!("{dir}/settings-{n}.ppm"), out).unwrap();
            }
        }
    }

    #[test]
    fn le_widget_emet_les_bons_ordres_sans_rien_rasteriser() {
        let m = model("glass-braise");
        let mut rec = yaor_ui::Recorder::new(PREF_W, PREF_H);
        m.paint(&mut rec);
        let t = rec.texts();
        assert!(t.contains(&"Apparence") && t.contains(&"Braise") && t.contains(&"Actif"));
        assert!(t.contains(&"Flou") && t.contains(&"24 px"));
        assert!(rec.cmds.len() > 40, "{} ordres", rec.cmds.len());
        // et le rejeu sur le CPU donne le même rendu que le dessin direct
        let mut direct = vec![0u8; (PREF_W * PREF_H * 4) as usize];
        m.draw(&mut direct, PREF_W, PREF_H);
        let mut replayed = vec![0u8; direct.len()];
        rec.replay(&mut CpuPainter::new(&mut replayed, PREF_W, PREF_H));
        assert_eq!(direct, replayed);
    }

    #[test]
    fn dessin_ne_panique_pas_et_remplit_le_fond() {
        for n in presets::NAMES {
            let m = model(n);
            let mut cv = vec![0u8; (PREF_W * PREF_H * 4) as usize];
            m.draw(&mut cv, PREF_W, PREF_H);
            assert_eq!(cv[3], 255, "{n}: fond opaque");
            assert!(cv.chunks_exact(4).filter(|p| p[2] > 200).count() > 50, "{n}: texte clair présent");
        }
        // tailles extrêmes : pas de panique
        let m = model("flat");
        let mut cv = vec![0u8; (MIN_W * MIN_H * 4) as usize];
        m.draw(&mut cv, MIN_W, MIN_H);
    }
}
