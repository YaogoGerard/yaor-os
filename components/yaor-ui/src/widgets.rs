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
use crate::icons::Icon;
use crate::paint::{fit_text, wrap_text, Painter};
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
// Les widgets utilisent `t.hairline(a)` (inverse en thème clair) ; la
// fonction libre reste pour les appelants sans thème sous la main.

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
/// `0 0 0 3` teinté + bordure accent) se dessine hors de la boîte.
///
/// États (planche 13) : le survol ne change JAMAIS la géométrie ;
/// l'appui décale la boîte d'1 px vers le bas (la zone de clic reste la
/// boîte d'origine — renvoyée inchangée) ; désactivé = opacité 40 %.
/// Renvoie le rect dessiné (largeur mesurée) — zone de clic stable.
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
    // Appui : décalage d'1 px (planche 13 « Décalage d'appui 1 px ») —
    // seule la peinture bouge, pas la zone de clic.
    let (dx, dy) = if state == ButtonState::Pressed {
        (0, 1)
    } else {
        (0, 0)
    };
    let rp = Rect { x: x + dx, y: y + dy, w, h: BUTTON_H };
    // Désactivé : opacité 40 % (planche 13 « Désactivé opacité 40 % »).
    let fade = if state == ButtonState::Disabled {
        Some(0x66u8)
    } else {
        None
    };
    let (bg, fg, border) = match (kind, state) {
        (_, ButtonState::Disabled) => (t.surface_card, t.text_muted, t.hairline(0x0A)),
        (ButtonKind::Primary, ButtonState::Pressed) => (dim(t.accent, 0.90), t.panel_bg, 0),
        (ButtonKind::Primary, ButtonState::Hover) => (t.lift(t.accent, 0.06), t.panel_bg, 0),
        (ButtonKind::Primary, _) => (t.accent, t.panel_bg, 0),
        (ButtonKind::Danger, ButtonState::Pressed) => (dim(t.danger, 0.90), t.panel_bg, 0),
        (ButtonKind::Danger, ButtonState::Hover) => (t.lift(t.danger, 0.06), t.panel_bg, 0),
        (ButtonKind::Danger, _) => (t.danger, t.panel_bg, 0),
        (ButtonKind::Ghost, ButtonState::Hover) => (tint(t.accent, 0x1F), t.accent, 0),
        (ButtonKind::Ghost, _) => (0, t.accent, 0),
        (_, ButtonState::Pressed) => (dim(t.surface_card, 0.94), t.text_fg, t.hairline(0x0A)),
        (_, ButtonState::Hover) => (
            t.lift(t.surface_card, 0.04),
            t.text_fg,
            t.hairline(0x14),
        ),
        (_, _) => (t.surface_card, t.text_fg, t.hairline(0x14)),
    };
    let (bg, fg, border) = match fade {
        // Les composants absents (0) restent absents — un `tint(0, a)`
        // deviendrait une couleur noire translucide parasite.
        Some(a) => (
            if bg != 0 {
                tint(bg, a)
            } else {
                0
            },
            tint(fg, a),
            if border != 0 {
                tint(border, a)
            } else {
                0
            },
        ),
        None => (bg, fg, border),
    };
    // Ombre au repos (planche 13 : « 0 2 6 #00000040 ») — boutons pleins
    // seulement : le Ghost est sans aplique, une ombre traherait sa
    // transparence. Désactivé : l'ombre fondu avec le bouton (40 %).
    if kind != ButtonKind::Ghost {
        let sa = if fade.is_some() { 0x1A } else { 0x40 };
        p.shadow(r, BUTTON_RADIUS, 6, 2, tint(0x00_00_00, sa));
    }
    if bg != 0 {
        p.fill_rrect(rp, BUTTON_RADIUS, bg);
    }
    if border != 0 {
        p.stroke_rrect(rp, BUTTON_RADIUS, 1, border);
    }
    if state == ButtonState::Focus {
        focus_ring(p, t, rp, BUTTON_RADIUS);
    }
    let avail = (w - 2 * BUTTON_PAD_X).max(1);
    let text = fit_text(p, label, avail, BUTTON_TEXT, Weight::Bold);
    let tx = x + dx + (w - p.text_width(&text, BUTTON_TEXT, Weight::Bold)) / 2;
    p.text(
        &text,
        tx,
        y + dy + centered_y(BUTTON_H, BUTTON_TEXT),
        BUTTON_TEXT,
        Weight::Bold,
        fg,
    );
    r
}

/// Anneau de focus commun (socle 13, jeton « Anneau de focus | 0 0 0 3
/// #E8862E33 + bordure #E8862E ») : halo accent 3 px + bordure 1 px,
/// dessinés AUTOUR de la boîte — laisser 3 px de marge. Public : les
/// éléments sur mesure (rangées d'arbre, cartes) portent le même anneau.
pub fn focus_ring(p: &mut dyn Painter, t: &Theme, r: Rect, radius: i32) {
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
    p.stroke_rrect(r, FIELD_RADIUS, 1, if focused { t.accent } else { t.hairline(0x14) });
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
    p.fill_rrect(Rect { x, y, w, h: GAUGE_RAIL }, 2, t.hairline(0x12));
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
    p.fill_rrect(Rect { x, y, w, h: GAUGE_RAIL }, 2, t.hairline(0x12));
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
/// Marge intérieure du menu — socle : padding 5 à 7. Public : les
/// appelants testent les clics des lignes au même endroit où le menu
/// les peint.
pub const MENU_PAD: i32 = 6;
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
    p.stroke_rrect(r, 10, 1, t.hairline(0x0A));
    let mut iy = y + MENU_PAD;
    for (i, e) in entries.iter().enumerate() {
        match e {
            MenuEntry::Sep => {
                let sx = x + MENU_PAD + 4;
                p.fill_rect(Rect { x: sx, y: iy + 4, w: w - 2 * (MENU_PAD + 4), h: 1 }, t.hairline(0x0A));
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
    p.stroke_rrect(r, DIALOG_RADIUS, 1, t.hairline(0x0A));
    p.text(title, x + DIALOG_PAD, y + DIALOG_PAD, DIALOG_TITLE, Weight::Bold, t.text_fg);
    Rect {
        x: x + DIALOG_PAD,
        y: y + DIALOG_PAD + text_height(DIALOG_TITLE) + 12,
        w: (w - 2 * DIALOG_PAD).max(1),
        h: (h - 2 * DIALOG_PAD - text_height(DIALOG_TITLE) - 12).max(1),
    }
}

// --- Alerte (socle 09 · jeton « Alerte ») ------------------------------------------

/// Côté du carré à icône — jeton : « icône 32 dans un carré `rounded 9`
/// teinté ».
pub const ALERT_ICON: i32 = 32;
const ALERT_ICON_RADIUS: i32 = 9;
/// Icône dans le carré (marge 7 par côté : 32 − 2 × 7 = 18).
const ALERT_GLYPH: i32 = 18;
const ALERT_GLYPH_PAD: i32 = 7;
const ALERT_TITLE: u32 = 12;
/// Corps — jeton : 10.5 → 10 au plus proche (deux faces incorporées).
const ALERT_BODY: u32 = 10;
const ALERT_GAP: i32 = 12;
/// Corps : deux lignes au maximum (règle notifications/alertes, planche 10).
const ALERT_BODY_LINES: usize = 2;

/// Alerte : icône dans un carré teinté (`tone`) + titre + corps (deux
/// lignes maximum, troncature par [`fit_text`]/[`wrap_text`]). L'état est
/// porté par la forme (carré teinté + icône) autant que par la couleur.
/// Renvoie le rect dessiné.
pub fn alert(
    p: &mut dyn Painter,
    t: &Theme,
    x: i32,
    y: i32,
    w: i32,
    tone: Tone,
    icon: Icon,
    title: &str,
    body: &str,
) -> Rect {
    let c = tone.color(t);
    let sq = Rect {
        x,
        y,
        w: ALERT_ICON,
        h: ALERT_ICON,
    };
    p.fill_rrect(sq, ALERT_ICON_RADIUS, tint(c, 0x18));
    p.icon(
        icon,
        x + ALERT_GLYPH_PAD,
        y + ALERT_GLYPH_PAD,
        ALERT_GLYPH,
        c,
    );
    let tx = x + ALERT_ICON + ALERT_GAP;
    let tw = (w - ALERT_ICON - ALERT_GAP).max(1);
    let title = fit_text(p, title, tw, ALERT_TITLE, Weight::Bold);
    p.text(&title, tx, y, ALERT_TITLE, Weight::Bold, t.text_fg);
    let body_y = y + text_height(ALERT_TITLE) + 4;
    let body_h = text_height(ALERT_BODY);
    let lines = wrap_text(p, body, tw, ALERT_BODY, Weight::Regular, ALERT_BODY_LINES);
    for (i, line) in lines.iter().enumerate() {
        p.text(line, tx, body_y + i as i32 * (body_h + 2), ALERT_BODY, Weight::Regular, t.text_gray);
    }
    let h = (body_y - y + lines.len() as i32 * (body_h + 2)).max(ALERT_ICON);
    Rect {
        x,
        y,
        w: (ALERT_ICON + ALERT_GAP + tw).min(w),
        h,
    }
}

// --- Tableau (socle 11 · jeton « Tableau ») -------------------------------------------

/// Rangée dense — planche 11 : « rangée dense 32 ».
pub const TABLE_ROW_H: i32 = 32;
/// En-tête — jeton « Ligne de liste | en-tête 34–38 » : 36.
pub const TABLE_HEADER_H: i32 = 36;
/// En-tête — jeton : « en-tête 9.5/700 » → 10 au plus proche.
const TABLE_HEADER_TEXT: u32 = 10;
/// Chevron de tri — planche 11 : « chevron de tri 10 ».
const TABLE_CHEVRON: i32 = 10;
const TABLE_CELL_TEXT: u32 = 12;
const TABLE_CELL_PAD: i32 = 10;

/// Colonne : libellé, largeur, numérique (alignée à droite — les chiffres
/// d'Inter sont uniformes, les tailles s'alignent d'eux-mêmes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableColumn<'a> {
    pub label: &'a str,
    pub w: i32,
    pub numeric: bool,
}

/// Tri actif : une seule colonne à la fois (planche 11), chevron ambre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableSort {
    pub column: usize,
    pub ascending: bool,
}

/// Abscisses des colonnes (cumul depuis `x`) — les en-têtes et les rangées
/// partagent la même source, l'alignement est garanti.
pub fn table_col_x(x: i32, columns: &[TableColumn<'_>]) -> Vec<i32> {
    let mut xs = Vec::with_capacity(columns.len());
    let mut cx = x;
    for c in columns {
        xs.push(cx);
        cx += c.w;
    }
    xs
}

/// Largeur d'un chiffre (chiffre tabulaire) : le plus large des dix. Les
/// chiffres d'Inter sont PROPORTIONNELS (« 1 » plus étroit que « 0 ») —
/// le jeton « Tableau | monospace pour les tailles » exige une chasse
/// uniforme : c'est ce rendu tabulaire qui l'apporte, pas la police.
fn digit_width(size: u32, weight: Weight) -> i32 {
    (0..=9)
        .map(|d| crate::text::text_width(&d.to_string(), size, weight))
        .max()
        .unwrap_or(0)
}

/// Largeur de `text` à chiffres tabulaires : chaque chiffre avance de
/// [`digit_width`], les autres caractères de leur avance normale. Public :
/// les listes à colonnes de tailles (Explorateur) alignent leurs chiffres
/// avec la même règle que [`table_row`].
pub fn tabular_width(p: &dyn Painter, text: &str, size: u32, weight: Weight) -> i32 {
    let dw = digit_width(size, weight);
    text.chars()
        .map(|ch| {
            if ch.is_ascii_digit() {
                dw
            } else {
                p.text_width(&ch.to_string(), size, weight)
            }
        })
        .sum()
}

/// Peint `text` à chiffres tabulaires (caractère par caractère, chasse
/// uniforme pour les chiffres) — les colonnes de tailles s'alignent
/// d'elles-mêmes verticalement.
pub fn draw_tabular(
    p: &mut dyn Painter,
    text: &str,
    x: i32,
    y: i32,
    size: u32,
    weight: Weight,
    color: u32,
) {
    let dw = digit_width(size, weight);
    let mut pen = x;
    for ch in text.chars() {
        p.text(&ch.to_string(), pen, y, size, weight, color);
        pen += if ch.is_ascii_digit() {
            dw
        } else {
            p.text_width(&ch.to_string(), size, weight)
        };
    }
}

/// En-tête triable : libellés 10/700, colonne active en ambre + chevron
/// (descendant = [Icon::ChevronDown], montant = [Icon::ChevronUp]). Les
/// colonnes numériques alignent leur libellé à droite. Renvoie les rects
/// des cellules (pour les hit-tests de tri).
pub fn table_header(
    p: &mut dyn Painter,
    t: &Theme,
    x: i32,
    y: i32,
    w: i32,
    columns: &[TableColumn<'_>],
    sort: Option<TableSort>,
) -> Vec<Rect> {
    let xs = table_col_x(x, columns);
    let mut rects = Vec::with_capacity(columns.len());
    for (i, c) in columns.iter().enumerate() {
        let r = Rect {
            x: xs[i],
            y,
            w: c.w,
            h: TABLE_HEADER_H,
        };
        rects.push(r);
        let active = sort.map(|s| s.column == i).unwrap_or(false);
        let col = if active { t.accent } else { t.text_muted };
        let ty = y + centered_y(TABLE_HEADER_H, TABLE_HEADER_TEXT);
        let label = fit_text(p, c.label, (c.w - 2 * TABLE_CELL_PAD - TABLE_CHEVRON - 4).max(1), TABLE_HEADER_TEXT, Weight::Bold);
        let lw = p.text_width(&label, TABLE_HEADER_TEXT, Weight::Bold);
        if c.numeric {
            // Libellé à droite, chevron à sa gauche.
            let block = lw + if active { TABLE_CHEVRON + 4 } else { 0 };
            let lx = r.x + r.w - TABLE_CELL_PAD - block;
            p.text(&label, lx, ty, TABLE_HEADER_TEXT, Weight::Bold, col);
            if active {
                let chevron = if sort.map(|s| s.ascending).unwrap_or(true) {
                    Icon::ChevronUp
                } else {
                    Icon::ChevronDown
                };
                p.icon(
                    chevron,
                    lx - TABLE_CHEVRON - 4,
                    ty + (text_height(TABLE_HEADER_TEXT) - TABLE_CHEVRON) / 2,
                    TABLE_CHEVRON,
                    t.accent,
                );
            }
        } else {
            p.text(&label, r.x + TABLE_CELL_PAD, ty, TABLE_HEADER_TEXT, Weight::Bold, col);
            if active {
                let chevron = if sort.map(|s| s.ascending).unwrap_or(true) {
                    Icon::ChevronUp
                } else {
                    Icon::ChevronDown
                };
                p.icon(
                    chevron,
                    r.x + TABLE_CELL_PAD + lw + 4,
                    ty + (text_height(TABLE_HEADER_TEXT) - TABLE_CHEVRON) / 2,
                    TABLE_CHEVRON,
                    t.accent,
                );
            }
        }
    }
    // Filet sous l'en-tête (séparation contenu/chrome).
    p.fill_rect(Rect { x, y: y + TABLE_HEADER_H - 1, w, h: 1 }, t.hairline(0x14));
    rects
}

/// Rangée de tableau : cellules alignées sur les colonnes (textes à gauche,
/// numériques à droite), sélection ambre 10 % + barre 2 px (planche 13),
/// filet 1 px dessous — jamais de zébrure (planche 11). `row_h` : hauteur
/// de la rangée — [`TABLE_ROW_H`] (32, socle dense) par défaut ; la liste
/// de l'Explorateur (planche `classique/06` : « ligne de liste 30 ») passe
/// sa propre hauteur.
#[allow(clippy::too_many_arguments)]
pub fn table_row(
    p: &mut dyn Painter,
    t: &Theme,
    x: i32,
    y: i32,
    w: i32,
    columns: &[TableColumn<'_>],
    cells: &[&str],
    selected: bool,
    row_h: i32,
) {
    let row_h = row_h.max(1);
    let r = Rect {
        x,
        y,
        w,
        h: row_h,
    };
    if selected {
        p.fill_rrect(r, 6, tint(t.accent, 0x1A));
        p.fill_rect(Rect { x, y: y + 4, w: 2, h: (row_h - 8).max(1) }, t.accent);
    }
    let xs = table_col_x(x, columns);
    for (i, c) in columns.iter().enumerate() {
        let Some(cell) = cells.get(i) else { continue };
        let avail = (c.w - 2 * TABLE_CELL_PAD).max(1);
        let text = fit_text(p, cell, avail, TABLE_CELL_TEXT, Weight::Regular);
        let ty = y + centered_y(row_h, TABLE_CELL_TEXT);
        if c.numeric {
            // Colonnes numériques : chiffres tabulaires, alignés à droite —
            // les tailles s'alignent d'elles-mêmes (jeton « monospace »).
            let tw = tabular_width(p, &text, TABLE_CELL_TEXT, Weight::Regular);
            let tx = xs[i] + c.w - TABLE_CELL_PAD - tw;
            draw_tabular(p, &text, tx, ty, TABLE_CELL_TEXT, Weight::Regular, t.text_fg);
        } else {
            p.text(&text, xs[i] + TABLE_CELL_PAD, ty, TABLE_CELL_TEXT, Weight::Regular, t.text_fg);
        }
    }
    // Filet de séparation (1 px, jamais de zébrure).
    p.fill_rect(
        Rect {
            x: x + TABLE_CELL_PAD,
            y: y + row_h - 1,
            w: (w - 2 * TABLE_CELL_PAD).max(1),
            h: 1,
        },
        t.hairline(0x0A),
    );
}

// --- Popover (planche 10 · jeton « Menu / popover ») -----------------------------------

/// Placement du popover — planche 10 : bas par défaut, les autres côtés
/// basculent en bord d'écran (le retournement est métier : l'appelant
/// choisit le placement après collision).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PopoverPlace {
    #[default]
    Bottom,
    Top,
    Left,
    Right,
}

/// Carte, en-tête, pied — planche 10 : « en-tête 40 », « pied 48 »,
/// « corps — padding 14 », carte 320 (largeur paramétrable), flèche
/// 12 × 6, décalage au déclencheur 8 px (métier : position fournie par
/// l'appelant), ombre « 0 18 44 ».
pub const POPOVER_HEADER_H: i32 = 40;
pub const POPOVER_FOOTER_H: i32 = 48;
pub const POPOVER_BODY_PAD: i32 = 14;
const POPOVER_RADIUS: i32 = 12;
const POPOVER_ARROW_W: i32 = 12;
const POPOVER_ARROW_H: i32 = 6;

/// Popover : carte (surface élevée, ombre portée) + flèche solidaire
/// (escalier de 2 px — 12 × 6) + filets d'en-tête/pied. Renvoie le rect
/// de la carte ; les zones se déduisent : en-tête `y..y+40`, pied
/// `y+h-48..y+h`, corps entre les deux (padding 14).
pub fn popover(
    p: &mut dyn Painter,
    t: &Theme,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    place: PopoverPlace,
    // Centre de la flèche le long du bord face au déclencheur.
    arrow_at: i32,
) -> Rect {
    let r = Rect { x, y, w, h };
    p.shadow(r, POPOVER_RADIUS, 44, 18, tint(0x00_00_00, 0xB3));
    p.fill_rrect(r, POPOVER_RADIUS, t.surface_elevated);
    p.stroke_rrect(r, POPOVER_RADIUS, 1, t.hairline(0x0A));
    // Flèche solidaire de la carte, vers le déclencheur : trois marches de
    // 2 px (12 large côté carte → 4 côté pointe), 12 × 6 (planche 10).
    let surf = t.surface_elevated;
    match place {
        // Carte SOUS le déclencheur : flèche au-dessus de la carte, pointe
        // vers le haut.
        PopoverPlace::Bottom => {
            for (i, aw) in [4, 8, POPOVER_ARROW_W].into_iter().enumerate() {
                p.fill_rect(
                    Rect {
                        x: arrow_at - aw / 2,
                        y: y - POPOVER_ARROW_H + i as i32 * 2,
                        w: aw,
                        h: 2,
                    },
                    surf,
                );
            }
        }
        // Carte AU-DESSUS du déclencheur : flèche dessous, pointe vers le bas.
        PopoverPlace::Top => {
            for (i, aw) in [POPOVER_ARROW_W, 8, 4].into_iter().enumerate() {
                p.fill_rect(
                    Rect {
                        x: arrow_at - aw / 2,
                        y: y + h + i as i32 * 2,
                        w: aw,
                        h: 2,
                    },
                    surf,
                );
            }
        }
        // Carte À GAUCHE du déclencheur : flèche à droite, pointe à droite
        // (12 le long du bord vertical, 6 de saillie).
        PopoverPlace::Left => {
            for (i, aw) in [POPOVER_ARROW_W, 8, 4].into_iter().enumerate() {
                p.fill_rect(
                    Rect {
                        x: x + w + i as i32 * 2,
                        y: arrow_at - aw / 2,
                        w: 2,
                        h: aw,
                    },
                    surf,
                );
            }
        }
        // Carte À DROITE du déclencheur : flèche à gauche, pointe à gauche.
        PopoverPlace::Right => {
            for (i, aw) in [4, 8, POPOVER_ARROW_W].into_iter().enumerate() {
                p.fill_rect(
                    Rect {
                        x: x - POPOVER_ARROW_H + i as i32 * 2,
                        y: arrow_at - aw / 2,
                        w: 2,
                        h: aw,
                    },
                    surf,
                );
            }
        }
    }
    // Filets d'en-tête et de pied (chrome du popover).
    if h > POPOVER_HEADER_H + POPOVER_FOOTER_H {
        p.fill_rect(Rect { x: x + 1, y: y + POPOVER_HEADER_H, w: w - 2, h: 1 }, t.hairline(0x0A));
        p.fill_rect(
            Rect {
                x: x + 1,
                y: y + h - POPOVER_FOOTER_H,
                w: w - 2,
                h: 1,
            },
            t.hairline(0x0A),
        );
    }
    r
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

    // --- Alerte (socle 09) -----------------------------------------------------

    /// La région contient-elle un pixel proche de `color` (tolérance par
    /// canal) ? Robuste aux contours anti-aliasés des glyphes.
    fn has_color_near(buf: &[u8], x0: i32, y0: i32, x1: i32, y1: i32, color: u32, tol: u8) -> bool {
        let (tr, tg, tb) = (
            ((color >> 16) & 0xFF) as i32,
            ((color >> 8) & 0xFF) as i32,
            (color & 0xFF) as i32,
        );
        for y in y0.max(0)..y1.min(H) {
            for x in x0.max(0)..x1.min(W) {
                let (r, g, b) = rgb(buf, x, y);
                if (r as i32 - tr).abs() <= tol as i32
                    && (g as i32 - tg).abs() <= tol as i32
                    && (b as i32 - tb).abs() <= tol as i32
                {
                    return true;
                }
            }
        }
        false
    }

    #[test]
    fn alerte_carre_teint_icone_et_corps() {
        let t = Theme::CANONIQUE;
        let mut buf = bg(&t);
        let h_before = fnv(&buf);
        let rect = {
            let mut p = painter(&mut buf);
            alert(
                &mut p,
                &t,
                20,
                20,
                300,
                Tone::Danger,
                Icon::Close,
                "Fichier introuvable",
                "« interface.fig » a été déplacé ou renommé.",
            )
        };
        assert_ne!(fnv(&buf), h_before, "quelque chose est peint");
        // Glyphe danger (croix) au centre du carré 32 × 32 : rouge plein.
        assert!(
            has_color_near(&buf, 27, 27, 45, 45, t.danger, 24),
            "glyphe danger peint dans le carré"
        );
        // Carré teinté : le rouge du carré (hors glyphe) dépasse le fond.
        let (r, _, _) = rgb(&buf, 23, 36);
        let (fr, _, _) = rgb(&bg(&t), 23, 36);
        assert!(r > fr, "teinte du carré : {r} vs fond {fr}");
        // Le corps tient dans la largeur demandée.
        assert!(rect.w <= 300 && rect.h >= ALERT_ICON, "rect alerte : {:?}", rect);
    }

    // --- Tableau (socle 11) ------------------------------------------------------

    fn colonnes() -> Vec<TableColumn<'static>> {
        vec![
            TableColumn {
                label: "NOM",
                w: 120,
                numeric: false,
            },
            TableColumn {
                label: "MODIFIÉ LE",
                w: 110,
                numeric: false,
            },
            TableColumn {
                label: "TAILLE",
                w: 70,
                numeric: true,
            },
        ]
    }

    #[test]
    fn tableau_colonnes_cumulees() {
        let cols = colonnes();
        assert_eq!(table_col_x(50, &cols), vec![50, 170, 280]);
    }

    #[test]
    fn tableau_en_tete_tri_ambre_colonne_active() {
        let t = Theme::CANONIQUE;
        let cols = colonnes();
        // Colonne TAILLE (numérique, active) : x 250..320.
        let mut buf = bg(&t);
        {
            let mut p = painter(&mut buf);
            table_header(&mut p, &t, 20, 20, 300, &cols, Some(TableSort { column: 2, ascending: false }));
        }
        assert!(
            has_color_near(&buf, 250, 20, 320, 20 + TABLE_HEADER_H, t.accent, 24),
            "colonne active : ambre (libellé + chevron)"
        );
        // Sans tri : aucune ambre dans la colonne.
        let mut buf2 = bg(&t);
        {
            let mut p = painter(&mut buf2);
            table_header(&mut p, &t, 20, 20, 300, &cols, None);
        }
        assert!(
            !has_color_near(&buf2, 250, 20, 320, 20 + TABLE_HEADER_H, t.accent, 12),
            "sans tri : pas d'ambre"
        );
    }

    #[test]
    fn tableau_ligne_selection_ambre_et_barre() {
        let t = Theme::CANONIQUE;
        let mut buf = bg(&t);
        let cols = colonnes();
        {
            let mut p = painter(&mut buf);
            table_row(
                &mut p,
                &t,
                20,
                60,
                300,
                &cols,
                &["maquettes", "14/12/2026 11:02", "—"],
                true,
                TABLE_ROW_H,
            );
        }
        // Barre ambre 2 px à gauche de la rangée sélectionnée.
        assert!(
            has_color_near(&buf, 20, 60, 22, 60 + TABLE_ROW_H, t.accent, 24),
            "barre ambre 2 px"
        );
        // Fond de rangée teinté ambre 10 % : le rouge dépasse le fond nu.
        let (r, _, _) = rgb(&buf, 20 + 60, 60 + 4);
        let (fr, _, _) = rgb(&bg(&t), 20 + 60, 60 + 4);
        assert!(r > fr, "teinte sélection : {r} vs fond {fr}");
    }

    #[test]
    fn chiffres_tabulaires_alignent_les_tailles() {
        // Les chiffres d'Inter sont PROPORTIONNELS (« 1 » plus étroit que
        // « 8 ») — le jeton « Tableau | monospace pour les tailles » passe
        // par le rendu tabulaire (chasse uniforme), pas par la police.
        let t = Theme::CANONIQUE;
        let mut buf = bg(&t);
        let mut p = painter(&mut buf);
        for size in [10u32, 12] {
            let w1 = tabular_width(&p, "11111", size, Weight::Regular);
            let w8 = tabular_width(&p, "88888", size, Weight::Regular);
            assert_eq!(w1, w8, "chiffres tabulaires uniformes à {size} px");
        }
        // Sans tabulaire : proportionnels — « 1 » plus étroit que « 8 ».
        let p1 = crate::text::text_width("11111", 12, Weight::Regular);
        let p8 = crate::text::text_width("88888", 12, Weight::Regular);
        assert!(p1 < p8, "Inter proportionnel : {p1} < {p8}");
    }

    // --- Popover (planche 10) -----------------------------------------------------

    #[test]
    fn popover_carte_et_fleche_haut() {
        let t = Theme::CANONIQUE;
        let mut buf = bg(&t);
        let (x, y, w, h) = (60, 80, 320, 120);
        {
            let mut p = painter(&mut buf);
            popover(&mut p, &t, x, y, w, h, PopoverPlace::Bottom, x + w / 2);
        }
        // Carte : surface élevée au centre.
        let (r, g, b) = rgb(&buf, x + w / 2, y + h / 2);
        let e = t.surface_elevated & 0x00FF_FFFF;
        assert!(
            (r as u32 & 0xFF) >= (e >> 16) - 2 && (b as u32) <= (e & 0xFF) + 2,
            "carte élevée : {r},{g},{b}"
        );
        // Flèche au-dessus de la carte (placement Bottom), centrée sur
        // arrow_at : pixel surface élevée à 2 px du bord haut.
        let (ar, ag, ab) = rgb(&buf, x + w / 2, y - 3);
        assert!(
            (ar as u32 & 0xFF) >= (e >> 16) - 2 && (ab as u32) <= (e & 0xFF) + 2,
            "flèche : {ar},{ag},{ab}"
        );
        // Hors flèche (loin du centre), au-dessus de la carte : fond nu.
        let (hr, hg, hb) = rgb(&buf, x + 20, y - 3);
        let f = t.surface_content & 0x00FF_FFFF;
        assert!(
            (hr as u32 & 0xFF) <= (f >> 16) + 2 && (hb as u32) <= (f & 0xFF) + 2,
            "fond nu hors flèche : {hr},{hg},{hb}"
        );
    }

    #[test]
    fn popover_filets_en_tete_et_pied() {
        let t = Theme::CANONIQUE;
        let mut buf = bg(&t);
        // Popover dans le canvas de test (320 × 200).
        let (x, y, w, h) = (20, 30, 280, 120);
        {
            let mut p = painter(&mut buf);
            popover(&mut p, &t, x, y, w, h, PopoverPlace::Top, x + w / 2);
        }
        // Filet d'en-tête à y+40, filet de pied à y+h-48 (chrome du
        // popover) — plus clairs que la carte.
        let (r1, _, _) = rgb(&buf, x + w / 2, y + POPOVER_HEADER_H);
        let (r2, _, _) = rgb(&buf, x + w / 2, y + h - POPOVER_FOOTER_H);
        let (rc, _, _) = rgb(&buf, x + w / 2, y + h / 2);
        assert!(r1 > rc, "filet en-tête visible : {r1} vs {rc}");
        assert!(r2 > rc, "filet pied visible : {r2} vs {rc}");
    }

    // --- États du bouton (planche 13) ----------------------------------------------

    #[test]
    fn bouton_appui_decale_d_un_pixel() {
        let t = Theme::CANONIQUE;
        // Bouton « Appliquer » à (20, 20) : échantillon au centre horizontal
        // (hors arrondi de coin), sur la ligne haute.
        let cx = 20 + button_width("Appliquer") / 2;
        // Repos : l'ambre occupe la ligne y.
        let mut buf_rest = bg(&t);
        {
            let mut p = painter(&mut buf_rest);
            button(&mut p, &t, ButtonKind::Primary, ButtonState::Rest, "Appliquer", 20, 20);
        }
        // Appui : décalé d'1 px — la ligne y est redevenue le fond, la
        // ligne y+1 porte l'ambre (dim 0.90 : reste franchement ambre).
        let mut buf_pressed = bg(&t);
        {
            let mut p = painter(&mut buf_pressed);
            button(&mut p, &t, ButtonKind::Primary, ButtonState::Pressed, "Appliquer", 20, 20);
        }
        let (rr, _, _) = rgb(&buf_rest, cx, 20);
        let (pr, _, _) = rgb(&buf_pressed, cx, 20);
        let (pp, _, _) = rgb(&buf_pressed, cx, 21);
        assert!(rr > 0xA0, "repos ambre dès la ligne y : {rr}");
        assert!(pr < 0x40, "appui : la ligne y est libre : {pr}");
        assert!(pp > 0xA0, "appui : ambre décalé à y+1 : {pp}");
    }

    #[test]
    fn bouton_ombre_au_repos_sous_la_boite() {
        let t = Theme::CANONIQUE;
        let cx = 20 + button_width("Appliquer") / 2;
        // Ombre au repos (planche 13 « 0 2 6 #00000040 ») : sous le bouton
        // (qui finit à y=54), la ligne 55 est dans l'ombre décalée — le
        // fond y est assombri.
        let mut buf = bg(&t);
        {
            let mut p = painter(&mut buf);
            button(&mut p, &t, ButtonKind::Secondary, ButtonState::Rest, "Appliquer", 20, 20);
        }
        let (r, _, _) = rgb(&buf, cx, 55);
        let (fr, _, _) = rgb(&bg(&t), cx, 55);
        assert!(r < fr, "ombre assombrit le fond : {r} vs {fr}");
        // Ghost : aucune ombre (sa transparence ne porterait pas).
        let mut buf2 = bg(&t);
        {
            let mut p = painter(&mut buf2);
            button(&mut p, &t, ButtonKind::Ghost, ButtonState::Rest, "Appliquer", 20, 20);
        }
        let (r2, _, _) = rgb(&buf2, cx, 55);
        assert_eq!(r2, fr, "Ghost : fond nu");
    }

    #[test]
    fn bouton_desactive_a_opacite_40() {
        let t = Theme::CANONIQUE;
        let mut buf = bg(&t);
        {
            let mut p = painter(&mut buf);
            button(&mut p, &t, ButtonKind::Primary, ButtonState::Disabled, "Appliquer", 20, 20);
        }
        // Opacité 40 % : le pixel de remplissage est un MELANGE ambre /
        // fond — ni l'ambre plein, ni le fond nu.
        // Désactivé = rendu habituel (carte + texte gris) à 40 % : le
        // mélange carte/fond dépasse le fond nu sur les trois canaux.
        let (r, g, b) = rgb(&buf, 24, 20 + BUTTON_H / 2);
        let (fr, fg, fb) = rgb(&bg(&t), 24, 20 + BUTTON_H / 2);
        assert!(u32::from(r) > u32::from(fr), "rouge au-dessus du fond : {r} vs {fr}");
        assert!(u32::from(g) > u32::from(fg), "vert au-dessus du fond : {g} vs {fg}");
        assert!(u32::from(b) > u32::from(fb), "bleu au-dessus du fond : {b} vs {fb}");
        // Mais très en deçà de la carte pleine (40 %).
        let card = t.surface_card & 0x00FF_FFFF;
        assert!(u32::from(r) < ((card >> 16) & 0xFF), "carte atténuée : {r}");
    }

    /// `YAOR_PREVIEW_DIR=/tmp/x cargo test -p yaor-widgetsocle apercu` :
    /// alerte + tableau + popover, pour la revue visuelle hors QEMU.
    #[test]
    fn apercu_socle_alerte_tableau_popover() {
        let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") else {
            return;
        };
        let (pw, ph) = (480, 560);
        let t = Theme::CANONIQUE;
        let mut buf = vec![0u8; (pw * ph * 4) as usize];
        {
            let mut p = CpuPainter::new(&mut buf, pw, ph);
            p.fill_rect(Rect { x: 0, y: 0, w: pw, h: ph }, t.surface_content);
            alert(
                &mut p,
                &t,
                20,
                20,
                360,
                Tone::Warn,
                Icon::Bell,
                "Espace disque faible",
                "Il reste 3,4 Go sur 64 Go. Archivez vos exports.",
            );
            let cols = vec![
                TableColumn {
                    label: "NOM",
                    w: 150,
                    numeric: false,
                },
                TableColumn {
                    label: "MODIFIÉ LE",
                    w: 120,
                    numeric: false,
                },
                TableColumn {
                    label: "TAILLE",
                    w: 80,
                    numeric: true,
                },
            ];
            table_header(&mut p, &t, 20, 90, 350, &cols, Some(TableSort { column: 2, ascending: false }));
            table_row(&mut p, &t, 20, 90 + TABLE_HEADER_H, 350, &cols, &["maquettes", "14/12/2026 11:02", "232 Ko"], false, TABLE_ROW_H);
            table_row(&mut p, &t, 20, 90 + TABLE_HEADER_H + TABLE_ROW_H, 350, &cols, &["docs", "13/12/2026 18:40", "1,2 Mo"], true, TABLE_ROW_H);
            table_row(&mut p, &t, 20, 90 + TABLE_HEADER_H + 2 * TABLE_ROW_H, 350, &cols, &["src", "13/12/2026 18:12", "980 Ko"], false, TABLE_ROW_H);
            popover(&mut p, &t, 60, 260, 320, 150, PopoverPlace::Bottom, 220);
        }
        let mut out = format!("P6\n{pw} {ph}\n255\n").into_bytes();
        for px in buf.chunks_exact(4) {
            out.extend_from_slice(&[px[2], px[1], px[0]]);
        }
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(format!("{dir}/widgets-socle.ppm"), out).unwrap();
    }
}