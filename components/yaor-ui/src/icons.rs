//! Icônes vectorielles de l'identité v0.7 « Braise » — dessinées en code.
//!
//! Aucune image, aucune police d'icônes, aucune dépendance : chaque icône est
//! une liste de primitives (segments, arcs, anneaux, disques, rectangles
//! arrondis, ellipses) sur une grille 24×24, rendue avec une couverture
//! anti-aliasée par fonction de distance. Elle s'affiche nette à toute
//! taille (14 px d'un tray, 56 px d'une tuile de dock) et prend n'importe
//! quelle couleur du thème.
//!
//! `draw_tile` pose une icône blanche sur une tuile « squircle » à dégradé
//! avec reflet — le langage visuel des applications du bureau.

use crate::raster::{blend, rrect_cov};

/// Icônes disponibles. `Battery(n)` porte le niveau 0..=100.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Folder,
    Terminal,
    Globe,
    Document,
    Gear,
    Layers,
    Music,
    Calc,
    Wifi,
    WifiOff,
    Volume,
    VolumeMute,
    Sun,
    Battery(u8),
    Bell,
    Moon,
    Search,
    Power,
    Lock,
    Close,
    Plus,
    Check,
    ChevronRight,
    ChevronDown,
    ChevronUp,
    Grid,
    Window,
    Sliders,
    User,
    Home,
    Image,
    Refresh,
    /// Flèche vers la gauche — navigation « précédent » (Explorateur).
    ArrowLeft,
    /// Flèche vers la droite — navigation « suivant » (Explorateur).
    ArrowRight,
    /// Flèche vers le haut — navigation « dossier parent » (Explorateur).
    ArrowUp,
    /// Flèches croisées haut/bas — tri (Explorateur, table).
    ArrowUpDown,
    /// Ciseaux — « couper » (Explorateur, barre de commandes).
    Cut,
    /// Deux feuilles superposées — « copier » (Explorateur).
    Copy,
    /// Porte-documents — « coller » (Explorateur).
    Paste,
}

#[derive(Clone, Copy)]
enum K {
    Line(f32, f32, f32, f32),
    /// centre, rayon, début, fin (degrés, y vers le bas : 0 = droite,
    /// 90 = bas, 270 = haut ; balayage croissant = sens horaire)
    Arc(f32, f32, f32, f32, f32),
    Ring(f32, f32, f32),
    Disc(f32, f32, f32),
    Rect(f32, f32, f32, f32, f32),
    FillRect(f32, f32, f32, f32, f32),
    Ellipse(f32, f32, f32, f32),
}

#[derive(Clone, Copy)]
struct Prim {
    k: K,
    w: f32,
}

impl Prim {
    fn w(mut self, w: f32) -> Prim {
        self.w = w;
        self
    }
}

const STROKE: f32 = 1.9;

fn line(x0: f32, y0: f32, x1: f32, y1: f32) -> Prim {
    Prim { k: K::Line(x0, y0, x1, y1), w: 0.0 }
}
fn arc(cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Prim {
    Prim { k: K::Arc(cx, cy, r, a0, a1), w: 0.0 }
}
fn ring(cx: f32, cy: f32, r: f32) -> Prim {
    Prim { k: K::Ring(cx, cy, r), w: 0.0 }
}
fn disc(cx: f32, cy: f32, r: f32) -> Prim {
    Prim { k: K::Disc(cx, cy, r), w: 0.0 }
}
fn rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Prim {
    Prim { k: K::Rect(x, y, w, h, r), w: 0.0 }
}
fn fill_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Prim {
    Prim { k: K::FillRect(x, y, w, h, r), w: 0.0 }
}
fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Prim {
    Prim { k: K::Ellipse(cx, cy, rx, ry), w: 0.0 }
}

fn prims(icon: Icon) -> Vec<Prim> {
    match icon {
        Icon::Folder => vec![
            // corps + onglet : la silhouette d'un dossier, pas d'une carte
            rect(3.0, 8.2, 18.0, 11.2, 2.6),
            line(3.2, 6.8, 3.2, 8.2),
            line(3.2, 6.8, 4.6, 5.2),
            line(4.6, 5.2, 8.8, 5.2),
            line(8.8, 5.2, 11.0, 8.2),
        ],
        Icon::Terminal => vec![
            rect(3.0, 4.5, 18.0, 15.0, 3.2),
            line(7.6, 9.8, 10.8, 12.4),
            line(10.8, 12.4, 7.6, 15.0),
            line(12.8, 15.0, 16.6, 15.0),
        ],
        Icon::Globe => vec![
            ring(12.0, 12.0, 9.0),
            ellipse(12.0, 12.0, 4.2, 9.0),
            line(3.3, 12.0, 20.7, 12.0),
            line(4.6, 7.6, 19.4, 7.6),
            line(4.6, 16.4, 19.4, 16.4),
        ],
        Icon::Document => vec![
            rect(5.0, 3.0, 14.0, 18.0, 2.8),
            line(8.6, 8.2, 15.4, 8.2),
            line(8.6, 12.0, 15.4, 12.0),
            line(8.6, 15.8, 12.6, 15.8),
        ],
        Icon::Gear => {
            let mut v = vec![ring(12.0, 12.0, 6.4), ring(12.0, 12.0, 2.5)];
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (c, s) = (a.cos(), a.sin());
                v.push(line(12.0 + 7.4 * c, 12.0 + 7.4 * s, 12.0 + 9.8 * c, 12.0 + 9.8 * s).w(2.7));
            }
            v
        }
        Icon::Layers => vec![
            line(12.0, 3.6, 21.0, 8.6),
            line(21.0, 8.6, 12.0, 13.6),
            line(12.0, 13.6, 3.0, 8.6),
            line(3.0, 8.6, 12.0, 3.6),
            line(3.0, 12.6, 12.0, 17.6),
            line(12.0, 17.6, 21.0, 12.6),
            line(3.0, 16.6, 12.0, 21.6),
            line(12.0, 21.6, 21.0, 16.6),
        ],
        Icon::Music => vec![
            disc(8.0, 17.6, 2.9),
            disc(17.0, 15.6, 2.9),
            line(10.9, 17.6, 10.9, 6.6),
            line(19.9, 15.6, 19.9, 4.6),
            line(10.9, 6.6, 19.9, 4.6).w(2.6),
        ],
        Icon::Calc => vec![
            rect(5.0, 3.0, 14.0, 18.0, 2.8),
            rect(8.2, 6.2, 7.6, 3.4, 1.0),
            disc(9.0, 13.2, 1.15),
            disc(12.0, 13.2, 1.15),
            disc(15.0, 13.2, 1.15),
            disc(9.0, 17.2, 1.15),
            disc(12.0, 17.2, 1.15),
            disc(15.0, 17.2, 1.15),
        ],
        Icon::Wifi => vec![
            arc(12.0, 19.0, 5.2, 225.0, 315.0),
            arc(12.0, 19.0, 9.0, 225.0, 315.0),
            arc(12.0, 19.0, 12.8, 225.0, 315.0),
            disc(12.0, 18.6, 1.5),
        ],
        Icon::WifiOff => vec![
            arc(12.0, 19.0, 5.2, 225.0, 315.0),
            arc(12.0, 19.0, 9.0, 225.0, 315.0),
            disc(12.0, 18.6, 1.5),
            line(4.0, 4.0, 20.0, 20.0).w(2.2),
        ],
        Icon::Volume => vec![
            line(4.0, 9.6, 7.6, 9.6),
            line(7.6, 9.6, 11.6, 6.0),
            line(11.6, 6.0, 11.6, 18.0),
            line(11.6, 18.0, 7.6, 14.4),
            line(7.6, 14.4, 4.0, 14.4),
            line(4.0, 14.4, 4.0, 9.6),
            arc(11.6, 12.0, 5.0, 315.0, 405.0),
            arc(11.6, 12.0, 8.6, 315.0, 405.0),
        ],
        Icon::VolumeMute => vec![
            line(4.0, 9.6, 7.6, 9.6),
            line(7.6, 9.6, 11.6, 6.0),
            line(11.6, 6.0, 11.6, 18.0),
            line(11.6, 18.0, 7.6, 14.4),
            line(7.6, 14.4, 4.0, 14.4),
            line(4.0, 14.4, 4.0, 9.6),
            line(15.4, 9.6, 20.4, 14.4),
            line(20.4, 9.6, 15.4, 14.4),
        ],
        Icon::Sun => {
            let mut v = vec![ring(12.0, 12.0, 4.3)];
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (c, s) = (a.cos(), a.sin());
                v.push(line(12.0 + 7.2 * c, 12.0 + 7.2 * s, 12.0 + 9.6 * c, 12.0 + 9.6 * s));
            }
            v
        }
        Icon::Battery(level) => {
            let lvl = (level.min(100) as f32) / 100.0;
            let mut v = vec![rect(2.6, 7.2, 16.4, 9.6, 2.4), line(21.2, 10.6, 21.2, 13.4).w(2.4)];
            if lvl > 0.02 {
                v.push(fill_rect(4.9, 9.5, (11.8 * lvl).max(1.6), 5.0, 1.0));
            }
            v
        }
        Icon::Bell => vec![
            arc(12.0, 10.0, 5.6, 180.0, 360.0),
            line(6.4, 10.0, 5.0, 16.6),
            line(17.6, 10.0, 19.0, 16.6),
            line(4.2, 16.6, 19.8, 16.6),
            arc(12.0, 18.6, 2.0, 0.0, 180.0),
            line(12.0, 3.6, 12.0, 4.6),
        ],
        // croissant : cercle extérieur (13,7° → 264,7°) + arc intérieur de
        // l'autre cercle (54,8° → 223,6°), intersections calculées.
        Icon::Moon => vec![
            arc(12.0, 12.0, 8.8, 13.7, 264.7),
            arc(16.4, 8.2, 7.2, 54.8, 223.6),
        ],
        Icon::Search => vec![ring(10.6, 10.6, 6.3), line(15.4, 15.4, 20.4, 20.4).w(2.3)],
        Icon::Power => vec![arc(12.0, 12.6, 7.6, 305.0, 595.0), line(12.0, 3.4, 12.0, 11.4).w(2.2)],
        Icon::Lock => vec![
            rect(5.0, 10.6, 14.0, 10.0, 2.6),
            arc(12.0, 10.6, 4.4, 180.0, 360.0),
            disc(12.0, 15.6, 1.3),
        ],
        Icon::Close => vec![line(6.0, 6.0, 18.0, 18.0).w(2.2), line(18.0, 6.0, 6.0, 18.0).w(2.2)],
        Icon::Plus => vec![line(12.0, 5.0, 12.0, 19.0).w(2.2), line(5.0, 12.0, 19.0, 12.0).w(2.2)],
        Icon::Check => vec![line(5.0, 12.6, 10.0, 17.4).w(2.3), line(10.0, 17.4, 19.2, 7.0).w(2.3)],
        Icon::ChevronRight => vec![line(9.0, 5.6, 15.4, 12.0).w(2.2), line(15.4, 12.0, 9.0, 18.4).w(2.2)],
        Icon::ChevronDown => vec![line(5.6, 9.0, 12.0, 15.4).w(2.2), line(12.0, 15.4, 18.4, 9.0).w(2.2)],
        Icon::ChevronUp => vec![line(5.6, 15.0, 12.0, 8.6).w(2.2), line(12.0, 8.6, 18.4, 15.0).w(2.2)],
        Icon::Grid => vec![
            rect(3.8, 3.8, 7.0, 7.0, 2.0),
            rect(13.2, 3.8, 7.0, 7.0, 2.0),
            rect(3.8, 13.2, 7.0, 7.0, 2.0),
            rect(13.2, 13.2, 7.0, 7.0, 2.0),
        ],
        Icon::Window => vec![rect(3.4, 5.0, 17.2, 14.0, 2.8), line(3.4, 9.6, 20.6, 9.6)],
        Icon::Sliders => vec![
            line(4.0, 8.0, 20.0, 8.0),
            line(4.0, 16.0, 20.0, 16.0),
            disc(9.0, 8.0, 2.6),
            disc(15.0, 16.0, 2.6),
        ],
        Icon::User => vec![ring(12.0, 8.2, 3.8), arc(12.0, 20.4, 7.6, 190.0, 350.0)],
        Icon::Home => vec![
            line(3.4, 11.2, 12.0, 3.8),
            line(12.0, 3.8, 20.6, 11.2),
            line(5.6, 9.6, 5.6, 19.6),
            line(18.4, 9.6, 18.4, 19.6),
            line(5.6, 19.6, 18.4, 19.6),
            rect(9.8, 13.6, 4.4, 6.0, 1.2),
        ],
        Icon::Refresh => vec![
            arc(12.0, 12.0, 7.6, 40.0, 330.0),
            line(12.8, 2.8, 17.4, 5.6).w(2.1),
            line(12.8, 2.8, 15.0, 7.6).w(2.1),
        ],
        // Flèches de navigation (Explorateur) — shaft + pointe, espace 24.
        Icon::ArrowLeft => vec![
            line(19.0, 12.0, 5.0, 12.0),
            line(5.0, 12.0, 11.0, 6.0),
            line(5.0, 12.0, 11.0, 18.0),
        ],
        Icon::ArrowRight => vec![
            line(5.0, 12.0, 19.0, 12.0),
            line(19.0, 12.0, 13.0, 6.0),
            line(19.0, 12.0, 13.0, 18.0),
        ],
        Icon::ArrowUp => vec![
            line(12.0, 19.0, 12.0, 5.0),
            line(12.0, 5.0, 6.0, 11.0),
            line(12.0, 5.0, 18.0, 11.0),
        ],
        Icon::ArrowUpDown => vec![
            line(8.0, 19.0, 8.0, 5.0),
            line(8.0, 5.0, 4.5, 8.5),
            line(8.0, 5.0, 11.5, 8.5),
            line(16.0, 5.0, 16.0, 19.0),
            line(16.0, 19.0, 12.5, 15.5),
            line(16.0, 19.0, 19.5, 15.5),
        ],
        // Presse-papiers (Explorateur) : ciseaux, deux feuilles, porte-documents.
        Icon::Cut => vec![
            ring(7.6, 17.4, 2.7),
            ring(16.4, 17.4, 2.7),
            line(9.4, 15.4, 18.6, 4.6),
            line(14.6, 15.4, 5.4, 4.6),
        ],
        Icon::Copy => vec![
            rect(8.4, 3.4, 12.2, 14.2, 2.4),
            rect(3.4, 6.6, 12.2, 14.2, 2.4),
        ],
        Icon::Paste => vec![
            rect(4.6, 4.4, 14.8, 16.6, 2.6),
            rect(8.6, 2.6, 6.8, 3.8, 1.4),
            line(8.4, 11.0, 15.6, 11.0),
            line(8.4, 15.0, 15.6, 15.0),
        ],
        Icon::Image => vec![
            rect(3.4, 4.6, 17.2, 14.8, 2.8),
            disc(8.6, 9.6, 1.7),
            line(3.8, 17.0, 9.4, 12.4),
            line(9.4, 12.4, 13.0, 15.4),
            line(13.0, 15.4, 15.6, 13.2),
            line(15.6, 13.2, 20.2, 17.0),
        ],
    }
}

// --- distances (unités de grille 24×24) ------------------------------------

fn seg_dist(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let len2 = dx * dx + dy * dy;
    let t = if len2 < 1e-6 { 0.0 } else { (((px - x0) * dx + (py - y0) * dy) / len2).clamp(0.0, 1.0) };
    (px - (x0 + t * dx)).hypot(py - (y0 + t * dy))
}

fn rrect_sdf(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (hx, hy) = (w / 2.0 - r, h / 2.0 - r);
    let (qx, qy) = ((px - cx).abs() - hx, (py - cy).abs() - hy);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

fn arc_dist(px: f32, py: f32, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> f32 {
    let (dx, dy) = (px - cx, py - cy);
    let mut ang = dy.atan2(dx).to_degrees();
    if ang < 0.0 {
        ang += 360.0;
    }
    // ramène l'angle dans [a0, a0 + 360)
    let mut rel = ang - a0.rem_euclid(360.0);
    while rel < 0.0 {
        rel += 360.0;
    }
    let sweep = a1 - a0;
    if rel <= sweep {
        (dx.hypot(dy) - r).abs()
    } else {
        let e = |a: f32| (cx + r * a.to_radians().cos(), cy + r * a.to_radians().sin());
        let (x0, y0) = e(a0);
        let (x1, y1) = e(a1);
        (px - x0).hypot(py - y0).min((px - x1).hypot(py - y1))
    }
}

fn ellipse_dist(px: f32, py: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    let (nx, ny) = ((px - cx) / rx, (py - cy) / ry);
    let f = nx * nx + ny * ny - 1.0;
    let g = (2.0 * nx / rx).hypot(2.0 * ny / ry).max(1e-4);
    (f / g).abs()
}

/// Couverture (0..1) d'une primitive au point de grille (gx, gy) ;
/// `scale` = pixels par unité de grille.
fn coverage(p: &Prim, gx: f32, gy: f32, scale: f32) -> f32 {
    let sw = if p.w > 0.0 { p.w } else { STROKE };
    let half = sw / 2.0;
    let stroke = |d: f32| (0.5 - (d - half) * scale).clamp(0.0, 1.0);
    let fill = |s: f32| (0.5 - s * scale).clamp(0.0, 1.0);
    match p.k {
        K::Line(x0, y0, x1, y1) => stroke(seg_dist(gx, gy, x0, y0, x1, y1)),
        K::Arc(cx, cy, r, a0, a1) => stroke(arc_dist(gx, gy, cx, cy, r, a0, a1)),
        K::Ring(cx, cy, r) => stroke(((gx - cx).hypot(gy - cy) - r).abs()),
        K::Disc(cx, cy, r) => fill((gx - cx).hypot(gy - cy) - r),
        K::Rect(x, y, w, h, r) => stroke(rrect_sdf(gx, gy, x, y, w, h, r).abs()),
        K::FillRect(x, y, w, h, r) => fill(rrect_sdf(gx, gy, x, y, w, h, r)),
        K::Ellipse(cx, cy, rx, ry) => stroke(ellipse_dist(gx, gy, cx, cy, rx, ry)),
    }
}

/// Couverture d'une icône en un pixel : union des primitives.
fn icon_cov(ps: &[Prim], gx: f32, gy: f32, scale: f32) -> f32 {
    let mut c = 0.0f32;
    for p in ps {
        c = c.max(coverage(p, gx, gy, scale));
        if c >= 1.0 {
            break;
        }
    }
    c
}

/// Dessine `icon` dans la boîte carrée `size` px dont le coin haut-gauche
/// est (x, y), en couleur `color` (0xAARRGGBB, l'alpha module la couverture).
pub fn draw_icon(canvas: &mut [u8], cw: i32, ch: i32, icon: Icon, x: i32, y: i32, size: i32, color: u32) {
    if size <= 0 {
        return;
    }
    let ps = prims(icon);
    let scale = size as f32 / 24.0;
    let a = ((color >> 24) & 0xFF) as f64 / 255.0;
    for py in 0..size {
        for px in 0..size {
            let (gx, gy) = ((px as f32 + 0.5) / scale, (py as f32 + 0.5) / scale);
            let c = icon_cov(&ps, gx, gy, scale);
            if c > 0.0 {
                blend(canvas, cw, ch, x + px, y + py, color | 0xFF00_0000, c as f64 * a);
            }
        }
    }
}

// --- tuiles d'application -----------------------------------------------------

/// Style d'une tuile d'application : icône + dégradé haut/bas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppStyle {
    pub icon: Icon,
    pub top: u32,
    pub bottom: u32,
}

/// HSV (h 0..360, s, v 0..1) → 0xFFRRGGBB.
fn hsv(h: f32, s: f32, v: f32) -> u32 {
    let c = v * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - ((hp % 2.0) - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let q = |f: f32| (((f + m) * 255.0).round() as u32) & 0xFF;
    0xFF00_0000 | (q(r) << 16) | (q(g) << 8) | q(b)
}

/// Style d'un `app_id` : les applications du bureau ont leur identité,
/// les autres une teinte stable dérivée de leur nom (jamais deux fois le
/// même gris).
pub fn app_style(app_id: &str) -> AppStyle {
    let id = app_id.to_ascii_lowercase();
    let known = |icon, top, bottom| AppStyle { icon, top, bottom };
    match id.as_str() {
        "yaor-files" => known(Icon::Folder, 0xFFFFA24A, 0xFFE8600A),
        // yazi (client tiers TUI, rôle `files`) : même famille visuelle que
        // l'ancien explorateur YAOR, teinte distincte.
        "yazi" => known(Icon::Folder, 0xFFFFB86B, 0xFFD97706),
        // luciole (client tiers Wayland, surcharge possible du rôle
        // `files` — le défaut est l'explorateur YAOR natif, ADR-034) :
        // même famille visuelle ; app_id natif Wayland dev.noctalia.luciole.
        "luciole" | "dev.noctalia.luciole" | "dev.noctalia.luciole-chooser" => {
            known(Icon::Folder, 0xFFFFB86B, 0xFFD97706)
        }
        "foot" => known(Icon::Terminal, 0xFF2A3142, 0xFF141821),
        // rio (client tiers Wayland, rôle `terminal` par défaut — en
        // attendant la parité de yaor-terminal, ADR-034).
        "rio" | "rioterm" => known(Icon::Terminal, 0xFF2A3142, 0xFF141821),
        // yaor-terminal (natif YAOR — palier 1 ; bascule du rôle à la
        // parité : défilement + sélection, ADR-034).
        "yaor-terminal" => known(Icon::Terminal, 0xFF2A3142, 0xFF141821),
        "yaor-settings" => known(Icon::Gear, 0xFF6B7488, 0xFF3A4152),
        "yaor-center" => known(Icon::Sliders, 0xFF5B8DEF, 0xFF2F57C4),
        // fuzzel (client tiers, surcharge possible du rôle `launcher`).
        "fuzzel" => known(Icon::Search, 0xFF8B7CF6, 0xFF5B47D6),
        // yaor-spotlight (natif YAOR, rôle `launcher` par défaut —
        // ADR-034, maquette cupertino/05) : même famille visuelle.
        "yaor-spotlight" => known(Icon::Search, 0xFF8B7CF6, 0xFF5B47D6),
        _ => {
            let mut h: u32 = 2166136261;
            for b in id.bytes() {
                h = (h ^ b as u32).wrapping_mul(16777619);
            }
            let hue = (h % 360) as f32;
            known(Icon::Window, hsv(hue, 0.55, 0.95), hsv(hue + 12.0, 0.72, 0.68))
        }
    }
}

/// Mélange linéaire de deux couleurs opaques.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 0xFF) as f32, ((b >> s) & 0xFF) as f32);
        (((x + (y - x) * t).round() as u32) & 0xFF) << s
    };
    0xFF00_0000 | ch(16) | ch(8) | ch(0)
}

/// Corps d'une tuile : dégradé vertical, reflet haut, liseré lumineux,
/// icône centrée. Partagé par [`draw_tile`] (carrée) et [`draw_tile_wh`]
/// (rectangulaire, planche `classique/03`).
fn tile_body(
    canvas: &mut [u8],
    cw: i32,
    ch: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    r: f64,
    style: AppStyle,
    glyph: u32,
    icon_size: i32,
) {
    for py in 0..h {
        let t = py as f32 / (h - 1).max(1) as f32;
        let base = mix(style.top, style.bottom, t);
        for px in 0..w {
            let cov = rrect_cov(px as f64 + 0.5, py as f64 + 0.5, 0.0, 0.0, w as f64, h as f64, r);
            if cov <= 0.0 {
                continue;
            }
            blend(canvas, cw, ch, x + px, y + py, base, cov);
            // reflet : voile blanc qui s'estompe avant la mi-hauteur
            let g = ((0.55 - t) / 0.55).clamp(0.0, 1.0);
            if g > 0.0 {
                blend(canvas, cw, ch, x + px, y + py, 0xFFFFFFFF, cov * (g * g) as f64 * 0.16);
            }
            // liseré intérieur 1 px, plus clair en haut
            let inner = rrect_cov(
                px as f64 + 0.5, py as f64 + 0.5, 1.0, 1.0, w as f64 - 2.0, h as f64 - 2.0, (r - 1.0).max(0.0),
            );
            let rim = (cov - inner).max(0.0);
            if rim > 0.0 {
                let k = (1.0 - t as f64 * 0.8).clamp(0.2, 1.0);
                blend(canvas, cw, ch, x + px, y + py, 0xFFFFFFFF, rim * 0.22 * k);
            }
        }
    }
    draw_icon(
        canvas,
        cw,
        ch,
        style.icon,
        x + (w - icon_size) / 2,
        y + (h - icon_size) / 2,
        icon_size,
        glyph,
    );
}

/// Tuile « squircle » : dégradé vertical, reflet haut, liseré lumineux, icône
/// blanche centrée. `size` en pixels ; rayon ≈ 30 % (famille des grandes
/// plateformes sans en copier une).
pub fn draw_tile(canvas: &mut [u8], cw: i32, ch: i32, x: i32, y: i32, size: i32, style: AppStyle, glyph: u32) {
    let r = size as f64 * 0.30;
    let gs = (size as f32 * 0.56).round() as i32;
    tile_body(canvas, cw, ch, x, y, size, size, r, style, glyph, gs);
}

/// Tuile rectangulaire (planche `classique/03` : 72 × 64, icône 40) : même
/// matière que [`draw_tile`], rayon ≈ 18 % du petit côté.
pub fn draw_tile_wh(
    canvas: &mut [u8],
    cw: i32,
    ch: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    style: AppStyle,
    glyph: u32,
    icon_size: i32,
) {
    let r = (w.min(h)) as f64 * 0.18;
    tile_body(canvas, cw, ch, x, y, w, h, r, style, glyph, icon_size);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(icon: Icon, size: i32) -> usize {
        let mut cv = vec![0u8; (size * size * 4) as usize];
        draw_icon(&mut cv, size, size, icon, 0, 0, size, 0xFFFFFFFF);
        cv.chunks_exact(4).filter(|p| p[2] > 64).count()
    }

    const TOUTES: &[Icon] = &[
        Icon::Folder, Icon::Terminal, Icon::Globe, Icon::Document, Icon::Gear, Icon::Layers,
        Icon::Music, Icon::Calc, Icon::Wifi, Icon::WifiOff, Icon::Volume, Icon::VolumeMute,
        Icon::Sun, Icon::Battery(60), Icon::Bell, Icon::Moon, Icon::Search, Icon::Power,
        Icon::Lock, Icon::Close, Icon::Plus, Icon::Check, Icon::ChevronRight, Icon::ChevronDown,
        Icon::ChevronUp,
        Icon::Grid, Icon::Window, Icon::Sliders, Icon::User, Icon::Home, Icon::Image, Icon::Refresh,
        Icon::ArrowLeft, Icon::ArrowRight, Icon::ArrowUp, Icon::ArrowUpDown,
        Icon::Cut, Icon::Copy, Icon::Paste,
    ];

    #[test]
    fn chaque_icone_s_allume_sans_deborder_et_a_toute_taille() {
        for &i in TOUTES {
            for s in [14, 24, 40, 64] {
                let n = lit(i, s);
                let total = (s * s) as usize;
                assert!(n > total / 40, "{i:?} @{s} : trop vide ({n})");
                assert!(n < total * 3 / 4, "{i:?} @{s} : trop plein ({n})");
            }
        }
    }

    #[test]
    fn les_icones_ne_touchent_pas_les_bords_de_la_boite() {
        // marge de 1 grille : aucune icône ne doit être rognée par sa boîte
        for &i in TOUTES {
            let s = 48;
            let mut cv = vec![0u8; (s * s * 4) as usize];
            draw_icon(&mut cv, s, s, i, 0, 0, s, 0xFFFFFFFF);
            let bord = |x: i32, y: i32| cv[((y * s + x) * 4 + 2) as usize];
            for k in 0..s {
                assert!(bord(k, 0) < 90 && bord(k, s - 1) < 90, "{i:?} touche haut/bas");
                assert!(bord(0, k) < 90 && bord(s - 1, k) < 90, "{i:?} touche gauche/droite");
            }
        }
    }

    #[test]
    fn la_batterie_se_remplit_avec_le_niveau() {
        assert!(lit(Icon::Battery(100), 48) > lit(Icon::Battery(50), 48));
        assert!(lit(Icon::Battery(50), 48) > lit(Icon::Battery(0), 48));
    }

    #[test]
    fn muet_et_volume_different() {
        assert_ne!(lit(Icon::Volume, 48), lit(Icon::VolumeMute, 48));
        assert_ne!(lit(Icon::Wifi, 48), lit(Icon::WifiOff, 48));
    }

    #[test]
    fn app_style_stable_et_distinct() {
        assert_eq!(app_style("yaor-files").icon, Icon::Folder);
        assert_eq!(app_style("Firefox"), app_style("firefox"), "insensible à la casse");
        assert_eq!(app_style("inconnu-1"), app_style("inconnu-1"));
        assert_ne!(app_style("inconnu-1").top, app_style("autre-app").top);
        assert_eq!(app_style("inconnu-1").icon, Icon::Window);
    }

    #[test]
    fn tuile_opaque_au_centre_transparente_aux_coins() {
        let s = 56;
        let mut cv = vec![0u8; (s * s * 4) as usize];
        draw_tile(&mut cv, s, s, 0, 0, s, app_style("yaor-files"), 0xFFFFFFFF);
        assert_eq!(&cv[0..4], &[0, 0, 0, 0], "coin intact");
        let c = ((s / 2 * s + 6) * 4) as usize;
        assert!(cv[c + 3] == 255 && cv[c + 2] > 150, "centre-gauche orange");
    }

    #[test]
    fn mix_et_hsv_bornes() {
        assert_eq!(mix(0xFF000000, 0xFFFFFFFF, 0.0), 0xFF000000);
        assert_eq!(mix(0xFF000000, 0xFFFFFFFF, 1.0), 0xFFFFFFFF);
        assert_eq!(hsv(0.0, 1.0, 1.0), 0xFFFF0000);
        assert_eq!(hsv(120.0, 1.0, 1.0), 0xFF00FF00);
    }
}
