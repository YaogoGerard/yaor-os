//! Configuration déclarative du bureau YAOR (jalon v0.5, REQ-SW-006/015).
//!
//! `desktop.toml` décrit le comportement du bureau : mode de disposition
//! des fenêtres (cascade héritée du v0.4, maître+pile), géométrie du
//! tiling (ratio maître, espacement) et raccourcis clavier (chaînes du
//! type `Mod+Q`, Mod = Super). Tout fichier partiel est valable : les
//! champs manquants prennent la valeur par défaut (v0.4 pour le mode —
//! les QA v0.4 restent exactement elles-mêmes).
//!
//! Le compositor lit cette configuration au démarrage et au SIGHUP ;
//! les options routées sont journalisées (preuve QA « configuration :
//! … »). Aucun changement de format sans version : le fichier est
//! versionné par son existence (v0.5).

use std::collections::HashMap;
use std::path::PathBuf;

use serde::Deserialize;

pub mod access;
pub mod chameleon;
pub mod edit;
pub mod presets;

/// Nom posé sur `[theme] name` quand la palette vient du moteur Caméléon.
pub const CHAMELEON_NAME: &str = "chameleon";

/// Chemins candidats du fichier de configuration (par ordre de
/// priorité). `default_base_dir` : $XDG_CONFIG_HOME sinon ~/.config.
pub fn candidate_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    // priorité au banc QA : YAOR_DESKTOP_CONFIG
    if let Ok(p) = std::env::var("YAOR_DESKTOP_CONFIG") {
        paths.push(PathBuf::from(p));
    }
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/root".to_string());
            PathBuf::from(home).join(".config")
        });
    paths.push(base.join("yaor").join("desktop.toml"));
    // valeur d'usine posée par le build (phase yaor-components)
    paths.push(PathBuf::from("/etc/yaor/desktop.toml"));
    paths
}

/// Mode de disposition des fenêtres.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LayoutMode {
    /// Cascade du v0.4 (décalage constant) — comportement historique.
    #[default]
    Cascade,
    /// Tiling maître + pile (jalon v0.5).
    MasterStack,
    /// Fenêtres flottantes (jalon v0.6 étape 1b — profil classique
    /// Windows-like) : positionnement libre, empilement, resize par
    /// les bords ; aucune arrangement automatique.
    Floating,
}

/// Géométrie du tiling maître + pile.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct LayoutConfig {
    /// Mode de disposition (cascade par défaut : QA v0.4 inchangées).
    pub mode: LayoutMode,
    /// Largeur relative du maître, 0.0..1.0 (par défaut 1/2).
    pub ratio: f64,
    /// Espacement entre tuiles et aux bords, en pixels logiques.
    pub gaps: u32,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            mode: LayoutMode::Cascade,
            ratio: 0.5,
            gaps: 0,
        }
    }
}

/// Raccourcis clavier par défaut (chaînes `Mod+…`, Mod = Super).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct KeysConfig {
    pub focus_next: String,
    pub focus_prev: String,
    pub swap_next: String,
    pub swap_prev: String,
    pub master_swap: String,
    pub close: String,
    pub ratio_grow: String,
    pub ratio_shrink: String,
    pub quit: String,
    /// Minimiser/restaurer la fenêtre focusée (jalon v0.6 étape 1b :
    /// bureau flottant — la taskbar le restaure ; ici, raccourci).
    pub minimize: String,
    /// Bascule vers l'espace de travail N (0-4 — maquette « 1-5 en
    /// barre », étape 3) : indice 0 = « Mod+1 ». Une entrée absente
    /// (liste plus courte) laisse l'espace sans raccourci. Sans objet
    /// hors maître+pile (actions no-op — v0.4/v0.5 inchangés).
    pub workspace: Vec<String>,
    /// Envoie la fenêtre focusée à l'espace N (0-4) et bascule avec
    /// elle (convention sway). Même convention d'indices que
    /// `workspace`.
    pub workspace_send: Vec<String>,
    /// Outils de bureau (v0.7), lancés comme clients layer-shell :
    /// lanceur de recherche, centre de contrôle, vue d'ensemble des
    /// fenêtres, sélecteur Alt+Tab (avant / arrière).
    pub launcher: String,
    pub center: String,
    pub overview: String,
    pub alt_tab: String,
    pub alt_tab_prev: String,
    /// Verrouillage de session (lot J3) : pose l'écran de verrou
    /// (`yaor-lock`, ext-session-lock-v1).
    pub lock: String,
    /// Déverrouillage D'URGENCE (lot J3) : intercepté par le compositor
    /// MÊME quand la session est verrouillée (le client de verrou ne le
    /// reçoit jamais) — porte de sortie quand le client de verrou est
    /// mort ou que le mot de passe est oublié. Sans authentification :
    /// décision documentée ADR-035 (J3), révisable (J4 : clé de
    /// récupération).
    pub unlock: String,
    /// Palette de commandes (maquette `tiling/03` : « ⌘K », ici Mod+K) —
    /// ribbon flottant de 560 au sommet, ouvert depuis n'importe où.
    pub palette: String,
}

impl Default for KeysConfig {
    fn default() -> Self {
        Self {
            focus_next: "Mod+Right".to_string(),
            focus_prev: "Mod+Left".to_string(),
            swap_next: "Mod+Shift+Right".to_string(),
            swap_prev: "Mod+Shift+Left".to_string(),
            master_swap: "Mod+Tab".to_string(),
            close: "Mod+Q".to_string(),
            ratio_grow: "Mod+g".to_string(),
            ratio_shrink: "Mod+Shift+g".to_string(),
            quit: "Mod+Shift+E".to_string(),
            minimize: "Mod+m".to_string(),
            workspace: ["Mod+1", "Mod+2", "Mod+3", "Mod+4", "Mod+5"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            workspace_send: ["Mod+Shift+1", "Mod+Shift+2", "Mod+Shift+3", "Mod+Shift+4", "Mod+Shift+5"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            launcher: "Mod+Space".to_string(),
            center: "Mod+n".to_string(),
            overview: "Mod+o".to_string(),
            alt_tab: "Alt+Tab".to_string(),
            alt_tab_prev: "Alt+Shift+Tab".to_string(),
            palette: "Mod+k".to_string(),
            lock: "Mod+l".to_string(),
            unlock: "Mod+Shift+l".to_string(),
        }
    }
}

/// Profil d'interface (jalon v0.6 étape 3, REQ-SW-009/010).
///
/// Un profil est une **configuration de l'expérience de bureau**, pas un
/// système distinct (HLD desktop-architecture) : il choisit la
/// disposition des fenêtres et quelles surfaces de l'UI Engine sont
/// visibles. Le compositor n'en change pas — seul ce que pilotent la
/// politique de placement et les clients (panel, dock) change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Profile {
    /// Windows-like : barre supérieure + menu + taskbar basse, fenêtres
    /// flottantes.
    Classic,
    /// macOS-like : barre supérieure + dock centré, fenêtres flottantes.
    Macos,
    /// Tiling : barre supérieure (espaces, titre, état), maître + pile.
    /// Pas de taskbar basse : la maquette Tiling n'en montre pas.
    Tiling,
}

impl Profile {
    /// Conversion depuis un index 0..3 (0: classic, 1: macos, 2: tiling).
    pub fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(Profile::Classic),
            1 => Some(Profile::Macos),
            2 => Some(Profile::Tiling),
            _ => None,
        }
    }

    /// Nom de sérialisation (`[profile] name`), journalisable.
    pub fn as_str(self) -> &'static str {
        match self {
            Profile::Classic => "classic",
            Profile::Macos => "macos",
            Profile::Tiling => "tiling",
        }
    }

    /// Disposition des fenêtres imposée par le profil.
    pub fn layout_mode(self) -> LayoutMode {
        match self {
            Profile::Classic | Profile::Macos => LayoutMode::Floating,
            Profile::Tiling => LayoutMode::MasterStack,
        }
    }

    /// Taskbar basse (`yaor-panel`, zone exclusive TASKBAR_H) visible ?
    /// Seul le profil Classique en a une (maquette : taskbar Windows 11).
    /// macOS-like la remplace par le dock ; Tiling n'a que la barre haute
    /// (maquette Tiling : espaces + titre + état, aucune taskbar basse).
    pub fn wants_taskbar(self) -> bool {
        match self {
            Profile::Classic => true,
            Profile::Macos | Profile::Tiling => false,
        }
    }

    /// Dock flottant (`yaor-dock`) visible ?
    pub fn wants_dock(self) -> bool {
        self == Profile::Macos
    }

    /// Widget système (`yaor-widget`) visible ? Seul le profil macOS-like
    /// en veut un (jetons « Widget Système » du profil, composant n° 7).
    pub fn wants_widget(self) -> bool {
        self == Profile::Macos
    }

    /// Icônes du bureau (`yaor-desktop`) visibles ? Seul le profil
    /// Classique en veut (maquette `classique/07` : trois icônes ; les
    /// planches macOS-like et Tiling n'en montrent pas).
    pub fn wants_desktop_icons(self) -> bool {
        self == Profile::Classic
    }
}

/// Section `[profile]` : profil élu. `name = None` (section absente)
/// conserve le comportement historique — `[layout] mode` seul décide,
/// aucune surface n'est masquée (QA v0.4/v0.5 inchangées).
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct ProfileConfig {
    pub name: Option<Profile>,
}

/// Surcharge d'un client pour un profil (`[clients.<profil>]`).
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct ClientOverride {
    pub bar: Option<String>,
    pub notifications: Option<String>,
    pub dock: Option<String>,
    pub widget: Option<String>,
    pub desktop: Option<String>,
    pub launcher: Option<String>,
    pub terminal: Option<String>,
    pub files: Option<String>,
}

/// Section `[clients]` (v0.8) : les programmes qui composent le bureau.
///
/// Le choix du client devient une donnée de configuration, pas du code :
/// un profil peut remplacer la barre, les notifications, le dock, le
/// lanceur, le terminal ou le gestionnaire de fichiers par un client open
/// source (Ashell, SwayNC, mako, fuzzel…) sans recompiler le
/// compositor. Un nom nu est cherché dans `/usr/bin`, un chemin absolu est
/// pris tel quel, une chaîne vide désactive le client. Le profil reste
/// l'autorité sur *quels rôles existent* (la barre est voulue des trois
/// profils, le dock du seul macOS-like) ; cette section ne choisit que le
/// programme qui tient le rôle.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct ClientsConfig {
    /// Barre supérieure (tous profils).
    pub bar: String,
    /// Démon de notifications (tous profils).
    pub notifications: String,
    /// Dock flottant (profil macOS-like uniquement).
    pub dock: String,
    /// Widget système (profil macOS-like uniquement).
    pub widget: String,
    /// Icônes du bureau (profil Classique uniquement — maquette
    /// `classique/07` : raccourcis d'applications en colonne à gauche).
    pub desktop: String,
    /// Lanceur d'applications (raccourci Mod+Space).
    pub launcher: String,
    /// Émulateur de terminal (tuile « Terminal » du menu).
    pub terminal: String,
    /// Gestionnaire de fichiers (tuile « Fichiers » du menu). C'est un client
    /// graphique Wayland (`yaor-explorer` par défaut) : le panel le lance
    /// directement, sans terminal intermédiaire.
    pub files: String,
    /// Surcharges par profil : clés « classic », « macos », « tiling ».
    #[serde(flatten)]
    pub by_profile: HashMap<String, ClientOverride>,
}

impl Default for ClientsConfig {
    fn default() -> Self {
        Self {
            bar: "yaor-panel".to_string(),
            notifications: "yaor-notifyd".to_string(),
            dock: "yaor-dock".to_string(),
            widget: "yaor-widget".to_string(),
            // Icônes du bureau YAOR natif (maquette classique/07 —
            // raccourcis d'applications, profil Classique seul).
            desktop: "yaor-desktop".to_string(),
            // Lanceur YAOR natif (ADR-034 — maquette cupertino/05) ;
            // fuzzel/anyrun restent disponibles en surcharge.
            launcher: "yaor-spotlight".to_string(),
            // Terminal YAOR natif (ADR-034 — parité scrollback +
            // sélection atteinte le 16/12/2026).
            terminal: "yaor-terminal".to_string(),
            // Explorateur YAOR natif (ADR-034 — apps natives d'après les
            // maquettes 2026).
            files: "yaor-explorer".to_string(),
            by_profile: HashMap::new(),
        }
    }
}

/// Clients résolus pour un profil donné.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedClients {
    pub bar: String,
    pub notifications: String,
    pub dock: String,
    pub widget: String,
    pub desktop: String,
    pub launcher: String,
    pub terminal: String,
    pub files: String,
}

impl ClientsConfig {
    /// Résout les programmes du profil (surcharge du profil, sinon défaut).
    pub fn for_profile(&self, profile: Option<Profile>) -> ResolvedClients {
        let over = profile.and_then(|p| self.by_profile.get(p.as_str()));
        let pick = |value: Option<&String>, base: &String| {
            value.cloned().unwrap_or_else(|| base.clone())
        };
        ResolvedClients {
            bar: pick(over.and_then(|o| o.bar.as_ref()), &self.bar),
            notifications: pick(over.and_then(|o| o.notifications.as_ref()), &self.notifications),
            dock: pick(over.and_then(|o| o.dock.as_ref()), &self.dock),
            widget: pick(over.and_then(|o| o.widget.as_ref()), &self.widget),
            desktop: pick(over.and_then(|o| o.desktop.as_ref()), &self.desktop),
            launcher: pick(over.and_then(|o| o.launcher.as_ref()), &self.launcher),
            terminal: pick(over.and_then(|o| o.terminal.as_ref()), &self.terminal),
            files: pick(over.and_then(|o| o.files.as_ref()), &self.files),
        }
    }
}

/// Session : verrouillage automatique (lot J3, ADR-035 décision D2).
///
/// Désactivé par défaut — un verrou survenu sans demande de
/// l'utilisateur est une surprise ; l'activation est explicite
/// (`[session] idle-lock = true` dans desktop.toml). Le décompte
/// d'inactivité est armé par toute entrée clavier/pointeur et suspendu
/// par les inhibiteurs `idle-inhibit-v1` (vidéo, présentation).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct SessionConfig {
    /// Verrouillage automatique après inactivité.
    pub idle_lock: bool,
    /// Inactivité (secondes) au-delà de laquelle le verrou se pose —
    /// défaut 600 (10 min).
    pub idle_lock_after: u64,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            idle_lock: false,
            idle_lock_after: 600,
        }
    }
}

/// Configuration complète du bureau.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct DesktopConfig {
    pub profile: ProfileConfig,
    pub layout: LayoutConfig,
    pub keys: KeysConfig,
    pub wallpaper: WallpaperConfig,
    pub logo: LogoConfig,
    pub theme: ThemeConfig,
    pub chameleon: ChameleonConfig,
    pub accessibility: access::AccessibilityConfig,
    pub output: std::collections::BTreeMap<String, access::OutputConfig>,
    pub dock: DockConfig,
    pub widget: WidgetConfig,
    pub clients: ClientsConfig,
    /// Session : verrouillage automatique (lot J3).
    pub session: SessionConfig,
}

/// Mise à l'échelle d'une image à l'écran (1e.fond).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ImageFit {
    /// Couvre toute la surface (recadre ce qui dépasse) — défaut.
    #[default]
    Cover,
    /// Entière, centrée, bords éventuels du fond visibles.
    Fit,
}

/// Fond d'écran (1e.fond) : image réelle affichée par le compositor.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct WallpaperConfig {
    /// Chemin de l'image (PNG/JPEG) ; vide = dégradé procédural
    /// (comportement 1d.fond, repli si le fichier est absent).
    pub path: String,
    /// Mise à l'échelle : « cover » (défaut) ou « fit ».
    pub fit: ImageFit,
}

impl Default for WallpaperConfig {
    fn default() -> Self {
        Self {
            path: "/usr/share/yaor/fond_ecran.png".to_string(),
            fit: ImageFit::Cover,
        }
    }
}

/// Emblème du panel (1e.logo) : image réelle affichée dans la barre,
/// la pilule taskbar et l'entête du menu.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct LogoConfig {
    /// Chemin de l'image (PNG, carré de préférence) ; vide = bitmap
    /// incorporé (logo.rs 24x24, repli historique).
    pub path: String,
}

impl Default for LogoConfig {
    fn default() -> Self {
        Self {
            path: "/usr/share/yaor/logo.png".to_string(),
        }
    }
}

/// Dock du profil macOS-like (v0.6 étape 2) : barre flottante ancrée en
/// bas, centrée, peinte sur fond transparent (pas de zone exclusive —
/// les fenêtres gardent tout l'écran, comme le dock macOS).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct DockConfig {
    /// Hauteur de la barre, en pixels logiques (le dock la borne à
    /// 40..200 — une valeur aberrante ne casse pas le bureau).
    pub height: u32,
    /// Côté d'une tuile (emblème ou fenêtre), en pixels logiques
    /// (borné à 24..hauteur-16 pour garder une marge dans la barre).
    pub icon: u32,
}

impl Default for DockConfig {
    /// Géométrie du dock d'après la planche `cupertino/03` (arbitrage du
    /// 16/12/2026, note bis de l'ADR-033) : hauteur 85, tuiles 48.
    fn default() -> Self {
        Self {
            height: 85,
            icon: 48,
        }
    }
}

/// Widget système du profil macOS-like (jetons « Widget » : 340 de large,
/// `rounded 16`, padding 16 ; jauges CPU / mémoire / disque en temps réel).
/// La géométrie vient des jetons — seule la visibilité est réglable.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct WidgetConfig {
    /// Widget affiché ? `false` : le lanceur ne le démarre pas (et une
    /// instance lancée à la main se masque).
    pub visible: bool,
}

impl Default for WidgetConfig {
    fn default() -> Self {
        Self { visible: true }
    }
}

/// Section `[chameleon]` : palette dérivée du fond d'écran.
///
/// Activé, `DesktopConfig::load()` remplace **en mémoire** les couleurs de
/// `[theme]` par une palette calculée depuis l'image (`wallpaper.path`) :
/// compositor et tous les outils la reçoivent sans changement de code.
/// Le fichier de l'utilisateur n'est jamais modifié ; la matière (flou,
/// rayon, ombre, style verre/plat) reste celle de `[theme]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct ChameleonConfig {
    /// Palette dérivée du fond d'écran (défaut : oui).
    pub enabled: bool,
    /// « auto » (clair si le fond est lumineux) | « dark » | « light ».
    pub mode: String,
    /// Accent imposé « #RRGGBB » (vide = couleur dominante du fond).
    pub accent: String,
    /// Multiplicateur de saturation de l'accent, 0.0..1.5.
    pub vibrance: f64,
}

impl Default for ChameleonConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: "auto".to_string(),
            accent: String::new(),
            vibrance: 1.0,
        }
    }
}

impl ThemeConfig {
    /// Vrai si la palette a été dérivée par le moteur Caméléon.
    pub fn is_chameleon(&self) -> bool {
        self.name == CHAMELEON_NAME
    }
}

/// Thème de l'interface (1e.theme) : « ambre sur noir » paramétrable.
/// Couleurs en chaînes « #RRGGBB » (ou « #RRGGBBAA ») — le repli est
/// la palette canonique (jetons des maquettes 2026, ADR-033).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct ThemeConfig {
    /// Accent actif (boutons, tuiles, liseré de fenêtre focusée).
    pub accent: String,
    /// Accent sombre (bordure du volet, contour de tuile).
    pub accent_dark: String,
    /// Fonds des panneaux (barre, volet, taskbar).
    pub panel_bg: String,
    /// Fond des boutons / tuiles sombres.
    pub button_bg: String,
    /// Texte clair principal.
    pub text_fg: String,
    /// Texte secondaire (gris).
    pub text_gray: String,
    /// Séparateurs.
    pub separator: String,
    /// Rayon des coins de fenêtre (SSD), en pixels.
    pub corner_radius: u32,
    /// Intensité de l'ombre des fenêtres (0.0 = pas d'ombre, 1.0 = max).
    pub shadow: f64,
    /// Couleurs sémantiques : succès / alerte / danger (jetons maquettes 2026).
    pub ok: String,
    pub warn: String,
    pub danger: String,

    // --- Maquettes 2026 (`maquettes/ui-ux/screens/yaor-desktop-tokens.md`) :
    // hiérarchie d'accent, surfaces et texte. Défauts = jetons du rendu ;
    // un `[theme]` antérieur reste valable (champ absent = valeur d'usine).
    /// Accent clair (icône active, sélection) — `#FFB259`.
    pub accent_light: String,
    /// Accent profond (dégradé de l'emblème, profondeur) — `#7A3E10`.
    pub accent_deep: String,
    /// Surface fenêtre (corps de fenêtre) — `#17171D`.
    pub surface: String,
    /// Surface contenu (zone de contenu) — `#0F0F13`.
    pub surface_content: String,
    /// Surface élevée (dialogues, notifications) — `#1B1B22`.
    pub surface_elevated: String,
    /// Surface carte (tuiles, éléments de liste) — `#1A1A21`.
    pub surface_card: String,
    /// Texte tertiaire (métadonnées, sections) — `#8C8C98`.
    pub text_muted: String,

    // --- v0.7 « Verre » : style de surface et matériau glass --------------
    // Tous les champs ont un défaut : un `[theme]` v0.6 reste valable et
    // `style = "flat"` redonne EXACTEMENT le rendu v0.6 (conformité PNG).
    /// Nom du préset d'origine (informatif : « flat », « glass-ambre »…).
    pub name: String,
    /// « flat » (v0.6, opaque) | « glass » (translucide + flou).
    pub style: String,
    /// Rayon du flou d'arrière-plan, en pixels (0 = pas de flou).
    pub glass_blur: u32,
    /// Opacité de la teinte posée sur le flou (0.0 verre clair … 1.0 opaque).
    pub glass_opacity: f64,
    /// Saturation appliquée au fond flouté (1.0 = inchangée).
    pub glass_saturation: f64,
    /// Teinte du verre « #RRGGBB » ; vide = `panel_bg`.
    pub glass_tint: String,
    /// Liseré spéculaire de 1 px (« #RRGGBBAA »).
    pub glass_border: String,
    /// Intensité du reflet de bord haut (0.0 … 1.0).
    pub glass_highlight: f64,
    /// Grain anti-banding (0.0 … 1.0).
    pub glass_grain: f64,
    /// Durée des animations de fenêtre en ms (0 = désactivées).
    pub anim_ms: u32,
}

impl Default for ThemeConfig {
    /// Identité v0.7 « Braise » : verre sur graphite nuit, accent tiré du
    /// logo. `presets::flat()` conserve la palette v0.6 (ambre sur noir).
    fn default() -> Self {
        crate::presets::glass_braise()
    }
}

impl ThemeConfig {
    /// Vrai si le style demandé est le verre (toute autre valeur : flat).
    pub fn is_glass(&self) -> bool {
        self.style.trim().eq_ignore_ascii_case("glass")
    }
}

/// Analyse une couleur « #RRGGBB » ou « #RRGGBBAA » → 0xAARRGGBB
/// (None si le format est invalide — le consommateur appliquera son
/// repli de palette).
pub fn parse_color(s: &str) -> Option<u32> {
    let hex = s.strip_prefix('#')?;
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        6 => {
            let v = u32::from_str_radix(hex, 16).ok()?;
            Some(0xFF00_0000 | v)
        }
        // « #RRGGBBAA » : l'ordre mémoire est AARRGGBB (convention des
        // buffers Argb8888 du panel et du compositor) — l'alpha se
        // déplace donc en tête, il n'est pas rendu tel quel.
        8 => {
            let v = u32::from_str_radix(hex, 16).ok()?;
            Some(((v & 0xFF) << 24) | (v >> 8))
        }
        _ => None,
    }
}

impl DesktopConfig {
    /// Mode de disposition effectif : le profil, quand il est élu,
    /// impose sa disposition ; sinon `[layout] mode` décide (défaut
    /// cascade — comportement v0.4 conservé).
    pub fn layout_mode(&self) -> LayoutMode {
        match self.profile.name {
            Some(p) => p.layout_mode(),
            None => self.layout.mode,
        }
    }

    /// Parse une chaîne [desktop.toml] (utilisé en test et par le loader).
    pub fn parse_str(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    /// Chrome Windows 11 neutre (profil Classique) ? Le Caméléon le
    /// remplace : la palette suit alors le fond d'écran, la disposition
    /// Windows 11 reste.
    pub fn win11_chrome(&self) -> bool {
        self.profile.name == Some(Profile::Classic) && !self.theme.is_chameleon()
    }

    /// Charge la configuration **sans** Caméléon : ce que contient
    /// réellement le fichier (outils d'édition : `yaor-ctl`, Réglages).
    pub fn load_raw() -> (Self, Option<PathBuf>) {
        for path in candidate_paths() {
            if let Ok(text) = std::fs::read_to_string(&path) {
                match Self::parse_str(&text) {
                    Ok(cfg) => return (cfg, Some(path)),
                    Err(err) => {
                        eprintln!("desktop.toml illisible ({}) : {err}", path.display());
                        // on tente les candidats suivants
                    }
                }
            }
        }
        (Self::default(), None)
    }

    /// Charge la configuration : premier fichier candidat existant et
    /// lisible, sinon les défauts compilés, puis palette Caméléon si
    /// activée. Renvoie aussi le chemin trouvé (journal — preuve QA).
    pub fn load() -> (Self, Option<PathBuf>) {
        let (mut cfg, path) = Self::load_raw();
        cfg.resolve_chameleon();
        cfg.resolve_accessibility();
        (cfg, path)
    }

    /// Applique le moteur Caméléon (no-op si désactivé). Analyse du fond
    /// d'écran avec cache disque (clé : chemin + taille + mtime).
    pub fn resolve_chameleon(&mut self) {
        if !self.chameleon.enabled {
            return;
        }
        let mode = chameleon::Mode::parse(&self.chameleon.mode);
        let analysis = wallpaper_analysis(&self.wallpaper.path);
        let light = chameleon::resolve_light(mode, &analysis);
        let over = parse_color(&self.chameleon.accent);
        chameleon::derive(&analysis, light, self.chameleon.vibrance, over).apply(&mut self.theme);
    }
}

/// Analyse (avec cache) de l'image de fond ; neutre si absente/illisible.
pub fn wallpaper_analysis(path: &str) -> chameleon::Analysis {
    if path.is_empty() {
        return chameleon::Analysis::NEUTRAL;
    }
    let meta = std::fs::metadata(path).ok();
    let key = meta.as_ref().map(|m| {
        let mt = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("{path}\t{}\t{mt}", m.len())
    });
    let cache = cache_path();
    if let (Some(key), Some(cp)) = (&key, &cache) {
        if let Ok(text) = std::fs::read_to_string(cp) {
            let mut lines = text.lines();
            if lines.next() == Some(key.as_str()) {
                if let Some(a) = lines.next().and_then(chameleon::Analysis::from_line) {
                    return a;
                }
            }
        }
    }
    let Some(img) = yaor_assets::load_image(std::path::Path::new(path)) else {
        return chameleon::Analysis::NEUTRAL;
    };
    let a = chameleon::analyze_rgba(img.w, img.h, &img.data);
    if let (Some(key), Some(cp)) = (key, cache) {
        if let Some(dir) = cp.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = cp.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::write(&tmp, format!("{key}\n{}\n", a.to_line())).is_ok() {
            let _ = std::fs::rename(&tmp, &cp);
        }
    }
    a
}

fn cache_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("YAOR_CHAMELEON_CACHE") {
        return if p.is_empty() { None } else { Some(PathBuf::from(p)) };
    }
    let base = std::env::var("XDG_CACHE_HOME").map(PathBuf::from).unwrap_or_else(|_| {
        PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string())).join(".cache")
    });
    Some(base.join("yaor").join("chameleon.cache"))
}

// ---------------------------------------------------------------------------
// Réveil par SIGHUP (clients du bureau)
// ---------------------------------------------------------------------------

/// Réveil des clients du bureau (panel, dock) au SIGHUP.
///
/// Le compositor recharge `desktop.toml` de son côté (v0.5) ; les
/// clients doivent en faire autant pour suivre le profil élu (étape 3 :
/// une taskbar masquée hors profil classique, un dock hors profil
/// macOS-like). Le gestionnaire de signal ne fait qu'un store atomique
/// et une écriture d'un octet dans un tube (`write` est
/// async-signal-safe) ; la boucle d'événements attend avec `poll` sur le
/// fd Wayland **et** sur le tube — le rechargement n'ajoute donc ni
/// minuterie ni scrutation de fichier.
pub mod hup {
    use std::os::fd::RawFd;
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

    static REQUESTED: AtomicBool = AtomicBool::new(false);
    static PIPE_W: AtomicI32 = AtomicI32::new(-1);

    extern "C" fn handler(_sig: libc::c_int) {
        REQUESTED.store(true, Ordering::SeqCst);
        let fd = PIPE_W.load(Ordering::SeqCst);
        if fd >= 0 {
            let octet = 1u8;
            // SAFETY : `write` est async-signal-safe et le tube ne bloque
            // pas (lecture vidée à chaque tour de boucle).
            unsafe {
                libc::write(fd, &octet as *const u8 as *const libc::c_void, 1);
            }
        }
    }

    /// Envoie SIGHUP à chaque processus dont `/proc/<pid>/comm` vaut
    /// « yaor-compositor » (pas de `ps` dans l'ISO) et renvoie le nombre de
    /// réveils réussis. Le compositor relaie à ses clients (panel, dock).
    /// Point unique pour `yaor-ctl` et l'app Réglages (v0.7).
    pub fn notify_compositor() -> usize {
        let mut n = 0;
        let Ok(dir) = std::fs::read_dir("/proc") else {
            return 0;
        };
        for entry in dir.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !name.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let Ok(comm) = std::fs::read_to_string(path.join("comm")) else {
                continue;
            };
            if comm.trim_end() != "yaor-compositor" {
                continue;
            }
            let pid = name.parse::<i32>().unwrap_or(0);
            // SAFETY : kill(2) simple, aucun état partagé.
            if pid > 0 && unsafe { libc::kill(pid, libc::SIGHUP) } == 0 {
                n += 1;
            }
        }
        n
    }

    /// Installe le gestionnaire SIGHUP et renvoie le fd de lecture du
    /// tube (extrémité à surveiller). `None` si le tube n'a pas pu être
    /// créé : l'appelant garde alors sa boucle bloquante d'origine.
    pub fn install() -> Option<RawFd> {
        let mut fds = [0 as RawFd; 2];
        // SAFETY : deux entiers pour pipe2 ; O_CLOEXEC évite la fuite du
        // tube vers les clients lancés ensuite.
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
            return None;
        }
        // Lecture non bloquante : `drain` rend toujours la main.
        // SAFETY : fcntl sur un fd qu'on vient d'ouvrir.
        unsafe {
            libc::fcntl(fds[0], libc::F_SETFL, libc::O_NONBLOCK);
        }
        PIPE_W.store(fds[1], Ordering::SeqCst);
        // SAFETY : le gestionnaire ne fait qu'un store atomique et un write.
        unsafe { libc::signal(libc::SIGHUP, handler as *const () as libc::sighandler_t) };
        Some(fds[0])
    }

    /// Vrai si un SIGHUP est arrivé depuis le dernier appel.
    pub fn requested() -> bool {
        REQUESTED.swap(false, Ordering::SeqCst)
    }

    /// Vide le tube (une écriture par signal reçu).
    pub fn drain(tube: RawFd) {
        let mut buf = [0u8; 64];
        loop {
            // SAFETY : lecture dans un tampon local, fd valide et non
            // bloquant.
            let n = unsafe { libc::read(tube, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
            if n <= 0 || (n as usize) < buf.len() {
                break;
            }
        }
    }

    /// Attend un réveil : données Wayland (`wayland`) ou SIGHUP (`tube`).
    /// Renvoie `true` quand un SIGHUP est à traiter (tube vidé, drapeau
    /// remis à zéro). Un fd négatif est ignoré par `poll`.
    pub fn wait(wayland: RawFd, tube: RawFd) -> bool {
        let mut fds = [
            libc::pollfd {
                fd: wayland,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: tube,
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        loop {
            // SAFETY : tableau de deux pollfd initialisés.
            let n = unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) };
            if n < 0 {
                // Interruption par un autre signal : on réessaie.
                continue;
            }
            break;
        }
        let mut signale = false;
        if fds[1].revents != 0 {
            drain(tube);
            signale = true;
        }
        // Le `|` (et non `||`) garantit la remise à zéro du drapeau.
        signale | requested()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defauts_cascade_v0_4() {
        let cfg = DesktopConfig::parse_str("").unwrap();
        assert_eq!(cfg.layout.mode, LayoutMode::Cascade);
        assert_eq!(cfg.layout.ratio, 0.5);
        assert_eq!(cfg.layout.gaps, 0);
        assert_eq!(cfg.keys.close, "Mod+Q");
    }

    #[test]
    fn espaces_defauts_et_rebind() {
        // Défauts : cinq espaces (maquette 1-5), bascule Mod+N,
        // envoi Mod+Shift+N (étape 3).
        let cfg = DesktopConfig::parse_str("").unwrap();
        assert_eq!(cfg.keys.workspace.len(), 5);
        assert_eq!(cfg.keys.workspace[1], "Mod+2");
        assert_eq!(cfg.keys.workspace_send[0], "Mod+Shift+1");
        // Rebind partiel : liste plus courte = espaces restants sans
        // raccourci ; l'autre tableau garde ses défauts (fichier
        // partiel, convention du crate).
        let cfg = DesktopConfig::parse_str("[keys]\nworkspace = [\"Mod+F1\"]\n").unwrap();
        assert_eq!(cfg.keys.workspace, vec!["Mod+F1".to_string()]);
        assert_eq!(cfg.keys.workspace_send[0], "Mod+Shift+1");
    }

    #[test]
    fn fichier_partiel_complète_par_defauts() {
        let cfg = DesktopConfig::parse_str("[layout]\nmode = \"master-stack\"\n").unwrap();
        assert_eq!(cfg.layout.mode, LayoutMode::MasterStack);
        assert_eq!(cfg.layout.ratio, 0.5);
        assert_eq!(cfg.keys.quit, "Mod+Shift+E");
    }

    #[test]
    fn fichier_complet_lit() {
        let cfg = DesktopConfig::parse_str(
            "[layout]\nmode = \"master-stack\"\nratio = 0.6\ngaps = 8\n\n\
             [keys]\nclose = \"Mod+X\"\n",
        )
        .unwrap();
        assert_eq!(cfg.layout.ratio, 0.6);
        assert_eq!(cfg.layout.gaps, 8);
        assert_eq!(cfg.keys.close, "Mod+X");
    }

    #[test]
    fn mode_inconnu_rejette() {
        assert!(DesktopConfig::parse_str("[layout]\nmode = \"warp\"\n").is_err());
    }

    #[test]
    fn couleurs_parsees() {
        assert_eq!(parse_color("#E8862E"), Some(0xFFE8862E));
        assert_eq!(parse_color("#e8862e"), Some(0xFFE8862E));
        assert_eq!(parse_color("#E8862E80"), Some(0x80E8862E));
        assert_eq!(parse_color("E8862E"), None);
        assert_eq!(parse_color("#XYZ"), None);
        assert_eq!(parse_color("#12345"), None);
    }

    #[test]
    fn theme_defaut_braise_sur_graphite() {
        let cfg = DesktopConfig::parse_str("").unwrap();
        // Jetons des maquettes 2026 (yaor-desktop-tokens.md) : ambre #E8862E.
        assert_eq!(parse_color(&cfg.theme.accent), Some(0xFFE8862E));
        assert!(cfg.theme.is_glass(), "identité v0.7 : verre par défaut");
        assert_eq!(cfg.theme.corner_radius, 14);
        assert!(cfg.theme.shadow > 0.0 && cfg.theme.shadow <= 1.0);
        // Jetons structurels 2026 présents par défaut.
        assert_eq!(parse_color(&cfg.theme.surface), Some(0xFF17171D));
        assert_eq!(parse_color(&cfg.theme.accent_light), Some(0xFFFFB259));
        assert_eq!(parse_color(&cfg.theme.accent_deep), Some(0xFF7A3E10));
        assert_eq!(parse_color(&cfg.theme.text_muted), Some(0xFF8C8C98));
    }

    #[test]
    fn dock_defauts_profil_macos() {
        let cfg = DesktopConfig::parse_str("").unwrap();
        // Planche `cupertino/03` (arbitrage 16/12/2026) : hauteur 85, tuiles 48.
        assert_eq!(cfg.dock.height, 85);
        assert_eq!(cfg.dock.icon, 48);
        // Section partielle : `icon` seul est admis, `height` garde son défaut.
        let partiel = DesktopConfig::parse_str("[dock]\nicon = 50\n").unwrap();
        assert_eq!(partiel.dock.icon, 50);
        assert_eq!(partiel.dock.height, 85);
    }

    #[test]
    fn profil_absent_conserve_le_comportement_historique() {
        let cfg = DesktopConfig::parse_str("[layout]\nmode = \"cascade\"\n").unwrap();
        assert_eq!(cfg.profile.name, None);
        // Aucun profil élu : `[layout] mode` décide seul (QA v0.4/v0.5).
        assert_eq!(cfg.layout_mode(), LayoutMode::Cascade);
        let vide = DesktopConfig::parse_str("").unwrap();
        assert_eq!(vide.layout_mode(), LayoutMode::Cascade);
    }

    #[test]
    fn profil_elit_disposition_et_surfaces() {
        let classic = DesktopConfig::parse_str("[profile]\nname = \"classic\"\n").unwrap();
        assert_eq!(classic.profile.name, Some(Profile::Classic));
        assert_eq!(classic.layout_mode(), LayoutMode::Floating);
        assert!(Profile::Classic.wants_taskbar());
        assert!(!Profile::Classic.wants_dock());
        assert_eq!(Profile::from_index(0), Some(Profile::Classic));
        assert_eq!(Profile::from_index(1), Some(Profile::Macos));
        assert_eq!(Profile::from_index(2), Some(Profile::Tiling));
        assert_eq!(Profile::from_index(3), None);

        let macos = DesktopConfig::parse_str("[profile]\nname = \"macos\"\n").unwrap();
        assert_eq!(macos.profile.name, Some(Profile::Macos));
        assert_eq!(macos.layout_mode(), LayoutMode::Floating);
        assert!(!Profile::Macos.wants_taskbar(), "pas de taskbar macOS-like");
        assert!(Profile::Macos.wants_dock());

        let tiling = DesktopConfig::parse_str("[profile]\nname = \"tiling\"\n").unwrap();
        assert_eq!(tiling.profile.name, Some(Profile::Tiling));
        assert_eq!(tiling.layout_mode(), LayoutMode::MasterStack);
        assert!(
            !Profile::Tiling.wants_taskbar(),
            "tiling : barre haute seule, pas de taskbar basse (maquette)"
        );
        assert!(!Profile::Tiling.wants_dock());
    }

    #[test]
    fn profil_prime_sur_le_mode_de_disposition() {
        // Profil élu : il impose sa disposition, même si `[layout] mode`
        // dit autre chose (le profil est le niveau le plus haut).
        let cfg = DesktopConfig::parse_str(
            "[profile]\nname = \"tiling\"\n\n[layout]\nmode = \"cascade\"\n",
        )
        .unwrap();
        assert_eq!(cfg.layout.mode, LayoutMode::Cascade, "valeur du fichier conservée");
        assert_eq!(cfg.layout_mode(), LayoutMode::MasterStack);
    }

    #[test]
    fn profil_inconnu_rejette() {
        assert!(DesktopConfig::parse_str("[profile]\nname = \"gnome\"\n").is_err());
    }

    #[test]
    fn sighup_reveille_la_boucle() {
        // Un seul test touche au signal process-wide (les tests du binaire
        // partagent le processus) : install, drain à vide, puis SIGHUP.
        let tube = hup::install().expect("tube de réveil");
        hup::drain(tube);
        assert!(!hup::requested(), "aucun signal reçu pour l'instant");
        // SAFETY : le gestionnaire installé ne fait qu'un store et un write.
        unsafe { libc::raise(libc::SIGHUP) };
        // fd wayland -1 : ignoré par poll ; le tube doit réveiller.
        assert!(hup::wait(-1, tube), "le SIGHUP doit réveiller la boucle");
        assert!(!hup::requested(), "drapeau remis à zéro après traitement");
    }

    #[test]
    fn wallpaper_et_logo_defauts_assets_rootfs() {
        let cfg = DesktopConfig::parse_str("").unwrap();
        assert_eq!(cfg.wallpaper.path, "/usr/share/yaor/fond_ecran.png");
        assert_eq!(cfg.wallpaper.fit, ImageFit::Cover);
        assert_eq!(cfg.logo.path, "/usr/share/yaor/logo.png");
    }

    #[test]
    fn raccourcis_des_outils_v07_par_defaut_et_surchargeables() {
        let cfg = DesktopConfig::parse_str("").unwrap();
        assert_eq!(cfg.keys.launcher, "Mod+Space");
        assert_eq!(cfg.keys.alt_tab, "Alt+Tab");
        assert_eq!(cfg.keys.alt_tab_prev, "Alt+Shift+Tab");
        assert_eq!(cfg.keys.palette, "Mod+k", "palette de commandes (tiling/03)");
        let cfg = DesktopConfig::parse_str("[keys]\nlauncher = \"Ctrl+Space\"\n").unwrap();
        assert_eq!(cfg.keys.launcher, "Ctrl+Space");
        assert_eq!(cfg.keys.center, "Mod+n", "les autres gardent leur défaut");
    }

    #[test]
    fn sections_completes_lues() {
        let cfg = DesktopConfig::parse_str(
            "[wallpaper]\npath = \"/home/user/mur.png\"\nfit = \"fit\"\n\n\
             [logo]\npath = \"/home/user/logo.png\"\n\n\
             [theme]\naccent = \"#00AAFF\"\ncorner_radius = 4\nshadow = 0.0\n",
        )
        .unwrap();
        assert_eq!(cfg.wallpaper.path, "/home/user/mur.png");
        assert_eq!(cfg.wallpaper.fit, ImageFit::Fit);
        assert_eq!(cfg.logo.path, "/home/user/logo.png");
        assert_eq!(parse_color(&cfg.theme.accent), Some(0xFF00AAFF));
        assert_eq!(cfg.theme.corner_radius, 4);
        assert_eq!(cfg.theme.shadow, 0.0);
    }

    #[test]
    fn clients_defauts_et_surcharge_par_profil() {
        // Défauts : les clients YAOR, aucun profil surchargé.
        let cfg = DesktopConfig::parse_str("").unwrap();
        let base = cfg.clients.for_profile(None);
        assert_eq!(base.bar, "yaor-panel");
        assert_eq!(base.notifications, "yaor-notifyd");
        assert_eq!(base.dock, "yaor-dock");
        assert_eq!(base.files, "yaor-explorer", "explorateur YAOR natif (ADR-034)");
        assert_eq!(cfg.clients.for_profile(Some(Profile::Classic)), base);

        // Surcharge d'un seul rôle pour un seul profil : les autres
        // gardent les défauts, les autres profils aussi.
        let cfg = DesktopConfig::parse_str(
            "[clients]\nbar = \"yaor-panel\"\n\n\
             [clients.macos]\nbar = \"ashell\"\nnotifications = \"swaync\"\n",
        )
        .unwrap();
        let m = cfg.clients.for_profile(Some(Profile::Macos));
        assert_eq!(m.bar, "ashell");
        assert_eq!(m.notifications, "swaync");
        assert_eq!(m.dock, "yaor-dock", "dock non surchargé : défaut");
        let c = cfg.clients.for_profile(Some(Profile::Classic));
        assert_eq!(c.bar, "yaor-panel");
        assert_eq!(c.notifications, "yaor-notifyd");
    }

    #[test]
    fn clients_role_desactive_par_chaine_vide() {
        let cfg = DesktopConfig::parse_str("[clients]\nbar = \"\"\ndock = \"\"\n").unwrap();
        let r = cfg.clients.for_profile(Some(Profile::Tiling));
        assert!(r.bar.is_empty(), "une chaîne vide désactive la barre");
        assert_eq!(r.notifications, "yaor-notifyd");
        assert!(r.dock.is_empty());
    }

    #[test]
    fn clients_lanceur_defaut_et_surcharge() {
        // Défaut : yaor-spotlight (natif YAOR, ADR-034 — maquette
        // cupertino/05) ; surcharge possible (fuzzel/anyrun), chaîne vide
        // = raccourci désactivé.
        let cfg = DesktopConfig::parse_str("").unwrap();
        assert_eq!(cfg.clients.for_profile(None).launcher, "yaor-spotlight");
        let cfg = DesktopConfig::parse_str("[clients]\nlauncher = \"anyrun\"\n").unwrap();
        assert_eq!(cfg.clients.for_profile(None).launcher, "anyrun");
        let cfg = DesktopConfig::parse_str("[clients]\nlauncher = \"\"\n").unwrap();
        assert!(cfg.clients.for_profile(None).launcher.is_empty());
    }

    #[test]
    fn clients_terminal_defaut_et_surcharge() {
        // Défaut : yaor-terminal (natif YAOR, ADR-034 — parité scrollback
        // + sélection atteinte le 16/12/2026) ; surcharge possible par
        // profil, chaîne vide = tuile inerte.
        let cfg = DesktopConfig::parse_str("").unwrap();
        assert_eq!(cfg.clients.for_profile(None).terminal, "yaor-terminal");
        let cfg =
            DesktopConfig::parse_str("[clients]\nterminal = \"kgx\"\n").unwrap();
        assert_eq!(cfg.clients.for_profile(None).terminal, "kgx");
        let cfg = DesktopConfig::parse_str(
            "[clients]\nterminal = \"wezterm\"\n[clients.tiling]\nterminal = \"/usr/bin/wezterm\"\n",
        )
        .unwrap();
        assert_eq!(cfg.clients.for_profile(Some(Profile::Classic)).terminal, "wezterm");
        assert_eq!(
            cfg.clients.for_profile(Some(Profile::Tiling)).terminal,
            "/usr/bin/wezterm",
            "la surcharge de profil prime sur le défaut"
        );
        let cfg = DesktopConfig::parse_str("[clients]\nterminal = \"\"\n").unwrap();
        assert!(cfg.clients.for_profile(None).terminal.is_empty());
    }

    #[test]
    fn clients_fichiers_defaut_et_surcharge() {
        // Défaut : l'explorateur YAOR natif (ADR-034), lancé directement
        // par le panel. Chaîne vide = tuile Fichiers inerte.
        let cfg = DesktopConfig::parse_str("").unwrap();
        assert_eq!(cfg.clients.for_profile(None).files, "yaor-explorer");
        let cfg = DesktopConfig::parse_str(
            "[clients]\nfiles = \"thunar\"\n[clients.macos]\nfiles = \"/usr/bin/thunar\"\n",
        )
        .unwrap();
        assert_eq!(cfg.clients.for_profile(Some(Profile::Classic)).files, "thunar");
        assert_eq!(
            cfg.clients.for_profile(Some(Profile::Macos)).files,
            "/usr/bin/thunar",
            "la surcharge de profil prime sur le défaut"
        );
        let cfg = DesktopConfig::parse_str("[clients]\nfiles = \"\"\n").unwrap();
        assert!(cfg.clients.for_profile(None).files.is_empty());
    }
}
