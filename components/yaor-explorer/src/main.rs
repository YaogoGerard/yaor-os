// yaor-explorer — explorateur de fichiers natif du bureau YAOR
// (ADR-034, maquette `classique/06` : « L'explorateur YAOR applique le
// même principe sur tous les modes de vue »).
//
// Client xdg-shell régulier (fenêtre décorée par le SSD du compositor),
// rendu wl_shm au rastérisateur yaor-ui — même pile légère que
// yaor-settings / yaor-panel (aucun kit GTK/Qt ; contrainte RAM de
// l'ADR-031 préservée). app_id « yaor-files » : les mappages existants
// du panel (libellé « Fichiers », icône dossier) s'appliquent tels quels.
//
// Palier 1 (ADR-034, décision 4) : navigation réelle (historique, fil
// d'Ariane, volet de navigation), liste détaillée NOM / MODIFIÉ LE /
// TAILLE (dossiers d'abord, tailles à chiffres tabulaires), sélection,
// tri, recherche, aperçu. Les vues icônes/compacte, onglets, menu
// contextuel et les opérations d'édition (Nouveau, couper/copier/coller/
// renommer/supprimer, Partager) suivent dans les paliers suivants —
// règle YAOR : une fonction indisponible est MASQUÉE, jamais simulée.
//
// Clavier : ↑/↓ sélection, Entrée ouvre, ←/→ déplie/replie l'arbre
// (vue arborescence — planche tiling/06), Retour efface un caractère du
// filtre (sinon dossier parent), Échap ferme le menu / vide le filtre /
// désélectionne, les caractères imputés filtrent (comportement Finder).
// Molette : défilement par rangées.
//
// Journal : stderr préfixé « yaor-explorer: » (jetons QA courts).
// Connexion : WAYLAND_DISPLAY sous XDG_RUNTIME_DIR (socket du
// compositor). Modèle : yaor-settings (sctk 0.19, MIT © Smithay).

mod ui;

use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::time::Instant;

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_keyboard, delegate_output, delegate_pointer, delegate_registry,
    delegate_seat, delegate_shm, delegate_xdg_shell, delegate_xdg_window,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers},
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
        Capability, SeatHandler, SeatState,
    },
    shell::{
        xdg::{
            window::{Window, WindowConfigure, WindowDecorations, WindowHandler},
            XdgShell,
        },
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
};
use wayland_client::{
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
    Connection, QueueHandle,
};
use yaor_config::Profile;
use yaor_ui::Theme;

const PROG: &str = "yaor-explorer";
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// app_id : le panel mappe déjà « yaor-files » (libellé « Fichiers »,
/// icône dossier) — aucune modification du shell requise.
const APP_ID: &str = "yaor-files";

/// Double-clic : deux pressions sur la même rangée en deçà de ce délai
/// ouvrent le dossier.
const DBLCLICK_MS: u128 = 300;

/// Bouton gauche (code brut — même convention que yaor-settings).
const BTN_LEFT: u32 = 0x110;
/// Bouton droit — menu contextuel (planche 06).
const BTN_RIGHT: u32 = 0x111;

struct App {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    #[allow(dead_code)]
    compositor: CompositorState,
    #[allow(dead_code)]
    xdg: XdgShell,
    exit: bool,
    first_configure: bool,
    pool: SlotPool,
    width: u32,
    height: u32,
    window: Window,
    pointer: Option<wl_pointer::WlPointer>,
    #[allow(dead_code)]
    keyboard: Option<wl_keyboard::WlKeyboard>,
    model: ui::Model,
    /// Dernier press (rangée, instant) — détection du double-clic.
    last_press: Option<(usize, Instant)>,
}

impl App {
    fn draw(&mut self) {
        let (w, h) = (self.width as i32, self.height as i32);
        if w <= 0 || h <= 0 {
            return;
        }
        let need = (w * h * 4) as usize;
        if self.pool.len() < need {
            let _ = self.pool.resize(need);
        }
        let (buffer, canvas) = self
            .pool
            .create_buffer(w, h, w * 4, wl_shm::Format::Argb8888)
            .expect("création du tampon de l'explorateur");
        self.model.draw(canvas, w, h);
        self.window.wl_surface().damage_buffer(0, 0, w, h);
        buffer
            .attach_to(self.window.wl_surface())
            .expect("attach du tampon de l'explorateur");
        self.window.commit();
    }

    /// Titre de la fenêtre = nom du dossier courant (Finder-like).
    fn sync_title(&mut self) {
        self.window.set_title(&self.model.title());
    }

    /// Recharge le thème depuis le fichier (SIGHUP relayé par le
    /// compositor, comme panel/dock/réglages).
    fn reload(&mut self) {
        let (cfg, _) = yaor_config::DesktopConfig::load();
        // Classique : palette Windows 11 neutre (accent bleu clair).
        self.model.theme = if matches!(cfg.profile.name, Some(Profile::Classic)) {
            Theme::WIN11
        } else {
            Theme::from_config(&cfg.theme)
        };
        if self.model.profile != cfg.profile.name {
            self.model.set_profile(cfg.profile.name);
            eprintln!(
                "{PROG}: [{:.3}] profil : {}",
                uptime(),
                cfg.profile.name.map(|p| p.as_str()).unwrap_or("aucun")
            );
        }
    }

    fn navigate_log(&mut self) {
        // La détection de double-clic ne survit PAS à la navigation :
        // sinon un clic sur le même index < 300 ms après un
        // double-clic ayant navigué ouvrait immédiatement (revue
        // 16/12/2026 LOW-10).
        self.last_press = None;
        eprintln!(
            "{PROG}: [{:.3}] navigation : {}",
            uptime(),
            self.model.path.display()
        );
    }

    fn on_press(&mut self, x: i32, y: i32) {
        let w = self.width as i32;
        let h = self.height as i32;
        let hit = self.model.hit(w, x, y);
        // Menu ouvert : un item applique, ailleurs clôt — le clic est
        // consommé (le menu ne bloque jamais la page sans issue).
        if self.model.menu.is_some() {
            if let ui::Hit::MenuItem(item) = hit {
                self.apply_menu_item(item);
            }
            self.model.menu = None;
            self.draw();
            return;
        }
        // Dialogue modal : seuls ses boutons répondent (voile : le reste
        // de la fenêtre est inerte tant qu'il est ouvert).
        if self.model.dialog.is_some() {
            if let ui::Hit::DialogBtn(action) = hit {
                match action {
                    ui::DialogAction::Cancel | ui::DialogAction::Close => self.model.dlg_cancel(),
                    ui::DialogAction::Go => self.model.dlg_go(),
                }
                self.after_dialog();
            }
            self.draw();
            return;
        }
        match hit {
            ui::Hit::Row(i) => {
                // Double-clic (< 300 ms, même rangée) : ouvre le dossier.
                let now = Instant::now();
                let dbl = self
                    .last_press
                    .map(|(pi, t)| pi == i && t.elapsed().as_millis() < DBLCLICK_MS)
                    .unwrap_or(false);
                self.last_press = Some((i, now));
                self.model.select(Some(i));
                if dbl {
                    self.model.open_selected();
                    self.sync_title();
                    self.navigate_log();
                }
            }
            ui::Hit::Crumb(i) => {
                if let Some((_, path)) = self.model.crumbs().get(i) {
                    self.model.navigate(path.clone());
                    self.sync_title();
                    self.navigate_log();
                }
            }
            ui::Hit::Side(i) => {
                if let Some(item) = self.model.side_items().get(i) {
                    let path = item.path.clone();
                    self.model.navigate(path);
                    self.sync_title();
                    self.navigate_log();
                }
            }
            ui::Hit::Back => {
                self.model.back();
                self.sync_title();
                self.navigate_log();
            }
            ui::Hit::Fwd => {
                self.model.fwd();
                self.sync_title();
                self.navigate_log();
            }
            ui::Hit::Up => {
                self.model.up();
                self.sync_title();
                self.navigate_log();
            }
            ui::Hit::Search => {
                // La saisie va au filtre dès qu'une lettre est tapée —
                // pas de gestion de focus explicite (comportement Finder).
            }
            ui::Hit::NewBtn => {
                let l = self.model.layout(w, h);
                self.model.open_menu(
                    ui::MenuKind::New,
                    l.new_btn.x,
                    l.new_btn.y + l.new_btn.h + 4,
                );
            }
            ui::Hit::CutBtn => {
                self.model.clip_cut();
                self.after_operation();
            }
            ui::Hit::CopyBtn => {
                self.model.clip_copy();
                self.after_operation();
            }
            ui::Hit::PasteBtn => {
                self.model.clip_paste();
                self.after_operation();
            }
            ui::Hit::Tab(i) => {
                self.model.switch_tab(i);
                self.sync_title();
                eprintln!(
                    "{PROG}: [{:.3}] onglet : {} ({})",
                    uptime(),
                    self.model.tab_name(i),
                    i
                );
            }
            ui::Hit::TabClose(i) => {
                self.model.close_tab(i);
                self.sync_title();
                eprintln!(
                    "{PROG}: [{:.3}] onglet fermé : {i} ({} restant(s))",
                    uptime(),
                    self.model.tab_count()
                );
            }
            ui::Hit::NewTab => {
                self.model.new_tab();
                self.sync_title();
                eprintln!(
                    "{PROG}: [{:.3}] nouvel onglet ({} au total)",
                    uptime(),
                    self.model.tab_count()
                );
            }
            ui::Hit::SortBtn => {
                let l = self.model.layout(w, h);
                self.model.open_menu(
                    ui::MenuKind::Sort,
                    l.sort_btn.x + l.sort_btn.w - 180,
                    l.sort_btn.y + l.sort_btn.h + 4,
                );
            }
            ui::Hit::ViewBtn => {
                let l = self.model.layout(w, h);
                self.model.open_menu(
                    ui::MenuKind::View,
                    l.view_btn.x + l.view_btn.w - 180,
                    l.view_btn.y + l.view_btn.h + 4,
                );
            }
            ui::Hit::Open => {
                self.model.open_selected();
                self.sync_title();
                self.navigate_log();
            }
            ui::Hit::MenuItem(_) | ui::Hit::DialogBtn(_) | ui::Hit::None => {}
        }
        self.draw();
    }

    /// Clic droit : menu contextuel sur la rangée visée (planche 06).
    fn on_right_press(&mut self, x: i32, y: i32) {
        self.model.context_menu_at(x, y);
        self.draw();
    }

    fn apply_menu_item(&mut self, item: ui::MenuItem) {
        match item {
            ui::MenuItem::Sort(action) => {
                self.model.apply_sort(action);
                eprintln!("{PROG}: [{:.3}] tri : {:?}", uptime(), action);
            }
            ui::MenuItem::Ctx(action) => match action {
                ui::CtxAction::Open => {
                    self.model.open_selected();
                    self.sync_title();
                    self.navigate_log();
                }
                ui::CtxAction::Rename => self.model.open_rename(),
                ui::CtxAction::Copy => {
                    self.model.clip_copy();
                    self.after_operation();
                }
                ui::CtxAction::Paste => {
                    self.model.clip_paste();
                    self.after_operation();
                }
                ui::CtxAction::Properties => self.model.open_properties(),
                ui::CtxAction::Delete => self.model.open_delete(),
            },
            ui::MenuItem::New(kind) => self.model.open_new(kind),
            ui::MenuItem::View(view) => {
                self.model.set_view(view);
                eprintln!("{PROG}: [{:.3}] vue : {:?}", uptime(), view);
            }
        }
    }

    /// Après un dialogue : le message d'opération est journalisé (jeton
    /// QA) et le titre resynchronisé.
    fn after_dialog(&mut self) {
        if let Some(n) = self.model.notice.clone() {
            eprintln!("{PROG}: [{:.3}] opération : {n}", uptime());
        }
        self.sync_title();
    }

    /// Après une opération au presse-papiers : le message est journalisé
    /// (jeton QA) — pas de changement de titre.
    fn after_operation(&mut self) {
        if let Some(n) = self.model.notice.clone() {
            eprintln!("{PROG}: [{:.3}] presse-papiers : {n}", uptime());
        }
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

impl PointerHandler for App {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            // Les événements des autres surfaces (SSD) ne nous concernent pas.
            if &event.surface != self.window.wl_surface() {
                continue;
            }
            let (x, y) = (event.position.0 as i32, event.position.1 as i32);
            match event.kind {
                PointerEventKind::Press { button, .. } if button == BTN_LEFT => {
                    self.on_press(x, y);
                }
                PointerEventKind::Press { button, .. } if button == BTN_RIGHT => {
                    self.on_right_press(x, y);
                }
                PointerEventKind::Motion { .. } => {
                    // Pas de survol au palier 1 (sélection seulement).
                }
                PointerEventKind::Axis { vertical, .. } => {
                    // Défilement : un cran = une rangée (une entrée en
                    // liste/compacte, une ligne de tuiles en icônes) ; pas
                    // discret, sinon signe du pas absolu (sources continues).
                    let rows = if vertical.discrete != 0 {
                        vertical.discrete
                    } else {
                        vertical.absolute.signum() as i32
                    };
                    if rows != 0 {
                        let w = self.width as i32;
                        let vis = self.model.visible_count(w, self.height as i32);
                        let step = self.model.scroll_step(w);
                        self.model.scroll_by(rows * step, vis);
                        self.draw();
                    }
                }
                _ => {}
            }
        }
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
        }
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = self.seat_state.get_keyboard(qh, &seat, None).ok();
        }
    }
    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer {
            if let Some(p) = self.pointer.take() {
                p.release();
            }
        }
        if capability == Capability::Keyboard {
            if let Some(k) = self.keyboard.take() {
                k.release();
            }
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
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
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        // Dialogue modal : saisie de texte + validation — rien d'autre ne
        // répond tant qu'il est ouvert.
        if self.model.dialog.is_some() {
            match event.keysym {
                Keysym::Escape => self.model.dlg_cancel(),
                Keysym::Return | Keysym::KP_Enter => self.model.dlg_validate(),
                Keysym::BackSpace => self.model.dlg_backspace(),
                Keysym::Left => self.model.dlg_left(),
                Keysym::Right => self.model.dlg_right(),
                _ => {
                    if let Some(text) = &event.utf8 {
                        for c in text.chars().filter(|c| !c.is_control()) {
                            self.model.dlg_insert(c);
                        }
                    }
                }
            }
            self.after_dialog();
            self.draw();
            return;
        }
        // Menu ouvert : Échap clôt (pas de navigation clavier au palier 2).
        if self.model.menu.is_some() {
            if event.keysym == Keysym::Escape {
                self.model.menu = None;
            }
            self.draw();
            return;
        }
        let w = self.width as i32;
        let h = self.height as i32;
        let vis = self.model.visible_count(w, h);
        match event.keysym {
            Keysym::Up => self.model.move_sel(-1, vis),
            Keysym::Down => self.model.move_sel(1, vis),
            // Arborescence (vue tiling/06) : déplie/descend, replie/remonte
            // — no-op dans les autres vues. `vis` : la sélection reste
            // dans la fenêtre visible (revue 16/12/2026 MEDIUM-6).
            Keysym::Right => self.model.tree_right(vis),
            Keysym::Left => self.model.tree_left(vis),
            Keysym::Return | Keysym::KP_Enter => {
                self.model.open_selected();
                self.sync_title();
                self.navigate_log();
            }
            Keysym::BackSpace => self.model.backspace(),
            // Supprimer : confirmation destructive (dialogue), jamais
            // immédiat.
            Keysym::Delete => self.model.open_delete(),
            // Maj+F10 : menu contextuel sur la sélection.
            Keysym::F10 if self.model.shift => self.model.context_menu_selected(w, h),
            Keysym::Escape => {
                if !self.model.filter.is_empty() {
                    self.model.clear_filter();
                } else {
                    self.model.select(None);
                }
            }
            _ => {
                // Caractères imputés : le filtre de recherche (Finder).
                if let Some(text) = &event.utf8 {
                    let mut typed = false;
                    for c in text.chars() {
                        if !c.is_control() {
                            self.model.type_char(c);
                            typed = true;
                        }
                    }
                    if typed {
                        eprintln!(
                            "{PROG}: [{:.3}] recherche : « {} »",
                            uptime(),
                            self.model.filter
                        );
                    }
                }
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
        m: Modifiers,
        _: u32,
    ) {
        // Maj : menu contextuel clavier (Maj+F10).
        self.model.shift = m.shift;
    }
}

impl WindowHandler for App {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &Window,
        configure: WindowConfigure,
        _: u32,
    ) {
        if let Some(w) = configure.new_size.0 {
            self.width = w.get().max(ui::MIN_W as u32);
        }
        if let Some(h) = configure.new_size.1 {
            self.height = h.get().max(ui::MIN_H as u32);
        }
        if self.first_configure {
            self.first_configure = false;
            eprintln!(
                "{PROG}: [{:.3}] configure {}x{} (app_id={APP_ID})",
                uptime(),
                self.width,
                self.height
            );
        }
        self.sync_title();
        self.draw();
    }
}

delegate_compositor!(App);
delegate_output!(App);
delegate_shm!(App);
delegate_seat!(App);
delegate_pointer!(App);
delegate_keyboard!(App);
delegate_xdg_shell!(App);
delegate_xdg_window!(App);
delegate_registry!(App);

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

fn uptime() -> f64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY : clock_gettime écrit dans `ts`, valide.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as f64 + ts.tv_nsec as f64 / 1e9
}

fn main() -> std::process::ExitCode {
    eprintln!("{PROG}: [{:.3}] démarre {VERSION}", uptime());
    // Argument optionnel : un dossier à ouvrir (le panel lance
    // `yaor-explorer <chemin>` pour « ouvrir un chemin » / les récents).
    let mut start: Option<PathBuf> = None;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--version" => {
                eprintln!("{PROG} {VERSION}");
                return std::process::ExitCode::SUCCESS;
            }
            "--help" => {
                eprintln!("{PROG}: explorateur de fichiers YAOR [dossier]");
                return std::process::ExitCode::SUCCESS;
            }
            other => {
                let p = PathBuf::from(other);
                if p.is_dir() {
                    start = Some(p);
                } else {
                    eprintln!("{PROG}: argument ignoré (dossier absent) : {other}");
                }
            }
        }
    }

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
    let xdg = XdgShell::bind(&globals, &qh).expect("xdg_shell");
    let pool = SlotPool::new((ui::PREF_W * ui::PREF_H * 4) as usize, &shm).expect("pool");

    let surface = compositor.create_surface(&qh);
    let window = xdg.create_window(surface, WindowDecorations::RequestServer, &qh);
    window.set_app_id(APP_ID);
    window.set_title("Explorateur");
    window.set_min_size(Some((ui::MIN_W as u32, ui::MIN_H as u32)));
    window.commit();

    let (cfg, _) = yaor_config::DesktopConfig::load();
    let start = start.unwrap_or_else(|| {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/root"))
    });
    let initial_theme = if matches!(cfg.profile.name, Some(Profile::Classic)) {
        Theme::WIN11
    } else {
        Theme::from_config(&cfg.theme)
    };
    let mut model = ui::Model::new(initial_theme, start);
    model.set_profile(cfg.profile.name);

    let mut app = App {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        compositor,
        xdg,
        exit: false,
        first_configure: true,
        pool,
        width: ui::PREF_W as u32,
        height: ui::PREF_H as u32,
        window,
        pointer: None,
        keyboard: None,
        model,
        last_press: None,
    };
    app.sync_title();

    // SIGHUP (relayé par le compositor) : la fenêtre se restyle comme le
    // panel, le dock et les réglages.
    let hup_tube = yaor_config::hup::install();
    let _ = conn.flush();
    while !app.exit {
        if let Some(tube) = hup_tube {
            let wl_fd = conn.backend().poll_fd().as_raw_fd();
            if yaor_config::hup::wait(wl_fd, tube) {
                app.reload();
                app.draw();
                let _ = conn.flush();
            }
        }
        if event_queue.blocking_dispatch(&mut app).is_err() {
            break;
        }
        let _ = conn.flush();
    }
    eprintln!("{PROG}: [{:.3}] arrêt", uptime());
    std::process::ExitCode::SUCCESS
}
