// yaor-spotlight — lanceur d'applications natif YAOR (ADR-034, maquette
// `cupertino/05`). Remplace le rôle `launcher` (fuzzel) : carte verre au
// centre (yaor-overlay : bouchon 1×1 + carte, ADR-029), recherche
// d'applications au clavier, lancement sur Entrée, Échap / clic dehors
// pour fermer. Palier 2 : résultats fichiers (nom + chemin, recherche
// bornée sous $HOME), Entrée ouvre un dossier dans l'explorateur (rôle
// `files`), Mod+T « Ouvrir un terminal ici » (rôle `terminal`).
//
// Le compositor lance ce binaire sur `keys.launcher` (Mod+Space) via
// `spawn_tool` — comme il faisait pour fuzzel. Modèle et rendu purs dans
// `ui.rs` (testés) ; ce fichier ne fait que relier Wayland.
//
// Journal : stderr préfixé « yaor-spotlight: » (jetons QA courts).
// Instance unique : un seul Spotlight à la fois (pas de calque empilé).

mod ui;

use std::process::Command;

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_keyboard, delegate_layer, delegate_output, delegate_pointer,
    delegate_registry, delegate_seat, delegate_shm,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers},
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
        Capability, SeatHandler, SeatState,
    },
    shell::{
        wlr_layer::{LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
        WaylandSurface,
    },
    shm::{Shm, ShmHandler},
};
use wayland_client::{
    delegate_noop,
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface},
    Connection, QueueHandle,
};
use wayland_protocols::wp::viewporter::client::{
    wp_viewport::WpViewport, wp_viewporter::WpViewporter,
};
use yaor_assets::AppEntry;
use yaor_overlay::{surface_for, Overlay};
use yaor_ui::{CpuPainter, Rect, Theme, Translated};

use ui::{Outcome, Spotlight};

const PROG: &str = "yaor-spotlight";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const BTN_LEFT: u32 = 0x110;

static GLASS: yaor_ui::GlassState = yaor_ui::GlassState::new(yaor_assets::wallpaper_argb);

fn uptime() -> f64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY : clock_gettime écrit dans `ts`, valide.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as f64 + ts.tv_nsec as f64 / 1e9
}

struct App {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    compositor: CompositorState,
    layer_shell: LayerShell,
    overlay: Option<Overlay>,
    spotlight: Spotlight,
    theme: Theme,
    style: ui::SpotStyle,
    /// Libellé du profil (journal, au configure).
    profile_label: &'static str,
    /// Racine de la recherche de fichiers (palier 2) : le dossier
    /// personnel ; bornes dans `ui::search_files`.
    home: std::path::PathBuf,
    /// Rôles `[clients]` des actions (défauts compilés) : `files` ouvre
    /// un dossier, `terminal` l'ouvre « ici » (Mod+T, planche).
    files_role: String,
    terminal_role: String,
    /// Modificateurs suivis (update_modifiers) : Mod+T = « Ouvrir un
    /// terminal ici » (la planche dit « ⌘T » ; Mod = Super, comme le
    /// bureau YAOR).
    mods: Modifiers,
    seat_object: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    exit: bool,
}

impl App {
    fn draw(&mut self) {
        let Some(ov) = self.overlay.as_mut() else {
            return;
        };
        let surf = ov.surf();
        if surf.w <= 0 || surf.h <= 0 {
            return;
        }
        let (sw, sh) = ov.screen();
        let kit = GLASS.kit();
        let (spotlight, theme) = (&self.spotlight, &self.theme);
        ov.draw_card(|canvas, w, h| {
            let mut cpu =
                CpuPainter::new_premul(canvas, w, h).with_glass(kit.as_deref(), (surf.x, surf.y));
            let mut p = Translated::new(&mut cpu, -surf.x, -surf.y);
            spotlight.paint_with(&mut p, theme, self.style, sw, sh);
        });
    }

    /// Exécute l'issue du modèle puis ferme. `Exec` arrive sans field
    /// codes (yaor-assets) : programme + arguments, lancés avec
    /// l'environnement hérité (WAYLAND_DISPLAY, XDG_RUNTIME_DIR posés par
    /// le compositor au lancement de Spotlight).
    fn run(&mut self, conn: &Connection, o: Outcome) {
        match o {
            Outcome::Close => self.exit = true,
            Outcome::Launch(app) => {
                launch(&app);
                // Fermé APRÈS le lancement : la carte a le clavier
                // EXCLUSIF (open_card) — sans fermeture, l'application
                // qui vient d'être lancée serait captive (revue
                // 16/12/2026 HIGH-1, régression palier 2).
                let _ = conn.flush();
                self.exit = true;
            }
            Outcome::OpenFolder(dir) => {
                // Ouvrir dans l'explorateur YAOR (rôle `files`) ; chaîne
                // vide = rôle désactivé, rien ne se simule.
                if self.files_role.is_empty() {
                    eprintln!(
                        "{PROG}: [{:.3}] rôle files désactivé — dossier non ouvert",
                        uptime()
                    );
                } else {
                    match Command::new(&self.files_role).arg(&dir).spawn() {
                        Ok(_) => eprintln!(
                            "{PROG}: [{:.3}] ouverture : {} {}",
                            uptime(),
                            self.files_role,
                            dir.display()
                        ),
                        Err(e) => eprintln!(
                            "{PROG}: [{:.3}] ouverture impossible ({} {}) : {e}",
                            uptime(),
                            self.files_role,
                            dir.display()
                        ),
                    }
                }
                let _ = conn.flush();
                self.exit = true;
            }
            Outcome::Terminal(dir) => {
                // « Ouvrir un terminal ici » (planche) : le rôle `terminal`
                // démarré DANS le dossier.
                if self.terminal_role.is_empty() {
                    eprintln!(
                        "{PROG}: [{:.3}] rôle terminal désactivé — rien à ouvrir",
                        uptime()
                    );
                } else {
                    match Command::new(&self.terminal_role).current_dir(&dir).spawn() {
                        Ok(_) => eprintln!(
                            "{PROG}: [{:.3}] terminal ici : {} dans {}",
                            uptime(),
                            self.terminal_role,
                            dir.display()
                        ),
                        Err(e) => eprintln!(
                            "{PROG}: [{:.3}] terminal impossible ({} {}) : {e}",
                            uptime(),
                            self.terminal_role,
                            dir.display()
                        ),
                    }
                }
                let _ = conn.flush();
                self.exit = true;
            }
        }
    }

    /// Recalcule les résultats fichiers après un changement de requête
    /// (palier 2) : bornes dans `ui::search_files`, requête vide = rien.
    /// Latence bornée (20 000 visites max) mais SYNCHRONE à la frappe :
    /// sur un très gros $HOME, quelques dizaines de ms de gel possibles
    /// (revue 16/12/2026 MEDIUM-7 — consigné ; un index async est le
    /// palier suivant le cas échéant).
    fn refresh_files(&mut self) {
        self.spotlight.files = ui::search_files(&self.home, &self.spotlight.query);
        self.spotlight.selected = self
            .spotlight
            .selected
            .min(self.spotlight.results().len().saturating_sub(1));
    }
}

/// Programme + arguments d'une entrée du catalogue (field codes déjà
/// retirés par yaor-assets).
fn launch(app: &AppEntry) {
    let mut parts = app.exec.split_whitespace();
    let Some(prog) = parts.next() else {
        eprintln!(
            "{PROG}: [{:.3}] lancement impossible : Exec vide ({})",
            uptime(),
            app.id
        );
        return;
    };
    let args: Vec<&str> = parts.collect();
    match Command::new(prog).args(&args).spawn() {
        Ok(_) => eprintln!(
            "{PROG}: [{:.3}] lancement : {prog} {}",
            uptime(),
            args.join(" ")
        ),
        Err(e) => eprintln!(
            "{PROG}: [{:.3}] lancement impossible ({prog}) : {e}",
            uptime()
        ),
    }
}

// --------------------------------------------------------------------- sctk

impl CompositorHandler for App {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: i32,
    ) {
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        let Some(ov) = self.overlay.as_mut() else {
            return;
        };
        if ov.is_catcher(layer.wl_surface()) {
            let size = (configure.new_size.0 as i32, configure.new_size.1 as i32);
            if size.0 <= 0 || size.1 <= 0 {
                return;
            }
            GLASS.set_screen(size.0, size.1);
            if ov.on_catcher_configure(size, &self.shm) {
                // Première configuration du bouchon : la carte naît (carte
                // Spotlight centrée + marge d'ombre yaor-overlay).
                let (card, _, _, _) = self.spotlight.layout_with(self.style, size.0, size.1);
                let surf = surface_for(card, size);
                ov.open_card(
                    qh,
                    &self.compositor,
                    &self.layer_shell,
                    &self.shm,
                    surf,
                    PROG,
                );
                let local = Rect {
                    x: card.x - surf.x,
                    y: card.y - surf.y,
                    w: card.w,
                    h: card.h,
                };
                ov.set_input_rects(&self.compositor, &[local]);
                eprintln!(
                    "{PROG}: [{:.3}] configuré {}x{} (carte {}x{}, {} applications, profil : {}, verre : {})",
                    uptime(),
                    size.0,
                    size.1,
                    surf.w,
                    surf.h,
                    self.spotlight.apps.len(),
                    self.profile_label,
                    if GLASS.kit().is_some() {
                        "actif"
                    } else {
                        "plat"
                    }
                );
            }
        } else if ov.is_card(layer.wl_surface()) {
            self.draw();
        }
    }
}

impl PointerHandler for App {
    fn pointer_frame(
        &mut self,
        conn: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for ev in events {
            let Some(ov) = self.overlay.as_ref() else {
                return;
            };
            if ov.is_catcher(&ev.surface) {
                // Clic dehors : fermer (le Spotlight ne bloque pas éternellement).
                if let PointerEventKind::Press { button, .. } = ev.kind {
                    if button == BTN_LEFT {
                        self.exit = true;
                    }
                }
                continue;
            }
            if !ov.is_card(&ev.surface) {
                continue;
            }
            let s = ov.surf();
            let (sw, sh) = ov.screen();
            let (x, y) = (ev.position.0 as i32 + s.x, ev.position.1 as i32 + s.y);
            match ev.kind {
                PointerEventKind::Motion { .. } => {
                    if let Ok(i) = self.spotlight.hit_with(self.style, sw, sh, x, y) {
                        if i != self.spotlight.selected {
                            self.spotlight.selected = i;
                            self.draw();
                        }
                    }
                }
                PointerEventKind::Press { button, .. } if button == BTN_LEFT => {
                    if let Ok(i) = self.spotlight.hit_with(self.style, sw, sh, x, y) {
                        self.spotlight.selected = i;
                        // Clic = la sélection : app lancée, dossier ouvert.
                        let o = self.spotlight.commit();
                        self.run(conn, o);
                    }
                }
                _ => {}
            }
        }
    }
}

impl KeyboardHandler for App {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
    }
    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
    ) {
    }

    fn press_key(
        &mut self,
        conn: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        match event.keysym {
            Keysym::Escape => {
                self.exit = true;
                return;
            }
            Keysym::Return | Keysym::KP_Enter => {
                let o = self.spotlight.commit();
                self.run(conn, o);
                return;
            }
            // « Ouvrir un terminal ici » (planche « ⌘T ») : Mod+T sur un
            // dossier sélectionné ; sur le reste, rien (pas de simulation).
            // MINUSCULE d'abord : sans Shift, la touche T délivre le
            // keysym `t` (leçon t-diag-key2 du compositor, revue
            // 16/12/2026 HIGH-2 — `T` seul ne se déclenchait jamais).
            Keysym::t | Keysym::T if self.mods.logo => {
                if let Some(dir) = self.spotlight.terminal_here() {
                    self.run(conn, Outcome::Terminal(dir));
                }
                return;
            }
            Keysym::Down | Keysym::Tab => {
                self.spotlight.next();
            }
            Keysym::Up | Keysym::ISO_Left_Tab => {
                self.spotlight.prev();
            }
            Keysym::BackSpace => {
                self.spotlight.backspace();
                self.refresh_files();
            }
            _ => {
                // Caractères imputés : la requête (recherche live apps +
                // fichiers, palier 2).
                let mut typed = false;
                if let Some(text) = &event.utf8 {
                    for c in text.chars() {
                        if !c.is_control() {
                            self.spotlight.type_char(c);
                            typed = true;
                        }
                    }
                }
                if !typed {
                    return;
                }
                self.refresh_files();
            }
        }
        self.draw();
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        mods: Modifiers,
        _: u32,
    ) {
        self.mods = mods;
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: wl_seat::WlSeat) {
        if self.seat_object.is_none() {
            self.seat_object = Some(seat);
        }
    }
    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        cap: Capability,
    ) {
        if cap == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
        }
        if cap == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = self.seat_state.get_keyboard(qh, &seat, None).ok();
        }
    }
    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        cap: Capability,
    ) {
        if cap == Capability::Pointer {
            if let Some(p) = self.pointer.take() {
                p.release();
            }
        }
        if cap == Capability::Keyboard {
            if let Some(k) = self.keyboard.take() {
                k.release();
            }
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

delegate_compositor!(App);
delegate_output!(App);
delegate_shm!(App);
delegate_seat!(App);
delegate_pointer!(App);
delegate_keyboard!(App);
delegate_layer!(App);
delegate_registry!(App);
delegate_noop!(App: WpViewporter);
delegate_noop!(App: WpViewport);

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

fn main() -> std::process::ExitCode {
    eprintln!("{PROG}: [{:.3}] démarre {VERSION}", uptime());
    if let Some(arg) = std::env::args().nth(1) {
        match arg.as_str() {
            "--version" => {
                eprintln!("{PROG} {VERSION}");
                return std::process::ExitCode::SUCCESS;
            }
            "--help" => {
                eprintln!("{PROG}: lanceur d'applications YAOR (recherche + lancement)");
                return std::process::ExitCode::SUCCESS;
            }
            _ => eprintln!("{PROG}: argument ignoré : {arg}"),
        }
    }
    let Some(_guard) = yaor_sys::single_instance(&yaor_sys::runtime_dir(), "spotlight") else {
        eprintln!("{PROG}: déjà lancé — rien à faire");
        return std::process::ExitCode::SUCCESS;
    };
    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{PROG}: connexion wayland impossible : {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let (globals, mut event_queue) = registry_queue_init(&conn).expect("registry");
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).expect("wl_compositor");
    let shm = Shm::bind(&globals, &qh).expect("wl_shm");
    let layer_shell = LayerShell::bind(&globals, &qh).expect("zwlr_layer_shell_v1");
    let (cfg, _) = yaor_config::DesktopConfig::load();
    GLASS.configure(
        &cfg.theme,
        &cfg.wallpaper.path,
        cfg.wallpaper.fit == yaor_config::ImageFit::Cover,
    );

    let apps = yaor_assets::applications();
    eprintln!(
        "{PROG}: [{:.3}] {} applications au catalogue",
        uptime(),
        apps.len()
    );
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    if home.as_os_str().is_empty() {
        eprintln!(
            "{PROG}: [{:.3}] HOME absent — recherche de fichiers désactivée",
            uptime()
        );
    }

    let mut app = App {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        compositor,
        layer_shell,
        overlay: None,
        spotlight: Spotlight::new(apps),
        theme: Theme::from_config(&cfg.theme),
        style: ui::SpotStyle::for_profile(cfg.profile.name),
        profile_label: cfg.profile.name.map(|p| p.as_str()).unwrap_or("aucun"),
        home,
        files_role: cfg.clients.for_profile(cfg.profile.name).files.clone(),
        terminal_role: cfg.clients.for_profile(cfg.profile.name).terminal.clone(),
        mods: Modifiers::default(),
        seat_object: None,
        pointer: None,
        keyboard: None,
        exit: false,
    };

    // Bouchon plein écran (tampon 1×1 étiré, ADR-029) ; voile nul (le
    // Spotlight n'assombrit pas l'écran — carte seule, planche 05).
    let viewporter = globals.bind::<WpViewporter, App, ()>(&qh, 1..=1, ()).ok();
    app.overlay = Some(Overlay::new(
        &qh,
        &app.compositor,
        &app.layer_shell,
        &app.shm,
        viewporter.as_ref(),
        "yaor-spotlight-catcher",
        0,
    ));
    eprintln!(
        "{PROG}: [{:.3}] viewporter : {}",
        uptime(),
        if viewporter.is_some() {
            "oui"
        } else {
            "non (repli)"
        }
    );

    let _ = conn.flush();
    while !app.exit {
        if event_queue.blocking_dispatch(&mut app).is_err() {
            break;
        }
        let _ = conn.flush();
    }
    let _ = conn.flush();
    eprintln!("{PROG}: [{:.3}] arrêt", uptime());
    std::process::ExitCode::SUCCESS
}
