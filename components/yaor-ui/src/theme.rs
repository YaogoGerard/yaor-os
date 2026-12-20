// Thème « Braise » sur les jetons des maquettes 2026 (refonte 2026 :
// `maquettes/ui-ux/screens/yaor-desktop-tokens.md`) partagé par les clients du
// bureau — lu par le panel, le dock et les autres outils layer-shell.
//
// Couleurs Argb8888 (0xAARRGGBB, converties en octets B,G,R,A au rendu)
// lues dans `[theme]` de `desktop.toml` : même contrat que le compositor,
// donc même crate `yaor-config`, aucun thème dupliqué. Une chaîne
// invalide retombe sur la palette canonique du branding **couleur par
// couleur** (jamais sur du noir par accident).

/// Palette du bureau : jetons de `maquettes/ui-ux/screens/yaor-desktop-tokens.md`
/// (refonte 2026) — couleurs, hiérarchie d'accent, surfaces et texte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub panel_bg: u32,
    pub accent: u32,
    pub accent_dark: u32,
    pub button_bg: u32,
    pub text_fg: u32,
    pub text_gray: u32,
    pub separator: u32,
    /// Couleurs sémantiques : succès, alerte, danger.
    pub ok: u32,
    pub warn: u32,
    pub danger: u32,
    /// Jetons structurels 2026 (hiérarchie d'accent, surfaces, texte tertiaire).
    pub accent_light: u32,
    pub accent_deep: u32,
    pub surface: u32,
    pub surface_content: u32,
    pub surface_elevated: u32,
    pub surface_card: u32,
    pub text_muted: u32,
    /// Thème clair (fond de panneau clair) : inverse les filets et survols.
    pub light: bool,
}

impl Theme {
    /// Palette canonique (jetons des maquettes 2026) : repli de chaque
    /// couleur et valeurs d'usine de `default.toml`.
    pub const CANONIQUE: Theme = Theme {
        panel_bg: 0xFF_0B_0B_0F,
        accent: 0xFF_E8_86_2E,
        accent_dark: 0xFF_B9_6A_1F,
        button_bg: 0xFF_1A_1A_21,
        text_fg: 0xFF_F2_E8_DC,
        text_gray: 0xFF_B8_B2_A8,
        separator: 0xFF_26_26_2C,
        ok: 0xFF_8B_D1_7C,
        warn: 0xFF_FB_BF_24,
        danger: 0xFF_E8_5C_4A,
        accent_light: 0xFF_FF_B2_59,
        accent_deep: 0xFF_7A_3E_10,
        surface: 0xFF_17_17_1D,
        surface_content: 0xFF_0F_0F_13,
        surface_elevated: 0xFF_1B_1B_22,
        surface_card: 0xFF_1A_1A_21,
        text_muted: 0xFF_8C_8C_98,
        light: false,
    };

    /// Palette Windows 11 sombre (profil Classique) : neutres #202020 /
    /// #2B2B2B, accent bleu clair #60CDFF, bordures discrètes. Utilisée
    /// par les clients du bureau quand le profil élu est Classique.
    pub const WIN11: Theme = Theme {
        panel_bg: 0xFF_20_20_20,
        accent: 0xFF_60_CD_FF,
        accent_dark: 0xFF_2E_8E_C8,
        button_bg: 0xFF_2D_2D_2D,
        text_fg: 0xFF_FF_FF_FF,
        text_gray: 0xFF_C5_C5_C5,
        separator: 0xFF_33_33_33,
        ok: 0xFF_6C_CC_5F,
        warn: 0xFF_FC_E1_00,
        danger: 0xFF_FF_99_A4,
        accent_light: 0xFF_99_EB_FF,
        accent_deep: 0xFF_00_4C_99,
        surface: 0xFF_20_20_20,
        surface_content: 0xFF_1F_1F_1F,
        surface_elevated: 0xFF_2D_2D_2D,
        surface_card: 0xFF_2B_2B_2B,
        text_muted: 0xFF_8A_8A_8A,
        light: false,
    };

    /// Palette Windows 11 sombre (Classique).
    pub fn win11() -> Theme {
        Theme::WIN11
    }

    /// Le profil Classique (et lui seul) adopte le chrome Windows 11
    /// neutre ; macOS-like et Tiling gardent le thème configuré.
    pub fn chrome_win11(profile: Option<yaor_config::Profile>) -> bool {
        profile == Some(yaor_config::Profile::Classic)
    }

    /// Thème d'un client du bureau selon le profil : WIN11 neutre en
    /// Classique, thème configuré sinon.
    pub fn theme_for(profile: Option<yaor_config::Profile>, t: &yaor_config::ThemeConfig) -> Theme {
        if Self::chrome_win11(profile) && !t.is_chameleon() {
            Theme::WIN11
        } else {
            Theme::from_config(t)
        }
    }

    /// Config `[theme]` pour le kit de verre : acrylic neutre Win11 en
    /// Classique (teinte sombre désaturée, flou modéré), thème configuré
    /// sinon.
    pub fn acrylic_for(
        profile: Option<yaor_config::Profile>,
        base: &yaor_config::ThemeConfig,
    ) -> yaor_config::ThemeConfig {
        if !Self::chrome_win11(profile) {
            return base.clone();
        }
        if base.is_chameleon() {
            // Acrylic Win11 aux couleurs du fond : géométrie neutre, teinte
            // et liseré dérivés du Caméléon (clair ou sombre).
            let mut t = base.clone();
            t.style = "glass".to_string();
            t.glass_blur = 32;
            t.glass_opacity = t.glass_opacity.max(0.86);
            t.glass_saturation = 1.0;
            t.glass_highlight = 0.0;
            t.glass_grain = 0.0;
            t.corner_radius = 8;
            return t;
        }
        let mut t = base.clone();
        t.style = "glass".to_string();
        t.glass_tint = "#202020".to_string();
        t.glass_opacity = 0.90;
        t.glass_saturation = 1.0;
        t.glass_blur = 32;
        t.glass_border = "#FFFFFF20".to_string();
        t.glass_highlight = 0.0;
        t.glass_grain = 0.0;
        t.corner_radius = 8;
        t
    }

    /// Résout `[theme]` : chaque couleur valide est reprise, chaque
    /// chaîne invalide retombe sur la canonique correspondante.
    pub fn from_config(t: &yaor_config::ThemeConfig) -> Theme {
        let d = Theme::CANONIQUE;
        let c = |s: &str, repli: u32| yaor_config::parse_color(s).unwrap_or(repli);
        let panel = c(&t.panel_bg, d.panel_bg);
        Theme {
            light: is_light_color(panel),
            panel_bg: c(&t.panel_bg, d.panel_bg),
            accent: c(&t.accent, d.accent),
            accent_dark: c(&t.accent_dark, d.accent_dark),
            button_bg: c(&t.button_bg, d.button_bg),
            text_fg: c(&t.text_fg, d.text_fg),
            text_gray: c(&t.text_gray, d.text_gray),
            separator: c(&t.separator, d.separator),
            ok: c(&t.ok, d.ok),
            warn: c(&t.warn, d.warn),
            danger: c(&t.danger, d.danger),
            accent_light: c(&t.accent_light, d.accent_light),
            accent_deep: c(&t.accent_deep, d.accent_deep),
            surface: c(&t.surface, d.surface),
            surface_content: c(&t.surface_content, d.surface_content),
            surface_elevated: c(&t.surface_elevated, d.surface_elevated),
            surface_card: c(&t.surface_card, d.surface_card),
            text_muted: c(&t.text_muted, d.text_muted),
        }
    }

    /// Filet « Trait » : blanc translucide en thème sombre, noir translucide
    /// en thème clair (alpha `a`).
    pub fn hairline(&self, a: u8) -> u32 {
        let base = if self.light { 0x0000_0000 } else { 0x00FF_FFFF };
        (base & 0x00FF_FFFF) | ((a as u32) << 24)
    }

    /// Éclaircit (sombre) ou assombrit (clair) `c` de `k` : états survol et
    /// pression, dans le sens qui reste visible sur le fond du thème.
    pub fn lift(&self, c: u32, k: f32) -> u32 {
        let target = if self.light { 0x0000_0000 } else { 0x00FF_FFFF };
        crate::icons::mix(c, target, k)
    }

    /// Liseré des surfaces au repos (pilules de la taskbar, tuiles du
    /// dock) : gris secondaire atténué — le thème ne porte pas de
    /// couleur dédiée.
    pub fn rest_border(&self) -> u32 {
        dim(self.text_gray, 0.62)
    }
}

/// Couleur claire ? (luminance perceptuelle > 50 %).
pub fn is_light_color(c: u32) -> bool {
    let lum = (c >> 16 & 0xFF) * 299 + (c >> 8 & 0xFF) * 587 + (c & 0xFF) * 114;
    lum > 128 * 1000
}

/// Atténue les composantes RVB d'une couleur 0xAARRGGBB (alpha
/// conservé) — dérivations de palette (liseré au repos, survol).
pub fn dim(color: u32, factor: f64) -> u32 {
    let f = factor.clamp(0.0, 1.0);
    let ch = |shift: u32| {
        let v = ((color >> shift) & 0xFF) as f64 * f;
        ((v.round() as u32) & 0xFF) << shift
    };
    (color & 0xFF00_0000) | ch(16) | ch(8) | ch(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dim_attenue_les_composantes_sans_toucher_l_alpha() {
        assert_eq!(dim(0xFF8A8A92, 1.0), 0xFF8A8A92);
        assert_eq!(dim(0xFF8A8A92, 0.5), 0xFF454549);
        assert_eq!(dim(0xFFFF_FFFF, 0.0), 0xFF000000);
        assert_eq!(dim(0x808A8A92, 2.0), 0x808A8A92, "facteur borné à 1");
    }

    #[test]
    fn theme_replie_couleur_par_couleur() {
        let cfg = yaor_config::ThemeConfig {
            accent: "#00AAFF".to_string(),
            panel_bg: "invalide".to_string(),
            ..Default::default()
        };
        let t = Theme::from_config(&cfg);
        assert_eq!(t.accent, 0xFF00AAFF, "couleur valide reprise");
        assert_eq!(t.panel_bg, Theme::CANONIQUE.panel_bg, "repli canonique");
        assert_eq!(t.text_fg, Theme::CANONIQUE.text_fg, "champ absent : défaut");
    }

    #[test]
    fn theme_clair_inverse_filets_et_survols() {
        let cfg = yaor_config::presets::papier();
        let t = Theme::from_config(&cfg);
        assert!(t.light);
        assert_eq!(t.hairline(0x14), 0x14_00_00_00);
        assert_eq!(Theme::CANONIQUE.hairline(0x14), 0x14_FF_FF_FF);
        assert!(!Theme::CANONIQUE.light && !Theme::WIN11.light);
        assert_eq!(Theme::CANONIQUE.lift(0xFF000000, 1.0) & 0xFFFFFF, 0xFFFFFF);
        assert_eq!(t.lift(0xFFFFFFFF, 1.0) & 0xFFFFFF, 0);
    }

    #[test]
    fn chameleon_remplace_le_chrome_win11() {
        let mut cfg = yaor_config::ThemeConfig::default();
        let classic = Some(yaor_config::Profile::Classic);
        assert_eq!(Theme::theme_for(classic, &cfg), Theme::WIN11);
        cfg.name = yaor_config::CHAMELEON_NAME.to_string();
        cfg.accent = "#00AAFF".into();
        assert_eq!(Theme::theme_for(classic, &cfg).accent, 0xFF00AAFF);
        assert_eq!(Theme::acrylic_for(classic, &cfg).corner_radius, 8);
        assert_eq!(Theme::acrylic_for(classic, &cfg).glass_tint, cfg.glass_tint);
    }

    #[test]
    fn liseré_au_repos_derive_du_gris_secondaire() {
        let t = Theme::CANONIQUE;
        assert_eq!(t.rest_border(), dim(t.text_gray, 0.62));
        assert_ne!(t.rest_border(), t.text_gray);
    }

    #[test]
    fn jetons_maquettes_2026_reprennent_le_preset_usine() {
        // Le thème résolu depuis le préset d'usine porte exactement les
        // jetons du rendu (yaor-desktop-tokens.md), pas d'ancienne palette.
        let cfg = yaor_config::ThemeConfig::default();
        let t = Theme::from_config(&cfg);
        assert_eq!(t, Theme::CANONIQUE);
        assert_eq!(t.accent, 0xFF_E8_86_2E);
        assert_eq!(t.accent_light, 0xFF_FF_B2_59);
        assert_eq!(t.accent_deep, 0xFF_7A_3E_10);
        assert_eq!(t.surface, 0xFF_17_17_1D);
        assert_eq!(t.surface_content, 0xFF_0F_0F_13);
        assert_eq!(t.surface_elevated, 0xFF_1B_1B_22);
        assert_eq!(t.surface_card, 0xFF_1A_1A_21);
        assert_eq!(t.text_muted, 0xFF_8C_8C_98);
        assert_eq!(t.ok, 0xFF_8B_D1_7C);
        assert_eq!(t.danger, 0xFF_E8_5C_4A);
    }
}
