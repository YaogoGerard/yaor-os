// Composants du socle (maquettes 2026) — rendu pur sur le trait `Painter`.
//
// Jetons : `maquettes/ui-ux/screens/yaor-desktop-tokens.md`, section
// « Socle — 17 pages » (champs, boutons, menus, jauges, étiquettes, listes,
// dialogues) — les exports PNG font foi. Règles (`04-color.md` § 4) : aucune
// couleur locale (tout vient du `Theme` ou d'une teinte alpha de l'accent) ;
// un état n'est jamais porté par la seule couleur (forme ou libellé l'porte
// aussi). Chaque widget = des fonctions pures, donc testables sans session.
//
// Typographie : la face « Bold » embarquée est Inter SemiBold (600) — les
// libellés 12/700 et 10/600 du socle utilisent `Weight::Bold` (au plus proche
// des deux faces incorporées : Regular 400, SemiBold 600).

use crate::glass::Rect;
use crate::icons::{self, Icon};
use crate::paint::{fit_text, Painter};
use crate::text::{text_height, Weight};
use crate::theme::{dim, Theme};

/// Couleur à alpha fixé (RVB conservé) — teintes d'accent du socle
/// (`#E8862E26` sélection de menu, `#E8862E1F` ligne de liste,
/// `#E8862E33` anneau de focus).
pub fn tint(color: u32, a: u8) -> u32 {
    (color & 0x00FF_FFFF) | ((a as u32) << 24)
}

/// Progression d'animation 0..1 : ease-out cubique — démarre vite,
/// s'arrête en douceur (spec d'enrichissement § 8 `easeOut` ; même formule
/// que l'animation d'ouverture des fenêtres du compositor et que le
/// glissement du volet menu). Bornée, sans panique.
pub fn ease_out(t: f32) -> f32 {
    if t <= 0.0 {
        0.0
    } else if t >= 1.0 {
        1.0
    } else {
        1.0 - (1.0 - t).powi(3)
    }
}

/// Filet blanc alpha — « Trait » des maquettes (`#FFFFFF12` intérieur,
/// `#FFFFFF14` champs de saisie).
pub fn hairline(a: u8) -> u32 {
    tint(0x00FF_FFFF, a)
}

/// Origine y d'un texte centré verticalement dans une boîte de `box_h`.
fn centered_y(box_h: i32, text_size: u32) -> i32 {
    ((box_h - text_height(text_size)) / 2).max(0)
}

// --- Bouton (socle 05 · 13) ---------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonState {
    Rest,
    Hover,
    Focus,
    Pressed,
    Disabled,
}

/// Hauteur du bouton — socle : 32 à 36 px.
pub const BUTTON_H: i32 = 34;
const BUTTON_PAD_X: i32 = 15; // socle : 14 à 15
const BUTTON_RADIUS: i32 = 8;
const BUTTON_TEXT: u32 = 12; // socle : texte 12/700

/// Largeur d'un bouton pour un libellé — même mesure que [`button`]
/// (texte 12/700, marge 15 par côté, plancher [`BUTTON_H`]). À utiliser
/// pour les zones de clic : le dessin et le test de clic partagent alors
/// une source unique.
pub fn button_width(label: &str) -> i32 {
    (crate::text::text_width(label, BUTTON_TEXT, Weight::Bold) + 2 * BUTTON_PAD_X).max(BUTTON_H)
}

/// Bouton : aplat + filet + texte centré ; l'anneau de focus (socle 13 :
/// `0 0 0 3` teinté + bordure accent) se dessine hors de la boîte. Renvoie
/// le rect dessiné (largeur mesurée).
pub fn button(
    p: &mut dyn Painter,
    t: &Theme,
    kind: ButtonKind,
    state: ButtonState,
    label: &str,
    x: i32,
    y: i32,
) -> Rect {
    let w = button_width(label);
    let r = Rect { x, y, w, h: BUTTON_H };
    let (bg, fg, border) = match (kind, state) {
        (_, ButtonState::Disabled) => (t.surface_card, t.text_muted, hairline(0x0A)),
        (ButtonKind::Primary, ButtonState::Pressed) => (dim(t.accent, 0.90), t.panel_bg, 0),
        (ButtonKind::Primary, ButtonState::Hover) => (icons::mix(t.accent, 0x00FF_FFFF, 0.06), t.panel_bg, 0),
        (ButtonKind::Primary, _) => (t.accent, t.panel_bg, 0),
        (ButtonKind::Danger, ButtonState::Pressed) => (dim(t.danger, 0.90), t.panel_bg, 0),
        (ButtonKind::Danger, ButtonState::Hover) => (icons::mix(t.danger, 0x00FF_FFFF, 0.06), t.panel_bg, 0),
        (ButtonKind::Danger, _) => (t.danger, t.panel_bg, 0),
        (ButtonKind::Ghost, ButtonState::Hover) => (tint(t.accent, 0x1F), t.accent, 0),
        (ButtonKind::Ghost, _) => (0, t.accent, 0),
        (_, ButtonState::Pressed) => (dim(t.surface_card, 0.94), t.text_fg, hairline(0x0A)),
        (_, ButtonState::Hover) => (
            icons::mix(t.surface_card, 0x00FF_FFFF, 0.04),
            t.text_fg,
            hairline(0x14),
        ),
        (_, _) => (t.surface_card, t.text_fg, hairline(0x14)),
    };
    if bg != 0 {
        p.fill_rrect(r, BUTTON_RADIUS, bg);
    }
    if border != 0 {
        p.stroke_rrect(r, BUTTON_RADIUS, 1, border);
    }
    if state == ButtonState::Focus {
        focus_ring(p, t, r, BUTTON_RADIUS);
    }
    let avail = (w - 2 * BUTTON_PAD_X).max(1);
    let text = fit_text(p, label, avail, BUTTON_TEXT, Weight::Bold);
    let tx = x + (w - p.text_width(&text, BUTTON_TEXT, Weight::Bold)) / 2;
    p.text(
        &text,
        tx,
        y + centered_y(BUTTON_H, BUTTON_TEXT),
        BUTTON_TEXT,
        Weight::Bold,
        fg,
    );
    r
}

/// Anneau de focus commun (socle 13) : halo accent 3 px + bordure 1 px.
fn focus_ring(p: &mut dyn Painter, t: &Theme, r: Rect, radius: i32) {
    let outer = Rect {
        x: r.x - 3,
        y: r.y - 3,
        w: r.w + 6,
        h: r.h + 6,
    };
    p.stroke_rrect(outer, radius + 3, 3, tint(t.accent, 0x33));
    p.stroke_rrect(r, radius, 1, t.accent);
}

// --- Champ de saisie (socle 07 · 13) -------------------------------------------

/// Hauteur du champ — socle : 36 px.
pub const FIELD_H: i32 = 36;
const FIELD_RADIUS: i32 = 8;
const FIELD_ICON: i32 = 14; // socle : icône 14
const FIELD_TEXT: u32 = 12;

/// Champ : surface contenu, filet 1 px (`placeholder` = texte d'aide gris),
/// anneau de focus quand `focused`.
pub fn field(
    p: &mut dyn Painter,
    t: &Theme,
    x: i32,
    y: i32,
    w: i32,
    value: &str,
    placeholder: bool,
    focused: bool,
    icon: Option<Icon>,
) {
    let r = Rect { x, y, w, h: FIELD_H };
    p.fill_rrect(r, FIELD_RADIUS, t.surface_content);
    p.stroke_rrect(r, FIELD_RADIUS, 1, if focused { t.accent } else { hairline(0x14) });
    if focused {
        focus_ring(p, t, r, FIELD_RADIUS);
    }
    let mut tx = x + 11;
    if let Some(ic) = icon {
        p.icon(ic, tx, y + (FIELD_H - FIELD_ICON) / 2, FIELD_ICON, t.text_muted);
        tx += FIELD_ICON + 8;
    }
    let text = fit_text(p, value, (w - (tx - x) - 11).max(1), FIELD_TEXT, Weight::Regular);
    p.text(
        &text,
        tx,
        y + centered_y(FIELD_H, FIELD_TEXT),
        FIELD_TEXT,
        Weight::Regular,
        if placeholder { t.text_muted } else { t.text_fg },
    );
}

// --- Jauge et curseur (socle 06) -------------------------------------------------

/// Rail — socle : 4 à 5 px.
pub const GAUGE_RAIL: i32 = 4;
const GAUGE_KNOB: i32 = 14; // socle : poignée 14

/// Jauge de progression : rail deux tons (accent + filet blanc alpha),
/// `frac` borné à 0..=1.
pub fn gauge(p: &mut dyn Painter, t: &Theme, x: i32, y: i32, w: i32, frac: f64) {
    let frac = frac.clamp(0.0, 1.0);
    p.fill_rrect(Rect { x, y, w, h: GAUGE_RAIL }, 2, hairline(0x12));
    let fw = ((w as f64) * frac).round() as i32;
    if fw > 0 {
        p.fill_rrect(Rect { x, y, w: fw, h: GAUGE_RAIL }, 2, t.accent);
    }
}

/// Curseur = jauge + poignée 14 px centrée sur la valeur. `off` (socle 13 :
/// désactivé) gomme l'accent — remplissage et poignée neutres, la position
/// reste visible.
pub fn slider(p: &mut dyn Painter, t: &Theme, x: i32, y: i32, w: i32, frac: f64, off: bool) {
    let frac = frac.clamp(0.0, 1.0);
    p.fill_rrect(Rect { x, y, w, h: GAUGE_RAIL }, 2, hairline(0x12));
    let fw = ((w as f64) * frac).round() as i32;
    let fill = if off { dim(t.text_gray, 0.55) } else { t.accent };
    if fw > 0 {
        p.fill_rrect(Rect { x, y, w: fw, h: GAUGE_RAIL }, 2, fill);
    }
    let cx = x + ((w as f64) * frac).round() as i32;
    let knob = if off { dim(t.text_gray, 0.8) } else { t.text_fg };
    p.fill_circle(cx, y + GAUGE_RAIL / 2, GAUGE_KNOB / 2, knob);
}

// --- Étiquette d'état (socle 06) --------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Warn,
    Danger,
    Neutral,
}

impl Tone {
    fn color(self, t: &Theme) -> u32 {
        match self {
            Tone::Ok => t.ok,
            Tone::Warn => t.warn,
            Tone::Danger => t.danger,
            Tone::Neutral => t.text_gray,
        }
    }
}

/// Hauteur — pilule compacte du socle.
pub const LABEL_H: i32 = 20;
const LABEL_RADIUS: i32 = 5; // socle : rounded 5
const LABEL_TEXT: u32 = 10;  // socle : texte 9.5/600 → 10 au plus proche

/// Étiquette d'état : pilule teintée, point 5 px + texte — l'état est porté
/// par la forme (point) autant que par la couleur.
pub fn status_label(p: &mut dyn Painter, t: &Theme, x: i32, y: i32, text: &str, tone: Tone) -> Rect {
    let c = tone.color(t);
    let tw = p.text_width(text, LABEL_TEXT, Weight::Bold);
    let w = tw + 8 + 5 + 6 + 8;
    let r = Rect { x, y, w, h: LABEL_H };
    p.fill_rrect(r, LABEL_RADIUS, tint(c, 0x18));
    p.fill_circle(x + 8 + 2, y + LABEL_H / 2, 2, c);
    p.text(
        text,
        x + 8 + 5 + 6,
        y + centered_y(LABEL_H, LABEL_TEXT),
        LABEL_TEXT,
        Weight::Bold,
        c,
    );
    r
}

// --- Menu / popover (socle 08) ------------------------------------------------------

/// Ligne de menu : libellé, raccourci (optionnel), coché (optionnel).
#[derive(Debug, Clone, Copy)]
pub struct MenuRow<'a> {
    pub label: &'a str,
    pub shortcut: &'a str,
    pub checked: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum MenuEntry<'a> {
    Row(MenuRow<'a>),
    Sep,
}

/// Hauteur d'un item — socle : 28 à 32.
pub const MENU_ITEM_H: i32 = 30;
const MENU_PAD: i32 = 6; // socle : padding 5 à 7
const MENU_RADIUS: i32 = 6; // socle : item rounded 6
const MENU_TEXT: u32 = 12;

/// Menu / popover : surface élevée + ombre portée, items teints à la
/// sélection (`#E8862E26`), coches accent, séparateurs filet. Renvoie le
/// rect de la carte.
pub fn menu(
    p: &mut dyn Painter,
    t: &Theme,
    x: i32,
    y: i32,
    w: i32,
    entries: &[MenuEntry<'_>],
    selected: Option<usize>,
) -> Rect {
    let mut h = 2 * MENU_PAD;
    for e in entries {
        h += match e {
            MenuEntry::Row(_) => MENU_ITEM_H,
            MenuEntry::Sep => 9,
        };
    }
    let r = Rect { x, y, w, h };
    p.shadow(r, 10, 10, 6, tint(0x00_00_00, 0xB3));
    p.fill_rrect(r, 10, t.surface_elevated);
    p.stroke_rrect(r, 10, 1, hairline(0x0A));
    let mut iy = y + MENU_PAD;
    for (i, e) in entries.iter().enumerate() {
        match e {
            MenuEntry::Sep => {
                let sx = x + MENU_PAD + 4;
                p.fill_rect(Rect { x: sx, y: iy + 4, w: w - 2 * (MENU_PAD + 4), h: 1 }, hairline(0x0A));
                iy += 9;
            }
            MenuEntry::Row(row) => {
                let ir = Rect { x: x + MENU_PAD, y: iy, w: w - 2 * MENU_PAD, h: MENU_ITEM_H };
                if selected == Some(i) {
                    p.fill_rrect(ir, MENU_RADIUS, tint(t.accent, 0x26));
                }
                let ty = iy + centered_y(MENU_ITEM_H, MENU_TEXT);
                let mut tx = ir.x + 10;
                if row.checked {
                    p.icon(Icon::Check, ir.x + 8, iy + (MENU_ITEM_H - 14) / 2, 14, t.accent);
                    tx += 14 + 6;
                }
                let sw = if row.shortcut.is_empty() {
                    0
                } else {
                    p.text_width(row.shortcut, MENU_TEXT, Weight::Regular) + 12
                };
                let label = fit_text(p, row.label, (ir.w - (tx - ir.x) - 10 - sw).max(1), MENU_TEXT, Weight::Regular);
                p.text(&label, tx, ty, MENU_TEXT, Weight::Regular, t.text_fg);
                if !row.shortcut.is_empty() {
                    let kx = ir.x + ir.w - 10 - p.text_width(row.shortcut, MENU_TEXT, Weight::Regular);
                    p.text(row.shortcut, kx, ty, MENU_TEXT, Weight::Regular, t.text_muted);
                }
                iy += MENU_ITEM_H;
            }
        }
    }
    r
}

// --- Ligne de liste (socle 11) ---------------------------------------------------------

/// Hauteur — socle : 38 à 40.
pub const LIST_ROW_H: i32 = 40;
const LIST_RADIUS: i32 = 6;
const LIST_TEXT: u32 = 12;
const LIST_META: u32 = 10;

/// Ligne de liste : libellé à gauche, métadonnée à droite, sélection teinte
/// (`#E8862E1F`).
pub fn list_row(
    p: &mut dyn Painter,
    t: &Theme,
    x: i32,
    y: i32,
    w: i32,
    selected: bool,
    label: &str,
    meta: &str,
) {
    let r = Rect { x, y, w, h: LIST_ROW_H };
    if selected {
        p.fill_rrect(r, LIST_RADIUS, tint(t.accent, 0x1F));
    }
    let mw = p.text_width(meta, LIST_META, Weight::Regular);
    let label = fit_text(p, label, (w - 24 - mw - 12).max(1), LIST_TEXT, Weight::Regular);
    p.text(
        &label,
        x + 12,
        y + centered_y(LIST_ROW_H, LIST_TEXT),
        LIST_TEXT,
        Weight::Regular,
        t.text_fg,
    );
    if !meta.is_empty() {
        p.text(meta, x + w - 12 - mw, y + centered_y(LIST_ROW_H, LIST_META), LIST_META, Weight::Regular, t.text_muted);
    }
}

// --- Dialogue (socle 09 · Cupertino) ------------------------------------------------------

/// Rayon du dialogue — Cupertino : rounded 18.
pub const DIALOG_RADIUS: i32 = 18;
/// Marge intérieure — Cupertino : padding 24.
pub const DIALOG_PAD: i32 = 24;
const DIALOG_TITLE: u32 = 17; // Cupertino : titre de dialogue 17/700

/// Dialogue : ombre portée, surface élevée, titre. Renvoie le rect du
/// contenu (sous le titre) que l'appelant remplit.
pub fn dialog(p: &mut dyn Painter, t: &Theme, x: i32, y: i32, w: i32, h: i32, title: &str) -> Rect {
    let r = Rect { x, y, w, h };
    p.shadow(r, 16, 20, 10, tint(0x00_00_00, 0xD9));
    p.fill_rrect(r, DIALOG_RADIUS, t.surface_elevated);
    p.stroke_rrect(r, DIALOG_RADIUS, 1, hairline(0x0A));
    p.text(title, x + DIALOG_PAD, y + DIALOG_PAD, DIALOG_TITLE, Weight::Bold, t.text_fg);
    Rect {
        x: x + DIALOG_PAD,
        y: y + DIALOG_PAD + text_height(DIALOG_TITLE) + 12,
        w: (w - 2 * DIALOG_PAD).max(1),
        h: (h - 2 * DIALOG_PAD - text_height(DIALOG_TITLE) - 12).max(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::CpuPainter;

    const W: i32 = 320;
    const H: i32 = 200;

    fn bg(t: &Theme) -> Vec<u8> {
        let mut buf = vec![0u8; (W * H * 4) as usize];
        let mut p = CpuPainter::new(&mut buf, W, H);
        p.fill_rect(Rect { x: 0, y: 0, w: W, h: H }, t.surface_content);
        buf
    }

    /// Pixel RGB du buffer Argb8888 (octets B, G, R, A).
    fn rgb(buf: &[u8], x: i32, y: i32) -> (u8, u8, u8) {
        let i = ((y * W + x) * 4) as usize;
        (buf[i + 2], buf[i + 1], buf[i])
    }

    fn painter(buf: &mut Vec<u8>) -> CpuPainter<'_> {
        CpuPainter::new(buf, W, H)
    }

    fn fnv(buf: &[u8]) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        for b in buf {
            h = (h ^ *b as u64).wrapping_mul(0x100000001b3);
        }
        h
    }

    #[test]
    fn bouton_primaire_aplat_ambre() {
        let t = Theme::CANONIQUE;
        let mut buf = bg(&t);
        {
            let mut p = painter(&mut buf);
            button(&mut p, &t, ButtonKind::Primary, ButtonState::Rest, "Appliquer", 20, 20);
        }
        // Zone de remplissage à gauche du texte (pad 15) : ambre plein.
        let (r, g, b) = rgb(&buf, 24, 20 + BUTTON_H / 2);
        let a = t.accent & 0x00FF_FFFF;
        assert!((r as u32 & 0xFF) <= (a >> 16) + 2 && (r as u32) >= (a >> 16), "rouge {r}");
        assert!(b < 0x60, "bleu résiduel {b}");
        assert!(g > 0x60, "vert {g}");
    }

    #[test]
    fn largeur_annoncee_egale_largeur_dessinee() {
        // Zones de clic : `button_width` doit rendre exactement le rect de
        // `button` pour les libellés du dialog des profils.
        let t = Theme::CANONIQUE;
        for label in ["Annuler", "Appliquer"] {
            let mut buf = bg(&t);
            let mut p = painter(&mut buf);
            let r = button(&mut p, &t, ButtonKind::Primary, ButtonState::Rest, label, 20, 20);
            assert_eq!(r.w, button_width(label), "{label}");
            assert_eq!(r.h, BUTTON_H);
        }
    }

    #[test]
    fn etats_de_bouton_ne_tombent_pas_les_un_autre() {
        let t = Theme::CANONIQUE;
        let hashes: Vec<u64> = [
            ButtonState::Rest,
            ButtonState::Hover,
            ButtonState::Focus,
            ButtonState::Pressed,
            ButtonState::Disabled,
        ]
        .iter()
        .map(|s| {
            let mut buf = bg(&t);
            {
                let mut p = painter(&mut buf);
                button(&mut p, &t, ButtonKind::Primary, *s, "Appliquer", 20, 20);
            }
            fnv(&buf)
        })
        .collect();
        for i in 0..hashes.len() {
            for j in i + 1..hashes.len() {
                assert_ne!(hashes[i], hashes[j], "états {i} et {j} identiques");
            }
        }
    }

    #[test]
    fn bouton_dangereux_et_fantome() {
        let t = Theme::CANONIQUE;
        let mut buf = bg(&t);
        {
            let mut p = painter(&mut buf);
            button(&mut p, &t, ButtonKind::Danger, ButtonState::Rest, "Fermer", 20, 20);
            button(&mut p, &t, ButtonKind::Ghost, ButtonState::Rest, "Annuler", 140, 20);
        }
        let (r, _, _) = rgb(&buf, 24, 20 + BUTTON_H / 2);
        assert!(r > 0xC0, "danger rouge : {r}");
        // Fantôme : pas d'aplat — le fond du champ reste visible.
        assert_eq!(rgb(&buf, 144, 20 + BUTTON_H / 2), rgb(&buf, 300, 180), "fantôme transparent");
    }

    #[test]
    fn champ_focalise_bordure_accent() {
        let t = Theme::CANONIQUE;
        let mut buf = bg(&t);
        {
            let mut p = painter(&mut buf);
            field(&mut p, &t, 20, 20, 200, "Rechercher…", true, true, None);
        }
        let (r, g, b) = rgb(&buf, 120, 20);
        assert!(r > 0xC0 && g > 0x60 && b < 0x60, "bordure accent : {r},{g},{b}");
    }

    #[test]
    fn jauge_deux_tons_selon_la_fraction() {
        let t = Theme::CANONIQUE;
        let mut buf = bg(&t);
        {
            let mut p = painter(&mut buf);
            gauge(&mut p, &t, 20, 60, 200, 0.5);
        }
        let y = 60 + GAUGE_RAIL / 2;
        let (rl, _, _) = rgb(&buf, 30, y);
        let (rr, _, _) = rgb(&buf, 210, y);
        assert!(rl > 0xC0, "moitié gauche ambre : {rl}");
        assert!(rr < 0x40, "moitié droite rail neutre : {rr}");
        // Fraction bornée : > 1 ne déborde pas.
        gauge(&mut painter(&mut buf), &t, 20, 90, 200, 4.0);
        let (re, _, _) = rgb(&buf, 218, 90 + GAUGE_RAIL / 2);
        assert!(re > 0xC0, "bord droit plein : {re}");
    }

    #[test]
    fn menu_selection_teinte_et_coche() {
        let t = Theme::CANONIQUE;
        let entries = [
            MenuEntry::Row(MenuRow { label: "Réduire", shortcut: "Mod+M", checked: false }),
            MenuEntry::Sep,
            MenuEntry::Row(MenuRow { label: "Fermer", shortcut: "", checked: true }),
        ];
        let mut sel = bg(&t);
        {
            let mut p = painter(&mut sel);
            menu(&mut p, &t, 20, 20, 220, &entries, Some(2));
        }
        let mut none = bg(&t);
        {
            let mut p = painter(&mut none);
            menu(&mut p, &t, 20, 20, 220, &entries, None);
        }
        assert_ne!(fnv(&sel), fnv(&none), "la sélection teinte l'item");
        // Coche : icône accent à gauche de l'item 2 (comptée en pixels —
        // les traits fins sont anti-aliasés, un pixel seul ne suffit pas).
        let ix = 20 + MENU_PAD + 8;
        let iy2 = 20 + MENU_PAD + MENU_ITEM_H + 9 + (MENU_ITEM_H - 14) / 2;
        let mut n = 0;
        for yy in iy2..iy2 + 14 {
            for xx in ix..ix + 14 {
                let (r, g, b) = rgb(&sel, xx, yy);
                if r > 0xB0 && g > 0x50 && b < 0x70 {
                    n += 1;
                }
            }
        }
        assert!(n >= 3, "coche ambre : {n} pixels");
    }

    #[test]
    fn etiquette_etat_point_colore() {
        let t = Theme::CANONIQUE;
        let mut buf = bg(&t);
        let r = {
            let mut p = painter(&mut buf);
            status_label(&mut p, &t, 20, 20, "Sain", Tone::Ok)
        };
        assert!(r.w > 40, "largeur mesurée : {}", r.w);
        let (pr, pg, pb) = rgb(&buf, 20 + 10, 20 + LABEL_H / 2);
        assert!(pr < 0xA0 && pg > 0xC0 && pb < 0xA0, "point succès : {pr},{pg},{pb}");
    }

    #[test]
    fn ligne_de_liste_selectionnee() {
        let t = Theme::CANONIQUE;
        let mut on = bg(&t);
        {
            let mut p = painter(&mut on);
            list_row(&mut p, &t, 20, 20, 280, true, "Documents", "12 éléments");
        }
        let mut off = bg(&t);
        {
            let mut p = painter(&mut off);
            list_row(&mut p, &t, 20, 20, 280, false, "Documents", "12 éléments");
        }
        assert_ne!(fnv(&on), fnv(&off), "sélection teinte");
        // Métadonnée à droite, lisible (texte gris ternaire).
        let (mr, mg, mb) = rgb(&on, 20 + 280 - 16, 20 + LIST_ROW_H / 2);
        assert!(mr > mg && mg > mb, "métadonnée présente : {mr},{mg},{mb}");
    }

    #[test]
    fn dialogue_renvoie_un_contenu_interieur() {
        let t = Theme::CANONIQUE;
        let mut buf = bg(&t);
        let content = {
            let mut p = painter(&mut buf);
            dialog(&mut p, &t, 40, 20, 240, 160, "Profils de bureau")
        };
        assert_eq!(content.w, 240 - 2 * DIALOG_PAD);
        assert!(content.x == 40 + DIALOG_PAD && content.y > 20 + DIALOG_PAD);
        // Surface élevée au centre-haut, titre visible.
        let (er, eg, eb) = rgb(&buf, 160, 24);
        assert_eq!((er, eg, eb) >= (0x10, 0x10, 0x15), true, "surface élevée : {er},{eg},{eb}");
    }

    #[test]
    fn curseur_poignee_claire() {
        let t = Theme::CANONIQUE;
        let mut buf = bg(&t);
        {
            let mut p = painter(&mut buf);
            slider(&mut p, &t, 20, 60, 200, 0.5, false);
        }
        let (kr, kg, kb) = rgb(&buf, 120, 60 + GAUGE_RAIL / 2);
        assert!(kr > 0xC0 && kg > 0xC0 && kb > 0xC0, "poignée claire : {kr},{kg},{kb}");
        // Remplissage ambre à mi-course.
        let (fr, _, fb) = rgb(&buf, 60, 60 + GAUGE_RAIL / 2);
        assert!(fr > 0xC0 && fb < 0x60, "remplissage ambre : {fr},{fb}");
    }

    #[test]
    fn curseur_desactive_sans_accent() {
        let t = Theme::CANONIQUE;
        let mut buf = bg(&t);
        {
            let mut p = painter(&mut buf);
            slider(&mut p, &t, 20, 60, 200, 0.5, true);
        }
        let (fr, fg, fb) = rgb(&buf, 60, 60 + GAUGE_RAIL / 2);
        assert!(fr < 0xC0 || fb > 0x60, "pas d'ambre désactivé : {fr},{fg},{fb}");
    }

    /// `YAOR_PREVIEW_DIR=/tmp/x cargo test -p yaor-ui apercu` : planche
    /// des 4 genres × 5 états du bouton, pour la revue visuelle hors QEMU.
    #[test]
    fn apercu_planche_boutons() {
        let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") else {
            return;
        };
        let (pw, ph) = (380, 500);
        let t = Theme::CANONIQUE;
        let mut buf = vec![0u8; (pw * ph * 4) as usize];
        {
            let mut p = CpuPainter::new(&mut buf, pw, ph);
            p.fill_rect(Rect { x: 0, y: 0, w: pw, h: ph }, t.surface_content);
        }
        let kinds = [
            ButtonKind::Primary,
            ButtonKind::Secondary,
            ButtonKind::Ghost,
            ButtonKind::Danger,
        ];
        let states = [
            ButtonState::Rest,
            ButtonState::Hover,
            ButtonState::Focus,
            ButtonState::Pressed,
            ButtonState::Disabled,
        ];
        for (ki, kind) in kinds.iter().enumerate() {
            for (si, state) in states.iter().enumerate() {
                let x = 20 + (ki as i32 % 2) * 180;
                let y = 20 + (ki as i32 / 2 * 5 + si as i32) * 44;
                let mut p = CpuPainter::new(&mut buf, pw, ph);
                button(&mut p, &t, *kind, *state, "Appliquer", x, y);
            }
        }
        let mut out = format!("P6\n{pw} {ph}\n255\n").into_bytes();
        for px in buf.chunks_exact(4) {
            out.extend_from_slice(&[px[2], px[1], px[0]]);
        }
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(format!("{dir}/widgets-boutons.ppm"), out).unwrap();
    }
}