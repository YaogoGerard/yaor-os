// yaor-panel — panneau du bureau YAOR (jalon v0.6 « Caméléon », étape 1).
//
// Premier client layer-shell du système : barre supérieure ancrée en haut
// (couche Top, zone exclusive de 24 px — le compositor soustrait la bande
// du tiling, cf. policy.rs). Bouton menu ouvrant un volet (couche Overlay,
// clavier exclusif pendant l'ouverture) peuplé des apps YAOR de démo
// (waytest, xwtest) — décision produit v0.6 : pas de scan .desktop.
//
// Redesign v0.6 (passation) : la barre suit le PROFIL — volet menu +
// taskbar dessinées d'après docs/05-ui-ux/design/ (Classique.png : pas de
// barre haute, taskbar basse centrée, volet menu centré au-dessus d'elle
// (Windows 11) ; macOS-like.png : barre de
// menus + dialog « Profils de bureau » ; Tiling.png : espaces 1-5 + tray).
// Les libellés sont rendus par la police réelle yaor-ui::text (Noto Sans
// Regular/Bold embarquée — minuscules + accents), plus de bitmap 5x7.
//
// Modèle : examples/simple_layer.rs de smithay-client-toolkit 0.19.2
// (licence MIT © Smithay contributors). Rendu logiciel wl_shm (Argb8888).
// Journal : stderr préfixé « yaor-panel: » (jetons QA courts).
//
// 1e.logo : l'emblème affiché dans la barre est l'image de
// `desktop.toml` (`logo.path`, décodée par yaor-assets et réduite à
// 24 px) ; le bitmap incorporé de `logo.rs` ne sert plus que de repli
// (chemin vide, fichier absent, format illisible) — le panneau démarre
// toujours.
//
// Connexion : WAYLAND_DISPLAY sous XDG_RUNTIME_DIR (socket du compositor).

use std::os::fd::AsRawFd;
use std::process::Command;

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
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
    Connection, Dispatch, QueueHandle, WEnum,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{Event as ToplevelEvent, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{Event as ManagerEvent, ZwlrForeignToplevelManagerV1},
};
// Protocole public ext-workspace-v1 (ADR-032) : indicateurs d'espaces de
// la barre. Le panel ne dépend plus du canal privé yaor_workspace_v1 —
// n'importe quel compositeur exposant le standard pourrait le servir, et
// n'importe quelle barre peut remplacer ce panel en parlant le même
// protocole.
use wayland_protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1::{Event as WorkspaceGroupEvent, ExtWorkspaceGroupHandleV1},
    ext_workspace_handle_v1::{
        Event as WorkspaceEvent, ExtWorkspaceHandleV1, State as WorkspaceState,
    },
    ext_workspace_manager_v1::{Event as WorkspaceManagerEvent, ExtWorkspaceManagerV1},
};
// Primitives de rendu partagées avec yaor-dock (étape 2) : canvas Argb8888,
// formes anti-aliasées et thème « ambre sur noir ». Le texte vient du
// moteur TrueType de yaor-ui::text (police réelle, minuscules + accents) —
// la bitmap 5x7 n'est plus consommée ici.
use yaor_ui::text::{self, Weight};
use yaor_ui::{blit, fill_circle, fill_pill, fill_rect, fill_rrect, CpuPainter, Theme};

mod logo;

const PROG: &str = "yaor-panel";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Uptime invité (s) — horodatage des journaux, corrélable avec le
/// compositor et les sondages du harnais QA (diagnostic v0.6-étape 1).
fn uptime() -> f64 {
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next().and_then(|v| v.parse().ok()))
        .unwrap_or(0.0)
}

/// Hauteur historique de la barre — profil sans élection (et Classique,
/// où la barre haute est masquée).
const BAR_H: u32 = 24;
/// Barre de menus macOS-like — maquette 2026 (yaor-desktop-tokens.md) :
/// « Barre de menus | hauteur 26 ».
const BAR_H_MACOS: u32 = 26;
/// Barre supérieure Tiling — planche `tiling/02` (arbitrage du
/// 16/12/2026, note bis de l'ADR-033) : hauteur 36.
const BAR_H_TILING: u32 = 36;

/// Hauteur de la barre haute selon le profil (zone exclusive posée au
/// compositor ; le tiling se retire de la bande).
fn bar_h(profile: Option<yaor_config::Profile>) -> u32 {
    match profile {
        Some(yaor_config::Profile::Macos) => BAR_H_MACOS,
        Some(yaor_config::Profile::Tiling) => BAR_H_TILING,
        _ => BAR_H,
    }
}
/// Largeur du bouton menu (px logiques) — profil sans élection.
const BTN_W: u32 = 60;
/// Dimensions du volet menu — planche `classique/03` (arbitrage du
/// 16/12/2026, note bis de l'ADR-033) : 620 px de large, centré
/// horizontalement, au-dessus de la taskbar (marge 10 px au-dessus de la
/// zone exclusive). Sections : ÉPINGLÉES (grille 6 colonnes) puis
/// « Recommandé » (fichiers récents XBEL).
const MENU_W: u32 = 620;
const MENU_H: u32 = 540;
const MENU_GAP: i32 = 10;
/// Hauteur d'une ligne d'application dans les listes du menu.
const MENU_ROW_H: i32 = 32;
/// Zone basse du menu (séparateur + utilisateur + power) : 56 px.
const MENU_FOOTER_H: i32 = 56;
/// Géométrie de la grille ÉPINGLÉES (planche `classique/03`) : tuiles
/// 72 × 64, icônes 40, 6 colonnes fixes. Pas horizontal 100 (gouttière
/// 28), pas vertical 92 (tuile + libellé + espace) ; marge latérale 24.
const MENU_TILE_W: i32 = 72;
const MENU_TILE_H: i32 = 64;
const MENU_TILE_ICON: i32 = 40;
const MENU_COLS: i32 = 6;
const MENU_TILE_STEP: i32 = 100;
const MENU_TILE_PITCH: i32 = 92;
const MENU_GRID_X: i32 = 24;
const MENU_GRID_Y: i32 = 100;
/// Section « Recommandé » : libellé à 292, lignes de fichiers récents à
/// partir de 316 (32 px la ligne, capacité sous le footer).
const MENU_RECENT_LABEL_Y: i32 = 292;
const MENU_RECENT_Y: i32 = 316;
/// Tuiles épinglées (1d.menu + design Classique) : (libellé, monogramme,
/// style : 0 sombre, 1 ambre plein, 2 contour ambre). Les libellés sont
/// en minuscule accentuée comme le design (« Fichiers », « Éditeur »).
const MENU_PINS: &[(&str, &str, u8)] = &[
    ("Fichiers", "F", 1),
    ("Terminal", ">", 2),
    ("Web", "W", 0),
    ("Éditeur", "É", 1),
    ("Réglages", "R", 0),
    ("Profils", "D", 2),
    ("Musique", "M", 0),
    ("Calcul", "C", 0),
];

/// Identifiant d'application d'une tuile épinglée (`None` = pas encore
/// d'application réelle dans l'image : la tuile garde son glyphe).
fn pin_app_id(label: &str) -> Option<&'static str> {
    match label {
        "Fichiers" => Some("yaor-files"),
        "Terminal" => Some("yaor-terminal"),
        "Réglages" => Some("yaor-settings"),
        _ => None,
    }
}

/// Dessine l'icône réelle d'une application, centrée dans `size`×`size` à
/// `(x, y)`. Renvoie `false` si le système n'expose pas d'icône : l'appelant
/// garde alors son glyphe de repli.
fn blit_app_icon(
    canvas: &mut [u8],
    cw: i32,
    ch: i32,
    app_id: &str,
    x: i32,
    y: i32,
    size: i32,
) -> bool {
    let Some(img) = yaor_assets::app_icon(app_id, size.max(1) as u32) else {
        return false;
    };
    let px = img.to_argb8888();
    yaor_ui::blit(canvas, cw, ch, x, y, &px, img.w as i32, img.h as i32);
    true
}

/// Style de tuile d'une application épinglée (v0.7) : (style, vivante). Les
/// applications qui existent (`vivante`) sont en couleur pleine ; les autres
/// sont fondues dans le fond — elles arrivent avec les prochaines versions.
fn pin_style(label: &str) -> (yaor_ui::icons::AppStyle, bool) {
    use yaor_ui::icons::{app_style, AppStyle};
    use yaor_ui::Icon;
    match label {
        "Fichiers" => (app_style("yaor-files"), true),
        "Terminal" => (app_style("yaor-terminal"), true),
        "Réglages" => (app_style("yaor-settings"), true),
        "Profils" => (
            AppStyle {
                icon: Icon::Layers,
                top: 0xFF2DD4BF,
                bottom: 0xFF0D9488,
            },
            true,
        ),
        "Web" => (
            AppStyle {
                icon: Icon::Globe,
                top: 0xFF4FA3FF,
                bottom: 0xFF2563EB,
            },
            false,
        ),
        "Éditeur" => (
            AppStyle {
                icon: Icon::Document,
                top: 0xFFA78BFA,
                bottom: 0xFF7C3AED,
            },
            false,
        ),
        "Musique" => (
            AppStyle {
                icon: Icon::Music,
                top: 0xFFF472B6,
                bottom: 0xFFDB2777,
            },
            false,
        ),
        _ => (
            AppStyle {
                icon: Icon::Calc,
                top: 0xFF4ADE80,
                bottom: 0xFF16A34A,
            },
            false,
        ),
    }
}

// Taskbar basse (design Classique / Windows 11) : groupe d'icônes CENTRÉ
// — bouton Démarrer (emblème YAOR) puis une cible 40×40 par fenêtre,
// icône réelle de l'application, indicateur ambre de focus. Le tray
// (réseau, son, horloge) reste à droite comme sur Windows 11.
const TASKBAR_H: u32 = 48;
const TB_BTN_W: u32 = 40;
const TB_BTN_H: u32 = 40;
/// Pilule de recherche Win11 de la taskbar (loupe + libellé).
const TB_SEARCH_W: u32 = 116;
const TB_SEARCH_H: u32 = 36;
/// JumpList (planche `classique/03`, arbitrage du 16/12/2026) : volet de
/// 300 px ouvert au CLIC DROIT sur une icône de la taskbar — « Nouvelle
/// fenêtre » puis les fenêtres ouvertes de l'application.
const JUMPLIST_W: i32 = 300;
const JUMPLIST_ROW_H: i32 = 32;
const JUMPLIST_HEADER_H: i32 = 36;

/// Ligne de la JumpList : action « Nouvelle fenêtre » ou fenêtre
/// ouverte (index dans `entries`, pour l'activation).
#[derive(Clone, Copy, PartialEq)]
enum JlRow {
    NewWindow,
    Window(usize),
}

/// Hauteur du volet JumpList : entête + lignes + marge basse 8.
fn jumplist_height(rows: &[(JlRow, String)]) -> i32 {
    JUMPLIST_HEADER_H + rows.len() as i32 * JUMPLIST_ROW_H + 8
}
/// Pas d'un bouton à l'autre — maquette 2026 : bouton 40 × 40, écart 2.
const TB_BTN_STEP: u32 = TB_BTN_W + 2;
/// Position écran du bouton Démarrer / de la première icône d'application,
/// calculée au rendu (le groupe est centré) et relue au clic.
static TB_MENU_X: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
static TB_APPS_X: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
/// Abscisse écran du bouton loupe (recherche) — calculée au rendu.
static TB_SEARCH_X: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

/// Dialog « Profils de bureau » (étape macOS-like — design, c'est l'UI
/// de changement de profil) : overlay centré du panel, trois cartes +
/// Annuler/Appliquer. « Appliquer » écrit `[profile]` via yaor-ctl.
const DLG_W: u32 = 720;
const DLG_H: u32 = 470;
/// Cartes : 216x252, pas 232, à partir de x=24, y=104.
const DLG_CARD_W: i32 = 216;
const DLG_CARD_H: i32 = 252;
const DLG_CARD_STEP: i32 = 232;
const DLG_CARD_X: i32 = 24;
const DLG_CARD_Y: i32 = 104;
/// Noms des profils dans l'ordre des cartes (design).
const DLG_PROFILES: [&str; 3] = ["classic", "macos", "tiling"];
/// Barre de menus macOS-like : le nom de l'app active (gras) précède ces
/// entrées ; « Profils » ferme la liste (accès au dialog, cliquable).
const MAC_MENUS: [&str; 6] = [
    "Fichier",
    "Édition",
    "Affichage",
    "Fenêtre",
    "Aide",
    "Profils",
];
const DLG_TITLES: [&str; 3] = ["Classique", "macOS-like", "Tiling"];
const DLG_SUBTITLES: [&str; 3] = [
    "Barre des tâches et menu",
    "Barre de menus et dock",
    "Fenêtres au clavier",
];

/// Rectangles des boutons du dialog — source unique du dessin et du test
/// de clic (socle : hauteur 34, largeur mesurée par `button_width`).
/// Renvoie (Annuler, Appliquer), alignés en bas à droite.
fn dialog_button_rects() -> (yaor_ui::Rect, yaor_ui::Rect) {
    let by = DLG_H as i32 - 54; // marge basse 20 px + hauteur socle 34
    let bw_a = yaor_ui::widgets::button_width("Annuler");
    let bw_p = yaor_ui::widgets::button_width("Appliquer");
    let ax = DLG_W as i32 - 24 - bw_p - 12 - bw_a;
    let px0 = DLG_W as i32 - 24 - bw_p;
    let rect = |x, w| yaor_ui::Rect {
        x,
        y: by,
        w,
        h: yaor_ui::widgets::BUTTON_H,
    };
    (rect(ax, bw_a), rect(px0, bw_p))
}

/// Apps de démo du menu : supprimées en 1d.menu — les 8 tuiles du
/// design sont visuelles (décision produit), le lancement sera câblé
/// pour les apps YAOR internes dans une étape ultérieure.
/// Thème courant, rechargé au SIGHUP (étape 3) : palette canonique tant
/// que [`init_assets`] n'a pas tourné.
static THEME: std::sync::RwLock<Theme> = std::sync::RwLock::new(Theme::CANONIQUE);

/// Look Windows 11 neutre du profil Classique (actif dès que le profil élu
/// est Classique) : palette sombre neutre #202020/#2C2C2C, accent bleu
/// clair #60CDFF, taskbar/menu type Win11, sans le verre ambré du thème
/// invité. Les autres profils gardent leur thème/matière.
static WIN11_LOOK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn win11_look() -> bool {
    WIN11_LOOK.load(std::sync::atomic::Ordering::Relaxed)
}

/// Palette Windows 11 **neutre** (gris fixes) : look Win11 sans Caméléon.
/// Avec le Caméléon, la disposition Win11 reste mais les couleurs viennent
/// de la palette dérivée du fond d'écran (`THEME`).
static WIN11_NEUTRAL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn win11_neutral() -> bool {
    WIN11_NEUTRAL.load(std::sync::atomic::Ordering::Relaxed)
}

/// Thème courant (copie : `Theme` est `Copy`).
fn th() -> Theme {
    if win11_neutral() {
        return Theme::WIN11;
    }
    *THEME.read().expect("thème verrouillé")
}

/// Rôle d'une couleur fixe du chrome Windows 11.
#[derive(Clone, Copy)]
enum W {
    Edge,
    Field,
    Fg,
    Fg2,
    Sub,
    Dim,
    Pill,
    Foot,
    Hover,
    ActEdge,
    ActFill,
    InactFill,
    Pop,
    Bar,
    BarEdge,
    Panel,
}

/// Couleur du chrome Win11 : la valeur neutre d'origine (`neutral`) tant
/// que le Caméléon est éteint — rendu inchangé au pixel —, sinon la teinte
/// du même rôle dans la palette dérivée du fond d'écran.
fn wc(neutral: u32, role: W) -> u32 {
    if win11_neutral() {
        return neutral;
    }
    let t = th();
    let m = |a: u32, b: u32, k: f32| yaor_ui::icons::mix(a, b, k);
    match role {
        W::Edge => m(t.surface_card, t.text_fg, 0.14),
        W::Field => t.surface_content,
        W::Fg => t.text_fg,
        W::Fg2 => m(t.text_fg, t.text_gray, 0.25),
        W::Sub => t.text_gray,
        W::Dim => t.text_muted,
        W::Pill => t.button_bg,
        W::Foot => m(t.surface, t.text_fg, 0.06),
        W::Hover => m(t.panel_bg, t.text_fg, 0.08),
        W::ActEdge => m(t.surface_card, t.text_fg, 0.24),
        W::ActFill => m(t.panel_bg, t.text_fg, 0.10),
        W::InactFill => m(t.panel_bg, t.text_fg, 0.05),
        W::Pop => t.surface_elevated,
        W::Bar | W::Panel => t.panel_bg,
        W::BarEdge => t.separator,
    }
}

/// Durée (ms) de l'animation d'ouverture du volet — 160 ms (planche
/// `classique/03`, arbitrage du 16/12/2026), coupée par `[theme]
/// anim_ms = 0` (rechargé au SIGHUP). `anim_ms` règle la durée des
/// fenêtres (250 ms) ; le volet garde la sienne.
static MENU_ANIM_MS: std::sync::RwLock<u32> = std::sync::RwLock::new(160);

/// Progression d'une animation : ease-out cubique partagé (`yaor-ui`).
use yaor_ui::widgets::ease_out;

/// Progression de l'ouverture du volet depuis son instant de départ : 1.0
/// sans horloge ou si les animations sont coupées (`anim_ms == 0`).
fn menu_progress(t0: Option<std::time::Instant>, anim_ms: u32) -> f32 {
    match t0 {
        Some(t) if anim_ms > 0 => ease_out(t.elapsed().as_millis() as f32 / anim_ms as f32),
        _ => 1.0,
    }
}

/// Glissement vertical : décale le canvas de `s` lignes vers le bas et
/// remplit le haut de zéro (effet « révélation », spec § 4
/// `vertical-slide`). Buffer Argb8888, `stride` octets par ligne.
fn slide_bytes(canvas: &mut [u8], stride: usize, s: usize) {
    let h = canvas.len() / stride;
    let s = s.min(h);
    for y in (s..h).rev() {
        canvas.copy_within((y - s) * stride..y * stride, y * stride);
    }
    canvas[..s * stride].fill(0);
}

/// Fondu : module le canal alpha de chaque pixel (4e octet Argb8888), RVB
/// intacts — le fondu est réel dans le mélange du compositor.
fn fade_bytes(canvas: &mut [u8], k: f32) {
    let k = k.clamp(0.0, 1.0);
    for p in canvas.chunks_exact_mut(4) {
        p[3] = (p[3] as f32 * k).round().min(255.0) as u8;
    }
}

// --- v0.7 « Verre » ----------------------------------------------------------
// `style = "glass"` : les fonds du panel (barre, taskbar, volet menu, dialog)
// sont peints par `yaor_ui::glass` — fond d'écran flouté + teinte + liseré —
// à la position écran de chaque surface. `style = "flat"` : chemin v0.6 inchangé.

/// État de verre du panel (kit + taille d'écran), reconstruit au SIGHUP et
/// au changement de taille de sortie.
static GLASS: yaor_ui::GlassState = yaor_ui::GlassState::new(yaor_assets::wallpaper_argb);

/// Taille d'écran connue (repli 1920x1080 tant qu'aucune sortie n'a parlé).
fn screen() -> (i32, i32) {
    GLASS.screen()
}

/// Kit de verre courant (None = thème plat).
fn glass_kit() -> Option<std::sync::Arc<yaor_ui::GlassKit>> {
    GLASS.kit()
}

/// Rayon de coin du thème pour le verre (14 par défaut hors kit).
fn th_radius() -> i32 {
    glass_kit().map(|k| k.radius).unwrap_or(10)
}

/// Fond d'une surface du panel : verre prémultiplié (coins arrondis
/// transparents) ou aplat `panel_bg` v0.6. `origin` = position écran du
/// pixel (0,0) de la surface ; `radius` ne s'applique qu'au verre.
fn paint_bg(canvas: &mut [u8], cw: i32, ch: i32, origin: (i32, i32), radius: i32) {
    if win11_look() {
        let r = radius.max(0);
        // Acrylic Win11 : flou du fond + teinte sombre, coins arrondis par
        // le kit de verre (sortie prémultipliée, translucide).
        if let Some(k) = glass_kit() {
            canvas.fill(0);
            k.paint(
                canvas,
                cw,
                ch,
                yaor_ui::Rect {
                    x: 0,
                    y: 0,
                    w: cw,
                    h: ch,
                },
                r,
                origin,
                true,
            );
            return;
        }
        // Repli sans fond d'écran : aplat opaque + coins prémultipliés.
        if r > 0 {
            fill_rect(canvas, cw, ch, 0, 0, cw, ch, wc(0xFF_3A_3A_3A, W::Edge));
            fill_rrect(
                canvas,
                cw,
                ch,
                1,
                1,
                cw - 2,
                ch - 2,
                (r - 1).max(0),
                wc(0xFF_2C_2C_2C, W::Pop),
            );
            mask_rounded_premul(canvas, cw, ch, r);
        } else {
            fill_rect(canvas, cw, ch, 0, 0, cw, ch, wc(0xFF_20_20_20, W::Panel));
        }
        return;
    }
    match glass_kit() {
        Some(k) => {
            canvas.fill(0);
            k.paint(
                canvas,
                cw,
                ch,
                yaor_ui::Rect {
                    x: 0,
                    y: 0,
                    w: cw,
                    h: ch,
                },
                radius,
                origin,
                true,
            );
        }
        None => fill_rect(canvas, cw, ch, 0, 0, cw, ch, th().panel_bg),
    }
}

/// Applique un masque de coins arrondis prémultiplié à un panneau opaque :
/// hors du rectangle arrondi alpha = 0, sur le bord alpha = couverture et
/// RVB multiplié par la couverture (convention wl_shm prémultipliée).
fn mask_rounded_premul(canvas: &mut [u8], cw: i32, ch: i32, radius: i32) {
    let r = radius.max(0) as f64;
    for y in 0..ch {
        for x in 0..cw {
            let cov = yaor_ui::rrect_cov(
                x as f64 + 0.5,
                y as f64 + 0.5,
                0.0,
                0.0,
                cw as f64,
                ch as f64,
                r,
            );
            if cov < 1.0 {
                let i = ((y * cw + x) * 4) as usize;
                if i + 3 >= canvas.len() {
                    continue;
                }
                if cov <= 0.0 {
                    canvas[i..i + 4].fill(0);
                } else {
                    for k in 0..3 {
                        canvas[i + k] = (canvas[i + k] as f64 * cov).round() as u8;
                    }
                    canvas[i + 3] = (255.0 * cov).round() as u8;
                }
            }
        }
    }
}

/// Position du bouton menu : le logo 24x24 occupe x=2..26, le bouton
/// le suit (QA : clic au centre (60,12)).
const BTN_X: u32 = 30;

/// Indicateurs d'espaces de travail (étape 3) : pilule à droite du
/// bouton menu (x=100..178). Cinq chiffres, pas de 14 px (police 5x7),
/// 4 px de marge interne — cf. draw_bar et pointer_frame (clic).
const WS_X: u32 = BTN_X + BTN_W + 10;
const WS_COUNT: usize = 5;
const WS_PITCH: u32 = 14;
/// Indicateurs d'espaces du profil Tiling — planche `tiling/02`
/// (arbitrage du 16/12/2026) : pastilles 22 × 22, gouttière 4, actif
/// ambre plein.
const TWS_TILE: i32 = 22;
const TWS_PITCH: i32 = 26;

/// Emblème 24x24 en Argb8888 (B,G,R,A), chargé une seule fois au
/// démarrage (1e.logo). Vide tant que [`init_logo`] n'a pas tourné :
/// le bitmap incorporé de `logo.rs` prend alors le relais.
static LOGO: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();

/// Logo plein format (v0.7) : l'emblème est dessiné à la taille demandée à
/// partir de cette source — plus de triangle approximatif ni de 24×24 étiré.
static LOGO_SRC: std::sync::OnceLock<yaor_assets::ImageRgba> = std::sync::OnceLock::new();
/// Emblèmes déjà ré-échantillonnés, par taille (px).
static EMBLEMS: std::sync::Mutex<Vec<(i32, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());

/// Dessine le logo YAOR dans un carré de `size` px dont le coin haut-gauche
/// est (x, y). Repli : le bitmap incorporé 24×24 (centré) si le fichier du
/// logo est illisible.
fn draw_emblem(canvas: &mut [u8], w: i32, h: i32, x: i32, y: i32, size: i32) {
    let Some(src) = LOGO_SRC.get() else {
        let off = (size - 24) / 2;
        draw_logo(canvas, w, h, x + off, y + off);
        return;
    };
    let mut cache = EMBLEMS.lock().expect("cache d'emblèmes");
    if !cache.iter().any(|(s, _)| *s == size) {
        let px = yaor_assets::resize(src, size as u32, size as u32).to_argb8888();
        cache.push((size, px));
    }
    if let Some((_, px)) = cache.iter().find(|(s, _)| *s == size) {
        yaor_ui::blit(canvas, w, h, x, y, px, size, size);
    }
}

/// Charge la configuration du bureau une fois au démarrage : thème
/// (`[theme]`, 1e.theme) puis emblème (`logo.path`, 1e.logo). Aucun
/// échec bloquant : chaque élément retombe sur sa valeur canonique.
/// Journalisé en jetons courts — preuve QA de la source utilisée.
/// Renvoie la configuration lue (profil élu — étape 3).
fn init_assets() -> yaor_config::DesktopConfig {
    let (cfg, src) = yaor_config::DesktopConfig::load();
    init_theme(&cfg, src.as_deref());
    init_logo(&cfg);
    cfg
}

/// Thème de l'interface (`desktop.toml` [theme], repli canonique couleur
/// par couleur) — réappliqué à chaque rechargement (SIGHUP).
fn init_theme(cfg: &yaor_config::DesktopConfig, src: Option<&std::path::Path>) {
    // Profil Classique : disposition Windows 11. Palette neutre fixe sans
    // Caméléon ; avec le Caméléon, palette dérivée du fond d'écran.
    let classic = matches!(cfg.profile.name, Some(yaor_config::Profile::Classic));
    let neutral = cfg.win11_chrome();
    WIN11_LOOK.store(classic, std::sync::atomic::Ordering::Relaxed);
    WIN11_NEUTRAL.store(neutral, std::sync::atomic::Ordering::Relaxed);
    let theme = if neutral {
        Theme::WIN11
    } else {
        Theme::from_config(&cfg.theme)
    };
    *THEME.write().expect("thème verrouillé") = theme;
    *MENU_ANIM_MS.write().expect("anim verrouillée") = if cfg.theme.anim_ms == 0 {
        0
    } else {
        160 // planche `classique/03` : ouverture du volet, indépendante de la fenêtre
    };
    // Acrylic du Classique : flou du fond d'écran + teinte (grise Win11, ou
    // celle du Caméléon). Les autres profils gardent le thème verre invité.
    let glass_cfg = if classic {
        Theme::acrylic_for(Some(yaor_config::Profile::Classic), &cfg.theme)
    } else {
        cfg.theme.clone()
    };
    GLASS.configure(
        &glass_cfg,
        &cfg.wallpaper.path,
        cfg.wallpaper.fit == yaor_config::ImageFit::Cover,
    );
    eprintln!(
        "{PROG}: [{:.3}] verre : {}",
        uptime(),
        if glass_kit().is_some() {
            "actif"
        } else {
            "plat"
        }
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
}

/// Emblème de la barre : `logo.path` de `desktop.toml` (yaor-assets,
/// ré-échantillonné à 24x24), sinon bitmap incorporé.
fn init_logo(cfg: &yaor_config::DesktopConfig) {
    if !cfg.logo.path.is_empty() {
        if let Some(img) = yaor_assets::load_image(std::path::Path::new(&cfg.logo.path)) {
            let px = yaor_assets::resize(&img, 24, 24).to_argb8888();
            // Maître de 128 px (et non les 1254×1254 décodés = ~6 Mo gardés
            // pour toute la vie du processus) : tous les emblèmes (20-44 px)
            // en dérivent.
            let master = if img.w > 128 {
                yaor_assets::resize(&img, 128, 128)
            } else {
                img.clone()
            };
            let _ = LOGO_SRC.set(master);
            eprintln!(
                "{PROG}: [{:.3}] emblème : {} {}x{} -> 24x24",
                uptime(),
                cfg.logo.path,
                img.w,
                img.h
            );
            let _ = LOGO.set(px);
            return;
        }
        eprintln!(
            "{PROG}: [{:.3}] emblème : {} illisible - bitmap incorporé",
            uptime(),
            cfg.logo.path
        );
        return;
    }
    eprintln!("{PROG}: emblème : bitmap incorporé - logo.path vide");
}

fn draw_logo(canvas: &mut [u8], w: i32, h: i32, x0: i32, y0: i32) {
    let src = LOGO
        .get()
        .map(|v| v.as_slice())
        .unwrap_or(&logo::LOGO_24[..]);
    blit(canvas, w, h, x0, y0, src, 24, 24);
}

/// Heure locale du panel : (année, mois, jour, h, min) — conversion
/// civile d'UNIX (algorithme de H. Hinnant). L'invité vise UTC (QEMU) ;
/// une vraie gestion du fuseau passera par timedatectl (étape ultérieure).
#[allow(dead_code)]
fn civil_now() -> (i64, u32, u32, u32, u32) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    civil_from_unix(secs)
}

/// Conversion civile pure d'un instant UNIX (séparée de l'horloge pour
/// être testable) — algorithme de H. Hinnant `civil_from_days`.
fn civil_from_unix(secs: i64) -> (i64, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let hh = (sod / 3_600) as u32;
    let mm = ((sod % 3_600) / 60) as u32;
    // civil_from_days :
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (mp + if mp < 10 { 3 } else { -9 }) as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d, hh, mm)
}

/// Horloge en trois formats du design : (« HH:MM », « JJ mmm. AAAA »,
/// « jjj. JJ mmm. HH:MM ») — mois/jours abrégés français accentués.
fn clock_text() -> (String, String, String) {
    const MONTHS: [&str; 12] = [
        "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
        "déc.",
    ];
    const DAYS: [&str; 7] = ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."];
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (y, m, d, hh, mm) = civil_from_unix(secs);
    // 1970-01-01 = jeudi → (jours + 3) % 7 avec 0 = lundi.
    let dow = ((secs.div_euclid(86_400) + 3).rem_euclid(7)) as usize;
    (
        format!("{:02}:{:02}", hh, mm),
        // Les noms de mois portent déjà leur point (« nov. », « mars » n'en a
        // pas) : v0.6 en ajoutait un second (« nov.. »).
        format!("{} {} {}", d, MONTHS[(m as usize - 1) % 12], y),
        format!(
            "{} {} {} {:02}:{:02}",
            DAYS[dow],
            d,
            MONTHS[(m as usize - 1) % 12],
            hh,
            mm
        ),
    )
}

/// Horloge longue de la barre de menus (macOS-like / tiling).
fn right_clock() -> String {
    clock_text().2
}

/// Disposition clavier affichée (FR) — statique : la session QEMU garde
/// une disposition unique ; le suivi xkb layout viendra avec la config.
fn layout_text() -> String {
    "FR".to_string()
}

/// Charge CPU (%) : deltas de /proc/stat entre deux appels (état statique
/// « dernier échantillon » — le premier appel échantillonne à 100 ms).
fn cpu_percent() -> u32 {
    fn sample() -> Option<(u64, u64)> {
        let line = std::fs::read_to_string("/proc/stat").ok()?;
        let line = line.lines().next()?;
        let vals: Vec<u64> = line
            .split_whitespace()
            .skip(1)
            .filter_map(|v| v.parse().ok())
            .collect();
        if vals.len() < 4 {
            return None;
        }
        let total: u64 = vals.iter().sum();
        let idle = vals[3] + vals.get(4).copied().unwrap_or(0);
        Some((total, idle))
    }
    static PREV: std::sync::Mutex<Option<(u64, u64, u32)>> = std::sync::Mutex::new(None);
    let Some(cur) = sample() else {
        return 0;
    };
    let mut prev = PREV.lock().expect("échantillon CPU verrouillé");
    let pct = match *prev {
        Some((pt, pi, last)) if cur.0 > pt => {
            let dt = cur.0 - pt;
            let di = cur.1.saturating_sub(pi);
            // checked_div : jamais de division par zéro (dt > 0 garanti
            // par le garde, mais la math reste évidente) — u32 ensuite.
            ((dt - di) * 100)
                .checked_div(dt)
                .map(|v| v as u32)
                .unwrap_or(last)
        }
        Some((_, _, last)) => last,
        None => {
            // Premier appel : second échantillon rapproché (100 ms).
            std::thread::sleep(std::time::Duration::from_millis(100));
            match sample() {
                Some((t2, i2)) if t2 > cur.0 => {
                    let dt = t2 - cur.0;
                    let di = i2.saturating_sub(cur.1);
                    ((dt.saturating_sub(di) * 100) / dt.max(1)) as u32
                }
                _ => 0,
            }
        }
    };
    *prev = Some((cur.0, cur.1, pct));
    pct.min(100)
}

/// Charge mémoire (%) : /proc/meminfo (MemTotal - MemAvailable)/MemTotal.
#[allow(dead_code)]
fn ram_percent() -> u32 {
    let txt = match std::fs::read_to_string("/proc/meminfo") {
        Ok(t) => t,
        Err(_) => return 0,
    };
    let get = |key: &str| -> Option<u64> {
        txt.lines().find_map(|l| {
            let l = l.strip_prefix(key)?;
            let v = l.trim_start().trim_end_matches(" kB").trim();
            v.parse().ok()
        })
    };
    match (get("MemTotal:"), get("MemAvailable:")) {
        (Some(total), Some(avail)) if total > 0 => (((total - avail) * 100) / total) as u32,
        _ => 0,
    }
}

/// Libellé de repli pour la barre macOS-like quand le `.desktop` de
/// l'app n'est pas connu : noms YAOR courants, sinon l'app_id lisible
/// (« yaor-settings » → « Yaor settings »).
fn mac_app_fallback(app_id: &str) -> String {
    match app_id {
        "yaor-files" | "yaor-explorer" => return "Fichiers".to_string(),
        "yaor-terminal" => return "Terminal".to_string(),
        "yaor-settings" => return "Réglages".to_string(),
        "yaor-center" => return "Centre de contrôle".to_string(),
        "firefox" => return "Firefox".to_string(),
        _ => {}
    }
    let short = app_id.rsplit('.').next().unwrap_or(app_id);
    let mut label = String::new();
    for (i, word) in short
        .split(['-', '_'])
        .filter(|w| !w.is_empty())
        .enumerate()
    {
        if i > 0 {
            label.push(' ');
        }
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            label.extend(first.to_uppercase());
            label.push_str(chars.as_str());
        }
    }
    if label.is_empty() {
        app_id.to_string()
    } else {
        label
    }
}

/// Taskbar visible pour un profil donné : elle appartient au seul profil
/// classique ; macOS-like la remplace par le dock, Tiling n'a que la barre
/// haute (maquettes). Profil absent = comportement historique (taskbar).
fn taskbar_visible(profile: Option<yaor_config::Profile>) -> bool {
    profile.is_none_or(|p| p.wants_taskbar())
}

// ---------------------------------------------------------------------------
// État du panneau
// ---------------------------------------------------------------------------
struct Panel {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    compositor: CompositorState,
    layer_shell: LayerShell,

    /// Barre supérieure (couche Top, zone exclusive BAR_H).
    bar: LayerSurface,
    /// Barre affichée ? (design Classique : PAS de barre haute — le
    /// volet s'ouvre par la pilule emblème de la taskbar.)
    bar_visible: bool,
    /// Profil élu (rendu de la barre par variante + visibilités).
    profile: Option<yaor_config::Profile>,
    /// Volet menu ouvert (couche Overlay) — créé à l'ouverture, détruit
    /// à la fermeture (la destruction des objets wayland démappe la
    /// couche côté compositor, cf. shell.rs layer_destroyed).
    menu: Option<LayerSurface>,
    /// Départ de l'animation d'ouverture du volet (None = pas d'animation
    /// en cours ; remise à zéro à la fermeture).
    menu_anim: Option<std::time::Instant>,
    /// JumpList ouverte (couche Overlay, clic droit taskbar — planche
    /// `classique/03`) : surface, lignes affichées, application visée et
    /// abscisse d'ancrage (marge gauche au positionnement).
    jumplist: Option<LayerSurface>,
    /// Index de l'entrée de taskbar visée (None quand le volet est fermé).
    jumplist_idx: Option<usize>,
    /// Lignes affichées : `(ligne, libellé)` — le libellé est résolu à
    /// l'ouverture (titre de fenêtre ou « Nouvelle fenêtre »).
    jumplist_rows: Vec<(JlRow, String)>,
    jumplist_app: String,
    /// app_id visé (lancement « Nouvelle fenêtre » via le catalogue).
    jumplist_app_id: String,
    jumplist_x: i32,
    /// Catalogue des applications installées (v0.8 lot A) — scanné au
    /// démarrage depuis les `.desktop` ; recherche et liste complète.
    apps: Vec<yaor_assets::AppEntry>,
    /// Texte de recherche du menu (saisie clavier exclusive du volet).
    search: String,
    /// Volet ouvert depuis la loupe (recherche active) plutôt que le logo.
    menu_search_mode: bool,
    /// Vue « Toutes les applications » du menu Démarrer (Win11) : liste
    /// complète au lieu des épinglées + recommandé.
    menu_all: bool,
    /// Sous-menu d'alimentation ouvert (Veille / Redémarrer / Éteindre).
    power_open: bool,
    /// Dialog « Profils de bureau » (overlay, profil macOS-like) —
    /// carte sélectionnée 0..3, appliquée via yaor-ctl.
    dialog: Option<LayerSurface>,
    dialog_sel: usize,
    /// Taskbar basse (couche Top, ancrée bas, zone exclusive TASKBAR_H
    /// — jalon 1b.c).
    taskbar: Option<LayerSurface>,
    tb_width: u32,
    /// Taskbar affichée ? (étape 3 : masquée hors profils classique et
    /// tiling — la surface reste mappée, transparente et sans entrée).
    taskbar_visible: bool,
    /// Région d'entrée vide des états masqués (détruite au retour).
    empty_region: Option<Region>,

    /// Global zwlr_foreign_toplevel_manager_v1 (liste des fenêtres +
    /// activation/restauration — jalon 1b.c).
    foreign_manager: Option<ZwlrForeignToplevelManagerV1>,
    /// Global ext_workspace_manager_v1 (ADR-032) : bascule au clic des
    /// indicateurs — absent (compositor sans le standard) : indicateurs
    /// visuels seulement.
    workspace_manager: Option<ExtWorkspaceManagerV1>,
    /// Espaces publiés par le compositor (ordre d'affichage).
    workspaces: Vec<WorkspaceSlot>,
    /// Espace de travail actif (base 0, état `active` du standard).
    workspace_current: usize,
    /// Indicateurs d'espaces affichés ? (profil tiling seul — étape 3).
    workspace_visible: bool,
    /// Fenêtres publiées par le compositor (ordre d'affichage).
    entries: Vec<TaskbarEntry>,
    /// Seat (l'activation d'une fenêtre exige la ressource wl_seat).
    seat_object: Option<wl_seat::WlSeat>,

    pool: SlotPool,
    pool_capacity: usize,
    width: u32,
    height: u32,
    configured: bool,
    exit: bool,

    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
}

/// Position ÉCRAN de la surface du volet — le même calcul que la LayerMap
/// du compositor : centré horizontalement (ancre BOTTOM sans ancre
/// latérale), posé au-dessus de la taskbar (zone exclusive + marge) ou du
/// bas de l'écran sinon.
fn menu_origin(cw: i32, ch: i32, taskbar_visible: bool) -> (i32, i32) {
    let (sw, sh) = screen();
    menu_origin_at(sw, sh, cw, ch, taskbar_visible)
}

/// Origine du volet pour une taille d'écran DONNÉE (le test d'E-02 fixe
/// la sienne : `screen()` lit l'état global du verre, qu'un test voisin
/// reconfigure en parallèle — la géométrie doit être vérifiable sans
/// lui).
fn menu_origin_at(sw: i32, sh: i32, cw: i32, ch: i32, taskbar_visible: bool) -> (i32, i32) {
    let tb = if taskbar_visible { TASKBAR_H as i32 } else { 0 };
    ((sw - cw) / 2, sh - tb - MENU_GAP - ch)
}

/// Ordonnée du haut de la liste de résultats du menu : juste sous le
/// champ de recherche. Recherche vide : pas de liste (les sections
/// ÉPINGLÉES + « Recommandé » la remplacent, planche `classique/03`) —
/// valeur sentinelle hors du volet.
fn menu_list_y(search: &str) -> i32 {
    if search.is_empty() {
        MENU_H as i32
    } else if win11_look() {
        64
    } else {
        116
    }
}

/// Nombre de lignes d'applications visibles entre `menu_list_y` et le
/// bas du volet (au-dessus du séparateur du footer).
fn menu_list_capacity(search: &str) -> usize {
    let bottom = MENU_H as i32 - MENU_FOOTER_H - 8;
    ((bottom - menu_list_y(search)) / MENU_ROW_H).max(0) as usize
}

/// Nombre de lignes de la section « Recommandé » (fichiers récents) :
/// entre [`MENU_RECENT_Y`] et le séparateur du footer.
fn menu_recent_capacity() -> usize {
    let bottom = MENU_H as i32 - MENU_FOOTER_H - 8;
    ((bottom - MENU_RECENT_Y) / MENU_ROW_H).max(0) as usize
}

/// Décode minimal `%XX` d'un href XBEL (les chemins UTF-8 simples
/// suffisent ; le reste est transmis tel quel).
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = &s[i + 1..i + 3];
            if let Ok(v) = u8::from_str_radix(hex, 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Fichiers récents du XBEL utilisateur (`~/.local/share/recently-used.xbel`),
/// du plus récent au plus ancien : `(libellé, chemin)`. Le fichier GNOME
/// liste les signets du plus récent au plus ancien ; on garde les chemins
/// uniques dans l'ordre du fichier, bornés à `max`. Fonction pure —
/// testable sans système de fichiers.
fn parse_recent_xbel(text: &str, max: usize) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        if out.len() >= max {
            break;
        }
        let Some(h) = line.find("href=\"file://") else {
            continue;
        };
        let rest = &line[h + "href=\"".len()..];
        let Some(end) = rest.find('"') else {
            continue;
        };
        let path = percent_decode(&rest[..end]["file://".len()..]);
        if path.is_empty() || !path.starts_with('/') {
            continue;
        }
        if out.iter().any(|(_, p)| p == &path) {
            continue;
        }
        let label = path.rsplit('/').next().unwrap_or(&path).to_string();
        out.push((label, path));
    }
    out
}

/// Fichiers récents de l'utilisateur courants : vide si le XBEL est absent
/// (session neuve) — la section affiche alors son message d'attente.
fn recent_files(max: usize) -> Vec<(String, String)> {
    let Ok(home) = std::env::var("HOME") else {
        return Vec::new();
    };
    let path = format!("{home}/.local/share/recently-used.xbel");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    parse_recent_xbel(&text, max)
}

/// Applications affichées dans la liste du menu : catalogue filtré par la
/// recherche, tronqué à la capacité d'affichage. Recherche vide =
/// catalogue complet (section « Toutes les applications »).
fn menu_list_apps<'a>(
    apps: &'a [yaor_assets::AppEntry],
    search: &str,
) -> Vec<&'a yaor_assets::AppEntry> {
    let cap = menu_list_capacity(search);
    yaor_assets::apps::filter(apps, search)
        .into_iter()
        .take(cap)
        .collect()
}

/// Index de la ligne d'application sous l'ordonnée `y` du volet, si le
/// point est dans la liste (mêmes positions que le rendu — clic).
fn menu_app_at(apps: &[yaor_assets::AppEntry], search: &str, y: i32) -> Option<usize> {
    let list = menu_list_apps(apps, search);
    let y0 = menu_list_y(search);
    if y < y0 {
        return None;
    }
    let idx = ((y - y0) / MENU_ROW_H) as usize;
    (idx < list.len()).then_some(idx)
}

/// Entrées du sous-menu d'alimentation : (libellé, action systemctl).
/// Pas de « Verrouiller » tant qu'aucun client ext-session-lock n'est
/// livré (écart documenté v0.7) — aucune option factice.
const POWER_ITEMS: &[(&str, &str)] = &[
    ("Veille", "suspend"),
    ("Redémarrer", "reboot"),
    ("Éteindre", "poweroff"),
];
/// Géométrie du sous-menu power : petit volet au-dessus du bouton.
const POWER_W: i32 = 160;
const POWER_ROW_H: i32 = 32;

fn power_menu_rect() -> (i32, i32, i32, i32) {
    let h = POWER_ROW_H * POWER_ITEMS.len() as i32 + 8;
    let uy = MENU_H as i32 - MENU_FOOTER_H;
    (MENU_W as i32 - POWER_W - 16, uy - h - 6, POWER_W, h)
}

/// Bouton power du pied du menu : (x, y, w, h) — source unique du dessin
/// et du clic.
fn power_button_rect() -> (i32, i32, i32, i32) {
    let uy = MENU_H as i32 - MENU_FOOTER_H;
    (MENU_W as i32 - 56, uy + 10, 36, 36)
}

/// Pilule « Toutes les applications » du menu Démarrer (Win11) : à droite
/// de l'en-tête Épinglées. Source unique du dessin et du clic.
fn all_apps_btn_rect(cw: i32) -> yaor_ui::Rect {
    let w = 168;
    yaor_ui::Rect {
        x: cw - 24 - w,
        y: 66,
        w,
        h: 24,
    }
}

/// Dessine une ligne d'application (icône 20 px + nom) dans une liste du
/// menu. `selected` surligne la ligne (premier résultat de recherche).
fn draw_app_row(
    canvas: &mut [u8],
    cw: i32,
    ch: i32,
    app: &yaor_assets::AppEntry,
    y: i32,
    selected: bool,
) {
    if selected {
        fill_rrect(
            canvas,
            cw,
            ch,
            16,
            y - 2,
            MENU_W as i32 - 32,
            MENU_ROW_H,
            7,
            th().button_bg,
        );
    }
    if !blit_app_icon(canvas, cw, ch, &app.id, 28, y + 4, 20) {
        // Repli : pastille accentuée avec l'initiale du nom.
        fill_circle(canvas, cw, ch, 38, y + 14, 10, th().accent);
        let initial = app.name.chars().next().unwrap_or('?').to_string();
        let lw = text::text_width(&initial, 11, Weight::Bold);
        text::draw_text(
            canvas,
            cw,
            ch,
            &initial,
            38 - lw / 2,
            y + 8,
            11,
            Weight::Bold,
            th().panel_bg,
        );
    }
    text::draw_text(
        canvas,
        cw,
        ch,
        &app.name,
        58,
        y + 7,
        12,
        Weight::Regular,
        th().text_fg,
    );
}

/// Rendu du volet menu dans un canvas `cw`×`ch` (pur : aucune dépendance
/// Wayland — testé et rendu en image hors session). Le flou du fond est
/// échantillonné à la position ÉCRAN du volet [`menu_origin`] (E-02).
/// v0.8 lot A : recherche fonctionnelle (`search`), section « Toutes les
/// applications » (`apps` = catalogue `.desktop`) et sous-menu
/// d'alimentation (`power_open`).
fn paint_menu(
    canvas: &mut [u8],
    cw: i32,
    ch: i32,
    taskbar_visible: bool,
    search: &str,
    apps: &[yaor_assets::AppEntry],
    power_open: bool,
    all: bool,
) {
    if win11_look() {
        paint_menu_win11(canvas, cw, ch, search, apps, power_open, all);
        return;
    }
    paint_bg(
        canvas,
        cw,
        ch,
        menu_origin(cw, ch, taskbar_visible),
        th_radius(),
    );

    // En-tête v0.7 : le VRAI logo + wordmark « YAOR » / « OS ».
    draw_emblem(canvas, cw, ch, 20, 12, 44);
    text::draw_text(
        canvas,
        cw,
        ch,
        "YAOR",
        74,
        14,
        24,
        Weight::Bold,
        th().text_fg,
    );
    text::draw_text_baseline_tracked(
        canvas,
        cw,
        ch,
        "OS",
        76,
        52,
        10,
        Weight::Bold,
        3,
        th().accent,
    );

    // Champ de recherche FONCTIONNEL : texte saisi + curseur, ou
    // placeholder grisé. La saisie clavier arrive par press_key (le
    // volet a le clavier exclusif).
    fill_rrect(
        canvas,
        cw,
        ch,
        20,
        72,
        MENU_W as i32 - 40,
        30,
        15,
        th().button_bg,
    );
    yaor_ui::draw_icon(
        canvas,
        cw,
        ch,
        yaor_ui::Icon::Search,
        32,
        79,
        16,
        th().text_gray,
    );
    if search.is_empty() {
        text::draw_text(
            canvas,
            cw,
            ch,
            "Rechercher une application…",
            56,
            80,
            12,
            Weight::Regular,
            th().text_gray,
        );
    } else {
        text::draw_text(
            canvas,
            cw,
            ch,
            search,
            56,
            80,
            12,
            Weight::Regular,
            th().text_fg,
        );
        let cx = 56 + text::text_width(search, 12, Weight::Regular) + 2;
        fill_rect(canvas, cw, ch, cx, 79, 1, 16, th().accent);
    }

    if search.is_empty() {
        // Section ÉPINGLÉES — planche `classique/03` : grille de 6
        // colonnes fixes, tuiles 72 × 64, icônes 40, libellés sous la
        // tuile.
        text::draw_text_baseline_tracked(
            canvas,
            cw,
            ch,
            "ÉPINGLÉES",
            22,
            112,
            9,
            Weight::Bold,
            2,
            th().text_gray,
        );
        for (idx, (label, _monogramme, _style)) in MENU_PINS.iter().enumerate() {
            let col = (idx % MENU_COLS as usize) as i32;
            let row = (idx / MENU_COLS as usize) as i32;
            let tx = MENU_GRID_X + col * MENU_TILE_STEP;
            let ty = MENU_GRID_Y + row * MENU_TILE_PITCH;
            let ix = tx + (MENU_TILE_W - MENU_TILE_ICON) / 2;
            let iy = ty + (MENU_TILE_H - MENU_TILE_ICON) / 2;
            let live_icon = pin_app_id(label)
                .is_some_and(|id| blit_app_icon(canvas, cw, ch, id, ix, iy, MENU_TILE_ICON));
            if !live_icon {
                let (mut st, live) = pin_style(label);
                if !live {
                    st.top = yaor_ui::icons::mix(st.top, th().panel_bg, 0.62);
                    st.bottom = yaor_ui::icons::mix(st.bottom, th().panel_bg, 0.62);
                }
                let glyph = if live {
                    0xFFFFFFFF
                } else {
                    yaor_ui::icons::mix(0xFFFFFFFF, th().panel_bg, 0.45)
                };
                yaor_ui::draw_tile_wh(
                    canvas,
                    cw,
                    ch,
                    tx,
                    ty,
                    MENU_TILE_W,
                    MENU_TILE_H,
                    st,
                    glyph,
                    MENU_TILE_ICON,
                );
            }
            let lw = text::text_width(label, 10, Weight::Regular);
            text::draw_text(
                canvas,
                cw,
                ch,
                label,
                tx + (MENU_TILE_W - lw) / 2,
                ty + MENU_TILE_H + 5,
                10,
                Weight::Regular,
                th().text_fg,
            );
        }
        // Section « RECOMMANDÉ » — fichiers récents du XBEL utilisateur
        // (arbitrage E-14) ; message d'attente si le fichier est absent.
        text::draw_text_baseline_tracked(
            canvas,
            cw,
            ch,
            "RECOMMANDÉ",
            22,
            MENU_RECENT_LABEL_Y,
            9,
            Weight::Bold,
            2,
            th().text_gray,
        );
        let recents = recent_files(menu_recent_capacity());
        if recents.is_empty() {
            text::draw_text(
                canvas,
                cw,
                ch,
                "Aucun fichier récent",
                28,
                MENU_RECENT_Y + 6,
                12,
                Weight::Regular,
                th().text_gray,
            );
        } else {
            for (idx, (label, _path)) in recents.iter().enumerate() {
                let y = MENU_RECENT_Y + idx as i32 * MENU_ROW_H;
                yaor_ui::draw_icon(
                    canvas,
                    cw,
                    ch,
                    yaor_ui::Icon::Document,
                    28,
                    y + 5,
                    18,
                    th().accent,
                );
                text::draw_text(
                    canvas,
                    cw,
                    ch,
                    label,
                    56,
                    y + 7,
                    12,
                    Weight::Regular,
                    th().text_fg,
                );
            }
        }
    } else {
        // Résultats de recherche : liste sous le champ, premier résultat
        // surligné (Entrée le lance).
        let list = menu_list_apps(apps, search);
        if list.is_empty() {
            text::draw_text(
                canvas,
                cw,
                ch,
                "Aucun résultat",
                28,
                menu_list_y(search) + 8,
                12,
                Weight::Regular,
                th().text_gray,
            );
        }
        for (idx, app) in list.iter().enumerate() {
            draw_app_row(
                canvas,
                cw,
                ch,
                app,
                menu_list_y(search) + idx as i32 * MENU_ROW_H,
                idx == 0,
            );
        }
    }

    // Séparateur + rangée utilisateur : avatar + nom, bouton power.
    let uy = MENU_H as i32 - MENU_FOOTER_H;
    fill_rect(
        canvas,
        cw,
        ch,
        20,
        uy,
        MENU_W as i32 - 40,
        1,
        th().separator,
    );
    fill_circle(canvas, cw, ch, 33, uy + 25, 13, th().button_bg);
    yaor_ui::draw_icon(
        canvas,
        cw,
        ch,
        yaor_ui::Icon::User,
        24,
        uy + 16,
        18,
        th().accent,
    );
    text::draw_text(
        canvas,
        cw,
        ch,
        "Utilisateur",
        56,
        uy + 18,
        12,
        Weight::Regular,
        th().text_fg,
    );
    fill_rrect(
        canvas,
        cw,
        ch,
        MENU_W as i32 - 54,
        uy + 8,
        34,
        34,
        9,
        th().button_bg,
    );
    yaor_ui::draw_icon(
        canvas,
        cw,
        ch,
        yaor_ui::Icon::Power,
        MENU_W as i32 - 46,
        uy + 17,
        18,
        th().accent,
    );

    // Sous-menu d'alimentation (v0.8 lot A) : actions RÉELLES systemctl.
    if power_open {
        let (px, py, pw, ph) = power_menu_rect();
        fill_rrect(canvas, cw, ch, px, py, pw, ph, 10, th().button_bg);
        for (idx, (label, _)) in POWER_ITEMS.iter().enumerate() {
            let y = py + 4 + idx as i32 * POWER_ROW_H;
            yaor_ui::draw_icon(
                canvas,
                cw,
                ch,
                yaor_ui::Icon::Power,
                px + 12,
                y + 7,
                16,
                th().accent,
            );
            text::draw_text(
                canvas,
                cw,
                ch,
                label,
                px + 36,
                y + 9,
                12,
                Weight::Regular,
                th().text_fg,
            );
        }
    }
}

/// Ligne de résultat de recherche en style Windows 11 (sélection grise,
/// icône 24 px, nom 12 px).
fn draw_app_row_win11(
    canvas: &mut [u8],
    cw: i32,
    ch: i32,
    app: &yaor_assets::AppEntry,
    y: i32,
    selected: bool,
) {
    if selected {
        fill_rrect(
            canvas,
            cw,
            ch,
            20,
            y - 2,
            MENU_W as i32 - 40,
            MENU_ROW_H,
            6,
            wc(0xFF_3A_3A_3A, W::Edge),
        );
    }
    let isz = 24;
    if !blit_app_icon(canvas, cw, ch, &app.id, 32, y + (MENU_ROW_H - isz) / 2, isz) {
        fill_rrect(
            canvas,
            cw,
            ch,
            32,
            y + (MENU_ROW_H - isz) / 2,
            isz,
            isz,
            6,
            wc(0xFF_3A_3A_3A, W::Edge),
        );
        let initial = app.name.chars().next().unwrap_or('?').to_string();
        let lw = text::text_width(&initial, 12, Weight::Bold);
        text::draw_text(
            canvas,
            cw,
            ch,
            &initial,
            32 + (isz - lw) / 2,
            y + (MENU_ROW_H - 12) / 2,
            12,
            Weight::Bold,
            wc(0xFF_FF_FF_FF, W::Fg),
        );
    }
    text::draw_text(
        canvas,
        cw,
        ch,
        &app.name,
        68,
        y + (MENU_ROW_H - 12) / 2,
        12,
        Weight::Regular,
        wc(0xFF_FF_FF_FF, W::Fg),
    );
}

/// Volet Démarrer Windows 11 neutre (profil Classique) : panneau sombre
/// #2C2C2C bordé 1 px, coins 10 px, champ de recherche en tête, grille
/// d'épinglées homogène (icônes réelles ou tuile neutre + glyphe),
/// Recommandé, pied utilisateur + power.
fn paint_menu_win11(
    canvas: &mut [u8],
    cw: i32,
    ch: i32,
    search: &str,
    apps: &[yaor_assets::AppEntry],
    power_open: bool,
    all: bool,
) {
    let th = th();
    paint_bg(canvas, cw, ch, (0, 0), 8);

    // Champ de recherche (en-tête Win11) : fond #1F1F1F, filet 1 px.
    let (sx, sy, sw, sh) = (24, 18, cw - 48, 36);
    fill_rrect(canvas, cw, ch, sx, sy, sw, sh, 7, wc(0xFF_3A_3A_3A, W::Edge));
    fill_rrect(
        canvas,
        cw,
        ch,
        sx + 1,
        sy + 1,
        sw - 2,
        sh - 2,
        6,
        wc(0xFF_1F_1F_1F, W::Field),
    );
    yaor_ui::draw_icon(
        canvas,
        cw,
        ch,
        yaor_ui::Icon::Search,
        sx + 12,
        sy + 10,
        16,
        wc(0xFF_C5_C5_C5, W::Sub),
    );
    if search.is_empty() {
        text::draw_text(
            canvas,
            cw,
            ch,
            "Rechercher une application…",
            sx + 38,
            sy + 11,
            12,
            Weight::Regular,
            wc(0xFF_9A_9A_9A, W::Dim),
        );
    } else {
        text::draw_text(
            canvas,
            cw,
            ch,
            search,
            sx + 38,
            sy + 11,
            12,
            Weight::Regular,
            wc(0xFF_FF_FF_FF, W::Fg),
        );
        let cx = sx + 38 + text::text_width(search, 12, Weight::Regular) + 2;
        fill_rect(canvas, cw, ch, cx, sy + 10, 1, 16, th.accent);
    }

    if search.is_empty() && all {
        // Toutes les applications : liste complète sous la recherche
        // (pas d'épinglées ni de recommandé, comme Windows 11).
        let bottom = MENU_H as i32 - MENU_FOOTER_H - 8;
        let y0 = 64;
        let cap = ((bottom - y0) / MENU_ROW_H).max(0) as usize;
        for (idx, app) in yaor_assets::apps::filter(apps, "").into_iter().take(cap).enumerate() {
            draw_app_row_win11(canvas, cw, ch, app, y0 + idx as i32 * MENU_ROW_H, idx == 0);
        }
    } else if search.is_empty() {
        // Épinglées
        text::draw_text(
            canvas,
            cw,
            ch,
            "Épinglées",
            28,
            72,
            12,
            Weight::Bold,
            wc(0xFF_FF_FF_FF, W::Fg),
        );
        // Bouton « Toutes les applications » (pilule à droite, comme Win11).
        let br = all_apps_btn_rect(cw);
        fill_rrect(canvas, cw, ch, br.x, br.y, br.w, br.h, br.h / 2, wc(0xFF_2D_2D_2D, W::Pill));
        text::draw_text(
            canvas,
            cw,
            ch,
            "Toutes les applications",
            br.x + 12,
            br.y + (br.h - 11) / 2,
            11,
            Weight::Regular,
            wc(0xFF_E6_E6_E6, W::Fg2),
        );
        yaor_ui::draw_icon(
            canvas,
            cw,
            ch,
            yaor_ui::Icon::ChevronRight,
            br.x + br.w - 22,
            br.y + (br.h - 14) / 2,
            14,
            wc(0xFF_C5_C5_C5, W::Sub),
        );
        for (idx, (label, _mono, _style)) in MENU_PINS.iter().enumerate() {
            let col = (idx % MENU_COLS as usize) as i32;
            let row = (idx / MENU_COLS as usize) as i32;
            let tx = MENU_GRID_X + col * MENU_TILE_STEP;
            let ty = MENU_GRID_Y + row * MENU_TILE_PITCH;
            let isz = 32;
            let live_icon = pin_app_id(label).is_some_and(|id| {
                blit_app_icon(
                    canvas,
                    cw,
                    ch,
                    id,
                    tx + (MENU_TILE_W - isz) / 2,
                    ty + (MENU_TILE_H - isz) / 2,
                    isz,
                )
            });
            if !live_icon {
                // Windows 11 : icône seule, pas de tuile colorée — glyphe
                // monochrome clair pour les applications sans icône réelle.
                let (st, _) = pin_style(label);
                yaor_ui::draw_icon(
                    canvas,
                    cw,
                    ch,
                    st.icon,
                    tx + (MENU_TILE_W - isz) / 2,
                    ty + (MENU_TILE_H - isz) / 2,
                    isz,
                    wc(0xFF_E8_E8_E8, W::Fg2),
                );
            }
            let lw = text::text_width(label, 11, Weight::Regular);
            text::draw_text(
                canvas,
                cw,
                ch,
                label,
                tx + (MENU_TILE_W - lw) / 2,
                ty + MENU_TILE_H + 4,
                11,
                Weight::Regular,
                wc(0xFF_E6_E6_E6, W::Fg2),
            );
        }

        // Recommandé (fichiers récents XBEL)
        text::draw_text(
            canvas,
            cw,
            ch,
            "Recommandé",
            28,
            MENU_RECENT_LABEL_Y,
            12,
            Weight::Bold,
            wc(0xFF_FF_FF_FF, W::Fg),
        );
        let recents = recent_files(menu_recent_capacity());
        if recents.is_empty() {
            text::draw_text(
                canvas,
                cw,
                ch,
                "Aucun fichier récent",
                32,
                MENU_RECENT_Y + 8,
                12,
                Weight::Regular,
                wc(0xFF_9A_9A_9A, W::Dim),
            );
        } else {
            for (idx, (label, _path)) in recents.iter().enumerate() {
                let y = MENU_RECENT_Y + idx as i32 * MENU_ROW_H;
                yaor_ui::draw_icon(
                    canvas,
                    cw,
                    ch,
                    yaor_ui::Icon::Document,
                    32,
                    y + (MENU_ROW_H - 18) / 2,
                    18,
                    wc(0xFF_C5_C5_C5, W::Sub),
                );
                text::draw_text(
                    canvas,
                    cw,
                    ch,
                    &fit_label(label, cw - 100, 12),
                    62,
                    y + (MENU_ROW_H - 12) / 2,
                    12,
                    Weight::Regular,
                    wc(0xFF_FF_FF_FF, W::Fg),
                );
            }
        }
    } else {
        let list = menu_list_apps(apps, search);
        if list.is_empty() {
            text::draw_text(
                canvas,
                cw,
                ch,
                "Aucun résultat",
                32,
                menu_list_y(search) + 10,
                12,
                Weight::Regular,
                wc(0xFF_9A_9A_9A, W::Dim),
            );
        }
        for (idx, app) in list.iter().enumerate() {
            draw_app_row_win11(
                canvas,
                cw,
                ch,
                app,
                menu_list_y(search) + idx as i32 * MENU_ROW_H,
                idx == 0,
            );
        }
    }

    // Pied : séparateur, avatar + nom, bouton power.
    let uy = MENU_H as i32 - MENU_FOOTER_H;
    fill_rect(canvas, cw, ch, 20, uy, cw - 40, 1, wc(0xFF_3A_3A_3A, W::Edge));
    fill_circle(canvas, cw, ch, 36, uy + 28, 14, wc(0xFF_3A_3A_3A, W::Edge));
    yaor_ui::draw_icon(
        canvas,
        cw,
        ch,
        yaor_ui::Icon::User,
        28,
        uy + 20,
        16,
        wc(0xFF_FF_FF_FF, W::Fg),
    );
    text::draw_text(
        canvas,
        cw,
        ch,
        "Utilisateur",
        60,
        uy + 22,
        12,
        Weight::Regular,
        wc(0xFF_FF_FF_FF, W::Fg),
    );
    let (px, py, pw, ph) = power_button_rect();
    if power_open {
        fill_rrect(canvas, cw, ch, px, py, pw, ph, 6, wc(0xFF_3A_3A_3A, W::Edge));
    }
    yaor_ui::draw_icon(
        canvas,
        cw,
        ch,
        yaor_ui::Icon::Power,
        px + (pw - 18) / 2,
        py + (ph - 18) / 2,
        18,
        wc(0xFF_FF_FF_FF, W::Fg),
    );

    if power_open {
        let (mx, my, mw, mh) = power_menu_rect();
        fill_rrect(canvas, cw, ch, mx, my, mw, mh, 8, wc(0xFF_3A_3A_3A, W::Edge));
        fill_rrect(
            canvas,
            cw,
            ch,
            mx + 1,
            my + 1,
            mw - 2,
            mh - 2,
            7,
            wc(0xFF_2B_2B_2B, W::Foot),
        );
        let icons = [
            yaor_ui::Icon::Moon,
            yaor_ui::Icon::Refresh,
            yaor_ui::Icon::Power,
        ];
        for (idx, (label, _)) in POWER_ITEMS.iter().enumerate() {
            let y = my + 4 + idx as i32 * POWER_ROW_H;
            yaor_ui::draw_icon(
                canvas,
                cw,
                ch,
                icons[idx % icons.len()],
                mx + 12,
                y + 8,
                16,
                wc(0xFF_E6_E6_E6, W::Fg2),
            );
            text::draw_text(
                canvas,
                cw,
                ch,
                label,
                mx + 38,
                y + 10,
                12,
                Weight::Regular,
                wc(0xFF_FF_FF_FF, W::Fg),
            );
        }
    }
}

/// Tronque un libellé de fichier récent pour tenir dans `max_w` px.
fn fit_label(s: &str, max_w: i32, size: u32) -> String {
    if text::text_width(s, size, Weight::Regular) <= max_w {
        return s.to_string();
    }
    let mut chars: Vec<char> = s.chars().collect();
    while chars.len() > 1 {
        chars.pop();
        let cand: String = chars.iter().collect::<String>() + "…";
        if text::text_width(&cand, size, Weight::Regular) <= max_w {
            return cand;
        }
    }
    "…".to_string()
}

/// Libellé lisible d'un app_id absent du catalogue : dernier segment
/// capitalisé (ex. `org.exemple.editeur` → `Editeur`).
fn app_label_from_app_id(app_id: &str) -> String {
    let last = app_id.rsplit('.').next().unwrap_or(app_id);
    let mut c = last.chars();
    match c.next() {
        Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Rendu de la JumpList (planche `classique/03`) : entête (nom de
/// l'application) puis les lignes — « Nouvelle fenêtre » et les fenêtres
/// ouvertes. Pur : aucune dépendance Wayland (testé hors session).
fn paint_jumplist(
    canvas: &mut [u8],
    cw: i32,
    ch: i32,
    app_label: &str,
    rows: &[(JlRow, String)],
    origin: (i32, i32),
) {
    if win11_look() {
        paint_bg(canvas, cw, ch, origin, 8);
        text::draw_text(
            canvas,
            cw,
            ch,
            app_label,
            16,
            11,
            12,
            Weight::Bold,
            wc(0xFF_FF_FF_FF, W::Fg),
        );
        fill_rect(
            canvas,
            cw,
            ch,
            12,
            JUMPLIST_HEADER_H - 4,
            cw - 24,
            1,
            wc(0xFF_3A_3A_3A, W::Edge),
        );
        for (idx, (row, label)) in rows.iter().enumerate() {
            let y = JUMPLIST_HEADER_H + idx as i32 * JUMPLIST_ROW_H;
            let icon = match row {
                JlRow::NewWindow => yaor_ui::Icon::Plus,
                JlRow::Window(_) => yaor_ui::Icon::Window,
            };
            yaor_ui::draw_icon(
                canvas,
                cw,
                ch,
                icon,
                16,
                y + (JUMPLIST_ROW_H - 18) / 2,
                18,
                wc(0xFF_C5_C5_C5, W::Sub),
            );
            text::draw_text(
                canvas,
                cw,
                ch,
                label,
                44,
                y + (JUMPLIST_ROW_H - 12) / 2,
                12,
                Weight::Regular,
                wc(0xFF_FF_FF_FF, W::Fg),
            );
        }
        return;
    }
    paint_bg(canvas, cw, ch, origin, th_radius());
    // Entête : nom de l'application, séparateur 1 px.
    text::draw_text(
        canvas,
        cw,
        ch,
        app_label,
        14,
        10,
        12,
        Weight::Bold,
        th().text_fg,
    );
    fill_rect(
        canvas,
        cw,
        ch,
        10,
        JUMPLIST_HEADER_H - 4,
        cw - 20,
        1,
        th().separator,
    );
    for (idx, (row, label)) in rows.iter().enumerate() {
        let y = JUMPLIST_HEADER_H + idx as i32 * JUMPLIST_ROW_H;
        let (icon, color) = match row {
            JlRow::NewWindow => (yaor_ui::Icon::Plus, th().accent),
            JlRow::Window(_) => (yaor_ui::Icon::Window, th().text_gray),
        };
        yaor_ui::draw_icon(canvas, cw, ch, icon, 14, y + 7, 18, color);
        text::draw_text(
            canvas,
            cw,
            ch,
            label,
            42,
            y + 9,
            12,
            Weight::Regular,
            th().text_fg,
        );
    }
}

// --- Tray v0.7 : icônes dessinées -----------------------------------------------

/// Abscisse de début du tray de la barre haute / de la taskbar (clic →
/// centre de contrôle). `i32::MAX` = pas encore dessiné.
static BAR_TRAY_X: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(i32::MAX);
static TB_TRAY_X: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(i32::MAX);

/// Ce que le tray affiche (relu au plus toutes les 5 s : `amixer` est un
/// processus, on ne le lance pas à chaque redessin).
#[derive(Clone)]
struct TraySnap {
    battery: Option<yaor_sys::Battery>,
    network: Option<yaor_sys::Network>,
    volume: Option<yaor_sys::Volume>,
    unread: usize,
}

static TRAY_CACHE: std::sync::Mutex<Option<(std::time::Instant, TraySnap)>> =
    std::sync::Mutex::new(None);

fn tray_snapshot() -> TraySnap {
    let mut g = TRAY_CACHE.lock().expect("cache du tray");
    if let Some((t, s)) = g.as_ref() {
        if t.elapsed() < std::time::Duration::from_secs(5) {
            return s.clone();
        }
    }
    let s = TraySnap {
        battery: yaor_sys::read_battery(std::path::Path::new("/sys/class/power_supply")),
        network: yaor_sys::read_network(std::path::Path::new("/sys/class/net")),
        volume: yaor_sys::read_volume(),
        unread: yaor_notify::unread_count(&yaor_sys::runtime_dir()),
    };
    *g = Some((std::time::Instant::now(), s.clone()));
    s
}

/// Dessine le tray de DROITE à GAUCHE (cloche · réseau · volume · batterie)
/// à partir de `x_right`, icônes de `ico` px centrées sur `cy`. Renvoie
/// l'abscisse de début du tray. Sans batterie (VM, bureau fixe) la batterie
/// est simplement omise — plus de « 82 % » inventé.
fn paint_tray(canvas: &mut [u8], cw: i32, ch: i32, x_right: i32, cy: i32, ico: i32) -> i32 {
    use yaor_ui::Icon;
    let t = tray_snapshot();
    let th = th();
    let gap = 12;
    let mut x = x_right;
    let y = cy - ico / 2;

    // Chevron des icônes masquées (planche `classique/02`) : aucun pictogramme
    // masqué pour l'instant — le clic ouvre le centre de contrôle (yaor-center),
    // comme le reste de la zone.
    x -= ico;
    yaor_ui::draw_icon(canvas, cw, ch, Icon::ChevronUp, x, y, ico, th.text_fg);
    x -= gap;

    if let Some(b) = t.battery {
        // Planche `classique/02` : icônes seules dans la zone de
        // notification (pas de libellé de pourcentage).
        let col = if b.charging {
            th.ok
        } else if b.percent <= 15 {
            th.danger
        } else {
            th.text_fg
        };
        x -= ico + 4;
        yaor_ui::draw_icon(canvas, cw, ch, Icon::Battery(b.percent), x, y, ico + 4, col);
        x -= gap;
    }
    if let Some(v) = t.volume {
        x -= ico;
        let icon = if v.muted || v.percent == 0 {
            Icon::VolumeMute
        } else {
            Icon::Volume
        };
        yaor_ui::draw_icon(canvas, cw, ch, icon, x, y, ico, th.text_fg);
        x -= gap;
    }
    x -= ico;
    let (icon, col) = match &t.network {
        Some(n) if n.up && n.kind == yaor_sys::NetKind::Wifi => (Icon::Wifi, th.text_fg),
        Some(n) if n.up => (Icon::Globe, th.text_fg),
        _ => (Icon::WifiOff, th.text_gray),
    };
    yaor_ui::draw_icon(canvas, cw, ch, icon, x, y, ico, col);
    x -= gap;
    x -= ico;
    let bell = if t.unread > 0 { th.accent } else { th.text_fg };
    yaor_ui::draw_icon(canvas, cw, ch, Icon::Bell, x, y, ico, bell);
    if t.unread > 0 {
        fill_circle(canvas, cw, ch, x + ico - 2, y + 2, 3, th.danger);
    }
    x - 4
}

/// Vue minimale d'une fenêtre pour la taskbar (sans handle Wayland : le
/// rendu est testable hors session).
struct TbItem {
    app_id: String,
    activated: bool,
    minimized: bool,
}

/// Rendu de la taskbar basse dans un canvas `cw`×`ch` (pur).
///
/// Disposition Windows 11 : un groupe CENTRÉ (bouton Démarrer puis une
/// cible 40×40 par fenêtre, icône réelle de l'app), tray + horloge à
/// droite. L'état d'une fenêtre est un trait ambre sous l'icône (focus)
/// ou un point gris (ouverte) ; une fenêtre minimisée est atténuée.
fn paint_taskbar(
    canvas: &mut [u8],
    cw: i32,
    ch: i32,
    items: &[TbItem],
    menu_open: bool,
    search_open: bool,
) {
    if win11_look() {
        paint_taskbar_win11(canvas, cw, ch, items, menu_open, search_open);
        return;
    }
    let (_, sh) = screen();
    // Planche `classique/02` : fond #0E0E13 à 96 % + filet supérieur 1 px
    // #FFFFFF0F. La variante verre conserve sa matière (ADR-027).
    if let Some(k) = glass_kit() {
        canvas.fill(0);
        k.paint(
            canvas,
            cw,
            ch,
            yaor_ui::Rect {
                x: 0,
                y: 0,
                w: cw,
                h: ch,
            },
            0,
            (0, sh - ch),
            true,
        );
    } else {
        fill_rect(canvas, cw, ch, 0, 0, cw, ch, 0xF5_0E_0E_13);
        fill_rect(canvas, cw, ch, 0, 0, cw, 1, 0x0F_FF_FF_FF);
    }
    let y0 = (TASKBAR_H as i32 - TB_BTN_H as i32) / 2;

    // Groupe centré, ordre Windows 11 (correction porteur 17/12/2026) :
    // Démarrer (logo YAOR) FIRST, puis Recherche (loupe), puis les
    // icônes de fenêtres/apps « après » la recherche. Les trois abscisses
    // sont stockées dans TB_*_X pour le clic (gauche + JumpList droit).
    let cluster = (items.len() as i32 + 2) * TB_BTN_STEP as i32;
    let start_x = (cw - cluster) / 2;
    let menu_x = start_x;
    let search_x = start_x + TB_BTN_STEP as i32;
    let apps_x = start_x + 2 * TB_BTN_STEP as i32;
    TB_MENU_X.store(menu_x, std::sync::atomic::Ordering::Relaxed);
    TB_SEARCH_X.store(search_x, std::sync::atomic::Ordering::Relaxed);
    TB_APPS_X.store(apps_x, std::sync::atomic::Ordering::Relaxed);

    for (idx, entry) in items.iter().enumerate() {
        let x0 = apps_x + idx as i32 * TB_BTN_STEP as i32;
        // Survol/focus : fond de bouton arrondi ; sinon transparent.
        if entry.activated {
            fill_rrect(
                canvas,
                cw,
                ch,
                x0,
                y0,
                TB_BTN_W as i32,
                TB_BTN_H as i32,
                8,
                th().button_bg,
            );
        }
        // Icône RÉELLE de l'application (freedesktop) ; repli tuile-glyphe.
        let ic = 24;
        let ix = x0 + (TB_BTN_W as i32 - ic) / 2;
        let iy = y0 + (TB_BTN_H as i32 - ic) / 2;
        if !blit_app_icon(canvas, cw, ch, &entry.app_id, ix, iy, ic) {
            yaor_ui::draw_tile(
                canvas,
                cw,
                ch,
                ix,
                iy,
                ic,
                yaor_ui::app_style(&entry.app_id),
                0xFFFFFFFF,
            );
        }
        // Indicateur d'état, sous l'icône (maquette 2026 : 12 × 2 · r1) :
        // il signale une fenêtre ouverte (barre courte, grise) et s'allonge
        // quand la fenêtre est active (barre pleine, ambre). Minimisée :
        // rien (Windows 11 ×).
        if !entry.minimized {
            let cx = x0 + TB_BTN_W as i32 / 2;
            let (iw, col) = if entry.activated {
                (12, th().accent)
            } else {
                (6, th().rest_border())
            };
            fill_rrect(canvas, cw, ch, cx - iw / 2, ch - 5, iw, 2, 1, col);
        }
    }

    // Bouton Démarrer : logo YAOR ; tuile teintée ambre et indicateur
    // 12 × 2 quand le volet menu est ouvert depuis le logo.
    let logo_active = menu_open && !search_open;
    if logo_active {
        fill_rrect(
            canvas,
            cw,
            ch,
            menu_x,
            y0,
            TB_BTN_W as i32,
            TB_BTN_H as i32,
            8,
            yaor_ui::widgets::tint(th().accent, 0x40),
        );
    }
    draw_emblem(
        canvas,
        cw,
        ch,
        menu_x + (TB_BTN_W as i32 - 24) / 2,
        y0 + (TB_BTN_H as i32 - 24) / 2,
        24,
    );
    if logo_active {
        let cx = menu_x + TB_BTN_W as i32 / 2;
        fill_rrect(canvas, cw, ch, cx - 6, ch - 5, 12, 2, 1, th().accent);
    }

    // Bouton loupe (recherche) : ouvre le volet avec la recherche active.
    if search_open {
        fill_rrect(
            canvas,
            cw,
            ch,
            search_x,
            y0,
            TB_BTN_W as i32,
            TB_BTN_H as i32,
            8,
            yaor_ui::widgets::tint(th().accent, 0x40),
        );
    }
    yaor_ui::draw_icon(
        canvas,
        cw,
        ch,
        yaor_ui::Icon::Search,
        search_x + (TB_BTN_W as i32 - 20) / 2,
        y0 + (TB_BTN_H as i32 - 20) / 2,
        20,
        if search_open {
            th().accent
        } else {
            th().text_fg
        },
    );
    if search_open {
        let cx = search_x + TB_BTN_W as i32 / 2;
        fill_rrect(canvas, cw, ch, cx - 6, ch - 5, 12, 2, 1, th().accent);
    }

    // Tray + horloge à droite (Windows 11 : heure et date empilées).
    let (time, date, _) = clock_text();
    let clock_w =
        text::text_width(&time, 12, Weight::Bold).max(text::text_width(&date, 9, Weight::Regular));
    let tray_x = paint_tray(canvas, cw, ch, cw - clock_w - 20, TASKBAR_H as i32 / 2, 16);
    TB_TRAY_X.store(tray_x, std::sync::atomic::Ordering::Relaxed);
    let tw = text::text_width(&time, 12, Weight::Bold);
    let th_ = text::text_width(&date, 9, Weight::Regular);
    text::draw_text(
        canvas,
        cw,
        ch,
        &time,
        cw - tw - 8,
        9,
        12,
        Weight::Bold,
        th().text_fg,
    );
    text::draw_text(
        canvas,
        cw,
        ch,
        &date,
        cw - th_ - 8,
        27,
        9,
        Weight::Regular,
        th().text_gray,
    );
}

/// Taskbar Windows 11 neutre (profil Classique) : barre #1F1F1F avec
/// filet supérieur, groupe centré (Démarrer 40×40 dans une tuile, pilule
/// de recherche « Rechercher » 116×36, applications 40×40 avec indicateur
/// bleu #60CDFF), tray + horloge empilée à droite.
fn paint_taskbar_win11(
    canvas: &mut [u8],
    cw: i32,
    ch: i32,
    items: &[TbItem],
    menu_open: bool,
    search_open: bool,
) {
    let th = th();
    // Acrylic Win11 : la taskbar est translucide (flou du fond), comme
    // Windows 11 ; repli opaque sans fond d'écran.
    let (_, sh) = screen();
    if let Some(k) = glass_kit() {
        canvas.fill(0);
        k.paint(
            canvas,
            cw,
            ch,
            yaor_ui::Rect {
                x: 0,
                y: 0,
                w: cw,
                h: ch,
            },
            0,
            (0, sh - ch),
            true,
        );
    } else {
        fill_rect(canvas, cw, ch, 0, 0, cw, ch, wc(0xFF_1F_1F_1F, W::Bar));
    }
    fill_rect(canvas, cw, ch, 0, 0, cw, 1, wc(0xFF_2B_2B_2B, W::BarEdge));

    let y0 = (ch - TB_BTN_H as i32) / 2;
    let n = items.len() as i32;
    let items_w = if n > 0 {
        n * TB_BTN_STEP as i32 - (TB_BTN_STEP as i32 - TB_BTN_W as i32)
    } else {
        0
    };
    let cluster = TB_BTN_W as i32 + 4 + TB_SEARCH_W as i32 + if n > 0 { 6 + items_w } else { 0 };
    let start_x = (cw - cluster) / 2;
    let menu_x = start_x;
    let search_x = menu_x + TB_BTN_W as i32 + 4;
    let apps_x = search_x + TB_SEARCH_W as i32 + 6;
    TB_MENU_X.store(menu_x, std::sync::atomic::Ordering::Relaxed);
    TB_SEARCH_X.store(search_x, std::sync::atomic::Ordering::Relaxed);
    TB_APPS_X.store(apps_x, std::sync::atomic::Ordering::Relaxed);

    // Démarrer : tuile 40×40 (survol/ouvert #2E2E2E) + emblème 26 px.
    let start_active = menu_open && !search_open;
    if start_active {
        fill_rrect(
            canvas,
            cw,
            ch,
            menu_x,
            y0,
            TB_BTN_W as i32,
            TB_BTN_H as i32,
            4,
            wc(0xFF_2E_2E_2E, W::Hover),
        );
    }
    let emb = 26;
    draw_emblem(
        canvas,
        cw,
        ch,
        menu_x + (TB_BTN_W as i32 - emb) / 2,
        y0 + (TB_BTN_H as i32 - emb) / 2,
        emb,
    );
    if start_active {
        let cx = menu_x + TB_BTN_W as i32 / 2;
        fill_rrect(canvas, cw, ch, cx - 8, ch - 4, 16, 3, 1, th.accent);
    }

    // Pilule de recherche Win11 : loupe + « Rechercher », bord 1 px.
    let sy = (ch - TB_SEARCH_H as i32) / 2;
    let s_active = search_open;
    fill_rrect(
        canvas,
        cw,
        ch,
        search_x,
        sy,
        TB_SEARCH_W as i32,
        TB_SEARCH_H as i32,
        6,
        if s_active { wc(0xFF_4A_4A_4A, W::ActEdge) } else { wc(0xFF_3A_3A_3A, W::Edge) },
    );
    fill_rrect(
        canvas,
        cw,
        ch,
        search_x + 1,
        sy + 1,
        TB_SEARCH_W as i32 - 2,
        TB_SEARCH_H as i32 - 2,
        5,
        if s_active { wc(0xFF_33_33_33, W::ActFill) } else { wc(0xFF_28_28_28, W::InactFill) },
    );
    yaor_ui::draw_icon(
        canvas,
        cw,
        ch,
        yaor_ui::Icon::Search,
        search_x + 12,
        sy + (TB_SEARCH_H as i32 - 16) / 2,
        16,
        if s_active { wc(0xFF_FF_FF_FF, W::Fg) } else { wc(0xFF_D0_D0_D0, W::Sub) },
    );
    text::draw_text(
        canvas,
        cw,
        ch,
        "Rechercher",
        search_x + 36,
        sy + (TB_SEARCH_H as i32 - 12) / 2,
        12,
        Weight::Regular,
        if s_active { wc(0xFF_FF_FF_FF, W::Fg) } else { wc(0xFF_C8_C8_C8, W::Sub) },
    );
    if s_active {
        let cx = search_x + TB_SEARCH_W as i32 / 2;
        fill_rrect(canvas, cw, ch, cx - 8, ch - 4, 16, 3, 1, th.accent);
    }

    // Applications : tuile 40×40, icône réelle 24 px, indicateur d'état.
    for (idx, entry) in items.iter().enumerate() {
        let x0 = apps_x + idx as i32 * TB_BTN_STEP as i32;
        if entry.activated {
            fill_rrect(
                canvas,
                cw,
                ch,
                x0,
                y0,
                TB_BTN_W as i32,
                TB_BTN_H as i32,
                4,
                wc(0xFF_2D_2D_2D, W::Pill),
            );
        }
        let ic = 24;
        let ix = x0 + (TB_BTN_W as i32 - ic) / 2;
        let iy = y0 + (TB_BTN_H as i32 - ic) / 2;
        if !blit_app_icon(canvas, cw, ch, &entry.app_id, ix, iy, ic) {
            yaor_ui::draw_tile(
                canvas,
                cw,
                ch,
                ix,
                iy,
                ic,
                yaor_ui::app_style(&entry.app_id),
                0xFFFFFFFF,
            );
        }
        if !entry.minimized {
            let cx = x0 + TB_BTN_W as i32 / 2;
            let (iw, col) = if entry.activated {
                (16, th.accent)
            } else {
                (6, wc(0xFF_8A_8A_8A, W::Dim))
            };
            fill_rrect(canvas, cw, ch, cx - iw / 2, ch - 4, iw, 3, 1, col);
        }
    }

    // Tray + horloge empilée à droite (style Win11).
    let (time, date, _) = clock_text();
    let clock_w =
        text::text_width(&time, 12, Weight::Bold).max(text::text_width(&date, 10, Weight::Regular));
    let tray_x = paint_tray(canvas, cw, ch, cw - clock_w - 24, ch / 2, 16);
    TB_TRAY_X.store(tray_x, std::sync::atomic::Ordering::Relaxed);
    let tw = text::text_width(&time, 12, Weight::Bold);
    let dw = text::text_width(&date, 10, Weight::Regular);
    text::draw_text(
        canvas,
        cw,
        ch,
        &time,
        cw - tw - 12,
        7,
        12,
        Weight::Bold,
        wc(0xFF_FF_FF_FF, W::Fg),
    );
    text::draw_text(
        canvas,
        cw,
        ch,
        &date,
        cw - dw - 12,
        26,
        10,
        Weight::Regular,
        wc(0xFF_C5_C5_C5, W::Sub),
    );
}

/// Une fenêtre de la taskbar : handle foreign-toplevel + état rendu.
struct TaskbarEntry {
    handle: ZwlrForeignToplevelHandleV1,
    title: String,
    /// Identifiant d'application (icône de la pilule, v0.7).
    app_id: String,
    activated: bool,
    minimized: bool,
}

/// Espace de travail publié par `ext_workspace_manager_v1`.
///
/// Le protocole ne garantit pas l'ordre des événements `workspace` ; on
/// retient donc l'indice fourni par le compositor dans `coordinates`
/// (entier natif de 4 octets), avec l'ordre d'arrivée en repli.
struct WorkspaceSlot {
    handle: ExtWorkspaceHandleV1,
    index: usize,
    active: bool,
    activatable: bool,
}

impl Panel {
    fn ensure_pool(&mut self, w: i32, h: i32) {
        let need = (w * h * 4) as usize;
        if self.pool_capacity < need {
            self.pool = SlotPool::new(need, &self.shm).expect("création du slot pool");
            self.pool_capacity = need;
        }
    }

    /// Rendu de la barre par PROFIL (passation v0.6) :
    /// - Classique : pas de barre (design Classique.png — la taskbar
    ///   porte l'ouverture du volet) : buffer transparent, zone nulle ;
    /// - macOS-like : barre de menus — emblème, menus de l'app active
    ///   (« Profils » ouvre le dialog), état à droite (FR, 82 %, date) ;
    /// - Tiling : espaces 1-5 + titre de la fenêtre focusée + tray
    ///   (layout maître+pile, CPU, batterie, heure) ;
    /// - profil non élu : barre historique (bouton YAOR + espaces +
    ///   version). Journal : jetons « barre : rendu » / « barre : masquée ».
    fn draw_bar(&mut self, _qh: &QueueHandle<Self>) {
        let w = self.width;
        let h = self.height;
        if w == 0 || h == 0 {
            return;
        }
        self.ensure_pool(w as i32, h as i32);
        let stride = w as i32 * 4;
        // Libellé de l'app active AVANT l'emprunt mutable du pool.
        let active_app = self.active_app_label();
        let (buffer, canvas) = self
            .pool
            .create_buffer(w as i32, h as i32, stride, wl_shm::Format::Argb8888)
            .expect("création du buffer de barre");
        {
            let (cw, ch) = (w as i32, h as i32);
            if !self.bar_visible {
                // Classique (design) : aucune barre haute.
                canvas.fill(0);
                eprintln!(
                    "{PROG}: [{:.3}] barre : masquée (profil classique)",
                    uptime()
                );
            } else {
                paint_bg(canvas, cw, ch, (0, 0), 0);
                // Emblème à gauche (toutes les variantes).
                draw_emblem(canvas, cw, ch, 5, 2, 20);
                match self.profile {
                    Some(yaor_config::Profile::Macos) => {
                        Self::draw_menubar(canvas, cw, ch, &active_app);
                    }
                    Some(yaor_config::Profile::Tiling) => {
                        Self::draw_tilingbar(canvas, cw, ch, self.workspace_current, &self.entries);
                    }
                    _ => {
                        // Barre historique (profil non élu) : bouton menu
                        // + indicateurs d'espaces + version.
                        fill_rect(
                            canvas,
                            cw,
                            ch,
                            BTN_X as i32,
                            4,
                            BTN_W as i32,
                            16,
                            th().accent,
                        );
                        let label = "YAOR";
                        let tw = text::text_width(label, 10, Weight::Bold);
                        text::draw_text(
                            canvas,
                            cw,
                            ch,
                            label,
                            BTN_X as i32 + (BTN_W as i32 - tw) / 2,
                            7,
                            10,
                            Weight::Bold,
                            th().panel_bg,
                        );
                        if self.workspace_visible {
                            let px = WS_X as i32;
                            let pw = (WS_COUNT as i32) * WS_PITCH as i32 + 8;
                            fill_rrect(canvas, cw, ch, px, 3, pw, 18, 4, th().button_bg);
                            for i in 0..WS_COUNT {
                                let active = i == self.workspace_current;
                                let digit = format!("{}", i + 1);
                                let dx = px + 4 + (i as i32) * WS_PITCH as i32;
                                text::draw_text(
                                    canvas,
                                    cw,
                                    ch,
                                    &digit,
                                    dx,
                                    8,
                                    10,
                                    Weight::Regular,
                                    if active { th().accent } else { th().text_gray },
                                );
                                if active {
                                    fill_rect(canvas, cw, ch, dx - 1, 17, 6, 2, th().accent);
                                }
                            }
                        }
                        let vers = format!("YAOR {VERSION}");
                        let tw = text::text_width(&vers, 10, Weight::Regular);
                        text::draw_text(
                            canvas,
                            cw,
                            ch,
                            &vers,
                            cw - tw - 6,
                            8,
                            10,
                            Weight::Regular,
                            th().text_fg,
                        );
                    }
                }
                eprintln!("{PROG}: [{:.3}] barre : rendu {}x{}", uptime(), w, h);
            }
        }
        self.bar
            .wl_surface()
            .damage_buffer(0, 0, w as i32, h as i32);
        buffer
            .attach_to(self.bar.wl_surface())
            .expect("attach barre");
        self.bar.commit();
    }

    /// Barre de menus du profil macOS-like (design macOS-like.png) :
    /// menus de l'app active à gauche, état à droite. Le menu « Profils »
    /// ouvre le dialog de changement de profil.
    /// X du menu `idx` dans la barre macOS-like : part après le nom de
    /// l'app active (gras) et les menus précédents.
    fn mac_menu_x(active: &str, idx: usize) -> i32 {
        let mut x = 34 + text::text_width(active, 11, Weight::Bold) + 18;
        for m in &MAC_MENUS[..idx.min(MAC_MENUS.len())] {
            x += text::text_width(m, 11, Weight::Regular) + 14;
        }
        x
    }

    /// Libellé de l'app active pour la barre macOS-like : `Name=` du
    /// `.desktop` quand il existe, sinon dérivé de l'app_id ; « Finder »
    /// quand aucune fenêtre n'est active (comme macOS).
    fn active_app_label(&self) -> String {
        match self.entries.iter().find(|e| e.activated) {
            Some(e) => {
                yaor_assets::app_name(&e.app_id).unwrap_or_else(|| mac_app_fallback(&e.app_id))
            }
            None => "Finder".to_string(),
        }
    }

    fn draw_menubar(canvas: &mut [u8], cw: i32, ch: i32, active: &str) {
        // Emblème YAOR à gauche (rôle du logo Apple dans la maquette/OS de
        // référence), puis le nom de l'app active en gras et les menus.
        draw_emblem(canvas, cw, ch, 8, (ch - 16) / 2, 16);
        text::draw_text(
            canvas,
            cw,
            ch,
            active,
            34,
            7,
            11,
            Weight::Bold,
            th().text_fg,
        );
        for (i, m) in MAC_MENUS.iter().enumerate() {
            let x = Self::mac_menu_x(active, i);
            text::draw_text(canvas, cw, ch, m, x, 7, 11, Weight::Regular, th().text_fg);
        }
        // État à droite (v0.7) : tray à icônes + date complète.
        let clock = right_clock();
        let cwid = text::text_width(&clock, 11, Weight::Regular);
        text::draw_text(
            canvas,
            cw,
            ch,
            &clock,
            cw - cwid - 10,
            7,
            11,
            Weight::Regular,
            th().text_fg,
        );
        let x0 = paint_tray(canvas, cw, ch, cw - cwid - 24, ch / 2, 14);
        BAR_TRAY_X.store(x0, std::sync::atomic::Ordering::Relaxed);
        let lay = layout_text();
        let lw = text::text_width(&lay, 10, Weight::Bold);
        text::draw_text(
            canvas,
            cw,
            ch,
            &lay,
            x0 - lw - 10,
            8,
            10,
            Weight::Bold,
            th().text_gray,
        );
    }

    /// Barre du profil tiling (design Tiling.png) : emblème, espaces
    /// 1-5 (actif = badge ambre), titre de la fenêtre focusée centré,
    /// tray à droite (« [ ] = maître+pile », CPU, batterie, heure).
    fn draw_tilingbar(
        canvas: &mut [u8],
        cw: i32,
        ch: i32,
        workspace_current: usize,
        entries: &[TaskbarEntry],
    ) {
        // Espaces 1-5 à droite de l'emblème — planche `tiling/02`
        // (arbitrage 16/12/2026) : pastilles 22 × 22, actif ambre
        // plein, centrées verticalement dans la barre.
        let px = WS_X as i32;
        let py = (ch - TWS_TILE) / 2;
        for i in 0..WS_COUNT {
            let active = i == workspace_current;
            let digit = format!("{}", i + 1);
            let dx = px + (i as i32) * TWS_PITCH;
            fill_rrect(
                canvas,
                cw,
                ch,
                dx,
                py,
                TWS_TILE,
                TWS_TILE,
                5,
                if active { th().accent } else { th().button_bg },
            );
            let dw = text::text_width(&digit, 10, Weight::Bold);
            text::draw_text(
                canvas,
                cw,
                ch,
                &digit,
                dx + (TWS_TILE - dw) / 2,
                py + (TWS_TILE - 10) / 2,
                10,
                Weight::Bold,
                if active {
                    th().panel_bg
                } else {
                    th().text_gray
                },
            );
        }
        // Titre de la fenêtre focusée, centré (design : « éditeur —
        // ~/yaor/desktop-core »).
        let title = entries
            .iter()
            .find(|e| e.activated)
            .map(|e| {
                if e.title.is_empty() {
                    // Certains clients ne publient pas de titre :
                    // Hyprland affiche alors l'application, pas du vide.
                    yaor_assets::app_name(&e.app_id).unwrap_or_default()
                } else {
                    e.title.clone()
                }
            })
            .unwrap_or_default();
        if !title.is_empty() {
            let mut t = title;
            let max = cw / 2 - 40;
            while text::text_width(&t, 11, Weight::Regular) > max && t.chars().count() > 4 {
                t.pop();
            }
            let tw = text::text_width(&t, 11, Weight::Regular);
            text::draw_text(
                canvas,
                cw,
                ch,
                &t,
                (cw - tw) / 2,
                7,
                11,
                Weight::Regular,
                th().text_fg,
            );
        }
        // Tray à droite (v0.7) : icônes + heure ; à gauche du tray, le
        // texte de tiling et la charge CPU.
        let clock = right_clock();
        let cwid = text::text_width(&clock, 11, Weight::Regular);
        text::draw_text(
            canvas,
            cw,
            ch,
            &clock,
            cw - cwid - 10,
            7,
            11,
            Weight::Regular,
            th().text_fg,
        );
        let x0 = paint_tray(canvas, cw, ch, cw - cwid - 24, ch / 2, 14);
        BAR_TRAY_X.store(x0, std::sync::atomic::Ordering::Relaxed);
        let info = format!("[ ] = maître+pile   CPU {} %", cpu_percent());
        let iw = text::text_width(&info, 11, Weight::Regular);
        text::draw_text(
            canvas,
            cw,
            ch,
            &info,
            x0 - iw - 16,
            7,
            11,
            Weight::Regular,
            th().text_gray,
        );
    }

    /// Rendu du volet menu 1d.menu (design Classique.png) : wordmark
    /// « YAOR / OS », champ de recherche, grille ÉPINGLÉES 4x2 avec
    /// monogrammes et libellés minuscules, séparateur, rangée
    /// Utilisateur + bouton power. Journal : jeton « menu : rendu ».
    fn draw_menu(&mut self, layer: &LayerSurface, qh: &QueueHandle<Self>) {
        let w = MENU_W;
        let h = MENU_H;
        self.ensure_pool(w as i32, h as i32);
        let stride = w as i32 * 4;
        let (buffer, canvas) = self
            .pool
            .create_buffer(w as i32, h as i32, stride, wl_shm::Format::Argb8888)
            .expect("création du buffer de menu");
        paint_menu(
            canvas,
            w as i32,
            h as i32,
            self.taskbar_visible,
            &self.search,
            &self.apps,
            self.power_open,
            self.menu_all,
        );
        // Animation d'ouverture (spec § 4 : vertical-slide + fondu, ease-out
        // cubique, durée `[theme] anim_ms`) : glissement de 10 px et alpha
        // modulé sur le buffer, chacun frame via la chaîne de frame
        // callbacks (aucun timer nécessaire).
        let k = menu_progress(
            self.menu_anim,
            *MENU_ANIM_MS.read().expect("anim verrouillée"),
        );
        if k < 1.0 {
            let s = ((1.0 - k) * 10.0).round() as usize;
            if s > 0 {
                slide_bytes(canvas, stride as usize, s);
            }
            fade_bytes(canvas, k);
        }
        layer.wl_surface().damage_buffer(0, 0, w as i32, h as i32);
        buffer.attach_to(layer.wl_surface()).expect("attach menu");
        layer.commit();
        if k < 1.0 {
            // Prochain pas d'animation : le frame callback du compositor
            // relancera `frame` → `redraw_menu`.
            layer.wl_surface().frame(qh, layer.wl_surface().clone());
        } else {
            eprintln!("{PROG}: [{:.3}] menu : rendu {}x{}", uptime(), w, h);
        }
    }

    /// Rendu de la taskbar basse (1d.tb — maquette profil classique) :
    /// pilule emblème + flamme à gauche, pilules à libellés par fenêtre
    /// (coins arrondis AA, liseré ambre si activée), ligne d'état
    /// (heure + date) à droite. Journal : jeton « taskbar : rendu ».
    fn draw_taskbar(&mut self) {
        let Some(taskbar) = self.taskbar.clone() else {
            return;
        };
        let w = self.tb_width;
        let h = TASKBAR_H;
        if w == 0 || h == 0 {
            return;
        }
        self.ensure_pool(w as i32, h as i32);
        let stride = w as i32 * 4;
        let (buffer, canvas) = self
            .pool
            .create_buffer(w as i32, h as i32, stride, wl_shm::Format::Argb8888)
            .expect("création du buffer de taskbar");
        if !self.taskbar_visible {
            // Profil macOS-like (étape 3) : la taskbar n'existe pas. La
            // surface reste mappée — elle revient au SIGHUP si le profil
            // change — mais elle est invisible : buffer entièrement
            // transparent et région d'entrée vide (les clics traversent
            // vers les fenêtres, cf. apply_taskbar).
            canvas.fill(0);
            taskbar.wl_surface().damage_buffer(0, 0, w as i32, h as i32);
            buffer
                .attach_to(taskbar.wl_surface())
                .expect("attach taskbar");
            taskbar.commit();
            return;
        }
        let items: Vec<TbItem> = self
            .entries
            .iter()
            .map(|e| TbItem {
                app_id: e.app_id.clone(),
                activated: e.activated,
                minimized: e.minimized,
            })
            .collect();
        let menu_open = self.menu.is_some();
        paint_taskbar(
            canvas,
            w as i32,
            h as i32,
            &items,
            menu_open,
            menu_open && self.menu_search_mode,
        );
        taskbar.wl_surface().damage_buffer(0, 0, w as i32, h as i32);
        buffer
            .attach_to(taskbar.wl_surface())
            .expect("attach taskbar");
        taskbar.commit();
        let focus = self
            .entries
            .iter()
            .position(|e| e.activated)
            .map(|i| i.to_string())
            .unwrap_or_else(|| "-".into());
        let minimized = self.entries.iter().filter(|e| e.minimized).count();
        eprintln!(
            "{PROG}: [{:.3}] taskbar : rendu {} bouton(s) focus={} min={}",
            uptime(),
            self.entries.len(),
            focus,
            minimized
        );
    }

    /// Applique la visibilité courante de la taskbar : zone exclusive
    /// (les fenêtres récupèrent la bande de 24 px quand elle est masquée)
    /// et région d'entrée (les clics traversent une taskbar masquée).
    /// Le commit déclenche l'arrange du compositor, qui renvoie un
    /// configure — le redessin part de là.
    fn apply_taskbar(&mut self) {
        let Some(taskbar) = self.taskbar.clone() else {
            return;
        };
        if self.taskbar_visible {
            taskbar.set_exclusive_zone(TASKBAR_H as i32);
            // `None` = région infinie (toute la surface prend les clics).
            taskbar.wl_surface().set_input_region(None);
            self.empty_region = None;
        } else {
            taskbar.set_exclusive_zone(0);
            let region = match self.empty_region.take() {
                Some(r) => r,
                None => Region::new(&self.compositor).expect("région d'entrée vide"),
            };
            // Région créée sans rectangle : entièrement vide (aucune entrée).
            taskbar
                .wl_surface()
                .set_input_region(Some(region.wl_region()));
            self.empty_region = Some(region);
        }
        taskbar.commit();
    }

    /// Applique la hauteur de barre du profil (planches 2026 : 26 px
    /// macOS-like, 36 px Tiling, 24 px sinon) : taille demandée et zone
    /// exclusive suivent le profil à chaud. Le commit déclenche le
    /// configure du compositor, qui renvoie vers le redessin.
    fn apply_bar(&mut self) {
        let h = bar_h(self.profile);
        self.bar.set_size(0, h);
        self.bar.set_exclusive_zone(h as i32);
        self.bar.commit();
    }

    /// Rechargement au SIGHUP (étape 3) : le compositor applique le nouveau
    /// profil, le panel suit — thème ([theme]) et visibilité de la taskbar
    /// (profil macOS-like : masquée). Journal : jeton « taskbar : masquée ».
    /// Taille de sortie (v0.7) : le verre aligne son flou sur le fond
    /// d'écran à la position écran de chaque surface. Un changement de
    /// taille reconstruit le kit et redessine barre et taskbar.
    fn note_output(&mut self, qh: &QueueHandle<Self>, output: &wl_output::WlOutput) {
        let Some(info) = self.output_state.info(output) else {
            return;
        };
        let size = info
            .logical_size
            .or_else(|| info.modes.iter().find(|m| m.current).map(|m| m.dimensions));
        if let Some((w, h)) = size {
            if GLASS.set_screen(w, h) && glass_kit().is_some() {
                self.draw_bar(qh);
                self.draw_taskbar();
            }
        }
    }

    fn reload_config(&mut self, qh: &QueueHandle<Self>) {
        let (cfg, src) = yaor_config::DesktopConfig::load();
        init_theme(&cfg, src.as_deref());
        let profile = match cfg.profile.name {
            Some(p) => p.as_str(),
            None => "aucun",
        };
        // Profil élu (rendu de la barre par variante) : mis à jour avant
        // la visibilité — c'est LUI qui décide du variant dessiné par
        // draw_bar et du profil présélectionné dans le dialog. Sans
        // cette ligne, un « profile set » à chaud laisse la barre dans
        // l'ancienne variante (leçon QA du dialog v0.6).
        if self.profile != cfg.profile.name {
            self.profile = cfg.profile.name;
            // Hauteur de barre par profil (maquettes 2026) : la taille et
            // la zone exclusive suivent la bascule à chaud.
            self.apply_bar();
        }
        // Barre haute (étape macOS-like) : absente du profil classique
        // (design Classique.png — la pilule emblème de la taskbar ouvre
        // le volet) ; présente dans les autres profils.
        let bar = cfg.profile.name != Some(yaor_config::Profile::Classic);
        if bar != self.bar_visible {
            self.bar_visible = bar;
            eprintln!(
                "{PROG}: [{:.3}] barre : {} (profil {profile})",
                uptime(),
                if bar { "affichée" } else { "masquée" }
            );
        }
        let visible = taskbar_visible(cfg.profile.name);
        if visible != self.taskbar_visible {
            self.taskbar_visible = visible;
            eprintln!(
                "{PROG}: [{:.3}] taskbar : {} (profil {profile})",
                uptime(),
                if visible { "affichée" } else { "masquée" }
            );
            self.apply_taskbar();
        } else {
            eprintln!(
                "{PROG}: [{:.3}] rechargement : profil {profile}, taskbar inchangée",
                uptime()
            );
        }
        // Indicateurs d'espaces (étape 3) : profil tiling seul — la
        // visibilité suit le profil au même titre que la taskbar.
        let ws_visible = cfg.profile.name == Some(yaor_config::Profile::Tiling);
        if ws_visible != self.workspace_visible {
            self.workspace_visible = ws_visible;
            eprintln!(
                "{PROG}: [{:.3}] espaces : indicateurs {} (profil {profile})",
                uptime(),
                if ws_visible { "affichés" } else { "masqués" }
            );
        }
        self.draw_bar(qh);
        self.draw_taskbar();
    }

    /// Clic sur un bouton de la taskbar : restauration (si minimisée)
    /// puis activation — via le protocole foreign-toplevel (1b.c).
    /// Le groupe est centré : la position de la première icône vient du
    /// dernier rendu (`TB_APPS_X`).
    /// Index de l'entrée de taskbar sous l'abscisse `x` (None hors
    /// icône) — partagé par le clic gauche (activation) et le clic
    /// droit (JumpList, planche `classique/03`).
    fn taskbar_idx_at(&self, x: i32) -> Option<usize> {
        let apps_x = TB_APPS_X.load(std::sync::atomic::Ordering::Relaxed);
        if apps_x < 0 || x < apps_x {
            return None;
        }
        let rel = x - apps_x;
        let idx = rel / TB_BTN_STEP as i32;
        if rel % TB_BTN_STEP as i32 >= TB_BTN_W as i32 {
            return None;
        }
        if idx < 0 || idx as usize >= self.entries.len() {
            return None;
        }
        Some(idx as usize)
    }

    fn taskbar_click(&mut self, x: u32) {
        let Some(idx) = self.taskbar_idx_at(x as i32) else {
            eprintln!("{PROG}: [{:.3}] taskbar : clic hors icône x={x}", uptime());
            return;
        };
        let Some(seat) = self.seat_object.clone() else {
            eprintln!("{PROG}: [{:.3}] taskbar : seat absent", uptime());
            return;
        };
        let Some(entry) = self.entries.get(idx as usize) else {
            eprintln!(
                "{PROG}: [{:.3}] taskbar : entree absente idx={idx}",
                uptime()
            );
            return;
        };
        // Windows 11 : cliquer l'application DÉJÀ ACTIVE la minimise.
        if entry.activated && !entry.minimized {
            entry.handle.set_minimized();
            eprintln!(
                "{PROG}: [{:.3}] taskbar : minimisation envoyee idx={idx}",
                uptime()
            );
            return;
        }
        if entry.minimized {
            entry.handle.unset_minimized();
            eprintln!(
                "{PROG}: [{:.3}] taskbar : restauration envoyee idx={idx}",
                uptime()
            );
        }
        entry.handle.activate(&seat);
        eprintln!(
            "{PROG}: [{:.3}] taskbar : activation envoyee idx={idx}",
            uptime()
        );
    }

    fn close_menu(&mut self) {
        if let Some(menu) = self.menu.take() {
            // Destruction des objets wayland : le compositor reçoit
            // layer_destroyed et démappe la couche (retour du clavier
            // aux fenêtres à la prochaine touche).
            drop(menu);
            eprintln!("{PROG}: [{:.3}] menu fermé", uptime());
        }
        // La recherche et le sous-menu power ne survivent pas à une
        // réouverture (comme Windows 11 : volet neuf à chaque ouverture).
        self.search.clear();
        self.menu_search_mode = false;
        self.menu_all = false;
        self.power_open = false;
        self.menu_anim = None;
        // La taskbar reflète l'état du volet (indicateur Démarrer /
        // recherche) : la repeindre à la fermeture.
        self.draw_taskbar();
    }

    /// Redessine le volet menu ouvert (recherche, sous-menu power, pas de
    /// l'animation d'ouverture).
    fn redraw_menu(&mut self, qh: &QueueHandle<Self>) {
        if let Some(menu) = self.menu.clone() {
            self.draw_menu(&menu, qh);
        }
    }

    /// Lance une application du catalogue `.desktop` : la commande
    /// `Exec=` est scindée en binaire + arguments (field codes déjà
    /// retirés par `yaor_assets::apps`), puis le volet se referme.
    fn launch_catalog_app(&mut self, app: &yaor_assets::AppEntry) {
        let mut words = app.exec.split_whitespace();
        if let Some(bin) = words.next() {
            let args: Vec<&str> = words.collect();
            self.launch_args(bin, &args);
        }
        self.close_menu();
    }

    // ------------------------------------------------------------------
    // Dialog « Profils de bureau » (étape macOS-like — le cœur
    // « Caméléon » du design) : overlay centré, trois cartes, Annuler /
    // Appliquer. Appliquer écrit `[profile]` via `yaor-ctl profile set`
    // (le compositor relaie le SIGHUP au panel et au dock — rechargement
    // à chaud, cf. launcher.rs).
    // ------------------------------------------------------------------

    fn close_dialog(&mut self) {
        if let Some(dlg) = self.dialog.take() {
            drop(dlg);
            eprintln!("{PROG}: [{:.3}] dialog profils fermé", uptime());
        }
    }

    fn open_dialog(&mut self, qh: &QueueHandle<Self>) {
        if self.dialog.is_some() {
            return;
        }
        // Carte sélectionnée = profil courant. Sans profil élu, la carte
        // en tête (Classique) est présélectionnée : macOS-like ne doit
        // jamais apparaître comme choix par défaut d'un bureau vierge.
        self.dialog_sel = match self.profile {
            Some(yaor_config::Profile::Classic) => 0,
            Some(yaor_config::Profile::Macos) => 1,
            Some(yaor_config::Profile::Tiling) => 2,
            None => 0,
        };
        let surface = self.compositor.create_surface(qh);
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Overlay,
            Some("yaor-panel-dialog"),
            None,
        );
        // Centrage : PAS d'ancrage d'arête du tout — la LayerMap du
        // compositor (Smithay desktop/wayland/layer.rs) centre une
        // surface non ancrée et respecte la taille fixe ; ancrée aux
        // quatre bords, elle ÉCRASE la taille demandée (la surface
        // s'étale sur toute la sortie — leçon QA du dialog v0.6).
        layer.set_anchor(Anchor::empty());
        layer.set_size(DLG_W, DLG_H);
        layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        layer.commit();
        eprintln!("{PROG}: [{:.3}] dialog profils ouvert", uptime());
        self.dialog = Some(layer);
    }

    /// Rendu du dialog (design macOS-like.png) : titre « Profil de
    /// bureau », sous-titre, trois cartes (vignette + nom + sous-titre,
    /// badge **Actif**), boutons Annuler / Appliquer.
    fn draw_dialog(&mut self, layer: &LayerSurface) {
        let (w, h) = (DLG_W as i32, DLG_H as i32);
        self.ensure_pool(DLG_W as i32, DLG_H as i32);
        let stride = w * 4;
        let (buffer, canvas) = self
            .pool
            .create_buffer(w, h, stride, wl_shm::Format::Argb8888)
            .expect("création du buffer du dialog");
        {
            if glass_kit().is_some() {
                // Verre : dialog centré (anchor vide) — origine écran.
                let (sw, sh) = screen();
                paint_bg(canvas, w, h, ((sw - w) / 2, (sh - h) / 2), th_radius() + 4);
            } else {
                fill_rect(canvas, w, h, 0, 0, w, h, th().panel_bg);
                // Cadre du dialog (liseré ambre) — maquette 2026 : rounded 18.
                fill_rrect(
                    canvas,
                    w,
                    h,
                    0,
                    0,
                    DLG_W as i32,
                    DLG_H as i32,
                    18,
                    th().accent,
                );
                fill_rrect(
                    canvas,
                    w,
                    h,
                    1,
                    1,
                    DLG_W as i32 - 2,
                    DLG_H as i32 - 2,
                    17,
                    th().panel_bg,
                );
            }
            // Entête : pastilles feux tricolores + titre centré.
            fill_circle(canvas, w, h, 26, 18, 5, th().accent);
            fill_circle(canvas, w, h, 46, 18, 5, th().accent_dark);
            fill_circle(canvas, w, h, 66, 18, 5, th().button_bg);
            let title = "Profils de bureau";
            let tw = text::text_width(title, 12, Weight::Regular);
            text::draw_text(
                canvas,
                w,
                h,
                title,
                (w - tw) / 2,
                12,
                12,
                Weight::Regular,
                th().text_fg,
            );
            // Corps : grand titre + sous-titre.
            text::draw_text(
                canvas,
                w,
                h,
                "Profil de bureau",
                24,
                52,
                17,
                Weight::Bold,
                th().text_fg,
            );
            text::draw_text(
                canvas,
                w,
                h,
                "Choisissez l'organisation des fenêtres. Le cœur du bureau reste identique.",
                24,
                80,
                11,
                Weight::Regular,
                th().text_gray,
            );
            // Cartes.
            for (i, (name, sub)) in DLG_TITLES.iter().zip(DLG_SUBTITLES.iter()).enumerate() {
                let x = DLG_CARD_X + i as i32 * DLG_CARD_STEP;
                let y = DLG_CARD_Y;
                let selected = i == self.dialog_sel;
                let active = self.profile == yaor_config::Profile::from_index(i);
                let border = if selected {
                    th().accent
                } else {
                    th().rest_border()
                };
                fill_rrect(canvas, w, h, x, y, DLG_CARD_W, DLG_CARD_H, 12, border);
                fill_rrect(
                    canvas,
                    w,
                    h,
                    x + 1,
                    y + 1,
                    DLG_CARD_W - 2,
                    DLG_CARD_H - 2,
                    11,
                    th().panel_bg,
                );
                // Vignette : silhouette de chaque profil (fenêtres).
                let vx = x + 12;
                let vy = y + 12;
                let vw = DLG_CARD_W - 24;
                let vh = 130;
                fill_rrect(canvas, w, h, vx, vy, vw, vh, 8, th().button_bg);
                match i {
                    0 => {
                        // Classique : deux fenêtres flottantes.
                        fill_rrect(canvas, w, h, vx + 14, vy + 16, 70, 44, 4, th().text_gray);
                        fill_rrect(
                            canvas,
                            w,
                            h,
                            vx + 58,
                            vy + 34,
                            76,
                            50,
                            4,
                            if active { th().accent } else { th().text_fg },
                        );
                    }
                    1 => {
                        // macOS-like : fenêtre + dock.
                        fill_rrect(
                            canvas,
                            w,
                            h,
                            vx + 20,
                            vy + 14,
                            84,
                            54,
                            4,
                            if active { th().accent } else { th().text_fg },
                        );
                        fill_rrect(
                            canvas,
                            w,
                            h,
                            vx + 46,
                            vy + vh - 26,
                            40,
                            12,
                            6,
                            th().text_gray,
                        );
                    }
                    _ => {
                        // Tiling : maître + pile.
                        fill_rrect(
                            canvas,
                            w,
                            h,
                            vx + 12,
                            vy + 12,
                            62,
                            vh - 24,
                            4,
                            if active { th().accent } else { th().text_fg },
                        );
                        fill_rrect(canvas, w, h, vx + 80, vy + 12, 40, 42, 4, th().text_gray);
                        fill_rrect(canvas, w, h, vx + 80, vy + 60, 40, 42, 4, th().text_gray);
                    }
                }
                // Badge Actif (pilule ambre en haut à droite).
                if active {
                    let bw = text::text_width("Actif", 9, Weight::Bold) + 12;
                    fill_pill(
                        canvas,
                        w,
                        h,
                        x + DLG_CARD_W - bw - 10,
                        y + 6,
                        bw,
                        18,
                        th().accent,
                    );
                    text::draw_text(
                        canvas,
                        w,
                        h,
                        "Actif",
                        x + DLG_CARD_W - bw + 1,
                        y + 10,
                        9,
                        Weight::Bold,
                        th().panel_bg,
                    );
                }
                // Nom + sous-titre.
                text::draw_text(
                    canvas,
                    w,
                    h,
                    name,
                    x + 12,
                    y + 154,
                    13,
                    Weight::Bold,
                    th().text_fg,
                );
                text::draw_text(
                    canvas,
                    w,
                    h,
                    sub,
                    x + 12,
                    y + 176,
                    10,
                    Weight::Regular,
                    th().text_gray,
                );
            }
            // Boutons bas-droite : socle commun (secondaire / primaire) —
            // mêmes rects que le test de clic (`dialog_button_rects`).
            let (annuler, appliquer) = dialog_button_rects();
            {
                let mut p = CpuPainter::new_premul(canvas, w, h);
                let theme = th();
                yaor_ui::widgets::button(
                    &mut p,
                    &theme,
                    yaor_ui::widgets::ButtonKind::Secondary,
                    yaor_ui::widgets::ButtonState::Rest,
                    "Annuler",
                    annuler.x,
                    annuler.y,
                );
                yaor_ui::widgets::button(
                    &mut p,
                    &theme,
                    yaor_ui::widgets::ButtonKind::Primary,
                    yaor_ui::widgets::ButtonState::Rest,
                    "Appliquer",
                    appliquer.x,
                    appliquer.y,
                );
            }
        }
        layer.wl_surface().damage_buffer(0, 0, w, h);
        buffer.attach_to(layer.wl_surface()).expect("attach dialog");
        layer.commit();
        eprintln!(
            "{PROG}: [{:.3}] dialog profils : rendu {}x{}",
            uptime(),
            w,
            h
        );
    }

    /// Applique le profil sélectionné : `yaor-ctl profile set <nom>`
    /// (écrit la config puis réveille le compositor — SIGHUP relayé
    /// aux clients, cf. launcher.rs). Puis referme le dialog.
    fn apply_profile(&mut self) {
        let name = DLG_PROFILES[self.dialog_sel.min(2)];
        match Command::new("yaor-ctl")
            .arg("profile")
            .arg("set")
            .arg(name)
            .spawn()
        {
            Ok(child) => eprintln!(
                "{PROG}: [{:.3}] profil : application « {} » (yaor-ctl pid {})",
                uptime(),
                name,
                child.id()
            ),
            Err(e) => eprintln!(
                "{PROG}: [{:.3}] profil : échec lancement yaor-ctl : {e}",
                uptime()
            ),
        }
        self.close_dialog();
    }

    fn open_menu(&mut self, qh: &QueueHandle<Self>) {
        self.open_menu_mode(qh, false);
    }

    fn open_menu_mode(&mut self, qh: &QueueHandle<Self>, search_mode: bool) {
        if self.menu.is_some() {
            return;
        }
        self.menu_search_mode = search_mode;
        let surface = self.compositor.create_surface(qh);
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Overlay,
            Some("yaor-panel-menu"),
            None,
        );
        // Volet du profil classique : ancré en BAS, centré au-dessus de la
        // taskbar (Windows 11). Sans ancre latérale, la LayerMap du
        // compositor centre horizontalement ; la zone exclusive de la
        // taskbar est déjà soustraite par la layer map (même mécanisme
        // que la barre haute). Signature sctk : set_margin(top, right,
        // bottom, left).
        layer.set_anchor(Anchor::BOTTOM);
        layer.set_margin(0, 0, MENU_GAP, 0);
        layer.set_size(MENU_W, MENU_H);
        // Clavier exclusif pendant l'ouverture : les touches sont
        // routées au volet par le compositor (Escape referme — preuve
        // du routage clavier layer-shell de l'étape 1).
        layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        layer.commit();
        eprintln!(
            "{PROG}: [{:.3}] menu ouvert{}",
            uptime(),
            if search_mode { " (recherche)" } else { "" }
        );
        // L'animation d'ouverture court depuis l'ouverture (premier rendu
        // au configure) ; `anim_ms = 0` la coupe sans rien dessiner d'autre.
        self.menu_anim = Some(std::time::Instant::now());
        self.menu = Some(layer);
        // Reflet de l'état ouvert sur la taskbar (Démarrer / recherche).
        self.draw_taskbar();
        // Les deux surfaces sont exclusives au clavier : l'une ferme
        // l'autre (jamais superposées).
        self.close_jumplist();
    }

    /// JumpList (planche `classique/03`) : volet 300 px au-dessus de
    /// l'icône `idx` de la taskbar — « Nouvelle fenêtre » (si l'app est
    /// au catalogue) puis les fenêtres ouvertes de cette application.
    /// Un second clic droit sur la même icône la replie.
    fn open_jumplist(&mut self, qh: &QueueHandle<Self>, idx: usize, icon_x: i32) {
        if let Some(open_idx) = self.jumplist_open_idx() {
            if open_idx == idx {
                self.close_jumplist();
                return;
            }
            self.close_jumplist();
        }
        let Some(entry) = self.entries.get(idx) else {
            return;
        };
        let app_id = entry.app_id.clone();
        let app_label = self
            .apps
            .iter()
            .find(|a| a.id == app_id)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| app_label_from_app_id(&app_id));
        let mut rows: Vec<(JlRow, String)> = Vec::new();
        if self.apps.iter().any(|a| a.id == app_id) {
            rows.push((JlRow::NewWindow, "Nouvelle fenêtre".to_string()));
        }
        for (i, e) in self.entries.iter().enumerate() {
            if e.app_id == app_id {
                let title = if e.title.is_empty() {
                    app_label.clone()
                } else {
                    e.title.clone()
                };
                rows.push((JlRow::Window(i), title));
            }
        }
        if rows.is_empty() {
            return;
        }
        // Position : centré sur l'icône, borné dans l'écran.
        let (sw, _) = screen();
        let w = JUMPLIST_W;
        let x = (icon_x + TB_BTN_W as i32 / 2 - w / 2).clamp(8, sw - w - 8);
        let h = jumplist_height(&rows);
        self.jumplist_rows = rows;
        self.jumplist_app = app_label;
        self.jumplist_app_id = app_id;
        self.jumplist_x = x;
        let surface = self.compositor.create_surface(qh);
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Overlay,
            Some("yaor-panel-jumplist"),
            None,
        );
        // Ancré BAS + GAUCHE : la marge gauche place le volet au-dessus
        // de l'icône (la zone exclusive de la taskbar est soustraite par
        // la layer map, d'où la marge basse TASKBAR_H + MENU_GAP).
        layer.set_anchor(Anchor::BOTTOM | Anchor::LEFT);
        layer.set_margin(0, 0, TASKBAR_H as i32 + MENU_GAP, x);
        layer.set_size(w as u32, h as u32);
        layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        layer.commit();
        eprintln!(
            "{PROG}: [{:.3}] jumplist ouverte idx={idx} x={x} h={h}",
            uptime()
        );
        self.jumplist_idx = Some(idx);
        self.jumplist = Some(layer);
        self.close_menu();
    }

    /// Index de l'entrée visée par la JumpList ouverte (None si fermée).
    fn jumplist_open_idx(&self) -> Option<usize> {
        self.jumplist.is_some().then_some(self.jumplist_idx?)
    }

    fn close_jumplist(&mut self) {
        if self.jumplist.take().is_some() {
            self.jumplist_idx = None;
            self.jumplist_rows.clear();
            self.jumplist_app.clear();
            self.jumplist_app_id.clear();
            eprintln!("{PROG}: [{:.3}] jumplist fermée", uptime());
        }
    }

    /// Rendu du volet JumpList ouvert (buffer dédié, sans animation :
    /// le planche ne fixe pas de durée pour ce volet).
    fn draw_jumplist(&mut self, layer: &LayerSurface) {
        let rows = self.jumplist_rows.clone();
        let w = JUMPLIST_W;
        let h = jumplist_height(&rows);
        self.ensure_pool(w, h);
        let stride = w * 4;
        let (buffer, canvas) = self
            .pool
            .create_buffer(w, h, stride, wl_shm::Format::Argb8888)
            .expect("création du buffer jumplist");
        let (_, sh) = screen();
        let origin = (self.jumplist_x, sh - TASKBAR_H as i32 - MENU_GAP - h);
        paint_jumplist(canvas, w, h, &self.jumplist_app, &rows, origin);
        layer.wl_surface().damage_buffer(0, 0, w, h);
        buffer
            .attach_to(layer.wl_surface())
            .expect("attach jumplist");
        layer.commit();
        eprintln!("{PROG}: [{:.3}] jumplist : rendu {}x{}", uptime(), w, h);
    }

    /// Lance une app de démo du menu (env hérité : WAYLAND_DISPLAY,
    /// DISPLAY — le compositor et Xwayland servent les clients).
    #[allow(dead_code)] // 1d.menu : tuiles visuelles — câblage au fil
                        // des apps YAOR internes réelles (étape ultérieure).
    fn launch(&self, bin: &str) {
        self.launch_args(bin, &[]);
    }

    fn launch_args(&self, bin: &str, args: &[&str]) {
        eprintln!(
            "{PROG}: [{:.3}] lancement {bin} {} demandé (fork…)",
            uptime(),
            args.join(" ")
        );
        match Command::new(bin).args(args).spawn() {
            Ok(child) => eprintln!(
                "{PROG}: [{:.3}] lancement {bin} {} (pid {})",
                uptime(),
                args.join(" "),
                child.id()
            ),
            Err(e) => eprintln!(
                "{PROG}: [{:.3}] échec lancement {bin} {} : {e}",
                uptime(),
                args.join(" ")
            ),
        }
    }
}

// ---------------------------------------------------------------------------
// Handlers sctk
// ---------------------------------------------------------------------------

impl CompositorHandler for Panel {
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
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        _time: u32,
    ) {
        // Animation d'ouverture du volet : un redessin par frame callback
        // (chaîne demandée par `draw_menu`) — la chaîne s'arrête d'elle-
        // même quand la progression atteint 1.
        let animating = self
            .menu
            .as_ref()
            .is_some_and(|m| m.wl_surface() == surface)
            && menu_progress(
                self.menu_anim,
                *MENU_ANIM_MS.read().expect("anim verrouillée"),
            ) < 1.0;
        if animating {
            self.redraw_menu(qh);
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

impl OutputHandler for Panel {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        self.note_output(qh, &output);
    }

    fn update_output(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        self.note_output(qh, &output);
    }

    fn output_destroyed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }
}

impl LayerShellHandler for Panel {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
        eprintln!("{PROG}: couche fermée par le compositor");
        self.exit = true;
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        if layer.wl_surface() == self.bar.wl_surface() {
            // Barre : largeur attribuée par le compositor (ancrée
            // gauche+droite, largeur demandée 0 = pleine largeur).
            self.width = if configure.new_size.0 == 0 {
                1280
            } else {
                configure.new_size.0
            };
            self.height = if configure.new_size.1 == 0 {
                bar_h(self.profile)
            } else {
                configure.new_size.1
            };
            eprintln!(
                "{PROG}: [{:.3}] barre configurée {}x{}",
                uptime(),
                self.width,
                self.height
            );
            if !self.configured {
                self.configured = true;
            }
            self.draw_bar(qh);
        } else if Some(layer.wl_surface()) == self.taskbar.as_ref().map(|t| t.wl_surface()) {
            // Taskbar : pleine largeur (ancrée bas gauche+droite).
            self.tb_width = if configure.new_size.0 == 0 {
                1280
            } else {
                configure.new_size.0
            };
            eprintln!(
                "{PROG}: [{:.3}] taskbar configuree {}x{}",
                uptime(),
                self.tb_width,
                configure.new_size.1
            );
            self.draw_taskbar();
        } else if Some(layer.wl_surface()) == self.dialog.as_ref().map(|d| d.wl_surface()) {
            // Dialog « Profils de bureau » : taille demandée (720x470)
            // honorée par la LayerMap — le premier configure déclenche le
            // rendu (les clics dans les cartes redessinent ensuite, cf.
            // PointerHandler ; sans cette branche, le configure du dialog
            // est jeté et la surface reste jamais mappée → invisible à
            // l'écran bien que son input soit routé — QA t-yaor-dialog).
            if let Some(dlg) = self.dialog.clone() {
                self.draw_dialog(&dlg);
            }
        } else if Some(layer.wl_surface()) == self.jumplist.as_ref().map(|j| j.wl_surface()) {
            // JumpList : taille demandée honorée → premier rendu.
            if let Some(jl) = self.jumplist.clone() {
                self.draw_jumplist(&jl);
            }
        } else if self.menu.is_some() {
            // Volet menu : taille demandée honorée → premier rendu.
            let (mw, mh) = (configure.new_size.0, configure.new_size.1);
            eprintln!("{PROG}: [{:.3}] menu configuré {}x{}", uptime(), mw, mh);
            if let Some(menu) = self.menu.clone() {
                self.draw_menu(&menu, qh);
            }
        }
    }
}

impl SeatHandler for Panel {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: wl_seat::WlSeat) {
        // Ressource conservée : l'activation foreign-toplevel (taskbar)
        // exige la référence wl_seat (jalon 1b.c).
        self.seat_object = Some(seat);
    }

    fn new_capability(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        // Ressource conservée : l'activation foreign-toplevel (taskbar)
        // exige la référence wl_seat (jalon 1b.c). ATTENTION : new_seat
        // n'est PAS invoqué pour les seats liés par SeatState::new
        // (burst initial — bind_all sans callback), seule la capability
        // arrive — toujours avant tout événement pointeur/clavier.
        self.seat_object = Some(seat.clone());
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            let keyboard = self
                .seat_state
                .get_keyboard(qh, &seat, None)
                .expect("clavier indisponible");
            self.keyboard = Some(keyboard);
        }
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
        if capability == Capability::Keyboard && self.keyboard.is_some() {
            self.keyboard.take().unwrap().release();
        }
        if capability == Capability::Pointer && self.pointer.is_some() {
            self.pointer.take().unwrap().release();
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for Panel {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _surface: &wl_surface::WlSurface,
        _: u32,
        _: &[u32],
        _keysyms: &[Keysym],
    ) {
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _surface: &wl_surface::WlSurface,
        _: u32,
    ) {
    }

    fn press_key(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        // JumpList ouverte (clavier exclusif) : Échap la replie.
        if self.jumplist.is_some() {
            if event.keysym == Keysym::Escape {
                self.close_jumplist();
            }
            return;
        }
        // Menu ouvert (clavier exclusif) : saisie de la recherche,
        // Entrée lance le premier résultat, Échap dépile (sous-menu
        // power → recherche → fermeture).
        if self.menu.is_none() {
            return;
        }
        match event.keysym {
            Keysym::Escape => {
                if self.power_open {
                    self.power_open = false;
                    self.redraw_menu(qh);
                } else if !self.search.is_empty() {
                    self.search.clear();
                    self.redraw_menu(qh);
                } else {
                    self.close_menu();
                }
            }
            Keysym::BackSpace if !self.power_open => {
                if self.search.pop().is_some() {
                    self.redraw_menu(qh);
                }
            }
            Keysym::Return | Keysym::KP_Enter if !self.power_open => {
                // Entrée : lance le premier résultat (catalogue filtré).
                let first = menu_list_apps(&self.apps, &self.search)
                    .first()
                    .map(|app| (*app).clone());
                if let Some(app) = first {
                    self.launch_catalog_app(&app);
                }
            }
            _ if !self.power_open => {
                // Caractères imprimables → recherche (filtrage en direct).
                if let Some(txt) = event.utf8.as_deref() {
                    let printable: String = txt.chars().filter(|c| !c.is_control()).collect();
                    if !printable.is_empty() {
                        self.search.push_str(&printable);
                        self.redraw_menu(qh);
                    }
                }
            }
            _ => {}
        }
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        _event: KeyEvent,
    ) {
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _serial: u32,
        _modifiers: Modifiers,
        _layout: u32,
    ) {
    }
}

impl PointerHandler for Panel {
    fn pointer_frame(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        _pointer: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        use PointerEventKind::*;
        for event in events {
            let (x, y) = event.position;
            if let Some(dlg) = self.dialog.clone() {
                if event.surface == *dlg.wl_surface() {
                    // Dialog profils : cartes (sélection), Annuler,
                    // Appliquer. Fermer par la pastille gauche.
                    if let Press { button, .. } = event.kind {
                        if button == 0x110 {
                            let (xi, yi) = (x as i32, y as i32);
                            if xi < 90 && yi < 40 {
                                self.close_dialog();
                                return;
                            }
                            for (i, &title) in DLG_TITLES.iter().enumerate() {
                                let cx = DLG_CARD_X + i as i32 * DLG_CARD_STEP;
                                if xi >= cx
                                    && xi < cx + DLG_CARD_W
                                    && (DLG_CARD_Y..DLG_CARD_Y + DLG_CARD_H).contains(&yi)
                                {
                                    self.dialog_sel = i;
                                    eprintln!(
                                        "{PROG}: [{:.3}] dialog profils : carte {title} sélectionnée",
                                        uptime()
                                    );
                                    self.draw_dialog(&dlg);
                                    return;
                                }
                            }
                            let (annuler, appliquer) = dialog_button_rects();
                            if annuler.contains((xi, yi)) {
                                eprintln!("{PROG}: [{:.3}] dialog profils : annulé", uptime());
                                self.close_dialog();
                                return;
                            }
                            if appliquer.contains((xi, yi)) {
                                self.apply_profile();
                                return;
                            }
                        }
                    }
                    return;
                }
            } else if event.surface == *self.bar.wl_surface() {
                if let Press { button, .. } = event.kind {
                    if button != 0x110 {
                        continue;
                    }
                    // Tray (cloche, réseau, volume, batterie, heure) : centre de contrôle.
                    if x as i32 >= BAR_TRAY_X.load(std::sync::atomic::Ordering::Relaxed) {
                        eprintln!("{PROG}: [{:.3}] tray : centre de contrôle", uptime());
                        self.launch("yaor-center");
                        continue;
                    }
                    match self.profile {
                        Some(yaor_config::Profile::Macos) => {
                            // Menu « Profils » : dernier de la liste (après
                            // Fichier…Aide) — ouvre le dialog (design
                            // macOS-like).
                            let active = self.active_app_label();
                            let px = Self::mac_menu_x(&active, MAC_MENUS.len() - 1);
                            let w = text::text_width("Profils", 11, Weight::Regular);
                            if x >= px as f64 && x < (px + w + 14) as f64 {
                                self.open_dialog(qh);
                            }
                        }
                        _ => {
                            // Bouton menu historique (profil non élu).
                            if x >= BTN_X as f64
                                && x < (BTN_X + BTN_W) as f64
                                && (4.0..20.0).contains(&y)
                            {
                                if self.menu.is_some() {
                                    self.close_menu();
                                } else {
                                    self.open_menu(qh);
                                }
                            }
                        }
                    }
                    // Indicateurs d'espaces (cliquables — planche
                    // `tiling/02` : pastilles 22 × 22, gouttière 4,
                    // centrées dans la barre).
                    if self.workspace_visible {
                        let py = (self.height as i32 - TWS_TILE) / 2;
                        let (xi, yi) = (x as i32, y as i32);
                        if xi >= WS_X as i32
                            && xi < WS_X as i32 + WS_COUNT as i32 * TWS_PITCH
                            && (py..py + TWS_TILE).contains(&yi)
                        {
                            let idx = ((xi - WS_X as i32) / TWS_PITCH) as usize;
                            eprintln!(
                                "{PROG}: [{:.3}] espaces : clic indicateur {}",
                                uptime(),
                                idx + 1
                            );
                            // Activation par le standard : `activate` sur
                            // le handle, puis `commit` pour que le
                            // compositeur applique la série atomiquement.
                            if let Some(manager) = self.workspace_manager.as_ref() {
                                if let Some(slot) = self
                                    .workspaces
                                    .iter()
                                    .find(|s| s.index == idx && s.activatable)
                                {
                                    slot.handle.activate();
                                    manager.commit();
                                }
                            }
                        }
                    }
                }
            } else if event.surface == *self.taskbar.as_ref().unwrap().wl_surface() {
                if let Press { button, .. } = event.kind {
                    if button == 0x110 {
                        // Bouton « toutes les apps » (grille du groupe
                        // centré) : ouvre/ferme le volet menu en profil
                        // classique.
                        let menu_x = TB_MENU_X.load(std::sync::atomic::Ordering::Relaxed);
                        let search_x = TB_SEARCH_X.load(std::sync::atomic::Ordering::Relaxed);
                        let on_menu = menu_x >= 0
                            && (x as i32) >= menu_x
                            && (x as i32) < menu_x + TB_BTN_W as i32;
                        let on_search = search_x >= 0
                            && (x as i32) >= search_x
                            && (x as i32) < search_x + TB_SEARCH_W as i32;
                        if on_search {
                            eprintln!("{PROG}: [{:.3}] recherche : clic loupe", uptime());
                            if self.menu.is_some() && self.menu_search_mode {
                                self.close_menu();
                            } else if self.menu.is_some() {
                                self.menu_search_mode = true;
                                self.redraw_menu(qh);
                                self.draw_taskbar();
                            } else {
                                self.open_menu_mode(qh, true);
                            }
                        } else if on_menu {
                            if self.menu.is_some() {
                                self.close_menu();
                            } else {
                                self.open_menu(qh);
                            }
                        } else if x as i32 >= TB_TRAY_X.load(std::sync::atomic::Ordering::Relaxed) {
                            eprintln!("{PROG}: [{:.3}] tray : centre de contrôle", uptime());
                            self.launch("yaor-center");
                        } else {
                            self.close_jumplist();
                            self.taskbar_click(x as u32);
                        }
                    } else if button == 0x111 {
                        // Clic droit sur une icône : JumpList 300 px
                        // (planche `classique/03`) au-dessus de l'icône.
                        if let Some(idx) = self.taskbar_idx_at(x as i32) {
                            let apps_x = TB_APPS_X.load(std::sync::atomic::Ordering::Relaxed);
                            let icon_x = apps_x + idx as i32 * TB_BTN_STEP as i32;
                            self.open_jumplist(qh, idx, icon_x);
                        }
                    }
                }
            } else if let Some(jl) = self.jumplist.clone() {
                if event.surface == *jl.wl_surface() {
                    if let Press { button, .. } = event.kind {
                        if button == 0x110 {
                            // Ligne cliquée : « Nouvelle fenêtre » (lancement
                            // catalogue) ou fenêtre (activation). Hors lignes :
                            // repli du volet.
                            let yi = y as i32;
                            let row = if yi >= JUMPLIST_HEADER_H {
                                ((yi - JUMPLIST_HEADER_H) / JUMPLIST_ROW_H) as usize
                            } else {
                                usize::MAX
                            };
                            if let Some(jr) = self.jumplist_rows.get(row).map(|(jr, _)| *jr) {
                                match jr {
                                    JlRow::NewWindow => {
                                        if let Some(app) = self
                                            .apps
                                            .iter()
                                            .find(|a| a.id == self.jumplist_app_id)
                                            .cloned()
                                        {
                                            eprintln!(
                                                "{PROG}: [{:.3}] jumplist : nouvelle fenêtre {}",
                                                uptime(),
                                                app.name
                                            );
                                            self.launch_catalog_app(&app);
                                        }
                                    }
                                    JlRow::Window(i) => {
                                        if let (Some(seat), Some(entry)) =
                                            (self.seat_object.clone(), self.entries.get(i))
                                        {
                                            if entry.minimized {
                                                entry.handle.unset_minimized();
                                            }
                                            entry.handle.activate(&seat);
                                            eprintln!(
                                                "{PROG}: [{:.3}] jumplist : activation idx={i}",
                                                uptime()
                                            );
                                        }
                                    }
                                }
                                self.close_jumplist();
                                return;
                            }
                            self.close_jumplist();
                        } else if button == 0x111 {
                            self.close_jumplist();
                        }
                    }
                    return;
                }
            } else if let Some(menu) = self.menu.clone() {
                if event.surface == *menu.wl_surface() {
                    if let Press { button, .. } = event.kind {
                        if button == 0x110 {
                            let (x, y) = (x as i32, y as i32);
                            // Sous-menu d'alimentation ouvert : prioritaire.
                            // Item = action systemctl réelle ; clic ailleurs
                            // = repli du sous-menu (le menu reste ouvert).
                            if self.power_open {
                                let (px, py, pw, ph) = power_menu_rect();
                                if x >= px && x < px + pw && y >= py && y < py + ph {
                                    let idx = ((y - py - 4) / POWER_ROW_H) as usize;
                                    if let Some((label, action)) = POWER_ITEMS.get(idx) {
                                        eprintln!(
                                            "{PROG}: [{:.3}] menu : power {label} (systemctl {action})",
                                            uptime()
                                        );
                                        self.launch_args("systemctl", &[*action]);
                                        self.close_menu();
                                    }
                                } else {
                                    self.power_open = false;
                                    self.redraw_menu(qh);
                                }
                                return;
                            }
                            // Champ de recherche : clic = mode recherche
                            // actif (la saisie reste native, clavier
                            // exclusif du volet).
                            if win11_look() && (24..MENU_W as i32 - 24).contains(&x)
                                && (18..54).contains(&y)
                            {
                                if !self.menu_search_mode {
                                    self.menu_search_mode = true;
                                    self.redraw_menu(qh);
                                    self.draw_taskbar();
                                }
                                continue;
                            }
                            // Vue « Toutes les applications » (Win11) : clic
                            // sur une ligne de la liste complète = lancement.
                            if win11_look() && self.menu_all && self.search.is_empty() {
                                let bottom = MENU_H as i32 - MENU_FOOTER_H - 8;
                                let y0 = 64;
                                if y >= y0 && y < bottom {
                                    let idx = ((y - y0) / MENU_ROW_H) as usize;
                                    let app = yaor_assets::apps::filter(&self.apps, "")
                                        .into_iter()
                                        .nth(idx)
                                        .cloned();
                                    if let Some(app) = app {
                                        eprintln!(
                                            "{PROG}: [{:.3}] menu : toutes-les-apps {}",
                                            uptime(),
                                            app.name
                                        );
                                        self.launch_catalog_app(&app);
                                        return;
                                    }
                                }
                            }
                            // Bouton « Toutes les applications » (Win11) :
                            // bascule épinglées → liste complète.
                            if win11_look() && self.search.is_empty() && !self.menu_all {
                                let br = all_apps_btn_rect(MENU_W as i32);
                                if br.contains((x, y)) {
                                    eprintln!("{PROG}: [{:.3}] menu : toutes les applications", uptime());
                                    self.menu_all = true;
                                    self.redraw_menu(qh);
                                }
                            }
                            // Grille ÉPINGLÉES : tuiles (même géométrie
                            // que draw_menu), dessinée uniquement quand
                            // la recherche est vide.
                            if !self.search.is_empty() {
                                // Recherche active : seuls les résultats
                                // (ci-dessous) et le footer sont cliquables.
                            } else {
                                let gx = x - MENU_GRID_X;
                                let gy = y - MENU_GRID_Y;
                                let rows = MENU_PINS.len().div_ceil(MENU_COLS as usize) as i32;
                                if gx >= 0
                                    && gy >= 0
                                    && gx < MENU_COLS * MENU_TILE_STEP
                                    && gy < rows * MENU_TILE_PITCH
                                {
                                    let col = gx / MENU_TILE_STEP;
                                    let row = gy / MENU_TILE_PITCH;
                                    let lx = gx - col * MENU_TILE_STEP;
                                    let ly = gy - row * MENU_TILE_PITCH;
                                    if lx < MENU_TILE_W && ly < MENU_TILE_H {
                                        let idx = (row * MENU_COLS + col) as usize;
                                        if let Some((label, _, _)) = MENU_PINS.get(idx) {
                                            eprintln!(
                                                "{PROG}: [{:.3}] menu : tuile {label}",
                                                uptime()
                                            );
                                            match *label {
                                                "Fichiers" => {
                                                    // Gestionnaire de fichiers : rôle `files`
                                                    // de [clients] (yaor-explorer par défaut —
                                                    // ADR-034). C'est un client graphique
                                                    // Wayland : on le lance directement, sans
                                                    // terminal intermédiaire.
                                                    let (cfg, _) =
                                                        yaor_config::DesktopConfig::load();
                                                    let files = cfg
                                                        .clients
                                                        .for_profile(cfg.profile.name)
                                                        .files;
                                                    if files.is_empty() {
                                                        eprintln!(
                                                        "{PROG}: [{:.3}] menu : gestionnaire de fichiers désactivé",
                                                        uptime()
                                                    );
                                                    } else {
                                                        self.launch(&files);
                                                    }
                                                }
                                                "Terminal" => {
                                                    // Le terminal est un rôle de [clients] :
                                                    // yaor-terminal par défaut (ADR-034),
                                                    // surchargeable sans recompiler le panel.
                                                    let (cfg, _) =
                                                        yaor_config::DesktopConfig::load();
                                                    let term = cfg
                                                        .clients
                                                        .for_profile(cfg.profile.name)
                                                        .terminal;
                                                    self.launch(&term)
                                                }
                                                // v0.7 : Réglages (thème, verre) — la tuile
                                                // garde son style sombre (conformité PNG).
                                                "Réglages" => self.launch("yaor-settings"),
                                                "Profils" => {
                                                    self.close_menu();
                                                    self.open_dialog(qh);
                                                    return;
                                                }
                                                _ => {}
                                            }
                                            self.close_menu();
                                            return;
                                        }
                                    }
                                }
                            }
                            // Ligne « Recommandé » : ouvre le fichier dans
                            // le gestionnaire de fichiers (rôle `files`).
                            if self.search.is_empty() && y >= MENU_RECENT_Y {
                                let cap = menu_recent_capacity();
                                let row = ((y - MENU_RECENT_Y) / MENU_ROW_H) as usize;
                                if row < cap {
                                    let recents = recent_files(cap);
                                    if let Some((label, path)) = recents.get(row) {
                                        eprintln!(
                                            "{PROG}: [{:.3}] menu : récent {label}",
                                            uptime()
                                        );
                                        let (cfg, _) = yaor_config::DesktopConfig::load();
                                        let files = cfg.clients.for_profile(cfg.profile.name).files;
                                        if files.is_empty() {
                                            eprintln!(
                                                "{PROG}: [{:.3}] menu : gestionnaire de fichiers désactivé",
                                                uptime()
                                            );
                                        } else {
                                            self.launch_args(&files, &[path]);
                                        }
                                        self.close_menu();
                                        return;
                                    }
                                }
                            }
                            // Liste d'applications (résultats de recherche) :
                            // lancement direct.
                            if let Some(idx) = menu_app_at(&self.apps, &self.search, y) {
                                let app = menu_list_apps(&self.apps, &self.search)[idx].clone();
                                eprintln!(
                                    "{PROG}: [{:.3}] menu : application {}",
                                    uptime(),
                                    app.name
                                );
                                self.launch_catalog_app(&app);
                                return;
                            }
                            // Bouton power : ouvre/replie le sous-menu
                            // d'alimentation (actions réelles, v0.8 lot A).
                            let (pbx, pby, pbw, pbh) = power_button_rect();
                            if x >= pbx && x < pbx + pbw && y >= pby && y < pby + pbh {
                                self.power_open = !self.power_open;
                                eprintln!(
                                    "{PROG}: [{:.3}] menu : power {}",
                                    uptime(),
                                    if self.power_open { "ouvert" } else { "replié" }
                                );
                                self.redraw_menu(qh);
                            }
                        }
                    }
                }
            }
        }
    }
}

impl ShmHandler for Panel {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

// ---------------------------------------------------------------------------
// Foreign-toplevel (jalon 1b.c) : liste des fenêtres publiées par le
// compositor + actions (activate / unset_minimized).
// ---------------------------------------------------------------------------

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for Panel {
    // L'événement toplevel crée un objet (new_id) : la spécialisation
    // event_created_child est OBLIGATOIRE (sinon panic « Missing
    // event_created_child specialization » au premier toplevel) —
    // la macro génère la méthode de trait, DANS le bloc impl.
    wayland_client::event_created_child!(Panel, ZwlrForeignToplevelManagerV1, [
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
                state.entries.push(TaskbarEntry {
                    handle: toplevel,
                    title: String::new(),
                    app_id: String::new(),
                    activated: false,
                    minimized: false,
                });
                eprintln!(
                    "{PROG}: [{:.3}] taskbar : fenetre ajoutee (total={})",
                    uptime(),
                    state.entries.len()
                );
            }
            ManagerEvent::Finished => {
                state.entries.clear();
                state.draw_taskbar();
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtWorkspaceManagerV1, ()> for Panel {
    fn event(
        state: &mut Self,
        _proxy: &ExtWorkspaceManagerV1,
        event: WorkspaceManagerEvent,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            // Nouvel espace : les événements du handle (coordinates,
            // state, capabilities) suivent immédiatement ; l'indice est
            // l'ordre d'arrivée jusqu'à ce que `coordinates` le confirme.
            WorkspaceManagerEvent::Workspace { workspace } => {
                let index = state.workspaces.len();
                state.workspaces.push(WorkspaceSlot {
                    handle: workspace,
                    index,
                    active: false,
                    activatable: false,
                });
            }
            // `done` : la série est complète et cohérente — on en déduit
            // l'espace actif puis on redessine si l'indicateur a changé.
            WorkspaceManagerEvent::Done => {
                let active = state.workspaces.iter().find(|s| s.active).map(|s| s.index);
                if let Some(idx) = active {
                    if state.workspace_current != idx {
                        state.workspace_current = idx;
                        if state.workspace_visible {
                            eprintln!(
                                "{PROG}: [{:.3}] espaces : actif {} (indicateur)",
                                uptime(),
                                idx + 1
                            );
                            state.draw_bar(qh);
                        }
                    }
                }
            }
            WorkspaceManagerEvent::Finished => {
                state.workspaces.clear();
                state.workspace_manager = None;
            }
            _ => {}
        }
    }

    // `workspace_group` (opcode 0) et `workspace` (opcode 1) créent des
    // objets : sans cette spécialisation, wayland-client panique au premier
    // événement du gestionnaire (« Missing event_created_child
    // specialization »). Les données utilisateur restent `()`.
    wayland_client::event_created_child!(Panel, ExtWorkspaceManagerV1, [
        0 => (ExtWorkspaceGroupHandleV1, ()),
        1 => (ExtWorkspaceHandleV1, ()),
    ]);
}

impl Dispatch<ExtWorkspaceGroupHandleV1, ()> for Panel {
    fn event(
        _state: &mut Self,
        _proxy: &ExtWorkspaceGroupHandleV1,
        _event: WorkspaceGroupEvent,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // YAOR n'expose pas la création d'espaces : rien à suivre ici.
    }
}

impl Dispatch<ExtWorkspaceHandleV1, ()> for Panel {
    fn event(
        state: &mut Self,
        proxy: &ExtWorkspaceHandleV1,
        event: WorkspaceEvent,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let Some(slot) = state.workspaces.iter_mut().find(|s| s.handle == *proxy) else {
            return;
        };
        match event {
            // `coordinates` porte l'indice YAOR en entier natif 4 octets.
            WorkspaceEvent::Coordinates { coordinates } => {
                if coordinates.len() == 4 {
                    let idx = u32::from_ne_bytes([
                        coordinates[0],
                        coordinates[1],
                        coordinates[2],
                        coordinates[3],
                    ]) as usize;
                    if idx < WS_COUNT as usize {
                        slot.index = idx;
                    }
                }
            }
            WorkspaceEvent::State { state: flags } => {
                slot.active = matches!(
                    flags,
                    WEnum::Value(flags) if flags.contains(WorkspaceState::Active)
                );
            }
            WorkspaceEvent::Capabilities { capabilities } => {
                slot.activatable = matches!(
                    capabilities,
                    WEnum::Value(caps)
                        if caps.contains(
                            wayland_protocols::ext::workspace::v1::client::
                                ext_workspace_handle_v1::WorkspaceCapabilities::Activate
                        )
                );
            }
            WorkspaceEvent::Removed => {
                state.workspaces.retain(|s| s.handle != *proxy);
                if state.workspace_visible {
                    state.draw_bar(qh);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for Panel {
    fn event(
        state: &mut Self,
        handle: &ZwlrForeignToplevelHandleV1,
        event: ToplevelEvent,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // Tableau d'états : couples (état, valeur) u32 — maximized=0,
        // minimized=1, activated=2.
        const MINIMIZED: u32 = 1;
        const ACTIVATED: u32 = 2;
        let decode = |bytes: &Vec<u8>| -> (bool, bool) {
            let mut min = false;
            let mut act = false;
            for chunk in bytes.as_chunks::<8>().0 {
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
            }
            ToplevelEvent::State { state: bytes } => {
                let (minimized, activated) = decode(&bytes);
                if let Some(e) = state.entries.iter_mut().find(|e| e.handle == *handle) {
                    e.minimized = minimized;
                    e.activated = activated;
                }
            }
            ToplevelEvent::Done => {
                state.draw_taskbar();
            }
            ToplevelEvent::Closed => {
                if let Some(idx) = state.entries.iter().position(|e| e.handle == *handle) {
                    state.entries.remove(idx);
                }
                eprintln!(
                    "{PROG}: [{:.3}] taskbar : fenetre fermee (total={})",
                    uptime(),
                    state.entries.len()
                );
                state.draw_taskbar();
            }
            _ => {}
        }
    }
}

delegate_compositor!(Panel);
delegate_output!(Panel);
delegate_shm!(Panel);
delegate_seat!(Panel);
delegate_keyboard!(Panel);
delegate_pointer!(Panel);
delegate_layer!(Panel);
delegate_registry!(Panel);

impl ProvidesRegistryState for Panel {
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
        "Panneau du bureau YAOR (barre layer-shell + menu d'apps de démo)"
    );
    let _ = writeln!(out, "  --help      affiche cette aide");
    let _ = writeln!(out, "  --version   affiche la version du produit");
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

    // Thème (1e.theme) et emblème (1e.logo) : chargés avant la session
    // — une lecture de configuration et un décodage PNG uniques, la
    // suite du rendu lit la palette et le bitmap en mémoire.
    let cfg = init_assets();
    let taskbar_shown = taskbar_visible(cfg.profile.name);
    // Indicateurs d'espaces (étape 3) : profil tiling seul.
    let workspace_shown = cfg.profile.name == Some(yaor_config::Profile::Tiling);
    // Profil élu (étape 3) : journalisé avant la connexion, donc visible
    // même sans compositor (contrôle de configuration hors session).
    eprintln!(
        "{PROG}: [{:.3}] profil : {} - taskbar {}",
        uptime(),
        match cfg.profile.name {
            Some(p) => p.as_str(),
            None => "aucun",
        },
        if taskbar_shown { "visible" } else { "masquée" }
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

    // Barre : couche Top, ancrée haut + pleine largeur, zone
    // exclusive de hauteur selon le profil (le tiling du compositor se
    // retire de la bande).
    let bar_surface = compositor.create_surface(&qh);
    let bar =
        layer_shell.create_layer_surface(&qh, bar_surface, Layer::Top, Some("yaor-panel"), None);
    bar.set_anchor(Anchor::TOP | Anchor::LEFT | Anchor::RIGHT);
    let bar_height = bar_h(cfg.profile.name);
    bar.set_size(0, bar_height);
    bar.set_exclusive_zone(bar_height as i32);
    bar.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
    // Commit initial sans buffer : déclenche la configure du compositor,
    // qui pilote le premier rendu (modèle simple_layer).
    bar.commit();

    // Taskbar basse : couche Top ancrée bas, zone exclusive TASKBAR_H
    // (la zone utile du compositor se retire les DEUX bandes — jalon
    // 1b.c, maquette profil classique).
    let tb_surface = compositor.create_surface(&qh);
    let taskbar = layer_shell.create_layer_surface(
        &qh,
        tb_surface,
        Layer::Top,
        Some("yaor-panel-taskbar"),
        None,
    );
    taskbar.set_anchor(Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    taskbar.set_size(0, TASKBAR_H);
    // Profil macOS-like (étape 3) : la taskbar n'est pas visible — aucune
    // bande réservée et région d'entrée vide, dès la première configure.
    taskbar.set_exclusive_zone(if taskbar_shown { TASKBAR_H as i32 } else { 0 });
    let empty_region = if taskbar_shown {
        None
    } else {
        let region = Region::new(&compositor).expect("région d'entrée vide");
        taskbar
            .wl_surface()
            .set_input_region(Some(region.wl_region()));
        Some(region)
    };
    taskbar.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
    taskbar.commit();

    // Pool pré-dimensionné pour 2 slots de barre + 1 slot de menu :
    // la croissance d'un SlotPool (set_len + remap mmap + requête
    // wl_shm_pool.resize) a provoqué un décrochage du panel au premier
    // rendu du menu (QA v0.6-étape 1) — on la rend impossible.
    // Pool au maximum des hauteurs par profil (36 en Tiling) : un
    // changement de profil à chaud ne redimensionne jamais le pool.
    let bar_need = 1280 * BAR_H_TILING as usize * 4;
    let menu_need = MENU_W as usize * MENU_H as usize * 4;
    let pool_capacity = 2 * bar_need + menu_need + 2 * bar_need;
    let pool = SlotPool::new(pool_capacity, &shm).expect("création du slot pool");

    let bar_shown = cfg.profile.name != Some(yaor_config::Profile::Classic);
    let mut panel = Panel {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        compositor,
        layer_shell,
        bar,
        bar_visible: bar_shown,
        profile: cfg.profile.name,
        menu: None,
        menu_anim: None,
        jumplist: None,
        jumplist_idx: None,
        jumplist_rows: Vec::new(),
        jumplist_app: String::new(),
        jumplist_app_id: String::new(),
        jumplist_x: 0,
        apps: yaor_assets::applications(),
        search: String::new(),
        menu_search_mode: false,
        menu_all: false,
        power_open: false,
        dialog: None,
        dialog_sel: 0,
        taskbar: Some(taskbar),
        tb_width: 0,
        taskbar_visible: taskbar_shown,
        empty_region,
        foreign_manager: None,
        workspace_manager: None,
        workspaces: Vec::new(),
        workspace_current: 0,
        workspace_visible: workspace_shown,
        entries: Vec::new(),
        seat_object: None,
        pool,
        pool_capacity,
        width: 0,
        height: bar_height,
        configured: false,
        exit: false,
        keyboard: None,
        pointer: None,
    };
    eprintln!("{PROG}: [{:.3}] démarré (version {VERSION})", uptime());

    // Foreign-toplevel : liste des fenêtres + activation/restauration
    // (jalon 1b.c). Le global est publié par le compositor ; absent
    // (compositor ancien) : la taskbar reste vide, non bloquant.
    match panel
        .registry_state
        .bind_one::<ZwlrForeignToplevelManagerV1, Panel, ()>(&qh, 1..=1, ())
    {
        Ok(manager) => panel.foreign_manager = Some(manager),
        Err(e) => eprintln!("{PROG}: foreign-toplevel indisponible : {e:?}"),
    }

    // Espaces de travail (ADR-032) : le compositor publie le standard
    // ext-workspace-v1 (groupes + handles). Absent (compositor sans le
    // protocole) : indicateurs visuels seulement, non bloquant.
    match panel
        .registry_state
        .bind_one::<ExtWorkspaceManagerV1, Panel, ()>(&qh, 1..=1, ())
    {
        Ok(manager) => panel.workspace_manager = Some(manager),
        Err(e) => eprintln!("{PROG}: ext-workspace indisponible : {e:?}"),
    }

    // SIGHUP (étape 3) : le client recharge `desktop.toml` comme le
    // compositor. L'attente surveille le fd Wayland ET le tube du signal
    // (pas de minuterie ni de scrutation) ; sans tube, la boucle reste
    // strictement bloquante comme en v0.5.
    let hup_tube = yaor_config::hup::install();
    // Flush AVANT la première attente : commit initial + bind
    // foreign-toplevel dorment dans le tampon local du socket —
    // `hup::wait` polle un socket silencieux sinon (le configure du
    // compositor n'arrive jamais, la barre reste noire). Le flush du
    // `blocking_dispatch` n'est atteint qu'APRÈS cette attente.
    let _ = conn.flush();
    while !panel.exit {
        if let Some(tube) = hup_tube {
            let wl_fd = conn.backend().poll_fd().as_raw_fd();
            if yaor_config::hup::wait(wl_fd, tube) {
                panel.reload_config(&qh);
                let _ = conn.flush();
            }
        }
        if event_queue.blocking_dispatch(&mut panel).is_err() {
            break;
        }
        // Flush de fin d'itération : les commits des handlers (barre,
        // taskbar, set_size au changement de liste) partent aussitôt —
        // sinon ils dorment dans le tampon local jusqu'à un événement
        // fortuit (leçon t-yaor-dock, partagée avec yaor-dock).
        let _ = conn.flush();
    }
    eprintln!("{PROG}: [{:.3}] arrêt", uptime());
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {

    #[test]
    fn la_date_n_a_pas_de_double_point() {
        let (_, date, long) = clock_text();
        assert!(!date.contains(".."), "date : {date}");
        assert!(!long.contains(".."), "date longue : {long}");
        assert!(long.contains(':'), "l'heure suit la date");
    }

    /// E-02 : l'origine PEINTE du volet doit être sa position ÉCRAN réelle —
    /// centré horizontalement (ancre BOTTOM sans ancre latérale), au-dessus
    /// de la taskbar (zone exclusive + marge) ou du bas de l'écran sinon.
    #[test]
    fn origine_du_volet_egale_a_sa_position_ecran() {
        // Taille d'écran FIXE (hermétique) : `screen()` lit l'état global
        // du verre, reconfiguré en parallèle par le test d'aperçu — la
        // géométrie d'E-02 ne dépend pas de lui.
        let (sw, sh) = (1920i32, 1080i32);
        // Taskbar visible (profil classique).
        let (ox, oy) = menu_origin_at(sw, sh, MENU_W as i32, MENU_H as i32, true);
        assert_eq!(ox, (sw - MENU_W as i32) / 2, "volet centré (E-02)");
        assert_eq!(oy, sh - TASKBAR_H as i32 - MENU_GAP - MENU_H as i32);
        // Sans taskbar (autres profils) : collé au bas, même marge.
        let (ox, oy) = menu_origin_at(sw, sh, MENU_W as i32, MENU_H as i32, false);
        assert_eq!(ox, (sw - MENU_W as i32) / 2);
        assert_eq!(oy, sh - MENU_GAP - MENU_H as i32);
    }

    /// Catalogue factice pour les tests de géométrie du menu.
    fn apps_de_test() -> Vec<yaor_assets::AppEntry> {
        vec![
            yaor_assets::AppEntry {
                id: "yaor-files".into(),
                name: "Fichiers".into(),
                exec: "yaor-explorer".into(),
                icon: None,
            },
            yaor_assets::AppEntry {
                id: "yaor-terminal".into(),
                name: "Terminal".into(),
                exec: "yaor-terminal".into(),
                icon: None,
            },
            yaor_assets::AppEntry {
                id: "yaor-settings".into(),
                name: "Réglages".into(),
                exec: "yaor-settings".into(),
                icon: None,
            },
            yaor_assets::AppEntry {
                id: "firefox".into(),
                name: "Web".into(),
                exec: "firefox".into(),
                icon: None,
            },
        ]
    }

    /// v0.8 lot A : la liste du menu montre le catalogue (recherche vide)
    /// ou les résultats filtrés ; le clic retombe sur la bonne ligne.
    #[test]
    fn liste_du_menu_et_clic_concordent() {
        let _g = WIN11_TEST_LOCK.lock().unwrap();
        let apps = apps_de_test();
        // Recherche vide : pas de liste (sections ÉPINGLÉES + Recommandé,
        // planche `classique/03`) — la sentinelle laisse la zone vide.
        assert_eq!(menu_list_y(""), MENU_H as i32);
        assert_eq!(menu_list_capacity(""), 0);
        assert_eq!(
            menu_app_at(&apps, "", MENU_GRID_Y),
            None,
            "la grille n'est pas une liste"
        );
        // Recherche « terminal » : un seul résultat, sous le champ de recherche.
        let yr = menu_list_y("terminal");
        assert_eq!(yr, 116, "les résultats démarrent sous le champ");
        assert_eq!(menu_list_apps(&apps, "terminal").len(), 1);
        assert_eq!(menu_app_at(&apps, "terminal", yr), Some(0));
        assert_eq!(
            menu_app_at(&apps, "terminal", yr - 1),
            None,
            "au-dessus de la liste"
        );
        // Aucun résultat : la zone ne propose rien.
        assert_eq!(menu_app_at(&apps, "zzz", yr), None);
        // Capacité d'affichage : jamais sous le footer.
        assert!(
            menu_list_capacity("terminal") >= 4,
            "au moins 4 lignes de résultats"
        );
        let bas = yr + (menu_list_apps(&apps, "terminal").len() as i32 - 1) * MENU_ROW_H + MENU_ROW_H;
        assert!(
            bas <= MENU_H as i32 - MENU_FOOTER_H,
            "la liste reste au-dessus du footer"
        );
    }

    /// Planche `classique/03` : grille ÉPINGLÉES de 6 colonnes fixes,
    /// tuiles 72 × 64, icônes 40 ; la grille tient dans le volet au-dessus
    /// de la section « Recommandé ».
    #[test]
    fn grille_epinglees_planche_03() {
        assert_eq!(MENU_W as i32, 620, "volet 620 px (arbitrage 16/12/2026)");
        assert_eq!(MENU_COLS, 6);
        assert_eq!((MENU_TILE_W, MENU_TILE_H, MENU_TILE_ICON), (72, 64, 40));
        // 6 colonnes centrées : marge latérale symétrique.
        let largeur_grille = (MENU_COLS - 1) * MENU_TILE_STEP + MENU_TILE_W;
        let marge = (MENU_W as i32 - largeur_grille) / 2;
        assert_eq!(marge, MENU_GRID_X, "grille centrée");
        // Deux rangées de tuiles au-dessus de « Recommandé », footer exclu.
        let rangées = MENU_PINS.len().div_ceil(MENU_COLS as usize);
        let bas_grille = MENU_GRID_Y + (rangées as i32 - 1) * MENU_TILE_PITCH + MENU_TILE_H;
        assert!(
            bas_grille < MENU_RECENT_LABEL_Y,
            "la grille précède « Recommandé »"
        );
        assert!(
            MENU_RECENT_LABEL_Y < MENU_H as i32 - MENU_FOOTER_H,
            "« Recommandé » au-dessus du footer"
        );
        assert!(menu_recent_capacity() >= 1, "au moins une ligne de récent");
    }

    /// Planche `classique/03` : JumpList de 300 px au clic droit —
    /// hauteur = entête + lignes + marge, libellé d'app lisible.
    #[test]
    fn jumplist_planche_03() {
        let _g = WIN11_TEST_LOCK.lock().unwrap();
        assert_eq!(JUMPLIST_W, 300, "volet 300 px (arbitrage 16/12/2026)");
        let rows = vec![
            (JlRow::NewWindow, "Nouvelle fenêtre".to_string()),
            (JlRow::Window(0), "Fichiers — Documents".to_string()),
        ];
        assert_eq!(
            jumplist_height(&rows),
            JUMPLIST_HEADER_H + 2 * JUMPLIST_ROW_H + 8
        );
        assert_eq!(app_label_from_app_id("org.exemple.editeur"), "Editeur");
        assert_eq!(app_label_from_app_id("yaor-terminal"), "Yaor-terminal");
        // Rendu pur : le volet peint autre chose que du vide.
        let (w, h) = (JUMPLIST_W, jumplist_height(&rows));
        let mut cv = vec![0u8; (w * h * 4) as usize];
        paint_jumplist(&mut cv, w, h, "Fichiers", &rows, (0, 0));
        let opaque = cv.chunks_exact(4).filter(|p| p[3] > 0).count();
        assert!(opaque > (w * h / 2) as usize, "volet peint");
    }

    /// Section « Recommandé » : parsement XBEL minimal (chemins `file://`,
    /// décodage `%20`, doublons ignorés, ordre du fichier conservé).
    #[test]
    fn recommande_xbel() {
        let xbel = concat!(
            "<xbel version=\"1.0\">\n",
            "  <bookmark href=\"file:///home/gerard/Documents/rapport%20final.odt\"><title>rapport</title></bookmark>\n",
            "  <bookmark href=\"file:///home/gerard/Notes.txt\"><title>Notes</title></bookmark>\n",
            "  <bookmark href=\"file:///home/gerard/Documents/rapport%20final.odt\"><title>doublon</title></bookmark>\n",
            "  <bookmark href=\"https://exemple.fr\"><title>hors fichier</title></bookmark>\n",
            "</xbel>",
        );
        let r = parse_recent_xbel(xbel, 5);
        assert_eq!(r.len(), 2, "doublon et URL non-fichier ignorés");
        assert_eq!(
            r[0],
            (
                "rapport final.odt".to_string(),
                "/home/gerard/Documents/rapport final.odt".to_string()
            )
        );
        assert_eq!(r[1].1, "/home/gerard/Notes.txt");
        assert!(parse_recent_xbel(xbel, 1).len() == 1, "borné à max");
        assert!(
            parse_recent_xbel("", 5).is_empty(),
            "XBEL absent : liste vide"
        );
    }

    /// Le sous-menu d'alimentation tient dans le volet et expose trois
    /// actions réelles (pas d'option factice « Verrouiller »).
    #[test]
    fn sous_menu_power_dans_le_volet() {
        let (px, py, pw, ph) = power_menu_rect();
        assert!(px >= 0 && py >= 0);
        assert!(px + pw <= MENU_W as i32);
        assert!(
            py + ph <= MENU_H as i32 - MENU_FOOTER_H,
            "au-dessus du footer"
        );
        assert_eq!(POWER_ITEMS.len(), 3);
        assert_eq!(POWER_ITEMS[2].1, "poweroff");
    }

    /// Rend le menu et la taskbar (VRAI code de dessin) sur le fond d'écran :
    /// `YAOR_PREVIEW_DIR=/tmp/x cargo test -p yaor-panel apercu` écrit les
    /// images ; sans la variable, le test vérifie seulement l'absence de
    /// panique et la présence du contenu.
    #[test]
    fn apercu_menu_et_taskbar_en_verre() {
        let _g = WIN11_TEST_LOCK.lock().unwrap();
        let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/../yaor-assets/assets");
        let (sw, sh) = (1280i32, 720i32);
        let wall_path = format!("{assets}/fond_ecran.png");
        let cfg = yaor_config::presets::glass_braise();
        GLASS.configure(&cfg, &wall_path, true);
        GLASS.set_screen(sw, sh);
        assert!(glass_kit().is_some(), "le verre est actif");
        if let Some(img) =
            yaor_assets::load_image(std::path::Path::new(&format!("{assets}/logo.png")))
        {
            let _ = LOGO_SRC.set(img);
        }

        // fond
        let mut desk = yaor_assets::wallpaper_argb(&wall_path, true, sw as u32, sh as u32)
            .unwrap_or_else(|| vec![24u8; (sw * sh * 4) as usize]);

        // menu
        let (mw, mh) = (MENU_W as i32, MENU_H as i32);
        let demo_apps = vec![
            yaor_assets::AppEntry {
                id: "yaor-files".into(),
                name: "Fichiers".into(),
                exec: "yaor-explorer".into(),
                icon: None,
            },
            yaor_assets::AppEntry {
                id: "yaor-terminal".into(),
                name: "Terminal".into(),
                exec: "yaor-terminal".into(),
                icon: None,
            },
            yaor_assets::AppEntry {
                id: "yaor-settings".into(),
                name: "Réglages".into(),
                exec: "yaor-settings".into(),
                icon: None,
            },
        ];
        let mut menu = vec![0u8; (mw * mh * 4) as usize];
        paint_menu(&mut menu, mw, mh, true, "", &demo_apps, false, false);
        assert!(
            menu[((mh / 2 * mw + mw / 2) * 4 + 3) as usize] == 255,
            "menu opaque au centre"
        );
        // Windows 11 : le volet est centré au-dessus de la taskbar.
        yaor_ui::blit(
            &mut desk,
            sw,
            sh,
            (sw - mw) / 2,
            sh - TASKBAR_H as i32 - MENU_GAP - mh,
            &menu,
            mw,
            mh,
        );

        let mut menu_no_tb = vec![0u8; (mw * mh * 4) as usize];
        paint_menu(&mut menu_no_tb, mw, mh, false, "", &demo_apps, false, false);
        assert_ne!(
            menu, menu_no_tb,
            "le flou du menu suit la présence de la taskbar"
        );

        // taskbar
        let (tw, th_) = (sw, TASKBAR_H as i32);
        let mut tb = vec![0u8; (tw * th_ * 4) as usize];
        let items = vec![
            TbItem {
                app_id: "yaor-files".into(),
                activated: true,
                minimized: false,
            },
            TbItem {
                app_id: "yaor-terminal".into(),
                activated: false,
                minimized: false,
            },
            TbItem {
                app_id: "yaor-settings".into(),
                activated: false,
                minimized: false,
            },
            TbItem {
                app_id: "firefox".into(),
                activated: false,
                minimized: true,
            },
        ];
        paint_taskbar(&mut tb, tw, th_, &items, false, false);
        yaor_ui::blit(&mut desk, sw, sh, 0, sh - th_, &tb, tw, th_);

        // barres hautes (profils macOS-like et tiling)
        for (nom, tiling) in [("macos", false), ("tiling", true)] {
            let (bw, bh) = (sw, BAR_H as i32);
            let mut bar = vec![0u8; (bw * bh * 4) as usize];
            paint_bg(&mut bar, bw, bh, (0, 0), 0);
            draw_emblem(&mut bar, bw, bh, 5, 2, 20);
            if tiling {
                Panel::draw_tilingbar(&mut bar, bw, bh, 1, &[]);
            } else {
                Panel::draw_menubar(&mut bar, bw, bh, "Fichiers");
            }
            assert!(
                BAR_TRAY_X.load(std::sync::atomic::Ordering::Relaxed) < bw - 40,
                "le tray mémorise sa zone cliquable"
            );
            let mut d2 = desk.clone();
            yaor_ui::blit(&mut d2, sw, sh, 0, 0, &bar, bw, bh);
            if let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") {
                let mut out = format!("P6\n{sw} {sh}\n255\n").into_bytes();
                for p in d2.chunks_exact(4) {
                    out.extend_from_slice(&[p[2], p[1], p[0]]);
                }
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(format!("{dir}/panel-bar-{nom}.ppm"), out).unwrap();
            }
        }

        if let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") {
            let mut out = format!("P6\n{sw} {sh}\n255\n").into_bytes();
            for p in desk.chunks_exact(4) {
                out.extend_from_slice(&[p[2], p[1], p[0]]);
            }
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(format!("{dir}/panel-menu-taskbar.ppm"), out).unwrap();

            // États v0.8 lot A : recherche active (« term » → Terminal seul)
            // et sous-menu d'alimentation ouvert.
            for (nom, recherche, power) in [("recherche", "term", false), ("power", "", true)] {
                let mut d = yaor_assets::wallpaper_argb(&wall_path, true, sw as u32, sh as u32)
                    .unwrap_or_else(|| vec![24u8; (sw * sh * 4) as usize]);
                let mut m = vec![0u8; (mw * mh * 4) as usize];
                paint_menu(&mut m, mw, mh, true, recherche, &demo_apps, power, false);
                yaor_ui::blit(
                    &mut d,
                    sw,
                    sh,
                    (sw - mw) / 2,
                    sh - TASKBAR_H as i32 - MENU_GAP - mh,
                    &m,
                    mw,
                    mh,
                );
                let mut tb2 = vec![0u8; (tw * th_ * 4) as usize];
                paint_taskbar(&mut tb2, tw, th_, &items, true, false);
                yaor_ui::blit(&mut d, sw, sh, 0, sh - th_, &tb2, tw, th_);
                let mut out = format!("P6\n{sw} {sh}\n255\n").into_bytes();
                for p in d.chunks_exact(4) {
                    out.extend_from_slice(&[p[2], p[1], p[0]]);
                }
                std::fs::write(format!("{dir}/panel-menu-{nom}.ppm"), out).unwrap();
            }
        }

        // un bureau par thème : le MÊME code de dessin, palette et matière du préset
        if let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") {
            for name in yaor_config::presets::NAMES {
                let cfg = yaor_config::presets::preset(name).unwrap();
                *THEME.write().unwrap() = Theme::from_config(&cfg);
                GLASS.configure(&cfg, &wall_path, true);
                GLASS.set_screen(sw, sh);
                let mut d = yaor_assets::wallpaper_argb(&wall_path, true, sw as u32, sh as u32)
                    .unwrap_or_else(|| vec![24u8; (sw * sh * 4) as usize]);
                let mut menu = vec![0u8; (mw * mh * 4) as usize];
                paint_menu(&mut menu, mw, mh, true, "", &demo_apps, false, false);
                yaor_ui::blit(
                    &mut d,
                    sw,
                    sh,
                    (sw - mw) / 2,
                    sh - TASKBAR_H as i32 - MENU_GAP - mh,
                    &menu,
                    mw,
                    mh,
                );
                let mut tb = vec![0u8; (tw * th_ * 4) as usize];
                paint_taskbar(&mut tb, tw, th_, &items, true, false);
                yaor_ui::blit(&mut d, sw, sh, 0, sh - th_, &tb, tw, th_);
                let mut bar = vec![0u8; (sw * BAR_H as i32 * 4) as usize];
                paint_bg(&mut bar, sw, BAR_H as i32, (0, 0), 0);
                draw_emblem(&mut bar, sw, BAR_H as i32, 5, 2, 20);
                Panel::draw_menubar(&mut bar, sw, BAR_H as i32, "Finder");
                yaor_ui::blit(&mut d, sw, sh, 0, 0, &bar, sw, BAR_H as i32);
                let mut out = format!("P6\n{sw} {sh}\n255\n").into_bytes();
                for p in d.chunks_exact(4) {
                    out.extend_from_slice(&[p[2], p[1], p[0]]);
                }
                std::fs::write(format!("{dir}/preset-{name}.ppm"), out).unwrap();
            }
        }
    }
    use super::*;

    #[test]
    fn taskbar_masquee_hors_profil_classique() {
        use yaor_config::Profile;
        // Profil absent : comportement historique (taskbar présente).
        assert!(taskbar_visible(None));
        assert!(taskbar_visible(Some(Profile::Classic)));
        // Tiling : barre haute seule, la maquette ne montre aucune taskbar.
        assert!(!taskbar_visible(Some(Profile::Tiling)));
        // macOS-like : le dock remplace la taskbar.
        assert!(!taskbar_visible(Some(Profile::Macos)));
    }

    #[test]
    fn hauteur_de_barre_selon_le_profil() {
        use yaor_config::Profile;
        // Planche `tiling/02` (arbitrage 16/12/2026) : barre de menus
        // 26 px (macOS-like), barre supérieure 36 px (Tiling) ; 24 sinon.
        assert_eq!(bar_h(None), 24);
        assert_eq!(bar_h(Some(Profile::Macos)), 26);
        assert_eq!(bar_h(Some(Profile::Tiling)), 36);
        assert_eq!(
            bar_h(Some(Profile::Classic)),
            24,
            "barre masquée : hauteur historique"
        );
    }

    #[test]
    fn ease_out_cubique_borne_et_demarre_vite() {
        assert_eq!(ease_out(-1.0), 0.0);
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert_eq!(ease_out(2.0), 1.0, "borné");
        assert!(ease_out(0.5) > 0.5, "ease-out : démarre vite");
        let mut prev = 0.0;
        for i in 0..=10 {
            let v = ease_out(i as f32 / 10.0);
            assert!(v >= prev, "monotone");
            prev = v;
        }
    }

    #[test]
    fn progression_du_menu_sans_horloge_ou_coupee() {
        assert_eq!(menu_progress(None, 150), 1.0, "pas d'animation");
        assert_eq!(
            menu_progress(Some(std::time::Instant::now()), 0),
            1.0,
            "anim_ms = 0"
        );
        // Départ récent : progression < 1 (le glide démarre à 0).
        let p = menu_progress(Some(std::time::Instant::now()), 600_000);
        assert!(p < 1.0, "progression initiale : {p}");
    }

    #[test]
    fn glissement_decale_et_efface_le_haut() {
        // 2×2 pixels, stride 8 : ligne 0 rouge opaque, ligne 1 verte.
        let mut buf = vec![0u8; 16];
        buf[0..8].copy_from_slice(&[0x00, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0xFF, 0xFF]);
        buf[8..16].copy_from_slice(&[0x00, 0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0xFF]);
        slide_bytes(&mut buf, 8, 1);
        assert_eq!(&buf[0..4], &[0, 0, 0, 0], "haut effacé");
        assert_eq!(&buf[4..8], &[0, 0, 0, 0], "haut effacé (2e pixel)");
        assert_eq!(
            &buf[8..12],
            &[0x00, 0x00, 0xFF, 0xFF],
            "ligne 0 déplacée en bas"
        );
        assert_eq!(
            &buf[12..16],
            &[0x00, 0x00, 0xFF, 0xFF],
            "ligne 0 (2e pixel)"
        );
        // Glissement supérieur à la hauteur : tout effacé, pas de panic.
        slide_bytes(&mut buf, 8, 5);
        assert!(buf.iter().all(|&b| b == 0));
    }

    #[test]
    fn fondu_ne_touche_que_l_alpha() {
        // Pixel Argb8888 : octets B=0x10 G=0x20 R=0x30 A=0xFF.
        let mut buf = vec![0x10, 0x20, 0x30, 0xFF];
        fade_bytes(&mut buf, 0.5);
        assert_eq!(buf, vec![0x10, 0x20, 0x30, 0x80], "alpha 255 × 0,5 = 128");
        fade_bytes(&mut buf, 0.0);
        assert_eq!(buf[3], 0, "fondu total");
        assert_eq!(buf[..3], [0x10, 0x20, 0x30], "RVB intacts");
    }

    #[test]
    fn conversion_civile_d_un_instant_connu() {
        // 2026-11-06T00:00:00Z (date de l'étape 1e) et l'époque UNIX.
        assert_eq!(civil_from_unix(1_793_923_200), (2026, 11, 6, 0, 0));
        assert_eq!(civil_from_unix(0), (1970, 1, 1, 0, 0));
        // Fin de journée : les minutes ne débordent pas sur l'heure.
        assert_eq!(civil_from_unix(86_399), (1970, 1, 1, 23, 59));
    }

    /// Sérialise les tests qui basculent `WIN11_LOOK` (statut global du
    /// look Windows 11) : sans verrou, un test voisin qui peint le menu,
    /// la taskbar ou la JumpList lirait le mauvais chemin de rendu.
    static WIN11_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Rendu Windows 11 neutre (profil Classique) vérifié AU PIXEL : le
    /// volet menu est #2C2C2C opaque au centre, son coin haut-gauche est
    /// transparent (masque prémultiplié), son filet supérieur #3A3A3A et
    /// son champ de recherche #1F1F1F ; la taskbar est #1F1F1F avec filet
    /// supérieur #2B2B2B et l'indicateur Démarrer est bleu #60CDFF.
    /// `YAOR_WIN11_PREVIEW=<dir>` écrit en plus le menu et la taskbar en
    /// PPM (revue visuelle par le porteur, l'agent ne lit pas d'image).
    #[test]
    fn rendu_classique_win11_neutre() {
        let _g = WIN11_TEST_LOCK.lock().unwrap();
        // Fond plat pour un rendu déterministe (kit verre absent) : le
        // chemin opaque + masque prémultiplié est vérifié ici ; l'acrylic
        // translucide (kit présent) est le chemin d'exécution réelle.
        GLASS.configure(
            &yaor_config::presets::preset("flat").unwrap(),
            "/nonexistent",
            true,
        );
        WIN11_LOOK.store(true, std::sync::atomic::Ordering::Relaxed);
        WIN11_NEUTRAL.store(true, std::sync::atomic::Ordering::Relaxed);
        let apps: Vec<yaor_assets::AppEntry> = Vec::new();
        let (mw, mh) = (MENU_W as i32, MENU_H as i32);
        let mut m = vec![0u8; (mw * mh * 4) as usize];
        paint_menu(&mut m, mw, mh, true, "", &apps, false, false);
        let at = |x, y| {
            let i = ((y * mw + x) * 4) as usize;
            (m[i + 2], m[i + 1], m[i], m[i + 3])
        };
        assert_eq!(at(mw / 2, mh / 2), (0x2C, 0x2C, 0x2C, 0xFF), "fond menu");
        assert_eq!(at(0, 0), (0, 0, 0, 0), "coin arrondi transparent");
        assert_eq!(at(mw / 2, 0), (0x3A, 0x3A, 0x3A, 0xFF), "filet haut");
        // Champ de recherche : pixel de fond, hors icône et hors texte.
        assert_eq!(at(400, 36), (0x1F, 0x1F, 0x1F, 0xFF), "champ recherche");

        let (tw, th) = (1280i32, TASKBAR_H as i32);
        let items = vec![TbItem {
            app_id: String::new(),
            activated: false,
            minimized: false,
        }];
        let mut tb = vec![0u8; (tw * th * 4) as usize];
        paint_taskbar(&mut tb, tw, th, &items, true, false);
        let tat = |x, y| {
            let i = ((y * tw + x) * 4) as usize;
            (tb[i + 2], tb[i + 1], tb[i], tb[i + 3])
        };
        assert_eq!(tat(200, th / 2), (0x1F, 0x1F, 0x1F, 0xFF), "fond taskbar");
        assert_eq!(tat(200, 0), (0x2B, 0x2B, 0x2B, 0xFF), "filet supérieur");
        let menu_x = TB_MENU_X.load(std::sync::atomic::Ordering::Relaxed);
        let cx = menu_x + TB_BTN_W as i32 / 2;
        assert_eq!(tat(cx, th - 3), (0x60, 0xCD, 0xFF, 0xFF), "indicateur bleu");

        if let Ok(dir) = std::env::var("YAOR_WIN11_PREVIEW") {
            std::fs::create_dir_all(&dir).unwrap();
            for (nom, buf, w, h) in [("menu", &m, mw, mh), ("taskbar", &tb, tw, th)] {
                let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
                for p in buf.chunks_exact(4) {
                    out.extend_from_slice(&[p[2], p[1], p[0]]);
                }
                std::fs::write(format!("{dir}/win11-{nom}.ppm"), out).unwrap();
            }
            // Version ACRYLIC (verre neutre + vrai fond d'écran) : le
            // chemin d'exécution réelle, translucide comme Windows 11.
            let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/../yaor-assets/assets");
            let wall = format!("{assets}/fond_ecran.png");
            let (sw, sh) = (1280i32, 800i32);
            let mut g = yaor_config::presets::preset("glass-braise").unwrap();
            g.style = "glass".to_string();
            g.glass_tint = "#202020".to_string();
            g.glass_opacity = 0.90;
            g.glass_saturation = 1.0;
            g.glass_blur = 32;
            g.glass_border = "#FFFFFF20".to_string();
            g.glass_highlight = 0.0;
            g.glass_grain = 0.0;
            g.corner_radius = 8;
            GLASS.configure(&g, &wall, true);
            GLASS.set_screen(sw, sh);
            let mut d = yaor_assets::wallpaper_argb(&wall, true, sw as u32, sh as u32)
                .unwrap_or_else(|| vec![24u8; (sw * sh * 4) as usize]);
            let mut m2 = vec![0u8; (mw * mh * 4) as usize];
            paint_menu(&mut m2, mw, mh, true, "", &apps, false, false);
            yaor_ui::blit(
                &mut d,
                sw,
                sh,
                (sw - mw) / 2,
                sh - TASKBAR_H as i32 - MENU_GAP - mh,
                &m2,
                mw,
                mh,
            );
            let mut tb2 = vec![0u8; (tw * th * 4) as usize];
            paint_taskbar(&mut tb2, tw, th, &items, true, false);
            yaor_ui::blit(&mut d, sw, sh, 0, sh - th, &tb2, tw, th);
            let mut out = format!("P6\n{sw} {sh}\n255\n").into_bytes();
            for p in d.chunks_exact(4) {
                out.extend_from_slice(&[p[2], p[1], p[0]]);
            }
            std::fs::write(format!("{dir}/win11-acrylic.ppm"), out).unwrap();
            // Vue « Toutes les applications » (catalogue réel, acrylic).
            let real = yaor_assets::applications();
            let mut m3 = vec![0u8; (mw * mh * 4) as usize];
            paint_menu(&mut m3, mw, mh, true, "", &real, false, true);
            let mut d3 = yaor_assets::wallpaper_argb(&wall, true, sw as u32, sh as u32)
                .unwrap_or_else(|| vec![24u8; (sw * sh * 4) as usize]);
            yaor_ui::blit(
                &mut d3,
                sw,
                sh,
                (sw - mw) / 2,
                sh - TASKBAR_H as i32 - MENU_GAP - mh,
                &m3,
                mw,
                mh,
            );
            let mut out = format!("P6\n{sw} {sh}\n255\n").into_bytes();
            for p in d3.chunks_exact(4) {
                out.extend_from_slice(&[p[2], p[1], p[0]]);
            }
            std::fs::write(format!("{dir}/win11-allapps.ppm"), out).unwrap();
        }
        WIN11_LOOK.store(false, std::sync::atomic::Ordering::Relaxed);
        WIN11_NEUTRAL.store(false, std::sync::atomic::Ordering::Relaxed);
    }

    /// Caméléon + Classique : la disposition Win11 reste, mais le volet et la
    /// taskbar prennent la palette dérivée (ici : thème clair) — plus de gris
    /// Windows fixes.
    #[test]
    fn classique_chameleon_suit_la_palette_derivee() {
        let _g = WIN11_TEST_LOCK.lock().unwrap();
        let mut cfg = yaor_config::DesktopConfig::parse_str(
            "[profile]\nname = \"classic\"\n[theme]\nstyle = \"flat\"\n[wallpaper]\npath = \"\"\n[chameleon]\nmode = \"light\"\n",
        )
        .unwrap();
        cfg.resolve_chameleon();
        assert!(!cfg.win11_chrome());
        init_theme(&cfg, None);
        assert!(win11_look() && !win11_neutral());
        let t = th();
        assert!(t.light);
        let (tw, tb_h) = (800, TASKBAR_H as i32);
        let mut tb = vec![0u8; (tw * tb_h * 4) as usize];
        paint_taskbar(&mut tb, tw, tb_h, &[], false, false);
        let i = ((tb_h / 2 * tw + 5) * 4) as usize;
        let lum = tb[i] as u32 + tb[i + 1] as u32 + tb[i + 2] as u32;
        assert!(lum > 3 * 200, "taskbar claire attendue, lum {lum}");
        WIN11_LOOK.store(false, std::sync::atomic::Ordering::Relaxed);
        WIN11_NEUTRAL.store(false, std::sync::atomic::Ordering::Relaxed);
        *THEME.write().unwrap() = Theme::CANONIQUE;
    }
}
