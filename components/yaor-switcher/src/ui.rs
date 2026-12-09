//! Modèle et rendu du sélecteur de fenêtres (pur : testé sans Wayland).

use yaor_ui::icons::Icon;
use yaor_ui::text::Weight;
use yaor_ui::{app_style, fit_text, Painter, Rect, Theme};

/// Présentation du sélecteur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Bande horizontale (Alt+Tab).
    AltTab,
    /// Grille plein écran (vue d'ensemble).
    Overview,
}

/// Une fenêtre listée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub title: String,
    pub app_id: String,
    pub activated: bool,
    pub minimized: bool,
}

/// Ce que le binaire doit faire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Close,
    /// Activer la fenêtre d'index donné (dans `items`) puis fermer.
    Activate(usize),
}

const STRIP_TILE_W: i32 = 124;
const STRIP_H: i32 = 150;
const STRIP_MAX: usize = 7;
const CARD_W: i32 = 232;
const CARD_H: i32 = 158;
const GAP: i32 = 16;
const RADIUS: i32 = 22;

/// État du sélecteur.
#[derive(Debug, Clone)]
pub struct Switcher {
    pub mode: Mode,
    pub items: Vec<Item>,
    pub selected: usize,
}

impl Switcher {
    /// Alt+Tab : la sélection part de la fenêtre SUIVANTE (le premier Tab a
    /// déjà eu lieu quand le sélecteur apparaît) ; vue d'ensemble : de la
    /// fenêtre active.
    pub fn new(mode: Mode, items: Vec<Item>) -> Switcher {
        let active = items.iter().position(|i| i.activated).unwrap_or(0);
        let selected = match mode {
            Mode::AltTab if items.len() > 1 => (active + 1) % items.len(),
            _ => active,
        };
        Switcher { mode, items, selected }
    }

    /// Teinte ARGB du voile plein écran (vue d'ensemble) ; 0 = aucun.
    pub fn veil(&self) -> u32 {
        match self.mode {
            Mode::Overview => 0x99000000,
            Mode::AltTab => 0,
        }
    }

    pub fn next(&mut self) {
        if !self.items.is_empty() {
            self.selected = (self.selected + 1) % self.items.len();
        }
    }

    pub fn prev(&mut self) {
        if !self.items.is_empty() {
            self.selected = (self.selected + self.items.len() - 1) % self.items.len();
        }
    }

    /// Déplacement en grille (vue d'ensemble) : `dy` lignes, `cols` colonnes.
    pub fn move_grid(&mut self, dx: i32, dy: i32, cols: usize) {
        if self.items.is_empty() {
            return;
        }
        let n = self.items.len() as i32;
        let mut i = self.selected as i32 + dx + dy * cols.max(1) as i32;
        if i < 0 {
            i += n;
        }
        self.selected = (i.rem_euclid(n)) as usize;
    }

    pub fn commit(&self) -> Outcome {
        if self.items.is_empty() {
            Outcome::Close
        } else {
            Outcome::Activate(self.selected)
        }
    }

    // --- mise en page ---------------------------------------------------------------

    /// Colonnes de la grille pour un écran de largeur `sw`.
    pub fn grid_cols(sw: i32) -> usize {
        (((sw - 120) / (CARD_W + GAP)).max(1)) as usize
    }

    /// Fenêtre visible de la bande (début, fin exclue) autour de la sélection.
    fn strip_window(&self) -> (usize, usize) {
        let n = self.items.len();
        if n <= STRIP_MAX {
            return (0, n);
        }
        let start = self.selected.saturating_sub(STRIP_MAX / 2).min(n - STRIP_MAX);
        (start, start + STRIP_MAX)
    }

    /// (panneau, cellules) ; chaque cellule = (index de fenêtre, rectangle).
    pub fn layout(&self, sw: i32, sh: i32) -> (Rect, Vec<(usize, Rect)>) {
        match self.mode {
            Mode::AltTab => {
                let (a, b) = self.strip_window();
                let n = (b - a).max(1) as i32;
                let w = n * STRIP_TILE_W + 40;
                let panel = Rect { x: (sw - w) / 2, y: sh * 38 / 100, w, h: STRIP_H + 40 };
                let cells = (a..b)
                    .enumerate()
                    .map(|(k, idx)| (idx, Rect { x: panel.x + 20 + k as i32 * STRIP_TILE_W, y: panel.y + 20, w: STRIP_TILE_W - 8, h: STRIP_H }))
                    .collect();
                (panel, cells)
            }
            Mode::Overview => {
                let cols = Self::grid_cols(sw);
                let n = self.items.len().max(1);
                let rows = n.div_ceil(cols) as i32;
                let used_cols = n.min(cols) as i32;
                let gw = used_cols * CARD_W + (used_cols - 1) * GAP;
                let gh = rows * CARD_H + (rows - 1) * GAP;
                let panel = Rect { x: (sw - gw) / 2 - 24, y: ((sh - gh) / 2 - 24).max(24), w: gw + 48, h: gh + 48 };
                let cells = (0..self.items.len())
                    .map(|i| {
                        let (c, r) = ((i % cols) as i32, (i / cols) as i32);
                        (i, Rect { x: panel.x + 24 + c * (CARD_W + GAP), y: panel.y + 24 + r * (CARD_H + GAP), w: CARD_W, h: CARD_H })
                    })
                    .collect();
                (panel, cells)
            }
        }
    }

    /// Fenêtre sous le pointeur (`Err(true)` : dehors du panneau).
    pub fn hit(&self, sw: i32, sh: i32, x: i32, y: i32) -> Result<usize, bool> {
        let (panel, cells) = self.layout(sw, sh);
        let inside = |r: &Rect| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
        if !inside(&panel) {
            return Err(true);
        }
        cells.iter().find(|(_, r)| inside(r)).map(|(i, _)| *i).ok_or(false)
    }

    // --- rendu ----------------------------------------------------------------------

    pub fn paint(&self, p: &mut dyn Painter, th: &Theme, sw: i32, sh: i32) {
        // Le voile de la vue d'ensemble n'est PAS peint ici : c'est la teinte du
        // bouchon (un pixel étiré à l'écran, voir `Switcher::veil`).
        let (panel, cells) = self.layout(sw, sh);
        p.shadow(panel, RADIUS, 40, 14, 0x90000000);
        p.glass(panel, RADIUS, th.panel_bg);
        p.stroke_rrect(panel, RADIUS, 1, 0x26FFFFFF);

        if self.items.is_empty() {
            let msg = "Aucune fenêtre ouverte";
            let w = p.text_width(msg, 14, Weight::Regular);
            p.icon(Icon::Window, panel.x + panel.w / 2 - 14, panel.y + 20, 28, th.text_gray);
            p.text(msg, panel.x + (panel.w - w) / 2, panel.y + 58, 14, Weight::Regular, th.text_gray);
            return;
        }
        for (idx, r) in &cells {
            let it = &self.items[*idx];
            let sel = *idx == self.selected;
            match self.mode {
                Mode::AltTab => self.paint_strip_cell(p, th, *r, it, sel),
                Mode::Overview => self.paint_card(p, th, *r, it, sel),
            }
        }
        if self.mode == Mode::AltTab {
            if let Some(it) = self.items.get(self.selected) {
                let t = fit_text(p, &it.title, panel.w - 40, 13, Weight::Bold);
                let w = p.text_width(&t, 13, Weight::Bold);
                p.text(&t, panel.x + (panel.w - w) / 2, panel.y + panel.h + 12, 13, Weight::Bold, th.text_fg);
            }
        }
    }

    fn paint_strip_cell(&self, p: &mut dyn Painter, th: &Theme, r: Rect, it: &Item, sel: bool) {
        if sel {
            p.fill_rrect(r, 16, 0x30000000 | (th.accent & 0x00FFFFFF));
            p.stroke_rrect(r, 16, 2, th.accent);
        }
        paint_app_icon(p, th, &it.app_id, r.x + (r.w - 72) / 2, r.y + 16, 72, it.minimized);
        let name = if it.app_id.is_empty() { it.title.clone() } else { friendly(&it.app_id) };
        let t = fit_text(p, &name, r.w - 12, 11, Weight::Regular);
        let w = p.text_width(&t, 11, Weight::Regular);
        p.text(&t, r.x + (r.w - w) / 2, r.y + 100, 11, Weight::Regular, if sel { th.text_fg } else { th.text_gray });
        if it.minimized {
            let lab = "réduite";
            let w = p.text_width(lab, 10, Weight::Regular);
            p.text(lab, r.x + (r.w - w) / 2, r.y + 120, 10, Weight::Regular, th.text_gray);
        }
    }

    fn paint_card(&self, p: &mut dyn Painter, th: &Theme, r: Rect, it: &Item, sel: bool) {
        p.fill_rrect(r, 16, th.button_bg);
        if sel {
            p.stroke_rrect(r, 16, 2, th.accent);
        }
        // barre de titre factice : tuile + titre
        p.fill_rect(Rect { x: r.x + 14, y: r.y + 44, w: r.w - 28, h: 1 }, th.separator);
        paint_app_icon(p, th, &it.app_id, r.x + 12, r.y + 10, 26, false);
        let t = fit_text(p, &it.title, r.w - 74, 12, Weight::Bold);
        p.text(&t, r.x + 46, r.y + 16, 12, Weight::Bold, th.text_fg);
        // corps : grande tuile centrée
        paint_app_icon(p, th, &it.app_id, r.x + (r.w - 64) / 2, r.y + 62, 64, it.minimized);
        let name = friendly(&it.app_id);
        let w = p.text_width(&name, 11, Weight::Regular);
        p.text(&name, r.x + (r.w - w) / 2, r.y + r.h - 24, 11, Weight::Regular, th.text_gray);
        if it.activated {
            p.fill_circle(r.x + r.w - 18, r.y + 18, 4, th.accent);
        }
        if it.minimized {
            let lab = "Réduite";
            let w = p.text_width(lab, 10, Weight::Bold);
            p.text(lab, r.x + r.w - 14 - w, r.y + r.h - 24, 10, Weight::Bold, th.warn);
        }
    }
}

/// Dessine la tuile d'une application : icône RÉELLE (freedesktop, via
/// yaor-assets) et repli sur la tuile-glyphe historique quand le système
/// n'expose aucune icône. Une fenêtre minimisée reçoit un voile sombre.
fn paint_app_icon(
    p: &mut dyn Painter,
    th: &Theme,
    app_id: &str,
    x: i32,
    y: i32,
    size: i32,
    minimized: bool,
) {
    if let Some(img) = yaor_assets::app_icon(app_id, size.max(1) as u32) {
        p.image(x, y, img.w as i32, img.h as i32, &img.to_argb8888());
        if minimized {
            p.fill_rrect(Rect { x, y, w: size, h: size }, (size / 5).max(4), 0x99000000);
        }
        return;
    }
    let mut style = app_style(app_id);
    let mut glyph = 0xFFFFFFFF;
    if minimized {
        style.top = yaor_ui::icons::mix(style.top, th.panel_bg, 0.5);
        style.bottom = yaor_ui::icons::mix(style.bottom, th.panel_bg, 0.5);
        glyph = yaor_ui::icons::mix(0xFFFFFFFF, th.panel_bg, 0.4);
    }
    p.tile(x, y, size, style, glyph);
}

/// Nom lisible d'un `app_id` : « yaor-files » → « Fichiers », sinon l'id
/// avec une majuscule.
pub fn friendly(app_id: &str) -> String {
    match app_id {
        "yaor-files" => "Fichiers".into(),
        "luciole" | "dev.noctalia.luciole" | "dev.noctalia.luciole-chooser" => {
            "Fichiers".into()
        }
        "rio" | "rioterm" => "Terminal".into(),
        "foot" => "Terminal".into(),
        "yaor-settings" => "Réglages".into(),
        "yaor-center" => "Centre de contrôle".into(),
        "fuzzel" => "Lanceur".into(),
        "" => "Application".into(),
        id => {
            let mut c = id.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yaor_ui::Recorder;

    fn items(n: usize, active: usize) -> Vec<Item> {
        let ids = ["yaor-files", "foot", "yaor-settings", "firefox", "vlc", "gimp", "yaor-center", "x"];
        (0..n)
            .map(|i| Item { title: format!("Fenêtre {i}"), app_id: ids[i % ids.len()].into(), activated: i == active, minimized: i == 3 })
            .collect()
    }

    #[test]
    fn alt_tab_demarre_sur_la_fenetre_suivante() {
        let s = Switcher::new(Mode::AltTab, items(4, 0));
        assert_eq!(s.selected, 1);
        let s = Switcher::new(Mode::AltTab, items(4, 3));
        assert_eq!(s.selected, 0, "circulaire");
        let s = Switcher::new(Mode::AltTab, items(1, 0));
        assert_eq!(s.selected, 0, "une seule fenêtre : elle-même");
        let s = Switcher::new(Mode::Overview, items(4, 2));
        assert_eq!(s.selected, 2, "vue d'ensemble : l'active");
    }

    #[test]
    fn navigation_circulaire_et_validation() {
        let mut s = Switcher::new(Mode::AltTab, items(3, 0));
        s.next();
        s.next();
        assert_eq!(s.selected, 0);
        s.prev();
        assert_eq!(s.selected, 2);
        assert_eq!(s.commit(), Outcome::Activate(2));
        let vide = Switcher::new(Mode::AltTab, vec![]);
        assert_eq!(vide.commit(), Outcome::Close);
    }

    #[test]
    fn deplacement_en_grille() {
        let mut s = Switcher::new(Mode::Overview, items(7, 0));
        s.move_grid(1, 0, 3);
        assert_eq!(s.selected, 1);
        s.move_grid(0, 1, 3);
        assert_eq!(s.selected, 4);
        s.move_grid(0, 1, 3);
        assert_eq!(s.selected, 0, "7 fenêtres : 7 % 7 = retour au début");
        s.move_grid(-1, 0, 3);
        assert_eq!(s.selected, 6);
    }

    #[test]
    fn bande_limitee_et_centree_sur_la_selection() {
        let mut s = Switcher::new(Mode::AltTab, items(12, 0));
        s.selected = 0;
        let (_, cells) = s.layout(1280, 720);
        assert_eq!(cells.len(), STRIP_MAX);
        assert_eq!(cells[0].0, 0);
        s.selected = 11;
        let (_, cells) = s.layout(1280, 720);
        assert_eq!(cells.last().unwrap().0, 11);
        s.selected = 6;
        let (panel, cells) = s.layout(1280, 720);
        assert!(cells.iter().any(|(i, _)| *i == 6));
        assert!(panel.x >= 0 && panel.x + panel.w <= 1280);
    }

    #[test]
    fn grille_tient_a_l_ecran_et_hit_test() {
        let s = Switcher::new(Mode::Overview, items(8, 0));
        let (panel, cells) = s.layout(1280, 720);
        assert_eq!(cells.len(), 8);
        assert!(panel.x >= 0 && panel.x + panel.w <= 1280 && panel.y >= 0);
        let (i, r) = cells[5];
        assert_eq!(s.hit(1280, 720, r.x + 4, r.y + 4), Ok(i));
        assert_eq!(s.hit(1280, 720, 2, 2), Err(true), "dehors du panneau");
        assert_eq!(Switcher::grid_cols(1280), 4);
        assert_eq!(Switcher::grid_cols(300), 1);
    }

    #[test]
    fn rendu_emet_titres_et_etats() {
        let th = Theme::CANONIQUE;
        let s = Switcher::new(Mode::Overview, items(5, 0));
        let mut rec = Recorder::new(1280, 720);
        s.paint(&mut rec, &th, 1280, 720);
        let t = rec.texts();
        assert!(t.contains(&"Fenêtre 0") && t.contains(&"Fichiers") && t.contains(&"Réduite"));
        let a = Switcher::new(Mode::AltTab, items(3, 0));
        let mut rec = Recorder::new(1280, 720);
        a.paint(&mut rec, &th, 1280, 720);
        assert!(rec.texts().contains(&"Fenêtre 1"), "titre de la sélection sous la bande");
        let vide = Switcher::new(Mode::AltTab, vec![]);
        let mut rec = Recorder::new(1280, 720);
        vide.paint(&mut rec, &th, 1280, 720);
        assert!(rec.texts().contains(&"Aucune fenêtre ouverte"));
    }

    #[test]
    fn le_voile_n_existe_qu_en_vue_d_ensemble() {
        assert_eq!(Switcher::new(Mode::AltTab, items(3, 0)).veil(), 0);
        assert_eq!(Switcher::new(Mode::Overview, items(3, 0)).veil() >> 24, 0x99);
    }

    #[test]
    fn noms_lisibles() {
        assert_eq!(friendly("foot"), "Terminal");
        assert_eq!(friendly("firefox"), "Firefox");
        assert_eq!(friendly(""), "Application");
    }

    /// `YAOR_PREVIEW_DIR=/tmp/x cargo test -p yaor-switcher apercu`
    #[test]
    fn apercu_selecteur() {
        use yaor_ui::CpuPainter;
        let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/../yaor-assets/assets");
        let (sw, sh) = (1280i32, 720i32);
        let cfg = yaor_config::presets::glass_braise();
        let th = Theme::from_config(&cfg);
        let wall = yaor_assets::wallpaper_argb(&format!("{assets}/fond_ecran.png"), true, sw as u32, sh as u32);
        let kit = yaor_ui::GlassKit::build(&cfg, (sw, sh), wall.clone()).expect("verre");
        for (nom, mode, n) in [("alttab", Mode::AltTab, 5), ("overview", Mode::Overview, 6)] {
            let s = Switcher::new(mode, items(n, 0));
            let mut buf = vec![0u8; (sw * sh * 4) as usize];
            s.paint(&mut CpuPainter::new_premul(&mut buf, sw, sh).with_glass(Some(&kit), (0, 0)), &th, sw, sh);
            if let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") {
                let mut desk = wall.clone().unwrap_or_else(|| vec![24u8; (sw * sh * 4) as usize]);
                yaor_ui::blit(&mut desk, sw, sh, 0, 0, &buf, sw, sh);
                let mut out = format!("P6\n{sw} {sh}\n255\n").into_bytes();
                for px in desk.chunks_exact(4) {
                    out.extend_from_slice(&[px[2], px[1], px[0]]);
                }
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(format!("{dir}/switcher-{nom}.ppm"), out).unwrap();
            }
        }
    }
}
