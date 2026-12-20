//! Modèle et rendu de la palette de commandes YAOR (pur : testé sans
//! Wayland).
//!
//! Planche `tiling/03` : « surface flottante de 560 », rayon 12, ombre
//! `0 24 60 #000000B3`, « le champ occupe 44, les catégories 32, chaque
//! commande 32 », « Le raccourci de la commande sélectionnée s'affiche à
//! droite », « se ferme dès qu'une commande s'exécute », « La sélection
//! suit le clavier : la souris n'est jamais nécessaire ».
//!
//! Palier 1 : uniquement les commandes EXÉCUTABLES — espaces de travail
//! (yaor-ctl / yaor_workspace_v1) et applications (catalogue yaor-assets).
//! Dispositions (« Empiler trois panneaux »…), sous-commandes (⇥),
//! historique et indexation n'ont pas de mécanique YAOR : ils sont
//! MASQUÉS (règle YAOR — pas de fonction simulée).

use yaor_assets::AppEntry;
use yaor_ui::icons::Icon;
use yaor_ui::text::Weight;
use yaor_ui::widgets::{hairline, tint};
use yaor_ui::{app_style, fit_text, Painter, Rect, Theme};

/// Géométrie — planche `tiling/03`.
pub const CARD_W: i32 = 560;
pub const RADIUS: i32 = 12;

/// Géométrie de la carte selon le profil courant : Classique = 600 /
/// rayon 16 (menu Démarrer des jetons), macOS-like = 640 / rayon 16
/// (carte Spotlight), Tiling = 560 / rayon 12 (planche tiling/03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaletteStyle {
    pub card_w: i32,
    pub radius: i32,
    pub row_radius: i32,
}

impl PaletteStyle {
    pub const fn for_profile(profile: Option<yaor_config::Profile>) -> Self {
        match profile {
            Some(yaor_config::Profile::Classic) => Self {
                card_w: 600,
                radius: 16,
                row_radius: 6,
            },
            Some(yaor_config::Profile::Macos) => Self {
                card_w: 640,
                radius: 16,
                row_radius: 8,
            },
            Some(yaor_config::Profile::Tiling) | None => Self {
                card_w: CARD_W,
                radius: RADIUS,
                row_radius: 6,
            },
        }
    }
}
/// Champ de recherche — planche : « le champ occupe 44 ».
pub const FIELD_H: i32 = 44;
/// Rangée de catégories — planche : « les catégories 32 ».
pub const CAT_H: i32 = 32;
/// Rangée de commande — planche : « chaque commande 32 ».
pub const CMD_H: i32 = 32;
const PAD: i32 = 8;
const FOOT_H: i32 = 22;
/// Commandes visibles maximum (fenêtre de défilement autour de la
/// sélection). La carte garde une hauteur fixe au palier 1 (la planche
/// dit « hug » ; redimensionner à chaud n'existe pas encore dans
/// yaor-overlay — écart consigné).
pub const MAX_VISIBLE: usize = 8;
/// Hauteur de la carte : champ + catégories + 8 commandes + pied.
pub const CARD_H: i32 =
    PAD + FIELD_H + 4 + CAT_H + 4 + MAX_VISIBLE as i32 * CMD_H + 4 + FOOT_H + PAD;
/// Ombre — planche : `0 24 60 #000000B3`.
const SHADOW_BLUR: i32 = 60;
const SHADOW_OFFSET: i32 = 24;
const SHADOW_COLOR: u32 = 0xB3_00_00_00;
/// Marge haute (ruban du bureau = 36, planche tiling/01).
const TOP: i32 = 44;

/// Filtre de catégorie — planche : « Tout », puis les familles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Tout,
    Espace,
    Application,
}

impl Category {
    pub const ALL: [Category; 3] = [Category::Tout, Category::Espace, Category::Application];

    pub fn label(self) -> &'static str {
        match self {
            Category::Tout => "Tout",
            Category::Espace => "Espace",
            Category::Application => "Application",
        }
    }

    pub fn next(self) -> Category {
        let i = Category::ALL.iter().position(|c| *c == self).unwrap_or(0);
        Category::ALL[(i + 1) % Category::ALL.len()]
    }

    pub fn prev(self) -> Category {
        let i = Category::ALL.iter().position(|c| *c == self).unwrap_or(0);
        Category::ALL[(i + Category::ALL.len() - 1) % Category::ALL.len()]
    }
}

/// Commande exécutable (palier 1 : ce qui a une mécanique YAOR).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cmd {
    /// Bascule vers l'espace N (indice base 0) — `yaor-ctl workspace`.
    Workspace(usize),
    /// Envoie la fenêtre focusée à l'espace N — `yaor-ctl send`.
    Send(usize),
    /// Lance cette application (ligne Exec du catalogue, sans field
    /// codes — yaor-assets).
    Launch(AppEntry),
}

/// Une ligne affichée : libellé + raccourci (à droite, planche).
#[derive(Debug, Clone)]
pub struct Item {
    pub cmd: Cmd,
    pub label: String,
    pub shortcut: String,
}

/// État de la palette : requête + catégorie + sélection + sources.
#[derive(Debug, Clone)]
pub struct Palette {
    pub query: String,
    pub category: Category,
    pub selected: usize,
    /// Spécifications brutes de `[keys] workspace` (« Mod+1 »…) : le
    /// raccourci affiché EST le vrai raccourci.
    pub workspaces: Vec<String>,
    pub apps: Vec<AppEntry>,
}

/// Ce que le binaire doit faire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Close,
    Run(Cmd),
}

impl Palette {
    pub fn new(workspaces: Vec<String>, apps: Vec<AppEntry>) -> Palette {
        Palette {
            query: String::new(),
            category: Category::Tout,
            selected: 0,
            workspaces,
            apps,
        }
    }

    /// Lignes affichées : catégorie (filtre) + requête (sous-chaîne
    /// insensible à la casse du libellé et des alias). Ordre : espaces
    /// d'abord (bascule puis envoi), puis applications.
    pub fn results(&self) -> Vec<Item> {
        let needle = self.query.to_lowercase();
        let mut v = Vec::new();
        let want_espace = matches!(self.category, Category::Tout | Category::Espace);
        let want_app = matches!(self.category, Category::Tout | Category::Application);
        if want_espace {
            for (i, spec) in self.workspaces.iter().enumerate() {
                let bascule = format!("Aller à l'espace {}", i + 1);
                let envoi = format!("Envoyer la fenêtre à l'espace {}", i + 1);
                // Alias « espace ws bureau » : la requête « espace »
                // trouve toutes les lignes (planche : « Alias et mots… »).
                if hit(&bascule, "espace ws bureau", &needle) {
                    v.push(Item {
                        cmd: Cmd::Workspace(i),
                        label: bascule,
                        shortcut: spec.clone(),
                    });
                }
                if hit(&envoi, "espace ws envoyer fenetre", &needle) {
                    v.push(Item {
                        cmd: Cmd::Send(i),
                        label: envoi,
                        shortcut: spec.clone(),
                    });
                }
            }
        }
        if want_app {
            for app in &self.apps {
                if yaor_assets::apps::filter(std::slice::from_ref(app), &self.query).is_empty() {
                    continue;
                }
                v.push(Item {
                    cmd: Cmd::Launch(app.clone()),
                    label: app.name.clone(),
                    shortcut: String::new(),
                });
            }
        }
        v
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
        let n = self.results().len();
        if n > 0 {
            self.selected = (self.selected + 1) % n;
        }
    }

    pub fn prev(&mut self) {
        let n = self.results().len();
        if n > 0 {
            self.selected = (self.selected + n - 1) % n;
        }
    }

    /// ←/→ : catégorie précédente/suivante (la sélection repart à zéro).
    pub fn category_next(&mut self) {
        self.category = self.category.next();
        self.selected = 0;
    }

    pub fn category_prev(&mut self) {
        self.category = self.category.prev();
        self.selected = 0;
    }

    /// Entrée : exécute la sélection (fermer si aucune).
    pub fn commit(&self) -> Outcome {
        let r = self.results();
        match r.get(self.selected.min(r.len().saturating_sub(1))) {
            None => Outcome::Close,
            Some(item) => Outcome::Run(item.cmd.clone()),
        }
    }

    // --- mise en page ------------------------------------------------------------------

    fn visible_window(&self, count: usize) -> (usize, usize) {
        if count <= MAX_VISIBLE {
            return (0, count);
        }
        let start = self
            .selected
            .saturating_sub(MAX_VISIBLE / 2)
            .min(count - MAX_VISIBLE);
        (start, start + MAX_VISIBLE)
    }

    /// (carte, champ, catégorie, rangées, pied) — coordonnées écran.
    pub fn layout(&self, sw: i32) -> (Rect, Rect, Rect, Vec<(usize, Rect)>, Rect) {
        self.layout_with(PaletteStyle::for_profile(None), sw)
    }

    /// Idem, pour le style du profil courant.
    pub fn layout_with(
        &self,
        style: PaletteStyle,
        sw: i32,
    ) -> (Rect, Rect, Rect, Vec<(usize, Rect)>, Rect) {
        let card = Rect {
            x: (sw - style.card_w) / 2,
            y: TOP,
            w: style.card_w,
            h: CARD_H,
        };
        let field = Rect {
            x: card.x + PAD,
            y: card.y + PAD,
            w: card.w - 2 * PAD,
            h: FIELD_H,
        };
        let cats = Rect {
            x: card.x + PAD,
            y: field.y + field.h + 4,
            w: card.w - 2 * PAD,
            h: CAT_H,
        };
        let n = self.results().len();
        let (a, b) = self.visible_window(n);
        let rows_y = cats.y + cats.h + 4;
        let rows = (a..b)
            .map(|i| {
                (
                    i,
                    Rect {
                        x: card.x + PAD,
                        y: rows_y + (i - a) as i32 * CMD_H,
                        w: card.w - 2 * PAD,
                        h: CMD_H,
                    },
                )
            })
            .collect();
        let foot = Rect {
            x: card.x + PAD,
            y: card.y + card.h - PAD - FOOT_H,
            w: card.w - 2 * PAD,
            h: FOOT_H,
        };
        (card, field, cats, rows, foot)
    }

    /// Zone d'une catégorie (pour le clic) — planche : rangée 32.
    pub fn category_rect(&self, sw: i32, c: Category) -> Rect {
        self.category_rect_with(PaletteStyle::for_profile(None), sw, c)
    }

    /// Idem, pour le style du profil courant.
    pub fn category_rect_with(&self, style: PaletteStyle, sw: i32, c: Category) -> Rect {
        let (_, _, cats, _, _) = self.layout_with(style, sw);
        let w = cats.w / Category::ALL.len() as i32;
        let i = Category::ALL.iter().position(|x| *x == c).unwrap_or(0);
        Rect {
            x: cats.x + i as i32 * w,
            y: cats.y,
            w,
            h: CAT_H,
        }
    }

    /// Ce que le pointeur a touché : catégorie ou ligne (Err(true) :
    /// dehors de la carte).
    pub fn hit(&self, sw: i32, _sh: i32, x: i32, y: i32) -> Result<Hit, bool> {
        self.hit_with(PaletteStyle::for_profile(None), sw, _sh, x, y)
    }

    /// Idem, pour le style du profil courant.
    pub fn hit_with(
        &self,
        style: PaletteStyle,
        sw: i32,
        _sh: i32,
        x: i32,
        y: i32,
    ) -> Result<Hit, bool> {
        let (card, _, cats, rows, _) = self.layout_with(style, sw);
        let inside = |r: &Rect| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
        if !inside(&card) {
            return Err(true);
        }
        if inside(&cats) {
            let w = cats.w / Category::ALL.len() as i32;
            let i = ((x - cats.x) / w).clamp(0, Category::ALL.len() as i32 - 1) as usize;
            return Ok(Hit::Category(Category::ALL[i]));
        }
        if let Some((i, _)) = rows.iter().find(|(_, r)| inside(r)) {
            return Ok(Hit::Row(*i));
        }
        Ok(Hit::None)
    }

    // --- rendu ----------------------------------------------------------------------------

    pub fn paint(&self, p: &mut dyn Painter, th: &Theme, sw: i32, _sh: i32) {
        self.paint_with(p, th, PaletteStyle::for_profile(None), sw, _sh)
    }

    /// Idem, pour le style du profil courant.
    pub fn paint_with(
        &self,
        p: &mut dyn Painter,
        th: &Theme,
        style: PaletteStyle,
        sw: i32,
        _sh: i32,
    ) {
        let (card, field, cats, rows, foot) = self.layout_with(style, sw);
        // Ombre planche `0 24 60 #000000B3`, plaque verre, liseré.
        p.shadow(card, style.radius, SHADOW_BLUR, SHADOW_OFFSET, SHADOW_COLOR);
        p.glass(card, style.radius, th.surface_elevated);
        p.stroke_rrect(card, style.radius, 1, 0x8C_FFFF_FF);

        // Champ (44) : loupe + requête / invite. La planche propose
        // « Essayez « espace », « div » ou « onglet ». » — « div » et
        // « onglet » désignent des commandes SANS mécanique YAOR (masquées) :
        // l'invite ne cite que l'exécutable.
        p.fill_rrect(field, style.radius - 4, th.surface_content);
        p.stroke_rrect(field, style.radius - 4, 1, hairline(0x14));
        p.icon(
            Icon::Search,
            field.x + 12,
            field.y + (FIELD_H - 16) / 2,
            16,
            th.text_muted,
        );
        if self.query.is_empty() {
            p.text(
                "Essayez « espace » ou « firefox »…",
                field.x + 36,
                field.y + (FIELD_H - 14) / 2,
                12,
                Weight::Regular,
                th.text_muted,
            );
        } else {
            let q = fit_text(p, &self.query, (field.w - 44).max(1), 13, Weight::Regular);
            p.text(
                &q,
                field.x + 36,
                field.y + (FIELD_H - 14) / 2,
                13,
                Weight::Regular,
                th.text_fg,
            );
        }

        // Rangée de catégories (32) : active = accent.
        for c in Category::ALL {
            let r = self.category_rect_with(style, sw, c);
            let active = c == self.category;
            let lab = c.label();
            let w = p.text_width(
                lab,
                11,
                if active {
                    Weight::Bold
                } else {
                    Weight::Regular
                },
            );
            let cx = r.x + (r.w - w) / 2;
            p.text(
                lab,
                cx,
                r.y + (CAT_H - 12) / 2,
                11,
                if active {
                    Weight::Bold
                } else {
                    Weight::Regular
                },
                if active { th.accent } else { th.text_muted },
            );
            if active {
                // Filet sous la catégorie active.
                p.fill_rect(
                    Rect {
                        x: r.x + 8,
                        y: r.y + CAT_H - 2,
                        w: r.w - 16,
                        h: 2,
                    },
                    th.accent,
                );
            }
        }

        // Commandes (32) : libellé à gauche, raccourci à droite (planche).
        let results = self.results();
        if results.is_empty() {
            let msg = if self.query.is_empty() {
                "Aucune commande".to_string()
            } else {
                format!("Aucune commande pour « {} »", self.query)
            };
            let w = p.text_width(&msg, 12, Weight::Regular);
            let top = cats.y + cats.h + 4;
            let bottom = foot.y;
            p.text(
                &msg,
                card.x + (card.w - w) / 2,
                top + (bottom - top) / 2,
                12,
                Weight::Regular,
                th.text_gray,
            );
        }
        for (i, r) in &rows {
            let Some(item) = results.get(*i) else {
                continue;
            };
            let sel = *i == self.selected;
            if sel {
                // Sélection clavier : teinte accent + filet (convention
                // du bureau — « la sélection suit le clavier »).
                p.fill_rrect(*r, style.row_radius, tint(th.accent, 0x33));
                p.stroke_rrect(*r, style.row_radius, 1, th.accent);
            }
            let icon = match &item.cmd {
                Cmd::Workspace(_) | Cmd::Send(_) => Icon::Window,
                Cmd::Launch(app) => app_style(&app.name).icon,
            };
            p.icon(
                icon,
                r.x + 8,
                r.y + (CMD_H - 14) / 2,
                14,
                if sel { th.accent } else { th.text_muted },
            );
            let name = fit_text(p, &item.label, (r.w - 130).max(1), 12, Weight::Regular);
            p.text(
                &name,
                r.x + 30,
                r.y + (CMD_H - 12) / 2,
                12,
                Weight::Regular,
                if sel { th.text_fg } else { th.text_gray },
            );
            if !item.shortcut.is_empty() {
                let s = fit_text(p, &item.shortcut, 90, 10, Weight::Regular);
                let w = p.text_width(&s, 10, Weight::Regular);
                p.text(
                    &s,
                    r.x + r.w - 8 - w,
                    r.y + (CMD_H - 10) / 2,
                    10,
                    Weight::Regular,
                    th.text_muted,
                );
            }
        }

        // Pied : navigation clavier (planche ; « ⇥ sous-commande » omis —
        // pas de sous-commandes au palier 1).
        p.text(
            "↑↓ naviguer · ←→ catégorie · ↩ exécuter · Échap fermer",
            foot.x,
            foot.y + (FOOT_H - 11) / 2,
            10,
            Weight::Regular,
            th.text_muted,
        );
    }
}

/// Ce que le pointeur a touché.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hit {
    Category(Category),
    Row(usize),
    None,
}

/// Sous-chaîne insensible à la casse du libellé OU des alias.
fn hit(label: &str, aliases: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    label.to_lowercase().contains(needle_lower) || aliases.contains(needle_lower)
}

#[cfg(test)]
mod tests {
    use super::*;
    use yaor_ui::{CpuPainter, Recorder, Translated};

    fn app(id: &str, name: &str) -> AppEntry {
        AppEntry {
            id: id.into(),
            name: name.into(),
            exec: format!("{id} --flag"),
            icon: None,
        }
    }

    fn palette() -> Palette {
        Palette::new(
            vec!["Mod+1".into(), "Mod+2".into(), "Mod+3".into()],
            vec![
                app("firefox", "Firefox"),
                app("yaor-settings", "Réglages"),
                app("yaor-terminal", "Terminal"),
            ],
        )
    }

    #[test]
    fn categories_et_commandes_par_defaut() {
        let p = palette();
        assert_eq!(p.category, Category::Tout);
        // 3 espaces × 2 (bascule + envoi) + 3 apps.
        assert_eq!(p.results().len(), 9);
        assert_eq!(p.results()[0].label, "Aller à l'espace 1");
        assert_eq!(
            p.results()[0].shortcut,
            "Mod+1",
            "le raccourci affiché est le vrai"
        );
        assert_eq!(p.results()[1].label, "Envoyer la fenêtre à l'espace 1");
    }

    #[test]
    fn filtre_categorie_et_requete() {
        let mut p = palette();
        p.category = Category::Espace;
        assert_eq!(p.results().len(), 6, "espaces seuls");
        p.category = Category::Application;
        assert_eq!(p.results().len(), 3, "apps seules");
        p.category = Category::Tout;
        p.type_char('e');
        // Sous-chaîne « e » : les lignes « …l'espace N » matchent
        // (alias compris), comme « Firefox ».
        let r = p.results();
        assert!(r.iter().any(|i| i.label.to_lowercase().contains("espace")));
        p.query = "zzz".into();
        assert!(p.results().is_empty());
        assert_eq!(p.commit(), Outcome::Close, "aucune commande : fermer");
    }

    #[test]
    fn commit_et_navigation() {
        let mut p = palette();
        assert_eq!(p.commit(), Outcome::Run(Cmd::Workspace(0)));
        p.next();
        assert_eq!(p.commit(), Outcome::Run(Cmd::Send(0)));
        // ←/→ vers « Application » : la sélection repart à zéro.
        p.category_next();
        p.category_next();
        assert_eq!(p.category, Category::Application);
        assert_eq!(
            p.commit(),
            Outcome::Run(Cmd::Launch(app("firefox", "Firefox")))
        );
        // ←/→ parcourent les catégories, la sélection repart à zéro.
        p.selected = 2;
        p.category_next();
        assert_eq!(p.category, Category::Tout);
        assert_eq!(p.selected, 0);
        p.category_prev();
        assert_eq!(p.category, Category::Application);
    }

    #[test]
    fn geometrie_planche() {
        let p = palette();
        let (card, field, cats, rows, foot) = p.layout(1280);
        assert_eq!(card.w, 560, "largeur de la planche");
        assert_eq!(card.x, (1280 - 560) / 2, "centrée");
        assert_eq!(field.h, 44, "champ 44");
        assert_eq!(cats.h, 32, "catégories 32");
        assert_eq!(rows.len(), 8);
        assert_eq!(rows[0].1.h, 32, "commandes 32");
        assert!(foot.y + foot.h <= card.y + card.h);
    }

    #[test]
    fn clic_categories_et_ranges() {
        let p = palette();
        let (card, _, _, rows, _) = p.layout(1280);
        assert_eq!(p.hit(1280, 720, 5, 5), Err(true), "hors carte");
        let r = p.category_rect(1280, Category::Application);
        assert_eq!(
            p.hit(1280, 720, r.x + 5, r.y + 5),
            Ok(Hit::Category(Category::Application))
        );
        let row = rows[0].1;
        assert_eq!(p.hit(1280, 720, row.x + 5, row.y + 5), Ok(Hit::Row(0)));
        // Dans la carte mais hors des zones : rien.
        let y = card.y + card.h - 3;
        assert_eq!(p.hit(1280, 720, card.x + card.w - 3, y), Ok(Hit::None));
    }

    #[test]
    fn peinture_etats() {
        let th = Theme::CANONIQUE;
        let p = palette();
        let mut rec = Recorder::new(560, CARD_H);
        p.paint(&mut rec, &th, 1280, 720);
        let texts = rec.texts();
        assert!(
            texts.contains(&"Essayez « espace » ou « firefox »…"),
            "invite"
        );
        assert!(
            texts.contains(&"Tout") && texts.contains(&"Espace") && texts.contains(&"Application"),
            "catégories"
        );
        assert!(texts.contains(&"Aller à l'espace 1"), "première commande");
        assert!(texts.contains(&"Mod+1"), "raccourci à droite");
        assert!(
            !texts.iter().any(|t| t.contains("Aucune commande")),
            "pas d'état vide"
        );
        // Sans résultat : message de la planche.
        let mut p2 = palette();
        p2.query = "xyz".into();
        let mut rec2 = Recorder::new(560, CARD_H);
        p2.paint(&mut rec2, &th, 1280, 720);
        assert!(
            rec2.texts().contains(&"Aucune commande pour « xyz »"),
            "état vide (planche)"
        );
    }

    /// `YAOR_PREVIEW_DIR=/tmp/x cargo test -p yaor-palette apercu` :
    /// ruban rendu (requête vide puis alias « espace ») pour la revue
    /// visuelle hors QEMU — même pattern que les autres clients YAOR.
    #[test]
    fn apercu_palette() {
        let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") else {
            return;
        };
        let (sw, sh) = (1280, 800);
        let th = Theme::CANONIQUE;
        for (query, name) in [("", "palette"), ("espace", "palette-espace")] {
            let mut p = palette();
            p.query = query.to_string();
            let (card, _, _, _, _) = p.layout(sw);
            let surf = yaor_overlay::surface_for(card, (sw, sh));
            let mut buf = vec![0u8; (surf.w * surf.h * 4) as usize];
            {
                let mut cpu = CpuPainter::new_premul(&mut buf, surf.w, surf.h);
                let mut tp = Translated::new(&mut cpu, -surf.x, -surf.y);
                p.paint(&mut tp, &th, sw, sh);
            }
            let mid = (((surf.h / 2) as usize) * surf.w as usize + surf.w as usize / 2) * 4;
            assert_eq!(buf[mid + 3], 255, "{name} : ruban peint");
            std::fs::create_dir_all(&dir).unwrap();
            let mut out = format!("P6\n{} {}\n255\n", surf.w, surf.h).into_bytes();
            for px in buf.chunks_exact(4) {
                out.extend_from_slice(&[px[2], px[1], px[0]]);
            }
            std::fs::write(format!("{dir}/yaor-{name}.ppm"), out).unwrap();
        }
    }
}
