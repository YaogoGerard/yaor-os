//! Rendu des cartes de notification (verre) via `Painter` — pur et testé.
//!
//! Une carte : tuile d'application (icône dessinée), titre, corps sur 3
//! lignes au plus, horodatage ; liseré rouge pour une notification
//! critique ; croix de fermeture au survol. Les cartes s'empilent de haut en
//! bas ; `layout` calcule les rectangles (hauteurs variables selon le texte)
//! et sert aussi au hit-test du clic.

use crate::{ago, Notification, Toast, Urgency};
use yaor_config::Profile;
use yaor_ui::icons::{AppStyle, Icon};
use yaor_ui::text::Weight;
use yaor_ui::{app_style, fit_text, wrap_text, Painter, Rect, Theme};

/// Largeur d'une carte — maquette 2026 : 284 × 78, `rounded 16`, padding 14.
pub const TOAST_W: i32 = 284;
/// Espace entre cartes.
pub const GAP: i32 = 10;
/// Marge autour de la pile (place pour l'ombre).
pub const PAD: i32 = 24;
const INNER: i32 = 14;
const ICON: i32 = 40;
const RADIUS: i32 = 16;
const MIN_H: i32 = 78;
/// Hauteur de la taskbar Classique (48) + respiration (12).
pub const TASKBAR_CLEARANCE: i32 = 60;
/// Hauteur de la barre Tiling (36) + respiration (12).
const TILING_BAR_CLEARANCE: i32 = 48;

/// Géométrie et ancrage des cartes selon le profil courant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToastStyle {
    /// Largeur d'une carte hors marge d'ombre.
    pub width: i32,
    /// Rayon des coins.
    pub radius: i32,
    /// Pile ancrée en bas (Classique : au-dessus de la taskbar).
    pub anchored_bottom: bool,
    pub margin_top: i32,
    pub margin_right: i32,
    pub margin_bottom: i32,
}

impl ToastStyle {
    /// Style par profil : Classique = carte large bas-droite au-dessus de
    /// la taskbar (rayon 8) ; Tiling = haut-droite sous la barre 36
    /// (rayon 10) ; macOS-like = 284 × 78 rayon 16 en haut-droite.
    pub const fn for_profile(profile: Option<Profile>) -> Self {
        match profile {
            Some(Profile::Classic) => Self {
                width: 360,
                radius: 8,
                anchored_bottom: true,
                margin_top: 0,
                margin_right: 12,
                margin_bottom: TASKBAR_CLEARANCE,
            },
            Some(Profile::Tiling) => Self {
                width: 320,
                radius: 10,
                anchored_bottom: false,
                margin_top: TILING_BAR_CLEARANCE,
                margin_right: 12,
                margin_bottom: 0,
            },
            Some(Profile::Macos) | None => Self {
                width: TOAST_W,
                radius: RADIUS,
                anchored_bottom: false,
                margin_top: 40,
                margin_right: 12,
                margin_bottom: 0,
            },
        }
    }

    /// Coin haut-gauche de la surface de la pile dans l'écran — sert aussi
    /// d'origine au flou du verre.
    pub fn origin(self, screen: (i32, i32), surface: (i32, i32)) -> (i32, i32) {
        let x = (screen.0 - surface.0 - self.margin_right).max(0);
        let y = if self.anchored_bottom {
            (screen.1 - surface.1 - self.margin_bottom).max(0)
        } else {
            self.margin_top
        };
        (x, y)
    }
}

/// Style d'icône : l'application, ou une cloche aux couleurs du bureau.
pub fn style_for(app: &str) -> AppStyle {
    if app.is_empty() || app == "yaor" {
        AppStyle {
            icon: Icon::Bell,
            top: 0xFFFF9A4A,
            bottom: 0xFFE8600A,
        }
    } else {
        app_style(app)
    }
}

/// Rectangles calculés pour une pile de cartes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackLayout {
    /// (id, rectangle) dans le repère de la surface (marge `PAD` incluse).
    pub rects: Vec<(u64, Rect)>,
    pub width: i32,
    pub height: i32,
}

fn text_x(r: &Rect) -> i32 {
    r.x + INNER + ICON + 12
}

fn text_w(width: i32) -> i32 {
    width - INNER - ICON - 12 - INNER - 18
}

/// Hauteur d'une carte pour ce texte.
fn card_height(p: &dyn Painter, n: &Notification, width: i32) -> i32 {
    let body = wrap_text(p, &n.body, text_w(width), 12, Weight::Regular, 3);
    (INNER + 18 + body.len() as i32 * 16 + INNER).max(MIN_H)
}

/// Calcule la pile (la plus ancienne en haut) pour le style donné.
pub fn layout_with(p: &dyn Painter, toasts: &[Toast], style: ToastStyle) -> StackLayout {
    let mut y = PAD;
    let mut rects = Vec::new();
    for t in toasts {
        let h = card_height(p, &t.n, style.width);
        rects.push((
            t.n.id,
            Rect {
                x: PAD,
                y,
                w: style.width,
                h,
            },
        ));
        y += h + GAP;
    }
    let height = if toasts.is_empty() { 0 } else { y - GAP + PAD };
    StackLayout {
        rects,
        width: style.width + 2 * PAD,
        height,
    }
}

/// Calcule la pile au style macOS-like (compatibilité ; cf. `layout_with`).
pub fn layout(p: &dyn Painter, toasts: &[Toast]) -> StackLayout {
    layout_with(p, toasts, ToastStyle::for_profile(None))
}

/// Zone de la croix de fermeture d'une carte.
pub fn close_rect(r: &Rect) -> Rect {
    Rect {
        x: r.x + r.w - INNER - 18,
        y: r.y + INNER - 2,
        w: 22,
        h: 22,
    }
}

/// Que touche (x, y) ? `Some((id, sur_la_croix))`.
pub fn hit(l: &StackLayout, x: i32, y: i32) -> Option<(u64, bool)> {
    let inside = |r: &Rect| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
    l.rects
        .iter()
        .find(|(_, r)| inside(r))
        .map(|(id, r)| (*id, inside(&close_rect(r))))
}

/// Dessine une carte.
pub fn paint_toast(
    p: &mut dyn Painter,
    th: &Theme,
    r: Rect,
    radius: i32,
    n: &Notification,
    hover: bool,
    now_ms: u64,
) {
    p.shadow(r, radius, 24, 8, 0x70000000);
    p.glass(r, radius, th.panel_bg);
    p.stroke_rrect(r, radius, 1, if hover { 0x38FFFFFF } else { 0x22FFFFFF });
    if n.urgency == Urgency::Critical {
        p.fill_rrect(
            Rect {
                x: r.x + 1,
                y: r.y + 16,
                w: 3,
                h: r.h - 32,
            },
            2,
            th.danger,
        );
    }
    p.tile(
        r.x + INNER,
        r.y + INNER,
        ICON,
        style_for(&n.app),
        0xFFFFFFFF,
    );

    let x = text_x(&r);
    let tw = text_w(r.w);
    let title = fit_text(p, &n.title, tw, 13, Weight::Bold);
    p.text(&title, x, r.y + INNER - 1, 13, Weight::Bold, th.text_fg);
    for (i, line) in wrap_text(p, &n.body, tw, 12, Weight::Regular, 3)
        .iter()
        .enumerate()
    {
        p.text(
            line,
            x,
            r.y + INNER + 19 + i as i32 * 16,
            12,
            Weight::Regular,
            th.text_gray,
        );
    }
    if hover {
        let c = close_rect(&r);
        p.fill_circle(c.x + 11, c.y + 11, 10, th.button_bg);
        p.icon(Icon::Close, c.x + 5, c.y + 5, 12, th.text_fg);
    } else if n.created_ms > 0 {
        let a = ago(now_ms, n.created_ms);
        let w = p.text_width(&a, 10, Weight::Regular);
        p.text(
            &a,
            r.x + r.w - INNER - w,
            r.y + INNER,
            10,
            Weight::Regular,
            th.text_gray,
        );
    }
}

/// Dessine toute la pile ; `hover` = carte survolée.
pub fn paint_stack(
    p: &mut dyn Painter,
    th: &Theme,
    l: &StackLayout,
    radius: i32,
    toasts: &[Toast],
    hover: Option<u64>,
    now_ms: u64,
) {
    for (id, r) in &l.rects {
        if let Some(t) = toasts.iter().find(|t| t.n.id == *id) {
            paint_toast(p, th, *r, radius, &t.n, hover == Some(*id), now_ms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Center, Notification};
    use yaor_ui::Recorder;

    fn toasts(ns: Vec<Notification>) -> Vec<Toast> {
        let mut c = Center::new();
        for n in ns {
            c.push(n, 0);
        }
        c.toasts().to_vec()
    }

    #[test]
    fn la_pile_s_empile_sans_chevauchement_et_les_hauteurs_varient() {
        let rec = Recorder::new(1, 1);
        let ts = toasts(vec![
            Notification::new("yaor-files", "Court", ""),
            Notification::new("foot", "Long", "Un corps qui prend plusieurs lignes parce qu'il est vraiment très long et détaillé pour la démonstration."),
        ]);
        let l = layout(&rec, &ts);
        assert_eq!(l.rects.len(), 2);
        let (a, b) = (l.rects[0].1, l.rects[1].1);
        assert_eq!(a.h, MIN_H, "carte sans corps : hauteur minimale");
        assert!(b.h > a.h, "corps long : carte plus haute");
        assert_eq!(b.y, a.y + a.h + GAP);
        assert_eq!(l.height, b.y + b.h + PAD);
        assert_eq!(layout(&rec, &[]).height, 0, "pile vide : surface vide");
    }

    #[test]
    fn le_profil_choisit_l_ancrage_et_la_geometrie() {
        let classic = ToastStyle::for_profile(Some(Profile::Classic));
        assert_eq!((classic.width, classic.radius), (360, 8));
        assert!(classic.anchored_bottom);
        assert_eq!(
            classic.origin((1280, 800), (408, 120)),
            (1280 - 408 - 12, 800 - 120 - 60)
        );
        let mac = ToastStyle::for_profile(Some(Profile::Macos));
        assert_eq!((mac.width, mac.radius), (TOAST_W, RADIUS));
        assert!(!mac.anchored_bottom);
        assert_eq!(mac.origin((1280, 800), (332, 120)), (1280 - 332 - 12, 40));
        let tiling = ToastStyle::for_profile(Some(Profile::Tiling));
        assert_eq!((tiling.width, tiling.radius), (320, 10));
        assert_eq!(
            tiling.origin((1280, 800), (368, 100)),
            (1280 - 368 - 12, 48)
        );
        let rec = Recorder::new(1, 1);
        let ts = toasts(vec![Notification::new(
            "x",
            "Classique",
            "Carte plus large",
        )]);
        let l = layout_with(&rec, &ts, classic);
        assert_eq!(l.rects[0].1.w, 360);
        assert_eq!(l.width, 360 + 2 * PAD);
    }

    #[test]
    fn hit_test_carte_et_croix() {
        let rec = Recorder::new(1, 1);
        let ts = toasts(vec![
            Notification::new("x", "a", "b"),
            Notification::new("y", "c", "d"),
        ]);
        let l = layout(&rec, &ts);
        let (id0, r0) = l.rects[0];
        let c = close_rect(&r0);
        assert_eq!(hit(&l, r0.x + 50, r0.y + 30), Some((id0, false)));
        assert_eq!(hit(&l, c.x + 5, c.y + 5), Some((id0, true)));
        assert_eq!(hit(&l, 2, 2), None, "marge d'ombre : rien");
        let (id1, r1) = l.rects[1];
        assert_eq!(hit(&l, r1.x + 10, r1.y + 10), Some((id1, false)));
    }

    #[test]
    fn la_carte_emet_les_bons_ordres() {
        let th = Theme::CANONIQUE;
        let mut n = Notification::new("yaor-files", "Copie terminée", "12 fichiers copiés");
        n.created_ms = 1000;
        let mut rec = Recorder::new(500, 200);
        let r = Rect {
            x: 24,
            y: 24,
            w: TOAST_W,
            h: MIN_H,
        };
        paint_toast(&mut rec, &th, r, RADIUS, &n, false, 1000 + 120_000);
        let t = rec.texts();
        assert!(t.contains(&"Copie terminée") && t.contains(&"12 fichiers copiés"));
        assert!(t.contains(&"il y a 2 min"));
        assert!(rec
            .cmds
            .iter()
            .any(|c| matches!(c, yaor_ui::Cmd::Glass(..))));
        assert!(rec.cmds.iter().any(|c| matches!(c, yaor_ui::Cmd::Tile(..))));
        // critique : liseré rouge ; survol : croix et plus d'horodatage
        n.urgency = Urgency::Critical;
        let mut rec2 = Recorder::new(500, 200);
        paint_toast(&mut rec2, &th, r, RADIUS, &n, true, 1000 + 120_000);
        assert!(rec2
            .cmds
            .iter()
            .any(|c| matches!(c, yaor_ui::Cmd::FillRRect(_, 2, col) if *col == th.danger)));
        assert!(rec2
            .cmds
            .iter()
            .any(|c| matches!(c, yaor_ui::Cmd::Icon(yaor_ui::Icon::Close, ..))));
        assert!(!rec2.texts().contains(&"il y a 2 min"));
    }

    #[test]
    fn titre_trop_long_est_tronque() {
        let th = Theme::CANONIQUE;
        let n = Notification::new("", &"Titre interminable ".repeat(8), "");
        let mut rec = Recorder::new(500, 200);
        paint_toast(
            &mut rec,
            &th,
            Rect {
                x: 0,
                y: 0,
                w: TOAST_W,
                h: MIN_H,
            },
            RADIUS,
            &n,
            false,
            0,
        );
        let t = rec.texts();
        assert!(t[0].ends_with('…') && rec.text_width(t[0], 13, Weight::Bold) <= text_w(TOAST_W));
    }

    /// `YAOR_PREVIEW_DIR=/tmp/x cargo test -p yaor-notify apercu` : pile de
    /// cartes en verre sur le fond d'écran.
    #[test]
    fn apercu_pile_de_cartes() {
        use yaor_ui::CpuPainter;
        let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/../yaor-assets/assets");
        let (sw, sh) = (1280i32, 720i32);
        let cfg = yaor_config::presets::glass_braise();
        // Aperçu en chrome Windows 11 neutre (profil Classique).
        let th = Theme::theme_for(Some(yaor_config::Profile::Classic), &cfg);
        let gcfg = Theme::acrylic_for(Some(yaor_config::Profile::Classic), &cfg);
        let wall = yaor_assets::wallpaper_argb(
            &format!("{assets}/fond_ecran.png"),
            true,
            sw as u32,
            sh as u32,
        );
        let kit = yaor_ui::GlassKit::build(&gcfg, (sw, sh), wall.clone()).expect("verre");
        let now = 1_700_000_000_000u64;
        let mut a = Notification::new(
            "yaor-files",
            "Copie terminée",
            "12 fichiers copiés vers Documents/Burkina.",
        );
        a.created_ms = now - 5_000;
        let mut b = Notification::new("foot", "Compilation réussie", "cargo build --release : 0 avertissement, 3 crates compilées en 12,4 s. Le binaire est prêt dans target/release.");
        b.created_ms = now - 130_000;
        let mut c = Notification::new("", "Batterie faible", "Il reste 9 %. Branchez le chargeur.");
        c.urgency = Urgency::Critical;
        c.created_ms = now - 20_000;
        let ts = toasts(vec![a, b, c]);
        let probe = yaor_ui::Recorder::new(1, 1);
        let l = layout(&probe, &ts);
        // Windows 11 : les notifications sortent du BAS-DROITE (au-dessus
        // de la taskbar), comme le centre de contrôle.
        let origin = (sw - l.width - 16, (sh - l.height - 12).max(0));
        let mut buf = vec![0u8; (l.width * l.height * 4) as usize];
        {
            let mut p =
                CpuPainter::new_premul(&mut buf, l.width, l.height).with_glass(Some(&kit), origin);
            paint_stack(&mut p, &th, &l, RADIUS, &ts, Some(ts[1].n.id), now);
        }
        assert!(
            buf.chunks_exact(4).any(|px| px[3] == 255),
            "des pixels opaques"
        );
        if let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") {
            let mut desk = wall.unwrap_or_else(|| vec![24u8; (sw * sh * 4) as usize]);
            yaor_ui::blit(
                &mut desk, sw, sh, origin.0, origin.1, &buf, l.width, l.height,
            );
            let mut out = format!("P6\n{sw} {sh}\n255\n").into_bytes();
            for px in desk.chunks_exact(4) {
                out.extend_from_slice(&[px[2], px[1], px[0]]);
            }
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(format!("{dir}/notifications.ppm"), out).unwrap();
        }
    }
}
