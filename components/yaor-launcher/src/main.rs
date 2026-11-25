// yaor-launcher — lanceur de recherche du bureau YAOR (v0.7, Super+Espace).
//
// Calque layer-shell Overlay plein écran, clavier EXCLUSIF (la frappe va au
// lanceur), carte de verre centrée en haut. Modèle, recherche, calculatrice et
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
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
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
use yaor_ui::{CpuPainter, Theme};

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
    layer: LayerSurface,
    pool: SlotPool,
    width: i32,
    height: i32,
    launcher: Launcher,
    theme: Theme,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    ctrl: bool,
    exit: bool,
}

impl App {
    fn draw(&mut self) {
        let (w, h) = (self.width, self.height);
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
            .expect("création du buffer du lanceur");
        canvas.fill(0);
        let kit = GLASS.kit();
        {
            let mut p = CpuPainter::new_premul(canvas, w, h).with_glass(kit.as_deref(), (0, 0));
            self.launcher.paint(&mut p, &self.theme, w, h);
        }
        self.layer.wl_surface().damage_buffer(0, 0, w, h);
        buffer.attach_to(self.layer.wl_surface()).expect("attach du lanceur");
        self.layer.commit();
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

    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface, configure: LayerSurfaceConfigure, _: u32) {
        if configure.new_size.0 > 0 && configure.new_size.1 > 0 {
            self.width = configure.new_size.0 as i32;
            self.height = configure.new_size.1 as i32;
            GLASS.set_screen(self.width, self.height);
        }
        eprintln!("{PROG}: [{:.3}] configuré {}x{} (verre : {})", uptime(), self.width, self.height, if GLASS.kit().is_some() { "actif" } else { "plat" });
        self.draw();
    }
}

impl PointerHandler for App {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for ev in events {
            if &ev.surface != self.layer.wl_surface() {
                continue;
            }
            let (x, y) = (ev.position.0 as i32, ev.position.1 as i32);
            match ev.kind {
                PointerEventKind::Motion { .. } => {
                    if let Ok(i) = self.launcher.hit(self.width, self.height, x, y) {
                        if i != self.launcher.selected {
                            self.launcher.selected = i;
                            self.draw();
                        }
                    }
                }
                PointerEventKind::Press { button, .. } if button == BTN_LEFT => {
                    match self.launcher.hit(self.width, self.height, x, y) {
                        Err(true) => self.exit = true, // clic dehors : ferme
                        Err(false) => {}
                        Ok(i) => {
                            self.launcher.selected = i;
                            let o = self.launcher.activate();
                            self.run(o);
                            if !self.exit {
                                self.draw();
                            }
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

    let surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("yaor-launcher"), None);
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    layer.commit();

    let pool = SlotPool::new(1920 * 1080 * 4, &shm).expect("pool");
    let (cfg, _) = yaor_config::DesktopConfig::load();
    GLASS.configure(&cfg.theme, &cfg.wallpaper.path, cfg.wallpaper.fit == yaor_config::ImageFit::Cover);
    let entries = apps::all_entries(&apps::default_dirs());
    eprintln!("{PROG}: [{:.3}] {} applications", uptime(), entries.len());

    let mut app = App {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        layer,
        pool,
        width: 0,
        height: 0,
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
