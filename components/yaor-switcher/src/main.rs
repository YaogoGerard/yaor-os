// yaor-switcher — sélecteur de fenêtres du bureau YAOR (v0.7).
//
//   yaor-switcher --alttab     bande horizontale (--alttab-prev : sens inverse) ; la sélection est VALIDÉE
//                              au relâchement d'Alt, Tab / Maj+Tab / flèches
//                              naviguent, Échap annule ;
//   yaor-switcher --overview   grille de toutes les fenêtres ; flèches,
//                              Entrée ou clic activent, Échap ferme.
//
// Bouchon plein écran à tampon de 1×1 pixel (voile compris en vue
// d'ensemble) + carte au plus juste (yaor-overlay), clavier EXCLUSIF. La liste des
// fenêtres et leur activation passent par wlr-foreign-toplevel, exactement
// comme le dock et la taskbar. Pas de miniatures réelles (aucun protocole de
// capture) : tuile d'application + titre. Une seule instance à la fois (un
// double Alt+Tab rapide ne doit pas empiler deux calques).
//
// Journal (jetons QA) : « yaor-switcher: [t] activation : <titre> ».

mod ui;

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
        wlr_layer::{
            LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
        WaylandSurface,
    },
    shm::{Shm, ShmHandler},
};
use wayland_client::{
    delegate_noop,
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface},
    Connection, Dispatch, QueueHandle,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter};
use yaor_overlay::{surface_for, Overlay};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{Event as ToplevelEvent, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{Event as ManagerEvent, ZwlrForeignToplevelManagerV1},
};
use yaor_ui::{CpuPainter, Rect, Theme, Translated};

use ui::{Item, Mode, Outcome, Switcher};

const PROG: &str = "yaor-switcher";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const BTN_LEFT: u32 = 0x110;

static GLASS: yaor_ui::GlassState = yaor_ui::GlassState::new(yaor_assets::wallpaper_argb);

fn uptime() -> f64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY : clock_gettime écrit dans `ts`, valide.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as f64 + ts.tv_nsec as f64 / 1e9
}

struct Entry {
    handle: ZwlrForeignToplevelHandleV1,
    title: String,
    app_id: String,
    activated: bool,
    minimized: bool,
}

struct App {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    compositor: CompositorState,
    layer_shell: LayerShell,
    overlay: Option<Overlay>,
    entries: Vec<Entry>,
    switcher: Switcher,
    mode: Mode,
    theme: Theme,
    seat_object: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    shift: bool,
    exit: bool,
}

impl App {
    fn items(&self) -> Vec<Item> {
        self.entries
            .iter()
            .map(|e| Item { title: e.title.clone(), app_id: e.app_id.clone(), activated: e.activated, minimized: e.minimized })
            .collect()
    }

    fn draw(&mut self) {
        let Some(ov) = self.overlay.as_mut() else { return };
        let surf = ov.surf();
        if surf.w <= 0 || surf.h <= 0 {
            return;
        }
        let (sw, sh) = ov.screen();
        let kit = GLASS.kit();
        let (switcher, theme) = (&self.switcher, &self.theme);
        ov.draw_card(|canvas, w, h| {
            let mut cpu = CpuPainter::new_premul(canvas, w, h).with_glass(kit.as_deref(), (surf.x, surf.y));
            let mut p = Translated::new(&mut cpu, -surf.x, -surf.y);
            switcher.paint(&mut p, theme, sw, sh);
        });
    }

    fn run(&mut self, conn: &Connection, o: Outcome) {
        match o {
            Outcome::Close => self.exit = true,
            Outcome::Activate(i) => {
                if let (Some(e), Some(seat)) = (self.entries.get(i), self.seat_object.clone()) {
                    if e.minimized {
                        e.handle.unset_minimized();
                    }
                    e.handle.activate(&seat);
                    eprintln!("{PROG}: [{:.3}] activation : {}", uptime(), e.title);
                }
                let _ = conn.flush();
                self.exit = true;
            }
        }
    }
}

// --------------------------------------------------------------------- sctk

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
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

    fn configure(&mut self, _: &Connection, qh: &QueueHandle<Self>, layer: &LayerSurface, configure: LayerSurfaceConfigure, _: u32) {
        let Some(ov) = self.overlay.as_mut() else { return };
        if ov.is_catcher(layer.wl_surface()) {
            let size = (configure.new_size.0 as i32, configure.new_size.1 as i32);
            if size.0 <= 0 || size.1 <= 0 {
                return;
            }
            GLASS.set_screen(size.0, size.1);
            if ov.on_catcher_configure(size, &self.shm) {
                let (panel, _) = self.switcher.layout(size.0, size.1);
                let surf = surface_for(panel, size);
                ov.open_card(qh, &self.compositor, &self.layer_shell, &self.shm, surf, "yaor-switcher");
                let local = Rect { x: panel.x - surf.x, y: panel.y - surf.y, w: panel.w, h: panel.h };
                ov.set_input_rects(&self.compositor, &[local]);
                eprintln!("{PROG}: [{:.3}] configuré {}x{} (carte {}x{}, {} fenêtres, verre : {})", uptime(), size.0, size.1, surf.w, surf.h, self.entries.len(), if GLASS.kit().is_some() { "actif" } else { "plat" });
            }
        } else if ov.is_card(layer.wl_surface()) {
            self.draw();
        }
    }
}

impl PointerHandler for App {
    fn pointer_frame(&mut self, conn: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for ev in events {
            let Some(ov) = self.overlay.as_ref() else { return };
            if ov.is_catcher(&ev.surface) {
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
                    if let Ok(i) = self.switcher.hit(sw, sh, x, y) {
                        if i != self.switcher.selected {
                            self.switcher.selected = i;
                            self.draw();
                        }
                    }
                }
                PointerEventKind::Press { button, .. } if button == BTN_LEFT => {
                    if let Ok(i) = self.switcher.hit(sw, sh, x, y) {
                        self.run(conn, Outcome::Activate(i));
                    }
                }
                _ => {}
            }
        }
    }
}

impl KeyboardHandler for App {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {}
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {}

    fn press_key(&mut self, conn: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        let cols = Switcher::grid_cols(self.overlay.as_ref().map(|o| o.screen().0).unwrap_or(1920));
        let overview = self.mode == Mode::Overview;
        match event.keysym {
            Keysym::Escape => {
                self.exit = true;
                return;
            }
            Keysym::Return | Keysym::KP_Enter => {
                let o = self.switcher.commit();
                self.run(conn, o);
                return;
            }
            Keysym::Tab => {
                if self.shift {
                    self.switcher.prev();
                } else {
                    self.switcher.next();
                }
            }
            Keysym::ISO_Left_Tab => self.switcher.prev(),
            Keysym::Right => {
                if overview {
                    self.switcher.move_grid(1, 0, cols)
                } else {
                    self.switcher.next()
                }
            }
            Keysym::Left => {
                if overview {
                    self.switcher.move_grid(-1, 0, cols)
                } else {
                    self.switcher.prev()
                }
            }
            Keysym::Down if overview => self.switcher.move_grid(0, 1, cols),
            Keysym::Up if overview => self.switcher.move_grid(0, -1, cols),
            _ => return,
        }
        self.draw();
    }

    fn release_key(&mut self, conn: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        if self.mode == Mode::AltTab && matches!(event.keysym, Keysym::Alt_L | Keysym::Alt_R) {
            let o = self.switcher.commit();
            self.run(conn, o);
        }
    }

    fn update_modifiers(&mut self, conn: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, m: Modifiers, _: u32) {
        self.shift = m.shift;
        // Alt+Tab : le relâchement d'Alt VALIDE la sélection. Si Alt était
        // déjà relâché quand le clavier nous est donné (frappe très rapide),
        // le premier état de modificateurs le dit aussi : on valide tout de suite.
        if self.mode == Mode::AltTab && !m.alt {
            let o = self.switcher.commit();
            self.run(conn, o);
        }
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
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
        }
        if cap == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = self.seat_state.get_keyboard(qh, &seat, None).ok();
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, cap: Capability) {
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

// ------------------------------------------------------- foreign-toplevel

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for App {
    // L'événement toplevel crée un objet (new_id) : `event_created_child`
    // est obligatoire (sinon panic au premier toplevel) — comme le dock.
    wayland_client::event_created_child!(App, ZwlrForeignToplevelManagerV1, [
        wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (
            ZwlrForeignToplevelHandleV1,
            ()
        ),
    ]);

    fn event(state: &mut Self, _: &ZwlrForeignToplevelManagerV1, event: ManagerEvent, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            ManagerEvent::Toplevel { toplevel } => state.entries.push(Entry {
                handle: toplevel,
                title: String::new(),
                app_id: String::new(),
                activated: false,
                minimized: false,
            }),
            ManagerEvent::Finished => state.entries.clear(),
            _ => {}
        }
    }
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for App {
    fn event(state: &mut Self, handle: &ZwlrForeignToplevelHandleV1, event: ToplevelEvent, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        // État : couples (état, valeur) u32 — minimized=1, activated=2.
        let decode = |bytes: &Vec<u8>| -> (bool, bool) {
            let (mut min, mut act) = (false, false);
            for chunk in bytes.chunks_exact(8) {
                match u32::from_ne_bytes(chunk[0..4].try_into().unwrap()) {
                    1 => min = true,
                    2 => act = true,
                    _ => {}
                }
            }
            (min, act)
        };
        let Some(e) = state.entries.iter_mut().find(|e| e.handle == *handle) else { return };
        match event {
            ToplevelEvent::Title { title } => e.title = title,
            ToplevelEvent::AppId { app_id } => e.app_id = app_id,
            ToplevelEvent::State { state: bytes } => {
                let (m, a) = decode(&bytes);
                e.minimized = m;
                e.activated = a;
            }
            ToplevelEvent::Closed => {
                state.entries.retain(|e| e.handle != *handle);
            }
            _ => {}
        }
    }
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
    let mut reverse = false;
    let mode = match std::env::args().nth(1).as_deref() {
        Some("--overview") => Mode::Overview,
        Some("--alttab") | None => Mode::AltTab,
        Some("--alttab-prev") => {
            reverse = true;
            Mode::AltTab
        }
        Some(x) => {
            eprintln!("{PROG}: usage : yaor-switcher --alttab | --overview (reçu : {x})");
            return std::process::ExitCode::from(2);
        }
    };
    let Some(_guard) = yaor_sys::single_instance(&yaor_sys::runtime_dir(), "switcher") else {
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
    GLASS.configure(&cfg.theme, &cfg.wallpaper.path, cfg.wallpaper.fit == yaor_config::ImageFit::Cover);

    let mut app = App {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        compositor,
        layer_shell,
        overlay: None,
        entries: Vec::new(),
        switcher: Switcher::new(mode, Vec::new()),
        mode,
        theme: Theme::from_config(&cfg.theme),
        seat_object: None,
        pointer: None,
        keyboard: None,
        shift: false,
        exit: false,
    };
    if let Err(e) = app.registry_state.bind_one::<ZwlrForeignToplevelManagerV1, App, ()>(&qh, 1..=1, ()) {
        eprintln!("{PROG}: foreign-toplevel indisponible : {e:?}");
        return std::process::ExitCode::FAILURE;
    }
    // Deux allers-retours : le premier livre les toplevels, le second leurs
    // propriétés (titre, app_id, état) — la liste est complète ensuite.
    for _ in 0..2 {
        if event_queue.roundtrip(&mut app).is_err() {
            return std::process::ExitCode::FAILURE;
        }
    }
    let items = app.items();
    eprintln!("{PROG}: [{:.3}] {} fenêtres, mode {:?}", uptime(), items.len(), mode);
    // Alt+Tab avec 0 ou 1 fenêtre : rien à choisir.
    if mode == Mode::AltTab && items.len() < 2 {
        return std::process::ExitCode::SUCCESS;
    }
    app.switcher = Switcher::new(mode, items);
    if reverse {
        // Alt+Maj+Tab : la fenêtre PRÉCÉDENTE (new() part de la suivante).
        app.switcher.prev();
        app.switcher.prev();
    }

    // Le bouchon naît ICI (la liste des fenêtres est connue) ; le voile de la
    // vue d'ensemble est sa teinte (1 pixel étiré, pas un tampon plein écran).
    let viewporter = globals.bind::<WpViewporter, App, ()>(&qh, 1..=1, ()).ok();
    let veil = app.switcher.veil();
    app.overlay = Some(Overlay::new(&qh, &app.compositor, &app.layer_shell, &app.shm, viewporter.as_ref(), "yaor-switcher-catcher", veil));
    eprintln!("{PROG}: [{:.3}] viewporter : {}", uptime(), if viewporter.is_some() { "oui" } else { "non (repli)" });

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
