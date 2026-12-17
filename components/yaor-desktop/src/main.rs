// yaor-desktop — icônes du bureau YAOR (profil Classique seul).
//
// Maquette `classique/07` (« Écran d'exemple ») : trois raccourcis
// d'applications en colonne à gauche (tuile d'icône 48 + libellé),
// double-clic pour lancer. Les maquettes macOS-like et Tiling (page 07)
// n'ont PAS d'icônes de bureau — le launcher ne lance ce client qu'en
// profil Classique (rôle `desktop`, comme le dock et le widget en
// macOS-like).
//
// Client layer-shell : couche BACKGROUND (sous les fenêtres, au-dessus du
// fond d'écran), surface plein écran TRANSPARENTE (le fond de marque montre
// à travers), région d'entrée restreinte aux icônes (les clics ailleurs
// traversent vers les fenêtres / le bureau — le desktop ne capte que les
// icônes). Rendu wl_shm au rastérisateur yaor-ui — même pile légère que le
// widget / le dock (aucun kit GTK/Qt ; contrainte RAM de l'ADR-031).
//
// Icônes RÉELLES : le catalogue freedesktop (`yaor_assets::applications`)
// donne le nom et l'`exec` de chaque app YAOR ; `yaor_assets::app_icon`
// fournit l'icône système. Une app absente du catalogue est MASQUÉE (règle
// YAOR : jamais simulée). Double-clic = lancement (split de l'`exec`, comme
// le menu du panel).
//
// Journal : stderr préfixé « yaor-desktop: » (jetons QA courts).
// Connexion : WAYLAND_DISPLAY sous XDG_RUNTIME_DIR (socket du compositor).
// Modèle : yaor-widget (sctk 0.19, MIT © Smithay contributors).

mod ui;

use std::os::fd::AsRawFd;
use std::process::Command;
use std::time::{Duration, Instant};

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
    delegate_compositor, delegate_layer, delegate_output, delegate_pointer, delegate_registry,
    delegate_seat, delegate_shm,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
        Capability, SeatHandler, SeatState,
    },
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
    protocol::{wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
    Connection, QueueHandle,
};
use yaor_ui::CpuPainter;

const PROG: &str = "yaor-desktop";
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Namespace layer-shell (journaux du compositor).
const NAMESPACE: &str = "yaor-desktop";
/// Bouton gauche (code brut — double-clic sur une icône).
const BTN_LEFT: u32 = 0x110;
/// Double-clic : deux pressions sur la même icône en deçà de ce délai la
/// lancent (convention du bureau, comme l'explorateur YAOR).
const DBLCLICK: Duration = Duration::from_millis(400);

/// Raccourcis YAOR du bureau (maquette `classique/07` : trois icônes).
/// Les identifiants sont résolus dans le catalogue freedesktop (nom + exec
/// + icône réelle) ; une app absente du catalogue est masquée.
const DESKTOP_APPS: [&str; 3] = ["yaor-files", "yaor-terminal", "yaor-settings"];

/// Une icône du bureau : le raccourci d'affichage + sa commande de lancement.
struct DeskApp {
    icon: ui::DeskIcon,
    exec: String,
}

struct Desktop {
    registry_state: RegistryState,
    output_state: OutputState,
    seat_state: SeatState,
    shm: Shm,
    #[allow(dead_code)]
    compositor: CompositorState,
    /// Surface du bureau (couche Background, plein écran transparent).
    layer: LayerSurface,
    /// Raccourcis (icône + exec), dans l'ordre de la colonne.
    apps: Vec<DeskApp>,
    /// Mise en page de la colonne (rectangles des cellules).
    lay: ui::DesktopLayout,
    /// Taille de la sortie (connue au premier `note_output`).
    screen: (i32, i32),
    width: u32,
    height: u32,
    /// Visible (profil Classique seul) — false : tampon transparent.
    visible: bool,
    /// Jeton « rendu » journalisé une fois (pas à chaque redessin).
    logged_render: bool,
    pointer: Option<wl_pointer::WlPointer>,
    /// Dernier press (icône, instant) — détection du double-clic.
    last_press: Option<(usize, Instant)>,
    pool: SlotPool,
    pool_capacity: usize,
    exit: bool,
}

impl Desktop {
    /// Place la surface en plein écran (marges nulles, taille = sortie) et
    /// restreint la région d'entrée aux icônes. Appelé dès que la sortie est
    /// connue, puis au rechargement (idempotent : re-commite).
    fn place(&mut self) {
        let (w, h) = self.screen;
        self.layer.set_margin(0, 0, 0, 0);
        if self.visible && w > 0 && h > 0 {
            self.layer.set_size(w.max(1) as u32, h.max(1) as u32);
        } else {
            // Masqué (profil non Classique) : surface 1×1 transparente.
            self.layer.set_size(1, 1);
        }
        self.update_input_region();
        self.layer.commit();
    }

    /// Région d'entrée = cellules d'icônes uniquement (les clics ailleurs
    /// traversent vers les fenêtres / le bureau). Masqué : région vide.
    fn update_input_region(&mut self) {
        let region = match Region::new(&self.compositor) {
            Ok(r) => r,
            Err(e) => {
                eprintln!(
                    "{PROG}: [{:.3}] région d'entrée indisponible : {e}",
                    uptime()
                );
                return;
            }
        };
        if self.visible {
            for (_, cell) in &self.lay.cells {
                region.add(cell.x, cell.y, cell.w, cell.h);
            }
            self.layer
                .wl_surface()
                .set_input_region(Some(region.wl_region()));
        } else {
            self.layer.wl_surface().set_input_region(None);
        }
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

    /// Recalcule la colonne d'icônes à partir des raccourcis courants.
    fn relayout(&mut self) {
        let icons: Vec<ui::DeskIcon> = self.apps.iter().map(|a| a.icon.clone()).collect();
        self.lay = ui::layout(&icons);
    }

    /// Dessine le bureau : tampon TRANSPARENT (le fond de marque montre à
    /// travers), puis les icônes + libellés si visible. Le configure du
    /// compositor valide la taille : on dessine EXACTEMENT la taille annoncée.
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
            .expect("création du tampon du bureau");
        // Transparent : seul le fond d'écran (compositor) montre en dehors
        // des icônes — le bureau ne peint JAMAIS de fond.
        canvas.fill(0);
        if self.visible && !self.lay.cells.is_empty() {
            let mut p = CpuPainter::new_premul(&mut canvas, w, h);
            ui::paint(&mut p, &self.lay);
        }
        self.layer.wl_surface().damage_buffer(0, 0, w, h);
        buffer
            .attach_to(self.layer.wl_surface())
            .expect("attach du tampon du bureau");
        self.layer.commit();
        if !self.logged_render {
            self.logged_render = true;
            eprintln!(
                "{PROG}: [{:.3}] rendu {} icône(s) sur {}x{} ({}), {}",
                uptime(),
                self.lay.cells.len(),
                w,
                h,
                if self.visible { "visible" } else { "masqué" },
                self.apps
                    .iter()
                    .map(|a| a.icon.label.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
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
        if (w, h) == self.screen && self.width > 1 {
            return;
        }
        self.screen = (w, h);
        self.relayout();
        self.place();
    }

    /// Rechargement au SIGHUP : profil (visibilité) + mise en page. Les
    /// icônes sont celles des applications (freedesktop), pas du thème —
    /// le rechargement ne change que la visibilité et la colonne.
    fn reload_config(&mut self) {
        let (cfg, _src) = yaor_config::DesktopConfig::load();
        let visible = desktop_visible(cfg.profile.name);
        eprintln!(
            "{PROG}: [{:.3}] rechargement : profil {} - icônes {} ({} app(s))",
            uptime(),
            cfg.profile.name.map(|p| p.as_str()).unwrap_or("aucun"),
            if visible { "affichées" } else { "masquées" },
            self.apps.len()
        );
        if visible != self.visible {
            self.visible = visible;
            self.logged_render = false;
        }
        self.relayout();
        self.place();
    }

    /// Double-clic sur l'icône `idx` : lance son `exec` (split commande +
    /// arguments, comme le menu du panel). Échec journalisé, jamais simulé.
    fn launch(&self, idx: usize) {
        let Some(app) = self.apps.get(idx) else {
            return;
        };
        let mut words = app.exec.split_whitespace();
        if let Some(bin) = words.next() {
            let args: Vec<&str> = words.collect();
            eprintln!(
                "{PROG}: [{:.3}] lancement {bin} {} demandé (double-clic)",
                uptime(),
                args.join(" ")
            );
            match Command::new(bin).args(&args).spawn() {
                Ok(child) => eprintln!(
                    "{PROG}: [{:.3}] lancement {bin} {} (pid {})",
                    uptime(),
                    args.join(" "),
                    child.id()
                ),
                Err(e) => eprintln!(
                    "{PROG}: [{:.3}] échec lancement {bin} {} : {e}",
                    uptime(),
                    args.join(" ")
                ),
            }
        }
    }
}

/// Icônes de bureau visibles pour un profil donné : seul le Classique en
/// veut (maquette `classique/07` ; macOS-like et Tiling n'en ont pas).
/// Profil absent = masqué (le launcher ne le lance qu'en Classique).
fn desktop_visible(profile: Option<yaor_config::Profile>) -> bool {
    profile.map_or(false, |p| p.wants_desktop_icons())
}

// ---------------------------------------------------------------------------
// Handlers sctk
// ---------------------------------------------------------------------------

impl CompositorHandler for Desktop {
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
        // Bureau statique : redessin au configure / rechargement uniquement.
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

impl ShmHandler for Desktop {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl OutputHandler for Desktop {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        self.note_output(&output);
    }

    fn update_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        self.note_output(&output);
    }

    fn output_destroyed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }
}

impl LayerShellHandler for Desktop {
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
        // Taille demandée (plein écran), validée par le compositor : on
        // dessine EXACTEMENT la taille annoncée.
        self.width = configure.new_size.0;
        self.height = configure.new_size.1;
        if self.width > 1 && self.height > 1 {
            self.draw();
        } else if !self.visible {
            // Masqué dès le départ : tampon transparent une fois.
            self.draw();
        }
    }
}

impl PointerHandler for Desktop {
    fn pointer_frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _pointer: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for ev in events {
            if &ev.surface != self.layer.wl_surface() {
                continue;
            }
            let (x, y) = (ev.position.0 as i32, ev.position.1 as i32);
            if let PointerEventKind::Press { button, .. } = ev.kind {
                if button != BTN_LEFT {
                    continue;
                }
                if let Some(idx) = self.lay.hit(x, y) {
                    let now = Instant::now();
                    let double = self
                        .last_press
                        .as_ref()
                        .is_some_and(|(i, t)| *i == idx && t.elapsed() < DBLCLICK);
                    self.last_press = Some((idx, now));
                    if double {
                        self.last_press = None;
                        self.launch(idx);
                    } else {
                        eprintln!(
                            "{PROG}: [{:.3}] icône « {} » (double-clic pour lancer)",
                            uptime(),
                            self.apps[idx].icon.label
                        );
                    }
                }
            }
        }
    }
}

impl SeatHandler for Desktop {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _seat: wl_seat::WlSeat) {}
    fn new_capability(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        cap: Capability,
    ) {
        if cap == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
        }
    }
    fn remove_capability(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _seat: wl_seat::WlSeat,
        cap: Capability,
    ) {
        if cap == Capability::Pointer {
            if let Some(p) = self.pointer.take() {
                p.release();
            }
        }
    }
    fn remove_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _seat: wl_seat::WlSeat) {
    }
}

impl ProvidesRegistryState for Desktop {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

delegate_compositor!(Desktop);
delegate_output!(Desktop);
delegate_shm!(Desktop);
delegate_seat!(Desktop);
delegate_pointer!(Desktop);
delegate_layer!(Desktop);
delegate_registry!(Desktop);

// ---------------------------------------------------------------------------
// Démarrage
// ---------------------------------------------------------------------------

/// Uptime invité (s) — horodatage corrélable avec le compositor et les
/// sondes du harnais QA (même convention que le panel et le widget).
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
        "Icônes du bureau YAOR (raccourcis d'applications, profil Classique)"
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

    // Instance unique : pas deux bureaux empilés (double lancement, QA).
    let _guard = match yaor_sys::single_instance(&yaor_sys::runtime_dir(), PROG) {
        Some(g) => g,
        None => {
            eprintln!("{PROG}: déjà en cours d'exécution — arrêt");
            return std::process::ExitCode::SUCCESS;
        }
    };

    let (cfg, _src) = yaor_config::DesktopConfig::load();
    let visible = desktop_visible(cfg.profile.name);

    // Catalogue freedesktop : nom + exec + icône réelle des apps YAOR. Une
    // app absente du catalogue est masquée (jamais simulée).
    let catalog = yaor_assets::applications();
    let mut apps = Vec::new();
    for id in DESKTOP_APPS {
        match catalog.iter().find(|a| a.id == id) {
            Some(entry) => apps.push(DeskApp {
                icon: ui::DeskIcon {
                    id: id.to_string(),
                    label: entry.name.clone(),
                },
                exec: entry.exec.clone(),
            }),
            None => eprintln!(
                "{PROG}: [{:.3}] app {id} absente du catalogue — icône masquée",
                uptime()
            ),
        }
    }
    eprintln!(
        "{PROG}: [{:.3}] profil : {} - icônes {} ({} app(s) : {})",
        uptime(),
        cfg.profile.name.map(|p| p.as_str()).unwrap_or("aucun"),
        if visible { "affichées" } else { "masquées" },
        apps.len(),
        apps.iter()
            .map(|a| a.icon.label.as_str())
            .collect::<Vec<_>>()
            .join(", ")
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

    // Surface du BUREAU : couche Background (sous les fenêtres, au-dessus
    // du fond d'écran), plein écran, SANS zone exclusive (les fenêtres
    // gardent tout l'écran). Région d'entrée restreinte aux icônes (mise à
    // jour au placement) : les clics hors icônes traversent.
    let surface = compositor.create_surface(&qh);
    let layer =
        layer_shell.create_layer_surface(&qh, surface, Layer::Background, Some(NAMESPACE), None);
    layer.set_anchor(Anchor::TOP | Anchor::LEFT);
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    // Tant que la sortie n'est pas connue : surface 1×1 (le placement et la
    // taille viennent au premier `note_output`).
    layer.set_size(1, 1);
    layer.wl_surface().set_input_region(None);
    // Commit initial sans tampon : déclenche le configure du compositor.
    layer.commit();

    let initial_need = (1920 * 1080 * 4) as usize;
    let pool = SlotPool::new(initial_need.max(4096), &shm).expect("création du slot pool");

    let icons: Vec<ui::DeskIcon> = apps.iter().map(|a| a.icon.clone()).collect();
    let lay = ui::layout(&icons);

    let mut desktop = Desktop {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        seat_state: SeatState::new(&globals, &qh),
        shm,
        compositor,
        layer,
        apps,
        lay,
        screen: (0, 0),
        width: 1,
        height: 1,
        visible,
        logged_render: false,
        pointer: None,
        last_press: None,
        pool,
        pool_capacity: initial_need,
        exit: false,
    };
    eprintln!("{PROG}: [{:.3}] démarré (version {VERSION})", uptime());

    // SIGHUP : rechargement comme le panel, le dock et le widget. Flush AVANT
    // la première attente : le commit initial dort dans le tampon local sinon.
    let hup_tube = yaor_config::hup::install();
    let _ = conn.flush();

    // Boucle : poll(2) sur le fd Wayland + le tube SIGHUP (bureau statique —
    // pas de rafraîchissement périodique, aucun thread).
    let wl_fd = conn.backend().poll_fd().as_raw_fd();
    while !desktop.exit {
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
        // SAFETY : tableau de deux pollfd initialisés ; poll(2) bloquant
        // (le bureau se réveille sur un événement Wayland ou un SIGHUP).
        let n = unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) };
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
                desktop.reload_config();
                let _ = conn.flush();
            }
        }
        if fds[0].revents != 0 {
            if event_queue.blocking_dispatch(&mut desktop).is_err() {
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
