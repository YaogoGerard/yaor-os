// yaor-palette — palette de commandes du bureau YAOR (maquette
// `tiling/03`, « ⌘K » → Mod+K). Ruban verre de 560 posé en haut
// (yaor-overlay : bouchon 1×1 + carte, ADR-029), ouvert depuis
// n'importe quel panneau par le raccourci global `keys.palette`
// (le compositor la lance comme les autres outils).
//
// « La palette se pilote sans souris » (planche) : saisie live, ↑↓
// navigation, ←→ catégories, ↩ exécuter, Échap fermer. Elle « se ferme
// dès qu'une commande s'exécute » (planche).
//
// Palier 1 : espaces de travail (yaor-ctl workspace/send — protocole
// yaor_workspace_v1) et applications (catalogue .desktop, yaor-assets).
// Dispositions, sous-commandes, historique : masqués (règle YAOR).
//
// Journal : stderr préfixé « yaor-palette: » (jetons QA courts).
// Instance unique : une seule palette à la fois.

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
use yaor_overlay::{surface_for, Overlay};
use yaor_ui::{CpuPainter, Rect, Theme, Translated};

use ui::{Cmd, Hit, Outcome, Palette};

const PROG: &str = "yaor-palette";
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
    palette: Palette,
    theme: Theme,
    style: ui::PaletteStyle,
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
        let (sw, _sh) = ov.screen();
        let kit = GLASS.kit();
        let (palette, theme) = (&self.palette, &self.theme);
        ov.draw_card(|canvas, w, h| {
            let mut cpu =
                CpuPainter::new_premul(canvas, w, h).with_glass(kit.as_deref(), (surf.x, surf.y));
            let mut p = Translated::new(&mut cpu, -surf.x, -surf.y);
            palette.paint_with(&mut p, theme, self.style, sw, 0);
        });
    }

    /// Exécute la commande puis ferme (planche : « se ferme dès qu'une
    /// commande s'exécute »). Espaces via yaor-ctl (protocole privé
    /// yaor_workspace_v1 — même chemin que les raccourcis clavier du
    /// compositor, gardes inclus) ; applications par leur Exec.
    fn run(&mut self, conn: &Connection, o: Outcome) {
        match o {
            Outcome::Close => self.exit = true,
            Outcome::Run(cmd) => match cmd {
                Cmd::Workspace(i) => ctl(&["workspace", &(i as u32 + 1).to_string()]),
                Cmd::Send(i) => ctl(&["send", &(i as u32 + 1).to_string()]),
                Cmd::Launch(app) => {
                    let mut parts = app.exec.split_whitespace();
                    if let Some(prog) = parts.next() {
                        match Command::new(prog).args(parts).spawn() {
                            Ok(_) => eprintln!("{PROG}: [{:.3}] lancement : {prog}", uptime()),
                            Err(e) => eprintln!(
                                "{PROG}: [{:.3}] lancement impossible ({prog}) : {e}",
                                uptime()
                            ),
                        }
                    } else {
                        eprintln!("{PROG}: [{:.3}] Exec vide ({})", uptime(), app.id);
                    }
                }
            },
        }
        let _ = conn.flush();
        self.exit = true;
    }
}

/// `yaor-ctl` (binaire installé) : bascule/envoi d'espace. Les requêtes
/// hors bornes ou hors tiling sont des no-op côté compositor (mêmes
/// gardes que les raccourcis clavier).
fn ctl(args: &[&str]) {
    match Command::new("yaor-ctl").args(args).spawn() {
        Ok(_) => eprintln!("{PROG}: [{:.3}] yaor-ctl {}", uptime(), args.join(" ")),
        Err(e) => eprintln!("{PROG}: [{:.3}] yaor-ctl impossible : {e}", uptime()),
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
                // Première configuration du bouchon : le ruban naît (haut,
                // centré — planche tiling/03).
                let (card, _, _, _, _) = self.palette.layout_with(self.style, size.0);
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
                    "{PROG}: [{:.3}] configuré {}x{} (ruban {}x{}, {} espaces, {} applications, verre : {})",
                    uptime(),
                    size.0,
                    size.1,
                    surf.w,
                    surf.h,
                    self.palette.workspaces.len(),
                    self.palette.apps.len(),
                    if GLASS.kit().is_some() { "actif" } else { "plat" }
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
                // Clic dehors : fermer (la souris n'est jamais nécessaire,
                // mais un clic ailleurs referme — comme le Spotlight).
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
            let sw = ov.screen().0;
            let (x, y) = (ev.position.0 as i32 + s.x, ev.position.1 as i32 + s.y);
            match ev.kind {
                PointerEventKind::Motion { .. } => {
                    if let Ok(Hit::Row(i)) = self.palette.hit_with(self.style, sw, 0, x, y) {
                        if i != self.palette.selected {
                            self.palette.selected = i;
                            self.draw();
                        }
                    }
                }
                PointerEventKind::Press { button, .. } if button == BTN_LEFT => {
                    match self.palette.hit_with(self.style, sw, 0, x, y) {
                        Ok(Hit::Category(c)) => {
                            self.palette.category = c;
                            self.palette.selected = 0;
                            self.draw();
                        }
                        Ok(Hit::Row(i)) => {
                            self.palette.selected = i;
                            let o = self.palette.commit();
                            self.run(conn, o);
                        }
                        _ => {}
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
                let o = self.palette.commit();
                self.run(conn, o);
                return;
            }
            Keysym::Down | Keysym::Tab => {
                self.palette.next();
            }
            Keysym::Up | Keysym::ISO_Left_Tab => {
                self.palette.prev();
            }
            // ←/→ : catégorie (planche : « la souris n'est jamais
            // nécessaire »).
            Keysym::Right => {
                self.palette.category_next();
            }
            Keysym::Left => {
                self.palette.category_prev();
            }
            Keysym::BackSpace => {
                self.palette.backspace();
            }
            _ => {
                // Caractères imputés : la requête (recherche live).
                let mut typed = false;
                if let Some(text) = &event.utf8 {
                    for c in text.chars() {
                        if !c.is_control() {
                            self.palette.type_char(c);
                            typed = true;
                        }
                    }
                }
                if !typed {
                    return;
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
        _: Modifiers,
        _: u32,
    ) {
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
                eprintln!("{PROG}: palette de commandes YAOR (espaces, applications)");
                return std::process::ExitCode::SUCCESS;
            }
            _ => eprintln!("{PROG}: argument ignoré : {arg}"),
        }
    }
    let Some(_guard) = yaor_sys::single_instance(&yaor_sys::runtime_dir(), "palette") else {
        eprintln!("{PROG}: déjà lancée — rien à faire");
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
        "{PROG}: [{:.3}] {} applications, {} espaces au catalogue (profil : {})",
        uptime(),
        apps.len(),
        cfg.keys.workspace.len(),
        cfg.profile.name.map(|p| p.as_str()).unwrap_or("aucun")
    );

    let mut app = App {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        compositor,
        layer_shell,
        overlay: None,
        palette: Palette::new(cfg.keys.workspace.clone(), apps),
        theme: Theme::from_config(&cfg.theme),
        style: ui::PaletteStyle::for_profile(cfg.profile.name),
        seat_object: None,
        pointer: None,
        keyboard: None,
        exit: false,
    };

    // Bouchon plein écran (tampon 1×1 étiré, ADR-029) ; voile nul — le
    // ruban porte sa propre ombre (planche tiling/03).
    let viewporter = globals.bind::<WpViewporter, App, ()>(&qh, 1..=1, ()).ok();
    app.overlay = Some(Overlay::new(
        &qh,
        &app.compositor,
        &app.layer_shell,
        &app.shm,
        viewporter.as_ref(),
        "yaor-palette-catcher",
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
