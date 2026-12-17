// yaor-notifyd — démon de notifications du bureau YAOR (v0.7).
//
// Écoute `$XDG_RUNTIME_DIR/yaor/notify.sock`, affiche des cartes de verre en
// haut à droite (surface layer-shell Top, créée à la première carte et
// détruite quand la pile est vide), écrit l'historique lu par le centre de
// contrôle. La logique (protocole, délais, file, « ne pas déranger »,
// rendu) est dans la bibliothèque `yaor_notify`, testée ; ce fichier relie
// Wayland, le socket et l'horloge dans une boucle poll() unique.
//
// Journal (jetons QA) : « yaor-notifyd: [t] notification #id « titre » (…) ».

use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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
use yaor_notify::dbus::{Incoming, Server, REASON_CLOSED, REASON_DISMISSED, REASON_EXPIRED};
use yaor_notify::ui::{self, StackLayout, ToastStyle};
use yaor_notify::{append_history, decode, socket_path, Center, Notification};
use yaor_ui::{CpuPainter, Recorder, Theme};

const PROG: &str = "yaor-notifyd";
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

struct Daemon {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    compositor: CompositorState,
    layer_shell: LayerShell,
    pool: SlotPool,
    layer: Option<LayerSurface>,
    /// Taille demandée à la surface (w, h) ; (0, 0) = pas de surface.
    size: (i32, i32),
    configured: bool,
    center: Center,
    /// Interface standard `org.freedesktop.Notifications` (ADR-032), si le
    /// nom est libre. `None` : un autre démon le tient, YN1 reste seul.
    bus: Option<Server>,
    layout: StackLayout,
    style: ToastStyle,
    theme: Theme,
    dir: PathBuf,
    pointer: Option<wl_pointer::WlPointer>,
    hover: Option<u64>,
    exit: bool,
}

impl Daemon {
    /// Recalcule la pile et met la surface à jour (création, taille, ou
    /// destruction quand il n'y a plus de carte).
    fn apply(&mut self, qh: &QueueHandle<Self>) {
        let toasts = self.center.toasts().to_vec();
        if toasts.is_empty() {
            if self.layer.take().is_some() {
                eprintln!("{PROG}: [{:.3}] pile vide : surface détruite", uptime());
            }
            self.size = (0, 0);
            self.configured = false;
            self.layout = StackLayout {
                rects: Vec::new(),
                width: 0,
                height: 0,
            };
            return;
        }
        self.layout = ui::layout_with(&Recorder::new(1, 1), &toasts, self.style);
        let want = (self.layout.width, self.layout.height);
        let layer = match self.layer.clone() {
            Some(l) => l,
            None => {
                let surface = self.compositor.create_surface(qh);
                let l = self.layer_shell.create_layer_surface(
                    qh,
                    surface,
                    // Top (pas Overlay) : le centre de contrôle, le lanceur et
                    // le sélecteur, en Overlay, passent AU-DESSUS des cartes.
                    Layer::Top,
                    Some("yaor-notifyd"),
                    None,
                );
                self.layer = Some(l.clone());
                self.configured = false;
                l
            }
        };
        // Ancrage et marges suivent le profil (rechargés à chaud) :
        // Classique = bas-droite au-dessus de la taskbar 48 ; Tiling =
        // haut-droite sous la barre 36 ; macOS-like = haut-droite.
        if self.style.anchored_bottom {
            layer.set_anchor(Anchor::BOTTOM | Anchor::RIGHT);
            layer.set_margin(0, self.style.margin_right, self.style.margin_bottom, 0);
        } else {
            layer.set_anchor(Anchor::TOP | Anchor::RIGHT);
            layer.set_margin(self.style.margin_top, self.style.margin_right, 0, 0);
        }
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        // Les clics ne sont reçus que sur les cartes : la marge d'ombre et
        // le reste de la surface laissent passer les clics.
        if let Ok(region) = Region::new(&self.compositor) {
            for (_, r) in &self.layout.rects {
                region.add(r.x, r.y, r.w, r.h);
            }
            layer
                .wl_surface()
                .set_input_region(Some(region.wl_region()));
        }
        if want != self.size {
            self.size = want;
            layer.set_size(want.0 as u32, want.1 as u32);
            layer.commit(); // le configure qui suit déclenche le dessin
        } else if self.configured {
            self.draw();
        } else {
            layer.commit();
        }
    }

    fn draw(&mut self) {
        let Some(layer) = self.layer.clone() else {
            return;
        };
        let (w, h) = self.size;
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
            .expect("création du buffer de notifications");
        canvas.fill(0);
        let screen = GLASS.screen();
        let kit = GLASS.kit();
        let origin = self.style.origin(screen, (w, h));
        {
            let mut p = CpuPainter::new_premul(canvas, w, h).with_glass(kit.as_deref(), origin);
            ui::paint_stack(
                &mut p,
                &self.theme,
                &self.layout,
                self.style.radius,
                self.center.toasts(),
                self.hover,
                now_ms(),
            );
        }
        layer.wl_surface().damage_buffer(0, 0, w, h);
        buffer
            .attach_to(layer.wl_surface())
            .expect("attach notifications");
        layer.commit();
    }

    fn note_output(&mut self, qh: &QueueHandle<Self>, output: &wl_output::WlOutput) {
        let Some(info) = self.output_state.info(output) else {
            return;
        };
        let size = info
            .logical_size
            .or_else(|| info.modes.iter().find(|m| m.current).map(|m| m.dimensions));
        if let Some((w, h)) = size {
            if GLASS.set_screen(w, h) && GLASS.kit().is_some() && self.layer.is_some() {
                self.apply(qh);
            }
        }
    }

    fn reload_config(&mut self, qh: &QueueHandle<Self>) {
        let (cfg, _) = yaor_config::DesktopConfig::load();
        self.theme = Theme::theme_for(cfg.profile.name, &cfg.theme);
        self.style = ToastStyle::for_profile(cfg.profile.name);
        GLASS.configure(
            &Theme::acrylic_for(cfg.profile.name, &cfg.theme),
            &cfg.wallpaper.path,
            cfg.wallpaper.fit == yaor_config::ImageFit::Cover,
        );
        eprintln!(
            "{PROG}: [{:.3}] thème rechargé (verre : {}, profil : {})",
            uptime(),
            if GLASS.kit().is_some() {
                "actif"
            } else {
                "plat"
            },
            cfg.profile.name.map(|p| p.as_str()).unwrap_or("aucun")
        );
        if self.layer.is_some() {
            self.apply(qh);
        }
    }

    /// Reçoit une notification décodée. `sender_id` : identifiant déjà
    /// attribué par le canal (D-Bus) ; `replaces` : l'émetteur remplace une
    /// notification existante (la spec veut qu'elle disparaisse sans
    /// `NotificationClosed`).
    fn receive(
        &mut self,
        qh: &QueueHandle<Self>,
        mut n: Notification,
        sender_id: Option<u64>,
        replaces: bool,
    ) {
        let now = now_ms();
        if n.created_ms == 0 {
            n.created_ms = now;
        }
        // Espace d'identifiants commun aux deux canaux dès que le bus est là.
        if let Some(id) = sender_id {
            n.id = id;
        } else if let Some(bus) = self.bus.as_ref() {
            n.id = bus.alloc_id() as u64;
        }
        if replaces {
            self.center.forget(n.id, now);
        }
        self.center.dnd = yaor_sys::dnd_enabled(&yaor_sys::runtime_dir());
        if let Err(e) = append_history(&self.dir, &n) {
            eprintln!("{PROG}: historique illisible/inscriptible : {e}");
        }
        let title = n.title.clone();
        let id = n.id;
        let pushed = if id != 0 {
            self.center.push_id(id, n, now)
        } else {
            self.center.push(n, now)
        };
        eprintln!(
            "{PROG}: [{:.3}] notification #{} « {} » ({})",
            uptime(),
            pushed.id,
            title,
            if pushed.shown {
                "affichée"
            } else if self.center.dnd {
                "ignorée : ne pas déranger"
            } else {
                "en file"
            }
        );
        if pushed.shown {
            self.apply(qh);
        }
    }
}

// --------------------------------------------------------------------- sctk

impl CompositorHandler for Daemon {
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

impl OutputHandler for Daemon {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, o: wl_output::WlOutput) {
        self.note_output(qh, &o);
    }
    fn update_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, o: wl_output::WlOutput) {
        self.note_output(qh, &o);
    }
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for Daemon {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl LayerShellHandler for Daemon {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        // Le compositor a retiré la surface : on repartira à la prochaine carte.
        self.layer = None;
        self.size = (0, 0);
        self.configured = false;
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        if configure.new_size.0 > 0 && configure.new_size.1 > 0 {
            self.size = (configure.new_size.0 as i32, configure.new_size.1 as i32);
        }
        self.configured = true;
        self.draw();
    }
}

impl PointerHandler for Daemon {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        let Some(layer) = self.layer.clone() else {
            return;
        };
        for ev in events {
            if &ev.surface != layer.wl_surface() {
                continue;
            }
            let (x, y) = (ev.position.0 as i32, ev.position.1 as i32);
            match ev.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    let h = ui::hit(&self.layout, x, y).map(|(id, _)| id);
                    if h != self.hover {
                        self.hover = h;
                        self.draw();
                    }
                }
                PointerEventKind::Leave { .. } => {
                    if self.hover.take().is_some() {
                        self.draw();
                    }
                }
                PointerEventKind::Press { button, .. } if button == BTN_LEFT => {
                    if let Some((id, _)) = ui::hit(&self.layout, x, y) {
                        // Action par défaut fournie par l'émetteur D-Bus,
                        // puis fermeture locale de la carte (raison 2).
                        let action = self.bus.as_ref().and_then(|b| b.action_for(id as u32));
                        self.center.dismiss(id, now_ms());
                        if let Some(bus) = self.bus.as_mut() {
                            if let Some(key) = action {
                                bus.emit_action(id as u32, &key);
                            }
                            bus.emit_closed(id as u32, REASON_DISMISSED);
                        }
                        self.hover = None;
                        self.apply(qh);
                    }
                }
                _ => {}
            }
        }
    }
}

impl SeatHandler for Daemon {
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
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

delegate_compositor!(Daemon);
delegate_output!(Daemon);
delegate_shm!(Daemon);
delegate_seat!(Daemon);
delegate_pointer!(Daemon);
delegate_layer!(Daemon);
delegate_registry!(Daemon);

impl ProvidesRegistryState for Daemon {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

// ------------------------------------------------------------------ boucle

fn poll(fds: &mut [libc::pollfd], timeout_ms: i32) {
    loop {
        // SAFETY : tableau de pollfd initialisés, longueur exacte.
        let n = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout_ms) };
        if n >= 0 {
            return;
        }
        if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            return;
        }
    }
}

fn main() -> std::process::ExitCode {
    eprintln!("{PROG}: [{:.3}] démarre {VERSION}", uptime());
    let dir = yaor_sys::runtime_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("{PROG}: répertoire {} impossible : {e}", dir.display());
        return std::process::ExitCode::FAILURE;
    }
    let sock = socket_path(&dir);
    let _ = std::fs::remove_file(&sock); // reste d'un démon mort
    let listener = match UnixListener::bind(&sock) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{PROG}: socket {} impossible : {e}", sock.display());
            return std::process::ExitCode::FAILURE;
        }
    };
    listener.set_nonblocking(true).ok();
    eprintln!("{PROG}: [{:.3}] écoute {}", uptime(), sock.display());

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
    let pool = SlotPool::new(360 * 300 * 4, &shm).expect("pool");

    let (cfg, _) = yaor_config::DesktopConfig::load();
    GLASS.configure(
        &Theme::acrylic_for(cfg.profile.name, &cfg.theme),
        &cfg.wallpaper.path,
        cfg.wallpaper.fit == yaor_config::ImageFit::Cover,
    );
    // Interface standard (ADR-032). Sans bus ou si mako tient déjà le nom,
    // le démon continue en YN1 : jamais d'échec de démarrage pour ça.
    let bus = match Server::install() {
        Ok(s) => {
            eprintln!(
                "{PROG}: [{:.3}] D-Bus : {} tenu",
                uptime(),
                yaor_notify::dbus::BUS_NAME
            );
            Some(s)
        }
        Err(e) => {
            eprintln!(
                "{PROG}: [{:.3}] D-Bus indisponible ({e}) : YN1 seul",
                uptime()
            );
            None
        }
    };
    let mut d = Daemon {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        compositor,
        layer_shell,
        pool,
        layer: None,
        size: (0, 0),
        configured: false,
        center: Center::new(),
        bus,
        layout: StackLayout {
            rects: Vec::new(),
            width: 0,
            height: 0,
        },
        style: ToastStyle::for_profile(cfg.profile.name),
        theme: Theme::theme_for(cfg.profile.name, &cfg.theme),
        dir,
        pointer: None,
        hover: None,
        exit: false,
    };
    let hup_tube = yaor_config::hup::install();
    eprintln!(
        "{PROG}: [{:.3}] prêt (verre : {})",
        uptime(),
        if GLASS.kit().is_some() {
            "actif"
        } else {
            "plat"
        }
    );

    while !d.exit {
        if event_queue.dispatch_pending(&mut d).is_err() {
            break;
        }
        let _ = conn.flush();
        let Some(guard) = event_queue.prepare_read() else {
            continue;
        };

        let timeout = match d.center.next_deadline() {
            Some(dl) => dl.saturating_sub(now_ms()).min(60_000) as i32,
            None => 60_000,
        };
        let bus_fd = d.bus.as_ref().map(|b| b.fd()).filter(|fd| *fd >= 0);
        let mut fds = vec![
            libc::pollfd {
                fd: guard.connection_fd().as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: listener.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let bus_index = bus_fd.map(|fd| {
            fds.push(libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            });
            fds.len() - 1
        });
        if let Some(t) = hup_tube {
            fds.push(libc::pollfd {
                fd: t,
                events: libc::POLLIN,
                revents: 0,
            });
        }
        poll(&mut fds, timeout);

        if fds[0].revents & libc::POLLIN != 0 {
            if guard.read().is_err() {
                break;
            }
        } else {
            drop(guard);
        }
        if event_queue.dispatch_pending(&mut d).is_err() {
            break;
        }
        // Appels D-Bus (ADR-032) : le callback a déjà répondu ; on traite
        // ici la politique d'affichage et l'historique.
        if bus_index.is_some_and(|i| fds[i].revents & (libc::POLLHUP | libc::POLLERR) != 0) {
            // Le bus a disparu : sans relâche, `poll` rendrait la main en
            // boucle. On repasse en YN1 seul, comme au démarrage sans bus.
            eprintln!("{PROG}: bus de session perdu : YN1 seul");
            d.bus = None;
        }
        let bus_ready = bus_index.is_some_and(|i| fds[i].revents & libc::POLLIN != 0);
        let incoming = if bus_ready {
            match d.bus.as_mut() {
                Some(bus) => {
                    bus.process();
                    bus.drain()
                }
                None => Vec::new(),
            }
        } else {
            Vec::new()
        };
        for inc in incoming {
            match inc {
                Incoming::Notify {
                    id, replaces, n, ..
                } => {
                    d.receive(&qh, n, Some(id as u64), replaces);
                }
                Incoming::Close { id } => {
                    let removed = d.center.forget(id as u64, now_ms());
                    if let Some(bus) = d.bus.as_mut() {
                        bus.emit_closed(id, REASON_CLOSED);
                    }
                    if removed {
                        d.apply(&qh);
                    }
                }
            }
        }
        if fds[1].revents & libc::POLLIN != 0 {
            while let Ok((mut s, _)) = listener.accept() {
                s.set_nonblocking(false).ok();
                s.set_read_timeout(Some(Duration::from_millis(100))).ok();
                let mut buf = String::new();
                let _ = (&mut s).take(65_536).read_to_string(&mut buf);
                for line in buf.lines().filter(|l| !l.is_empty()) {
                    match decode(line) {
                        Ok(n) => d.receive(&qh, n, None, false),
                        Err(e) => eprintln!("{PROG}: ligne refusée : {e}"),
                    }
                }
            }
        }
        if let Some(t) = hup_tube {
            if fds
                .last()
                .is_some_and(|f| f.fd == t && f.revents & libc::POLLIN != 0)
            {
                yaor_config::hup::drain(t);
                d.reload_config(&qh);
            }
        }
        // Expiration : `NotificationClosed` raison 1 pour chaque carte.
        let expired = d.center.expire(now_ms());
        if !expired.is_empty() {
            if let Some(bus) = d.bus.as_mut() {
                for id in expired {
                    bus.emit_closed(id as u32, REASON_EXPIRED);
                }
            }
            d.apply(&qh);
        }
        let _ = conn.flush();
    }
    let _ = std::fs::remove_file(&sock);
    eprintln!("{PROG}: [{:.3}] arrêt", uptime());
    std::process::ExitCode::SUCCESS
}
