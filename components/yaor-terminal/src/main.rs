// yaor-terminal — terminal natif YAOR (ADR-034 : remplace le rôle
// `terminal` — rio — à parité). Fenêtre xdg-shell régulière (SSD du
// compositor), grille VT (vt.rs, pure) peinte au rastérisateur yaor-ui,
// police JetBrains Mono rasterisée par ab_glyph (font.rs, hors-ligne).
//
// PTY : forkpty (glibc), shell interactif ($SHELL ou /bin/sh). Boucle :
// poll(wayland, master) — sortie du shell parsée + redessinée,
// événements Wayland dispatchés. Redimensionnement : TIOCSWINSZ +
// SIGWINCH au shell.
//
// Clavier : texte UTF-8, Ctrl+lettre (octets de contrôle), Retour,
// BackSpace, Tab, Échap, flèches/origines/pages (séquences CSI),
// F1-F12. Accords du terminal : Ctrl+Maj+C (copie de la sélection),
// Ctrl+Maj+V (collage de la presse-papiers Wayland).
//
// Journal : stderr préfixé « yaor-terminal: » (jetons QA courts).
// app_id « yaor-terminal » (tuile-glyphe Terminal dans le socle).

mod font;
mod vt;

use std::os::fd::{AsFd, AsRawFd, FromRawFd, RawFd};
use std::os::raw::c_char;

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
    delegate_noop,
    globals::registry_queue_init,
    protocol::{
        wl_data_device::WlDataDevice, wl_data_device_manager::WlDataDeviceManager,
        wl_data_offer::WlDataOffer, wl_data_source::WlDataSource, wl_keyboard, wl_output,
        wl_pointer, wl_seat, wl_shm, wl_surface,
    },
    Connection, Dispatch, Proxy, QueueHandle,
};
use yaor_config::Profile;
use yaor_ui::{CpuPainter, Painter};

use vt::{Vt, DEFAULT_BG};

/// Style du terminal selon le profil : marge intérieure et fond.
/// Classique : fond `#17171D` (surface fenêtre, pad 8) ; macOS-like :
/// contenu `#0F0F13` (pad 10) ; Tiling : `#0C0C10` (jetons Tiling).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ShellStyle {
    pad: i32,
    bg: u32,
}

impl ShellStyle {
    fn for_profile(profile: Option<Profile>) -> Self {
        match profile {
            Some(Profile::Macos) => Self {
                pad: 10,
                bg: 0xFF0F_0F13,
            },
            Some(Profile::Tiling) => Self {
                pad: 8,
                bg: 0xFF0C_0C10,
            },
            Some(Profile::Classic) | None => Self {
                pad: PAD,
                bg: DEFAULT_BG,
            },
        }
    }
}

impl ShellStyle {
    /// Style du profil ; avec le Caméléon, le fond vient de la palette
    /// dérivée du fond d'écran (même rôle de surface que dans le profil).
    fn for_config(cfg: &yaor_config::DesktopConfig) -> Self {
        let mut s = Self::for_profile(cfg.profile.name);
        if cfg.theme.is_chameleon() {
            let th = yaor_ui::Theme::from_config(&cfg.theme);
            s.bg = match cfg.profile.name {
                Some(Profile::Macos) => th.surface_content,
                Some(Profile::Tiling) => th.panel_bg,
                _ => th.surface,
            };
        }
        s
    }

    /// Couleurs du terminal : palette ANSI accordée au thème avec le
    /// Caméléon, valeurs d'usine sinon.
    fn colors(&self, cfg: &yaor_config::DesktopConfig) -> vt::Colors {
        if cfg.theme.is_chameleon() {
            let th = yaor_ui::Theme::from_config(&cfg.theme);
            vt::Colors::from_theme(self.bg, th.text_fg, th.accent, th.light)
        } else {
            vt::Colors::DEFAULT
        }
    }
}

const PROG: &str = "yaor-terminal";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const APP_ID: &str = "yaor-terminal";

/// Marge intérieure (cellules de chaque côté) — planches tiling : les
/// panneaux respirent.
const PAD: i32 = 8;
/// Bouton gauche (code brut — sélection à la souris).
const BTN_LEFT: u32 = 0x110;
/// Taille de police (px) — JetBrains Mono.
const FONT_SIZE: f32 = 14.0;
/// Cellules de repli si la police TTF est absente (police bitmap
/// embarquée yaor-ui — rendu dégradé journalisé, jamais silencieux).
const FALLBACK_CELL: (i32, i32) = (8, 16);
/// Chemins de la police (image live d'abord).
const FONT_PATHS: [&str; 2] = [
    "/usr/share/fonts/jetbrains-mono/JetBrainsMonoVariable.ttf",
    "/usr/share/fonts/jetbrains-mono/JetBrainsMono-Regular.ttf",
];

// `forkpty` (glibc/pty.h) — non déclaré par la crate libc.
extern "C" {
    fn forkpty(
        amaster: *mut RawFd,
        aname: *mut c_char,
        termp: *const std::os::raw::c_void,
        winp: *const libc::winsize,
    ) -> libc::pid_t;
}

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
    seat_object: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    #[allow(dead_code)]
    keyboard: Option<wl_keyboard::WlKeyboard>,
    /// Presse-papiers Wayland (palier 2) : manager + device du siège,
    /// source en attente d'envoi (la sélection copie), drag en cours.
    qh: QueueHandle<Self>,
    data_manager: Option<WlDataDeviceManager>,
    data_device: Option<WlDataDevice>,
    clip: Option<(WlDataSource, String)>,
    /// Presse-papiers en réception (Ctrl+Maj+V) : dernière offre de la
    /// sélection et ses types mime proposés.
    paste_offer: Option<WlDataOffer>,
    paste_mimes: Vec<String>,
    dragging: bool,
    /// Redessin en attente (bridage par frame — revue 16/12/2026 M2 :
    /// un `cat` volumineux ne déclenche qu'un commit par passe du
    /// compositeur, pas un par tranche de 8 Ko du pty).
    dirty: bool,
    /// Grille + machine VT.
    term: Vt,
    /// Police monospace (None : repli police bitmap, journalisé).
    mono: Option<font::MonoFont>,
    cell_w: i32,
    cell_h: i32,
    /// Style selon le profil courant (marge + fond) — rechargé au SIGHUP.
    style: ShellStyle,
    profile: Option<Profile>,
    /// PTY : fd maître + pid du shell.
    master: RawFd,
    pid: libc::pid_t,
    mods: Modifiers,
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
            .expect("création du tampon du terminal");
        // Champs distincts passés séparément (le tampon emprunte le
        // pool — `self` entier serait un double emprunt).
        paint(
            canvas,
            w,
            h,
            &mut self.term,
            &mut self.mono,
            self.cell_w,
            self.cell_h,
            self.style.pad,
            self.style.bg,
        );
        self.window.wl_surface().damage_buffer(0, 0, w, h);
        buffer
            .attach_to(self.window.wl_surface())
            .expect("attach du tampon du terminal");
        self.window.commit();
    }

    /// Redimensionne la grille + le PTY aux dimensions courantes.
    fn resize_to_window(&mut self) {
        let w = self.width as i32;
        let h = self.height as i32;
        let cols = ((w - 2 * self.style.pad) / self.cell_w).max(1);
        let rows = ((h - 2 * self.style.pad) / self.cell_h).max(1);
        if (cols as usize, rows as usize) == (self.term.grid.cols, self.term.grid.rows) {
            return;
        }
        self.term.grid.resize(cols as usize, rows as usize);
        // Taille du PTY : TIOCSWINSZ suffit — le noyau envoie déjà
        // SIGWINCH au processus de premier plan du pty (test empirique,
        // revue 16/12/2026 L2 : le kill explicite était redondant).
        let ws = libc::winsize {
            ws_row: rows as u16,
            ws_col: cols as u16,
            ws_xpixel: w as u16,
            ws_ypixel: h as u16,
        };
        // SAFETY : ioctl sur le fd maître qu'on possède.
        unsafe { libc::ioctl(self.master, libc::TIOCSWINSZ, &ws) };
    }

    /// Recharge le profil (SIGHUP relayé par le compositor) : marge et
    /// fond suivent le profil, la grille est recalculée.
    fn reload(&mut self) {
        let (cfg, _) = yaor_config::DesktopConfig::load();
        self.profile = cfg.profile.name;
        self.style = ShellStyle::for_config(&cfg);
        // Couleurs à chaud : le contenu déjà affiché suit le nouveau thème.
        let (old, new) = (vt::colors(), self.style.colors(&cfg));
        if old != new {
            vt::set_colors(new);
            self.term.grid.retheme(&old, &new);
        }
        eprintln!(
            "{PROG}: [{:.3}] profil : {}",
            uptime(),
            cfg.profile.name.map(|p| p.as_str()).unwrap_or("aucun")
        );
        self.resize_to_window();
        self.draw();
    }

    /// Écrit des octets vers le shell (PTY maître, O_NONBLOCK — posé
    /// après forkpty). Tampon d'entrée plein (shell occupé) : la frappe
    /// est rejetée et journalisée — JAMAIS de write bloquant (gel
    /// complet du terminal, revue 16/12/2026).
    fn write_pty(&self, bytes: &[u8]) {
        let mut off = 0;
        while off < bytes.len() {
            // SAFETY : write sur le fd maître en mode non bloquant.
            let n = unsafe {
                libc::write(
                    self.master,
                    bytes[off..].as_ptr() as *const std::os::raw::c_void,
                    bytes.len() - off,
                )
            };
            if n > 0 {
                off += n as usize;
                continue;
            }
            if n < 0 {
                let e = std::io::Error::last_os_error();
                if e.kind() == std::io::ErrorKind::WouldBlock {
                    eprintln!(
                        "{PROG}: [{:.3}] tampon d'entrée du pty plein — frappe rejetée",
                        uptime()
                    );
                }
            }
            break;
        }
    }

    /// Lit le PTY : données → VT → redessin. `false` : le shell est
    /// mort (EOF ou EIO) — on quitte. EAGAIN (non bloquant) : pas de
    /// données, on continue. À la mort du shell, poll ne positionne QUE
    /// POLLHUP (test empirique, revue 16/12/2026) — la boucle sonde
    /// aussi POLLHUP/POLLERR.
    fn drain_pty(&mut self) -> bool {
        let mut buf = [0u8; 8192];
        // SAFETY : lecture du fd maître dans un tampon local.
        let n = unsafe {
            libc::read(
                self.master,
                buf.as_mut_ptr() as *mut std::os::raw::c_void,
                buf.len(),
            )
        };
        if n > 0 {
            self.term.feed(&buf[..n as usize]);
            self.dirty = true;
            return true;
        }
        if n == 0 {
            return false;
        }
        let e = std::io::Error::last_os_error();
        if e.kind() == std::io::ErrorKind::WouldBlock {
            return true;
        }
        false
    }
}

/// Peint la grille : fond, cellules (fond + glyphe), curseur. Fonction
/// libre (champs distincts — le tampon emprunte le pool).
fn paint(
    canvas: &mut [u8],
    w: i32,
    h: i32,
    term: &mut Vt,
    mono: &mut Option<font::MonoFont>,
    cell_w: i32,
    cell_h: i32,
    pad: i32,
    bg: u32,
) {
    let mut cpu = CpuPainter::new_premul(canvas, w, h);
    // Fond du terminal (palette, jamais le thème — un shell garde sa
    // lisibilité quel que soit le préset).
    cpu.fill_rect(yaor_ui::Rect { x: 0, y: 0, w, h }, bg);
    let (cols, rows) = (term.grid.cols, term.grid.rows);
    // Défilement : la vue montre l'historique + le haut de la fenêtre.
    let live = term.grid.view_off == 0;
    for y in 0..rows {
        let Some(row) = term.grid.view_row(y) else {
            continue;
        };
        let doc = term.grid.doc_of(y);
        for x in 0..cols {
            let Some(cell) = row.get(x).copied() else {
                continue;
            };
            let cx = pad + x as i32 * cell_w;
            let cy = pad + y as i32 * cell_h;
            let rect = yaor_ui::Rect {
                x: cx,
                y: cy,
                w: cell_w,
                h: cell_h,
            };
            let (fg, cell_bg) = if cell.inverse {
                (cell.bg, cell.fg)
            } else {
                (cell.fg, cell.bg)
            };
            // Sélection (palier 2) : bleu planche sous le glyphe.
            let selected = term.grid.sel_has(doc, x);
            if selected {
                cpu.fill_rect(rect, vt::colors().selection);
            } else if cell_bg != bg || cell.inverse {
                // Fond de cellule seulement s'il diffère du fond global.
                cpu.fill_rect(rect, cell_bg);
            }
            // Curseur : bloc plein (fg), glyphe renversé — seulement en
            // vue live (défilé : le curseur est hors écran).
            let cursor_here =
                live && term.grid.cursor_visible && x == term.grid.cx && y == term.grid.cy;
            if cursor_here {
                cpu.fill_rect(rect, fg);
            }
            if cell.c == ' ' {
                continue;
            }
            let gcolor = if cursor_here { cell_bg } else { fg };
            let mut painted = false;
            if let Some(m) = mono.as_mut() {
                if let Some(g) = m.glyph(cell.c, gcolor) {
                    cpu.image(cx + g.dx, cy + g.dy, g.w as i32, g.h as i32, &g.bgra);
                    painted = true;
                }
            }
            if !painted {
                // Repli : police bitmap embarquée (dégradé, journalisé au
                // démarrage).
                cpu.text(
                    &cell.c.to_string(),
                    cx + 1,
                    cy + (cell_h - 7) / 2,
                    10,
                    yaor_ui::text::Weight::Regular,
                    gcolor,
                );
            }
        }
    }
    // Indicateur de défilement (haut-droite) — seulement défilé.
    if !live && term.grid.view_off > 0 {
        let label = format!("↑ {}", term.grid.view_off);
        let wlabel = cpu.text_width(&label, 10, yaor_ui::text::Weight::Regular);
        cpu.text(
            &label,
            w - 8 - wlabel,
            4,
            10,
            yaor_ui::text::Weight::Regular,
            0x99_E8E4DA,
        );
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
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {
        // Bridage par frame : le redessin différé (sortie du shell) a
        // lieu au rythme du compositeur.
        if self.dirty {
            self.dirty = false;
            self.draw();
        }
    }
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

impl App {
    /// Cellule sous le pointeur : (ligne du document, colonne).
    fn cell_at(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        let col = ((x - self.style.pad) / self.cell_w).max(0) as usize;
        let row = ((y - self.style.pad) / self.cell_h).max(0) as usize;
        if col >= self.term.grid.cols || row >= self.term.grid.rows {
            return None;
        }
        Some((self.term.grid.doc_of(row), col))
    }

    /// Ctrl+Maj+C : la sélection devient la sélection Wayland
    /// (presse-papiers). Sans sélection : rien (jamais simulé). Le
    /// serial est ignoré par Smithay pour `set_selection` (presse-papiers
    /// — le serial ne pilote que les grabs de glisser-déposer).
    fn copy_selection(&mut self) {
        let Some(text) = self.term.grid.sel_text() else {
            return;
        };
        let (Some(mgr), Some(device)) = (self.data_manager.clone(), self.data_device.clone())
        else {
            eprintln!(
                "{PROG}: [{:.3}] presse-papiers indisponible (siège absent)",
                uptime()
            );
            return;
        };
        let source = mgr.create_data_source(&self.qh, ());
        source.offer("text/plain;charset=utf-8".to_string());
        device.set_selection(Some(&source), 0);
        eprintln!("{PROG}: [{:.3}] copie : {} octets", uptime(), text.len());
        self.clip = Some((source, text));
    }

    /// Ctrl+Maj+V : la sélection Wayland devient le flux du shell.
    /// L'offre vient de `data_offer` (compositor) ; le pipe est créé par
    /// le collant (protocole `wl_data_offer.receive`) ; lecture bornée
    /// (poll à intervalle de 200 ms, plafond 1 Mio — un source figé ne
    /// gèle pas la boucle), nettoyage, écriture au PTY. Sans offre ou
    /// sans donnée : rien, journalisé (jamais simulé).
    fn paste_selection(&mut self) {
        let Some(offer) = self.paste_offer.clone() else {
            eprintln!(
                "{PROG}: [{:.3}] collage : aucune offre (presse-papiers vide)",
                uptime()
            );
            return;
        };
        let mime = self
            .paste_mimes
            .iter()
            .find(|m| m.as_str() == "text/plain")
            .or_else(|| {
                self.paste_mimes
                    .iter()
                    .find(|m| m.starts_with("text/plain"))
            })
            .cloned()
            .unwrap_or_else(|| "text/plain".to_string());
        let mut fds = [0 as RawFd; 2];
        if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
            eprintln!("{PROG}: [{:.3}] collage : pipe impossible", uptime());
            return;
        }
        let reader = unsafe { std::os::fd::OwnedFd::from_raw_fd(fds[0]) };
        {
            let writer = unsafe { std::os::fd::OwnedFd::from_raw_fd(fds[1]) };
            offer.receive(mime.clone(), writer.as_fd());
        } // notre copie d'écriture tombe : la source verra la fin du flux.
        let mut text = Vec::new();
        const CAP: usize = 1024 * 1024;
        let mut buf = [0u8; 8192];
        loop {
            if text.len() >= CAP {
                break;
            }
            let mut pfd = libc::pollfd {
                fd: reader.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            if unsafe { libc::poll(&mut pfd, 1, 200) } == 0 {
                break; // rien dans l'intervalle : on colle l'existant.
            }
            let r = unsafe {
                libc::read(
                    reader.as_raw_fd(),
                    buf.as_mut_ptr() as *mut std::os::raw::c_void,
                    buf.len(),
                )
            };
            if r <= 0 {
                break; // EOF ou erreur : transfert terminé.
            }
            text.extend_from_slice(&buf[..r as usize]);
        }
        drop(reader);
        if text.is_empty() {
            eprintln!(
                "{PROG}: [{:.3}] collage : aucune donnée « {mime} »",
                uptime()
            );
            return;
        }
        let cleaned = sanitize_paste(&text);
        self.write_pty(&cleaned);
        eprintln!(
            "{PROG}: [{:.3}] collage : {} octets (nettoyés sur {} reçus)",
            uptime(),
            cleaned.len(),
            text.len()
        );
    }
}

/// Nettoie un collage : les contrôles autres que tabulation et saut de
/// ligne sont retirés (aucun échappement injecté au shell), CRLF et CR
/// sont ramenés à LF, puis chaque LF part au PTY en CR — le Retour
/// d'un terminal, ligne à ligne comme l'attend un shell.
fn sanitize_paste(raw: &[u8]) -> Vec<u8> {
    let kept: Vec<u8> = raw
        .iter()
        .copied()
        .filter(|b| *b == b'\t' || *b == b'\n' || *b == b'\r' || (*b >= 0x20 && *b != 0x7f))
        .collect();
    // CRLF et CR → LF.
    let mut lf = Vec::with_capacity(kept.len());
    let mut i = 0;
    while i < kept.len() {
        if kept[i] == b'\r' {
            if i + 1 < kept.len() && kept[i + 1] == b'\n' {
                i += 1;
            }
            lf.push(b'\n');
        } else {
            lf.push(kept[i]);
        }
        i += 1;
    }
    // LF → CR (Entrée du terminal).
    lf.into_iter()
        .map(|b| if b == b'\n' { b'\r' } else { b })
        .collect()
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
            if &ev.surface != self.window.wl_surface() {
                continue;
            }
            let (x, y) = (ev.position.0 as i32, ev.position.1 as i32);
            match ev.kind {
                PointerEventKind::Press { button, .. } if button == BTN_LEFT => {
                    // Début de sélection (ancre = focus).
                    self.dragging = true;
                    if let Some((doc, col)) = self.cell_at(x, y) {
                        self.term.grid.sel_set((doc, col), (doc, col));
                    }
                    self.draw();
                }
                PointerEventKind::Motion { .. } if self.dragging => {
                    if let (Some((doc, col)), Some((a, _))) =
                        (self.cell_at(x, y), self.term.grid.selection())
                    {
                        self.term.grid.sel_set(a, (doc, col));
                        self.draw();
                    }
                }
                PointerEventKind::Release { button, .. } if button == BTN_LEFT => {
                    self.dragging = false;
                    self.draw();
                }
                PointerEventKind::Axis { vertical, .. } => {
                    // Molette : défile dans l'historique (palier 2).
                    let rows = if vertical.discrete != 0 {
                        vertical.discrete
                    } else {
                        vertical.absolute.signum() as i32
                    };
                    if rows != 0 {
                        self.term.grid.scroll_view(rows);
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
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: wl_seat::WlSeat) {
        if self.seat_object.is_none() {
            self.seat_object = Some(seat.clone());
            // Presse-papiers : le device du siège (copie de sélection).
            if self.data_device.is_none() {
                if let Some(mgr) = &self.data_manager {
                    self.data_device = Some(mgr.get_data_device(&seat, &self.qh, ()));
                }
            }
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
        // Ctrl+Maj+C : copie de la sélection (palier 2) — l'accord est
        // consommé (jamais envoyé au shell : Ctrl+C seul = SIGINT).
        if event.keysym == Keysym::C && self.mods.ctrl && self.mods.shift {
            self.copy_selection();
            return;
        }
        // Ctrl+Maj+V : collage de la presse-papiers Wayland — l'accord
        // est consommé (jamais envoyé au shell).
        if event.keysym == Keysym::V && self.mods.ctrl && self.mods.shift {
            self.paste_selection();
            return;
        }
        let bytes = encode_key(event.keysym, &event.utf8, &self.mods);
        if let Some(b) = bytes {
            self.write_pty(&b);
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
        m: Modifiers,
        _: u32,
    ) {
        self.mods = m;
    }
}

/// Encode une touche en octets de PTY. `None` : touche sans équivalent
/// (pas d'envoi — jamais de simulation).
fn encode_key(sym: Keysym, utf8: &Option<String>, mods: &Modifiers) -> Option<Vec<u8>> {
    // Ctrl+lettre : octet de contrôle (Ctrl+C = 0x03…). Maj exclue :
    // Ctrl+Maj+lettre est un accord du terminal (copie), pas un
    // contrôle.
    if mods.ctrl && !mods.alt && !mods.shift {
        if let Some(text) = utf8 {
            if let Some(c) = text.chars().next() {
                let lower = c.to_ascii_lowercase();
                if ('a'..='z').contains(&lower) {
                    return Some(vec![(lower as u8) - b'a' + 1]);
                }
            }
        }
    }
    // Texte imputé (sans Ctrl : le contrôle est déjà traité).
    if !mods.ctrl && !mods.alt {
        if let Some(text) = utf8 {
            if !text.is_empty() && text.chars().all(|c| !c.is_control()) {
                return Some(text.as_bytes().to_vec());
            }
        }
    }
    let seq: &[u8] = match sym {
        Keysym::Return | Keysym::KP_Enter => b"\r",
        Keysym::BackSpace => b"\x7f",
        Keysym::Tab => b"\t",
        Keysym::Escape => b"\x1b",
        Keysym::Up => b"\x1b[A",
        Keysym::Down => b"\x1b[B",
        Keysym::Right => b"\x1b[C",
        Keysym::Left => b"\x1b[D",
        Keysym::Home => b"\x1b[H",
        Keysym::End => b"\x1b[F",
        Keysym::Insert => b"\x1b[2~",
        Keysym::Delete => b"\x1b[3~",
        Keysym::Page_Up => b"\x1b[5~",
        Keysym::Page_Down => b"\x1b[6~",
        Keysym::F1 => b"\x1bOP",
        Keysym::F2 => b"\x1bOQ",
        Keysym::F3 => b"\x1bOR",
        Keysym::F4 => b"\x1bOS",
        Keysym::F5 => b"\x1b[15~",
        Keysym::F6 => b"\x1b[17~",
        Keysym::F7 => b"\x1b[18~",
        Keysym::F8 => b"\x1b[19~",
        Keysym::F9 => b"\x1b[20~",
        Keysym::F10 => b"\x1b[21~",
        Keysym::F11 => b"\x1b[23~",
        Keysym::F12 => b"\x1b[24~",
        _ => return None,
    };
    Some(seq.to_vec())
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
            self.width = w.get().max(240);
        }
        if let Some(h) = configure.new_size.1 {
            self.height = h.get().max(120);
        }
        if self.first_configure {
            self.first_configure = false;
            eprintln!(
                "{PROG}: [{:.3}] configure {}x{} ({}x{} cellules, app_id={APP_ID})",
                uptime(),
                self.width,
                self.height,
                self.term.grid.cols,
                self.term.grid.rows
            );
        }
        self.resize_to_window();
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
// Presse-papiers : la source répond à `send` (copie Ctrl+Maj+C) ; le
// device retient l'offre de la sélection pour le collage Ctrl+Maj+V.
delegate_noop!(App: WlDataDeviceManager);

impl Dispatch<WlDataDevice, ()> for App {
    fn event(
        state: &mut Self,
        _: &WlDataDevice,
        event: wayland_client::protocol::wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // Le champ de l'offre s'appelle `id` dans le code généré.
        if let wayland_client::protocol::wl_data_device::Event::DataOffer { id, .. } = event {
            // Nouvelle sélection : l'offre et ses mimes sont repartis.
            state.paste_offer = Some(id);
            state.paste_mimes.clear();
        }
    }
}

impl Dispatch<WlDataOffer, ()> for App {
    fn event(
        state: &mut Self,
        offer: &WlDataOffer,
        event: wayland_client::protocol::wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wayland_client::protocol::wl_data_offer::Event::Offer { mime_type } = event {
            if state
                .paste_offer
                .as_ref()
                .is_some_and(|o| o.id() == offer.id())
            {
                state.paste_mimes.push(mime_type);
            }
        }
    }
}

impl Dispatch<WlDataSource, ()> for App {
    fn event(
        state: &mut Self,
        _: &WlDataSource,
        event: wayland_client::protocol::wl_data_source::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wayland_client::protocol::wl_data_source::Event::Send { mime_type, fd } = event {
            if mime_type.starts_with("text/plain") {
                if let Some((_, text)) = state.clip.take() {
                    // SAFETY : fd fourni par le compositor (pipe du
                    // client de collage, ~64 Ko par défaut) — boucle
                    // d'écriture partielle (une écriture unique
                    // tronquait silencieusement au-delà, revue
                    // 16/12/2026 H3) + non bloquant (lecteur mort :
                    // pas de gel de la boucle). La fermeture revient à
                    // l'`OwnedFd`.
                    unsafe {
                        libc::fcntl(
                            std::os::fd::AsRawFd::as_raw_fd(&fd),
                            libc::F_SETFL,
                            libc::O_NONBLOCK,
                        );
                        let mut off = 0;
                        while off < text.len() {
                            let n = libc::write(
                                std::os::fd::AsRawFd::as_raw_fd(&fd),
                                text[off..].as_ptr() as *const std::os::raw::c_void,
                                text.len() - off,
                            );
                            if n <= 0 {
                                break;
                            }
                            off += n as usize;
                        }
                    }
                    return;
                }
            }
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    /// `YAOR_PREVIEW_DIR=/tmp/x cargo test -p yaor-terminal apercu` :
    /// le terminal rendu (vraie police si disponible) sur un échantillon
    /// de sortie shell — revue visuelle hors QEMU.
    #[test]
    fn apercu_terminal() {
        let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") else {
            return;
        };
        let (w, h) = (640, 400);
        let mut term = Vt::new(80, 24);
        // CRLF comme un vrai shell (LF seul = descente sans retour au
        // début : escalier trompeur dans l'aperçu — revue 16/12/2026).
        term.feed(b"\x1b[32myaor@bureau\x1b[0m:\x1b[94m~\x1b[0m$ ls\r\n");
        term.feed(b"\x1b[1;34mmaquettes\x1b[0m  \x1b[1;34msources\x1b[0m  README.md\r\n");
        term.feed(b"\x1b[31merreur\x1b[0m_test \x1b[7mselection\x1b[0m\r\n");
        term.feed(" accents éàü — tracés │\r\n".as_bytes());
        let mut mono = font::MonoFont::load(
            "/usr/share/fonts/jetbrains-mono/JetBrainsMonoVariable.ttf",
            FONT_SIZE,
        )
        .or_else(|| {
            font::MonoFont::load(
                "../build/rootfs/usr/share/fonts/jetbrains-mono/JetBrainsMonoVariable.ttf",
                FONT_SIZE,
            )
        });
        let (cw, ch) = mono
            .as_ref()
            .map(|f| (f.cell_w, f.cell_h))
            .unwrap_or(FALLBACK_CELL);
        let mut buf = vec![0u8; (w * h * 4) as usize];
        paint(
            &mut buf, w, h, &mut term, &mut mono, cw, ch, PAD, DEFAULT_BG,
        );
        // Encre présente : des pixels diffèrent du fond (glyphes ou
        // repli bitmap — jamais qu'un fond uni).
        let bg = [
            DEFAULT_BG as u8,
            (DEFAULT_BG >> 8) as u8,
            (DEFAULT_BG >> 16) as u8,
            0xFF,
        ];
        assert!(
            buf.chunks_exact(4).any(|px| px != bg),
            "des glyphes sont peints au-delà du fond"
        );
        std::fs::create_dir_all(&dir).unwrap();
        let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
        for px in buf.chunks_exact(4) {
            out.extend_from_slice(&[px[2], px[1], px[0]]);
        }
        std::fs::write(format!("{dir}/yaor-terminal.ppm"), out).unwrap();
    }

    #[test]
    fn encodage_clavier() {
        let sans = Modifiers::default();
        // Texte : octets UTF-8.
        assert_eq!(
            encode_key(Keysym::Z, &Some("z".into()), &sans),
            Some(b"z".to_vec())
        );
        // Contrôles.
        assert_eq!(
            encode_key(Keysym::Return, &None, &sans),
            Some(b"\r".to_vec())
        );
        assert_eq!(
            encode_key(Keysym::BackSpace, &None, &sans),
            Some(b"\x7f".to_vec())
        );
        assert_eq!(
            encode_key(Keysym::Up, &None, &sans),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(
            encode_key(Keysym::F5, &None, &sans),
            Some(b"\x1b[15~".to_vec())
        );
        // Ctrl+C = 0x03 (le texte « c » ne part pas en texte).
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        assert_eq!(
            encode_key(Keysym::C, &Some("c".into()), &ctrl),
            Some(vec![0x03])
        );
        // Majuscule Ctrl : même octet de contrôle.
        assert_eq!(
            encode_key(Keysym::C, &Some("C".into()), &ctrl),
            Some(vec![0x03])
        );
        // Ctrl+Maj : accord du terminal (copie) — jamais envoyé au shell.
        let cshift = Modifiers {
            ctrl: true,
            shift: true,
            ..Modifiers::default()
        };
        assert_eq!(encode_key(Keysym::C, &Some("c".into()), &cshift), None);
        // Ctrl+Maj+V : accord du terminal (collage) — jamais envoyé.
        assert_eq!(encode_key(Keysym::V, &Some("v".into()), &cshift), None);
        // Touche sans équivalent : rien.
        assert_eq!(encode_key(Keysym::F13, &None, &sans), None);
    }

    #[test]
    fn nettoyage_paste() {
        // CRLF et CR ramenés à LF puis envoyés en CR (Entrée).
        assert_eq!(sanitize_paste(b"a\r\nb"), b"a\rb");
        assert_eq!(sanitize_paste(b"a\rb"), b"a\rb");
        assert_eq!(sanitize_paste(b"a\nb"), b"a\rb");
        // Tabulation conservée ; contrôles autres retirés — l'ESC ne
        // peut pas atteindre le shell ; le reste de la séquence
        // d'échappement copie est du texte littéral inoffensif.
        assert_eq!(sanitize_paste(b"a\tb"), b"a\tb");
        assert_eq!(sanitize_paste(b"x\x1b[31my"), b"x[31my");
        assert_eq!(sanitize_paste(b"ok\x7f!"), b"ok!");
        assert!(sanitize_paste(b"ok").iter().all(|b| *b >= 0x20));
    }
}

fn main() -> std::process::ExitCode {
    eprintln!("{PROG}: [{:.3}] démarre {VERSION}", uptime());
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--version" => {
                eprintln!("{PROG} {VERSION}");
                return std::process::ExitCode::SUCCESS;
            }
            "--help" => {
                eprintln!("{PROG}: terminal YAOR (shell interactif)");
                return std::process::ExitCode::SUCCESS;
            }
            other => eprintln!("{PROG}: argument ignoré : {other}"),
        }
    }

    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{PROG}: connexion wayland impossible : {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    // Erreurs de démarrage au format journal YAOR (préfixe + horodatage
    // — les jetons QA les cherchent ; revue 16/12/2026 M3 : pas de
    // `.expect` brut, exit 101 sans préfixe).
    macro_rules! need {
        ($res:expr, $what:expr) => {
            match $res {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("{PROG}: [{:.3}] {} indisponible : {e}", uptime(), $what);
                    return std::process::ExitCode::FAILURE;
                }
            }
        };
    }
    let (globals, mut event_queue) = need!(registry_queue_init(&conn), "registre wayland");
    let qh = event_queue.handle();
    let compositor = need!(CompositorState::bind(&globals, &qh), "wl_compositor");
    let shm = need!(Shm::bind(&globals, &qh), "wl_shm");
    let xdg = need!(XdgShell::bind(&globals, &qh), "xdg_shell");
    let pool = need!(SlotPool::new((960 * 600 * 4) as usize, &shm), "pool shm");

    let surface = compositor.create_surface(&qh);
    let window = xdg.create_window(surface, WindowDecorations::RequestServer, &qh);
    window.set_app_id(APP_ID);
    window.set_title("Terminal");
    window.set_min_size(Some((240, 120)));
    window.commit();

    // Presse-papiers Wayland (palier 2 : copie de la sélection). Le
    // manager est un global du serveur ; absent → copie journalisée
    // comme indisponible (jamais simulée).
    let data_manager = globals
        .bind::<WlDataDeviceManager, App, ()>(&qh, 1..=3, ())
        .ok();
    if data_manager.is_none() {
        eprintln!(
            "{PROG}: [{:.3}] wl_data_device_manager absent — copie et collage masqués",
            uptime()
        );
    }

    // Police : JetBrains Mono (image live) ; repli bitmap journalisé.
    let mono = FONT_PATHS
        .iter()
        .find_map(|p| font::MonoFont::load(p, FONT_SIZE));
    let (cell_w, cell_h) = match &mono {
        Some(f) => (f.cell_w, f.cell_h),
        None => {
            eprintln!(
                "{PROG}: [{:.3}] JetBrains Mono absente — repli police bitmap (rendu dégradé)",
                uptime()
            );
            FALLBACK_CELL
        }
    };

    // Profil courant : marge et fond du terminal (rechargés au SIGHUP).
    let (cfg, _) = yaor_config::DesktopConfig::load();
    let profile = cfg.profile.name;
    let style = ShellStyle::for_config(&cfg);
    vt::set_colors(style.colors(&cfg));
    eprintln!(
        "{PROG}: [{:.3}] profil : {}",
        uptime(),
        profile.map(|p| p.as_str()).unwrap_or("aucun")
    );

    // Grille initiale aux dimensions de la fenêtre avant configure.
    let cols = ((960 - 2 * style.pad) / cell_w).max(1) as usize;
    let rows = ((600 - 2 * style.pad) / cell_h).max(1) as usize;
    let term = Vt::new(cols, rows);

    // PTY : forkpty + shell interactif ($SHELL ou /bin/sh).
    let ws = libc::winsize {
        ws_row: rows as u16,
        ws_col: cols as u16,
        ws_xpixel: 960,
        ws_ypixel: 600,
    };
    let mut master: RawFd = -1;
    // SAFETY : forkpty avec un winsize initial ; le fils execve immédiatement.
    let pid = unsafe { forkpty(&mut master, std::ptr::null_mut(), std::ptr::null(), &ws) };
    if pid < 0 {
        eprintln!("{PROG}: [{:.3}] forkpty impossible", uptime());
        return std::process::ExitCode::FAILURE;
    }
    if pid == 0 {
        // Fils : exec du shell (le PTY le rend interactif). TERM : le
        // service de session ne l'exporte pas (pas de tty) — vim/less/
        // top refusent sans lui ; la terminfo xterm-256color est dans
        // l'image (config/rootfs, revue 16/12/2026 M1).
        if std::env::var_os("TERM").is_none() {
            std::env::set_var("TERM", "xterm-256color");
        }
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
        let prog = std::ffi::CString::new(shell.clone())
            .unwrap_or_else(|_| std::ffi::CString::new("/bin/sh").unwrap());
        let argv: [*const std::os::raw::c_char; 2] = [prog.as_ptr(), std::ptr::null()];
        // SAFETY : execvp dans le processus fils issu de forkpty.
        unsafe { libc::execvp(prog.as_ptr(), argv.as_ptr()) };
        // SAFETY : échec d'exec — mort propre.
        unsafe { libc::_exit(127) };
    }
    // Maître en mode non bloquant : un write pendant qu'un shell occupe
    // son entrée ne gèle jamais la boucle (revue 16/12/2026 H2 — glibc
    // forkpty ne positionne PAS O_NONBLOCK, test empirique).
    // SAFETY : fcntl sur le fd maître qu'on possède.
    unsafe { libc::fcntl(master, libc::F_SETFL, libc::O_NONBLOCK) };
    eprintln!(
        "{PROG}: [{:.3}] shell : pid {pid}, {cols}x{rows} cellules",
        uptime()
    );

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
        width: 960,
        height: 600,
        window,
        seat_object: None,
        pointer: None,
        keyboard: None,
        qh: qh.clone(),
        data_manager,
        data_device: None,
        clip: None,
        paste_offer: None,
        paste_mimes: Vec::new(),
        dragging: false,
        dirty: false,
        term,
        mono,
        cell_w,
        cell_h,
        style,
        profile,
        master,
        pid,
        mods: Modifiers::default(),
    };

    // sctk ne déclenche PAS new_seat pour les sièges annoncés au
    // démarrage (les handlers de registre ne couvrent que les `global`
    // suivants — revue 16/12/2026 H1) : amorce du data device depuis
    // les sièges déjà là, sinon la copie serait morte dès le départ.
    // new_seat reste le repli pour les sièges à chaud.
    if app.data_device.is_none() {
        if let Some(mgr) = &app.data_manager {
            if let Some(seat) = app.seat_state.seats().next() {
                app.data_device = Some(mgr.get_data_device(&seat, &app.qh, ()));
            }
        }
    }

    // SIGHUP (relayé par le compositor) : le terminal se restyle
    // comme le panel, le dock et les réglages.
    let hup_tube = yaor_config::hup::install();

    let wl_fd = conn.backend().poll_fd().as_raw_fd();
    while !app.exit {
        // SAFETY : poll sur les fds possédés (wayland, PTY maître et,
        // le cas échéant, le tube de réveil SIGHUP). Le pty sonde aussi
        // POLLHUP/POLLERR : à la mort du shell, poll ne positionne QUE
        // POLLHUP (test empirique — revue 16/12/2026 C2).
        let mut fds = vec![
            libc::pollfd {
                fd: wl_fd,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: app.master,
                events: libc::POLLIN | libc::POLLHUP | libc::POLLERR,
                revents: 0,
            },
        ];
        if let Some(t) = hup_tube {
            fds.push(libc::pollfd {
                fd: t,
                events: libc::POLLIN,
                revents: 0,
            });
        }
        let n = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, 100) };
        if n > 0 {
            if fds[1].revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0 {
                if !app.drain_pty() {
                    eprintln!("{PROG}: [{:.3}] shell terminé", uptime());
                    break;
                }
                // Redessin différé au rythme du compositeur (M2) —
                // même motif que le panel/dock (jeton = surface).
                let _ = app
                    .window
                    .wl_surface()
                    .frame(&app.qh, app.window.wl_surface().clone());
            }
            if fds[0].revents & libc::POLLIN != 0 {
                // LIRE le socket dans le tampon interne AVANT le
                // dispatch : `dispatch_pending` ne dispatche que ce qui
                // a été lu (wayland-client, multi-fd — revue
                // 16/12/2026 C1 : sans cette lecture, aucun événement
                // jamais, busy-loop). EOF compositeur mort → Err → on
                // quitte proprement.
                if let Some(guard) = event_queue.prepare_read() {
                    match guard.read() {
                        Ok(_) => {}
                        Err(wayland_client::backend::WaylandError::Io(e))
                            if e.kind() == std::io::ErrorKind::WouldBlock => {}
                        Err(e) => {
                            eprintln!("{PROG}: [{:.3}] lecture wayland : {e}", uptime());
                            break;
                        }
                    }
                }
                if let Err(e) = event_queue.dispatch_pending(&mut app) {
                    eprintln!("{PROG}: [{:.3}] dispatch wayland : {e}", uptime());
                    break;
                }
                let _ = conn.flush();
            }
            if let Some(t) = hup_tube {
                if fds[2].revents & libc::POLLIN != 0 {
                    yaor_config::hup::drain(t);
                    app.reload();
                }
            }
        }
    }

    // Mort du shell ou fermeture : le processus fils est terminé (SIGHUP
    // + attente) — pas de zombie.
    // SAFETY : signal + attente du fils forké plus haut.
    unsafe {
        libc::kill(app.pid, libc::SIGHUP);
        let mut status = 0;
        libc::waitpid(app.pid, &mut status, libc::WNOHANG);
    }
    // SAFETY : le fd maître appartient à l'app.
    unsafe { libc::close(app.master) };
    let _ = conn.flush();
    eprintln!("{PROG}: [{:.3}] arrêt", uptime());
    std::process::ExitCode::SUCCESS
}
