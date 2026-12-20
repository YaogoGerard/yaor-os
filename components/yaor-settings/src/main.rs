// yaor-settings — app « Réglages » du bureau YAOR (v0.8, Windows 11).
//
// Client xdg-shell régulier (fenêtre décorée par le SSD du compositor),
// rendu wl_shm au rastérisateur yaor-ui. Modèle : yaor-panel (sctk 0.19).
//
// Refonte « Réglages Windows 11 » (arbitrage porteur 17/12/2026) :
// barre latérale de catégories avec icônes, pages Compte / Système /
// Réseau / Personnalisation / Matière / Applications. Chaque geste réel :
//   thème, accent, verre, fond d'écran, profil → yaor-config (presets /
//   edit::update_config) + SIGHUP au compositor (même chaîne que la CLI) ;
//   Wi-Fi → iwd/iwctl (yaor-sys), masqué sans matériel ;
//   volume / luminosité / muet → amixer et /sys/class/backlight ;
//   applications → catalogue .desktop (lancement réel).
// L'app s'adapte au profil élu (`[profile] name`) : barre latérale,
// rayons et entrée active changent de grammaire.
//
// Journal : stderr préfixé « yaor-settings: » (jetons QA courts).

mod ui;

use std::os::fd::AsRawFd;
use std::path::Path;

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

use ui::{Hit, Model, Slider, MIN_H, MIN_W, PREF_H, PREF_W};
use yaor_config::{edit, hup, presets};

const PROG: &str = "yaor-settings";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const BTN_LEFT: u32 = 0x110;

struct Settings {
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
    keyboard: Option<wl_keyboard::WlKeyboard>,
    model: Model,
}

impl Settings {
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
            .expect("création du buffer de réglages");
        self.model.draw(canvas, w, h);
        self.window.wl_surface().damage_buffer(0, 0, w, h);
        buffer
            .attach_to(self.window.wl_surface())
            .expect("attach du buffer de réglages");
        self.window.commit();
    }

    /// Relit la configuration et l'état système (sans changer de page).
    fn reload(&mut self) {
        let (cfg, _) = yaor_config::DesktopConfig::load();
        self.model.apply_config(&cfg);
        self.refresh_system();
    }

    fn refresh_wifi(&mut self) {
        self.model.wifi = yaor_sys::read_wifi();
        if self.model.wifi.is_none() {
            self.model.wifi_pass = None;
        }
    }

    fn refresh_system(&mut self) {
        self.model.snap = yaor_sys::snapshot();
        self.model.mem = yaor_sys::read_memory();
        self.model.disk = yaor_sys::read_disk(Path::new("/"));
        self.refresh_wifi();
    }

    /// Écrit via la même chaîne que la CLI, valide, réveille le bureau.
    fn commit(&mut self, what: &str, f: impl FnOnce(&str) -> Result<String, String>) {
        let mut erreur: Option<String> = None;
        let res = edit::update_config(|ancien| match f(ancien) {
            Ok(nouveau) if yaor_config::DesktopConfig::parse_str(&nouveau).is_ok() => nouveau,
            Ok(_) => {
                erreur = Some("résultat illisible".to_string());
                ancien.to_string()
            }
            Err(e) => {
                erreur = Some(e);
                ancien.to_string()
            }
        });
        match (res, erreur) {
            (Ok((path, _)), None) => {
                let hups = hup::notify_compositor();
                eprintln!(
                    "{PROG}: [{:.3}] {what} (hup {hups}, {})",
                    uptime(),
                    path.display()
                );
            }
            (Ok(_), Some(e)) => eprintln!("{PROG}: [{:.3}] {what} refusé : {e}", uptime()),
            (Err(e), _) => eprintln!("{PROG}: [{:.3}] écriture impossible : {e}", uptime()),
        }
        self.model.wifi_pass = None;
        self.model.wifi_error = None;
        self.reload();
        self.draw();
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
                eprintln!("{PROG}: [{:.3}] connexion Wi-Fi « {ssid} »", uptime());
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

    fn on_press(&mut self, x: i32, y: i32) {
        let (w, h) = (self.width as i32, self.height as i32);
        match self.model.hit(w, h, x, y) {
            Hit::Nav(i) => {
                if self.model.page != i {
                    self.model.page = i;
                    self.model.wifi_pass = None;
                    self.model.wifi_error = None;
                    eprintln!("{PROG}: [{:.3}] page : {}", uptime(), ui::PAGES[i]);
                    self.draw();
                }
            }
            Hit::Mode(light) if self.model.chameleon.enabled => {
                // Caméléon actif : le mode se règle sur le Caméléon (la
                // palette reste celle du fond d'écran), pas via un préset.
                let v = if light { "light" } else { "dark" };
                self.commit(&format!("caméléon : mode {v}"), |t| {
                    edit::chameleon_text(t, &[("mode", v)])
                });
            }
            Hit::Chameleon => {
                let v = if self.model.chameleon.enabled { "off" } else { "on" };
                self.commit(&format!("caméléon : {v}"), |t| {
                    edit::chameleon_text(t, &[("enabled", v)])
                });
            }
            Hit::ChameleonMode(i) => {
                let v = ui::CHAMELEON_MODES[i].0;
                self.commit(&format!("caméléon : mode {v}"), |t| {
                    edit::chameleon_text(t, &[("mode", v)])
                });
            }
            Hit::Mode(light) => {
                if light != self.model.is_light() {
                    let name = if light { "papier" } else { "glass-braise" };
                    self.commit(&format!("thème : {name}"), |t| {
                        presets::apply_to_text(t, name)
                            .ok_or_else(|| format!("préset inconnu : {name}"))
                    });
                }
            }
            Hit::Style(g) => {
                let glass = g;
                let v = if glass { "glass" } else { "flat" };
                self.commit(&format!("style : {v}"), |t| {
                    presets::tune_text(t, &[("style", v)])
                });
            }
            Hit::Transparency => {
                let glass = !self.model.is_glass();
                let v = if glass { "glass" } else { "flat" };
                self.commit(&format!("style : {v}"), |t| {
                    presets::tune_text(t, &[("style", v)])
                });
            }
            Hit::Swatch(i) if self.model.chameleon.enabled => {
                // Caméléon : la pastille impose l'accent (re-clic = retour
                // à la couleur dominante du fond d'écran).
                let c = ui::SWATCHES[i];
                let same = self.model.chameleon.accent.eq_ignore_ascii_case(c);
                let v = if same { "auto" } else { c };
                self.commit(&format!("caméléon : accent {v}"), |t| {
                    edit::chameleon_text(t, &[("accent", v)])
                });
            }
            Hit::Swatch(i) => {
                let c = ui::SWATCHES[i];
                let dark = format!(
                    "#{:06X}",
                    yaor_ui::dim(yaor_config::parse_color(c).unwrap_or(0xFFE8862E), 0.78)
                        & 0x00FF_FFFF
                );
                self.commit(&format!("accent : {c}"), |t| {
                    presets::tune_text(t, &[("accent", c), ("accent_dark", &dark)])
                });
            }
            Hit::Preset(i) => {
                let name = presets::NAMES[i];
                self.commit(&format!("préset : {name}"), |t| {
                    presets::apply_to_text(t, name)
                        .ok_or_else(|| format!("préset inconnu : {name}"))
                });
            }
            Hit::Wallpaper(i) => {
                let (label, path) = ui::WALLPAPERS[i];
                if self.model.wallpaper != path {
                    self.commit(&format!("fond d'écran : {label}"), |t| {
                        Ok(edit::set_keys(t, "wallpaper", &[("path", edit::q(path))]))
                    });
                }
            }
            Hit::Profile(i) => {
                let (label, profile, _) = ui::PROFILES[i];
                if self.model.profile != Some(profile) {
                    let name = profile.as_str();
                    self.commit(&format!("profil : {label}"), |t| {
                        Ok(edit::set_keys(t, "profile", &[("name", edit::q(name))]))
                    });
                }
            }
            Hit::Slider(s) => {
                self.model.drag = Some(s);
                let f = self.model.fraction_at(w, x, s);
                self.model.set_fraction(s, f);
                self.draw();
            }
            Hit::WifiScan => {
                if let Some(dev) = self.model.wifi.as_ref().map(|wi| wi.device.clone()) {
                    match yaor_sys::wifi_scan(&dev) {
                        Ok(()) => eprintln!("{PROG}: [{:.3}] scan Wi-Fi {dev}", uptime()),
                        Err(e) => eprintln!("{PROG}: [{:.3}] scan Wi-Fi : {e}", uptime()),
                    }
                    self.refresh_wifi();
                    self.draw();
                }
            }
            Hit::WifiRow(i) => {
                let Some(wi) = self.model.wifi.as_ref() else {
                    return;
                };
                let Some(net) = wi.networks.get(i).cloned() else {
                    return;
                };
                let dev = wi.device.clone();
                self.model.wifi_error = None;
                if net.connected {
                    match yaor_sys::wifi_disconnect(&dev) {
                        Ok(()) => eprintln!(
                            "{PROG}: [{:.3}] déconnexion Wi-Fi « {} »",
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
                            eprintln!("{PROG}: [{:.3}] connexion Wi-Fi « {} »", uptime(), net.ssid);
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
            Hit::Mute => {
                yaor_sys::toggle_mute();
                eprintln!("{PROG}: [{:.3}] action : muet basculé", uptime());
                self.refresh_system();
                self.draw();
            }
            Hit::AppLaunch(i) => {
                let Some(app) = self.model.apps.get(i).cloned() else {
                    return;
                };
                let mut words = app.exec.split_whitespace();
                if let Some(bin) = words.next() {
                    match std::process::Command::new(bin).args(words).spawn() {
                        Ok(child) => eprintln!(
                            "{PROG}: [{:.3}] lancement {} (pid {})",
                            uptime(),
                            app.name,
                            child.id()
                        ),
                        Err(e) => eprintln!(
                            "{PROG}: [{:.3}] lancement {} impossible : {e}",
                            uptime(),
                            app.name
                        ),
                    }
                }
            }
            Hit::None => {}
        }
    }

    fn on_motion(&mut self, x: i32) {
        if let Some(s) = self.model.drag {
            let w = self.width as i32;
            let f = self.model.fraction_at(w, x, s);
            self.model.set_fraction(s, f);
            self.draw();
        }
    }

    fn on_release(&mut self) {
        if let Some(s) = self.model.drag.take() {
            if s.system() {
                if s == Slider::Volume {
                    let pct = self.model.value(s).round() as u8;
                    let ok = yaor_sys::set_volume(pct);
                    eprintln!(
                        "{PROG}: [{:.3}] volume : {pct} % ({})",
                        uptime(),
                        if ok { "écrit" } else { "échec amixer" }
                    );
                } else if self.model.snap.backlight.is_some() {
                    let pct = self.model.value(s).round() as u8;
                    let Some(b) = self.model.snap.backlight.as_mut() else {
                        return;
                    };
                    match b.set_percent(pct) {
                        Ok(raw) => eprintln!(
                            "{PROG}: [{:.3}] luminosité : {pct} % (brut {raw})",
                            uptime()
                        ),
                        Err(e) => {
                            eprintln!("{PROG}: [{:.3}] luminosité non écrite : {e}", uptime())
                        }
                    }
                }
                self.refresh_system();
                self.draw();
                return;
            }
            let (key, val) = (s.key(), self.model.value_text(s));
            self.commit(&format!("réglage : {key}={val}"), |t| {
                presets::tune_text(t, &[(key, &val)])
            });
        }
    }
}

// --------------------------------------------------------------------- sctk

impl CompositorHandler for Settings {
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

impl OutputHandler for Settings {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for Settings {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl PointerHandler for Settings {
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
                PointerEventKind::Press { button, .. } if button == BTN_LEFT => self.on_press(x, y),
                PointerEventKind::Motion { .. } => self.on_motion(x),
                PointerEventKind::Release { button, .. } if button == BTN_LEFT => self.on_release(),
                _ => {}
            }
        }
    }
}

impl KeyboardHandler for Settings {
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

impl SeatHandler for Settings {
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
            self.pointer = Some(
                self.seat_state
                    .get_pointer(qh, &seat)
                    .expect("pointeur indisponible"),
            );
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

impl WindowHandler for Settings {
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
            self.width = w.get().max(MIN_W as u32);
        }
        if let Some(h) = configure.new_size.1 {
            self.height = h.get().max(MIN_H as u32);
        }
        if self.first_configure {
            self.first_configure = false;
            eprintln!(
                "{PROG}: [{:.3}] configure {}x{} (app_id=yaor-settings, profil {})",
                uptime(),
                self.width,
                self.height,
                self.model.profile_label()
            );
        }
        self.draw();
    }
}

delegate_compositor!(Settings);
delegate_output!(Settings);
delegate_shm!(Settings);
delegate_seat!(Settings);
delegate_pointer!(Settings);
delegate_keyboard!(Settings);
delegate_xdg_shell!(Settings);
delegate_xdg_window!(Settings);
delegate_registry!(Settings);

impl ProvidesRegistryState for Settings {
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
    if let Some(arg) = std::env::args().nth(1) {
        match arg.as_str() {
            "--version" => {
                eprintln!("{PROG} {VERSION}");
                return std::process::ExitCode::SUCCESS;
            }
            "--help" => {
                eprintln!("{PROG}: réglages du bureau YAOR (système, réseau, personnalisation, applications)");
                return std::process::ExitCode::SUCCESS;
            }
            _ => eprintln!("{PROG}: argument ignoré : {arg}"),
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
    let pool = SlotPool::new((PREF_W * PREF_H * 4) as usize, &shm).expect("pool");

    let surface = compositor.create_surface(&qh);
    let window = xdg.create_window(surface, WindowDecorations::RequestServer, &qh);
    window.set_app_id(PROG);
    window.set_title("Réglages");
    window.set_min_size(Some((MIN_W as u32, MIN_H as u32)));
    window.commit();

    let (cfg, src) = yaor_config::DesktopConfig::load();
    let mut model = Model::new(cfg.theme.clone());
    model.apply_config(&cfg);
    model.apps = yaor_assets::applications();
    model.host = std::fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_string())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "yaor".to_string());
    model.user = std::env::var("USER")
        .ok()
        .filter(|s| !s.is_empty() && s != "root")
        .unwrap_or_else(|| "Utilisateur".to_string());
    model.snap = yaor_sys::snapshot();
    model.wifi = yaor_sys::read_wifi();
    model.mem = yaor_sys::read_memory();
    model.disk = yaor_sys::read_disk(Path::new("/"));
    eprintln!(
        "{PROG}: [{:.3}] thème {} (style {}, source {}), profil {}, wifi {}",
        uptime(),
        cfg.theme.name,
        cfg.theme.style,
        src.map(|p| p.display().to_string())
            .unwrap_or_else(|| "défauts".into()),
        cfg.profile.name.map(|p| p.as_str()).unwrap_or("aucun"),
        model
            .wifi
            .as_ref()
            .map(|w| w.device.as_str())
            .unwrap_or("absent")
    );

    let mut app = Settings {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        compositor,
        xdg,
        exit: false,
        first_configure: true,
        pool,
        width: PREF_W as u32,
        height: PREF_H as u32,
        window,
        pointer: None,
        keyboard: None,
        model,
    };

    // SIGHUP (relayé par le compositor, ou envoyé par `yaor-ctl theme`) :
    // la fenêtre se restyle et suit le profil courant.
    let hup_tube = hup::install();
    let _ = conn.flush();
    while !app.exit {
        if let Some(tube) = hup_tube {
            let wl_fd = conn.backend().poll_fd().as_raw_fd();
            if hup::wait(wl_fd, tube) {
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
