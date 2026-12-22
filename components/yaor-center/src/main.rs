// yaor-center — centre de contrôle du bureau YAOR (v0.7).
//
// Deux surfaces layer-shell Overlay (yaor-overlay) : un BOUCHON plein écran
// à tampon de 1×1 pixel (clic dehors = fermeture) et la CARTE, de la taille
// de la carte + marge d'ombre. Plus de surface plein écran dessinée (8 Mo
// de mémoire partagée chez nous et autant côté compositor). Échap ferme.
// Le modèle et le rendu sont dans `ui.rs` (purs, testés) ; ce fichier ne fait
// que relier pointeur, clavier, wl_shm et exécuter les `Action`s :
//   volume   -> amixer (yaor_sys)       luminosité -> /sys/class/backlight
//   silence  -> drapeau ne-pas-déranger  verre      -> desktop.toml + SIGHUP
//   efface   -> historique des notifications
//   énergie  -> systemctl suspend|reboot|poweroff
//
// Journal (jetons QA) : « yaor-center: [t] action : … ».

mod ui;

use std::os::fd::AsRawFd as _;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
use yaor_config::{edit, hup, presets};
use yaor_overlay::{surface_for, Overlay};
use yaor_ui::{CpuPainter, Rect, Theme, Translated};

use ui::{Action, Model};

const PROG: &str = "yaor-center";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const BTN_LEFT: u32 = 0x110;

static GLASS: yaor_ui::GlassState = yaor_ui::GlassState::new(yaor_assets::wallpaper_argb);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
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

struct App {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    compositor: CompositorState,
    layer_shell: LayerShell,
    overlay: Overlay,
    model: Model,
    theme: Theme,
    dir: PathBuf,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    /// Volume en attente d'écriture (amixer est un processus : on espace les appels).
    pending_volume: Option<u8>,
    last_volume_write: Instant,
    /// Agent d'appairage Bluetooth (`org.bluez.Agent1`) : sa connexion D-Bus
    /// doit rester vivante tant que l'appairage doit fonctionner.
    bt_agent: Option<yaor_sys::BtAgentSession>,
    exit: bool,
}

impl App {
    fn draw(&mut self) {
        let surf = self.overlay.surf();
        if surf.w <= 0 || surf.h <= 0 {
            return;
        }
        let sw = self.overlay.screen().0;
        let kit = GLASS.kit();
        let (model, theme) = (&self.model, &self.theme);
        // La scène est écrite en coordonnées ÉCRAN ; Translated la ramène dans
        // la petite surface, le verre garde l'origine écran du tampon.
        self.overlay.draw_card(|canvas, w, h| {
            let mut cpu =
                CpuPainter::new_premul(canvas, w, h).with_glass(kit.as_deref(), (surf.x, surf.y));
            let mut p = Translated::new(&mut cpu, -surf.x, -surf.y);
            model.paint(&mut p, theme, sw);
        });
    }

    fn refresh_snapshot(&mut self) {
        self.model.snap = yaor_sys::snapshot();
    }

    fn flush_volume(&mut self, force: bool) {
        if let Some(v) = self.pending_volume {
            if force || self.last_volume_write.elapsed() > Duration::from_millis(80) {
                yaor_sys::set_volume(v);
                self.pending_volume = None;
                self.last_volume_write = Instant::now();
            }
        }
    }

    fn execute(&mut self, a: Action) {
        match a {
            Action::None => {}
            Action::Close => self.exit = true,
            Action::ToggleDnd => {
                let on = !self.model.snap.dnd;
                match yaor_sys::set_dnd(&yaor_sys::runtime_dir(), on) {
                    Ok(()) => eprintln!(
                        "{PROG}: [{:.3}] action : silence {}",
                        uptime(),
                        if on { "activé" } else { "désactivé" }
                    ),
                    Err(e) => eprintln!("{PROG}: silence impossible : {e}"),
                }
                self.refresh_snapshot();
            }
            Action::ToggleGlass => {
                let want = if self.model.glass_on { "flat" } else { "glass" };
                let res = edit::update_config(|t| {
                    presets::tune_text(t, &[("style", want)]).unwrap_or_else(|_| t.to_string())
                });
                match res {
                    Ok((path, _)) => {
                        let hups = hup::notify_compositor();
                        eprintln!(
                            "{PROG}: [{:.3}] action : style {want} (hup {hups}, {})",
                            uptime(),
                            path.display()
                        );
                    }
                    Err(e) => eprintln!("{PROG}: style impossible : {e}"),
                }
                let (cfg, _) = yaor_config::DesktopConfig::load();
                self.model.glass_on = cfg.theme.is_glass();
                self.theme = Theme::theme_for(cfg.profile.name, &cfg.theme);
                GLASS.configure(
                    &Theme::acrylic_for(cfg.profile.name, &cfg.theme),
                    &cfg.wallpaper.path,
                    cfg.wallpaper.fit == yaor_config::ImageFit::Cover,
                );
            }
            Action::OpenSettings => {
                match std::process::Command::new("yaor-settings").spawn() {
                    Ok(_) => eprintln!("{PROG}: [{:.3}] action : réglages lancés", uptime()),
                    Err(e) => eprintln!("{PROG}: yaor-settings introuvable : {e}"),
                }
                self.exit = true;
            }
            Action::ToggleMute => {
                yaor_sys::toggle_mute();
                eprintln!("{PROG}: [{:.3}] action : muet basculé", uptime());
                self.refresh_snapshot();
            }
            Action::SetVolume(p) => {
                self.pending_volume = Some(p);
                self.flush_volume(false);
            }
            Action::SetBrightness(p) => {
                if let Some(b) = self.model.snap.backlight.as_mut() {
                    if let Err(e) = b.set_percent(p) {
                        eprintln!("{PROG}: luminosité non écrite (droits ?) : {e}");
                    }
                }
            }
            Action::ClearHistory => {
                let _ = yaor_notify::clear_history(&self.dir);
                self.model.history.clear();
                eprintln!("{PROG}: [{:.3}] action : historique effacé", uptime());
            }
            Action::Power(p) => {
                eprintln!("{PROG}: [{:.3}] action : {}", uptime(), p.label());
                p.run();
                self.exit = true;
            }
            Action::ToggleWifi => {
                self.model.wifi_open = !self.model.wifi_open;
                self.model.wifi_pass = None;
                self.model.wifi_error = None;
                if self.model.wifi_open {
                    if let Some(w) = &self.model.wifi {
                        let dev = w.device.clone();
                        match yaor_sys::wifi_scan(&dev) {
                            Ok(()) => {
                                eprintln!("{PROG}: [{:.3}] action : scan Wi-Fi {dev}", uptime())
                            }
                            Err(e) => eprintln!("{PROG}: [{:.3}] scan Wi-Fi : {e}", uptime()),
                        }
                        self.refresh_wifi();
                    }
                }
                self.draw();
            }
            Action::WifiRow(i) => {
                let Some(w) = self.model.wifi.as_ref() else {
                    return;
                };
                let Some(net) = w.networks.get(i).cloned() else {
                    return;
                };
                let dev = w.device.clone();
                self.model.wifi_error = None;
                if net.connected {
                    match yaor_sys::wifi_disconnect(&dev) {
                        Ok(()) => eprintln!(
                            "{PROG}: [{:.3}] action : déconnexion Wi-Fi « {} »",
                            uptime(),
                            net.ssid
                        ),
                        Err(e) => eprintln!("{PROG}: [{:.3}] déconnexion Wi-Fi : {e}", uptime()),
                    }
                    self.model.wifi_pass = None;
                    self.refresh_wifi();
                } else if net.secured {
                    self.model.wifi_pass = Some((net.ssid.clone(), String::new()));
                } else {
                    match yaor_sys::wifi_connect(&dev, &net.ssid, None) {
                        Ok(()) => {
                            eprintln!(
                                "{PROG}: [{:.3}] action : connexion Wi-Fi « {} »",
                                uptime(),
                                net.ssid
                            );
                            self.refresh_wifi();
                        }
                        Err(e) => {
                            eprintln!("{PROG}: [{:.3}] connexion Wi-Fi : {e}", uptime());
                            self.model.wifi_error = Some(e);
                        }
                    }
                }
                self.draw();
            }
            Action::ToggleBluetooth => {
                self.model.bt_open = !self.model.bt_open;
                self.model.bt_error = None;
                if self.model.bt_open {
                    self.refresh_bluetooth();
                    let search = self
                        .model
                        .bluetooth
                        .as_ref()
                        .is_some_and(|b| b.adapter.powered && !b.adapter.discovering);
                    if search {
                        self.discover();
                    }
                }
                self.draw();
            }
            Action::BtPower => {
                let Some(b) = self.model.bluetooth.as_ref() else {
                    return;
                };
                let on = !b.adapter.powered;
                self.model.bt_error = None;
                match yaor_sys::bt_set_powered(on) {
                    Ok(()) => eprintln!(
                        "{PROG}: [{:.3}] action : Bluetooth {}",
                        uptime(),
                        if on { "allumé" } else { "éteint" }
                    ),
                    Err(e) => {
                        eprintln!("{PROG}: [{:.3}] Bluetooth : {e}", uptime());
                        self.model.bt_error = Some(e);
                    }
                }
                self.refresh_bluetooth();
                self.draw();
            }
            Action::BtDiscover => {
                self.discover();
                self.refresh_bluetooth();
                self.draw();
            }
            Action::BtRow(i) => {
                let Some(dev) = self
                    .model
                    .bluetooth
                    .as_ref()
                    .and_then(|b| b.devices.get(i).cloned())
                else {
                    return;
                };
                self.model.bt_error = None;
                // connecté → déconnecter ; appairé → connecter ; sinon → appairer.
                let res = if dev.connected {
                    yaor_sys::bt_disconnect(&dev.address)
                } else if dev.paired {
                    yaor_sys::bt_connect(&dev.address)
                } else {
                    yaor_sys::bt_pair(&dev.address)
                };
                match res {
                    Ok(()) => eprintln!(
                        "{PROG}: [{:.3}] action : appareil Bluetooth « {} »",
                        uptime(),
                        dev.name
                    ),
                    Err(e) => {
                        eprintln!("{PROG}: [{:.3}] appareil Bluetooth : {e}", uptime());
                        self.model.bt_error = Some(e);
                    }
                }
                self.refresh_bluetooth();
                self.draw();
            }
            Action::BtConfirm | Action::BtRefuse => {
                let confirm = matches!(a, Action::BtConfirm);
                let decision = if confirm {
                    yaor_sys::BtDecision::Confirm
                } else {
                    yaor_sys::BtDecision::Refuse
                };
                let Some(agent) = self.bt_agent.as_ref() else {
                    self.model.bt_pair = None;
                    return;
                };
                let _ = agent.decisions().send(decision);
                eprintln!(
                    "{PROG}: [{:.3}] action : appairage {}",
                    uptime(),
                    if confirm { "confirmé" } else { "refusé" }
                );
                self.model.bt_pair = None;
                self.refresh_bluetooth();
                self.draw();
            }
        }
    }

    /// Lance la recherche d'appareils Bluetooth (best effort).
    fn discover(&mut self) {
        match yaor_sys::bt_start_discovery() {
            Ok(()) => eprintln!("{PROG}: [{:.3}] action : recherche Bluetooth", uptime()),
            Err(e) => {
                eprintln!("{PROG}: [{:.3}] recherche Bluetooth : {e}", uptime());
                self.model.bt_error = Some(e);
            }
        }
    }

    fn refresh_bluetooth(&mut self) {
        self.model.bluetooth = yaor_sys::read_bluetooth();
        if self.model.bluetooth.is_none() {
            self.model.bt_open = false;
            self.model.bt_pair = None;
        }
    }

    /// Demandes de l'agent d'appairage : affichées dans la carte (une seule
    /// à la fois ; BlueZ n'en envoie qu'une par appareil).
    fn drain_agent(&mut self) -> bool {
        let Some(agent) = self.bt_agent.as_ref() else {
            return false;
        };
        let mut seen = false;
        while let Ok(request) = agent.requests().try_recv() {
            seen = true;
            eprintln!("{PROG}: [{:.3}] agent : {:?}", uptime(), request);
            match request {
                yaor_sys::BtRequest::Cancel { .. } => self.model.bt_pair = None,
                other => self.model.bt_pair = Some(other),
            }
            if self.model.bt_pair.is_some() {
                self.model.bt_open = true;
            }
        }
        seen
    }

    fn refresh_wifi(&mut self) {
        self.model.wifi = yaor_sys::read_wifi();
        if self.model.wifi.is_none() {
            self.model.wifi_open = false;
            self.model.wifi_pass = None;
        }
    }

    fn submit_wifi_pass(&mut self) {
        let Some((ssid, pass)) = self.model.wifi_pass.clone() else {
            return;
        };
        let Some(dev) = self.model.wifi.as_ref().map(|w| w.device.clone()) else {
            return;
        };
        let pass = if pass.is_empty() {
            None
        } else {
            Some(pass.as_str())
        };
        match yaor_sys::wifi_connect(&dev, &ssid, pass) {
            Ok(()) => {
                eprintln!(
                    "{PROG}: [{:.3}] action : connexion Wi-Fi « {ssid} »",
                    uptime()
                );
                self.model.wifi_pass = None;
                self.model.wifi_error = None;
                self.refresh_wifi();
            }
            Err(e) => {
                eprintln!("{PROG}: [{:.3}] connexion Wi-Fi « {ssid} » : {e}", uptime());
                self.model.wifi_error = Some(e);
            }
        }
        self.draw();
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
        if self.overlay.is_catcher(layer.wl_surface()) {
            let size = (configure.new_size.0 as i32, configure.new_size.1 as i32);
            if size.0 <= 0 || size.1 <= 0 {
                return;
            }
            GLASS.set_screen(size.0, size.1);
            if self.overlay.on_catcher_configure(size, &self.shm) {
                // première configuration : la carte s'ouvre, au pixel près
                self.model.screen_h = size.1;
                let card = self.model.layout(size.0).card;
                let surf = surface_for(card, size);
                self.overlay.open_card(
                    qh,
                    &self.compositor,
                    &self.layer_shell,
                    &self.shm,
                    surf,
                    "yaor-center",
                );
                let local = Rect {
                    x: card.x - surf.x,
                    y: card.y - surf.y,
                    w: card.w,
                    h: card.h,
                };
                self.overlay.set_input_rects(&self.compositor, &[local]);
                eprintln!(
                    "{PROG}: [{:.3}] configuré {}x{} (carte {}x{}, verre : {})",
                    uptime(),
                    size.0,
                    size.1,
                    surf.w,
                    surf.h,
                    if GLASS.kit().is_some() {
                        "actif"
                    } else {
                        "plat"
                    }
                );
            }
        } else if self.overlay.is_card(layer.wl_surface()) {
            self.draw();
        }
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
        for ev in events {
            // clic sur le bouchon (hors de la carte) : ferme
            if self.overlay.is_catcher(&ev.surface) {
                if let PointerEventKind::Press { button, .. } = ev.kind {
                    if button == BTN_LEFT {
                        self.exit = true;
                    }
                }
                continue;
            }
            if !self.overlay.is_card(&ev.surface) {
                continue;
            }
            // coordonnées locales de la surface -> coordonnées écran du modèle
            let s = self.overlay.surf();
            let (x, y) = (ev.position.0 as i32 + s.x, ev.position.1 as i32 + s.y);
            let w = self.overlay.screen().0;
            match ev.kind {
                PointerEventKind::Press { button, .. } if button == BTN_LEFT => {
                    let a = self.model.press(w, x, y);
                    self.execute(a);
                    if !self.exit {
                        self.draw();
                    }
                }
                PointerEventKind::Motion { .. } => {
                    let a = self.model.motion(w, x);
                    if a != Action::None {
                        self.execute(a);
                        self.draw();
                    }
                }
                PointerEventKind::Release { button, .. } if button == BTN_LEFT => {
                    self.model.release();
                    self.flush_volume(true);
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
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        // Saisie de la phrase secrète Wi-Fi : clavier capté par le champ.
        if self.model.wifi_pass.is_some() {
            match event.keysym {
                Keysym::Escape => {
                    self.model.wifi_pass = None;
                    self.model.wifi_error = None;
                    self.draw();
                }
                Keysym::BackSpace => {
                    if let Some((_, buf)) = self.model.wifi_pass.as_mut() {
                        buf.pop();
                    }
                    self.draw();
                }
                Keysym::Return | Keysym::KP_Enter => self.submit_wifi_pass(),
                _ => {
                    if let Some(txt) = event.utf8.as_deref() {
                        let printable: String = txt.chars().filter(|c| !c.is_control()).collect();
                        if !printable.is_empty() {
                            if let Some((_, buf)) = self.model.wifi_pass.as_mut() {
                                buf.push_str(&printable);
                            }
                            self.draw();
                        }
                    }
                }
            }
            return;
        }
        if event.keysym == Keysym::Escape {
            self.exit = true;
        }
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
        _: Modifiers,
        _: u32,
    ) {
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
    let Some(_guard) = yaor_sys::single_instance(&yaor_sys::runtime_dir(), "center") else {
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

    // wp_viewporter : tampon de 1×1 pixel étiré pour le bouchon (facultatif).
    let viewporter = globals.bind::<WpViewporter, App, ()>(&qh, 1..=1, ()).ok();
    let overlay = Overlay::new(
        &qh,
        &compositor,
        &layer_shell,
        &shm,
        viewporter.as_ref(),
        "yaor-center-catcher",
        0,
    );
    eprintln!(
        "{PROG}: [{:.3}] viewporter : {}",
        uptime(),
        if viewporter.is_some() {
            "oui"
        } else {
            "non (repli)"
        }
    );

    let dir = yaor_sys::runtime_dir();
    let (cfg, _) = yaor_config::DesktopConfig::load();
    GLASS.configure(
        &Theme::acrylic_for(cfg.profile.name, &cfg.theme),
        &cfg.wallpaper.path,
        cfg.wallpaper.fit == yaor_config::ImageFit::Cover,
    );

    let history = yaor_notify::read_history(&dir, 4);
    let _ = yaor_notify::mark_seen(&dir);
    let host = std::fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let host = if host.is_empty() {
        "yaor".to_string()
    } else {
        format!("yaor@{host}")
    };
    let mut model = Model::new(
        yaor_sys::snapshot(),
        history,
        cfg.theme.is_glass(),
        host,
        now_ms(),
    );
    // Profil Classique : carte ancrée en bas à droite au-dessus de la taskbar.
    model.classic = cfg.profile.name == Some(yaor_config::Profile::Classic);
    model.wifi = yaor_sys::read_wifi();
    model.bluetooth = yaor_sys::read_bluetooth();
    eprintln!(
        "{PROG}: [{:.3}] profil {} (carte {}), wifi : {}",
        uptime(),
        cfg.profile.name.map(|p| p.as_str()).unwrap_or("aucun"),
        if model.classic {
            "bas-droite 360"
        } else {
            "haut-droite 392"
        },
        model
            .wifi
            .as_ref()
            .map(|w| w.device.as_str())
            .unwrap_or("absent")
    );

    let mut app = App {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        compositor,
        layer_shell,
        overlay,
        model,
        theme: Theme::theme_for(cfg.profile.name, &cfg.theme),
        dir,
        pointer: None,
        keyboard: None,
        pending_volume: None,
        last_volume_write: Instant::now(),
        // Agent d'appairage : sans lui, BlueZ refuse d'appairer un appareil
        // inconnu. Échec non bloquant — le reste du Bluetooth fonctionne.
        bt_agent: match yaor_sys::bt_agent_start() {
            Some(agent) => {
                eprintln!("{PROG}: [{:.3}] agent d'appairage Bluetooth enregistré", uptime());
                Some(agent)
            }
            None => {
                eprintln!("{PROG}: agent d'appairage Bluetooth indisponible");
                None
            }
        },
        exit: false,
    };
    let _ = conn.flush();
    // Boucle : événements Wayland **et** réveil périodique. L'agent
    // d'appairage Bluetooth (fil D-Bus dédié) adresse ses demandes à
    // l'interface, qui n'a d'autre moyen de les voir que de se réveiller ;
    // la cadence rafraîchit aussi l'état Wi-Fi/Bluetooth tant que la carte
    // est ouverte (les appareils bougent, les scanneurs terminent).
    let mut tick = Instant::now();
    while !app.exit {
        if event_queue.dispatch_pending(&mut app).is_err() {
            break;
        }
        if app.drain_agent() {
            app.draw();
        }
        if tick.elapsed() >= Duration::from_millis(1500) {
            tick = Instant::now();
            if app.model.wifi_open || app.model.bt_open {
                app.refresh_wifi();
                app.refresh_bluetooth();
                app.draw();
            }
        }
        let Some(guard) = conn.prepare_read() else {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        };
        let mut pfds = [libc::pollfd {
            fd: guard.connection_fd().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        }];
        // 150 ms : assez fin pour un appairage, assez lent pour ne pas réveiller
        // le processeur pour rien.
        let ready = unsafe { libc::poll(pfds.as_mut_ptr(), 1, 150) };
        if ready > 0 && pfds[0].revents & libc::POLLIN != 0 {
            // `WouldBlock` est ignoré : la boucle repart et re-prépare la lecture.
            let _ = guard.read();
        }
        let _ = conn.flush();
    }
    eprintln!("{PROG}: [{:.3}] arrêt", uptime());
    std::process::ExitCode::SUCCESS
}
