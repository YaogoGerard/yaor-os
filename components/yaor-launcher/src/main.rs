// yaor-launcher — lanceur de recherche du bureau YAOR (v0.7, Super+Espace).
//
// Bouchon plein écran à tampon de 1×1 pixel + carte de verre au plus juste
// (yaor-overlay), clavier EXCLUSIF sur la carte (la frappe va au lanceur). Modèle, recherche, calculatrice et
// rendu sont dans `ui`, `search`, `calc`, `apps` (purs, testés) ; ce fichier ne
// relie que Wayland et lance les commandes.
//
// Limites v0.7 : pas de répétition de touche (maintenir Retour arrière ne
// répète pas) ; pas d'historique des lancements.
//
// Journal (jetons QA) : « yaor-launcher: [t] lancement : <commande> ».

mod apps;
mod calc;
mod search;
mod ui;

use std::os::unix::process::CommandExt;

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
    Connection, QueueHandle,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter};
use yaor_overlay::{surface_for, Overlay};
use yaor_ui::{CpuPainter, Rect, Theme, Translated};

use ui::{Launcher, Outcome};

const PROG: &str = "yaor-launcher";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const BTN_LEFT: u32 = 0x110;

static GLASS: yaor_ui::GlassState = yaor_ui::GlassState::new(yaor_assets::wallpaper_argb);

fn uptime() -> f64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY : clock_gettime écrit dans `ts`, valide.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as f64 + ts.tv_nsec as f64 / 1e9
}

/// Lance `cmd` via le shell, détaché (nouvelle session, sans entrées/sorties).
fn spawn_detached(cmd: &str) -> bool {
    let mut c = std::process::Command::new("sh");
    c.arg("-c")
        .arg(format!("exec {cmd}"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    // SAFETY : setsid() n'accède à aucun état partagé ; appelé entre fork et exec.
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    c.spawn().is_ok()
}

struct App {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    compositor: CompositorState,
    layer_shell: LayerShell,
    overlay: Overlay,
    launcher: Launcher,
    theme: Theme,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    ctrl: bool,
    exit: bool,
}

impl App {
    fn draw(&mut self) {
        let surf = self.overlay.surf();
        if surf.w <= 0 || surf.h <= 0 {
            return;
        }
        let (sw, sh) = self.overlay.screen();
        let kit = GLASS.kit();
        let (launcher, theme) = (&self.launcher, &self.theme);
        self.overlay.draw_card(|canvas, w, h| {
            let mut cpu = CpuPainter::new_premul(canvas, w, h).with_glass(kit.as_deref(), (surf.x, surf.y));
            let mut p = Translated::new(&mut cpu, -surf.x, -surf.y);
            launcher.paint(&mut p, theme, sw, sh);
        });
        // la carte grandit/rétrécit avec les résultats : seuls ses pixels captent les clics
        let (card, _, _) = self.launcher.layout(sw, sh);
        let local = Rect { x: card.x - surf.x, y: card.y - surf.y, w: card.w, h: card.h };
        self.overlay.set_input_rects(&self.compositor, &[local]);
    }

    fn run(&mut self, o: Outcome) {
        if let Outcome::Spawn(cmd) = o {
            if spawn_detached(&cmd) {
                eprintln!("{PROG}: [{:.3}] lancement : {cmd}", uptime());
            } else {
                eprintln!("{PROG}: lancement impossible : {cmd}");
            }
            self.exit = true;
        }
    }
}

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
        if self.overlay.is_catcher(layer.wl_surface()) {
            let size = (configure.new_size.0 as i32, configure.new_size.1 as i32);
            if size.0 <= 0 || size.1 <= 0 {
                return;
            }
            GLASS.set_screen(size.0, size.1);
            if self.overlay.on_catcher_configure(size, &self.shm) {
                let surf = surface_for(self.launcher.card_max(size.0, size.1), size);
                self.overlay.open_card(qh, &self.compositor, &self.layer_shell, &self.shm, surf, "yaor-launcher");
                eprintln!("{PROG}: [{:.3}] configuré {}x{} (carte {}x{}, verre : {})", uptime(), size.0, size.1, surf.w, surf.h, if GLASS.kit().is_some() { "actif" } else { "plat" });
            }
        } else if self.overlay.is_card(layer.wl_surface()) {
            self.draw();
        }
    }
}

impl PointerHandler for App {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for ev in events {
            if self.overlay.is_catcher(&ev.surface) {
                if let PointerEventKind::Press { button, .. } = ev.kind {
                    if button == BTN_LEFT {
                        self.exit = true; // clic dehors : ferme
                    }
                }
                continue;
            }
            if !self.overlay.is_card(&ev.surface) {
                continue;
            }
            let s = self.overlay.surf();
            let (x, y) = (ev.position.0 as i32 + s.x, ev.position.1 as i32 + s.y);
            let (sw, sh) = self.overlay.screen();
            match ev.kind {
                PointerEventKind::Motion { .. } => {
                    if let Ok(i) = self.launcher.hit(sw, sh, x, y) {
                        if i != self.launcher.selected {
                            self.launcher.selected = i;
                            self.draw();
                        }
                    }
                }
                PointerEventKind::Press { button, .. } if button == BTN_LEFT => {
                    if let Ok(i) = self.launcher.hit(sw, sh, x, y) {
                        self.launcher.selected = i;
                        let o = self.launcher.activate();
                        self.run(o);
                        if !self.exit {
                            self.draw();
                        }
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

    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        match event.keysym {
            Keysym::Escape => {
                self.exit = true;
                return;
            }
            Keysym::Return | Keysym::KP_Enter => {
                let o = self.launcher.activate();
                self.run(o);
            }
            Keysym::Up | Keysym::ISO_Left_Tab => self.launcher.select(-1),
            Keysym::Down | Keysym::Tab => self.launcher.select(1),
            Keysym::BackSpace => self.launcher.backspace(),
            _ => {
                if !self.ctrl {
                    if let Some(t) = &event.utf8 {
                        self.launcher.type_text(t);
                    }
                }
            }
        }
        if !self.exit {
            self.draw();
        }
    }

    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}

    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, m: Modifiers, _: u32) {
        self.ctrl = m.ctrl;
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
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
    let Some(_guard) = yaor_sys::single_instance(&yaor_sys::runtime_dir(), "launcher") else {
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

    let viewporter = globals.bind::<WpViewporter, App, ()>(&qh, 1..=1, ()).ok();
    let overlay = Overlay::new(&qh, &compositor, &layer_shell, &shm, viewporter.as_ref(), "yaor-launcher-catcher", 0);
    eprintln!("{PROG}: [{:.3}] viewporter : {}", uptime(), if viewporter.is_some() { "oui" } else { "non (repli)" });

    let (cfg, _) = yaor_config::DesktopConfig::load();
    GLASS.configure(&cfg.theme, &cfg.wallpaper.path, cfg.wallpaper.fit == yaor_config::ImageFit::Cover);
    let entries = apps::all_entries(&apps::default_dirs());
    eprintln!("{PROG}: [{:.3}] {} applications", uptime(), entries.len());

    let mut app = App {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        compositor,
        layer_shell,
        overlay,
        launcher: Launcher::new(entries),
        theme: Theme::from_config(&cfg.theme),
        pointer: None,
        keyboard: None,
        ctrl: false,
        exit: false,
    };
    let _ = conn.flush();
    while !app.exit {
        if event_queue.blocking_dispatch(&mut app).is_err() {
            break;
        }
        let _ = conn.flush();
    }
    eprintln!("{PROG}: [{:.3}] arrêt", uptime());
    std::process::ExitCode::SUCCESS
}
