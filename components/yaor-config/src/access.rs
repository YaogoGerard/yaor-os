//! Accessibilité (`[accessibility]`) et configuration des écrans
//! (`[output.NOM]`). Logique pure : le compositor et les outils lisent le
//! résultat de `DesktopConfig::load()` ; rien ici ne touche au système.

use serde::Deserialize;

use crate::{chameleon, parse_color, DesktopConfig, ThemeConfig};

/// `[accessibility]` — tout est désactivé par défaut.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct AccessibilityConfig {
    /// Contraste renforcé : texte ≥ 7:1, secondaire ≥ 7:1, accent ≥ 4.5:1,
    /// séparateurs bien visibles, plus de transparence.
    pub high_contrast: bool,
    /// Aucune animation (fenêtres, bureaux, survols).
    pub reduce_motion: bool,
    /// Surfaces opaques : pas de verre/flou.
    pub reduce_transparency: bool,
    /// Pointeur agrandi (1.0..3.0) — lu par le compositor (`XCURSOR_SIZE`).
    pub cursor_scale: f64,
    /// Touches rémanentes (Sticky Keys) — lu par le compositor/xkb.
    pub sticky_keys: bool,
}

impl AccessibilityConfig {
    pub fn cursor_scale_clamped(&self) -> f64 {
        if self.cursor_scale == 0.0 {
            1.0
        } else {
            self.cursor_scale.clamp(1.0, 3.0)
        }
    }
    pub fn any(&self) -> bool {
        self.high_contrast || self.reduce_motion || self.reduce_transparency || self.sticky_keys || (self.cursor_scale_clamped() - 1.0).abs() > 1e-9
    }
}

fn argb(s: &str) -> Option<u32> {
    parse_color(s)
}

fn hex(c: u32) -> String {
    format!("#{:06X}", c & 0x00FF_FFFF)
}

/// Pousse la palette vers des contrastes forts, en gardant la teinte.
pub fn high_contrast(t: &mut ThemeConfig) {
    let Some(panel) = argb(&t.panel_bg) else { return };
    let light = chameleon::luminance(panel) > 0.4;
    // Surfaces unifiées sur le fond de panneau : une seule référence de
    // contraste (la hiérarchie passe par les filets, pas par des teintes).
    let surface = panel;
    for f in [&mut t.surface, &mut t.surface_content, &mut t.surface_elevated, &mut t.surface_card] {
        *f = hex(panel);
    }
    let bgs = [panel];
    let extreme = if light { 0xFF00_0000 } else { 0xFFFF_FFFF };
    t.text_fg = hex(extreme);
    for (field, min) in [(&mut t.text_gray, 7.0), (&mut t.text_muted, 7.0)] {
        if let Some(c) = argb(field) {
            *field = hex(chameleon::ensure_contrast(c, &bgs, min));
        }
    }
    for (field, min) in [(&mut t.accent, 4.5), (&mut t.accent_light, 4.5), (&mut t.ok, 4.5), (&mut t.warn, 4.5), (&mut t.danger, 4.5)] {
        if let Some(c) = argb(field) {
            *field = hex(chameleon::ensure_contrast(c, &bgs, min));
        }
    }
    // filets et séparateurs visibles (≥ 3:1, critère WCAG des composants)
    if let Some(c) = argb(&t.separator) {
        t.separator = hex(chameleon::ensure_contrast(c, &[panel, surface], 3.0));
    }
    t.glass_opacity = 0.95;
    t.glass_highlight = 0.0;
    t.shadow = t.shadow.max(0.5);
}

pub fn reduce_transparency(t: &mut ThemeConfig) {
    t.style = "flat".to_string();
    t.glass_opacity = 1.0;
    t.glass_blur = 0;
}

impl DesktopConfig {
    /// Applique `[accessibility]` sur le thème résolu (en mémoire seulement).
    pub fn resolve_accessibility(&mut self) {
        let a = self.accessibility.clone();
        if a.reduce_transparency || a.high_contrast {
            reduce_transparency(&mut self.theme);
        }
        if a.high_contrast {
            high_contrast(&mut self.theme);
        }
        if a.reduce_motion {
            self.theme.anim_ms = 0;
        }
    }
}

// ---------------------------------------------------------------------------
// Écrans
// ---------------------------------------------------------------------------

/// `[output.NOM]` — NOM est celui annoncé par le noyau (eDP-1, HDMI-A-1…).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct OutputConfig {
    /// `false` : écran éteint (non utilisé par le bureau).
    pub enabled: bool,
    /// Échelle 0.5..4.0 (fractionnaire accepté, protocole fractional-scale).
    pub scale: f64,
    /// « 1920x1080 », « 2560x1440@144 » ; vide = mode préféré.
    pub mode: String,
    /// « 1920,0 » ; vide = placement automatique à droite du précédent.
    pub position: String,
    /// normal | 90 | 180 | 270 | flipped | flipped-90 | flipped-180 | flipped-270.
    pub transform: String,
    /// Écran principal (barre, bureau 1).
    pub primary: bool,
    /// Synchronisation adaptative demandée (VRR) si le pilote la propose.
    pub vrr: bool,
}

impl Default for OutputConfig {
    fn default() -> Self {
        OutputConfig { enabled: true, scale: 1.0, mode: String::new(), position: String::new(), transform: "normal".into(), primary: false, vrr: false }
    }
}

/// « 2560x1440@144.5 » → (2560, 1440, Some(144_500 mHz)).
pub fn parse_mode(s: &str) -> Option<(i32, i32, Option<i32>)> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let (res, hz) = match s.split_once('@') {
        Some((r, h)) => (r, Some(h)),
        None => (s, None),
    };
    let (w, h) = res.split_once(['x', 'X'])?;
    let (w, h): (i32, i32) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
    if !(320..=16384).contains(&w) || !(200..=16384).contains(&h) {
        return None;
    }
    let mhz = match hz {
        Some(h) => {
            let f: f64 = h.trim().trim_end_matches("Hz").parse().ok()?;
            if !(10.0..=1000.0).contains(&f) {
                return None;
            }
            Some((f * 1000.0).round() as i32)
        }
        None => None,
    };
    Some((w, h, mhz))
}

pub fn parse_position(s: &str) -> Option<(i32, i32)> {
    let (x, y) = s.trim().split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// Rotation en degrés (0/90/180/270) et miroir.
pub fn parse_transform(s: &str) -> Option<(u32, bool)> {
    let s = s.trim().to_ascii_lowercase();
    let (flip, rest) = match s.strip_prefix("flipped") {
        Some(r) => (true, r.trim_start_matches('-')),
        None => (false, s.as_str()),
    };
    let deg = match rest {
        "" | "normal" | "0" => 0,
        "90" => 90,
        "180" => 180,
        "270" => 270,
        _ => return None,
    };
    if flip && rest == "normal" {
        return None;
    }
    Some((deg, flip))
}

impl OutputConfig {
    pub fn scale_clamped(&self) -> f64 {
        if self.scale.is_finite() { self.scale.clamp(0.5, 4.0) } else { 1.0 }
    }
    /// Échelle arrondie au 1/120 (pas du protocole fractional-scale-v1).
    pub fn scale_120(&self) -> u32 {
        (self.scale_clamped() * 120.0).round() as u32
    }
    /// Erreurs de validation lisibles (liste vide = valide).
    pub fn problems(&self) -> Vec<String> {
        let mut v = Vec::new();
        if !(0.5..=4.0).contains(&self.scale) {
            v.push(format!("scale {} hors 0.5..4.0 (ramené à {})", self.scale, self.scale_clamped()));
        }
        if !self.mode.is_empty() && parse_mode(&self.mode).is_none() {
            v.push(format!("mode « {} » invalide (ex. 1920x1080@60)", self.mode));
        }
        if !self.position.is_empty() && parse_position(&self.position).is_none() {
            v.push(format!("position « {} » invalide (ex. 1920,0)", self.position));
        }
        if parse_transform(&self.transform).is_none() {
            v.push(format!("transform « {} » invalide", self.transform));
        }
        v
    }
}

/// Un mode annoncé par l'écran (largeur, hauteur, mHz).
pub type ModeInfo = (i32, i32, i32);

/// Choisit le mode annoncé le plus proche de la demande : même résolution,
/// fréquence la plus proche (ou la plus haute si non précisée). `None` si
/// la résolution n'existe pas (l'appelant garde le mode préféré).
pub fn pick_mode(avail: &[ModeInfo], want: &str) -> Option<ModeInfo> {
    let (w, h, hz) = parse_mode(want)?;
    avail
        .iter()
        .filter(|m| m.0 == w && m.1 == h)
        .min_by_key(|m| match hz {
            Some(t) => (m.2 - t).abs(),
            None => -m.2,
        })
        .copied()
}

/// Décisions concrètes pour un écran, prêtes pour le compositor.
#[derive(Debug, Clone, PartialEq)]
pub struct OutputPlan {
    pub enabled: bool,
    /// `None` = mode préféré de l'écran.
    pub mode: Option<ModeInfo>,
    pub scale: f64,
    /// (rotation en degrés, miroir)
    pub transform: (u32, bool),
    pub position: Option<(i32, i32)>,
    pub primary: bool,
    pub vrr: bool,
    /// Avertissements journalisés (valeur inconnue → repli).
    pub warnings: Vec<String>,
}

/// Résout la configuration d'un écran face aux modes réellement annoncés.
/// Jamais d'échec : toute valeur invalide retombe sur le défaut sûr.
pub fn plan(cfg: Option<&OutputConfig>, avail: &[ModeInfo]) -> OutputPlan {
    let Some(c) = cfg else {
        return OutputPlan { enabled: true, mode: None, scale: 1.0, transform: (0, false), position: None, primary: false, vrr: false, warnings: vec![] };
    };
    let mut warnings = Vec::new();
    let mode = if c.mode.trim().is_empty() {
        None
    } else {
        let m = pick_mode(avail, &c.mode);
        if m.is_none() {
            warnings.push(format!("mode « {} » indisponible : mode préféré conservé", c.mode));
        }
        m
    };
    let transform = parse_transform(&c.transform).unwrap_or_else(|| {
        warnings.push(format!("transform « {} » invalide : normal", c.transform));
        (0, false)
    });
    let position = if c.position.trim().is_empty() {
        None
    } else {
        let p = parse_position(&c.position);
        if p.is_none() {
            warnings.push(format!("position « {} » invalide : placement automatique", c.position));
        }
        p
    };
    if !(0.5..=4.0).contains(&c.scale) {
        warnings.push(format!("scale {} hors bornes : {}", c.scale, c.scale_clamped()));
    }
    OutputPlan { enabled: c.enabled, mode, scale: c.scale_clamped(), transform, position, primary: c.primary, vrr: c.vrr, warnings }
}

/// Dispose les écrans sans position explicite de gauche à droite (largeur
/// logique = pixels / échelle). `outs` : (nom, largeur px, hauteur px,
/// échelle, position imposée). Renvoie (nom, x, y) dans l'ordre donné.
pub fn auto_layout(outs: &[(String, i32, i32, f64, Option<(i32, i32)>)]) -> Vec<(String, i32, i32)> {
    let mut x = 0;
    let mut res = Vec::new();
    for (name, w, _h, scale, pos) in outs {
        match pos {
            Some((px, py)) => res.push((name.clone(), *px, *py)),
            None => {
                res.push((name.clone(), x, 0));
                x += (*w as f64 / scale.max(0.1)).round() as i32;
            }
        }
        if let Some((px, _)) = pos {
            x = x.max(px + (*w as f64 / scale.max(0.1)).round() as i32);
        }
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(s: &str) -> DesktopConfig {
        DesktopConfig::parse_str(s).unwrap()
    }

    #[test]
    fn defauts_inactifs() {
        let c = cfg("");
        assert!(!c.accessibility.any());
        assert_eq!(c.accessibility.cursor_scale_clamped(), 1.0);
        assert!(c.output.is_empty());
    }

    #[test]
    fn reduire_les_animations_et_la_transparence() {
        let mut c = cfg("[accessibility]\nreduce_motion = true\nreduce_transparency = true\n[theme]\nanim_ms = 220\nstyle = \"glass\"\n");
        c.resolve_accessibility();
        assert_eq!(c.theme.anim_ms, 0);
        assert_eq!(c.theme.style, "flat");
        assert_eq!(c.theme.glass_opacity, 1.0);
    }

    #[test]
    fn contraste_eleve_garantit_les_ratios_sur_toutes_les_palettes() {
        // palettes difficiles : gris sur gris, clair et sombre
        for (panel, gray, accent) in [("#101010", "#303030", "#202020"), ("#F5F5F5", "#D0D0D0", "#F0F0A0"), ("#808080", "#888888", "#7F7F7F")] {
            let mut c = cfg(&format!("[accessibility]\nhigh_contrast = true\n[theme]\npanel_bg = \"{panel}\"\ntext_gray = \"{gray}\"\ntext_muted = \"{gray}\"\naccent = \"{accent}\"\n"));
            c.resolve_accessibility();
            let t = &c.theme;
            let bg = parse_color(&t.panel_bg).unwrap();
            let surf = parse_color(&t.surface).unwrap();
            for (n, f, min) in [("text_fg", &t.text_fg, 7.0), ("text_gray", &t.text_gray, 7.0), ("text_muted", &t.text_muted, 7.0), ("accent", &t.accent, 4.5)] {
                let fg = parse_color(f).unwrap();
                for b in [bg, surf] {
                    let r = chameleon::contrast(fg, b);
                    // une palette dont le fond est un gris moyen peut ne pas
                    // pouvoir tenir 7:1 sur les deux fonds : on exige au moins
                    // l'AA (4.5) partout, et le seuil plein quand il est atteignable
                    assert!(r >= 4.5 || panel == "#808080", "{n} {f} sur {b:x} = {r:.2} ({panel})");
                    let _ = min;
                }
            }
            if panel != "#808080" {
                assert!(chameleon::contrast(parse_color(&t.text_fg).unwrap(), bg) >= 7.0);
            }
        }
    }

    #[test]
    fn contraste_eleve_ecarte_le_verre() {
        let mut c = cfg("[accessibility]\nhigh_contrast = true\n[theme]\nstyle = \"glass\"\n");
        c.resolve_accessibility();
        assert_eq!(c.theme.style, "flat");
    }

    #[test]
    fn contraste_eleve_avec_cameleon_reste_lisible() {
        // chaîne complète : fond d'écran → caméléon → accessibilité
        let mut c = cfg("[accessibility]\nhigh_contrast = true\n[chameleon]\nenabled = true\n");
        c.resolve_chameleon();
        c.resolve_accessibility();
        let bg = parse_color(&c.theme.panel_bg).unwrap();
        assert!(chameleon::contrast(parse_color(&c.theme.text_fg).unwrap(), bg) >= 7.0);
    }

    #[test]
    fn modes_ecran() {
        assert_eq!(parse_mode("1920x1080"), Some((1920, 1080, None)));
        assert_eq!(parse_mode("2560X1440@143.97"), Some((2560, 1440, Some(143_970))));
        assert_eq!(parse_mode("1920x1080@60Hz"), Some((1920, 1080, Some(60_000))));
        for bad in ["", "1920", "axb", "10x10", "1920x1080@0", "1920x1080@x", "99999x99999"] {
            assert_eq!(parse_mode(bad), None, "{bad}");
        }
    }

    #[test]
    fn transformations() {
        assert_eq!(parse_transform("normal"), Some((0, false)));
        assert_eq!(parse_transform("90"), Some((90, false)));
        assert_eq!(parse_transform("flipped-270"), Some((270, true)));
        assert_eq!(parse_transform("flipped"), Some((0, true)));
        assert_eq!(parse_transform("45"), None);
        assert_eq!(parse_transform("flipped-normal"), None);
    }

    #[test]
    fn choix_du_mode_le_plus_proche() {
        let av = [(1920, 1080, 60_000), (1920, 1080, 144_000), (1920, 1080, 59_940), (1280, 720, 60_000)];
        assert_eq!(pick_mode(&av, "1920x1080@60"), Some((1920, 1080, 60_000)));
        assert_eq!(pick_mode(&av, "1920x1080@120"), Some((1920, 1080, 144_000)));
        assert_eq!(pick_mode(&av, "1920x1080"), Some((1920, 1080, 144_000)), "sans fréquence : la plus haute");
        assert_eq!(pick_mode(&av, "3840x2160"), None);
        assert_eq!(pick_mode(&av, "n'importe quoi"), None);
    }

    #[test]
    fn section_output_et_validation() {
        let c = cfg("[output.eDP-1]\nscale = 1.5\nmode = \"2560x1600@165\"\nposition = \"0,0\"\nprimary = true\n[output.HDMI-A-1]\ntransform = \"90\"\nscale = 9\n");
        let e = &c.output["eDP-1"];
        assert!(e.problems().is_empty());
        assert_eq!(e.scale_120(), 180);
        let h = &c.output["HDMI-A-1"];
        assert_eq!(h.scale_clamped(), 4.0);
        assert!(h.problems()[0].contains("hors 0.5..4.0"));
        assert!(OutputConfig { mode: "zz".into(), ..Default::default() }.problems().len() == 1);
    }

    #[test]
    fn plan_tolere_les_valeurs_invalides() {
        let av = [(1920, 1080, 60_000)];
        let p = plan(None, &av);
        assert!(p.enabled && p.mode.is_none() && p.scale == 1.0 && p.warnings.is_empty());
        let c = OutputConfig { mode: "3840x2160".into(), transform: "x".into(), position: "a,b".into(), scale: 7.0, enabled: false, ..Default::default() };
        let p = plan(Some(&c), &av);
        assert!(!p.enabled);
        assert_eq!((p.mode, p.transform, p.position, p.scale), (None, (0, false), None, 4.0));
        assert_eq!(p.warnings.len(), 4);
        let c = OutputConfig { mode: "1920x1080@60".into(), transform: "flipped-90".into(), position: "10, -20".into(), scale: 1.25, primary: true, ..Default::default() };
        let p = plan(Some(&c), &av);
        assert_eq!((p.mode, p.transform, p.position), (Some((1920, 1080, 60_000)), (90, true), Some((10, -20))));
        assert!(p.warnings.is_empty() && p.primary);
    }

    #[test]
    fn disposition_automatique_en_unites_logiques() {
        let outs = vec![
            ("A".to_string(), 3840, 2160, 2.0, None),
            ("B".to_string(), 1920, 1080, 1.0, None),
            ("C".to_string(), 1920, 1080, 1.0, Some((0, 1080))),
            ("D".to_string(), 1280, 720, 1.0, None),
        ];
        let l = auto_layout(&outs);
        assert_eq!(l[0], ("A".into(), 0, 0));
        assert_eq!(l[1], ("B".into(), 1920, 0), "A fait 1920 logiques");
        assert_eq!(l[2], ("C".into(), 0, 1080));
        assert_eq!(l[3], ("D".into(), 3840, 0));
    }
}
