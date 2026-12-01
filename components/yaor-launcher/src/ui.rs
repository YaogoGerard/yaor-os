//! Modèle et rendu du lanceur de recherche (pur : testé sans Wayland).

use crate::apps::AppEntry;
use crate::calc;
use crate::search;
use yaor_ui::icons::{AppStyle, Icon};
use yaor_ui::text::Weight;
use yaor_ui::{app_style, fit_text, Painter, Rect, Theme};

pub const CARD_W: i32 = 640;
const FIELD_H: i32 = 66;
const ROW_H: i32 = 54;
const FOOT_H: i32 = 34;
const RADIUS: i32 = 22;
/// Résultats affichés au plus.
pub const MAX_ROWS: usize = 7;

/// Nature d'un résultat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    App(usize),
    Calc(String),
    Run(String),
}

/// Une ligne de résultat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub kind: Kind,
    pub title: String,
    pub subtitle: String,
    pub app_id: String,
}

/// Ce que l'activation d'une ligne demande au binaire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    None,
    /// Lancer cette commande puis fermer.
    Spawn(String),
}

/// État du lanceur.
#[derive(Debug, Clone)]
pub struct Launcher {
    pub query: String,
    apps: Vec<AppEntry>,
    pub rows: Vec<Row>,
    pub selected: usize,
}

impl Launcher {
    pub fn new(apps: Vec<AppEntry>) -> Launcher {
        let mut l = Launcher { query: String::new(), apps, rows: Vec::new(), selected: 0 };
        l.rebuild();
        l
    }

    fn rebuild(&mut self) {
        self.rows.clear();
        let q = self.query.trim_start().to_string();
        if let Some(cmd) = q.strip_prefix('>').or_else(|| q.strip_prefix('!')) {
            let cmd = cmd.trim();
            if !cmd.is_empty() {
                self.rows.push(Row {
                    kind: Kind::Run(cmd.to_string()),
                    title: format!("Exécuter : {cmd}"),
                    subtitle: "Commande shell".to_string(),
                    app_id: "yaor-term".to_string(),
                });
            }
            self.selected = 0;
            return;
        }
        if calc::is_calculation(&q) {
            if let Ok(v) = calc::eval(&q) {
                let r = calc::format_result(v);
                self.rows.push(Row { kind: Kind::Calc(r.clone()), title: format!("= {r}"), subtitle: q.trim().to_string(), app_id: String::new() });
            }
        }
        let ranked = search::rank(&q, self.apps.iter().map(|a| a.name.as_str()));
        for (i, _) in ranked {
            if self.rows.len() >= MAX_ROWS {
                break;
            }
            let a = &self.apps[i];
            self.rows.push(Row {
                kind: Kind::App(i),
                title: a.name.clone(),
                subtitle: if a.comment.is_empty() { a.exec.clone() } else { a.comment.clone() },
                app_id: a.app_id.clone(),
            });
        }
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        if q.is_empty() || self.selected >= self.rows.len() {
            self.selected = 0;
        }
    }

    pub fn type_text(&mut self, s: &str) {
        let clean: String = s.chars().filter(|c| !c.is_control()).collect();
        if clean.is_empty() {
            return;
        }
        self.query.push_str(&clean);
        self.selected = 0;
        self.rebuild();
    }

    pub fn backspace(&mut self) {
        self.query.pop();
        self.selected = 0;
        self.rebuild();
    }

    pub fn select(&mut self, delta: i32) {
        if self.rows.is_empty() {
            return;
        }
        let n = self.rows.len() as i32;
        self.selected = (self.selected as i32 + delta).rem_euclid(n) as usize;
    }

    /// Active la ligne sélectionnée.
    pub fn activate(&mut self) -> Outcome {
        let Some(row) = self.rows.get(self.selected).cloned() else {
            return Outcome::None;
        };
        match row.kind {
            // un calcul : le résultat devient la nouvelle requête (on peut enchaîner)
            Kind::Calc(r) => {
                self.query = r;
                self.selected = 0;
                self.rebuild();
                Outcome::None
            }
            Kind::Run(cmd) => Outcome::Spawn(cmd),
            Kind::App(i) => Outcome::Spawn(self.apps[i].exec.clone()),
        }
    }

    // --- mise en page ---------------------------------------------------------------

    /// (carte, zone du champ, lignes) pour un écran `sw`×`sh`.
    pub fn layout(&self, sw: i32, sh: i32) -> (Rect, Rect, Vec<Rect>) {
        let n = self.rows.len().max(1) as i32;
        let h = FIELD_H + 1 + n * ROW_H + 12 + FOOT_H;
        let x = (sw - CARD_W) / 2;
        let y = (sh as f64 * 0.17) as i32;
        let card = Rect { x, y, w: CARD_W, h };
        let field = Rect { x, y, w: CARD_W, h: FIELD_H };
        let rows = (0..self.rows.len() as i32)
            .map(|i| Rect { x: x + 10, y: y + FIELD_H + 6 + i * ROW_H, w: CARD_W - 20, h: ROW_H - 4 })
            .collect();
        (card, field, rows)
    }

    /// Rectangle de la carte avec le NOMBRE MAXIMAL de lignes : la surface de
    /// l'outil est dimensionnée une fois pour toutes sur celui-ci (la carte
    /// grandit et rétrécit à l'intérieur, sans redimensionner la surface).
    pub fn card_max(&self, sw: i32, sh: i32) -> Rect {
        let h = FIELD_H + 1 + MAX_ROWS as i32 * ROW_H + 12 + FOOT_H;
        Rect { x: (sw - CARD_W) / 2, y: (sh as f64 * 0.17) as i32, w: CARD_W, h }
    }

    /// Ligne sous le pointeur (`Err(true)` : dehors, `Err(false)` : sur la carte).
    pub fn hit(&self, sw: i32, sh: i32, x: i32, y: i32) -> Result<usize, bool> {
        let (card, _, rows) = self.layout(sw, sh);
        let inside = |r: &Rect| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
        if !inside(&card) {
            return Err(true);
        }
        rows.iter().position(inside).ok_or(false)
    }

    pub fn paint(&self, p: &mut dyn Painter, th: &Theme, sw: i32, sh: i32) {
        let (card, field, rows) = self.layout(sw, sh);
        p.shadow(card, RADIUS, 40, 14, 0x90000000);
        p.glass(card, RADIUS, th.panel_bg);
        p.stroke_rrect(card, RADIUS, 1, 0x26FFFFFF);

        // Champ de recherche
        p.icon(Icon::Search, field.x + 24, field.y + 22, 22, th.accent);
        let tx = field.x + 60;
        let max_w = CARD_W - 60 - 28;
        if self.query.is_empty() {
            p.text("Rechercher, calculer, > commande…", tx, field.y + 21, 18, Weight::Regular, th.text_gray);
            p.fill_rrect(Rect { x: tx - 6, y: field.y + 20, w: 2, h: 26 }, 1, th.accent);
        } else {
            let shown = fit_text(p, &self.query, max_w, 18, Weight::Regular);
            p.text(&shown, tx, field.y + 21, 18, Weight::Regular, th.text_fg);
            let w = p.text_width(&shown, 18, Weight::Regular);
            p.fill_rrect(Rect { x: tx + w + 2, y: field.y + 20, w: 2, h: 26 }, 1, th.accent);
        }
        p.fill_rect(Rect { x: card.x + 18, y: field.y + FIELD_H, w: CARD_W - 36, h: 1 }, th.separator);

        // Résultats
        if self.rows.is_empty() {
            let cy = field.y + FIELD_H + 18;
            let msg = if self.query.trim_start().starts_with(['>', '!']) { "Tapez une commande après >" } else { "Aucun résultat" };
            let w = p.text_width(msg, 13, Weight::Regular);
            p.text(msg, card.x + (CARD_W - w) / 2, cy + 6, 13, Weight::Regular, th.text_gray);
        }
        for (i, (r, row)) in rows.iter().zip(&self.rows).enumerate() {
            let sel = i == self.selected;
            if sel {
                p.fill_rrect(*r, 14, 0x30000000 | (th.accent & 0x00FFFFFF));
                p.stroke_rrect(*r, 14, 1, 0x55000000 | (th.accent & 0x00FFFFFF));
            }
            let style: AppStyle = match row.kind {
                Kind::Calc(_) => AppStyle { icon: Icon::Calc, top: 0xFF4ADE80, bottom: 0xFF16A34A },
                _ => app_style(&row.app_id),
            };
            p.tile(r.x + 10, r.y + 7, 36, style, 0xFFFFFFFF);
            let big = matches!(row.kind, Kind::Calc(_));
            let title = fit_text(p, &row.title, r.w - 140, if big { 18 } else { 14 }, Weight::Bold);
            p.text(&title, r.x + 58, r.y + if big { 6 } else { 8 }, if big { 18 } else { 14 }, Weight::Bold, th.text_fg);
            if !big || !row.subtitle.is_empty() {
                let sub = fit_text(p, &row.subtitle, r.w - 140, 11, Weight::Regular);
                p.text(&sub, r.x + 58, r.y + if big { 30 } else { 27 }, 11, Weight::Regular, th.text_gray);
            }
            if sel {
                let hint = if matches!(row.kind, Kind::Calc(_)) { "↵ garder" } else { "↵ ouvrir" };
                let w = p.text_width(hint, 11, Weight::Bold);
                p.text(hint, r.x + r.w - 14 - w, r.y + 18, 11, Weight::Bold, th.accent);
            }
        }

        // Pied : raccourcis
        let fy = card.y + card.h - FOOT_H + 8;
        p.text("↑↓ naviguer     ↵ ouvrir     Échap fermer     > commande", card.x + 22, fy, 10, Weight::Regular, th.text_gray);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::builtins;
    use yaor_ui::Recorder;

    fn lanceur() -> Launcher {
        let mut apps = builtins();
        apps.push(AppEntry { name: "Firefox".into(), exec: "firefox".into(), app_id: "firefox".into(), comment: "Naviguer sur le web".into() });
        apps.push(AppEntry { name: "Éditeur de texte".into(), exec: "gedit".into(), app_id: "gedit".into(), comment: String::new() });
        Launcher::new(apps)
    }

    #[test]
    fn requete_vide_liste_les_applications() {
        let l = lanceur();
        assert_eq!(l.rows.len(), 6);
        assert_eq!(l.selected, 0);
    }

    #[test]
    fn frappe_filtre_insensible_aux_accents() {
        let mut l = lanceur();
        l.type_text("edit");
        assert_eq!(l.rows[0].title, "Éditeur de texte");
        l.backspace();
        l.backspace();
        l.backspace();
        l.backspace();
        l.type_text("fire");
        assert_eq!(l.rows[0].title, "Firefox");
        l.type_text("zzz");
        assert!(l.rows.is_empty());
        assert_eq!(l.activate(), Outcome::None, "rien à lancer");
    }

    #[test]
    fn calcul_integre_et_enchainement() {
        let mut l = lanceur();
        l.type_text("2+2*3");
        assert_eq!(l.rows[0].kind, Kind::Calc("8".into()));
        assert_eq!(l.rows[0].title, "= 8");
        assert_eq!(l.rows[0].subtitle, "2+2*3");
        assert_eq!(l.activate(), Outcome::None, "entrée garde le résultat");
        assert_eq!(l.query, "8");
        l.type_text("*2");
        assert_eq!(l.rows[0].title, "= 16");
    }

    #[test]
    fn commande_shell_avec_chevron() {
        let mut l = lanceur();
        l.type_text("> ls -la /tmp");
        assert_eq!(l.rows.len(), 1);
        assert_eq!(l.activate(), Outcome::Spawn("ls -la /tmp".into()));
        let mut l2 = lanceur();
        l2.type_text("!");
        assert!(l2.rows.is_empty());
    }

    #[test]
    fn lancement_d_une_application() {
        let mut l = lanceur();
        l.type_text("term");
        assert_eq!(l.activate(), Outcome::Spawn("yaor-term".into()));
    }

    #[test]
    fn navigation_circulaire() {
        let mut l = lanceur();
        l.select(-1);
        assert_eq!(l.selected, l.rows.len() - 1);
        l.select(1);
        assert_eq!(l.selected, 0);
        let mut vide = lanceur();
        vide.type_text("zzzzz");
        vide.select(1);
        assert_eq!(vide.selected, 0);
    }

    #[test]
    fn caracteres_de_controle_ignores() {
        let mut l = lanceur();
        l.type_text("\u{7f}\n\t");
        assert_eq!(l.query, "");
        l.type_text("a\nb");
        assert_eq!(l.query, "ab");
    }

    #[test]
    fn la_carte_courante_tient_dans_le_rectangle_maximal() {
        let mut l = lanceur();
        for q in ["", "e", "zzz", "2+2"] {
            l.query.clear();
            l.type_text(q);
            let (card, _, _) = l.layout(1280, 720);
            let max = l.card_max(1280, 720);
            assert_eq!((card.x, card.y, card.w), (max.x, max.y, max.w));
            assert!(card.h <= max.h, "{q:?} : {} <= {}", card.h, max.h);
        }
    }

    #[test]
    fn mise_en_page_et_hit_test() {
        let l = lanceur();
        let (card, field, rows) = l.layout(1280, 720);
        assert_eq!(card.x, (1280 - CARD_W) / 2);
        assert_eq!(rows.len(), l.rows.len());
        assert!(card.y + card.h < 720);
        assert_eq!(l.hit(1280, 720, rows[2].x + 5, rows[2].y + 5), Ok(2));
        assert_eq!(l.hit(1280, 720, field.x + 5, field.y + 5), Err(false), "sur la carte, hors ligne");
        assert_eq!(l.hit(1280, 720, 3, 3), Err(true), "dehors");
    }

    #[test]
    fn rendu_emet_les_textes() {
        let th = Theme::CANONIQUE;
        let mut rec = Recorder::new(1280, 720);
        lanceur().paint(&mut rec, &th, 1280, 720);
        let t = rec.texts();
        assert!(t.contains(&"Rechercher, calculer, > commande…") && t.contains(&"Fichiers") && t.contains(&"↵ ouvrir"));
        let mut l = lanceur();
        l.type_text("zzz");
        let mut rec = Recorder::new(1280, 720);
        l.paint(&mut rec, &th, 1280, 720);
        assert!(rec.texts().contains(&"Aucun résultat"));
        let mut c = lanceur();
        c.type_text("12*(3+4)");
        let mut rec = Recorder::new(1280, 720);
        c.paint(&mut rec, &th, 1280, 720);
        assert!(rec.texts().contains(&"= 84") && rec.texts().contains(&"↵ garder"));
    }

    /// `YAOR_PREVIEW_DIR=/tmp/x cargo test -p yaor-launcher apercu`
    #[test]
    fn apercu_lanceur() {
        use yaor_ui::CpuPainter;
        let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/../yaor-assets/assets");
        let (sw, sh) = (1280i32, 720i32);
        let cfg = yaor_config::presets::glass_braise();
        let th = Theme::from_config(&cfg);
        let wall = yaor_assets::wallpaper_argb(&format!("{assets}/fond_ecran.png"), true, sw as u32, sh as u32);
        let kit = yaor_ui::GlassKit::build(&cfg, (sw, sh), wall.clone()).expect("verre");
        for (nom, q) in [("launcher", "e"), ("launcher-calc", "12*(3+4)")] {
            let mut l = lanceur();
            l.type_text(q);
            let mut buf = vec![0u8; (sw * sh * 4) as usize];
            l.paint(&mut CpuPainter::new_premul(&mut buf, sw, sh).with_glass(Some(&kit), (0, 0)), &th, sw, sh);
            if let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") {
                let mut desk = wall.clone().unwrap_or_else(|| vec![24u8; (sw * sh * 4) as usize]);
                yaor_ui::blit(&mut desk, sw, sh, 0, 0, &buf, sw, sh);
                let mut out = format!("P6\n{sw} {sh}\n255\n").into_bytes();
                for px in desk.chunks_exact(4) {
                    out.extend_from_slice(&[px[2], px[1], px[0]]);
                }
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(format!("{dir}/{nom}.ppm"), out).unwrap();
            }
        }
    }
}
