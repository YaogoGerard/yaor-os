// Modèle, mise en page, hit-test et dessin de l'app Réglages (v0.8).
//
// Refonte « Réglages Windows 11 » (arbitrage porteur 17/12/2026) : barre
// latérale de catégories avec icônes, panneaux à cartes, page
// Personnalisation (thème Sombre/Clair « Papier », effets de transparence,
// accent, fond d'écran, préréglages), page Système (profil du bureau,
// luminosité, son, batterie, machine), page Réseau (Wi-Fi réel via iwd),
// page Applications (catalogue .desktop) et page Compte.
//
// Pur : aucune dépendance Wayland — tout se teste (et se rend en image)
// hors session. `main.rs` ne relie que pointeur, clavier, wl_shm et le
// fichier `desktop.toml`.
//
// Profil courant : l'app s'adapte au profil élu (`[profile] name`) —
// largeur de la barre latérale, rayon des cartes, style de l'entrée
// sélectionnée (filet ambre Classique, pastille pleine macOS-like, cadre
// tracé Tiling).

use yaor_assets::AppEntry;
use yaor_config::{presets, Profile, ThemeConfig};
use yaor_sys::{
    Battery, DiskUsage, MemoryUsage, NetKind, Network, Snapshot, WifiNetwork, WifiState,
};
use yaor_ui::icons::Icon;
use yaor_ui::text::Weight;
use yaor_ui::{dim, fit_text, CpuPainter, Painter, Rect, Theme};

/// Taille préférée de la fenêtre (px logiques).
pub const PREF_W: i32 = 920;
pub const PREF_H: i32 = 704;
pub const MIN_W: i32 = 720;
pub const MIN_H: i32 = 664;

/// Image de marque et variante nuit (fonds réels du rootfs).
pub const WALLPAPERS: [(&str, &str); 2] = [
    ("Marque", "/usr/share/yaor/fond_ecran.png"),
    ("Nuit", "/usr/share/yaor/fond_ecran_sombre.png"),
];

/// Catégories de la barre latérale (ordre d'affichage).
pub const PAGES: [&str; 6] = [
    "Compte",
    "Système",
    "Réseau",
    "Personnalisation",
    "Matière",
    "Applications",
];
pub const PAGE_ICONS: [Icon; 6] = [
    Icon::User,
    Icon::Layers,
    Icon::Wifi,
    Icon::Sliders,
    Icon::Window,
    Icon::Grid,
];

pub const PROFILES: [(&str, Profile, &str); 3] = [
    ("Classique", Profile::Classic, "Barre des tâches et menu"),
    ("macOS-like", Profile::Macos, "Barre de menus et dock"),
    ("Tiling", Profile::Tiling, "Barres et fenêtres tuilées"),
];

/// Curseurs : matière du verre (page Matière) et réglages système (page
/// Système). Les six premiers sont ceux de `SLIDERS` (thème).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slider {
    Blur,
    Opacity,
    Saturation,
    Radius,
    Shadow,
    Anim,
    Volume,
    Brightness,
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
            Slider::Volume => "Volume",
            Slider::Brightness => "Luminosité",
        }
    }
    /// Clé `[theme]` correspondante (même nom que `yaor-ctl theme tune`).
    /// Vide pour les curseurs système.
    pub fn key(self) -> &'static str {
        match self {
            Slider::Blur => "glass_blur",
            Slider::Opacity => "glass_opacity",
            Slider::Saturation => "glass_saturation",
            Slider::Radius => "corner_radius",
            Slider::Shadow => "shadow",
            Slider::Anim => "anim_ms",
            Slider::Volume | Slider::Brightness => "",
        }
    }
    /// Curseur propre au verre (grisé en thème plat).
    pub fn glass_only(self) -> bool {
        matches!(self, Slider::Blur | Slider::Opacity | Slider::Saturation)
    }
    pub fn system(self) -> bool {
        matches!(self, Slider::Volume | Slider::Brightness)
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
            Slider::Volume | Slider::Brightness => (0.0, 100.0),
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
    Nav(usize),
    Mode(bool), // true = thème clair « Papier »
    Transparency,
    Swatch(usize),
    Preset(usize),
    Wallpaper(usize),
    Profile(usize),
    Slider(Slider),
    WifiRow(usize),
    WifiScan,
    Mute,
    AppLaunch(usize),
    /// Style des surfaces : true = verre.
    Style(bool),
    /// Interrupteur Caméléon (palette dérivée du fond d'écran).
    Chameleon,
    /// Mode du Caméléon : 0 auto, 1 sombre, 2 clair.
    ChameleonMode(usize),
}

/// Modes du Caméléon, dans l'ordre des segments (valeur TOML, libellé).
pub const CHAMELEON_MODES: [(&str, &str); 3] =
    [("auto", "Auto"), ("dark", "Sombre"), ("light", "Clair")];

/// État de l'app : thème édité, page courante, système réel.
#[derive(Debug, Clone)]
pub struct Model {
    pub theme: ThemeConfig,
    /// `[chameleon]` du fichier (réglages, pas la palette résolue).
    pub chameleon: yaor_config::ChameleonConfig,
    pub page: usize,
    pub drag: Option<Slider>,
    pub profile: Option<Profile>,
    pub wallpaper: String,
    pub snap: Snapshot,
    pub wifi: Option<WifiState>,
    pub wifi_pass: Option<(String, String)>,
    pub wifi_error: Option<String>,
    pub apps: Vec<AppEntry>,
    pub host: String,
    pub user: String,
    pub mem: Option<MemoryUsage>,
    pub disk: Option<DiskUsage>,
    pub version: &'static str,
}

fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect {
        x,
        y,
        w: w.max(0),
        h: h.max(0),
    }
}

fn inside(r: Rect, x: i32, y: i32) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}

impl Model {
    pub fn new(theme: ThemeConfig) -> Model {
        Model {
            theme,
            chameleon: yaor_config::ChameleonConfig::default(),
            page: 0,
            drag: None,
            profile: None,
            wallpaper: WALLPAPERS[0].1.to_string(),
            snap: Snapshot::default(),
            wifi: None,
            wifi_pass: None,
            wifi_error: None,
            apps: Vec::new(),
            host: "yaor".to_string(),
            user: "Utilisateur".to_string(),
            mem: None,
            disk: None,
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    /// Applique la configuration relue du fichier (SIGHUP ou écriture).
    pub fn apply_config(&mut self, cfg: &yaor_config::DesktopConfig) {
        self.theme = cfg.theme.clone();
        self.chameleon = cfg.chameleon.clone();
        self.profile = cfg.profile.name;
        self.wallpaper = cfg.wallpaper.path.clone();
    }

    pub fn is_glass(&self) -> bool {
        self.theme.is_glass()
    }

    /// Thème clair ? (fond de surface clair — « Papier » ou personnalisé).
    pub fn is_light(&self) -> bool {
        let c = yaor_config::parse_color(&self.theme.panel_bg).unwrap_or(0xFF0B0B0F);
        let lum = (c >> 16 & 0xFF) * 299 + (c >> 8 & 0xFF) * 587 + (c & 0xFF) * 114;
        lum > 128 * 1000
    }

    pub fn effective_profile(&self) -> Profile {
        self.profile.unwrap_or(Profile::Classic)
    }

    /// Rayon des cartes : 8 Classique (Windows 11), 12 macOS-like, 4 Tiling.
    pub fn radius(&self) -> i32 {
        match self.effective_profile() {
            Profile::Classic => 8,
            Profile::Macos => 12,
            Profile::Tiling => 4,
        }
    }

    /// Largeur de la barre latérale selon le profil.
    pub fn sidebar_w(&self) -> i32 {
        match self.effective_profile() {
            Profile::Classic => 232,
            Profile::Macos => 208,
            Profile::Tiling => 192,
        }
    }

    pub fn profile_label(&self) -> &'static str {
        match self.profile {
            Some(Profile::Classic) => "Classique",
            Some(Profile::Macos) => "macOS-like",
            Some(Profile::Tiling) => "Tiling",
            None => "Aucun",
        }
    }

    /// Préset actif (nom du thème) s'il correspond à un préset connu.
    pub fn active_preset(&self) -> Option<usize> {
        presets::NAMES.iter().position(|n| *n == self.theme.name)
    }

    // --- valeurs des curseurs ---------------------------------------------------

    pub fn value(&self, s: Slider) -> f64 {
        let t = &self.theme;
        match s {
            Slider::Blur => t.glass_blur as f64,
            Slider::Opacity => t.glass_opacity,
            Slider::Saturation => t.glass_saturation,
            Slider::Radius => t.corner_radius as f64,
            Slider::Shadow => t.shadow,
            Slider::Anim => t.anim_ms as f64,
            Slider::Volume => self.snap.volume.map(|v| v.percent as f64).unwrap_or(0.0),
            Slider::Brightness => self
                .snap
                .backlight
                .as_ref()
                .map(|b| b.percent() as f64)
                .unwrap_or(0.0),
        }
    }

    /// Position normalisée 0..1.
    pub fn fraction(&self, s: Slider) -> f64 {
        let (lo, hi) = s.range();
        ((self.value(s) - lo) / (hi - lo)).clamp(0.0, 1.0)
    }

    /// Pose la valeur depuis une fraction 0..1.
    pub fn set_fraction(&mut self, s: Slider, f: f64) {
        let (lo, hi) = s.range();
        let v = lo + f.clamp(0.0, 1.0) * (hi - lo);
        match s {
            Slider::Volume => {
                if let Some(vol) = self.snap.volume.as_mut() {
                    vol.percent = v.round() as u8;
                    vol.muted = false;
                }
                return;
            }
            Slider::Brightness => {
                if let Some(b) = self.snap.backlight.as_mut() {
                    b.value = b.raw_for_percent(v.round() as u8);
                }
                return;
            }
            _ => {}
        }
        let t = &mut self.theme;
        match s {
            Slider::Blur => t.glass_blur = v.round() as u32,
            Slider::Opacity => t.glass_opacity = (v * 100.0).round() / 100.0,
            Slider::Saturation => t.glass_saturation = (v * 20.0).round() / 20.0,
            Slider::Radius => t.corner_radius = v.round() as u32,
            Slider::Shadow => t.shadow = (v * 100.0).round() / 100.0,
            Slider::Anim => t.anim_ms = ((v / 10.0).round() * 10.0) as u32,
            Slider::Volume | Slider::Brightness => unreachable!(),
        }
        presets::clamp_theme(t);
    }

    /// Valeur TOML-texte pour `tune_text` (même format que la CLI).
    pub fn value_text(&self, s: Slider) -> String {
        match s {
            Slider::Blur | Slider::Radius | Slider::Anim | Slider::Volume | Slider::Brightness => {
                format!("{}", self.value(s).round() as u32)
            }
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
            Slider::Volume | Slider::Brightness => format!("{} %", v.round() as u32),
        }
    }

    // --- géométrie partagée dessin / clic ---------------------------------------

    fn left(&self, _w: i32) -> i32 {
        self.sidebar_w() + 32
    }

    fn cw(&self, w: i32) -> i32 {
        (w - self.left(w) - 32).max(120)
    }

    fn nav_rect(&self, _w: i32, _h: i32, i: usize) -> Rect {
        rect(12, 78 + i as i32 * 44, self.sidebar_w() - 24, 40)
    }

    fn mode_rect(&self, w: i32, light: bool) -> Rect {
        let cw = self.cw(w);
        let bw = (cw - 10) / 2;
        rect(self.left(w) + if light { bw + 10 } else { 0 }, 104, bw, 64)
    }

    fn transparency_rect(&self, w: i32) -> Rect {
        rect(self.left(w), 198, self.cw(w), 50)
    }

    /// Carte Caméléon : sous « Effets de transparence ».
    fn chameleon_rect(&self, w: i32) -> Rect {
        rect(self.left(w), 258, self.cw(w), 52)
    }

    fn chameleon_switch_rect(&self, w: i32) -> Rect {
        let c = self.chameleon_rect(w);
        rect(c.x + c.w - 56, c.y + 14, 44, 24)
    }

    /// Segment `i` (0 auto, 1 sombre, 2 clair) du mode Caméléon.
    fn chameleon_seg_rect(&self, w: i32, i: usize) -> Rect {
        let c = self.chameleon_rect(w);
        let x0 = c.x + c.w - 56 - 12 - 176;
        rect(x0 + i as i32 * 60, c.y + 13, 56, 26)
    }

    fn swatch_pos(&self, w: i32, i: usize) -> (i32, i32) {
        (self.left(w) + 16 + i as i32 * 42, 362)
    }

    fn wallpaper_rect(&self, w: i32, i: usize) -> Rect {
        let cw = self.cw(w);
        let bw = (cw - 10) / 2;
        rect(self.left(w) + i as i32 * (bw + 10), 422, bw, 84)
    }

    fn preset_rect(&self, w: i32, i: usize) -> Rect {
        let n = presets::NAMES.len() as i32;
        let gap = 8;
        let bw = (self.cw(w) - (n - 1) * gap) / n;
        rect(self.left(w) + i as i32 * (bw + gap), 548, bw, 104)
    }

    fn profile_rect(&self, w: i32, i: usize) -> Rect {
        let cw = self.cw(w);
        let bw = (cw - 20) / 3;
        rect(self.left(w) + i as i32 * (bw + 10), 98, bw, 78)
    }

    fn theme_track(&self, w: i32) -> (i32, i32) {
        (self.left(w) + 150, w - 32 - 78)
    }

    fn brightness_track(&self, w: i32) -> (i32, i32) {
        (self.left(w) + 150, w - 32 - 120)
    }

    fn volume_track(&self, w: i32) -> (i32, i32) {
        (self.left(w) + 150, w - 32 - 150)
    }

    fn mute_rect(&self, w: i32) -> Rect {
        rect(w - 32 - 40, 292, 40, 34)
    }

    fn wifi_scan_rect(&self, w: i32) -> Rect {
        rect(w - 32 - 96, 160, 96, 30)
    }

    fn wifi_field_rect(&self, w: i32) -> Rect {
        rect(self.left(w), 226, self.cw(w), 36)
    }

    fn wifi_row_rect(&self, w: i32, i: usize) -> Rect {
        rect(self.left(w), 208 + i as i32 * 42, self.cw(w), 36)
    }

    fn app_rect(&self, w: i32, i: usize) -> Rect {
        rect(self.left(w), 88 + i as i32 * 48, self.cw(w), 42)
    }

    fn slider_track(&self, w: i32, s: Slider) -> (i32, i32) {
        match s {
            Slider::Volume => self.volume_track(w),
            Slider::Brightness => self.brightness_track(w),
            _ => self.theme_track(w),
        }
    }

    /// Fraction horizontale d'un point `x` sur la piste d'un curseur.
    pub fn fraction_at(&self, w: i32, x: i32, s: Slider) -> f64 {
        let (x0, x1) = self.slider_track(w, s);
        ((x - x0) as f64 / (x1 - x0).max(1) as f64).clamp(0.0, 1.0)
    }

    pub fn hit(&self, w: i32, h: i32, x: i32, y: i32) -> Hit {
        for i in 0..PAGES.len() {
            if inside(self.nav_rect(w, h, i), x, y) {
                return Hit::Nav(i);
            }
        }
        if x < self.sidebar_w() {
            return Hit::None;
        }
        match self.page {
            0 => Hit::None,
            1 => {
                for i in 0..3 {
                    if inside(self.profile_rect(w, i), x, y) {
                        return Hit::Profile(i);
                    }
                }
                if self.snap.backlight.is_some() {
                    let (x0, x1) = self.brightness_track(w);
                    if (214..=252).contains(&y) && x >= x0 - 12 && x <= x1 + 12 {
                        return Hit::Slider(Slider::Brightness);
                    }
                }
                if self.snap.volume.is_some() {
                    let (x0, x1) = self.volume_track(w);
                    if (288..=326).contains(&y) && x >= x0 - 12 && x <= x1 + 12 {
                        return Hit::Slider(Slider::Volume);
                    }
                    if inside(self.mute_rect(w), x, y) {
                        return Hit::Mute;
                    }
                }
                Hit::None
            }
            2 => {
                let Some(wi) = &self.wifi else {
                    return Hit::None;
                };
                if inside(self.wifi_scan_rect(w), x, y) {
                    return Hit::WifiScan;
                }
                if self.wifi_pass.is_some() {
                    return Hit::None;
                }
                for i in 0..wi.networks.len().min(7) {
                    if inside(self.wifi_row_rect(w, i), x, y) {
                        return Hit::WifiRow(i);
                    }
                }
                Hit::None
            }
            3 => {
                if inside(self.mode_rect(w, false), x, y) {
                    return Hit::Mode(false);
                }
                if inside(self.mode_rect(w, true), x, y) {
                    return Hit::Mode(true);
                }
                if inside(self.transparency_rect(w), x, y) {
                    return Hit::Transparency;
                }
                if self.chameleon.enabled {
                    for i in 0..CHAMELEON_MODES.len() {
                        if inside(self.chameleon_seg_rect(w, i), x, y) {
                            return Hit::ChameleonMode(i);
                        }
                    }
                }
                if inside(self.chameleon_rect(w), x, y) {
                    return Hit::Chameleon;
                }
                for i in 0..SWATCHES.len() {
                    let (cx, cy) = self.swatch_pos(w, i);
                    if (x - cx).pow(2) + (y - cy).pow(2) <= 16 * 16 {
                        return Hit::Swatch(i);
                    }
                }
                for i in 0..WALLPAPERS.len() {
                    if inside(self.wallpaper_rect(w, i), x, y) {
                        return Hit::Wallpaper(i);
                    }
                }
                for i in 0..presets::NAMES.len() {
                    if inside(self.preset_rect(w, i), x, y) {
                        return Hit::Preset(i);
                    }
                }
                Hit::None
            }
            4 => {
                let bw = (self.cw(w) - 10) / 2;
                for i in 0..2 {
                    let r = rect(self.left(w) + i * (bw + 10), 122, bw, 56);
                    if inside(r, x, y) {
                        return Hit::Style(i == 1);
                    }
                }
                let (x0, x1) = self.theme_track(w);
                for (i, s) in SLIDERS.iter().enumerate() {
                    let ry = 226 + i as i32 * 42;
                    if (ry..ry + 32).contains(&y) && x >= x0 - 12 && x <= x1 + 12 {
                        return Hit::Slider(*s);
                    }
                }
                Hit::None
            }
            5 => {
                for i in 0..self.apps.len().min(9) {
                    if inside(self.app_rect(w, i), x, y) {
                        return Hit::AppLaunch(i);
                    }
                }
                Hit::None
            }
            _ => Hit::None,
        }
    }

    // --- dessin -----------------------------------------------------------------

    /// Dessin complet dans un canvas Argb8888 `w`×`h` (rastériseur CPU).
    pub fn draw(&self, canvas: &mut [u8], w: i32, h: i32) {
        self.paint(&mut CpuPainter::new(canvas, w, h));
    }

    /// Émet les ordres de dessin vers un `Painter`.
    pub fn paint(&self, p: &mut dyn Painter) {
        let (w, h) = p.size();
        // Profil Classique sombre : palette Windows 11 neutre (accent
        // bleu clair #60CDFF) ; le mode clair « Papier » et les autres
        // profils gardent le thème configuré.
        let th = if self.effective_profile() == Profile::Classic
            && !self.is_light()
            && !self.theme.is_chameleon()
        {
            Theme::WIN11
        } else {
            Theme::from_config(&self.theme)
        };
        let r = self.radius();
        p.fill_rect(rect(0, 0, w, h), th.panel_bg);

        // Barre latérale
        let sw = self.sidebar_w();
        p.fill_rect(rect(0, 0, sw, h), th.surface_content);
        p.fill_rect(rect(sw - 1, 0, 1, h), th.separator);
        p.text("Réglages", 16, 18, 20, Weight::Bold, th.text_fg);
        let sub = format!("Profil : {}", self.profile_label());
        p.text(
            &fit_text(p, &sub, sw - 28, 10, Weight::Regular),
            16,
            48,
            10,
            Weight::Regular,
            th.text_gray,
        );

        for (i, name) in PAGES.iter().enumerate() {
            let nr = self.nav_rect(w, h, i);
            let sel = i == self.page;
            let fg;
            match self.effective_profile() {
                Profile::Macos => {
                    if sel {
                        p.fill_rrect(nr, 16, th.accent);
                        fg = th.panel_bg;
                    } else {
                        fg = th.text_fg;
                    }
                    p.icon(PAGE_ICONS[i], nr.x + 12, nr.y + 10, 20, fg);
                    p.text(
                        name,
                        nr.x + 42,
                        nr.y + 12,
                        13,
                        if sel { Weight::Bold } else { Weight::Regular },
                        fg,
                    );
                }
                Profile::Tiling => {
                    if sel {
                        p.fill_rrect(nr, 2, th.button_bg);
                        p.stroke_rrect(nr, 2, 1, th.accent);
                        fg = th.accent;
                    } else {
                        fg = th.text_fg;
                    }
                    p.icon(PAGE_ICONS[i], nr.x + 12, nr.y + 10, 20, fg);
                    let wl =
                        p.text_width(name, 13, if sel { Weight::Bold } else { Weight::Regular });
                    p.text(
                        name,
                        nr.x + 42,
                        nr.y + 12,
                        13,
                        if sel { Weight::Bold } else { Weight::Regular },
                        fg,
                    );
                    if sel {
                        p.fill_rect(rect(nr.x + nr.w - wl - 20, nr.y + 18, 4, 4), th.accent);
                    }
                }
                Profile::Classic => {
                    if sel {
                        // Windows 11 : ligne neutre #2F2F2F + barre
                        // d'accent 3 px, icône et texte blancs.
                        p.fill_rrect(nr, 6, 0xFF_2F_2F_2F);
                        p.fill_rrect(rect(nr.x, nr.y + (nr.h - 18) / 2, 3, 18), 2, th.accent);
                        fg = th.text_fg;
                    } else {
                        fg = th.text_fg;
                    }
                    p.icon(
                        PAGE_ICONS[i],
                        nr.x + 12,
                        nr.y + 10,
                        20,
                        if sel { th.text_fg } else { th.text_gray },
                    );
                    p.text(
                        name,
                        nr.x + 42,
                        nr.y + 12,
                        13,
                        if sel { Weight::Bold } else { Weight::Regular },
                        fg,
                    );
                }
            }
        }

        // Carte utilisateur en bas de la barre latérale
        let uy = h - 74;
        p.fill_rrect(rect(12, uy, sw - 24, 58), r, th.button_bg);
        p.fill_circle(36, uy + 29, 16, th.surface_elevated);
        p.icon(Icon::User, 27, uy + 20, 18, th.accent);
        p.text(
            &fit_text(p, &self.user, sw - 82, 12, Weight::Bold),
            58,
            uy + 12,
            12,
            Weight::Bold,
            th.text_fg,
        );
        p.text(
            &fit_text(p, &self.host, sw - 82, 10, Weight::Regular),
            58,
            uy + 30,
            10,
            Weight::Regular,
            th.text_gray,
        );

        match self.page {
            0 => self.paint_account(p, &th, w),
            1 => self.paint_system(p, &th, w),
            2 => self.paint_network(p, &th, w),
            3 => self.paint_personalisation(p, &th, w),
            4 => self.paint_material(p, &th, w),
            _ => self.paint_apps(p, &th, w),
        }
    }

    fn page_header(&self, p: &mut dyn Painter, th: &Theme, w: i32, title: &str, subtitle: &str) {
        p.text(title, self.left(w), 22, 26, Weight::Bold, th.text_fg);
        p.text(subtitle, self.left(w), 58, 12, Weight::Regular, th.text_gray);
    }

    fn paint_account(&self, p: &mut dyn Painter, th: &Theme, w: i32) {
        let lx = self.left(w);
        self.page_header(p, th, w, "Compte", "Votre session sur ce bureau");
        let r = self.radius();
        p.fill_circle(lx + 40, 138, 38, th.button_bg);
        p.icon(Icon::User, lx + 20, 118, 40, th.accent);
        p.text(&self.user, lx + 96, 118, 20, Weight::Bold, th.text_fg);
        p.text(&self.host, lx + 96, 148, 12, Weight::Regular, th.text_gray);
        let card = rect(lx, 204, self.cw(w), 172);
        p.fill_rrect(card, r, th.surface_card);
        p.stroke_rrect(card, r, 1, th.separator);
        let rows = [
            ("Utilisateur", self.user.clone()),
            ("Hôte", self.host.clone()),
            ("Session", "Wayland — YAOR OS".to_string()),
            ("Version", format!("YAOR OS {}", self.version)),
        ];
        for (i, (k, v)) in rows.iter().enumerate() {
            let y = 222 + i as i32 * 38;
            if i > 0 {
                p.fill_rect(
                    rect(lx + 18, y - 6, self.cw(w) - 36, 1),
                    yaor_ui::widgets::hairline(0x10),
                );
            }
            p.text(k, lx + 18, y, 12, Weight::Regular, th.text_gray);
            let shown = fit_text(p, v, self.cw(w) - 150, 12, Weight::Bold);
            let vw = p.text_width(&shown, 12, Weight::Bold);
            p.text(
                &shown,
                lx + self.cw(w) - 18 - vw,
                y,
                12,
                Weight::Bold,
                th.text_fg,
            );
        }
    }

    fn paint_system(&self, p: &mut dyn Painter, th: &Theme, w: i32) {
        let lx = self.left(w);
        let r = self.radius();
        self.page_header(
            p,
            th,
            w,
            "Système",
            "Profil du bureau, affichage, son et machine",
        );

        self.section(p, th, "PROFIL DU BUREAU", lx, 76);
        let cur = self.profile;
        for (i, (name, prof, desc)) in PROFILES.iter().enumerate() {
            let rc = self.profile_rect(w, i);
            let sel = cur == Some(*prof);
            p.fill_rrect(
                rc,
                r,
                if sel {
                    yaor_ui::widgets::tint(th.accent, 0x2E)
                } else {
                    th.surface_card
                },
            );
            p.stroke_rrect(
                rc,
                r,
                if sel { 2 } else { 1 },
                if sel { th.accent } else { th.separator },
            );
            p.text(
                name,
                rc.x + 14,
                rc.y + 16,
                13,
                Weight::Bold,
                if sel { th.accent } else { th.text_fg },
            );
            p.text(
                &fit_text(p, desc, rc.w - 28, 10, Weight::Regular),
                rc.x + 14,
                rc.y + 42,
                10,
                Weight::Regular,
                th.text_gray,
            );
        }

        self.section(p, th, "AFFICHAGE", lx, 194);
        if let Some(b) = self.snap.backlight.as_ref() {
            let (x0, x1) = self.brightness_track(w);
            let cy = 234;
            p.icon(Icon::Sun, lx + 4, cy - 10, 20, th.text_fg);
            p.text(
                "Luminosité",
                lx + 34,
                cy - 8,
                12,
                Weight::Regular,
                th.text_fg,
            );
            yaor_ui::widgets::slider(
                p,
                th,
                x0,
                cy - yaor_ui::widgets::GAUGE_RAIL / 2,
                x1 - x0,
                b.percent() as f64 / 100.0,
                false,
            );
            let val = format!("{} %", b.percent());
            let vw = p.text_width(&val, 12, Weight::Regular);
            p.text(
                &val,
                x1 + 44 - vw,
                cy - 8,
                12,
                Weight::Regular,
                th.text_gray,
            );
        } else {
            p.text(
                "Aucun rétroéclairage détecté sur cette machine.",
                lx,
                224,
                12,
                Weight::Regular,
                th.text_gray,
            );
        }

        self.section(p, th, "SON", lx, 272);
        if let Some(v) = self.snap.volume {
            let (x0, x1) = self.volume_track(w);
            let cy = 310;
            p.icon(
                if v.muted || v.percent == 0 {
                    Icon::VolumeMute
                } else {
                    Icon::Volume
                },
                lx + 4,
                cy - 10,
                20,
                th.text_fg,
            );
            p.text("Volume", lx + 34, cy - 8, 12, Weight::Regular, th.text_fg);
            yaor_ui::widgets::slider(
                p,
                th,
                x0,
                cy - yaor_ui::widgets::GAUGE_RAIL / 2,
                x1 - x0,
                v.percent as f64 / 100.0,
                v.muted,
            );
            let val = if v.muted {
                "Muet".to_string()
            } else {
                format!("{} %", v.percent)
            };
            let vw = p.text_width(&val, 12, Weight::Regular);
            p.text(
                &val,
                x1 + 44 - vw,
                cy - 8,
                12,
                Weight::Regular,
                th.text_gray,
            );
            let mr = self.mute_rect(w);
            p.fill_rrect(mr, r, if v.muted { th.accent } else { th.button_bg });
            p.icon(
                if v.muted {
                    Icon::VolumeMute
                } else {
                    Icon::Volume
                },
                mr.x + 10,
                mr.y + 7,
                20,
                if v.muted { th.panel_bg } else { th.text_fg },
            );
        } else {
            p.text(
                "Aucune carte son détectée.",
                lx,
                302,
                12,
                Weight::Regular,
                th.text_gray,
            );
        }

        self.section(p, th, "BATTERIE", lx, 354);
        match self.snap.battery {
            Some(Battery { percent, charging }) => {
                let txt = if charging {
                    format!("{percent} % — en charge")
                } else {
                    format!("{percent} % — sur batterie")
                };
                p.icon(
                    Icon::Battery(percent),
                    lx,
                    378,
                    24,
                    if charging { th.ok } else { th.text_fg },
                );
                p.text(&txt, lx + 36, 382, 12, Weight::Regular, th.text_fg);
            }
            None => p.text(
                "Aucune batterie détectée (machine sur secteur).",
                lx,
                382,
                12,
                Weight::Regular,
                th.text_gray,
            ),
        }

        self.section(p, th, "MACHINE", lx, 420);
        let mut y = 440;
        if let Some(m) = self.mem {
            p.text(
                &format!("Mémoire : {:.0} % utilisée", m.percent),
                lx,
                y,
                12,
                Weight::Regular,
                th.text_fg,
            );
            y += 24;
        }
        if let Some(d) = self.disk {
            p.text(
                &format!("Disque / : {:.0} % utilisé", d.percent),
                lx,
                y,
                12,
                Weight::Regular,
                th.text_fg,
            );
            y += 24;
        }
        p.text(
            &format!("Hôte : {}", self.host),
            lx,
            y,
            12,
            Weight::Regular,
            th.text_fg,
        );
    }

    fn paint_network(&self, p: &mut dyn Painter, th: &Theme, w: i32) {
        let lx = self.left(w);
        let r = self.radius();
        self.page_header(p, th, w, "Réseau", "Wi-Fi et connexions du bureau");
        let card = rect(lx, 76, self.cw(w), 72);
        p.fill_rrect(card, r, th.surface_card);
        p.stroke_rrect(card, r, 1, th.separator);
        let (icon, name, state, on) = match &self.snap.network {
            Some(Network {
                kind: NetKind::Wifi,
                up,
                ..
            }) if *up => (Icon::Wifi, "Wi-Fi", "Connecté", true),
            Some(Network {
                kind: NetKind::Ethernet,
                up,
                ..
            }) if *up => (Icon::Globe, "Ethernet", "Connecté", true),
            Some(Network {
                kind: NetKind::Wifi,
                ..
            }) => (Icon::WifiOff, "Wi-Fi", "Hors ligne", false),
            Some(_) => (Icon::Globe, "Réseau", "Hors ligne", false),
            None => (Icon::WifiOff, "Réseau", "Absent", false),
        };
        let col = if on { th.accent } else { th.text_gray };
        p.icon(icon, lx + 16, 96, 28, col);
        p.text(name, lx + 56, 92, 14, Weight::Bold, th.text_fg);
        p.text(state, lx + 56, 114, 11, Weight::Regular, col);

        self.section(p, th, "WI-FI", lx, 172);
        let scan = self.wifi_scan_rect(w);
        match &self.wifi {
            Some(wi) => {
                p.fill_rrect(scan, r, th.button_bg);
                let lab = "Analyser";
                let lw = p.text_width(lab, 11, Weight::Bold);
                p.text(
                    lab,
                    scan.x + (scan.w - lw) / 2,
                    scan.y + 8,
                    11,
                    Weight::Bold,
                    th.accent,
                );

                if let Some((ssid, typed)) = &self.wifi_pass {
                    p.text(
                        &format!("Phrase secrète pour « {ssid} »"),
                        lx,
                        202,
                        12,
                        Weight::Bold,
                        th.text_fg,
                    );
                    let fr = self.wifi_field_rect(w);
                    p.fill_rrect(fr, r, th.button_bg);
                    p.stroke_rrect(fr, r, 1, th.accent);
                    let shown: String = "*".repeat(typed.chars().count());
                    if shown.is_empty() {
                        p.text(
                            "Saisissez la phrase secrète puis Entrée",
                            fr.x + 12,
                            fr.y + 10,
                            12,
                            Weight::Regular,
                            th.text_gray,
                        );
                    } else {
                        p.text(
                            &shown,
                            fr.x + 12,
                            fr.y + 10,
                            12,
                            Weight::Regular,
                            th.text_fg,
                        );
                        let tw = p.text_width(&shown, 12, Weight::Regular);
                        p.fill_rect(rect(fr.x + 12 + tw + 2, fr.y + 8, 1, 18), th.accent);
                    }
                    let hint = match &self.wifi_error {
                        Some(e) => fit_text(p, e, self.cw(w), 11, Weight::Regular),
                        None => "Entrée : connecter · Échap : annuler".to_string(),
                    };
                    p.text(
                        &hint,
                        lx,
                        274,
                        11,
                        Weight::Regular,
                        if self.wifi_error.is_some() {
                            th.danger
                        } else {
                            th.text_gray
                        },
                    );
                } else if wi.networks.is_empty() {
                    p.text(
                        "Aucun réseau détecté — lancez une analyse.",
                        lx,
                        208,
                        12,
                        Weight::Regular,
                        th.text_gray,
                    );
                } else {
                    for (i, net) in wi.networks.iter().take(7).enumerate() {
                        let rr = self.wifi_row_rect(w, i);
                        let bg = if net.connected {
                            yaor_ui::widgets::tint(th.accent, 0x2E)
                        } else {
                            th.surface_card
                        };
                        p.fill_rrect(rr, r, bg);
                        if net.connected {
                            p.stroke_rrect(rr, r, 1, th.accent);
                        }
                        let fg = if net.connected { th.accent } else { th.text_fg };
                        p.icon(Icon::Wifi, rr.x + 12, rr.y + 9, 18, fg);
                        p.text(
                            &fit_text(p, &net.ssid, rr.w - 170, 12, Weight::Regular),
                            rr.x + 40,
                            rr.y + 10,
                            12,
                            Weight::Regular,
                            fg,
                        );
                        if net.secured {
                            p.icon(Icon::Lock, rr.x + rr.w - 118, rr.y + 10, 16, th.text_gray);
                        }
                        if net.connected {
                            p.text(
                                "Connecté",
                                rr.x + rr.w - 92,
                                rr.y + 11,
                                10,
                                Weight::Bold,
                                th.accent,
                            );
                        }
                        let pct = format!("{} %", net.signal);
                        let pw = p.text_width(&pct, 11, Weight::Regular);
                        p.text(
                            &pct,
                            rr.x + rr.w - 14 - pw,
                            rr.y + 10,
                            11,
                            Weight::Regular,
                            th.text_gray,
                        );
                    }
                }
            }
            None => {
                p.text(
                    "Aucun adaptateur Wi-Fi détecté (pilote iwd/iwctl requis).",
                    lx,
                    204,
                    12,
                    Weight::Regular,
                    th.text_gray,
                );
                p.text(
                    "Le contrôle Wi-Fi est masqué tant que le matériel est absent.",
                    lx,
                    226,
                    11,
                    Weight::Regular,
                    th.text_gray,
                );
            }
        }
    }

    fn paint_personalisation(&self, p: &mut dyn Painter, th: &Theme, w: i32) {
        let lx = self.left(w);
        let r = self.radius();
        self.page_header(
            p,
            th,
            w,
            "Personnalisation",
            "Thème, transparence, accent et fond d'écran",
        );

        self.section(p, th, "MODE", lx, 80);
        let light = self.is_light();
        for (is_light, label, desc) in [
            (false, "Sombre", "Surfaces ambre sur noir"),
            (true, "Clair", "Thème Papier, surfaces franches"),
        ] {
            let rc = self.mode_rect(w, is_light);
            let sel = is_light == light;
            p.fill_rrect(
                rc,
                r,
                if sel {
                    yaor_ui::widgets::tint(th.accent, 0x2E)
                } else {
                    th.surface_card
                },
            );
            p.stroke_rrect(
                rc,
                r,
                if sel { 2 } else { 1 },
                if sel { th.accent } else { th.separator },
            );
            let pc = if sel { th.accent } else { th.text_gray };
            p.fill_circle(
                rc.x + 24,
                rc.y + 32,
                12,
                if sel { th.accent } else { th.button_bg },
            );
            p.icon(
                if is_light { Icon::Sun } else { Icon::Moon },
                rc.x + 17,
                rc.y + 25,
                14,
                if sel { th.panel_bg } else { pc },
            );
            p.text(label, rc.x + 48, rc.y + 14, 13, Weight::Bold, th.text_fg);
            p.text(
                &fit_text(p, desc, rc.w - 60, 10, Weight::Regular),
                rc.x + 48,
                rc.y + 36,
                10,
                Weight::Regular,
                th.text_gray,
            );
        }

        let tr = self.transparency_rect(w);
        p.fill_rrect(tr, r, th.surface_card);
        p.stroke_rrect(tr, r, 1, th.separator);
        p.text(
            "Effets de transparence",
            tr.x + 14,
            tr.y + 9,
            13,
            Weight::Bold,
            th.text_fg,
        );
        p.text(
            "Flou et matière verre sur les surfaces",
            tr.x + 14,
            tr.y + 28,
            10,
            Weight::Regular,
            th.text_gray,
        );
        let glass = self.is_glass();
        let sw = rect(tr.x + tr.w - 56, tr.y + 13, 44, 24);
        p.fill_rrect(sw, 12, if glass { th.accent } else { th.button_bg });
        p.stroke_rrect(sw, 12, 1, if glass { th.accent } else { th.separator });
        p.fill_circle(
            if glass { sw.x + 32 } else { sw.x + 12 },
            sw.y + 12,
            8,
            if glass { th.panel_bg } else { th.text_gray },
        );

        self.paint_chameleon(p, th, w);

        self.section(p, th, "COULEUR D'ACCENT", lx, 334);
        // Caméléon actif : la pastille cochée est l'accent *imposé* (aucune
        // = couleur dominante du fond d'écran) ; sinon l'accent du thème.
        let cur = if self.chameleon.enabled {
            yaor_config::parse_color(&self.chameleon.accent).unwrap_or(0)
        } else {
            yaor_config::parse_color(&self.theme.accent).unwrap_or(th.accent)
        };
        for (i, _) in SWATCHES.iter().enumerate() {
            let (cx, cy) = self.swatch_pos(w, i);
            let c = yaor_config::parse_color(SWATCHES[i]).unwrap();
            if c == cur {
                p.fill_circle(cx, cy, 16, th.text_fg);
                p.fill_circle(cx, cy, 14, th.panel_bg);
            }
            p.fill_circle(cx, cy, 11, c);
        }

        self.section(p, th, "FOND D'ÉCRAN", lx, 400);
        for (i, (label, path)) in WALLPAPERS.iter().enumerate() {
            let rc = self.wallpaper_rect(w, i);
            let sel = self.wallpaper == *path;
            p.fill_rrect(
                rc,
                r,
                if sel {
                    yaor_ui::widgets::tint(th.accent, 0x2E)
                } else {
                    th.surface_card
                },
            );
            p.stroke_rrect(
                rc,
                r,
                if sel { 2 } else { 1 },
                if sel { th.accent } else { th.separator },
            );
            let chip = if i == 0 { 0xFF_8F_7B_66 } else { 0xFF_23_25_2E };
            p.fill_rrect(rect(rc.x + 12, rc.y + 12, 52, 36), 4, chip);
            p.fill_circle(
                rc.x + 38,
                rc.y + 28,
                8,
                if i == 0 { th.accent } else { 0xFF_5A_62_75 },
            );
            p.text(label, rc.x + 76, rc.y + 20, 13, Weight::Bold, th.text_fg);
            p.text(
                if sel {
                    "Appliqué"
                } else {
                    "Cliquer pour appliquer"
                },
                rc.x + 76,
                rc.y + 42,
                10,
                Weight::Regular,
                if sel { th.accent } else { th.text_gray },
            );
        }

        self.section(p, th, "PRÉRÉGLAGES", lx, 528);
        let active = self.active_preset();
        for (i, name) in presets::NAMES.iter().enumerate() {
            let rc = self.preset_rect(w, i);
            let pr = presets::preset(name).unwrap();
            let pa = yaor_config::parse_color(&pr.accent).unwrap_or(th.accent);
            let pbg = yaor_config::parse_color(&pr.panel_bg).unwrap_or(th.panel_bg);
            if active == Some(i) {
                p.fill_rrect(rc, r, th.accent);
                p.fill_rrect(
                    rect(rc.x + 2, rc.y + 2, rc.w - 4, rc.h - 4),
                    (r - 2).max(0),
                    th.panel_bg,
                );
            } else {
                p.fill_rrect(rc, r, th.surface_card);
                p.stroke_rrect(rc, r, 1, th.separator);
            }
            let vx = rc.x + 8;
            let vy = rc.y + 10;
            let vw = rc.w - 16;
            p.fill_rrect(rect(vx, vy, vw, 44), (r - 2).max(0), dim(pa, 0.45));
            let chip = if pr.is_glass() {
                lighten(pbg, 0.16)
            } else {
                pbg
            };
            p.fill_rrect(rect(vx + 5, vy + 5, vw - 10, 34), 4, chip);
            p.fill_circle(vx + 14, vy + 22, 4, pa);
            let label = presets::label(name);
            let fit = fit_text(p, label, rc.w - 8, 10, Weight::Regular);
            let lw = p.text_width(&fit, 10, Weight::Regular);
            p.text(
                &fit,
                rc.x + (rc.w - lw).max(0) / 2,
                rc.y + 62,
                10,
                Weight::Regular,
                th.text_fg,
            );
            if active == Some(i) {
                let t = "Actif";
                let tw = p.text_width(t, 9, Weight::Bold);
                p.text(
                    t,
                    rc.x + (rc.w - tw).max(0) / 2,
                    rc.y + 82,
                    9,
                    Weight::Bold,
                    th.accent,
                );
            }
        }
    }

    /// Carte « Caméléon » : titre, segments Auto/Sombre/Clair, interrupteur,
    /// et — activé — une bande d'aperçu de la palette réellement dérivée.
    fn paint_chameleon(&self, p: &mut dyn Painter, th: &Theme, w: i32) {
        let r = self.radius();
        let on = self.chameleon.enabled;
        let cr = self.chameleon_rect(w);
        p.fill_rrect(cr, r, th.surface_card);
        p.stroke_rrect(cr, r, 1, th.separator);
        let sw = self.chameleon_switch_rect(w);
        let seg0 = self.chameleon_seg_rect(w, 0);
        let avail = seg0.x - (cr.x + 14) - 10;
        p.text("Caméléon", cr.x + 14, cr.y + 9, 13, Weight::Bold, th.text_fg);
        let desc = if on {
            "Palette tirée du fond d'écran"
        } else {
            "Couleurs fixes du thème"
        };
        p.text(
            &fit_text(p, desc, avail, 10, Weight::Regular),
            cr.x + 14,
            cr.y + 28,
            10,
            Weight::Regular,
            th.text_gray,
        );
        // aperçu : 5 pastilles (accent, surface, carte, texte, atténué)
        if on {
            let mut x = cr.x + 14 + p.text_width("Caméléon", 13, Weight::Bold) + 12;
            for c in [th.accent, th.surface, th.surface_card, th.text_fg, th.text_muted] {
                p.fill_circle(x + 5, cr.y + 16, 5, c);
                p.stroke_rrect(rect(x, cr.y + 11, 10, 10), 5, 1, th.separator);
                x += 14;
            }
        }
        let cur = CHAMELEON_MODES
            .iter()
            .position(|(v, _)| *v == self.chameleon.mode)
            .unwrap_or(0);
        for (i, (_, label)) in CHAMELEON_MODES.iter().enumerate() {
            let rc = self.chameleon_seg_rect(w, i);
            let sel = on && i == cur;
            p.fill_rrect(
                rc,
                8,
                if sel {
                    yaor_ui::widgets::tint(th.accent, 0x2E)
                } else {
                    th.button_bg
                },
            );
            p.stroke_rrect(rc, 8, if sel { 2 } else { 1 }, if sel { th.accent } else { th.separator });
            let col = if !on {
                th.text_muted
            } else if sel {
                th.accent
            } else {
                th.text_fg
            };
            let lw = p.text_width(label, 10, Weight::Bold);
            p.text(label, rc.x + (rc.w - lw) / 2, rc.y + 8, 10, Weight::Bold, col);
        }
        p.fill_rrect(sw, 12, if on { th.accent } else { th.button_bg });
        p.stroke_rrect(sw, 12, 1, if on { th.accent } else { th.separator });
        p.fill_circle(
            if on { sw.x + 32 } else { sw.x + 12 },
            sw.y + 12,
            8,
            if on { th.panel_bg } else { th.text_gray },
        );
    }

    fn paint_material(&self, p: &mut dyn Painter, th: &Theme, w: i32) {
        let lx = self.left(w);
        let r = self.radius();
        self.page_header(
            p,
            th,
            w,
            "Matière",
            "Effets du verre et des fenêtres — appliqué immédiatement",
        );
        self.section(p, th, "STYLE DES SURFACES", lx, 98);
        let bw = (self.cw(w) - 10) / 2;
        let glass = self.is_glass();
        for (i, (label, on)) in [("Plat", !glass), ("Verre", glass)].iter().enumerate() {
            let rc = rect(lx + i as i32 * (bw + 10), 122, bw, 56);
            p.fill_rrect(
                rc,
                r,
                if *on {
                    yaor_ui::widgets::tint(th.accent, 0x2E)
                } else {
                    th.surface_card
                },
            );
            p.stroke_rrect(
                rc,
                r,
                if *on { 2 } else { 1 },
                if *on { th.accent } else { th.separator },
            );
            let lw = p.text_width(label, 13, Weight::Bold);
            p.text(
                label,
                rc.x + (rc.w - lw) / 2,
                rc.y + 18,
                13,
                Weight::Bold,
                if *on { th.accent } else { th.text_fg },
            );
        }
        self.section(p, th, "RÉGLAGES DU VERRE", lx, 200);
        let (x0, x1) = self.theme_track(w);
        for (i, s) in SLIDERS.iter().enumerate() {
            let y = 226 + i as i32 * 42;
            let off = s.glass_only() && !glass;
            let fg = if off {
                dim(th.text_gray, 0.7)
            } else {
                th.text_fg
            };
            p.text(s.label(), lx, y + 6, 12, Weight::Regular, fg);
            yaor_ui::widgets::slider(p, th, x0, y + 11, x1 - x0, self.fraction(*s), off);
            let val = self.display(*s);
            let vw = p.text_width(&val, 12, Weight::Regular);
            p.text(&val, w - 32 - vw, y + 6, 12, Weight::Regular, fg);
        }
        if !glass {
            p.text(
                "Flou, opacité et saturation s'appliquent au style Verre.",
                lx,
                226 + 6 * 42,
                11,
                Weight::Regular,
                th.text_gray,
            );
        }
    }

    fn paint_apps(&self, p: &mut dyn Painter, th: &Theme, w: i32) {
        let lx = self.left(w);
        let r = self.radius();
        self.page_header(
            p,
            th,
            w,
            "Applications",
            "Applications installées — cliquer pour lancer",
        );
        if self.apps.is_empty() {
            p.text(
                "Aucune application trouvée dans le catalogue .desktop.",
                lx,
                100,
                12,
                Weight::Regular,
                th.text_gray,
            );
            return;
        }
        for (i, app) in self.apps.iter().take(9).enumerate() {
            let rr = self.app_rect(w, i);
            p.fill_rrect(rr, r, th.surface_card);
            p.stroke_rrect(rr, r, 1, th.separator);
            p.tile(
                rr.x + 8,
                rr.y + 7,
                28,
                yaor_ui::app_style(&app.id),
                0xFFFFFFFF,
            );
            p.text(
                &fit_text(p, &app.name, rr.w - 240, 13, Weight::Bold),
                rr.x + 48,
                rr.y + 12,
                13,
                Weight::Bold,
                th.text_fg,
            );
            p.text(
                &fit_text(p, &app.exec, rr.w - 260, 10, Weight::Regular),
                rr.x + rr.w - 210,
                rr.y + 15,
                10,
                Weight::Regular,
                th.text_gray,
            );
        }
        if self.apps.len() > 9 {
            p.text(
                &format!("+ {} autres applications", self.apps.len() - 9),
                lx,
                88 + 9 * 48,
                11,
                Weight::Regular,
                th.text_gray,
            );
        }
    }

    fn section(&self, p: &mut dyn Painter, th: &Theme, s: &str, x: i32, y: i32) {
        p.text(s, x, y, 10, Weight::Bold, th.text_gray);
    }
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
    use yaor_sys::{Backlight, Volume};

    fn model(name: &str) -> Model {
        Model::new(presets::preset(name).unwrap())
    }

    fn fill_system(m: &mut Model) {
        m.snap.volume = Some(Volume {
            percent: 45,
            muted: false,
        });
        m.snap.backlight = Some(Backlight {
            dir: "/x".into(),
            value: 600,
            max: 1000,
        });
        m.snap.network = Some(Network {
            iface: "eth0".into(),
            kind: NetKind::Ethernet,
            up: true,
        });
        m.snap.battery = Some(Battery {
            percent: 82,
            charging: false,
        });
        m.wifi = Some(WifiState {
            device: "wlan0".into(),
            powered: true,
            state: "disconnected".into(),
            connected: None,
            networks: vec![WifiNetwork {
                ssid: "Maison".into(),
                signal: 75,
                secured: true,
                connected: false,
            }],
        });
    }

    #[test]
    fn navigation_pages_et_hit_test() {
        let mut m = model("glass-braise");
        for i in 0..PAGES.len() {
            let r = m.nav_rect(PREF_W, PREF_H, i);
            assert_eq!(
                m.hit(PREF_W, PREF_H, r.x + 5, r.y + 5),
                Hit::Nav(i),
                "page {i}"
            );
        }
        m.page = 3;
        let dark = m.mode_rect(PREF_W, false);
        let light = m.mode_rect(PREF_W, true);
        assert_eq!(
            m.hit(PREF_W, PREF_H, dark.x + 5, dark.y + 5),
            Hit::Mode(false)
        );
        assert_eq!(
            m.hit(PREF_W, PREF_H, light.x + 5, light.y + 5),
            Hit::Mode(true)
        );
        let tr = m.transparency_rect(PREF_W);
        assert_eq!(m.hit(PREF_W, PREF_H, tr.x + 5, tr.y + 5), Hit::Transparency);
        let (cx, cy) = m.swatch_pos(PREF_W, 3);
        assert_eq!(m.hit(PREF_W, PREF_H, cx, cy), Hit::Swatch(3));
        let wp = m.wallpaper_rect(PREF_W, 1);
        assert_eq!(m.hit(PREF_W, PREF_H, wp.x + 5, wp.y + 5), Hit::Wallpaper(1));
        for i in 0..presets::NAMES.len() {
            let r = m.preset_rect(PREF_W, i);
            assert_eq!(m.hit(PREF_W, PREF_H, r.x + 5, r.y + 5), Hit::Preset(i));
        }
        m.page = 1;
        let p = m.profile_rect(PREF_W, 2);
        assert_eq!(m.hit(PREF_W, PREF_H, p.x + 5, p.y + 5), Hit::Profile(2));
        fill_system(&mut m);
        let (x0, x1) = m.brightness_track(PREF_W);
        assert_eq!(
            m.hit(PREF_W, PREF_H, (x0 + x1) / 2, 234),
            Hit::Slider(Slider::Brightness)
        );
        let (vx0, vx1) = m.volume_track(PREF_W);
        assert_eq!(
            m.hit(PREF_W, PREF_H, (vx0 + vx1) / 2, 310),
            Hit::Slider(Slider::Volume)
        );
        let mr = m.mute_rect(PREF_W);
        assert_eq!(m.hit(PREF_W, PREF_H, mr.x + 5, mr.y + 5), Hit::Mute);
        m.page = 2;
        let sr = m.wifi_scan_rect(PREF_W);
        assert_eq!(m.hit(PREF_W, PREF_H, sr.x + 5, sr.y + 5), Hit::WifiScan);
        let wr = m.wifi_row_rect(PREF_W, 0);
        assert_eq!(m.hit(PREF_W, PREF_H, wr.x + 5, wr.y + 5), Hit::WifiRow(0));
        m.wifi_pass = Some(("Maison".into(), String::new()));
        assert_eq!(m.hit(PREF_W, PREF_H, wr.x + 5, wr.y + 5), Hit::None);
        m.page = 5;
        m.apps = yaor_assets::applications();
        m.apps.push(AppEntry {
            id: "a".into(),
            name: "A".into(),
            exec: "a".into(),
            icon: None,
        });
        let ar = m.app_rect(PREF_W, 0);
        assert_eq!(m.hit(PREF_W, PREF_H, ar.x + 5, ar.y + 5), Hit::AppLaunch(0));
        let nav0 = m.nav_rect(PREF_W, PREF_H, 0);
        assert_eq!(m.hit(PREF_W, PREF_H, nav0.x + 2, nav0.y + 2), Hit::Nav(0));
        assert_eq!(m.hit(PREF_W, PREF_H, PREF_W - 2, PREF_H - 2), Hit::None);
    }

    #[test]
    fn adaptation_au_profil_courant() {
        let mut m = model("glass-braise");
        assert_eq!(m.effective_profile(), Profile::Classic);
        assert_eq!((m.sidebar_w(), m.radius()), (232, 8));
        m.profile = Some(Profile::Macos);
        assert_eq!((m.sidebar_w(), m.radius()), (208, 12));
        m.profile = Some(Profile::Tiling);
        assert_eq!((m.sidebar_w(), m.radius()), (192, 4));
        // Les pages restent dans la fenêtre à la taille minimale.
        for page in 0..PAGES.len() {
            m.page = page;
            let mut cv = vec![0u8; (MIN_W * MIN_H * 4) as usize];
            m.draw(&mut cv, MIN_W, MIN_H);
            assert_eq!(cv[3], 255, "page {page} : fond opaque");
        }
    }

    #[test]
    fn theme_clair_papier_et_bascule_sombre() {
        let m = model("papier");
        assert!(m.is_light());
        assert!(!m.is_glass(), "Papier : surfaces franches, aucun verre");
        let p = model("glass-braise");
        assert!(!p.is_light());
        assert!(p.is_glass());
    }

    #[test]
    fn curseurs_theme_et_systeme() {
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
        fill_system(&mut m);
        m.set_fraction(Slider::Volume, 1.0);
        assert_eq!(m.snap.volume.unwrap().percent, 100);
        m.set_fraction(Slider::Brightness, 0.0);
        assert_eq!(m.snap.backlight.as_ref().unwrap().percent(), 0);
        let (x0, x1) = m.volume_track(PREF_W);
        assert_eq!(m.fraction_at(PREF_W, x0 - 40, Slider::Volume), 0.0);
        assert_eq!(m.fraction_at(PREF_W, x1 + 40, Slider::Volume), 1.0);
    }

    #[test]
    fn les_textes_de_valeur_passent_par_le_validateur_de_la_cli() {
        let mut m = model("glass-emeraude");
        let base = presets::apply_to_text("", "glass-emeraude").unwrap();
        for s in SLIDERS {
            m.set_fraction(s, 0.37);
            let v = m.value_text(s);
            let out = presets::tune_text(&base, &[(s.key(), &v)])
                .unwrap_or_else(|e| panic!("{s:?}={v} : {e}"));
            let cfg = yaor_config::DesktopConfig::parse_str(&out).unwrap();
            assert_eq!(
                presets::get_key(&cfg.theme, s.key())
                    .unwrap()
                    .parse::<f64>()
                    .unwrap(),
                v.parse::<f64>().unwrap(),
                "{s:?}"
            );
        }
    }

    #[test]
    fn preset_actif_et_personnalise() {
        let mut m = model("glass-amethyste");
        assert_eq!(
            m.active_preset(),
            presets::NAMES.iter().position(|n| *n == "glass-amethyste")
        );
        m.theme.name = "custom".into();
        assert_eq!(m.active_preset(), None);
    }

    #[test]
    fn le_widget_emet_les_bons_ordres_sans_rien_rasteriser() {
        let mut m = model("glass-braise");
        fill_system(&mut m);
        m.page = 3;
        let mut rec = yaor_ui::Recorder::new(PREF_W, PREF_H);
        m.paint(&mut rec);
        let t = rec.texts();
        for attendu in [
            "Réglages",
            "Personnalisation",
            "Sombre",
            "Clair",
            "Effets de transparence",
            "FOND D'ÉCRAN",
            "Papier",
            "Actif",
        ] {
            assert!(t.contains(&attendu), "manque « {attendu} » dans {t:?}");
        }
        let mut direct = vec![0u8; (PREF_W * PREF_H * 4) as usize];
        m.draw(&mut direct, PREF_W, PREF_H);
        let mut replayed = vec![0u8; direct.len()];
        rec.replay(&mut CpuPainter::new(&mut replayed, PREF_W, PREF_H));
        assert_eq!(direct, replayed);
    }

    #[test]
    fn pages_systeme_reseau_et_applications_affichent_du_reel() {
        let mut m = model("glass-braise");
        fill_system(&mut m);
        m.mem = Some(MemoryUsage {
            percent: 42.0,
            total_bytes: 8 << 30,
            used_bytes: 4 << 30,
        });
        m.disk = Some(DiskUsage {
            percent: 31.0,
            total_bytes: 100 << 30,
            used_bytes: 31 << 30,
        });
        for (page, attendus) in [
            (
                1,
                vec![
                    "Système",
                    "Classique",
                    "macOS-like",
                    "Tiling",
                    "Luminosité",
                    "Volume",
                    "82 %",
                ],
            ),
            (
                2,
                vec![
                    "Réseau",
                    "Ethernet",
                    "Connecté",
                    "Analyser",
                    "Maison",
                    "75 %",
                ],
            ),
            (5, vec!["Applications"]),
        ] {
            m.page = page;
            let mut rec = yaor_ui::Recorder::new(PREF_W, PREF_H);
            fill_system(&mut m);
            if page == 2 {
                // même modèle : la liste Wi-Fi doit être là
                m.wifi = Some(WifiState {
                    device: "wlan0".into(),
                    powered: true,
                    state: "disconnected".into(),
                    connected: None,
                    networks: vec![WifiNetwork {
                        ssid: "Maison".into(),
                        signal: 75,
                        secured: true,
                        connected: false,
                    }],
                });
            }
            m.paint(&mut rec);
            let t = rec.texts();
            for a in attendus {
                assert!(
                    t.iter().any(|s| s.contains(a)),
                    "page {page} : manque « {a} » dans {t:?}"
                );
            }
        }
    }

    #[test]
    fn dessin_ne_panique_pas_et_remplit_le_fond() {
        for n in presets::NAMES {
            let mut m = model(n);
            fill_system(&mut m);
            for page in 0..PAGES.len() {
                m.page = page;
                let mut cv = vec![0u8; (PREF_W * PREF_H * 4) as usize];
                m.draw(&mut cv, PREF_W, PREF_H);
                assert_eq!(cv[3], 255, "{n} page {page}: fond opaque");
            }
            let mut cv = vec![0u8; (MIN_W * MIN_H * 4) as usize];
            m.draw(&mut cv, MIN_W, MIN_H);
        }
    }

    fn fnv(buf: &[u8]) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        for b in buf {
            h = (h ^ *b as u64).wrapping_mul(0x100000001b3);
        }
        h
    }

    #[test]
    fn rendu_deterministe() {
        let m = model("glass-braise");
        let mut a = vec![0u8; (PREF_W * PREF_H * 4) as usize];
        let mut b = vec![0u8; (PREF_W * PREF_H * 4) as usize];
        m.draw(&mut a, PREF_W, PREF_H);
        m.draw(&mut b, PREF_W, PREF_H);
        assert_eq!(a, b);
        let _ = fnv(&a);
    }

    /// `YAOR_PREVIEW_DIR=/tmp/x cargo test -p yaor-settings apercu`
    #[test]
    fn carte_chameleon_clics_et_decalage_des_sections() {
        let mut m = model("glass-braise");
        m.page = 3;
        let w = PREF_W;
        let c = m.chameleon_rect(w);
        let sw = m.chameleon_switch_rect(w);
        assert_eq!(m.hit(w, PREF_H, sw.x + 5, sw.y + 5), Hit::Chameleon);
        assert_eq!(m.hit(w, PREF_H, c.x + 20, c.y + 20), Hit::Chameleon);
        // Segments : actifs seulement quand le Caméléon est allumé.
        let s1 = m.chameleon_seg_rect(w, 1);
        m.chameleon.enabled = false;
        assert_eq!(m.hit(w, PREF_H, s1.x + 5, s1.y + 5), Hit::Chameleon);
        m.chameleon.enabled = true;
        assert_eq!(m.hit(w, PREF_H, s1.x + 5, s1.y + 5), Hit::ChameleonMode(1));
        // Les sections décalées restent cliquables et sans chevauchement.
        let (cx, cy) = m.swatch_pos(w, 2);
        assert_eq!(m.hit(w, PREF_H, cx, cy), Hit::Swatch(2));
        let wr = m.wallpaper_rect(w, 1);
        assert_eq!(m.hit(w, PREF_H, wr.x + 4, wr.y + 4), Hit::Wallpaper(1));
        let pr = m.preset_rect(w, 0);
        assert_eq!(m.hit(w, PREF_H, pr.x + 4, pr.y + 4), Hit::Preset(0));
        assert!(c.y + c.h < cy - 16, "carte avant les pastilles");
        assert!(pr.y + pr.h <= PREF_H && pr.y + pr.h <= MIN_H - 8, "tient dans la fenêtre min");
    }

    #[test]
    fn apercu_reglages() {
        if let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            let mut m = model("glass-braise");
            fill_system(&mut m);
            m.apps = yaor_assets::applications();
            for (page, nom) in [
                (1, "systeme"),
                (2, "reseau"),
                (3, "personnalisation"),
                (4, "matiere"),
                (5, "applications"),
                (3, "papier"),
            ] {
                m.page = page;
                if nom == "papier" {
                    m.theme = presets::papier();
                }
                let mut cv = vec![0u8; (PREF_W * PREF_H * 4) as usize];
                m.draw(&mut cv, PREF_W, PREF_H);
                let mut out = format!("P6\n{PREF_W} {PREF_H}\n255\n").into_bytes();
                for p in cv.chunks_exact(4) {
                    out.extend_from_slice(&[p[2], p[1], p[0]]);
                }
                std::fs::write(format!("{dir}/settings-{nom}.ppm"), out).unwrap();
            }
        }
    }
}
