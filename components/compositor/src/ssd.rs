// Décorations serveur (SSD) du compositor YAOR — jalon v0.6 étape 1b.b.
//
// Modèle anvil/src/shell/ssd.rs (licence MIT © Smithay contributors),
// adapté à l'identité « ambre sur noir » (docs/05-ui-ux/branding/) :
// la barre de titre suit le profil élu — boutons de légende Windows à
// DROITE (réduire –, agrandir □, fermer ×) en Classique, feux
// tricolores macOS à GAUCHE (rouge/jaune/vert, titre centré) en
// macOS-like — et la bordure de focus reste ambre.
//
// Les couleurs sont des constantes locales (convention « un besoin =
// un fournisseur » : pas de lecture de thème à l'exécution en 1b.b).
// Palette de référence : docs/05-ui-ux/branding/README.md.

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
                solid::SolidColorBuffer,
                AsRenderElements, Kind,
            },
            Renderer,
        },
    },
    input::Seat,
    reexports::wayland_protocols::xdg::shell::server::xdg_toplevel,
    reexports::wayland_server::Resource,
    utils::{Logical, Point, Serial, Transform},
    wayland::seat::WaylandFocus,
};
use smithay::backend::renderer::ImportMem;
use std::cell::{RefCell, RefMut};

use crate::{element::WindowElement, state::Yaor};

// ---------------------------------------------------------------------------
// Palette « ambre sur noir » (1e.theme) : les couleurs viennent du
// thème de `desktop.toml` (crate `yaor-config`, repli canonique couleur
// par couleur). La palette est relue à chaque RECONSTRUCTION de buffer,
// et les caches de décoration portent `theme_epoch()` dans leur clé :
// un SIGHUP change donc couleurs, rayon et ombre sans quitter la
// session (TEST-CONFIG-001).
// ---------------------------------------------------------------------------

/// Éclaircit les composantes RVB (alpha conservé) — dérivation du
/// survol des pastilles, que le thème ne porte pas explicitement.
fn lighten(color: u32, amount: f64) -> u32 {
    let a = amount.clamp(0.0, 1.0);
    let ch = |shift: u32| {
        let v = ((color >> shift) & 0xFF) as f64;
        (((v + (255.0 - v) * a).round() as u32) & 0xFF) << shift
    };
    (color & 0xFF00_0000) | ch(16) | ch(8) | ch(0)
}

/// Hauteur de la barre de titre (px logiques), d'après les planches 2026 :
/// Classique 38 (planche `classique/01` : barre d'onglets 38), macOS-like
/// 28 (ADR-033, décision 3), Tiling 26 (barre de panneau).
pub fn header_h() -> i32 {
    if crate::config::is_macos() {
        28
    } else if crate::config::is_tiling() {
        26
    } else {
        38
    }
}
/// Largeur des boutons de légende (zones de clic QA) : feux macOS en zones
/// compactes de 24 px ; boutons Classique 46 × 38 (planche `classique/01`).
pub fn btn_w() -> u32 {
    if crate::config::is_macos() {
        24
    } else {
        46
    }
}
/// Épaisseur nominale de la bordure (verre / tiling). Classique Win11 : 1 px.
pub const BORDER_W: i32 = 2;

/// Épaisseur effective de la bordure de fenêtre : 1 px neutre en
/// Classique (Win11), 2 px ailleurs.
pub fn border_w() -> i32 {
    if crate::config::chrome_win11() {
        1
    } else {
        BORDER_W
    }
}

// --- 1d.ssd : coins arrondis, pastilles, ombre ------------------------------

/// Rayon des coins arrondis (px logiques), d'après les planches 2026 :
/// Classique 8 (`classique/01`), Tiling 10 (panneau), macOS-like le rayon
/// du thème (réglable à l'unité). Lu au moment du rendu : géométrie des
/// anneaux de coins et dessin du header restent cohérents.
pub(crate) fn corner_r() -> i32 {
    let p = crate::config::palette();
    if crate::config::is_macos() {
        p.corner_radius
    } else if crate::config::is_tiling() {
        10
    } else {
        8
    }
}
/// Couleur de la bordure de fenêtre.
/// - Classique (Win11) : filet neutre discret, gris clair au focus /
///   gris sombre inactif (plus d'accent orange autour de la fenêtre).
/// - Verre (v0.7) : bordure discrète et OPAQUE (accent assombri au focus,
///   séparateur sinon).
/// - Plat : liseré accent plein.
pub(crate) fn frame_color(focused: bool) -> u32 {
    if crate::config::chrome_neutral() {
        return if focused { 0xFF_3F_3F_3F } else { 0xFF_2A_2A_2A };
    }
    let p = crate::config::palette();
    if crate::config::chrome_win11() {
        // Win11 + Caméléon : filet teinté par la palette du fond d'écran.
        return if focused {
            yaor_ui::icons::mix(p.separator, p.text_gray, 0.35)
        } else {
            p.separator
        };
    }
    if crate::config::theme_glass() {
        if focused {
            yaor_ui::dim(p.accent, 0.78)
        } else {
            p.separator
        }
    } else if focused {
        p.accent
    } else {
        p.accent_dark
    }
}

/// Marge de l'ombre douce autour de la fenêtre.
pub(crate) const SHADOW_M: i32 = 16;
/// Diamètre des pastilles de bouton — maquette 2026 (Cupertino) :
/// « Feux tricolores | 12 px, écart 8 » (pas de centre = 20).
const PASTILLE_D: i32 = 12;

// ---------------------------------------------------------------------------
// Rendu par pixel (buffers mémoire Argb8888 prémultiplié, 1d.ssd)
// ---------------------------------------------------------------------------

/// Composite « source over » prémultiplié d'un pixel de couleur
/// `color` (0xAARRGGBB) avec la couverture `a` (0..1).
fn over_px(px: &mut [u8], w: i32, h: i32, x: i32, y: i32, color: u32, a: f64) {
    if a <= 0.0 || x < 0 || y < 0 || x >= w || y >= h {
        return;
    }
    let a = a.clamp(0.0, 1.0);
    let i = ((y * w + x) * 4) as usize;
    let da = px[i + 3] as f64 / 255.0;
    for k in 0..3 {
        // octets B,G,R (petit boutisme) — k=0 -> poids bas
        let src = ((color >> (8 * k)) & 0xFF) as f64 / 255.0 * a;
        let dst = px[i + k] as f64 / 255.0; // déjà prémultiplié
        px[i + k] = ((src + dst * (1.0 - a)) * 255.0).round() as u8;
    }
    px[i + 3] = ((a + da * (1.0 - a)) * 255.0).round() as u8;
}

/// Couverture d'un rectangle à coins supérieurs arrondis (rayon `r`,
/// coins inférieurs droits) — AA 1 px sur l'arc et le bord droit.
fn rounded_top_alpha(x: i32, y: i32, w: i32, _h: i32, r: i32) -> f64 {
    let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5);
    let mut a = 1.0;
    if fx > w as f64 - 0.5 {
        a *= (w as f64 + 0.5 - fx).clamp(0.0, 1.0);
    }
    if fy < r as f64 {
        if fx < r as f64 {
            let d = (r as f64 - fx).hypot(r as f64 - fy);
            a *= (r as f64 + 0.5 - d).clamp(0.0, 1.0);
        } else if fx > (w - r) as f64 {
            let d = (fx - (w - r) as f64).hypot(r as f64 - fy);
            a *= (r as f64 + 0.5 - d).clamp(0.0, 1.0);
        }
    }
    a
}

/// État de décoration d'une fenêtre (porté par la user_data de
/// l'élément — modèle anvil WindowState).
pub struct DecorationState {
    pub is_ssd: bool,
    /// Fenêtre décorée focusée (bordure accent) — mis à jour aux
    /// changements de focus (clic, restauration, minimisation).
    pub is_focused: bool,
    /// Taille avant maximisation (pour rendre au bouton agrandir).
    pub maximized_pre_size: Option<smithay::utils::Size<i32, Logical>>,
    /// Position avant maximisation (le repli la restitue).
    pub maximized_pre_loc: Option<smithay::utils::Point<i32, Logical>>,
    pub header_bar: HeaderBar,
    /// Instant du PREMIER RENDU (animation d'ouverture, v0.7) : posé au
    /// premier `render_elements`, pas à la création de l'état, pour que
    /// l'animation commence quand la fenêtre devient visible.
    pub opened_at: Option<std::time::Instant>,
    /// Fenêtre neuve en attente de son premier commit dimensionné : elle
    /// est alors recentrée sur sa taille réelle (voir policy::settle_window).
    pub placement_pending: bool,
    pub border: Border,
    /// Ombre douce (1d.ssd) : cache (largeur, hauteur totale, focus).
    pub shadow: Option<((u64, i32, i32, bool), MemoryRenderBuffer)>,
    /// Glissement vers la nouvelle position (re-tuilage, échange
    /// maître/pile) : ressort interruptible, avancé une fois par image
    /// (`pacing::tick_slides`).
    pub slide: yaor_motion::Slide,
    /// Décalage visuel courant (px logiques) appliqué au rendu.
    pub slide_off: (i32, i32),
}

/// Ombre douce (1d.ssd) : halo noir semi-transparent autour de la
/// fenêtre — gaussienne de distance au rectangle (σ 9 px), plus
/// marquée si focusée. Buffer (w+2M) x (h+2M), cache par clé.
pub(crate) fn shadow_buffer(w: i32, h: i32, focused: bool) -> MemoryRenderBuffer {
    let bw = w + 2 * SHADOW_M;
    let bh = h + 2 * SHADOW_M;
    let mut px = vec![0u8; (4 * (bw * bh)) as usize];
    // Intensité du thème (1e.theme) : 0.0 = pas d'ombre (dessinée
    // transparente plutôt que retirée — la géométrie de l'élément
    // garde sa marge constante).
    let amp = if focused { 0.55 } else { 0.40 } * crate::config::palette().shadow;
    let sigma2 = 2.0 * 9.0 * 9.0;
    for y in 0..bh {
        for x in 0..bw {
            let dx = if x < SHADOW_M {
                (SHADOW_M - x) as f64
            } else if x >= SHADOW_M + w {
                (x - (SHADOW_M + w) + 1) as f64
            } else {
                0.0
            };
            let dy = if y < SHADOW_M {
                (SHADOW_M - y) as f64
            } else if y >= SHADOW_M + h {
                (y - (SHADOW_M + h) + 1) as f64
            } else {
                0.0
            };
            let d2 = dx * dx + dy * dy;
            if d2 > 400.0 {
                // au-delà de ~2σ : rien (économie de blend)
                continue;
            }
            let a = amp * (-d2 / sigma2).exp();
            if a > 0.004 {
                over_px(&mut px, bw, bh, x, y, 0xFF_00_00_00, a);
            }
        }
    }
    MemoryRenderBuffer::from_slice(&px, Fourcc::Argb8888, (bw, bh), 1, Transform::Normal, None)
}

/// Barre de titre : fond à coins supérieurs arrondis, boutons de
/// légende selon le profil (Windows à droite / feux macOS groupés à gauche),
/// rendus dans UN buffer mémoire reconstruit seulement si
/// géométrie/survol/focus/profil changent. Hit-test sur la position du pointeur en coordonnées
/// LOCALES à l'élément (Smithaye passe `MotionEvent.location - loc`
/// aux cibles pointeur) — zones de clic compactes de 24 px en macOS.
#[derive(Debug, Clone)]
pub struct HeaderBar {
    pub pointer_loc: Option<Point<f64, Logical>>,
    pub width: u32,
    pub minimize_hover: bool,
    pub maximize_hover: bool,
    pub close_hover: bool,
    /// Buffer mémoire unique (fond arrondi + pastilles + glyphes).
    pub buffer: MemoryRenderBuffer,
    /// Clé du dernier rendu : (version du thème, largeur, titre,
    /// focus, 3 survols, position écran, verre, macOS).
    cache: Option<(u64, u32, Box<str>, bool, bool, bool, bool, (i32, i32), bool, bool)>,
    /// Position écran (px logiques) du coin haut-gauche de la barre :
    /// alignement du flou sur le fond d'écran (v0.7, thème verre).
    pub origin: (i32, i32),
}

/// Barre de titre : construction du buffer. Deux grammaires selon le
/// profil élu (`crate::config::is_macos`) :
///   - macOS-like : pastilles « feu tricolore » RONDES et groupées à GAUCHE
///     (fermer rouge, minimiser jaune, agrandir vert), titre centré ;
///   - Classique (et aucun profil) : boutons de légende Windows 11 à
///     DROITE (réduire –, agrandir □, fermer ×), titre à gauche.
fn header_buffer(
    width: u32,
    title: &str,
    focused: bool,
    min_hover: bool,
    max_hover: bool,
    close_hover: bool,
    mac: bool,
    origin: (i32, i32),
    material: Option<&(std::sync::Arc<yaor_ui::Backdrop>, yaor_ui::GlassParams)>,
) -> MemoryRenderBuffer {
    let w = width as i32;
    let h = header_h();
    let px = header_pixels(
        w, title, focused, min_hover, max_hover, close_hover, mac, origin, material,
    );
    MemoryRenderBuffer::from_slice(&px, Fourcc::Argb8888, (w, h), 1, Transform::Normal, None)
}

/// Pixels de la barre de titre (BGRA non prémultiplié) — séparé du buffer
/// pour être testable et prévisualisable sans session graphique.
fn header_pixels(
    w: i32,
    title: &str,
    focused: bool,
    min_hover: bool,
    max_hover: bool,
    close_hover: bool,
    mac: bool,
    origin: (i32, i32),
    material: Option<&(std::sync::Arc<yaor_ui::Backdrop>, yaor_ui::GlassParams)>,
) -> Vec<u8> {
    let h = header_h();
    let mut px = vec![0u8; (4 * (w * h)) as usize];

    let p = crate::config::palette();
    let win11 = crate::config::chrome_win11();
    let neutral = crate::config::chrome_neutral();
    let bw = border_w();
    // Coins cohérents avec les anneaux du bas (corner_r, pas le rayon brut
    // du thème invité).
    let rayon = corner_r();

    if !win11 && material.is_some() {
        if let Some((backdrop, params)) = material {
            // VERRE (v0.7) : fond d'écran flouté sous la barre + teinte + liseré
            // spéculaire. Le rectangle déborde de `rayon` sous la barre : les
            // coins bas arrondis tombent hors du buffer, seuls les coins hauts
            // restent arrondis (la barre se raccorde au corps de la fenêtre).
            yaor_ui::glass::paint(
                &mut px,
                w,
                h,
                yaor_ui::Rect { x: 0, y: 0, w, h: h + rayon },
                rayon,
                origin,
                backdrop,
                params,
                true,
            );
        }
    } else {
        // 1) anneau extérieur : silhouette arrondie en haut, couleur bordure.
        let border = frame_color(focused);
        for y in 0..h {
            for x in 0..w {
                let a = rounded_top_alpha(x, y, w, h, rayon);
                over_px(&mut px, w, h, x, y, border, a);
            }
        }
        // 2) fond intérieur (encart bw px, rayon réduit) — les bw px du bas
        //    restent bordure pleine (filet sous la barre).
        let bg = if neutral { 0xFF_20_20_20 } else { p.panel_bg };
        for y in bw..h - bw {
            for x in bw..w - bw {
                let a = rounded_top_alpha(
                    x - bw,
                    y - bw,
                    w - 2 * bw,
                    h - 2 * bw,
                    (rayon - bw).max(0),
                );
                over_px(&mut px, w, h, x, y, bg, a);
            }
        }
    }

    let cy = h / 2;
    if mac {
        // 3a) Feux tricolores macOS : RONDES, À GAUCHE, aux couleurs
        //     réelles (rouge/jaune/vert ; gris sans focus). Glyphes au
        //     survol seulement : × − ▢.
        let couleurs = if focused {
            [0xFF_FF_5F_57u32, 0xFF_FE_BC_2E, 0xFF_28_C8_40]
        } else {
            [p.button_bg; 3]
        };
        // Feux de 12 px espacés de 8 : centres à 12, 32 et 52 (pas 20).
        let centers = [
            (12, cy, close_hover),
            (32, cy, min_hover),
            (52, cy, max_hover),
        ];
        for (i, &(cx, cy, hover)) in centers.iter().enumerate() {
            let base = couleurs[i];
            let color = if hover && focused {
                lighten(base, 0.18)
            } else {
                base
            };
            let r = PASTILLE_D as f64 / 2.0;
            for dy in -r as i32..=r as i32 {
                for dx in -r as i32..=r as i32 {
                    let d = (dx as f64 + 0.5).hypot(dy as f64 + 0.5);
                    let cov = (r + 0.5 - d).clamp(0.0, 1.0);
                    over_px(&mut px, w, h, cx + dx, cy + dy, color, cov);
                }
            }
            // Glyphe (7x7), seulement au survol, en sombre sur la pastille.
            if hover {
                let glyph = 0xFF_3A_3A_3A;
                match i {
                    0 => {
                        for g in -3..=3 {
                            over_px(&mut px, w, h, cx + g, cy + g, glyph, 1.0);
                            over_px(&mut px, w, h, cx + g, cy - g, glyph, 1.0);
                        }
                    }
                    1 => {
                        for gx in -3..=3 {
                            over_px(&mut px, w, h, cx + gx, cy, glyph, 1.0);
                        }
                    }
                    _ => {
                        for g in -3..=3 {
                            over_px(&mut px, w, h, cx + g, cy - 3, glyph, 1.0);
                            over_px(&mut px, w, h, cx + g, cy + 3, glyph, 1.0);
                            over_px(&mut px, w, h, cx - 3, cy + g, glyph, 1.0);
                            over_px(&mut px, w, h, cx + 3, cy + g, glyph, 1.0);
                        }
                    }
                }
            }
        }
    } else {
        // 3b) Boutons de légende Windows 11 : à DROITE, plats, glyphes
        //     toujours visibles, fond de survol discret (gris neutre ;
        //     rouge Windows pour fermer). Ordre de gauche à droite : − □ ×.
        let glyph = if neutral {
            if focused { 0xFF_FF_FF_FF } else { 0xFF_9A_9A_9A }
        } else if focused {
            p.text_fg
        } else {
            p.text_gray
        };
        let bw = btn_w() as i32;
        for i in 0..3 {
            let x0 = w - (3 - i) * bw;
            let hover = [min_hover, max_hover, close_hover][i as usize];
            let cx = x0 + bw / 2;
            if hover {
                // Cellule pleine au survol ; le fermer prend le rouge
                // Windows 11 (#C42B1C en Classique, rouge danger sinon).
                let bg = if i == 2 {
                    if win11 { 0xFF_C4_2B_1C } else { 0xFF_E8_5C_4A }
                } else if neutral {
                    0xFF_2F_2F_2F
                } else {
                    p.button_bg
                };
                for y in 0..h {
                    for x in x0..x0 + bw {
                        over_px(&mut px, w, h, x, y, bg, 1.0);
                    }
                }
            }
            let g = if i == 2 && hover { 0xFF_FF_FF_FF } else { glyph };
            match i {
                0 => {
                    for gx in -5..=5 {
                        over_px(&mut px, w, h, cx + gx, cy, g, 1.0);
                    }
                }
                1 => {
                    for k in -5..=5 {
                        over_px(&mut px, w, h, cx + k, cy - 5, g, 1.0);
                        over_px(&mut px, w, h, cx + k, cy + 5, g, 1.0);
                        over_px(&mut px, w, h, cx - 5, cy + k, g, 1.0);
                        over_px(&mut px, w, h, cx + 5, cy + k, g, 1.0);
                    }
                }
                _ => {
                    for k in -5..=5 {
                        over_px(&mut px, w, h, cx + k, cy + k, g, 1.0);
                        over_px(&mut px, w, h, cx + k, cy - k, g, 1.0);
                    }
                }
            }
        }
    }

    // 4) titre : centré en macOS-like, à gauche en Classique (Windows).
    if !title.is_empty() {
        let tw = yaor_ui::text::text_width(title, 11, yaor_ui::text::Weight::Regular);
        let color = if neutral {
            if focused { 0xFF_FF_FF_FF } else { 0xFF_9A_9A_9A }
        } else if focused {
            p.text_fg
        } else {
            p.text_gray
        };
        // Réserve macOS : la zone des feux (3 × 24 px) plus une marge de
        // chaque côté — le titre centré ne chevauche jamais les pastilles.
        // (L'ancienne réserve « 6 × BUTTON_W » par côté effaçait le titre
        // des fenêtres étroites ; rendu 420 px muet, repéré par l'aperçu.)
        let max_w = if mac {
            w - 2 * (3 * 24 + 8)
        } else {
            w - 3 * btn_w() as i32 - 24
        };
        let tx = if mac { (w - tw) / 2 } else { 12 };
        if tw <= max_w && tx > 0 {
            yaor_ui::text::draw_text(
                &mut px,
                w,
                h,
                title,
                tx,
                (h - yaor_ui::text::text_height(11)) / 2 + 1,
                11,
                yaor_ui::text::Weight::Regular,
                color,
            );
        }
    }

    px
}

/// Buffers de la bordure de focus : soulignement de la barre de titre
/// (bande haute) + gauche/droite/bas autour de la surface cliente.
/// 1d.ssd : anneaux de coins bas (quart d'anneau ambre + « morsure
/// d'ombre » par-dessus le coin carré du client — Smithay 0.7 ne sait
/// pas découper une surface cliente en arrondi ; documenté comme
/// compromis : coins hauts réellement arrondis via le header).
#[derive(Debug, Clone)]
pub struct Border {
    pub top: SolidColorBuffer,
    pub left: SolidColorBuffer,
    pub right: SolidColorBuffer,
    pub bottom: SolidColorBuffer,
    /// Quart d'anneau bas-gauche (R x R, rayon du thème).
    pub corner_bl: MemoryRenderBuffer,
    /// Quart d'anneau bas-droit (R x R, rayon du thème).
    pub corner_br: MemoryRenderBuffer,
    /// Clé du dernier rendu des anneaux : (version du thème,
    /// surface_h, focus, rayon).
    pub corners_cache: Option<(u64, i32, bool, i32)>,
}

/// Quart d'anneau de coin bas (buffer R x R, rayon du thème) :
/// arc bordure + remplissage « ombre » au-delà de l'arc (la zone du
/// coin carré du client est assombrie au lieu d'être découpée).
/// `bottom_right` : centre du cercle en (0,0) local sinon (R,0).
fn corner_buffer(focused: bool, bottom_right: bool) -> MemoryRenderBuffer {
    let r = corner_r();
    let mut px = vec![0u8; (4 * (r * r)) as usize];
    let border = frame_color(focused);
    let (ccx, ccy) = if bottom_right { (0.0, 0.0) } else { (r as f64, 0.0) };
    for ly in 0..r {
        for lx in 0..r {
            let d = (lx as f64 + 0.5 - ccx).hypot(ly as f64 + 0.5 - ccy);
            // zone extérieure à l'arc : « morsure d'ombre » (noir
            // semi-transparent, cohérent avec l'ombre de fenêtre).
            if d > r as f64 {
                let a = (d - r as f64 - 0.5).clamp(0.0, 1.0) * 0.5;
                over_px(&mut px, r, r, lx, ly, 0xFF_00_00_00, a);
            }
            // quart d'anneau bordure
            let ring = (r as f64 + 0.5 - d).clamp(0.0, 1.0)
                * (d - (r - border_w()) as f64 + 0.5).clamp(0.0, 1.0);
            over_px(&mut px, r, r, lx, ly, border, ring);
        }
    }
    MemoryRenderBuffer::from_slice(&px, Fourcc::Argb8888, (r, r), 1, Transform::Normal, None)
}

/// Action demandée par un clic dans la barre de titre (résolue par
/// hit-test, exécutée hors de l'emprunt de la DecorationState).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SsdClick {
    Close,
    ToggleMaximize,
    Minimize,
    Move,
}

impl HeaderBar {
    pub fn pointer_enter(&mut self, loc: Point<f64, Logical>) {
        self.pointer_loc = Some(loc);
    }

    pub fn pointer_leave(&mut self) {
        self.pointer_loc = None;
    }

    /// Clic dans la barre de titre : hit-test PUR (feu tricolore À
    /// GAUCHE — fermer, minimiser, agrandir dans cet ordre depuis
    /// x=0 —, sinon grab de déplacement) ; exécutée HORS de l'emprunt
    /// de la DecorationState — les handlers (minimisation,
    /// maximisation, géométrie de l'espace) relisent
    /// `decoration_state()` et paniqueraient « RefCell already
    /// borrowed » sinon.
    pub fn clicked_action(&self) -> Option<SsdClick> {
        let mac = crate::config::is_macos();
        let w = self.width;
        match self.pointer_loc.as_ref().map(|l| l.x) {
            // macOS-like : fermer (la plus à gauche), minimiser, agrandir.
            Some(x) if mac && x < 24.0 => Some(SsdClick::Close),
            Some(x) if mac && x < 48.0 => Some(SsdClick::Minimize),
            Some(x) if mac && x < 72.0 => Some(SsdClick::ToggleMaximize),
            // Classique : réduire, agrandir, fermer depuis la droite.
            Some(x) if !mac && x >= w.saturating_sub(btn_w()) as f64 => Some(SsdClick::Close),
            Some(x) if !mac && x >= w.saturating_sub(2 * btn_w()) as f64 => {
                Some(SsdClick::ToggleMaximize)
            }
            Some(x) if !mac && x >= w.saturating_sub(3 * btn_w()) as f64 => {
                Some(SsdClick::Minimize)
            }
            // ailleurs dans la barre : déplacer la fenêtre
            Some(_) => Some(SsdClick::Move),
            None => None,
        }
    }

    /// Met à jour le buffer mémoire seulement si géométrie, focus ou
    /// survols ont changé (sinon le buffer est réutilisé tel quel).
    pub fn redraw(&mut self, width: u32, title: &str, focused: bool) {
        if width == 0 {
            self.width = 0;
            return;
        }
        self.width = width;

        let hover = |loc: &Option<Point<f64, Logical>>, from: u32, to: u32| {
            loc.as_ref()
                .map(|l| l.x >= from as f64 && l.x < to as f64)
                .unwrap_or(false)
        };

        // Zones de survol (x logiques) : À GAUCHE en macOS-like
        // (zones de clic de 24 px : fermer [0,24), minimiser [24,48),
        // agrandir [48,72)), À DROITE
        // en Classique (réduire, agrandir, fermer collé au bord droit).
        let mac = crate::config::is_macos();
        let (close_hover, min_hover, max_hover) = if mac {
            (
                hover(&self.pointer_loc, 0, 24),
                hover(&self.pointer_loc, 24, 48),
                hover(&self.pointer_loc, 48, 72),
            )
        } else {
            let r0 = width.saturating_sub(btn_w());
            let r1 = width.saturating_sub(2 * btn_w());
            let r2 = width.saturating_sub(3 * btn_w());
            (
                hover(&self.pointer_loc, r0, width),
                hover(&self.pointer_loc, r1, r0),
                hover(&self.pointer_loc, r2, r1),
            )
        };

        // recalcul des survols AVANT la comparaison de cache : le
        // pointeur a pu bouger depuis le dernier rendu.
        // La version du thème ET le titre font partie de la clé : un
        // SIGHUP qui change `[theme]` ou un titre qui change forcent la
        // reconstruction du buffer.
        // v0.7 : en verre, la position écran fait partie de la clé (le flou
        // suit la fenêtre qu'on déplace) ; en plat elle est neutralisée pour
        // ne PAS reconstruire le buffer à chaque image de drag.
        let material = crate::glass::material();
        let origin = if material.is_some() { self.origin } else { (0, 0) };
        let key = (
            crate::config::theme_epoch(),
            width,
            Box::from(title),
            focused,
            min_hover,
            max_hover,
            close_hover,
            origin,
            material.is_some(),
            mac,
        );
        if self.cache.as_ref() == Some(&key) {
            return;
        }

        self.buffer = header_buffer(
            width,
            title,
            focused,
            min_hover,
            max_hover,
            close_hover,
            mac,
            origin,
            material.as_ref(),
        );
        self.cache = Some(key);
        self.minimize_hover = min_hover;
        self.maximize_hover = max_hover;
        self.close_hover = close_hover;
    }
}

impl<R> AsRenderElements<R> for HeaderBar
where
    R: Renderer + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    type RenderElement = MemoryRenderBufferRenderElement<R>;

    fn render_elements<C: From<Self::RenderElement>>(
        &self,
        renderer: &mut R,
        location: Point<i32, smithay::utils::Physical>,
        _scale: smithay::utils::Scale<f64>,
        alpha: f32,
    ) -> Vec<C> {
        let loc_f = Point::<f64, smithay::utils::Physical>::from((
            location.x as f64,
            location.y as f64,
        ));
        let elem = MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            loc_f,
            &self.buffer,
            Some(alpha),
            None,
            None,
            Kind::Unspecified,
        )
        .expect("buffer de barre de titre");
        vec![C::from(elem)]
    }
}

impl Border {
    /// Met à jour les buffers de bordure selon le focus (couleur) et
    /// la géométrie courante de la surface (taille). Appelé à chaque
    /// rendu de l'élément (SSD actif). Les anneaux de coins ne sont
    /// reconstruits qu'au changement de focus.
    pub fn redraw(&mut self, width: i32, surface_h: i32, focused: bool) {
        let color = crate::config::Palette::rgba(frame_color(focused));
        let bw = border_w();
        // filet sous la barre de titre
        self.top.update((width, bw), color);
        // gauche/droite descendent jusqu'au bas de la bordure basse
        // (recouvrent les angles) ; la basse déborde d'un trait de
        // chaque côté pour fermer le cadre.
        self.left.update((bw, surface_h + bw), color);
        self.right.update((bw, surface_h + bw), color);
        self.bottom.update((width + 2 * bw, bw), color);

        let corners_key = (crate::config::theme_epoch(), surface_h, focused, corner_r());
        if self.corners_cache != Some(corners_key) {
            self.corner_bl = corner_buffer(focused, false);
            self.corner_br = corner_buffer(focused, true);
            self.corners_cache = Some(corners_key);
        }
    }
}

/// Bascule maximisée ⇔ normale pour une fenêtre (bouton agrandir).
/// L'état passe par xdg_toplevel::State::Maximized (le client suit la
/// configure) ; la taille de repos est mémorisée dans la décoration.
pub(crate) fn toggle_maximized(state: &mut Yaor, window: &WindowElement) {
    let Some(toplevel) = window.toplevel() else {
        // fenêtre X11 : hors périmètre (les fenêtres Xwayland sont
        // géométrées côté X/XWM en v0.6).
        tracing::info!("decoration : maximisation x11 non supportee");
        return;
    };
    let maximized = toplevel
        .current_state()
        .states
        .contains(xdg_toplevel::State::Maximized);
    if maximized {
        let (pre, pre_loc) = {
            let d = window.decoration_state();
            (d.maximized_pre_size, d.maximized_pre_loc)
        };
        toplevel.with_pending_state(|s| {
            s.states.unset(xdg_toplevel::State::Maximized);
            s.size = pre;
        });
        toplevel.send_configure();
        if let Some(loc) = pre_loc {
            state.space.map_element(window.clone(), loc, false);
        }
        tracing::info!("decoration : restauration");
    } else {
        let pre = toplevel.current_state().size;
        window.decoration_state().maximized_pre_size = pre;
        window.decoration_state().maximized_pre_loc =
            state.space.element_location(window);
        // taille cible : zone utile de la sortie de la fenêtre
        let target = maximized_target(state, window);
        toplevel.with_pending_state(|s| {
            s.states.set(xdg_toplevel::State::Maximized);
            s.size = target.map(|t| t.1);
        });
        toplevel.send_configure();
        // la fenêtre remplissant la zone utile, l'élément est remappé
        // à son origine (sinon il déborde de sa position courante et
        // les boutons du header passent hors écran).
        if let Some((loc, _)) = target {
            state.space.map_element(window.clone(), loc, false);
        }
        tracing::info!("decoration : maximisation");
    }
}

/// Cible de maximisation : origine + taille de la zone utile
/// (non_exclusive_zone) de la sortie qui porte le centre de la
/// fenêtre ; repli : None (le client choisira sa taille maximisée).
fn maximized_target(
    state: &mut Yaor,
    window: &WindowElement,
) -> Option<(smithay::utils::Point<i32, Logical>, smithay::utils::Size<i32, Logical>)> {
    let geo = state.space.element_geometry(window)?;
    let center = (geo.loc.x + geo.size.w / 2, geo.loc.y + geo.size.h / 2);
    let outputs: Vec<_> = state.space.outputs().cloned().collect();
    for output in outputs {
        let Some(out_geo) = state.space.output_geometry(&output) else {
            continue;
        };
        if out_geo.contains(center) {
            let map = smithay::desktop::layer_map_for_output(&output);
            let zone = map.non_exclusive_zone();
            return Some((zone.loc, zone.size));
        }
    }
    None
}

/// Grab de déplacement lancé par la barre de titre (chemin partagé
/// avec move_request xdg — le serial est celui du clic sur la barre,
/// le start_data du pointeur est déjà celui du bon client).
pub fn ssd_move_request(
    state: &mut Yaor,
    toplevel: &smithay::wayland::shell::xdg::ToplevelSurface,
    seat: &Seat<Yaor>,
    serial: Serial,
) {
    let wl_surface = toplevel.wl_surface();
    let Some(start_data) = seat.get_pointer().unwrap().grab_start_data() else {
        return;
    };
    let ok = start_data
        .focus
        .as_ref()
        .map(|(focus, _)| focus.same_client_as(&wl_surface.id()))
        .unwrap_or(false);
    if !ok {
        return;
    }

    let Some(window) = state
        .space
        .elements()
        .find(|w| {
            w.toplevel()
                .as_ref()
                .map(|t| t.wl_surface() == wl_surface)
                .unwrap_or(false)
        })
        .cloned()
    else {
        return;
    };
    crate::policy::mark_floating(state, &window);
    let Some(initial_window_location) = state.space.element_location(&window) else {
        return;
    };

    let grab = crate::grabs::MoveSurfaceGrab {
        start_data,
        window,
        initial_window_location,
    };
    seat.get_pointer()
        .unwrap()
        .set_grab(state, grab, serial, smithay::input::pointer::Focus::Clear);
}

/// DecorationState : créé à la volée dans la user_data de l'élément
/// (modèle anvil decoration_state/set_ssd).
impl WindowElement {
    /// Deux mêmes fenêtres (surface X11 pour X ; wl_surface sinon —
    /// comparaison d'identité d'objet wayland).
    pub fn same_as(&self, other: &WindowElement) -> bool {
        if let (Some(x1), Some(x2)) = (self.x11_surface(), other.x11_surface()) {
            return x1 == x2;
        }
        self.wl_surface() == other.wl_surface()
    }

    pub fn decoration_state(&self) -> RefMut<'_, DecorationState> {
        self.user_data().insert_if_missing(|| {
            RefCell::new(DecorationState {
                is_ssd: false,
                is_focused: false,
                maximized_pre_size: None,
                maximized_pre_loc: None,
                opened_at: None,
                placement_pending: false,
                header_bar: HeaderBar {
                    pointer_loc: None,
                    width: 0,
                    minimize_hover: false,
                    maximize_hover: false,
                    close_hover: false,
                    // buffer trompe d'attente : remplacé au premier
                    // redraw (vraie taille connue au rendu).
                    buffer: MemoryRenderBuffer::new(
                        Fourcc::Argb8888,
                        (1, 1),
                        1,
                        Transform::Normal,
                        None,
                    ),
                    cache: None,
                    origin: (0, 0),
                },
                border: Border {
                    top: SolidColorBuffer::default(),
                    left: SolidColorBuffer::default(),
                    right: SolidColorBuffer::default(),
                    bottom: SolidColorBuffer::default(),
                    corner_bl: MemoryRenderBuffer::new(
                        Fourcc::Argb8888,
                        (1, 1),
                        1,
                        Transform::Normal,
                        None,
                    ),
                    corner_br: MemoryRenderBuffer::new(
                        Fourcc::Argb8888,
                        (1, 1),
                        1,
                        Transform::Normal,
                        None,
                    ),
                    corners_cache: None,
                },
                shadow: None,
                slide: yaor_motion::Slide::default(),
                slide_off: (0, 0),
            })
        });

        self.user_data()
            .get::<RefCell<DecorationState>>()
            .unwrap()
            .borrow_mut()
    }

    pub fn set_ssd(&self, ssd: bool) {
        self.decoration_state().is_ssd = ssd;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lighten_eclaircit_sans_toucher_l_alpha() {
        assert_eq!(lighten(0xFF00_0000, 1.0), 0xFFFF_FFFF);
        assert_eq!(lighten(0xFF00_0000, 0.0), 0xFF00_0000);
        // #26262E éclairci de 28 % : composantes relevées, alpha intact.
        let c = lighten(0xFF18_1C25, 0.28);
        assert_eq!(c & 0xFF00_0000, 0xFF00_0000);
        assert!(c & 0xFF > 0x2E, "composante bleue relevée");
    }

    /// Les décorations suivent le profil : boutons Windows à droite en
    /// Classique, feux macOS à gauche en macOS-like. `YAOR_PREVIEW_DIR`
    /// écrit les deux barres pour comparaison visuelle.
    #[test]
    fn decorations_suivent_le_profil() {
        // État global partagé (profil) : sérialisé avec les tests config
        // (TEST_LOCK) + remise en état défensive — sans profil élu, la
        // grammaire Classique est le défaut.
        let _lock = crate::config::TEST_LOCK.lock().unwrap();
        crate::config::update(|c| c.profile.name = None);
        // Session de test sans profil élu : grammaire Classique par défaut.
        // Planche `classique/01` : barre 38 px, contrôles 46 × 38.
        assert_eq!(header_h(), 38);
        assert_eq!(btn_w(), 46);
        let (w, h) = (420, header_h());
        let pixels = |mac: bool| {
            header_pixels(
                w,
                "Fichiers — Documents",
                true,
                false,
                false,
                false,
                mac,
                (0, 0),
                None,
            )
        };
        let win = pixels(false);
        let mac = pixels(true);
        assert_eq!(win.len(), (w * h * 4) as usize);
        assert_ne!(win, mac, "les deux profils ne dessinent pas la même barre");

        let at = |p: &[u8], x: i32, y: i32| {
            let i = ((y * w + x) * 4) as usize;
            (p[i + 2], p[i + 1], p[i])
        };
        // macOS : feux groupés en haut-gauche comme les commandes Apple.
        // Maquette 2026 : pastilles de 12 px, écart 8 (centres 12/32/52).
        let (r, g, b) = at(&mac, 12, h / 2);
        assert!(r > 180 && g < 150 && b < 150, "feu fermer rouge : {r},{g},{b}");
        let (r_mid, g_mid, b_mid) = at(&mac, 32, h / 2);
        assert!(
            r_mid > 180 && g_mid > 100 && b_mid < 100,
            "feu minimiser jaune : {r_mid},{g_mid},{b_mid}"
        );
        let (r_end, g_end, b_end) = at(&mac, 52, h / 2);
        assert!(
            r_end < 100 && g_end > 150 && b_end < 120,
            "feu agrandir vert : {r_end},{g_end},{b_end}"
        );
        // Les feux macOS forment un groupe de 3 pastilles compactes :
        // le centre vert (x=52) est à 40 px du centre rouge (x=12).
        let (r_gap, g_gap, b_gap) = at(&mac, 76, h / 2);
        assert!(
            r_gap < 100 && g_gap < 100 && b_gap < 100,
            "espace après la troisième pastille : {r_gap},{g_gap},{b_gap}"
        );
        // Titre centré présent en macOS-like (réserve des feux corrigée :
        // les fenêtres étroites ne perdent plus leur titre).
        let bright = (w / 2 - 60..w / 2 + 60)
            .step_by(2)
            .filter(|&x| {
                let (r, g, b) = at(&mac, x, h / 2);
                r > 180 && g > 180 && b > 180
            })
            .count();
        assert!(bright >= 5, "titre centré macOS : {bright} pixels clairs");
        // Classique : aucune pastille à gauche (haut de la barre sombre),
        // croix claire à droite.
        let (r2, _g2, _b2) = at(&win, 3 * btn_w() as i32 / 2, 4);
        assert!(r2 < 180, "pas de pastille rouge à gauche en Classique");
        let (r3, g3, b3) = at(&win, w - btn_w() as i32 / 2, h / 2);
        assert!(r3 > 150 && g3 > 150 && b3 > 150, "croix claire à droite");
        // Survol « fermer » : cellule pleine en rouge Windows 11 (#C42B1C).
        let close = header_pixels(w, "Fichiers", true, false, false, true, false, (0, 0), None);
        let (r4, g4, b4) = at(&close, w - btn_w() as i32 / 2 + 12, h - 6);
        assert!(r4 > 150 && g4 < 90 && b4 < 70,
            "survol fermer rouge Windows : {r4},{g4},{b4}");

        if let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            for (nom, buf) in [("classic", &win), ("macos", &mac)] {
                let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
                for p in buf.chunks_exact(4) {
                    out.extend_from_slice(&[p[2], p[1], p[0]]);
                }
                std::fs::write(format!("{dir}/ssd-{nom}.ppm"), out).unwrap();
            }
        }
    }
}
