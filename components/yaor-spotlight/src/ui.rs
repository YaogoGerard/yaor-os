//! Modèle et rendu du Spotlight YAOR (pur : testé sans Wayland).
//!
//! Planche `cupertino/05` : Spotlight 640 × 400, rayon 16, « rangée 44 ·
//! rayon 8 », ombre `0 24 60 #000000A6`, liseré `#FFFFFF8C`. « Sélection
//! clavier = ambre 20 % + filet. Jamais les deux à la fois » (survol =
//! blanc 9 % — le survol pointeur n'est pas peint au premier palier :
//! sélection clavier seule). Recherche d'APPLICATIONS (rôle `launcher`,
//! REQ-SW-030) via le catalogue yaor-assets ; la recherche de fichiers et
//! les actions (« ouvrir un terminal ici ») sont les paliers suivants.

use yaor_assets::AppEntry;
use yaor_ui::icons::Icon;
use yaor_ui::text::Weight;
use yaor_ui::widgets::{hairline, tint};
use yaor_ui::{app_style, fit_text, Painter, Rect, Theme};

/// Géométrie de la carte — planche `cupertino/05`.
pub const CARD_W: i32 = 640;
pub const CARD_H: i32 = 400;
pub const RADIUS: i32 = 16;
/// Rangée de résultat — planche : « rangée 44 · rayon 8 ».
pub const ROW_H: i32 = 44;
pub const ROW_RADIUS: i32 = 8;
const PAD: i32 = 16;
const SEARCH_H: i32 = 44;
const HINT_H: i32 = 22;
/// Résultats visibles maximum (fenêtre de défilement autour de la sélection).
const MAX_VISIBLE: usize = 7;
/// Ombre — planche : `0 24 60 #000000A6`.
const SHADOW_BLUR: i32 = 60;
const SHADOW_OFFSET: i32 = 24;
const SHADOW_COLOR: u32 = 0xA6_00_00_00;

/// État du Spotlight : catalogue d'applications + requête + sélection.
#[derive(Debug, Clone)]
pub struct Spotlight {
    pub apps: Vec<AppEntry>,
    pub query: String,
    pub selected: usize,
}

/// Ce que le binaire doit faire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Close,
    /// Lancer l'application d'index donné (dans `filtered`) puis fermer.
    Launch(usize),
}

impl Spotlight {
    pub fn new(apps: Vec<AppEntry>) -> Spotlight {
        Spotlight { apps, query: String::new(), selected: 0 }
    }

    /// Résultats filtrés (sous-chaîne du nom, insensible à la casse).
    pub fn filtered(&self) -> Vec<&AppEntry> {
        yaor_assets::apps::filter(&self.apps, &self.query)
    }

    pub fn type_char(&mut self, c: char) {
        self.query.push(c);
        self.selected = 0;
    }

    pub fn backspace(&mut self) {
        self.query.pop();
        self.selected = 0;
    }

    pub fn next(&mut self) {
        let n = self.filtered().len();
        if n > 0 {
            self.selected = (self.selected + 1) % n;
        }
    }

    pub fn prev(&mut self) {
        let n = self.filtered().len();
        if n > 0 {
            self.selected = (self.selected + n - 1) % n;
        }
    }

    /// Entrée : lancer la sélection (fermer si aucun résultat).
    pub fn commit(&self) -> Outcome {
        let f = self.filtered();
        if f.is_empty() {
            Outcome::Close
        } else {
            Outcome::Launch(self.selected.min(f.len() - 1))
        }
    }

    // --- mise en page ------------------------------------------------------------------

    /// Fenêtre de résultats visibles (début, fin exclue) autour de la
    /// sélection — la carte est fixe, la liste défile.
    fn visible_window(&self, count: usize) -> (usize, usize) {
        if count <= MAX_VISIBLE {
            return (0, count);
        }
        let start = self.selected.saturating_sub(MAX_VISIBLE / 2).min(count - MAX_VISIBLE);
        (start, start + MAX_VISIBLE)
    }

    /// (carte, champ de recherche, rangées, indice) — coordonnées écran.
    pub fn layout(&self, sw: i32, sh: i32) -> (Rect, Rect, Vec<(usize, Rect)>, Rect) {
        let card = Rect { x: (sw - CARD_W) / 2, y: (sh - CARD_H) / 2, w: CARD_W, h: CARD_H };
        let search = Rect { x: card.x + PAD, y: card.y + PAD, w: card.w - 2 * PAD, h: SEARCH_H };
        let f = self.filtered();
        let (a, b) = self.visible_window(f.len());
        let rows_y = search.y + search.h + 8;
        let rows = (a..b)
            .map(|i| {
                (
                    i,
                    Rect {
                        x: card.x + PAD,
                        y: rows_y + (i - a) as i32 * ROW_H,
                        w: card.w - 2 * PAD,
                        h: ROW_H,
                    },
                )
            })
            .collect();
        let hint = Rect { x: card.x + PAD, y: card.y + card.h - PAD - HINT_H, w: card.w - 2 * PAD, h: HINT_H };
        (card, search, rows, hint)
    }

    /// Résultat sous le pointeur (`Err(true)` : dehors de la carte).
    pub fn hit(&self, sw: i32, sh: i32, x: i32, y: i32) -> Result<usize, bool> {
        let (card, _, rows, _) = self.layout(sw, sh);
        let inside = |r: &Rect| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
        if !inside(&card) {
            return Err(true);
        }
        rows.iter().find(|(_, r)| inside(r)).map(|(i, _)| *i).ok_or(false)
    }

    // --- rendu ----------------------------------------------------------------------------

    pub fn paint(&self, p: &mut dyn Painter, th: &Theme, sw: i32, sh: i32) {
        let (card, search, rows, hint) = self.layout(sw, sh);
        // Ombre (planche `0 24 60`), carte verre, liseré `#FFFFFF8C`.
        p.shadow(card, RADIUS, SHADOW_BLUR, SHADOW_OFFSET, SHADOW_COLOR);
        p.glass(card, RADIUS, th.surface_elevated);
        p.stroke_rrect(card, RADIUS, 1, 0x8C_FFFF_FF);

        // Champ de recherche (rangée 44 · rayon 8) : loupe + requête /
        // invite.
        p.fill_rrect(search, ROW_RADIUS, th.surface_content);
        p.stroke_rrect(search, ROW_RADIUS, 1, hairline(0x14));
        p.icon(Icon::Search, search.x + 12, search.y + (SEARCH_H - 16) / 2, 16, th.text_muted);
        let tx = search.x + 36;
        if self.query.is_empty() {
            p.text("Rechercher des applications…", tx, search.y + (SEARCH_H - 14) / 2, 12, Weight::Regular, th.text_muted);
        } else {
            let q = fit_text(p, &self.query, (search.w - 44).max(1), 13, Weight::Regular);
            p.text(&q, tx, search.y + (SEARCH_H - 14) / 2, 13, Weight::Regular, th.text_fg);
        }

        let f = self.filtered();
        if f.is_empty() {
            // « Aucun résultat » (planche) — centré dans la zone de liste.
            let msg = if self.query.is_empty() { "Aucune application" } else { "Aucun résultat" };
            let w = p.text_width(msg, 13, Weight::Regular);
            let top = search.y + search.h + 8;
            let bottom = card.y + card.h - PAD - HINT_H;
            p.text(msg, card.x + (card.w - w) / 2, top + (bottom - top) / 2, 13, Weight::Regular, th.text_gray);
        }
        for (i, r) in &rows {
            let Some(app) = f.get(*i) else { continue };
            let sel = *i == self.selected;
            if sel {
                // Sélection clavier : ambre 20 % (0x33) + filet (planche).
                p.fill_rrect(*r, ROW_RADIUS, tint(th.accent, 0x33));
                p.stroke_rrect(*r, ROW_RADIUS, 1, th.accent);
            }
            paint_app_icon(p, &app.id, r.x + 10, r.y + (ROW_H - 28) / 2, 28);
            let name = fit_text(p, &app.name, (r.w - 56).max(1), 13, Weight::Regular);
            p.text(&name, r.x + 48, r.y + (ROW_H - 14) / 2, 13, Weight::Regular, if sel { th.text_fg } else { th.text_gray });
        }

        // Indice clavier (planche : « ↩ Ouvrir · Échap fermer »).
        p.text("↩ Ouvrir · Échap fermer", hint.x, hint.y + (HINT_H - 12) / 2, 11, Weight::Regular, th.text_muted);
    }
}

/// Tuile d'une application : icône RÉELLE (freedesktop, via yaor-assets),
/// repli sur la tuile-glyphe (même motif que yaor-switcher).
fn paint_app_icon(p: &mut dyn Painter, app_id: &str, x: i32, y: i32, size: i32) {
    if let Some(img) = yaor_assets::app_icon(app_id, size.max(1) as u32) {
        p.image(x, y, img.w as i32, img.h as i32, &img.to_argb8888());
        return;
    }
    let style = app_style(app_id);
    p.tile(x, y, size, style, 0xFFFFFFFF);
}

#[cfg(test)]
mod tests {
    use super::*;
    use yaor_ui::Recorder;

    fn app(id: &str, name: &str) -> AppEntry {
        AppEntry { id: id.into(), name: name.into(), exec: id.into(), icon: None }
    }

    fn catalog() -> Vec<AppEntry> {
        vec![
            app("firefox", "Firefox"),
            app("rio", "Rio"),
            app("yaor-settings", "Réglages"),
            app("luciole", "Luciole"),
            app("vlc", "VLC"),
            app("gimp", "GIMP"),
            app("nautilus", "Nautilus"),
            app("thunderbird", "Thunderbird"),
        ]
    }

    #[test]
    fn filtre_sous_chaine_insensible_casse() {
        let mut s = Spotlight::new(catalog());
        assert_eq!(s.filtered().len(), 8, "requête vide : tout");
        s.type_char('r');
        // « rio », « Réglages », « Thunderbird »… (sous-chaîne « r »).
        assert!(s.filtered().iter().any(|a| a.id == "rio"));
        assert!(s.filtered().iter().all(|a| a.name.to_lowercase().contains('r')));
        s.query = "fire".into();
        assert_eq!(s.filtered().len(), 1);
        assert_eq!(s.filtered()[0].id, "firefox");
    }

    #[test]
    fn navigation_circulaire_et_commit() {
        let mut s = Spotlight::new(catalog());
        s.next();
        s.next();
        assert_eq!(s.selected, 2);
        s.prev();
        assert_eq!(s.selected, 1);
        s.query = "zzz".into();
        assert_eq!(s.commit(), Outcome::Close, "aucun résultat : fermer");
        s.query = "ri".into();
        assert_eq!(s.commit(), Outcome::Launch(0), "lance le premier résultat");
    }

    #[test]
    fn fenetre_de_defilement_autour_de_la_selection() {
        let mut s = Spotlight::new(catalog());
        s.selected = 6;
        let (a, b) = s.visible_window(8);
        assert_eq!(b - a, 7, "MAX_VISIBLE");
        assert!(a <= 6 && 6 < b, "la sélection est dans la fenêtre");
        s.selected = 0;
        let (a, _) = s.visible_window(8);
        assert_eq!(a, 0, "en haut : depuis le début");
    }

    #[test]
    fn geometrie_carte_planche() {
        let s = Spotlight::new(catalog());
        let (card, search, rows, hint) = s.layout(1280, 720);
        assert_eq!(card.w, 640);
        assert_eq!(card.h, 400);
        assert_eq!(card.x, (1280 - 640) / 2, "centrée");
        assert_eq!(card.y, (720 - 400) / 2);
        assert_eq!(search.h, 44, "rangée 44");
        assert!(!rows.is_empty());
        assert_eq!(rows[0].1.h, 44);
        assert!(hint.y + hint.h <= card.y + card.h);
    }

    #[test]
    fn hit_carte_et_ranges() {
        let s = Spotlight::new(catalog());
        let (card, _, _, _) = s.layout(1280, 720);
        // Hors carte : Err(true).
        assert_eq!(s.hit(1280, 720, 10, 10), Err(true));
        // Première rangée : index 0.
        let (card2, _, rows, _) = s.layout(1280, 720);
        let r = rows[0].1;
        assert_eq!(s.hit(1280, 720, r.x + 5, r.y + 5), Ok(0));
        let _ = card;
        let _ = card2;
    }

    #[test]
    fn peinture_invite_etat_vide() {
        let th = Theme::CANONIQUE;
        let s = Spotlight::new(catalog());
        let mut rec = Recorder::new(640, 400);
        s.paint(&mut rec, &th, 640, 400);
        assert!(rec.texts().contains(&"Rechercher des applications…"), "invite de recherche");
        // Sans résultat : « Aucun résultat » (planche).
        let mut s2 = Spotlight::new(catalog());
        s2.query = "zzz".into();
        let mut rec2 = Recorder::new(640, 400);
        s2.paint(&mut rec2, &th, 640, 400);
        assert!(rec2.texts().contains(&"Aucun résultat"), "état vide");
        assert!(rec2.texts().contains(&"↩ Ouvrir · Échap fermer"), "indice clavier");
    }
}
