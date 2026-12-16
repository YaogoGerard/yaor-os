// yaor-widget — widget système du profil macOS-like.
//
// Maquettes 2026 (« Composants du profil » n° 7) : « Widget « Système » —
// jauges CPU / mémoire / disque en temps réel ». Jetons : 340 de large,
// `rounded 16`, padding 16 ; matériau verre du thème (le jeton « Widget »
// `#16161BC4 + flou 28` est la valeur d'usine du verre « Braise » — routé
// par `[theme]`, rechargé au SIGHUP comme toutes les surfaces) ; ombre
// `0 22 50 #00000099`.
//
// Carte posée sur le BUREAU (couche layer-shell Bottom : au-dessus du fond
// d'écran, sous les fenêtres), en haut à droite — 16 px du bord droit,
// sous la barre de menus (jeton « hauteur 26 ») + gouttière 8. Sans zone
// exclusive (les fenêtres gardent tout l'écran, le widget leur cède la
// place) et région d'entrée vide (les clics traversent : widget purement
// informatif).
//
// Temps réel : `/proc/stat`, `/proc/meminfo` et `stat -f` sont relus toutes
// les 2 s — la boucle `poll(2)` se réveille seule (fd Wayland + tube SIGHUP
// + timeout), aucun thread ni minuterie dédiée. Lecteur indisponible (pas
// de `stat`) : la jauge affiche « — » et reste vide — jamais simulée
// (parcours utilisateur : une fonction indisponible est masquée).
//
// Modèle sctk : examples/simple_layer.rs (licence MIT © Smithay
// contributors) ; placement au pixel et peinture écran via `Translated`
// sur le modèle de yaor-center. Journal : stderr préfixé « yaor-widget: »
// (jetons QA courts). Connexion : WAYLAND_DISPLAY sous XDG_RUNTIME_DIR.

use std::os::fd::AsRawFd;

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_shm,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    shell::{
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
};
use wayland_client::{
    globals::registry_queue_init,
    protocol::{wl_output, wl_shm, wl_surface},
    Connection, QueueHandle,
};
use yaor_ui::text::Weight;
use yaor_ui::{CpuPainter, GlassKit, Painter, Rect, Theme, Translated};

const PROG: &str = "yaor-widget";
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Namespace layer-shell (journaux du compositor).
const NAMESPACE: &str = "yaor-widget";

/// Hauteur de la barre de menus (jeton « Barre de menus | hauteur 26 ») :
/// le widget se pose dessous, plus une gouttière.
const MENU_BAR_H: i32 = 26;
const GAP_ABOVE: i32 = 8;
/// Distance du bord droit de l'écran (px).
const GAP_RIGHT: i32 = 16;

/// Géométrie de la carte (px logiques) — jeton « Widget | 340 de large,
/// `rounded 16`, padding 16 ».
pub const CARD_W: i32 = 340;
pub const PAD: i32 = 16;
pub const RADIUS: i32 = 16;
/// Titre « Système » — étiquette de section (Inter 10/600, tertiaire).
const TITLE_H: i32 = 13;
const TITLE_GAP: i32 = 10;
/// Ligne de jauge : libellé/valeur (12 px) puis rail.
const ROW_LABEL_H: i32 = 16;
const ROW_GAP: i32 = 10;
/// Ombre — jeton « 0 22 50 #00000099 » : décalage 22, flou 50.
const SHADOW_OFFSET: i32 = 22;
const SHADOW_BLUR: i32 = 50;
const SHADOW_COLOR: u32 = 0x99_00_00_00;
/// Période de rafraîchissement des jauges (« en temps réel », ms).
const REFRESH_MS: u64 = 2000;

// ---------------------------------------------------------------------------
// Mise en page (calculs purs, testés sans session Wayland)
// ---------------------------------------------------------------------------

/// Une ligne de jauge : libellé (gauche), valeur (droite, alignée à droite),
/// rail dessous (`x`, `y`, `largeur`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowLayout {
    pub label: (i32, i32),
    pub value_right: i32,
    pub value_y: i32,
    pub gauge: (i32, i32, i32),
}

/// Mise en page complète (coordonnées écran) : carte, surface (carte +
/// marge d'ombre, bornée à l'écran), titre et les trois lignes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetLayout {
    pub card: Rect,
    pub surf: Rect,
    pub title: (i32, i32),
    pub rows: [RowLayout; 3],
}

/// Hauteur de la carte : padding + titre + gouttière + 3 lignes
/// (libellé + rail + gouttière) + padding.
pub fn card_height() -> i32 {
    PAD + TITLE_H + TITLE_GAP + 3 * (ROW_LABEL_H + yaor_ui::widgets::GAUGE_RAIL) + 2 * ROW_GAP + PAD
}

/// Mise en page pour une sortie (px logiques) : carte en haut à droite
/// (16 px du bord, sous la barre de menus + gouttière), surface = carte +
/// `SHADOW_PAD` (convention yaor-overlay, bornée à l'écran).
pub fn layout(screen: (i32, i32)) -> WidgetLayout {
    let card = Rect {
        x: screen.0 - CARD_W - GAP_RIGHT,
        y: MENU_BAR_H + GAP_ABOVE,
        w: CARD_W,
        h: card_height(),
    };
    let surf = yaor_overlay::surface_for(card, screen);
    let inner = CARD_W - 2 * PAD;
    let mut rows = [
        RowLayout {
            label: (0, 0),
            value_right: 0,
            value_y: 0,
            gauge: (0, 0, 0),
        },
        RowLayout {
            label: (0, 0),
            value_right: 0,
            value_y: 0,
            gauge: (0, 0, 0),
        },
        RowLayout {
            label: (0, 0),
            value_right: 0,
            value_y: 0,
            gauge: (0, 0, 0),
        },
    ];
    let mut y = card.y + PAD + TITLE_H + TITLE_GAP;
    for row in rows.iter_mut() {
        *row = RowLayout {
            label: (card.x + PAD, y),
            value_right: card.x + PAD + inner,
            value_y: y,
            gauge: (card.x + PAD, y + ROW_LABEL_H, inner),
        };
        y += ROW_LABEL_H + yaor_ui::widgets::GAUGE_RAIL + ROW_GAP;
    }
    WidgetLayout {
        card,
        surf,
        title: (card.x + PAD, card.y + PAD),
        rows,
    }
}

// ---------------------------------------------------------------------------
// État des jauges + formatage (pur, testé)
// ---------------------------------------------------------------------------

/// État lu des trois jauges — `None` : lecteur indisponible ou pas encore
/// d'échantillon (la ligne affiche « — », le rail reste vide).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Usage {
    pub cpu: Option<f64>,
    pub mem: Option<yaor_sys::MemoryUsage>,
    pub disk: Option<yaor_sys::DiskUsage>,
}

/// « 34 % » — pourcentage entier, espace insécable avant l'unité (typo
/// française, comme les pourcentages du centre de contrôle).
pub fn fmt_pct(f: f64) -> String {
    format!("{} %", f.round().max(0.0) as i64)
}

/// « 9,8 » / « 512 » — gigaoctets (10^9), virgule décimale française,
/// sans l'unité.
fn go_num(bytes: u64, decimals: u32) -> String {
    let scale = 10f64.powi(decimals as i32);
    let rounded = (bytes as f64 / 1e9 * scale).round();
    if decimals == 0 {
        format!("{}", rounded as i64)
    } else {
        let whole = (rounded / scale) as i64;
        let frac = (rounded % scale) as u64;
        format!("{},{}", whole, frac)
    }
}

/// « 9,8 / 16 Go » — mémoire utilisée / totale.
pub fn fmt_mem(m: &yaor_sys::MemoryUsage) -> String {
    format!("{} / {} Go", go_num(m.used_bytes, 1), go_num(m.total_bytes, 0))
}

/// « 231 / 512 Go » — disque utilisé / total.
pub fn fmt_disk(d: &yaor_sys::DiskUsage) -> String {
    format!("{} / {} Go", go_num(d.used_bytes, 0), go_num(d.total_bytes, 0))
}

// ---------------------------------------------------------------------------
// Rendu (pur : aucune dépendance Wayland, testable hors session)
// ---------------------------------------------------------------------------

/// Peint le widget : ombre (jeton), carte en verre du thème (`rounded 16`),
/// titre « Système » et les trois lignes (libellé + valeur + jauge du socle
/// `yaor_ui::widgets::gauge` — rail 4 px deux tons, accent). La scène est
/// écrite en coordonnées ÉCRAN ; `Translated` la ramène dans la surface
/// (modèle yaor-center), le verre garde l'origine écran du tampon.
pub fn paint_widget(
    canvas: &mut [u8],
    w: i32,
    h: i32,
    kit: Option<&GlassKit>,
    origin: (i32, i32),
    theme: &Theme,
    usage: &Usage,
    lay: &WidgetLayout,
) {
    // Fond transparent : wl_shm ne garantit pas un tampon vierge (slots
    // réutilisés).
    canvas.fill(0);
    let mut cpu = CpuPainter::new_premul(canvas, w, h).with_glass(kit, origin);
    let mut p = Translated::new(&mut cpu, -lay.surf.x, -lay.surf.y);

    // Ombre AVANT la carte (jeton « 0 22 50 #00000099 »), puis la carte :
    // verre du thème, coins 16 (le kit pose teinte, liseré et reflet).
    p.shadow(lay.card, RADIUS, SHADOW_BLUR, SHADOW_OFFSET, SHADOW_COLOR);
    p.glass(lay.card, RADIUS, theme.surface_elevated);

    // Titre — étiquette de section (Inter 10/600, texte tertiaire).
    p.text("Système", lay.title.0, lay.title.1, 10, Weight::Bold, theme.text_muted);

    // Les trois lignes : libellé (12, gris), valeur (12 gras, primaire,
    // alignée à droite) et jauge (fraction bornée 0..1 par la primitive).
    let labels = ["CPU", "Mémoire", "Disque"];
    let values = [
        usage.cpu.map(fmt_pct).unwrap_or_else(|| "—".to_string()),
        usage.mem
            .as_ref()
            .map(fmt_mem)
            .unwrap_or_else(|| "—".to_string()),
        usage.disk
            .as_ref()
            .map(fmt_disk)
            .unwrap_or_else(|| "—".to_string()),
    ];
    let fracs = [
        usage.cpu.unwrap_or(0.0) / 100.0,
        usage.mem.map(|m| m.percent / 100.0).unwrap_or(0.0),
        usage.disk.map(|d| d.percent / 100.0).unwrap_or(0.0),
    ];
    for (i, row) in lay.rows.iter().enumerate() {
        p.text(labels[i], row.label.0, row.label.1, 12, Weight::Regular, theme.text_gray);
        let vw = p.text_width(&values[i], 12, Weight::Bold);
        p.text(&values[i], row.value_right - vw, row.value_y, 12, Weight::Bold, theme.text_fg);
        yaor_ui::widgets::gauge(&mut p, theme, row.gauge.0, row.gauge.1, row.gauge.2, fracs[i]);
    }
}

// ---------------------------------------------------------------------------
// État du widget
// ---------------------------------------------------------------------------

struct Widget {
    registry_state: RegistryState,
    output_state: OutputState,
    shm: Shm,

    /// Carte du widget (couche Bottom, posée au pixel par marges).
    layer: LayerSurface,
    theme: Theme,
    glass: yaor_ui::GlassState,

    /// État des jauges + précédent échantillon CPU (pour le delta).
    usage: Usage,
    cpu_prev: Option<(u64, u64)>,

    /// Taille de la sortie (connue au premier `note_output`) et mise en
    /// page courante.
    screen: (i32, i32),
    lay: Option<WidgetLayout>,
    width: u32,
    height: u32,

    visible: bool,
    /// Jeton « rendu » journalisé une fois (pas à chaque rafraîchissement).
    logged_render: bool,
    pool: SlotPool,
    pool_capacity: usize,
    exit: bool,
}

impl Widget {
    /// Relecture des trois jauges (2 s) — les lecteurs sont facultatifs :
    /// un indisponible laisse sa ligne à « — ». Le CPU garde la dernière
    /// valeur connue si les compteurs n'ont pas avancé.
    fn refresh_usage(&mut self) {
        if let Some(cur) = yaor_sys::read_proc_stat() {
            if let Some(prev) = self.cpu_prev {
                if let Some(pct) = yaor_sys::cpu_percent(prev, cur) {
                    self.usage.cpu = Some(pct);
                }
            }
            self.cpu_prev = Some(cur);
        }
        self.usage.mem = yaor_sys::read_memory();
        self.usage.disk = yaor_sys::read_disk(std::path::Path::new("/"));
    }

    /// Place la surface au pixel (marges = position écran, modèle
    /// yaor-center) et demande sa taille. Appelé dès que la sortie est
    /// connue, puis au rechargement (idempotent : re-commite).
    fn place(&mut self) {
        let Some(lay) = self.lay.as_ref() else { return };
        let surf = lay.surf;
        self.layer.set_margin(surf.y, 0, 0, surf.x);
        if self.visible {
            self.layer.set_size(surf.w.max(1) as u32, surf.h.max(1) as u32);
        } else {
            // Masqué : surface 1×1 transparente (rien à l'écran).
            self.layer.set_size(1, 1);
        }
        self.layer.commit();
    }

    fn ensure_pool(&mut self, w: i32, h: i32) {
        let need = (w * h * 4) as usize;
        if need > self.pool_capacity {
            if let Ok(pool) = SlotPool::new(need, &self.shm) {
                self.pool = pool;
                self.pool_capacity = need;
            }
        }
    }

    /// Dessine la carte (ou le tampon transparent si masqué/pas encore
    /// placé). Le configure du compositor valide la taille : on dessine
    /// EXACTEMENT la taille annoncée.
    fn draw(&mut self) {
        let w = self.width as i32;
        let h = self.height as i32;
        if w <= 0 || h <= 0 {
            return;
        }
        self.ensure_pool(w, h);
        let stride = w * 4;
        let (buffer, mut canvas) = self
            .pool
            .create_buffer(w, h, stride, wl_shm::Format::Argb8888)
            .expect("création du tampon du widget");

        if !self.visible || self.lay.is_none() {
            // Masqué (profil/`[widget] visible`) ou pas encore placé (la
            // sortie n'est pas connue) : tampon transparent, rien à
            // l'écran. Le jeton « masqué » n'est journalisé que pour le
            // vrai masquage — pas pour l'attente de placement.
            canvas.fill(0);
            self.layer
                .wl_surface()
                .damage_buffer(0, 0, w, h);
            buffer
                .attach_to(self.layer.wl_surface())
                .expect("attach widget");
            self.layer.commit();
            if !self.visible && !self.logged_render {
                self.logged_render = true;
                eprintln!("{PROG}: [{:.3}] masqué : tampon {w}x{h} transparent attaché", uptime());
            }
            return;
        }

        let lay = self.lay.clone().expect("mise en page présente");
        let kit = self.glass.kit();
        paint_widget(
            &mut canvas,
            w,
            h,
            kit.as_deref(),
            (lay.surf.x, lay.surf.y),
            &self.theme,
            &self.usage,
            &lay,
        );
        self.layer
            .wl_surface()
            .damage_buffer(0, 0, w, h);
        buffer
            .attach_to(self.layer.wl_surface())
            .expect("attach widget");
        self.layer.commit();
        if !self.logged_render {
            self.logged_render = true;
            eprintln!(
                "{PROG}: [{:.3}] rendu carte {}x{} (surface {}x{}, verre {})",
                uptime(),
                lay.card.w,
                lay.card.h,
                w,
                h,
                if kit.is_some() { "actif" } else { "plat" }
            );
        }
    }

    /// Sortie connue : taille + mise en page + placement.
    fn note_output(&mut self, output: &wl_output::WlOutput) {
        let Some(info) = self.output_state.info(output) else {
            return;
        };
        let size = info
            .logical_size
            .or_else(|| info.modes.iter().find(|m| m.current).map(|m| m.dimensions));
        let Some((w, h)) = size else { return };
        if (w, h) == self.screen && self.lay.is_some() {
            return;
        }
        self.screen = (w, h);
        self.lay = Some(layout((w, h)));
        // Le kit verre se reconstruit à la nouvelle taille de sortie ; le
        // placement (marges + taille) amène le configure, qui dessine.
        self.glass.set_screen(w, h);
        self.place();
    }

    /// Rechargement au SIGHUP : thème, verre, visibilité, mise en page.
    fn reload_config(&mut self) {
        let (cfg, src) = yaor_config::DesktopConfig::load();
        self.theme = Theme::from_config(&cfg.theme);
        self.glass.configure(
            &cfg.theme,
            &cfg.wallpaper.path,
            cfg.wallpaper.fit == yaor_config::ImageFit::Cover,
        );
        let visible = cfg.widget.visible && widget_visible(cfg.profile.name);
        eprintln!(
            "{PROG}: [{:.3}] rechargement : profil {} - widget {} (accent #{:06X}, source {})",
            uptime(),
            match cfg.profile.name {
                Some(p) => p.as_str(),
                None => "aucun",
            },
            if visible { "affiché" } else { "masqué" },
            self.theme.accent & 0x00FF_FFFF,
            match src {
                Some(p) => p.display().to_string(),
                None => "défauts".to_string(),
            }
        );
        if self.screen.0 > 0 {
            self.lay = Some(layout(self.screen));
        }
        if visible != self.visible {
            self.visible = visible;
            self.logged_render = false;
        }
        // Thème/verre éventuellement neufs, visibilité changée : le
        // re-placement (marges + taille) amène le configure qui redessine.
        self.place();
    }
}

/// Widget visible pour un profil donné : seul le macOS-like en veut un
/// (jetons « Widget Système » du profil). Profil absent = le widget lancé
/// s'affiche (lancement manuel, QA).
fn widget_visible(profile: Option<yaor_config::Profile>) -> bool {
    profile.map_or(true, |p| p.wants_widget())
}

// ---------------------------------------------------------------------------
// Handlers Wayland
// ---------------------------------------------------------------------------

impl CompositorHandler for Widget {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_factor: i32,
    ) {
    }

    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_transform: wl_output::Transform,
    ) {
    }

    fn frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _time: u32,
    ) {
        // Pas d'animation : le widget se redessine sur son rythme (2 s) et
        // au configure — aucun frame callback demandé.
    }

    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
}

impl ShmHandler for Widget {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl OutputHandler for Widget {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.note_output(&output);
    }

    fn update_output(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.note_output(&output);
    }

    fn output_destroyed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _output: wl_output::WlOutput) {}
}

impl LayerShellHandler for Widget {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
        eprintln!("{PROG}: couche fermée par le compositor");
        self.exit = true;
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        // Taille demandée par le widget, validée par le compositor (bornée
        // à la sortie) : on dessine EXACTEMENT la taille annoncée.
        self.width = if configure.new_size.0 == 0 {
            self.lay.as_ref().map(|l| l.surf.w.max(1) as u32).unwrap_or(1)
        } else {
            configure.new_size.0
        };
        self.height = if configure.new_size.1 == 0 {
            self.lay.as_ref().map(|l| l.surf.h.max(1) as u32).unwrap_or(1)
        } else {
            configure.new_size.1
        };
        if self.width > 1 && self.height > 1 {
            self.draw();
        } else if !self.visible {
            // Masqué dès le départ : tampon transparent une fois.
            self.draw();
        }
    }
}

impl ProvidesRegistryState for Widget {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState];
}

delegate_compositor!(Widget);
delegate_output!(Widget);
delegate_shm!(Widget);
delegate_layer!(Widget);
delegate_registry!(Widget);

// ---------------------------------------------------------------------------
// Démarrage
// ---------------------------------------------------------------------------

/// Uptime invité (s) — horodatage corrélable avec le compositor et les
/// sondes du harnais QA (même convention que le panel et le dock).
fn uptime() -> f64 {
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next().and_then(|v| v.parse().ok()))
        .unwrap_or(0.0)
}

fn usage(out: &mut dyn std::io::Write) {
    let _ = writeln!(out, "Usage: {PROG} [--help] [--version]");
    let _ = writeln!(
        out,
        "Widget système du profil macOS-like (jauges CPU / mémoire / disque)"
    );
    let _ = writeln!(out, "  --help      affiche cette aide");
    let _ = writeln!(out, "  --version   affiche la version du produit");
}

fn main() -> std::process::ExitCode {
    // Arguments : pas de connexion Wayland pour --help/--version (les
    // contrôles de build interrogent le binaire sans session).
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        None => {}
        Some("--help" | "-h") => {
            usage(&mut std::io::stdout());
            return std::process::ExitCode::SUCCESS;
        }
        Some("--version" | "-V") => {
            println!("{PROG} {VERSION}");
            return std::process::ExitCode::SUCCESS;
        }
        Some(other) => {
            usage(&mut std::io::stderr());
            eprintln!("{PROG}: argument inconnu : {other}");
            return std::process::ExitCode::FAILURE;
        }
    }

    // Instance unique : pas deux widgets empilés (double lancement, QA).
    let _guard = match yaor_sys::single_instance(&yaor_sys::runtime_dir(), PROG) {
        Some(g) => g,
        None => {
            eprintln!("{PROG}: déjà en cours d'exécution — arrêt");
            return std::process::ExitCode::SUCCESS;
        }
    };

    let (cfg, src) = yaor_config::DesktopConfig::load();
    let theme = Theme::from_config(&cfg.theme);
    let visible = cfg.widget.visible && widget_visible(cfg.profile.name);
    eprintln!(
        "{PROG}: [{:.3}] profil : {} - widget {} (accent #{:06X}, source {})",
        uptime(),
        match cfg.profile.name {
            Some(p) => p.as_str(),
            None => "aucun",
        },
        if visible { "affiché" } else { "masqué" },
        theme.accent & 0x00FF_FFFF,
        match src {
            Some(p) => p.display().to_string(),
            None => "défauts".to_string(),
        }
    );

    let conn = match Connection::connect_to_env() {
        Ok(conn) => conn,
        Err(e) => {
            eprintln!("{PROG}: connexion au compositor impossible : {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let (globals, mut event_queue) = registry_queue_init(&conn).expect("registre wayland");
    let qh = event_queue.handle();

    let compositor = CompositorState::bind(&globals, &qh).expect("wl_compositor indisponible");
    let layer_shell = LayerShell::bind(&globals, &qh).expect("layer-shell indisponible");
    let shm = Shm::bind(&globals, &qh).expect("wl_shm indisponible");

    // Carte du BUREAU : couche Bottom (au-dessus du fond d'écran, sous les
    // fenêtres), placée au pixel (marges = position écran, modèle
    // yaor-center), sans zone exclusive — les fenêtres gardent tout
    // l'écran. Région d'entrée vide : les clics traversent (widget
    // purement informatif).
    let surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(&qh, surface, Layer::Bottom, Some(NAMESPACE), None);
    layer.set_anchor(Anchor::TOP | Anchor::LEFT);
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    // Tant que la sortie n'est pas connue : surface 1×1 (le placement et
    // la taille viennent au premier `note_output`).
    layer.set_size(1, 1);
    // Région d'entrée vide : les clics traversent le widget (il est
    // purement informatif — jamais de focus, jamais de clic capté).
    layer.wl_surface().set_input_region(None);
    // Commit initial sans tampon : déclenche le configure du compositor.
    layer.commit();

    let initial_need = ((CARD_W + 2 * yaor_overlay::SHADOW_PAD) * (card_height() + 2 * yaor_overlay::SHADOW_PAD) * 4) as usize;
    let pool = SlotPool::new(initial_need.max(4096), &shm).expect("création du slot pool");

    // Échantillon CPU initial : la première affiche (2 s) a déjà un delta.
    let cpu_prev = yaor_sys::read_proc_stat();

    let glass = yaor_ui::GlassState::new(yaor_assets::wallpaper_argb);
    glass.configure(
        &cfg.theme,
        &cfg.wallpaper.path,
        cfg.wallpaper.fit == yaor_config::ImageFit::Cover,
    );

    let mut widget = Widget {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        shm,
        layer,
        theme,
        glass,
        usage: Usage::default(),
        cpu_prev,
        screen: (0, 0),
        lay: None,
        width: 1,
        height: 1,
        visible,
        logged_render: false,
        pool,
        pool_capacity: initial_need,
        exit: false,
    };
    eprintln!("{PROG}: [{:.3}] démarré (version {VERSION})", uptime());

    // SIGHUP : rechargement comme le panel et le dock (l'attente surveille
    // le fd Wayland ET le tube du signal). Flush AVANT la première attente :
    // le commit initial dort dans le tampon local du socket sinon.
    let hup_tube = yaor_config::hup::install();
    let _ = conn.flush();

    // Boucle : poll(2) sur le fd Wayland + le tube SIGHUP, timeout
    // REFRESH_MS — le réveil périodique remplace la minuterie (jauges « en
    // temps réel », un seul thread).
    let wl_fd = conn.backend().poll_fd().as_raw_fd();
    while !widget.exit {
        let mut fds = [
            libc::pollfd {
                fd: wl_fd,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: hup_tube.unwrap_or(-1),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        // SAFETY : tableau de deux pollfd initialisés ; poll(2) simple.
        let n = unsafe { libc::poll(fds.as_mut_ptr(), 2, REFRESH_MS as i32) };
        if n == 0 {
            // Timeout : jauges en temps réel.
            widget.refresh_usage();
            widget.draw();
            let _ = conn.flush();
            continue;
        }
        if n < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            eprintln!("{PROG}: poll impossible : {err}");
            break;
        }
        if let Some(tube) = hup_tube {
            if fds[1].revents != 0 {
                yaor_config::hup::drain(tube);
                widget.reload_config();
                let _ = conn.flush();
            }
        }
        if fds[0].revents != 0 {
            if event_queue.blocking_dispatch(&mut widget).is_err() {
                break;
            }
        }
        // Flush de fin d'itération : les commits des handlers partent
        // aussitôt (leçon t-yaor-dock, partagée avec le panel).
        let _ = conn.flush();
    }
    eprintln!("{PROG}: [{:.3}] arrêt", uptime());
    std::process::ExitCode::SUCCESS
}

// ---------------------------------------------------------------------------
// Tests (hors session : géométrie, formatage, rendu)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carte_340_et_hauteur_de_jetons() {
        // Jeton « Widget | 340 de large » ; hauteur = padding + titre +
        // gouttière + 3 × (libellé + rail 4 + gouttière) + padding.
        assert_eq!(CARD_W, 340);
        assert_eq!(card_height(), 16 + 13 + 10 + 3 * (16 + 4) + 2 * 10 + 16);
        assert_eq!(card_height(), 135);
    }

    #[test]
    fn mise_en_page_haut_droite_sous_la_barre() {
        let lay = layout((1280, 720));
        // Carte : 16 px du bord droit, sous la barre de menus (26) + 8.
        assert_eq!(lay.card.x, 1280 - 340 - 16);
        assert_eq!(lay.card.y, 34);
        assert_eq!(lay.card.w, 340);
        // Surface = carte + marge d'ombre (48), bornée à l'écran : le côté
        // droit de la carte est à 16 px du bord — la marge d'ombre droite
        // est rognée par la surface_for (convention yaor-overlay).
        assert_eq!(lay.surf.x, lay.card.x - 48);
        assert_eq!(lay.surf.y, 0, "marge d'ombre haute bornée à l'écran");
        assert_eq!(lay.surf.w, 1280 - (lay.card.x - 48), "rognée au bord droit");
        // Les trois lignes tiennent dans la carte.
        let last = lay.rows[2];
        assert!(last.gauge.1 + yaor_ui::widgets::GAUGE_RAIL <= lay.card.y + lay.card.h);
        // Libellés à gauche, valeurs alignées à droite, rails pleine largeur
        // intérieure (340 - 2 × 16).
        for row in lay.rows {
            assert_eq!(row.label.0, lay.card.x + 16);
            assert_eq!(row.value_right, lay.card.x + 16 + 308);
            assert_eq!(row.gauge, (lay.card.x + 16, row.label.1 + 16, 308));
        }
    }

    #[test]
    fn mise_en_page_sortie_petite_bornee() {
        // Sortie plus étroite que la carte + marges : surface bornée à
        // l'écran (la carte peut déborder — le compositor ne la réduit pas).
        let lay = layout((200, 100));
        assert_eq!(lay.surf.x, 0);
        assert_eq!(lay.surf.y, 0);
        assert!(lay.surf.w <= 200 && lay.surf.h <= 100);
    }

    #[test]
    fn formatage_francais_des_valeurs() {
        assert_eq!(fmt_pct(34.4), "34 %");
        assert_eq!(fmt_pct(34.6), "35 %");
        assert_eq!(fmt_pct(-2.0), "0 %", "borné");
        assert_eq!(go_num(9_800_000_000, 1), "9,8");
        assert_eq!(go_num(16_000_000_000, 0), "16");
        assert_eq!(go_num(999_400_000, 1), "1,0", "arrondi vers le dixième");
        let m = yaor_sys::MemoryUsage {
            percent: 61.25,
            total_bytes: 16_000_000_000,
            used_bytes: 9_800_000_000,
        };
        assert_eq!(fmt_mem(&m), "9,8 / 16 Go");
        let d = yaor_sys::DiskUsage {
            percent: 45.1,
            total_bytes: 512_000_000_000,
            used_bytes: 231_000_000_000,
        };
        assert_eq!(fmt_disk(&d), "231 / 512 Go");
    }

    #[test]
    fn widget_masque_hors_profil_macos_like() {
        use yaor_config::Profile;
        // Profil absent : le widget lancé s'affiche (lancement manuel, QA).
        assert!(widget_visible(None));
        assert!(widget_visible(Some(Profile::Macos)));
        assert!(!widget_visible(Some(Profile::Classic)));
        assert!(!widget_visible(Some(Profile::Tiling)));
    }

    /// Rend le widget (VRAI code de dessin) sur le fond d'écran :
    /// `YAOR_PREVIEW_DIR=/tmp/x cargo test -p yaor-widget apercu`.
    #[test]
    fn apercu_widget_en_verre() {
        let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/../yaor-assets/assets");
        let (sw, sh) = (1280i32, 720i32);
        let wall_path = format!("{assets}/fond_ecran.png");
        let cfg = yaor_config::presets::glass_braise();
        let theme = Theme::from_config(&cfg);
        let kit = yaor_ui::GlassKit::build(
            &cfg,
            (sw, sh),
            yaor_assets::wallpaper_argb(&wall_path, true, sw as u32, sh as u32),
        )
        .expect("verre");
        let lay = layout((sw, sh));
        let usage = Usage {
            cpu: Some(34.0),
            mem: Some(yaor_sys::MemoryUsage {
                percent: 61.0,
                total_bytes: 16_000_000_000,
                used_bytes: 9_800_000_000,
            }),
            disk: Some(yaor_sys::DiskUsage {
                percent: 45.0,
                total_bytes: 512_000_000_000,
                used_bytes: 231_000_000_000,
            }),
        };
        let (w, h) = (lay.surf.w, lay.surf.h);
        let mut canvas = vec![0u8; (w * h * 4) as usize];
        paint_widget(
            &mut canvas,
            w,
            h,
            Some(&kit),
            (lay.surf.x, lay.surf.y),
            &theme,
            &usage,
            &lay,
        );
        // Le coin de la SURFACE (hors carte, hors ombre lointaine) est
        // transparent ; le centre de la carte est opaque (verre).
        assert_eq!(canvas[3], 0, "coin de surface transparent");
        let cx = ((lay.card.x + lay.card.w / 2) - lay.surf.x) as usize;
        let cy = ((lay.card.y + lay.card.h / 2) - lay.surf.y) as usize;
        assert_eq!(canvas[(cy * w as usize + cx) * 4 + 3], 255, "carte opaque au centre");

        if let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") {
            let mut desk = yaor_assets::wallpaper_argb(&wall_path, true, sw as u32, sh as u32)
                .unwrap_or_else(|| vec![24u8; (sw * sh * 4) as usize]);
            yaor_ui::blit(&mut desk, sw, sh, lay.surf.x, lay.surf.y, &canvas, w, h);
            let mut out = format!("P6\n{sw} {sh}\n255\n").into_bytes();
            for p in desk.chunks_exact(4) {
                out.extend_from_slice(&[p[2], p[1], p[0]]);
            }
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(format!("{dir}/widget.ppm"), out).unwrap();
        }
    }

    /// Valeurs absentes : « — » et rails vides (jamais simulé).
    #[test]
    fn apercer_widget_sans_lecteur() {
        let lay = layout((1280, 720));
        let theme = Theme::CANONIQUE;
        let (w, h) = (lay.surf.w, lay.surf.h);
        let mut canvas = vec![0u8; (w * h * 4) as usize];
        paint_widget(&mut canvas, w, h, None, (lay.surf.x, lay.surf.y), &theme, &Usage::default(), &lay);
        // Thème plat (pas de kit) : la carte retombe sur l'aplat `surface_elevated`.
        let cx = ((lay.card.x + lay.card.w / 2) - lay.surf.x) as usize;
        let cy = ((lay.card.y + lay.card.h / 2) - lay.surf.y) as usize;
        let px = &canvas[(cy * w as usize + cx) * 4..(cy * w as usize + cx) * 4 + 4];
        let expect = theme.surface_elevated;
        assert_eq!(
            (px[0], px[1], px[2], px[3]),
            (
                (expect & 0xFF) as u8,
                ((expect >> 8) & 0xFF) as u8,
                ((expect >> 16) & 0xFF) as u8,
                ((expect >> 24) & 0xFF) as u8
            ),
            "aplat de repli au centre (canvas prémultiplié, a=255)"
        );
    }
}
