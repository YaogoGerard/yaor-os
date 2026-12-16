// yaor-dock — dock du profil macOS-like (jalon v0.6 « Caméléon », étape 2).
//
// Second client layer-shell du système, après le panel : barre flottante
// ancrée en bas et **centrée** (ancre BOTTOM seule, largeur calculée), sans
// zone exclusive — les fenêtres gardent tout l'écran, comme le dock de
// macOS (le profil classique, lui, garde sa taskbar pleine largeur ancrée
// bas avec zone exclusive).
//
// Contenu : une tuile d'emblème (lanceur d'applications) puis les
// applications épinglées (toujours visibles, même fermées) et les
// applications ouvertes non épinglées — une tuile par app_id, comme macOS.
// Clic sur une application fermée = lancement ; ouverte = restauration si
// minimisée puis activation ; l'emblème ouvre le lanceur (rôle `launcher`,
// défaut yaor-spotlight — ADR-034). Un point
// ambre sous la tuile marque l'application focusée. Rendu logiciel wl_shm
// Argb8888 **prémultiplié** : la barre est arrondie sur fond transparent
// (yaor-ui, étape 2).
//
// Modèle sctk : examples/simple_layer.rs (licence MIT © Smithay
// contributors). Journal : stderr préfixé « yaor-dock: » (jetons QA courts).
// Connexion : WAYLAND_DISPLAY sous XDG_RUNTIME_DIR (socket du compositor).

use std::os::fd::AsRawFd;
use std::process::Command;

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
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
    Connection, Dispatch, QueueHandle,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{Event as ToplevelEvent, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{Event as ManagerEvent, ZwlrForeignToplevelManagerV1},
};
use yaor_ui::{
    fill_circle, fill_rrect, fill_rrect_premul, Theme,
};

/// Dessine l'icône réelle d'une application (freedesktop) centrée dans
/// `size`×`size`. `false` → le dock garde sa tuile-glyphe.
fn blit_app_icon(
    canvas: &mut [u8],
    w: i32,
    h: i32,
    app_id: &str,
    x: i32,
    y: i32,
    size: i32,
) -> bool {
    let Some(img) = yaor_assets::app_icon(app_id, size.max(1) as u32) else {
        return false;
    };
    let px = img.to_argb8888();
    yaor_ui::blit(canvas, w, h, x, y, &px, img.w as i32, img.h as i32);
    true
}

const PROG: &str = "yaor-dock";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// État de verre du dock (v0.7) : kit flouté + taille d'écran. `style =
/// "flat"` : aucun kit, rendu v0.6 inchangé.
static GLASS: yaor_ui::GlassState = yaor_ui::GlassState::new(yaor_assets::wallpaper_argb);

/// Uptime invité (s) — horodatage corrélable avec le compositor et les
/// sondes du harnais QA (même convention que le panel).
fn uptime() -> f64 {
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next().and_then(|v| v.parse().ok()))
        .unwrap_or(0.0)
}

/// Namespace layer-shell du dock (journaux du compositor).
const NAMESPACE: &str = "yaor-dock";

// ---------------------------------------------------------------------------
// Géométrie (px logiques) — calculs purs, testés sans session Wayland
// ---------------------------------------------------------------------------

/// Géométrie du dock : hauteur de barre, côté des tuiles, pas et marges.
/// Les valeurs de `desktop.toml` sont **bornées** : une configuration
/// aberrante (hauteur 0, tuile plus grande que la barre) ne casse pas le
/// bureau, elle retombe dans un intervalle utilisable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Geometry {
    height: u32,
    icon: u32,
    gap: u32,
    pad: u32,
    margin_bottom: u32,
}

impl Geometry {
    /// Bornes de la hauteur de barre (px).
    const MIN_H: u32 = 40;
    const MAX_H: u32 = 200;
    /// Côté minimal d'une tuile (px) — en dessous, le glyphe est illisible.
    const MIN_ICON: u32 = 24;
    /// Espace entre deux tuiles (px) — planche `cupertino/03` (arbitrage
    /// du 16/12/2026) : « écart 10 ».
    const GAP: u32 = 10;
    /// Marge intérieure de la barre, à gauche et à droite (px).
    const PAD: u32 = 10;
    /// Distance entre la barre et le bas de l'écran (px).
    const MARGIN_BOTTOM: u32 = 10;
    /// Rayon des coins de la barre (px) — maquette 2026 : « rounded 22 ».
    const BAR_RADIUS: i32 = 22;

    fn from_config(cfg: &yaor_config::DockConfig) -> Geometry {
        let height = cfg.height.clamp(Self::MIN_H, Self::MAX_H);
        // 16 px de marge verticale dans la barre (8 en haut, 8 en bas).
        let icon = cfg.icon.clamp(Self::MIN_ICON, height - 16);
        Geometry {
            height,
            icon,
            gap: Self::GAP,
            pad: Self::PAD,
            margin_bottom: Self::MARGIN_BOTTOM,
        }
    }

    /// Nombre de tuiles : l'emblème (lanceur) + une par application.
    fn tiles(apps: usize) -> usize {
        apps + 1
    }

    /// Largeur de la barre pour `apps` tuiles d'application.
    fn width(&self, apps: usize) -> u32 {
        let n = Self::tiles(apps) as u32;
        self.pad * 2 + n * self.icon + n.saturating_sub(1) * self.gap
    }

    /// Abscisse de la tuile d'indice `i` (0 = emblème).
    fn tile_x(&self, i: usize) -> i32 {
        (self.pad + i as u32 * (self.icon + self.gap)) as i32
    }

    /// Ordonnée d'une tuile (centrée verticalement dans la barre).
    fn tile_y(&self) -> i32 {
        ((self.height - self.icon) / 2) as i32
    }

    /// Tuile sous le pointeur (`x` en px logiques), hors des tuiles : `None`.
    fn hit(&self, windows: usize, x: f64) -> Option<usize> {
        let x = x as i32;
        if x < 0 {
            return None;
        }
        (0..Self::tiles(windows)).find(|i| {
            let x0 = self.tile_x(*i);
            x >= x0 && x < x0 + self.icon as i32
        })
    }

}

/// Dock visible pour un profil donné : il n'appartient qu'au profil
/// macOS-like (étape 3). Profil absent = comportement de l'étape 2 : le
/// dock lancé s'affiche, quel que soit `[layout] mode`.
fn dock_visible(profile: Option<yaor_config::Profile>) -> bool {
    profile.map_or(true, |p| p.wants_dock())
}

// ---------------------------------------------------------------------------
// État du dock
// ---------------------------------------------------------------------------

struct Dock {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,

    /// Barre du dock (couche Top, ancrée en bas, centrée).
    layer: LayerSurface,
    geom: Geometry,
    /// Taille actuelle de la surface (fixée par le configure du compositor).
    width: u32,
    height: u32,
    configured: bool,

    /// Palette `[theme]` et emblème `logo.path` (assets chargés une fois).
    theme: Theme,
    /// Binaire du rôle `launcher` (`[clients]`, défaut yaor-spotlight) :
    /// l'emblème du dock l'ouvre au clic (ADR-034).
    launcher: String,
    emblem: Option<Vec<u8>>,
    emblem_px: u32,

    /// Fenêtres publiées par le compositor (ordre d'arrivée).
    entries: Vec<Entry>,
    foreign_manager: Option<ZwlrForeignToplevelManagerV1>,
    /// Ressource wl_seat (l'activation foreign-toplevel l'exige).
    seat_object: Option<wl_seat::WlSeat>,

    /// Tuile sous le pointeur (mise en évidence, redessin sur changement).
    hovered: Option<usize>,
    /// Départ de la magnification de survol (spec § 3) ; None = au repos.
    mag_t0: Option<std::time::Instant>,
    /// Application dont la pastille d'état s'anime (`ind_t0`) : un
    /// changement de focus relance la croissance de la pastille.
    active_app: Option<String>,
    ind_t0: Option<std::time::Instant>,
    /// Animations autorisées (`[theme] anim_ms > 0`) : faux = magnification
    /// instantanée (accessibilité, QA).
    anim_on: bool,
    /// Handle de dispatch (clone) : `draw` enchaîne ses frame callbacks
    /// sans changer la signature de ses appelants.
    qh: QueueHandle<Self>,

    /// Dock affiché ? (étape 3 : présent dans le seul profil macOS-like —
    /// masqué il est réduit à une surface 1x1 transparente).
    visible: bool,

    pool: SlotPool,
    pool_capacity: usize,
    pointer: Option<wl_pointer::WlPointer>,
    exit: bool,
}

/// Vue minimale d'une application pour le dock (sans handle Wayland : le
/// rendu est testable et rendu en image hors session). Une tuile par
/// application, comme macOS — pas une par fenêtre.
struct DockItem {
    app_id: String,
    running: bool,
    activated: bool,
    minimized: bool,
}

/// Magnification du survol (planche `cupertino/03`, arbitrage du
/// 16/12/2026) : tuile 48 → 64 px au survol (+1/3), en 150 ms, ease-out
/// — la tuile grandit vers le haut, ancrée en bas.
const MAG_MS: u64 = 150;
const MAG_BOOST: f32 = 1.0 / 3.0;

/// Pastille d'application active (spec § 3) : `scaleY 0 → 1` en 150 ms,
/// ease-out, ancrée sur la ligne basse de la barre.
const IND_MS: u64 = 150;
/// Hauteur pleine de la pastille (px) — maquette 2026.
const IND_H: i32 = 4;

/// Rendu du dock (identité v0.7) : barre de verre, logo YAOR comme lanceur,
/// une tuile d'application (icône + dégradé), pastille d'état dessous,
/// survol = la tuile se soulève. Les applications épinglées restent
/// affichées fermées ; un séparateur ouvre la zone des apps non épinglées,
/// comme le dock de macOS. Pur : aucune dépendance Wayland.
///
/// `mag` : progression ease-out 0..1 de la magnification de la tuile
/// survolée (1.0 = grossie à 64 ; 0.0 = au repos). `ind` : progression
/// de la pastille d'app active (scaleY 0 → 1).
#[allow(clippy::too_many_arguments)]
fn paint_dock(
    canvas: &mut [u8],
    w: i32,
    h: i32,
    geom: &Geometry,
    theme: &Theme,
    items: &[DockItem],
    pinned: usize,
    hovered: Option<usize>,
    mag: f32,
    ind: f32,
    emblem: Option<(&[u8], i32)>,
    kit: Option<&yaor_ui::GlassKit>,
    origin: (i32, i32),
) {
    canvas.fill(0);
    match kit {
        Some(k) => k.paint(
            canvas,
            w,
            h,
            yaor_ui::Rect { x: 0, y: 0, w, h },
            Geometry::BAR_RADIUS.max(k.radius + 6),
            origin,
            true,
        ),
        None => fill_rrect_premul(canvas, w, h, 0, 0, w, h, Geometry::BAR_RADIUS, theme.panel_bg),
    }

    let tile = geom.icon as i32;
    let ty0 = geom.tile_y();
    for i in 0..Geometry::tiles(items.len()) {
        let tx0 = geom.tile_x(i);
        // Magnification du survol (planche `cupertino/03`) : la tuile
        // grandit de 48 à 64 px (`mag` = progression ease-out), ancrée en
        // bas — recentrée et étirée vers le haut. L'emblème réel (bitmap
        // figée au chargement) se déplace sans être ré-échantillonné :
        // repli visuel assumé.
        let k = if hovered == Some(i) { mag } else { 0.0 };
        let grow = (tile as f32 * MAG_BOOST * k).round() as i32;
        let size = tile + grow;
        let tx = tx0 - grow / 2;
        let ty = ty0 - grow;
        if i == 0 {
            // Lanceur : le VRAI logo (plus de disque ni de lettre « Y »).
            match emblem {
                Some((px, side)) => {
                    yaor_ui::blit(canvas, w, h, tx + (size - side) / 2, ty + (size - side) / 2, px, side, side);
                }
                None => yaor_ui::draw_tile(
                    canvas,
                    w,
                    h,
                    tx,
                    ty,
                    size,
                    yaor_ui::app_style("yaor-spotlight"),
                    0xFFFFFFFF,
                ),
            }
            continue;
        }
        let Some(item) = items.get(i - 1) else {
            continue;
        };

        // Séparateur vertical entre les applications épinglées et les
        // applications ouvertes non épinglées (dock macOS). Rien après les
        // épinglées s'il n'y a aucune application supplémentaire. Ancré à
        // la position au repos (la magnification ne le déforme pas).
        if i == 1 + pinned && items.len() > pinned {
            let sx = tx0 - geom.gap as i32 / 2;
            // Maquette Cupertino 03 : séparateur 1 × 40, centré sur la tuile.
            let sh = 40;
            let sy = ty0 + (tile - sh) / 2;
            for yy in sy..sy + sh {
                yaor_ui::put(canvas, w, h, sx, yy, theme.separator);
            }
        }

        // Tuile d'application dessinée ; une application minimisée est fondue.
        // Icône RÉELLE (freedesktop) au premier plan, tuile-glyphe en repli.
        let real = {
            let pad = (6.0 * size as f32 / tile as f32).round() as i32;
            blit_app_icon(canvas, w, h, &item.app_id, tx + pad, ty + pad, size - pad * 2)
        };
        if real {
            // Minimisée et sans focus : voile sombre sur l'icône (même
            // lecture que la tuile-glyphe fondue).
            if item.running && item.minimized && !item.activated {
                let vr = (8.0 * size as f32 / tile as f32).round() as i32;
                fill_rrect_premul(canvas, w, h, tx, ty, size, size, vr, 0x66000000);
            }
        } else {
            let mut style = yaor_ui::app_style(&item.app_id);
            let mut glyph = 0xFFFFFFFF;
            if item.running && item.minimized && !item.activated {
                style.top = yaor_ui::icons::mix(style.top, theme.panel_bg, 0.55);
                style.bottom = yaor_ui::icons::mix(style.bottom, theme.panel_bg, 0.55);
                glyph = yaor_ui::icons::mix(0xFFFFFFFF, theme.panel_bg, 0.4);
            }
            yaor_ui::draw_tile(canvas, w, h, tx, ty, size, style, glyph);
        }

        // Pastille d'état : pilule accent = app focus, point gris = ouverte,
        // rien si fermée (une épinglée fermée reste pleine, comme macOS).
        // Ancrée sous la position AU REPOS : la pastille ne monte pas avec
        // la tuile (comme macOS, le point reste sur la barre).
        if item.running && !item.minimized {
            let cx = tx0 + tile / 2;
            if item.activated {
                // scaleY 0 → 1 ancré bas : la pastille grandit depuis la
                // ligne basse (`ind` = progression ease-out).
                let ph = (IND_H as f32 * ind.clamp(0.0, 1.0)).round() as i32;
                if ph > 0 {
                    fill_rrect(canvas, w, h, cx - 6, h - 3 - ph, 12, ph, 2, theme.accent);
                }
            } else {
                fill_circle(canvas, w, h, cx, h - 5, 2, theme.rest_border());
            }
        }
    }
}

/// Une fenêtre du dock : handle foreign-toplevel + état affiché.
struct Entry {
    handle: ZwlrForeignToplevelHandleV1,
    title: String,
    app_id: String,
    activated: bool,
    minimized: bool,
}

/// Applications épinglées du dock (macOS-like) : toujours visibles, même
/// fermées, comme les icônes permanentes du dock macOS. Couple
/// (app_id Wayland, binaire lancé quand l'application est fermée).
/// Identités NATIVES YAOR (ADR-034 — les app_ids sont ceux des fenêtres
/// réelles) ; luciole/rio restent en surcharge : leurs tuiles
/// apparaissent alors comme applications ouvertes non épinglées.
const PINNED: &[(&str, &str)] = &[
    ("yaor-files", "yaor-explorateur"),
    ("yaor-terminal", "yaor-terminal"),
    ("yaor-settings", "yaor-settings"),
];

/// Tuile logique du dock : une par application (jamais une par fenêtre).
#[derive(Clone, Debug)]
struct Tile {
    app_id: String,
    /// Binaire à lancer si l'application est fermée (épinglées seulement).
    bin: Option<&'static str>,
    running: bool,
    activated: bool,
    minimized: bool,
}

/// Construit les tuiles : épinglées d'abord (état lu dans les fenêtres
/// publiées), puis applications ouvertes non épinglées, une seule tuile
/// par app_id comme macOS.
fn tiles(entries: &[Entry]) -> Vec<Tile> {
    let snapshot: Vec<(&str, bool, bool)> = entries
        .iter()
        .map(|e| (e.app_id.as_str(), e.activated, e.minimized))
        .collect();
    tiles_from(&snapshot)
}

/// Cœur pur de [`tiles`] : instantané `(app_id, active, minimisée)` des
/// fenêtres, testable sans handles Wayland.
fn tiles_from(windows: &[(&str, bool, bool)]) -> Vec<Tile> {
    let mut out: Vec<Tile> = Vec::new();
    for &(app, bin) in PINNED {
        let window = windows.iter().find(|(id, _, _)| *id == app);
        out.push(Tile {
            app_id: app.to_string(),
            bin: Some(bin),
            running: window.is_some(),
            activated: window.is_some_and(|(_, active, _)| *active),
            minimized: window.is_some_and(|(_, _, min)| *min),
        });
    }
    for &(app, activated, minimized) in windows {
        if PINNED.iter().any(|(pinned, _)| *pinned == app) {
            continue;
        }
        if out.iter().any(|t| t.app_id == app) {
            continue;
        }
        out.push(Tile {
            app_id: app.to_string(),
            bin: None,
            running: true,
            activated,
            minimized,
        });
    }
    out
}

impl Dock {
    fn ensure_pool(&mut self, w: i32, h: i32) {
        let need = (w * h * 4) as usize;
        if self.pool_capacity < need {
            self.pool = SlotPool::new(need, &self.shm).expect("création du slot pool");
            self.pool_capacity = need;
        }
    }

    /// Progression de la magnification de survol (1.0 au repos).
    fn mag_progress(&self) -> f32 {
        match self.mag_t0 {
            Some(t0) => yaor_ui::widgets::ease_out(t0.elapsed().as_millis() as f32 / MAG_MS as f32),
            None => 1.0,
        }
    }

    /// Progression de la pastille d'app active (spec § 3). Un changement
    /// d'application activée relance la croissance ; `anim_ms = 0` affiche
    /// la pastille pleine d'emblée (accessibilité, QA).
    fn ind_progress(&mut self) -> f32 {
        let active = tiles(&self.entries)
            .iter()
            .find(|t| t.activated)
            .map(|t| t.app_id.clone());
        if active != self.active_app {
            self.active_app = active;
            self.ind_t0 = if self.anim_on {
                Some(std::time::Instant::now())
            } else {
                None
            };
            return if self.anim_on { 0.0 } else { 1.0 };
        }
        match self.ind_t0 {
            Some(t0) if (t0.elapsed().as_millis() as u64) < IND_MS => {
                yaor_ui::widgets::ease_out(t0.elapsed().as_millis() as f32 / IND_MS as f32)
            }
            Some(_) => {
                self.ind_t0 = None;
                1.0
            }
            None => 1.0,
        }
    }

    /// Rendu de la barre : fond arrondi prémultiplié (surface transparente
    /// hors de la barre), tuiles emblème + fenêtres, point de focus.
    /// Journal : jeton « dock : rendu » (au terme de la magnification).
    fn draw(&mut self) {
        let w = self.width as i32;
        let h = self.height as i32;
        if w <= 0 || h <= 0 {
            return;
        }
        // Progression de la magnification figée pour ce rendu (avant que le
        // buffer n'emprunte `self.pool` mutably).
        let mag = self.mag_progress();
        let ind = self.ind_progress();
        self.ensure_pool(w, h);
        let stride = w * 4;
        let (buffer, mut canvas) = self
            .pool
            .create_buffer(w, h, stride, wl_shm::Format::Argb8888)
            .expect("création du buffer du dock");
        if !self.visible {
            // Profil non macOS-like (étape 3) : surface réduite à 1x1 et
            // buffer transparent — rien à l'écran, aucune zone réservée.
            canvas.fill(0);
            self.layer
                .wl_surface()
                .damage_buffer(0, 0, w, h);
            buffer
                .attach_to(self.layer.wl_surface())
                .expect("attach dock");
            self.layer.commit();
            // Jeton QA : le masquage n'a PAS de ligne « rendu » ci-dessous
            // (return avant le log) — sans ce jeton, un harnais qui greffe
            // dessus le configure(1,1) croit à un configure perdu
            // (leçon sondages 1/2/2b : tout se passe nominalement).
            eprintln!(
                "{PROG}: [{:.3}] masqué : tampon {w}x{} transparent attaché",
                uptime(),
                h
            );
            return;
        }
        {
            // Fond transparent : wl_shm ne garantit pas un buffer vierge
            // (slots réutilisés) — paint_dock efface avant de peindre.
            let (sw, sh) = GLASS.screen();
            let apps = tiles(&self.entries);
            let items: Vec<DockItem> = apps
                .iter()
                .map(|t| DockItem {
                    app_id: t.app_id.clone(),
                    running: t.running,
                    activated: t.activated,
                    minimized: t.minimized,
                })
                .collect();
            let kit = GLASS.kit();
            paint_dock(
                &mut canvas,
                w,
                h,
                &self.geom,
                &self.theme,
                &items,
                PINNED.len(),
                self.hovered,
                mag,
                ind,
                self.emblem.as_deref().map(|px| (px, self.emblem_px as i32)),
                kit.as_deref(),
                // La barre est centrée en bas : origine écran du pixel (0,0).
                ((sw - w) / 2, sh - h - self.geom.margin_bottom as i32),
            );
        }
        self.layer
            .wl_surface()
            .damage_buffer(0, 0, w, h);
        buffer
            .attach_to(self.layer.wl_surface())
            .expect("attach dock");
        self.layer.commit();
        if mag < 1.0 || ind < 1.0 {
            // Pas suivant d'une animation (spec § 3) : le frame callback du
            // compositor relancera `frame` → `draw` (chaîne sans timer).
            self.layer
                .wl_surface()
                .frame(&self.qh, self.layer.wl_surface().clone());
        } else {
            let focus = tiles(&self.entries)
                .iter()
                .position(|t| t.activated)
                .map(|i| (i + 1).to_string())
                .unwrap_or_else(|| "-".into());
            eprintln!(
                "{PROG}: [{:.3}] dock : rendu {} tuile(s) {}x{} focus={}",
                uptime(),
                Geometry::tiles(tiles(&self.entries).len()),
                w,
                h,
                focus
            );
        }
    }

    /// Recalcule la largeur de la barre après un changement de la liste des
    /// fenêtres : `set_size` + commit déclenchent l'arrange du compositor,
    /// qui renvoie un configure — le redessin part de là (jamais de buffer
    /// attaché à une taille que le compositor n'a pas encore validée).
    fn sync_size(&mut self) {
        // Masqué (profil non macOS-like) : la surface reste 1x1, la liste
        // des fenêtres ne la redimensionne pas.
        if !self.configured || !self.visible {
            return;
        }
        let target = self.geom.width(self.tile_count());
        if target != self.width {
            self.layer.set_size(target, self.geom.height);
            self.layer.commit();
        } else {
            self.draw();
        }
    }

    /// Affiche ou masque la barre (étape 3). Masquée : surface 1x1
    /// transparente (aucune zone exclusive, rien à l'écran) ; affichée :
    /// largeur des tuiles redemandée, le redessin part du configure.
    fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
        if !visible {
            self.layer.set_size(1, 1);
            self.layer.commit();
        } else if self.configured {
            // Largeur inconnue : on redemande celle du contenu actuel.
            self.width = 0;
            self.layer
                .set_size(self.geom.width(self.tile_count()), self.geom.height);
            self.layer.commit();
        }
    }

    /// Rechargement au SIGHUP (étape 3) : le compositor applique le nouveau
    /// profil, le dock suit — thème, géométrie `[dock]` et visibilité
    /// (profil macOS-like seul). Journal : jeton « dock : masqué ».
    /// Taille de sortie (v0.7) : alignement du flou sur le fond d'écran.
    fn note_output(&mut self, output: &wl_output::WlOutput) {
        let Some(info) = self.output_state.info(output) else {
            return;
        };
        let size = info
            .logical_size
            .or_else(|| info.modes.iter().find(|m| m.current).map(|m| m.dimensions));
        if let Some((w, h)) = size {
            if GLASS.set_screen(w, h) && GLASS.kit().is_some() && self.visible {
                self.draw();
            }
        }
    }

    fn reload_config(&mut self) {
        let (cfg, src) = yaor_config::DesktopConfig::load();
        self.theme = Theme::from_config(&cfg.theme);
        self.launcher = cfg.clients.for_profile(cfg.profile.name).launcher.clone();
        self.anim_on = cfg.theme.anim_ms > 0;
        GLASS.configure(
            &cfg.theme,
            &cfg.wallpaper.path,
            cfg.wallpaper.fit == yaor_config::ImageFit::Cover,
        );
        self.geom = Geometry::from_config(&cfg.dock);
        let visible = dock_visible(cfg.profile.name);
        eprintln!(
            "{PROG}: [{:.3}] rechargement : profil {} - dock {} (accent #{:06X}, source {})",
            uptime(),
            match cfg.profile.name {
                Some(p) => p.as_str(),
                None => "aucun",
            },
            if visible { "affiché" } else { "masqué" },
            self.theme.accent & 0x00FF_FFFF,
            match src {
                Some(p) => p.display().to_string(),
                None => "défauts".to_string(),
            }
        );
        if visible != self.visible {
            self.set_visible(visible);
        } else if visible {
            // Thème éventuellement neuf et `[dock]` éventuellement modifié :
            // taille redemandée, le configure déclenche le redessin.
            self.width = 0;
            self.sync_size();
        }
    }

    /// Nombre de tuiles d'application affichées (hors emblème).
    fn tile_count(&self) -> usize {
        tiles(&self.entries).len()
    }

    /// Clic sur une tuile : emblème = lanceur d'applications (rôle
    /// `launcher`, défaut yaor-spotlight — ADR-034), application ouverte =
    /// restauration si minimisée puis activation, application épinglée
    /// fermée = lancement.
    fn click(&mut self, x: f64) {
        let apps = tiles(&self.entries);
        let Some(idx) = self.geom.hit(apps.len(), x) else {
            eprintln!("{PROG}: [{:.3}] dock : clic hors tuile x={x}", uptime());
            return;
        };
        if idx == 0 {
            if self.launcher.is_empty() {
                eprintln!("{PROG}: [{:.3}] dock : rôle launcher désactivé", uptime());
            } else {
                self.launch(&self.launcher);
            }
            return;
        }
        let Some(tile) = apps.get(idx - 1) else {
            return;
        };
        if !tile.running {
            if let Some(bin) = tile.bin {
                self.launch(bin);
            }
            return;
        }
        let Some(seat) = self.seat_object.clone() else {
            eprintln!("{PROG}: [{:.3}] dock : seat absent", uptime());
            return;
        };
        // Une tuile = une application : privilégie sa fenêtre active, sinon
        // une fenêtre non minimisée, sinon la première.
        let window = self
            .entries
            .iter()
            .find(|e| e.app_id == tile.app_id && e.activated)
            .or_else(|| {
                self.entries
                    .iter()
                    .find(|e| e.app_id == tile.app_id && !e.minimized)
            })
            .or_else(|| self.entries.iter().find(|e| e.app_id == tile.app_id));
        let Some(entry) = window else {
            return;
        };
        if entry.minimized {
            entry.handle.unset_minimized();
            eprintln!("{PROG}: [{:.3}] dock : restauration envoyée idx={idx}", uptime());
        }
        entry.handle.activate(&seat);
        eprintln!("{PROG}: [{:.3}] dock : activation envoyée idx={idx}", uptime());
    }

    /// Lance un binaire du bureau dans la session courante (environnement
    /// WAYLAND_DISPLAY/DISPLAY hérité du compositor).
    fn launch(&self, bin: &str) {
        eprintln!("{PROG}: [{:.3}] dock : lancement {bin} demandé", uptime());
        match Command::new(bin).spawn() {
            Ok(child) => eprintln!(
                "{PROG}: [{:.3}] dock : lancement {bin} (pid {})",
                uptime(),
                child.id()
            ),
            Err(e) => eprintln!("{PROG}: [{:.3}] dock : échec lancement {bin} : {e}", uptime()),
        }
    }
}

// ---------------------------------------------------------------------------
// Handlers sctk
// ---------------------------------------------------------------------------

impl CompositorHandler for Dock {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_factor: i32,
    ) {
    }

    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_transform: wl_output::Transform,
    ) {
    }

    fn frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        _time: u32,
    ) {
        // Magnification du survol : un redessin par frame callback (chaîne
        // demandée par `draw`) — la chaîne s'arrête à progression 1.
        if surface == self.layer.wl_surface() && self.mag_progress() < 1.0 {
            self.draw();
        }
    }

    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for Dock {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        self.note_output(&output);
    }

    fn update_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        self.note_output(&output);
    }

    fn output_destroyed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }
}

impl LayerShellHandler for Dock {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
        eprintln!("{PROG}: couche fermée par le compositor");
        self.exit = true;
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        // Largeur calculée par le dock, validée par le compositor (borner à
        // la sortie) : on dessine EXACTEMENT la taille annoncée.
        self.width = if configure.new_size.0 == 0 {
            self.geom.width(self.tile_count())
        } else {
            configure.new_size.0
        };
        self.height = if configure.new_size.1 == 0 {
            self.geom.height
        } else {
            configure.new_size.1
        };
        if !self.configured {
            self.configured = true;
            eprintln!(
                "{PROG}: [{:.3}] dock configuré {}x{}",
                uptime(),
                self.width,
                self.height
            );
        }
        self.draw();
    }
}

impl SeatHandler for Dock {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: wl_seat::WlSeat) {
        self.seat_object = Some(seat);
    }

    fn new_capability(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        // ATTENTION : new_seat n'est pas invoqué pour les seats liés par
        // SeatState::new (burst initial) — seule la capability arrive.
        self.seat_object = Some(seat.clone());
        // Pas de clavier : le dock ne prend jamais le focus (Keyboard
        // interactivity None) — seulement le pointeur.
        if capability == Capability::Pointer && self.pointer.is_none() {
            let pointer = self
                .seat_state
                .get_pointer(qh, &seat)
                .expect("pointeur indisponible");
            self.pointer = Some(pointer);
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer && self.pointer.is_some() {
            self.pointer.take().unwrap().release();
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for Dock {
    fn pointer_frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _pointer: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        use PointerEventKind::*;
        for event in events {
            if event.surface != *self.layer.wl_surface() {
                continue;
            }
            let x = event.position.0;
            match event.kind {
                Enter { .. } | Motion { .. } => {
                    let hovered = self.geom.hit(self.tile_count(), x);
                    if hovered != self.hovered {
                        self.hovered = hovered;
                        // La magnification repart de zéro pour la tuile
                        // survolée (spec §3 : 150 ms ease-out) ; animations
                        // coupées : elle s'applique d'emblée.
                        self.mag_t0 = if self.anim_on {
                            hovered.map(|_| std::time::Instant::now())
                        } else {
                            None
                        };
                        self.draw();
                    }
                }
                Leave { .. } => {
                    if self.hovered.take().is_some() {
                        self.mag_t0 = None;
                        self.draw();
                    }
                }
                Press { button, .. } => {
                    if button == 0x110 {
                        eprintln!(
                            "{PROG}: [{:.3}] dock : presse à ({}, {})",
                            uptime(),
                            x as i32,
                            event.position.1 as i32
                        );
                        self.click(x);
                    }
                }
                _ => {}
            }
        }
    }
}

impl ShmHandler for Dock {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

// ---------------------------------------------------------------------------
// Foreign-toplevel : liste des fenêtres + activation
// ---------------------------------------------------------------------------

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for Dock {
    // L'événement toplevel crée un objet (new_id) : la spécialisation
    // `event_created_child` est obligatoire (sinon panic au premier
    // toplevel) — même branchement que la taskbar du panel.
    wayland_client::event_created_child!(Dock, ZwlrForeignToplevelManagerV1, [
        wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (
            ZwlrForeignToplevelHandleV1,
            ()
        ),
    ]);

    fn event(
        state: &mut Self,
        _manager: &ZwlrForeignToplevelManagerV1,
        event: ManagerEvent,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ManagerEvent::Toplevel { toplevel } => {
                state.entries.push(Entry {
                    handle: toplevel,
                    title: String::new(),
                    app_id: String::new(),
                    activated: false,
                    minimized: false,
                });
                eprintln!(
                    "{PROG}: [{:.3}] dock : fenêtre ajoutée (total={})",
                    uptime(),
                    state.entries.len()
                );
                state.sync_size();
            }
            ManagerEvent::Finished => {
                state.entries.clear();
                state.sync_size();
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for Dock {
    fn event(
        state: &mut Self,
        handle: &ZwlrForeignToplevelHandleV1,
        event: ToplevelEvent,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // Tableau d'états : couples (état, valeur) u32 — maximized=0,
        // minimized=1, activated=2 (contrat du protocole wlr).
        const MINIMIZED: u32 = 1;
        const ACTIVATED: u32 = 2;
        let decode = |bytes: &Vec<u8>| -> (bool, bool) {
            let mut min = false;
            let mut act = false;
            for chunk in bytes.chunks_exact(8) {
                let s = u32::from_ne_bytes(chunk[0..4].try_into().unwrap());
                match s {
                    MINIMIZED => min = true,
                    ACTIVATED => act = true,
                    _ => {}
                }
            }
            (min, act)
        };
        match event {
            ToplevelEvent::Title { title } => {
                if let Some(e) = state.entries.iter_mut().find(|e| e.handle == *handle) {
                    e.title = title;
                }
            }
            ToplevelEvent::AppId { app_id } => {
                if let Some(e) = state.entries.iter_mut().find(|e| e.handle == *handle) {
                    e.app_id = app_id;
                }
                // L'identité décide de la tuile (une par application, les
                // épinglées fusionnent) : la largeur peut changer.
                state.sync_size();
            }
            ToplevelEvent::State { state: bytes } => {
                let (minimized, activated) = decode(&bytes);
                if let Some(e) = state.entries.iter_mut().find(|e| e.handle == *handle) {
                    e.minimized = minimized;
                    e.activated = activated;
                }
            }
            ToplevelEvent::Done => {
                state.draw();
            }
            ToplevelEvent::Closed => {
                if let Some(idx) = state.entries.iter().position(|e| e.handle == *handle) {
                    state.entries.remove(idx);
                }
                eprintln!(
                    "{PROG}: [{:.3}] dock : fenêtre fermée (total={})",
                    uptime(),
                    state.entries.len()
                );
                state.sync_size();
            }
            _ => {}
        }
    }
}

delegate_compositor!(Dock);
delegate_output!(Dock);
delegate_shm!(Dock);
delegate_seat!(Dock);
delegate_pointer!(Dock);
delegate_layer!(Dock);
delegate_registry!(Dock);

impl ProvidesRegistryState for Dock {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

// ---------------------------------------------------------------------------
// Démarrage
// ---------------------------------------------------------------------------

fn usage(out: &mut dyn std::io::Write) {
    let _ = writeln!(out, "Usage: {PROG} [--help] [--version]");
    let _ = writeln!(
        out,
        "Dock du profil macOS-like (barre layer-shell flottante, tuiles des fenêtres)"
    );
    let _ = writeln!(out, "  --help      affiche cette aide");
    let _ = writeln!(out, "  --version   affiche la version du produit");
}

/// Charge thème et emblème (`desktop.toml`) — une lecture et un décodage
/// uniques au démarrage, comme le panel.
fn load_assets(
    cfg: &yaor_config::DesktopConfig,
    src: Option<&std::path::Path>,
    emblem_px: u32,
) -> (Theme, Option<Vec<u8>>) {
    let theme = Theme::from_config(&cfg.theme);
    GLASS.configure(
        &cfg.theme,
        &cfg.wallpaper.path,
        cfg.wallpaper.fit == yaor_config::ImageFit::Cover,
    );
    eprintln!(
        "{PROG}: [{:.3}] verre : {}",
        uptime(),
        if GLASS.kit().is_some() { "actif" } else { "plat" }
    );
    eprintln!(
        "{PROG}: [{:.3}] thème : accent #{:06X} panel #{:06X} source {}",
        uptime(),
        theme.accent & 0x00FF_FFFF,
        theme.panel_bg & 0x00FF_FFFF,
        match src {
            Some(p) => p.display().to_string(),
            None => "défauts".to_string(),
        }
    );
    let emblem = if cfg.logo.path.is_empty() {
        eprintln!("{PROG}: emblème : absent (logo.path vide)");
        None
    } else {
        match yaor_assets::load_image(std::path::Path::new(&cfg.logo.path)) {
            Some(img) => {
                let px = yaor_assets::resize(&img, emblem_px, emblem_px).to_argb8888();
                eprintln!(
                    "{PROG}: [{:.3}] emblème : {} {}x{} -> {}x{}",
                    uptime(),
                    cfg.logo.path,
                    img.w,
                    img.h,
                    emblem_px,
                    emblem_px
                );
                Some(px)
            }
            None => {
                eprintln!(
                    "{PROG}: [{:.3}] emblème : {} illisible - repli ambre",
                    uptime(),
                    cfg.logo.path
                );
                None
            }
        }
    };
    (theme, emblem)
}

fn main() -> std::process::ExitCode {
    // Arguments : pas de connexion Wayland pour --help/--version (les
    // contrôles de build interrogent le binaire sans session).
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        None => {}
        Some("--help" | "-h") => {
            usage(&mut std::io::stdout());
            return std::process::ExitCode::SUCCESS;
        }
        Some("--version" | "-V") => {
            println!("{PROG} {VERSION}");
            return std::process::ExitCode::SUCCESS;
        }
        Some(other) => {
            usage(&mut std::io::stderr());
            eprintln!("{PROG}: argument inconnu : {other}");
            return std::process::ExitCode::FAILURE;
        }
    }

    let (cfg, src) = yaor_config::DesktopConfig::load();
    let geom = Geometry::from_config(&cfg.dock);
    let emblem_px = geom.icon - 4;
    let (theme, emblem) = load_assets(&cfg, src.as_deref(), emblem_px);
    eprintln!(
        "{PROG}: [{:.3}] géométrie : {}x{} tuile {} pas {} marge {}",
        uptime(),
        geom.width(0),
        geom.height,
        geom.icon,
        geom.gap,
        geom.margin_bottom
    );
    // Profil élu (étape 3) : hors profil macOS-like le dock démarre masqué.
    // Journalisé avant la connexion (contrôle de configuration hors session).
    let visible = dock_visible(cfg.profile.name);
    eprintln!(
        "{PROG}: [{:.3}] profil : {} - dock {}",
        uptime(),
        match cfg.profile.name {
            Some(p) => p.as_str(),
            None => "aucun",
        },
        if visible { "affiché" } else { "masqué" }
    );

    let conn = match Connection::connect_to_env() {
        Ok(conn) => conn,
        Err(e) => {
            eprintln!("{PROG}: connexion au compositor impossible : {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let (globals, mut event_queue) = registry_queue_init(&conn).expect("registre wayland");
    let qh = event_queue.handle();

    let compositor = CompositorState::bind(&globals, &qh).expect("wl_compositor indisponible");
    let layer_shell = LayerShell::bind(&globals, &qh).expect("layer-shell indisponible");
    let shm = Shm::bind(&globals, &qh).expect("wl_shm indisponible");

    // Barre : couche Top (au-dessus des fenêtres), ancrée en bas seulement —
    // le compositor la CENTRE horizontalement (arrange du layer-map) et,
    // faute de zone exclusive, les fenêtres gardent tout l'écran.
    let surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(&qh, surface, Layer::Top, Some(NAMESPACE), None);
    // Masqué (profil non macOS-like) : surface 1x1, il ne revient qu'au
    // SIGHUP qui élit le profil macOS-like.
    layer.set_anchor(Anchor::BOTTOM);
    layer.set_margin(0, 0, geom.margin_bottom as i32, 0);
    // Visible d'emblée (profil macOS-like au démarrage) : largeur des
    // applications épinglées, qui sont affichées même sans fenêtre. Un
    // `geom.width(0)` ne demanderait que la tuile d'emblème (76 px) et le
    // dock resterait trop étroit pour ses tuiles.
    let initial_apps = if visible { PINNED.len() } else { 0 };
    layer.set_size(
        if visible { geom.width(initial_apps) } else { 1 },
        if visible { geom.height } else { 1 },
    );
    layer.set_exclusive_zone(0);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    // Commit initial sans buffer : déclenche le configure du compositor,
    // qui pilote le premier rendu (modèle simple_layer).
    layer.commit();

    let initial_need = geom.width(8) as usize * geom.height as usize * 4;
    let pool = SlotPool::new(initial_need, &shm).expect("création du slot pool");

    let mut dock = Dock {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        layer,
        geom,
        width: 0,
        height: geom.height,
        configured: false,
        theme,
        emblem,
        emblem_px,
        entries: Vec::new(),
        foreign_manager: None,
        seat_object: None,
        hovered: None,
        mag_t0: None,
        active_app: None,
        ind_t0: None,
        anim_on: cfg.theme.anim_ms > 0,
        launcher: cfg.clients.for_profile(cfg.profile.name).launcher.clone(),
        qh: qh.clone(),
        visible,
        pool,
        pool_capacity: initial_need,
        pointer: None,
        exit: false,
    };
    eprintln!("{PROG}: [{:.3}] démarré (version {VERSION})", uptime());

    // Foreign-toplevel : liste des fenêtres + activation. Global absent
    // (compositor ancien) : le dock reste à la tuile emblème, non bloquant.
    match dock
        .registry_state
        .bind_one::<ZwlrForeignToplevelManagerV1, Dock, ()>(&qh, 1..=1, ())
    {
        Ok(manager) => dock.foreign_manager = Some(manager),
        Err(e) => eprintln!("{PROG}: foreign-toplevel indisponible : {e:?}"),
    }

    // SIGHUP (étape 3) : même rechargement que le panel — l'attente
    // surveille le fd Wayland et le tube du signal.
    let hup_tube = yaor_config::hup::install();
    // Flush AVANT la première attente : commit initial + bind
    // foreign-toplevel dorment dans le tampon local du socket —
    // `hup::wait` polle un socket silencieux sinon (le configure du
    // compositor n'arrive jamais, le dock reste noir). Le flush du
    // `blocking_dispatch` n'est atteint qu'APRÈS cette attente.
    let _ = conn.flush();
    while !dock.exit {
        if let Some(tube) = hup_tube {
            let wl_fd = conn.backend().poll_fd().as_raw_fd();
            if yaor_config::hup::wait(wl_fd, tube) {
                dock.reload_config();
                let _ = conn.flush();
            }
        }
        if event_queue.blocking_dispatch(&mut dock).is_err() {
            break;
        }
        // Flush de fin d'itération : les commits des handlers
        // (redessins, set_size après ajout/retrait de fenêtre) partent
        // aussitôt — sinon ils dorment dans le tampon local jusqu'à un
        // événement fortuit (leçon t-yaor-dock : la barre ne
        // grandissait qu'au passage du pointeur, qui réveillait le
        // socket).
        let _ = conn.flush();
    }
    eprintln!("{PROG}: [{:.3}] arrêt", uptime());
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {

    /// Rend le dock (VRAI code de dessin) sur le fond d'écran :
    /// `YAOR_PREVIEW_DIR=/tmp/x cargo test -p yaor-dock apercu`.
    #[test]
    fn apercu_dock_en_verre() {
        let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/../yaor-assets/assets");
        let (sw, sh) = (1280i32, 720i32);
        let wall_path = format!("{assets}/fond_ecran.png");
        let cfg = yaor_config::presets::glass_braise();
        let geom = Geometry::from_config(&yaor_config::DockConfig::default());
        let theme = Theme::from_config(&cfg);
        let kit = yaor_ui::GlassKit::build(
            &cfg,
            (sw, sh),
            yaor_assets::wallpaper_argb(&wall_path, true, sw as u32, sh as u32),
        )
        .expect("verre");
        let emblem_px = geom.icon as i32 - 4;
        let logo = yaor_assets::load_image(std::path::Path::new(&format!("{assets}/logo.png")))
            .map(|img| yaor_assets::resize(&img, emblem_px as u32, emblem_px as u32).to_argb8888());
        let items = vec![
            DockItem { app_id: "yaor-files".into(), running: true, activated: true, minimized: false },
            DockItem { app_id: "yaor-terminal".into(), running: true, activated: false, minimized: false },
            DockItem { app_id: "yaor-settings".into(), running: false, activated: false, minimized: false },
            DockItem { app_id: "firefox".into(), running: true, activated: false, minimized: false },
            DockItem { app_id: "vlc".into(), running: true, activated: false, minimized: true },
        ];
        let (w, h) = (geom.width(items.len()) as i32, geom.height as i32);
        let mut bar = vec![0u8; (w * h * 4) as usize];
        paint_dock(
            &mut bar,
            w,
            h,
            &geom,
            &theme,
            &items,
            PINNED.len(),
            Some(2),
            1.0, // magnification pleine : l'aperçu montre le survol
            1.0, // pastille d'app active pleine
            logo.as_deref().map(|p| (p, emblem_px)),
            Some(&kit),
            ((sw - w) / 2, sh - h - geom.margin_bottom as i32),
        );
        assert_eq!(bar[3], 0, "coin transparent");
        assert_eq!(bar[((h / 2 * w + w / 2) * 4 + 3) as usize], 255, "barre opaque au centre");

        if let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") {
            let mut desk = yaor_assets::wallpaper_argb(&wall_path, true, sw as u32, sh as u32)
                .unwrap_or_else(|| vec![24u8; (sw * sh * 4) as usize]);
            yaor_ui::blit(&mut desk, sw, sh, (sw - w) / 2, sh - h - geom.margin_bottom as i32, &bar, w, h);
            let mut out = format!("P6\n{sw} {sh}\n255\n").into_bytes();
            for p in desk.chunks_exact(4) {
                out.extend_from_slice(&[p[2], p[1], p[0]]);
            }
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(format!("{dir}/dock.ppm"), out).unwrap();
        }
    }
    use super::*;

    #[test]
    fn dock_masque_hors_profil_macos_like() {
        use yaor_config::Profile;
        // Profil absent : le dock lancé s'affiche (comportement étape 2).
        assert!(dock_visible(None));
        assert!(dock_visible(Some(Profile::Macos)));
        assert!(!dock_visible(Some(Profile::Classic)));
        assert!(!dock_visible(Some(Profile::Tiling)));
    }

    #[test]
    fn survol_magnifie_la_tuile_vers_le_haut() {
        // Planche `cupertino/03` : la tuile survolée grandit de 48 à 64 px,
        // ancrée en bas — la bande au-dessus de la tuile au repos se remplit.
        let geom = Geometry::from_config(&yaor_config::DockConfig::default());
        let theme = Theme::CANONIQUE;
        let items = vec![DockItem {
            app_id: "rio".into(),
            running: true,
            activated: false,
            minimized: false,
        }];
        let (w, h) = (geom.width(1) as i32, geom.height as i32);
        let mut rest = vec![0u8; (w * h * 4) as usize];
        let mut hot = vec![0u8; (w * h * 4) as usize];
        paint_dock(&mut rest, w, h, &geom, &theme, &items, 0, None, 0.0, 1.0, None, None, (0, 0));
        paint_dock(&mut hot, w, h, &geom, &theme, &items, 0, Some(1), 1.0, 1.0, None, None, (0, 0));
        // Tuile 1 : x0 = 10 + (48 + 10) = 68, centre 92 ; ty au repos = 18,
        // grossie de 16 : oy = 18 - 16 = 2 → le pixel (91, 8) est dans la tuile.
        let lum = |b: &Vec<u8>, x: i32, y: i32| {
            let i = ((y * w + x) * 4) as usize;
            (b[i] + b[i + 1] + b[i + 2]) as i64
        };
        assert!(
            lum(&hot, 91, 8) > lum(&rest, 91, 8) + 30,
            "la tuile magnifiée atteint y=8 : {} vs {}",
            lum(&hot, 91, 8),
            lum(&rest, 91, 8)
        );
        // La tuile grossit aussi vers le bas de sa propre boîte (ty=14 au
        // repos : y=20 est tuile dans les deux cas — pas de régression).
        assert!(lum(&hot, 91, 20) > 30 && lum(&rest, 91, 20) > 30);
    }

    #[test]
    fn pastille_active_grandit_depuis_la_ligne_basse() {
        // Spec §3 : la pastille de l'app active fait scaleY 0 → 1, ancrée
        // en bas. Progression 0 : rien ; 0.5 : moitié ; 1 : 4 px pleins.
        let geom = geometrie();
        let theme = Theme::CANONIQUE;
        let items = vec![DockItem {
            app_id: "rio".into(),
            running: true,
            activated: true,
            minimized: false,
        }];
        let (w, h) = (geom.width(1) as i32, geom.height as i32);
        let cx = geom.tile_x(1) + geom.icon as i32 / 2;
        let render = |ind: f32| {
            let mut buf = vec![0u8; (w * h * 4) as usize];
            paint_dock(&mut buf, w, h, &geom, &theme, &items, 0, None, 0.0, ind, None, None, (0, 0));
            buf
        };
        let accent = |b: &Vec<u8>, y: i32| {
            let i = ((y * w + cx) * 4) as usize;
            (b[i + 2] as i32) > 0xB0 && (b[i] as i32) < 0x70
        };
        let vide = render(0.0);
        assert!(!accent(&vide, h - 5), "progression 0 : aucune pastille");
        let moitie = render(0.5);
        assert!(accent(&moitie, h - 4), "moitié : pastille basse présente");
        assert!(!accent(&moitie, h - 6), "moitié : pas encore en haut");
        let pleine = render(1.0);
        assert!(accent(&pleine, h - 6), "pleine : 4 px (h-7..h-3)");
        assert!(accent(&pleine, h - 4), "pleine : bas de pastille");
    }

    fn geometrie() -> Geometry {
        Geometry::from_config(&yaor_config::DockConfig::default())
    }

    #[test]
    fn geometrie_par_defaut_centree_et_bornee() {
        let g = geometrie();
        // Planche `cupertino/03` (arbitrage 16/12/2026) : hauteur 85, tuiles 48.
        assert_eq!((g.height, g.icon), (85, 48));
        // Emblème seul : 2 marges + 1 tuile.
        assert_eq!(g.width(0), 2 * 10 + 48);
        // Deux fenêtres : emblème + 2 tuiles + 2 espaces (écart 10).
        assert_eq!(g.width(2), 2 * 10 + 3 * 48 + 2 * 10);
        assert_eq!(g.tile_y(), 18, "tuile centrée verticalement");
    }

    #[test]
    fn configuration_aberrante_reste_utilisable() {
        let bas = Geometry::from_config(&yaor_config::DockConfig {
            height: 0,
            icon: 0,
        });
        assert_eq!(bas.height, Geometry::MIN_H);
        assert_eq!(bas.icon, Geometry::MIN_ICON);
        let haut = Geometry::from_config(&yaor_config::DockConfig {
            height: 9_000,
            icon: 9_000,
        });
        assert_eq!(haut.height, Geometry::MAX_H);
        assert_eq!(haut.icon, Geometry::MAX_H - 16, "tuile laissée dans la barre");
    }

    #[test]
    fn clic_sur_la_tuile_correspond_au_bon_indice() {
        let g = geometrie();
        // Tuile 0 (emblème) : de 10 à 58 px (tuile 48, écart 10).
        assert_eq!(g.hit(1, 10.0), Some(0));
        assert_eq!(g.hit(1, 57.9), Some(0));
        // Espace entre deux tuiles : aucun clic.
        assert_eq!(g.hit(2, 60.0), None);
        // Tuile 1 : 68 px (première application).
        assert_eq!(g.hit(2, 68.0), Some(1));
        // Hors de la barre, à droite.
        assert_eq!(g.hit(2, (g.width(2) + 5) as f64), None);
        // Une seule application : la tuile 2 n'existe pas.
        assert_eq!(g.hit(1, g.tile_x(2) as f64), None);
    }

    #[test]
    fn tuiles_epinglees_toujours_visibles_et_une_par_application() {
        // Terminal actif, explorateur ouvert, deux fenêtres Firefox,
        // Réglages fermé.
        let windows = [
            ("yaor-terminal", true, false),
            ("yaor-files", false, false),
            ("firefox", false, false),
            ("firefox", false, true),
        ];
        let t = tiles_from(&windows);
        // Les trois épinglées + une seule tuile Firefox.
        assert_eq!(t.len(), PINNED.len() + 1);
        assert_eq!(t[0].app_id, "yaor-files");
        assert!(t[0].running, "Explorateur ouvert");
        assert_eq!(t[1].app_id, "yaor-terminal");
        assert!(t[1].running && t[1].activated, "Terminal actif");
        assert_eq!(t[2].app_id, "yaor-settings");
        assert!(!t[2].running, "Réglages épinglé mais fermé");
        assert_eq!(t[3].app_id, "firefox");
        assert!(t[3].running && !t[3].minimized, "première fenêtre Firefox");
        // Deux fenêtres de la même app ne créent jamais deux tuiles.
        assert_eq!(t.iter().filter(|t| t.app_id == "firefox").count(), 1);
    }

    #[test]
    fn largeur_initiale_couvre_les_epinglees() {
        let g = geometrie();
        // Dock visible sans aucune fenêtre : la largeur couvre l'emblème ET
        // les trois épinglées (sinon les tuiles sont hors surface, comme le
        // montrait la sonde fonctionnelle).
        assert_eq!(g.width(PINNED.len()), g.width(3));
        assert!(g.width(PINNED.len()) > g.width(0));
        // La dernière épinglée est cliquable dans cette largeur.
        let x = g.tile_x(3) as f64 + g.icon as f64 / 2.0;
        assert_eq!(g.hit(PINNED.len(), x), Some(3));
        assert!(x < g.width(PINNED.len()) as f64);
    }

}
