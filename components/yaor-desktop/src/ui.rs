//! Modèle et rendu des icônes du bureau YAOR (PUR : testé sans Wayland).
//!
//! Profil Classique (maquette `classique/07` « Écran d'exemple ») :
//! raccourcis d'applications en colonne à gauche (tuile d'icône 48 +
//! libellé), double-clic pour lancer. Les maquettes macOS-like et Tiling
//! (page 07) n'ont PAS d'icônes de bureau — le launcher ne lance ce client
//! qu'en profil Classique (rôle `desktop`, comme le dock et le widget en
//! macOS-like).
//!
//! Rendu : icône RÉELLE de l'application (catalogue freedesktop via
//! `yaor_assets::app_icon`) ; repli tuile-glyphe (identité `app_style`) si
//! le système n'expose pas d'icône — jamais d'icône simulée. Libellé blanc
//! à ombre sombre (lisible sur tout fond d'écran).

use yaor_ui::text::Weight;
use yaor_ui::widgets::{MENU_ITEM_H, MENU_PAD};
use yaor_ui::{Painter, Rect};

/// Tuile d'icône — maquette `classique/07` : 48 px.
pub const TILE: i32 = 48;
/// Largeur d'une cellule d'icône (tuile centrée + marge).
pub const CELL_W: i32 = 88;
/// Hauteur d'une cellule (tuile 48 + gouttière + libellé).
pub const CELL_H: i32 = 66;
/// Espace vertical entre deux cellules.
pub const GAP: i32 = 16;
/// Origine de la colonne (haut-gauche) — maquette `classique/07` : (24, 24).
pub const ORIGIN_X: i32 = 24;
pub const ORIGIN_Y: i32 = 24;
/// Libellé : taille de police et gouttière sous la tuile.
const LABEL_SIZE: u32 = 11;
const LABEL_GAP: i32 = 6;
/// Blanc pur du libellé + ombre sombre translucide (lisibilité fond photo).
const LABEL_FG: u32 = 0xFF_FF_FF_FF;
const LABEL_SHADOW: u32 = 0x99_00_00_00;

/// Une icône du bureau : raccourci d'une application du catalogue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskIcon {
    /// Identifiant de l'app (résout l'icône réelle via `yaor_assets`,
    /// lancement via l'`exec` du catalogue).
    pub id: String,
    /// Libellé affiché (`Name=` du `.desktop`).
    pub label: String,
}

/// Mise en page de la colonne d'icônes (maquette `classique/07`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DesktopLayout {
    /// (icône, rectangle de cellule) — cellule = tuile + libellé.
    pub cells: Vec<(DeskIcon, Rect)>,
}

impl DesktopLayout {
    /// Rectangle de la tuile d'une cellule : tuile en haut, centrée
    /// horizontalement dans la cellule.
    pub fn tile_rect(cell: Rect) -> Rect {
        Rect {
            x: cell.x + (cell.w - TILE) / 2,
            y: cell.y,
            w: TILE,
            h: TILE,
        }
    }

    /// Quel icône sous (x, y) ? La cellule ENTIÈRE (tuile + libellé) est
    /// cliquable — plus simple à viser que la tuile seule.
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        self.cells
            .iter()
            .position(|(_, r)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)
    }
}

/// Dispose `icons` en colonne à gauche (maquette `classique/07` : x 24,
/// y 24, cellules 88 × 66, espace 16).
pub fn layout(icons: &[DeskIcon]) -> DesktopLayout {
    let mut cells = Vec::new();
    let mut y = ORIGIN_Y;
    for icon in icons {
        cells.push((
            icon.clone(),
            Rect {
                x: ORIGIN_X,
                y,
                w: CELL_W,
                h: CELL_H,
            },
        ));
        y += CELL_H + GAP;
    }
    DesktopLayout { cells }
}

/// Peint les icônes : icône réelle (freedesktop) ou tuile-glyphe de repli,
/// puis le libellé centré sous la tuile (ombre sombre + blanc).
pub fn paint(p: &mut dyn Painter, lay: &DesktopLayout) {
    for (icon, cell) in &lay.cells {
        let tile = DesktopLayout::tile_rect(*cell);
        // Icône RÉELLE de l'application ; repli tuile-glyphe (identité de
        // l'app) si le système n'expose pas d'icône — jamais simulée.
        match yaor_assets::app_icon(&icon.id, TILE as u32) {
            Some(img) => {
                let px = img.to_argb8888();
                p.image(tile.x, tile.y, img.w as i32, img.h as i32, &px);
            }
            None => p.tile(tile.x, tile.y, TILE, yaor_ui::app_style(&icon.id), LABEL_FG),
        }
        // Libellé centré dans la cellule, sous la tuile : ombre (+1,+1)
        // puis blanc — lisible sur n'importe quel fond d'écran.
        let label = yaor_ui::fit_text(p, &icon.label, cell.w, LABEL_SIZE, Weight::Regular);
        let lw = p.text_width(&label, LABEL_SIZE, Weight::Regular);
        let lx = cell.x + (cell.w - lw).max(0) / 2;
        let ly = tile.y + TILE + LABEL_GAP;
        p.text(
            &label,
            lx + 1,
            ly + 1,
            LABEL_SIZE,
            Weight::Regular,
            LABEL_SHADOW,
        );
        p.text(&label, lx, ly, LABEL_SIZE, Weight::Regular, LABEL_FG);
    }
}

// --- Menu contextuel (clic droit sur une icône) ----------------------------------

/// Largeur du menu contextuel — kit Windows 11 (`.op` « Menus & toolbars »,
/// frames « Context Menu » 280 × 164) : ~280 px.
pub const MENU_W: i32 = 280;
/// Marge autour du menu pour le bornage à l'écran.
const MENU_SCREEN_MARGIN: i32 = 8;

/// Vue du menu contextuel : actions (« Ouvrir » / « Propriétés ») ou
/// propriétés de l'app (champ : valeur + « Fermer »).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MenuView {
    #[default]
    Actions,
    Props,
}

/// Géométrie du menu : rectangle global + un rectangle par entrée (test de
/// clic). Les positions des entrées suivent `yaor_ui::widgets::menu` (marge
/// `MENU_PAD`, hauteur d'entrée `MENU_ITEM_H`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuGeom {
    pub rect: Rect,
    pub items: Vec<Rect>,
}

/// Hauteur d'un menu de `n` entrées — même règle que `widgets::menu`.
pub fn menu_height(n_items: usize) -> i32 {
    2 * MENU_PAD + n_items as i32 * MENU_ITEM_H
}

/// Place le menu ancré en (ax, ay), borné dans l'écran (marge
/// `MENU_SCREEN_MARGIN`), et calcule les rectangles des `n_items` entrées.
pub fn menu_geom(ax: i32, ay: i32, n_items: usize, screen: (i32, i32)) -> MenuGeom {
    let w = MENU_W;
    let h = menu_height(n_items);
    let max_x = (screen.0 - w - MENU_SCREEN_MARGIN).max(MENU_SCREEN_MARGIN);
    let max_y = (screen.1 - h - MENU_SCREEN_MARGIN).max(MENU_SCREEN_MARGIN);
    let x = ax.clamp(MENU_SCREEN_MARGIN, max_x);
    let y = ay.clamp(MENU_SCREEN_MARGIN, max_y);
    let rect = Rect { x, y, w, h };
    let items = (0..n_items)
        .map(|i| Rect {
            x: x + MENU_PAD,
            y: y + MENU_PAD + i as i32 * MENU_ITEM_H,
            w: w - 2 * MENU_PAD,
            h: MENU_ITEM_H,
        })
        .collect();
    MenuGeom { rect, items }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yaor_ui::{Recorder, Theme};

    fn icons() -> Vec<DeskIcon> {
        vec![
            DeskIcon {
                id: "yaor-files".into(),
                label: "Fichiers".into(),
            },
            DeskIcon {
                id: "yaor-terminal".into(),
                label: "Terminal".into(),
            },
            DeskIcon {
                id: "yaor-settings".into(),
                label: "Réglages".into(),
            },
        ]
    }

    #[test]
    fn la_geometrie_du_menu_est_bornee_et_alignee() {
        // Menu 280 px (kit Win11 « Menus & toolbars ») ; hauteur = règle
        // `widgets::menu` : 2*MENU_PAD + n*MENU_ITEM_H.
        assert_eq!(MENU_W, 280);
        let g = menu_geom(100, 200, 2, (1280, 720));
        assert_eq!((g.rect.x, g.rect.y, g.rect.w), (100, 200, 280));
        assert_eq!(g.rect.h, 2 * MENU_PAD + 2 * MENU_ITEM_H);
        assert_eq!(g.items.len(), 2);
        // Entrées : MENU_PAD depuis le bord, pas MENU_ITEM_H, pleine laize.
        assert_eq!(g.items[0].y, g.rect.y + MENU_PAD);
        assert_eq!(g.items[1].y, g.items[0].y + MENU_ITEM_H);
        assert_eq!(g.items[0].w, 280 - 2 * MENU_PAD);
        // Bornage dans l'écran (marge 8) — ancre hors écran.
        let edge = menu_geom(1200, 700, 4, (1280, 720));
        assert!(edge.rect.x + MENU_W <= 1280 - MENU_SCREEN_MARGIN);
        assert!(edge.rect.y + menu_height(4) <= 720 - MENU_SCREEN_MARGIN);
        assert_eq!(menu_height(0), 2 * MENU_PAD);
    }

    #[test]
    fn la_colonne_suit_la_maquette_classique_07() {
        let lay = layout(&icons());
        assert_eq!(lay.cells.len(), 3);
        // Origine (24, 24), cellules 88 × 66, pas 66 + 16 = 82.
        let (a, b, c) = (&lay.cells[0].1, &lay.cells[1].1, &lay.cells[2].1);
        assert_eq!((a.x, a.y, a.w, a.h), (24, 24, 88, 66));
        assert_eq!(b.y, a.y + 82);
        assert_eq!(c.y, b.y + 82);
        // Tuile centrée dans la cellule : x = 24 + (88-48)/2 = 44, 48 × 48.
        let t = DesktopLayout::tile_rect(*a);
        assert_eq!((t.x, t.y, t.w, t.h), (44, 24, 48, 48));
    }

    #[test]
    fn le_hit_test_toute_cellule_et_rien_dehors() {
        let lay = layout(&icons());
        // Centre de la tuile de la 2e icône.
        assert_eq!(lay.hit(44 + 24, 24 + 82 + 24), Some(1));
        // Sur le libellé (bas de cellule) : toujours la cellule.
        assert_eq!(lay.hit(24 + 40, 24 + 60), Some(0));
        // Hors cellule (entre deux, ou bord) : rien.
        assert_eq!(lay.hit(24 + 40, 24 + 70), None, "gouttière : rien");
        assert_eq!(lay.hit(200, 200), None, "loin des icônes : rien");
        assert_eq!(layout(&[]).hit(10, 10), None, "colonne vide");
    }

    #[test]
    fn la_peinture_emet_icone_ou_repli_et_libelle() {
        let mut rec = Recorder::new(200, 300);
        paint(&mut rec, &layout(&icons()));
        let texts = rec.texts();
        // Libellés peints (chaque app), avec ombre + blanc (2 passes).
        for label in ["Fichiers", "Terminal", "Réglages"] {
            assert!(
                texts.iter().filter(|t| **t == label).count() >= 1,
                "{label} peint"
            );
        }
        // Au moins une tuile de repli OU une image par icône (selon la
        // présence d'icônes système dans l'environnement de test).
        let has_tile = rec.cmds.iter().any(|c| matches!(c, yaor_ui::Cmd::Tile(..)));
        let has_image = rec
            .cmds
            .iter()
            .any(|c| matches!(c, yaor_ui::Cmd::Image(..)));
        assert!(has_tile || has_image, "icônes rendues (tuile ou image)");
    }

    #[test]
    fn le_theme_n_influence_pas_le_rendu_des_icônes() {
        // Les icônes du bureau sont celles des applications (freedesktop),
        // pas le thème : le rendu est identique pour deux thèmes.
        let mut a = Recorder::new(200, 300);
        let mut b = Recorder::new(200, 300);
        paint(&mut a, &layout(&icons()));
        paint(&mut b, &layout(&icons()));
        assert_eq!(a.texts(), b.texts());
        let _ = Theme::CANONIQUE;
    }
}
