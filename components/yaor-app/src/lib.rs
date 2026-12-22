//! Squelette des applications natives YAOR (voir `Cargo.toml`).

use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::time::{Duration, Instant};

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Surface as SctkSurface},
    delegate_compositor, delegate_keyboard, delegate_output, delegate_pointer, delegate_registry,
    delegate_seat, delegate_session_lock, delegate_shm, delegate_xdg_shell, delegate_xdg_window,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers},
        pointer::{PointerEvent as SctkPointer, PointerEventKind, PointerHandler},
        Capability, SeatHandler, SeatState,
    },
    session_lock::{
        SessionLock, SessionLockHandler, SessionLockState, SessionLockSurface,
        SessionLockSurfaceConfigure,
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
    delegate_noop,
    globals::registry_queue_init,
    protocol::{
        wl_data_device::WlDataDevice, wl_data_device_manager::WlDataDeviceManager,
        wl_data_offer::WlDataOffer, wl_data_source::WlDataSource, wl_keyboard, wl_output,
        wl_pointer, wl_seat, wl_shm, wl_surface,
    },
    Connection, Dispatch, Proxy, QueueHandle,
};
use yaor_ui::{CpuPainter, Painter, Theme};

pub use yaor_ui;

// ---------------------------------------------------------------------------
// Types d'événements, indépendants de sctk (les apps restent testables)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Backspace,
    Delete,
    Escape,
    Tab,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    F(u8),
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyInput {
    pub key: Key,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl KeyInput {
    pub fn plain(key: Key) -> KeyInput {
        KeyInput { key, ctrl: false, shift: false, alt: false }
    }
    pub fn ctrl(c: char) -> KeyInput {
        KeyInput { key: Key::Char(c), ctrl: true, shift: false, alt: false }
    }
    /// Texte saisi (caractère imprimable sans Ctrl/Alt), sinon `None`.
    pub fn text(&self) -> Option<char> {
        match self.key {
            Key::Char(c) if !self.ctrl && !self.alt && !c.is_control() => Some(c),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pointer {
    Press { x: i32, y: i32, button: u32 },
    Release { x: i32, y: i32, button: u32 },
    Motion { x: i32, y: i32 },
    /// Molette : décalage vertical/horizontal en pixels (haut = négatif).
    Scroll { x: i32, y: i32, dx: f64, dy: f64 },
}

pub const BTN_LEFT: u32 = 0x110;
pub const BTN_RIGHT: u32 = 0x111;

/// Effets demandés au squelette par l'application.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Reply {
    pub redraw: bool,
    /// Texte à placer dans le presse-papiers Wayland.
    pub copy: Option<String>,
    /// Demande le contenu du presse-papiers → `App::paste`.
    pub want_paste: bool,
    pub quit: bool,
    pub title: Option<String>,
    /// Demande le déverrouillage de la session (mode `App::session_lock`) —
    /// le shell appelle `SessionLock::unlock()` (unlock_and_destroy).
    pub unlock: bool,
}

impl Reply {
    pub fn redraw() -> Reply {
        Reply { redraw: true, ..Default::default() }
    }
    pub fn none() -> Reply {
        Reply::default()
    }
    /// Déverrouille la session (mode `App::session_lock`, lot J3) et
    /// redessine.
    pub fn unlock() -> Reply {
        Reply { unlock: true, redraw: true, ..Default::default() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sizes {
    pub min: (i32, i32),
    pub pref: (i32, i32),
}

/// Une application native.
pub trait App {
    fn app_id(&self) -> &'static str;
    fn title(&self) -> String;
    fn sizes(&self) -> Sizes;
    fn paint(&mut self, p: &mut dyn Painter, th: &Theme, w: i32, h: i32);
    fn pointer(&mut self, _e: Pointer, _w: i32, _h: i32) -> Reply {
        Reply::none()
    }
    fn key(&mut self, _k: KeyInput) -> Reply {
        Reply::none()
    }
    fn paste(&mut self, _text: &str) -> Reply {
        Reply::none()
    }
    /// Intervalle du tick périodique (rafraîchissement), sinon `None`.
    fn tick_interval(&self) -> Option<Duration> {
        None
    }
    fn tick(&mut self) -> Reply {
        Reply::none()
    }
    /// Pendant d'un redimensionnement.
    fn resized(&mut self, _w: i32, _h: i32) {}
    /// Mode verrou de session (lot J3 — `yaor-lock`) : le shell demande un
    /// verrou (ext-session-lock-v1) et lie la fenêtre comme surface de
    /// verrou — le compositor la dimensionne plein écran et lui route le
    /// clavier. Défaut `false` : aucune incidence sur les apps existantes
    /// (dialogues J1/J2). Sans le global côté compositor, la fenêtre
    /// normale subsiste (dégradation silencieuse, journalisée par le shell).
    fn session_lock(&self) -> bool {
        false
    }
    /// Verrou accordé (mode `session_lock`) — la surface de verrou est liée ;
    /// l'app peut dessiner.
    fn locked(&mut self) {}
    /// Verrou terminé sans `Reply::unlock` (déni du compositor, destruction)
    /// — l'app se retire en général.
    fn lock_finished(&mut self) {}
}

// ---------------------------------------------------------------------------
// Traduction des touches (pure, testée)
// ---------------------------------------------------------------------------

fn translate(keysym: Keysym, utf8: Option<&str>, m: Modifiers) -> KeyInput {
    let key = match keysym {
        Keysym::Return | Keysym::KP_Enter => Key::Enter,
        Keysym::BackSpace => Key::Backspace,
        Keysym::Delete | Keysym::KP_Delete => Key::Delete,
        Keysym::Escape => Key::Escape,
        Keysym::Tab | Keysym::ISO_Left_Tab => Key::Tab,
        Keysym::Left | Keysym::KP_Left => Key::Left,
        Keysym::Right | Keysym::KP_Right => Key::Right,
        Keysym::Up | Keysym::KP_Up => Key::Up,
        Keysym::Down | Keysym::KP_Down => Key::Down,
        Keysym::Home | Keysym::KP_Home => Key::Home,
        Keysym::End | Keysym::KP_End => Key::End,
        Keysym::Page_Up | Keysym::KP_Page_Up => Key::PageUp,
        Keysym::Page_Down | Keysym::KP_Page_Down => Key::PageDown,
        k if (Keysym::F1.raw()..=Keysym::F12.raw()).contains(&k.raw()) => {
            Key::F((k.raw() - Keysym::F1.raw() + 1) as u8)
        }
        k => {
            // Avec Ctrl, utf8 vaut un caractère de contrôle : on retombe sur
            // le keysym (lettre minuscule) pour reconnaître Ctrl+C, etc.
            let from_sym = k.key_char().filter(|c| !c.is_control());
            let from_utf8 = utf8.and_then(|s| s.chars().next()).filter(|c| !c.is_control());
            match (from_utf8, from_sym) {
                (Some(c), _) => Key::Char(c),
                (None, Some(c)) => Key::Char(c.to_ascii_lowercase()),
                _ => Key::Other,
            }
        }
    };
    KeyInput { key, ctrl: m.ctrl, shift: m.shift, alt: m.alt }
}

fn is_modifier(k: Keysym) -> bool {
    matches!(
        k,
        Keysym::Shift_L
            | Keysym::Shift_R
            | Keysym::Control_L
            | Keysym::Control_R
            | Keysym::Alt_L
            | Keysym::Alt_R
            | Keysym::Super_L
            | Keysym::Super_R
            | Keysym::Caps_Lock
            | Keysym::Num_Lock
            | Keysym::ISO_Level3_Shift
    )
}

/// Nettoyage d'un texte collé : fins de ligne unifiées, caractères de
/// contrôle (hors tabulation et saut de ligne) retirés.
pub fn sanitize_paste(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw)
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
        .collect()
}

// ---------------------------------------------------------------------------
// Boucle d'exécution
// ---------------------------------------------------------------------------

const REPEAT_DELAY: Duration = Duration::from_millis(400);
const REPEAT_RATE: Duration = Duration::from_millis(33);

struct Shell<A: App> {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    pool: SlotPool,
    window: Window,
    qh: QueueHandle<Shell<A>>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    width: i32,
    height: i32,
    sizes: Sizes,
    first_configure: bool,
    exit: bool,
    /// Un déverrouillage de session a été demandé (mode session_lock) —
    /// la sortie fera un aller-retour `roundtrip()` pour que le
    /// compositor traite `unlock_and_destroy` AVANT la fermeture de la
    /// connexion (motif de l'exemple sctk `session_lock` : sans cela la
    /// déconnexion peut jeter la requête en vol — lot J3).
    unlocked: bool,
    mods: Modifiers,
    ptr: (i32, i32),
    repeat: Option<(Keysym, KeyInput, Instant)>,
    theme: Theme,
    app: A,
    // presse-papiers
    data_manager: Option<WlDataDeviceManager>,
    data_device: Option<WlDataDevice>,
    clip: Option<(WlDataSource, String)>,
    paste_offer: Option<WlDataOffer>,
    paste_mimes: Vec<String>,
    // verrou de session (lot J3 — mode App::session_lock)
    /// Lien du global — jamais lu : le dispatch sctk passe par le shell,
    /// l'instance sert à tenir vivant le proxy du manager (sa destruction
    /// détruirait l'objet protocole côté compositor).
    #[allow(dead_code)]
    lock_state: Option<SessionLockState>,
    /// Verrou demandé — DOIT être conservé vivant : son `Drop` envoie
    /// `destroy` (erreur protocole s'il est verrouillé sans `unlock`).
    lock: Option<SessionLock>,
    /// Surface de verrou (liée à `lock_raw`) — conservée pour sa durée de
    /// vie (son `Drop` détruit l'objet protocole).
    lock_surface: Option<SessionLockSurface>,
    /// Taille imposée par le compositor à la surface de verrou (plein écran)
    /// — un configure xdg ultérieur ne doit pas la réduire.
    lock_size: Option<(i32, i32)>,
    /// Surface dédiée au verrou (mode verrou) : la surface de la fenêtre
    /// xdg **ne peut pas** servir de surface de verrou — une wl_surface
    /// porte un rôle unique (la fenêtre porte déjà `xdg_surface` : erreur
    /// protocole 2 « Surface already has a role »). Consommée par
    /// `create_lock_surface` à l'octroi du verrou, puis cible du dessin.
    /// `None` hors mode verrou (ou en dégradation sans global).
    lock_raw: Option<wl_surface::WlSurface>,
}

impl<A: App + 'static> Shell<A> {
    fn draw(&mut self) {
        let (w, h) = (self.width, self.height);
        if w <= 0 || h <= 0 {
            return;
        }
        // Mode verrou : la fenêtre xdg reste non committée (invisible) et
        // la surface de verrou ne doit recevoir aucun buffer avant le
        // premier ack_configure (erreur protocole CommitBeforeFirstAck),
        // ni une taille autre que celle du configure
        // (DimensionsMismatch) — pas de frame avant le premier configure
        // (sctk ack avant d'appeler le handler, qui dessine ensuite).
        if self.lock_raw.is_some() && self.lock_size.is_none() {
            return;
        }
        let need = (w * h * 4) as usize;
        if self.pool.len() < need {
            let _ = self.pool.resize(need);
        }
        let Ok((buffer, canvas)) = self.pool.create_buffer(w, h, w * 4, wl_shm::Format::Argb8888)
        else {
            return;
        };
        {
            let mut p = CpuPainter::new(canvas, w, h);
            p.fill_rect(yaor_ui::Rect { x: 0, y: 0, w, h }, self.theme.panel_bg);
            self.app.paint(&mut p, &self.theme, w, h);
        }
        // Cible du dessin : la surface dédiée au verrou (mode verrou,
        // configurée) ou la surface de la fenêtre (mode normal).
        let target: &wl_surface::WlSurface = match &self.lock_raw {
            Some(raw) => raw,
            None => self.window.wl_surface(),
        };
        target.damage_buffer(0, 0, w, h);
        if buffer.attach_to(target).is_ok() {
            match &self.lock_raw {
                Some(raw) => raw.commit(),
                None => self.window.commit(),
            }
        }
    }

    fn reload_theme(&mut self) {
        let (cfg, _) = yaor_config::DesktopConfig::load();
        self.theme = Theme::theme_for(cfg.profile.name, &cfg.theme);
        self.draw();
    }

    fn apply(&mut self, r: Reply) {
        if let Some(t) = r.title {
            self.window.set_title(t);
        }
        if let Some(text) = r.copy {
            self.copy(text);
        }
        if r.want_paste {
            if let Some(text) = self.read_paste() {
                let r2 = self.app.paste(&text);
                // pas de récursion de copie/collage : on n'applique que le visuel
                if r2.redraw {
                    self.draw();
                }
            }
        }
        if r.unlock {
            // Déverrouillage de la session (mode session_lock) : taken()
            // évite un second destroy ; l'évènement finished() suivra.
            // `unlocked` déclenchera le roundtrip de synchronisation à la
            // sortie (voir plus bas) — le compositor doit traiter
            // `unlock_and_destroy` avant la fermeture de la connexion.
            self.unlocked = true;
            if let Some(lock) = self.lock.take() {
                lock.unlock();
            }
        }
        if r.quit {
            self.exit = true;
        }
        // Pas de redessin quand on déverrouille : la surface de verrou
        // est en train de mourir (unlock_and_destroy) — un commit dessus
        // viserait un objet détruit côté serveur (erreur protocole).
        if r.redraw && !r.unlock {
            self.draw();
        }
    }

    fn copy(&mut self, text: String) {
        let (Some(mgr), Some(dev)) = (self.data_manager.clone(), self.data_device.clone()) else {
            return;
        };
        let source = mgr.create_data_source(&self.qh, ());
        source.offer("text/plain;charset=utf-8".to_string());
        dev.set_selection(Some(&source), 0);
        self.clip = Some((source, text));
    }

    fn read_paste(&mut self) -> Option<String> {
        let offer = self.paste_offer.clone()?;
        let mime = self
            .paste_mimes
            .iter()
            .find(|m| m.as_str() == "text/plain;charset=utf-8")
            .or_else(|| self.paste_mimes.iter().find(|m| m.as_str() == "text/plain"))
            .or_else(|| self.paste_mimes.iter().find(|m| m.starts_with("text/plain")))
            .cloned()?;
        let mut fds = [0 as RawFd; 2];
        // SAFETY : deux entiers pour pipe, fds fermés par OwnedFd.
        if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
            return None;
        }
        let reader = unsafe { OwnedFd::from_raw_fd(fds[0]) };
        {
            let writer = unsafe { OwnedFd::from_raw_fd(fds[1]) };
            offer.receive(mime, writer.as_fd());
        }
        // `receive` doit partir au serveur avant que la source n'écrive.
        let _ = self.window.wl_surface().backend().upgrade().map(|b| Connection::from_backend(b).flush());
        let mut text = Vec::new();
        let mut buf = [0u8; 8192];
        const CAP: usize = 4 * 1024 * 1024;
        while text.len() < CAP {
            let mut pfd = libc::pollfd { fd: reader.as_raw_fd(), events: libc::POLLIN, revents: 0 };
            // SAFETY : un pollfd valide.
            if unsafe { libc::poll(&mut pfd, 1, 300) } <= 0 {
                break;
            }
            // SAFETY : lecture dans un tampon local.
            let n = unsafe {
                libc::read(reader.as_raw_fd(), buf.as_mut_ptr() as *mut std::os::raw::c_void, buf.len())
            };
            if n <= 0 {
                break;
            }
            text.extend_from_slice(&buf[..n as usize]);
        }
        (!text.is_empty()).then(|| sanitize_paste(&text))
    }
}

impl<A: App + 'static> CompositorHandler for Shell<A> {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl<A: App + 'static> OutputHandler for Shell<A> {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl<A: App + 'static> ShmHandler for Shell<A> {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl<A: App + 'static> PointerHandler for Shell<A> {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[SctkPointer]) {
        for ev in events {
            // Nos surfaces : la fenêtre (mode normal) ou la surface
            // dédiée au verrou (mode verrou).
            let own = &ev.surface == self.window.wl_surface()
                || self.lock_raw.as_ref().is_some_and(|raw| raw == &ev.surface);
            if !own {
                continue;
            }
            let (x, y) = (ev.position.0 as i32, ev.position.1 as i32);
            self.ptr = (x, y);
            let p = match ev.kind {
                PointerEventKind::Press { button, .. } => Some(Pointer::Press { x, y, button }),
                PointerEventKind::Release { button, .. } => Some(Pointer::Release { x, y, button }),
                PointerEventKind::Motion { .. } => Some(Pointer::Motion { x, y }),
                PointerEventKind::Axis { vertical, horizontal, .. } => {
                    let (dy, dx) = (vertical.absolute, horizontal.absolute);
                    (dy != 0.0 || dx != 0.0).then_some(Pointer::Scroll { x, y, dx, dy })
                }
                _ => None,
            };
            if let Some(p) = p {
                let r = self.app.pointer(p, self.width, self.height);
                self.apply(r);
            }
        }
    }
}

impl<A: App + 'static> KeyboardHandler for Shell<A> {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {}
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {
        self.repeat = None;
    }
    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        if is_modifier(event.keysym) {
            return;
        }
        let k = translate(event.keysym, event.utf8.as_deref(), self.mods);
        if k.key == Key::Other {
            return;
        }
        self.repeat = Some((event.keysym, k.clone(), Instant::now() + REPEAT_DELAY));
        let r = self.app.key(k);
        self.apply(r);
    }
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        if self.repeat.as_ref().is_some_and(|(s, _, _)| *s == event.keysym) {
            self.repeat = None;
        }
    }
    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, m: Modifiers, _: u32) {
        self.mods = m;
    }
}

impl<A: App + 'static> SeatHandler for Shell<A> {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: wl_seat::WlSeat) {
        if self.data_device.is_none() {
            if let Some(mgr) = &self.data_manager {
                self.data_device = Some(mgr.get_data_device(&seat, &self.qh, ()));
            }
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
            self.repeat = None;
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl<A: App + 'static> WindowHandler for Shell<A> {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window) {
        self.exit = true;
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window, c: WindowConfigure, _: u32) {
        if self.lock_size.is_some() {
            // Surface de verrou : la taille est imposée par le compositor
            // (configure ext-session-lock, plein écran) — un configure xdg
            // ultérieur ne doit pas la réduire.
            return;
        }
        if let Some(w) = c.new_size.0 {
            self.width = (w.get() as i32).max(self.sizes.min.0);
        }
        if let Some(h) = c.new_size.1 {
            self.height = (h.get() as i32).max(self.sizes.min.1);
        }
        if self.first_configure {
            self.first_configure = false;
        }
        self.app.resized(self.width, self.height);
        self.draw();
    }
}

impl<A: App + 'static> SessionLockHandler for Shell<A> {
    /// Verrou accordé : on lie la fenêtre comme surface de verrou sur la
    /// première sortie (v1 — les autres sorties restent noires, gérées par
    /// le compositor ; multi-écran : J4+), puis l'app dessine.
    fn locked(&mut self, _: &Connection, _: &QueueHandle<Self>, session_lock: SessionLock) {
        self.lock = Some(session_lock.clone());
        // La surface de verrou est construite depuis la surface dédiée —
        // la surface de la fenêtre xdg porte déjà le rôle xdg_surface
        // (un rôle unique par surface : erreur protocole 2).
        if let (Some(output), Some(raw)) =
            (self.output_state.outputs().next(), self.lock_raw.clone())
        {
            self.lock_surface = Some(session_lock.create_lock_surface(
                SctkSurface::from(raw),
                &output,
                &self.qh,
            ));
        }
        self.app.locked();
        // Pas de dessin ici : le premier configure doit arriver d'abord —
        // un buffer avant le premier ack_configure est une erreur
        // protocole CommitBeforeFirstAck. Le handler configure (appelé
        // après l'ack par sctk) dessine.
    }

    /// Verrou terminé sans `unlock` (déni, destruction) — l'app décide
    /// (typiquement : se retirer).
    fn finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {
        self.lock = None;
        // La surface de verrou est éteinte : les cibles de dessin sont
        // invalidées (le garde de draw() suspend alors les frames).
        self.lock_surface = None;
        self.lock_size = None;
        self.app.lock_finished();
    }

    /// Configure de la surface de verrou : taille imposée par le
    /// compositor (plein écran) — on redimensionne et on redessine.
    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: SessionLockSurface,
        configure: SessionLockSurfaceConfigure,
        _: u32,
    ) {
        let (w, h) = (configure.new_size.0 as i32, configure.new_size.1 as i32);
        if w > 0 && h > 0 {
            self.lock_size = Some((w, h));
            self.width = w;
            self.height = h;
            self.app.resized(w, h);
            self.draw();
        }
    }
}

delegate_compositor!(@<A: App + 'static> Shell<A>);
delegate_output!(@<A: App + 'static> Shell<A>);
delegate_shm!(@<A: App + 'static> Shell<A>);
delegate_seat!(@<A: App + 'static> Shell<A>);
delegate_pointer!(@<A: App + 'static> Shell<A>);
delegate_keyboard!(@<A: App + 'static> Shell<A>);
delegate_session_lock!(@<A: App + 'static> Shell<A>);
delegate_xdg_shell!(@<A: App + 'static> Shell<A>);
delegate_xdg_window!(@<A: App + 'static> Shell<A>);
delegate_registry!(@<A: App + 'static> Shell<A>);
delegate_noop!(@<A: App + 'static> Shell<A>: WlDataDeviceManager);

impl<A: App + 'static> ProvidesRegistryState for Shell<A> {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

impl<A: App + 'static> Dispatch<WlDataDevice, ()> for Shell<A> {
    fn event(state: &mut Self, _: &WlDataDevice, event: wayland_client::protocol::wl_data_device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wayland_client::protocol::wl_data_device::Event::DataOffer { id } = event {
            state.paste_offer = Some(id);
            state.paste_mimes.clear();
        }
    }
    wayland_client::event_created_child!(Shell<A>, WlDataDevice, [
        wayland_client::protocol::wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ()),
    ]);
}

impl<A: App + 'static> Dispatch<WlDataOffer, ()> for Shell<A> {
    fn event(state: &mut Self, offer: &WlDataOffer, event: wayland_client::protocol::wl_data_offer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wayland_client::protocol::wl_data_offer::Event::Offer { mime_type } = event {
            if state.paste_offer.as_ref().is_some_and(|o| o.id() == offer.id()) {
                state.paste_mimes.push(mime_type);
            }
        }
    }
}

impl<A: App + 'static> Dispatch<WlDataSource, ()> for Shell<A> {
    fn event(state: &mut Self, _: &WlDataSource, event: wayland_client::protocol::wl_data_source::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wayland_client::protocol::wl_data_source::Event::Send { mime_type, fd } => {
                if mime_type.starts_with("text/plain") {
                    if let Some((_, text)) = state.clip.as_ref() {
                        // SAFETY : fd fourni par le compositor ; écriture
                        // partielle bouclée, non bloquante (lecteur mort : pas de gel).
                        unsafe {
                            libc::fcntl(fd.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK);
                            let mut off = 0;
                            while off < text.len() {
                                let n = libc::write(
                                    fd.as_raw_fd(),
                                    text[off..].as_ptr() as *const std::os::raw::c_void,
                                    text.len() - off,
                                );
                                if n <= 0 {
                                    break;
                                }
                                off += n as usize;
                            }
                        }
                    }
                }
            }
            wayland_client::protocol::wl_data_source::Event::Cancelled => {
                state.clip = None;
            }
            _ => {}
        }
    }
}

/// Lance l'application : crée la fenêtre, boucle d'événements, SIGHUP
/// (thème), répétition des touches, tick périodique, presse-papiers.
pub fn run<A: App + 'static>(app: A) -> std::process::ExitCode {
    let prog = app.app_id();
    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{prog}: connexion wayland impossible : {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let (globals, mut queue) = registry_queue_init(&conn).expect("registry");
    let qh = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).expect("wl_compositor");
    let shm = Shm::bind(&globals, &qh).expect("wl_shm");
    let xdg = XdgShell::bind(&globals, &qh).expect("xdg_shell");
    let sizes = app.sizes();
    let pool = SlotPool::new((sizes.pref.0 * sizes.pref.1 * 4) as usize, &shm).expect("pool");
    let surface = compositor.create_surface(&qh);
    let window = xdg.create_window(surface, WindowDecorations::RequestServer, &qh);
    window.set_app_id(prog);
    window.set_title(app.title());
    window.set_min_size(Some((sizes.min.0 as u32, sizes.min.1 as u32)));

    let data_manager = globals.bind::<WlDataDeviceManager, Shell<A>, ()>(&qh, 1..=3, ()).ok();
    // Mode verrou de session (lot J3) : demande immédiate du verrou. Le
    // SessionLock rendu doit vivre jusqu'au déverrouillage (son Drop envoie
    // destroy) — il est conservé dans le shell ; l'évènement locked() en
    // transmettra une copie au handler. Global absent (compositor sans
    // ext-session-lock) : dégradation en fenêtre normale, journalisée.
    //
    // La surface de la fenêtre xdg ne peut PAS devenir la surface de
    // verrou — une wl_surface porte un rôle unique (la fenêtre porte déjà
    // `xdg_surface` : erreur protocole 2 « Surface already has a role »).
    // Le verrou dessine donc sur une surface dédiée, et la fenêtre reste
    // non committée (invisible — elle n'atteint jamais la taskbar) ; elle
    // n'est committée que sur le chemin de dégradation.
    let (lock_state, lock, lock_raw) = if app.session_lock() {
        let state = SessionLockState::new(&globals, &qh);
        match state.lock(&qh) {
            Ok(l) => (Some(state), Some(l), Some(compositor.create_surface(&qh))),
            Err(e) => {
                eprintln!("{prog}: verrou de session indisponible : {e}");
                (Some(state), None, None)
            }
        }
    } else {
        (None, None, None)
    };
    if lock_raw.is_none() {
        // Mode normal ou dégradation : la fenêtre est la surface visible.
        window.commit();
    }
    let (cfg, _) = yaor_config::DesktopConfig::load();
    let mut sh = Shell {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        pool,
        window,
        qh: qh.clone(),
        pointer: None,
        keyboard: None,
        width: sizes.pref.0,
        height: sizes.pref.1,
        sizes,
        first_configure: true,
        exit: false,
        unlocked: false,
        mods: Modifiers::default(),
        ptr: (0, 0),
        repeat: None,
        theme: Theme::theme_for(cfg.profile.name, &cfg.theme),
        app,
        data_manager,
        data_device: None,
        clip: None,
        paste_offer: None,
        paste_mimes: Vec::new(),
        lock_state,
        lock,
        lock_surface: None,
        lock_size: None,
        lock_raw,
    };
    let _ = (compositor, xdg); // gardés vivants par les proxys Wayland
    // sctk n'appelle pas new_seat pour les sièges déjà annoncés.
    if sh.data_device.is_none() {
        if let (Some(mgr), Some(seat)) = (&sh.data_manager, sh.seat_state.seats().next()) {
            sh.data_device = Some(mgr.get_data_device(&seat, &qh, ()));
        }
    }

    let hup = yaor_config::hup::install();
    let mut next_tick = sh.app.tick_interval().map(|d| Instant::now() + d);
    while !sh.exit {
        if queue.dispatch_pending(&mut sh).is_err() {
            eprintln!("{prog}: connexion wayland perdue — sortie");
            break;
        }
        let _ = conn.flush();
        if sh.exit {
            break;
        }
        let Some(guard) = queue.prepare_read() else { continue };

        // Prochaine échéance : tick, répétition de touche.
        let now = Instant::now();
        let mut due: Option<Instant> = next_tick;
        if let Some((_, _, t)) = &sh.repeat {
            due = Some(due.map_or(*t, |d| d.min(*t)));
        }
        let timeout_ms: i32 = match due {
            Some(d) => d.saturating_duration_since(now).as_millis().min(60_000) as i32,
            None => -1,
        };
        let mut fds = [
            libc::pollfd { fd: conn.backend().poll_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 },
            libc::pollfd { fd: hup.unwrap_or(-1), events: libc::POLLIN, revents: 0 },
        ];
        // SAFETY : deux pollfd initialisés (un fd négatif est ignoré).
        let n = unsafe { libc::poll(fds.as_mut_ptr(), 2, timeout_ms) };
        if n > 0 && fds[0].revents & libc::POLLIN != 0 {
            match guard.read() {
                Ok(_) => {}
                Err(wayland_client::backend::WaylandError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => break,
            }
        } else {
            drop(guard);
        }
        if let (Some(t), true) = (hup, n > 0 && fds[1].revents & libc::POLLIN != 0) {
            yaor_config::hup::drain(t);
            sh.reload_theme();
        }
        let now = Instant::now();
        if let (Some(t), Some(iv)) = (next_tick, sh.app.tick_interval()) {
            if now >= t {
                next_tick = Some(now + iv);
                let r = sh.app.tick();
                sh.apply(r);
            }
        } else {
            next_tick = sh.app.tick_interval().map(|d| now + d);
        }
        if let Some((sym, k, t)) = sh.repeat.clone() {
            if now >= t {
                sh.repeat = Some((sym, k.clone(), now + REPEAT_RATE));
                let r = sh.app.key(k);
                sh.apply(r);
            }
        }
    }
    // Sortie : les requêtes en attente doivent être TRAITÉES par le
    // compositor avant la fermeture de la connexion.
    //
    // Déverrouillage de session (mode session_lock, lot J3) :
    // `unlock_and_destroy` est mis en file par `apply()` (résultat PAM,
    // chemin du tick). Un simple `flush()` le transmet mais ne garantit
    // pas son traitement : le client peut fermer la connexion avant que
    // le compositor ne l'ait lue — la déconnexion jette alors la requête
    // en vol et la session resterait verrouillée (rattrapée seulement
    // par la garde anti-session figée). Le motif de l'exemple sctk
    // `session_lock` est explicite : `roundtrip()` — un `wl_display.sync`
    // dont le callback du serveur n'arrive qu'APRÈS le traitement, par
    // ordre, de tout ce qui précède. On synchronise donc la connexion
    // (aller-retour bloquant, quelques millisecondes) avant d'éteindre.
    // Les autres apps : simple flush (aucune requête critique à
    // synchroniser — pas de changement de comportement).
    if sh.unlocked {
        // Résultat ignoré sciemment : une connexion déjà rompue rend
        // roundtrip() en erreur, sans que la sortie doive pour autant
        // échouer (la garde anti-session du compositor prend le relais).
        let _ = conn.roundtrip();
    } else {
        let _ = conn.flush();
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collage_nettoye_controles_et_fins_de_ligne() {
        assert_eq!(sanitize_paste(b"a\r\nb\rc\x1b[31m\td"), "a\nb\nc[31m\td");
        assert_eq!(sanitize_paste("é€\u{7}x".as_bytes()), "é€x");
    }

    #[test]
    fn traduction_des_touches() {
        let none = Modifiers::default();
        assert_eq!(translate(Keysym::Return, None, none).key, Key::Enter);
        assert_eq!(translate(Keysym::Left, None, none).key, Key::Left);
        assert_eq!(translate(Keysym::F5, None, none).key, Key::F(5));
        assert_eq!(translate(Keysym::a, Some("a"), none).key, Key::Char('a'));
        let ctrl = Modifiers { ctrl: true, ..Default::default() };
        let k = translate(Keysym::c, Some("\u{3}"), ctrl);
        assert_eq!((k.key, k.ctrl), (Key::Char('c'), true), "Ctrl+C via le keysym");
        assert_eq!(translate(Keysym::eacute, Some("é"), none).key, Key::Char('é'));
        assert_eq!(translate(Keysym::XF86_AudioMute, None, none).key, Key::Other);
    }

    #[test]
    fn texte_saisi_exclut_ctrl_et_controles() {
        assert_eq!(KeyInput::plain(Key::Char('x')).text(), Some('x'));
        assert_eq!(KeyInput::ctrl('x').text(), None);
        assert_eq!(KeyInput::plain(Key::Enter).text(), None);
    }

    #[test]
    fn modificateurs_ne_repetent_pas() {
        assert!(is_modifier(Keysym::Shift_L) && is_modifier(Keysym::Control_R));
        assert!(!is_modifier(Keysym::a));
    }
}
