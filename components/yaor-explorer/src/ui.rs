// yaor-explorer — modèle et rendu (PURS, testables sans session).
//
// Géométrie de la planche `classique/06` (arbitrage note bis ADR-033 :
// les planches détaillées font foi) : barre de commandes 44, fil d'Ariane
// 34 (recherche 300 × 26 à droite), volets 240 / 280, barre d'état 28,
// ligne de liste 30. Palier 1 (ADR-034 décision 4) : navigation réelle,
// liste détaillée NOM / MODIFIÉ LE / TAILLE, sélection, tri, recherche,
// aperçu — vues icônes/compacte, onglets, menu contextuel, infobar et
// opérations d'édition suivent dans les paliers suivants (règle YAOR :
// une fonction indisponible est MASQUÉE, jamais simulée — Nouveau,
// couper/coller/renommer/supprimer et Partager n'apparaissent pas encore).

use std::path::{Path, PathBuf};

use yaor_config::Profile;
use yaor_ui::icons::Icon;
use yaor_ui::text::Weight;
use yaor_ui::widgets::{self, TableColumn};
use yaor_ui::{Painter, Rect, Theme};

// --- Géométrie (planche classique/06) -------------------------------------------

pub const CMD_H: i32 = 44;
pub const CRUMB_H: i32 = 34;
pub const NAV_W: i32 = 240;
pub const PREVIEW_W: i32 = 280;
pub const STATUS_H: i32 = 28;
/// Barre d'onglets — planche 06 : « barre d'onglets 40 ».
pub const TAB_H: i32 = 40;
/// Hauteur d'un onglet (planche : 28 centrés dans la barre de 40).
const TAB_ITEM_H: i32 = 28;
/// Ligne de liste — planche : « Ligne de liste 30 ».
pub const ROW_H: i32 = 30;
/// Vue compacte — planche : « lignes 24, densité maximale ».
pub const ROW_COMPACT: i32 = 24;
/// Vue arborescence — planche tiling/06 : « rangée 28 · retrait 14 ».
pub const ROW_TREE: i32 = 28;
/// Retrait par niveau de l'arbre — planche : « retrait 14 ».
pub const TREE_INDENT: i32 = 14;
/// Bornes du parcours de l'arbre (filtre : parcours de sous-arbres
/// entiers) : la peinture reste fluide sur de gros dossiers.
const TREE_MAX_VISITED: usize = 5_000;
/// Vue icônes — planche : « tuiles 96, icône 24, libellé sur deux lignes »,
/// écart 18 (pas 114 × 130).
pub const ICON_TILE_W: i32 = 96;
pub const ICON_TILE_H: i32 = 112;
pub const ICON_GLYPH: i32 = 24;
pub const ICON_GAP: i32 = 18;
pub const ICON_PAD: i32 = 12;
/// Champ de recherche — planche : 300 × 26, à droite du fil d'Ariane.
pub const SEARCH_W: i32 = 300;
pub const SEARCH_H: i32 = 26;

pub const MIN_W: i32 = 720;
pub const MIN_H: i32 = 480;
pub const PREF_W: i32 = 1120;
pub const PREF_H: i32 = 680;

/// Mode de vue — planche 06 : « le même principe sur tous les modes de
/// vue ». La vue change la peinture et la géométrie des rangées, jamais
/// la navigation, le tri, la sélection ni les opérations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    /// Liste détaillée : NOM / MODIFIÉ LE / TAILLE, ligne 30.
    #[default]
    List,
    /// Icônes : grille de tuiles 96 × 112, icône 24, libellé deux lignes.
    Icons,
    /// Compacte : lignes 24, densité maximale (icône + nom + date).
    Compact,
    /// Arborescence — planche `tiling/06` : « Arbre 240 · détail 320 ·
    /// rangée 28 · retrait 14 », « le guide vertical d'un niveau mesure
    /// 1 px et court sur toute la hauteur des enfants », « la
    /// correspondance est surlignée en ambre 600 ». Navigation : →
    /// déplie / descend, ← replie / remonte. Les opérations d'édition
    /// (contextuel, renommer, supprimer, presse-papiers) sont MASQUÉES
    /// dans cette vue au palier 1 (règle YAOR).
    Tree,
}

// --- Modèle ------------------------------------------------------------------------

/// Une entrée du dossier courant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// Epoch secondes (0 = inconnu).
    pub mtime: u64,
}

/// Une rangée de l'arborescence (vue `tiling/06`) : l'entrée, son chemin
/// réel et sa profondeur. `matched` = le nom correspond au filtre (la
/// planche surligne la correspondance en ambre ; les ancêtres d'une
/// correspondance restent visibles pour situer le résultat).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    pub depth: usize,
    pub entry: Entry,
    pub path: PathBuf,
    pub matched: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    #[default]
    Name,
    Date,
    Size,
}

/// Action du menu « Trier ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortAction {
    ByName,
    ByDate,
    BySize,
    Asc,
    Desc,
}

/// Élément du volet de navigation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideItem {
    pub label: String,
    pub path: PathBuf,
    pub icon: Icon,
}

/// Action d'un item de menu contextuel (clic droit sur une rangée).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CtxAction {
    Open,
    Rename,
    Copy,
    Paste,
    Properties,
    Delete,
}

/// Action du presse-papiers : copier (la source reste) ou couper (la
/// source est déplacée au collage).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipAction {
    Copy,
    Cut,
}

/// Presse-papiers (mémoire, par fenêtre) : action + chemins sources. Un
/// seul chemin au palier 3 (sélection simple) ; la liste prépare la
/// sélection multiple.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clipboard {
    pub action: ClipAction,
    pub paths: Vec<PathBuf>,
}

/// Nouveau créé par le bouton « Nouveau » (menu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewKind {
    Folder,
    Document,
}

/// Item de menu (tri, contextuel, nouveau, vue) — cible de clic unifiée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    Sort(SortAction),
    Ctx(CtxAction),
    New(NewKind),
    View(ViewMode),
}

/// Bouton d'un dialogue : Annuler, l'action propre (Valider/Supprimer/
/// Créer) ou Fermer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogAction {
    Cancel,
    Go,
    Close,
}

/// Menu ouvert : tri, contextuel (rangée) ou « Nouveau », positionné au
/// clic (borné à la fenêtre au peinture).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuState {
    pub kind: MenuKind,
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKind {
    Sort,
    Ctx(usize),
    New,
    View,
}

/// Dialogue modal (voile 60 % noir — planche 09) : renommage, création,
/// confirmation de suppression (destructive) ou propriétés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
    Rename {
        target: usize,
        buffer: String,
        cursor: usize,
    },
    New {
        kind: NewKind,
        buffer: String,
        cursor: usize,
    },
    Delete {
        target: usize,
    },
    Properties {
        target: usize,
    },
}

/// Cible de clic (renvoyée par [`Model::hit`], consommée par le câblage).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Row(usize),
    Crumb(usize),
    Side(usize),
    Back,
    Fwd,
    Up,
    Search,
    SortBtn,
    NewBtn,
    ViewBtn,
    CutBtn,
    CopyBtn,
    PasteBtn,
    /// Onglet (bascule) / sa croix (fermeture) / bouton « + » (nouvel
    /// onglet) — barre d'onglets 40.
    Tab(usize),
    TabClose(usize),
    NewTab,
    MenuItem(MenuItem),
    DialogBtn(DialogAction),
    Open,
    None,
}

/// Aperçu de la sélection (volet droit).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub name: String,
    pub kind: &'static str,
    pub elements: Option<u64>,
    pub mtime: String,
    pub size: String,
    pub path: String,
}

/// État d'un onglet (barre d'onglets 40 — planche 06) : le dossier et
/// tout ce qui le caractérise. Les champs à plat du [`Model`] portent
/// l'onglet ACTIF ; `tabs` mémorise les autres (instantané au
/// changement d'onglet — pas de relecture disque au switch).
#[derive(Debug, Clone)]
struct TabSnapshot {
    path: PathBuf,
    history: Vec<PathBuf>,
    hist_pos: usize,
    entries: Vec<Entry>,
    selected: Option<usize>,
    sort: SortKey,
    asc: bool,
    filter: String,
    view: ViewMode,
    tree_expanded: Vec<PathBuf>,
    scroll_top: usize,
    error: Option<String>,
}

/// Géométrie de l'explorateur selon le profil courant : planche
/// `classique/06` par défaut (volets 240 / 280, ligne 30), Finder
/// macOS-like (volet 196, aperçu 252, ligne 28) et Tiling (arbre 240,
/// détail 320, rangée 28) — `tiling/06`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub nav_w: i32,
    pub preview_w: i32,
    pub row_h: i32,
    pub row_compact: i32,
    pub row_tree: i32,
    pub nav_item_h: i32,
    pub nav_radius: i32,
    pub row_radius: i32,
    pub tile_radius: i32,
    /// Classique : barre ambre à gauche de l'item courant (Windows 11).
    pub nav_accent_bar: bool,
}

impl Geometry {
    pub const fn for_profile(profile: Option<Profile>) -> Self {
        match profile {
            Some(Profile::Macos) => Self {
                nav_w: 196,
                preview_w: 252,
                row_h: 28,
                row_compact: 24,
                row_tree: 28,
                nav_item_h: 28,
                nav_radius: 6,
                row_radius: 6,
                tile_radius: 10,
                nav_accent_bar: false,
            },
            Some(Profile::Tiling) => Self {
                nav_w: 240,
                preview_w: 320,
                row_h: 28,
                row_compact: 22,
                row_tree: 28,
                nav_item_h: 26,
                nav_radius: 4,
                row_radius: 2,
                tile_radius: 4,
                nav_accent_bar: true,
            },
            Some(Profile::Classic) | None => Self {
                nav_w: NAV_W,
                preview_w: PREVIEW_W,
                row_h: ROW_H,
                row_compact: ROW_COMPACT,
                row_tree: ROW_TREE,
                nav_item_h: 28,
                nav_radius: 6,
                row_radius: 4,
                tile_radius: 8,
                nav_accent_bar: true,
            },
        }
    }
}

pub struct Model {
    pub theme: Theme,
    pub profile: Option<Profile>,
    geom: Geometry,
    pub path: PathBuf,
    pub entries: Vec<Entry>,
    pub selected: Option<usize>,
    pub sort: SortKey,
    pub asc: bool,
    pub filter: String,
    pub error: Option<String>,
    /// Historique de navigation (pos = chemin courant).
    pub history: Vec<PathBuf>,
    pub hist_pos: usize,
    /// Onglets ouverts (barre d'onglets 40) + index actif. Au moins un.
    /// (privés — `TabSnapshot` est un détail interne ; accès par
    /// [`Model::tab_count`] / [`Model::tab_name`] / [`Model::active_tab`].)
    tabs: Vec<TabSnapshot>,
    active: usize,
    /// Menu ouvert (tri, contextuel, nouveau) — `None` : aucun.
    pub menu: Option<MenuState>,
    /// Dialogue modal ouvert (renommage, création, suppression, propriétés).
    pub dialog: Option<Dialog>,
    /// Message d'état temporaire (résultat d'une opération) — affiché à
    /// la place du compte jusqu'à la navigation suivante.
    pub notice: Option<String>,
    /// Majuscules maintenues (Maj+F10 : menu contextuel clavier).
    pub shift: bool,
    /// Mode de vue (liste / icônes / compacte / arborescence) — bouton
    /// Affichage.
    pub view: ViewMode,
    /// Dossiers dépliés de la vue arborescence (chemins absolus, sous
    /// `path`) — planche tiling/06 ; vidés à la navigation.
    tree_expanded: Vec<PathBuf>,
    /// Presse-papiers (couper/copier → coller) — mémoire, par fenêtre
    /// (partagé entre les onglets : copier d'un onglet, coller dans
    /// l'autre).
    pub clipboard: Option<Clipboard>,
    /// Première entrée visible (défilement par entrées, uniforme aux
    /// trois vues : une « rangée » = une entrée en liste/compacte, une
    /// case de tuile en icônes).
    pub scroll_top: usize,
    hits: Vec<(Rect, Hit)>,
}

impl Model {
    pub fn new(theme: Theme, start: PathBuf) -> Model {
        let mut m = Model {
            theme,
            profile: None,
            geom: Geometry::for_profile(None),
            path: start.clone(),
            entries: Vec::new(),
            selected: None,
            sort: SortKey::Name,
            asc: true,
            filter: String::new(),
            error: None,
            history: vec![start],
            hist_pos: 0,
            tabs: Vec::new(),
            active: 0,
            menu: None,
            dialog: None,
            notice: None,
            shift: false,
            view: ViewMode::default(),
            tree_expanded: Vec::new(),
            clipboard: None,
            scroll_top: 0,
            hits: Vec::new(),
        };
        m.load();
        // Un premier onglet (l'état chargé à plat est son instantané).
        m.tabs.push(m.snapshot_current());
        m
    }

    /// Applique le profil courant (au démarrage et au SIGHUP) : la
    /// géométrie des volets et la hauteur des rangées suivent le profil.
    pub fn set_profile(&mut self, profile: Option<Profile>) {
        self.profile = profile;
        self.geom = Geometry::for_profile(profile);
    }

    /// Disposition de la fenêtre pour ce modèle (profil inclus).
    pub fn layout(&self, w: i32, h: i32) -> Layout {
        layout_with(w, h, &self.geom)
    }

    // --- Onglets (barre d'onglets 40 — planche 06) ----------------------------------

    /// Instantané de l'état à plat (onglet actif).
    fn snapshot_current(&self) -> TabSnapshot {
        TabSnapshot {
            path: self.path.clone(),
            history: self.history.clone(),
            hist_pos: self.hist_pos,
            entries: self.entries.clone(),
            selected: self.selected,
            sort: self.sort,
            asc: self.asc,
            filter: self.filter.clone(),
            view: self.view,
            tree_expanded: self.tree_expanded.clone(),
            scroll_top: self.scroll_top,
            error: self.error.clone(),
        }
    }

    /// Restaure l'état à plat depuis un instantané (changement d'onglet).
    fn restore(&mut self, s: TabSnapshot) {
        self.path = s.path;
        self.history = s.history;
        self.hist_pos = s.hist_pos;
        self.entries = s.entries;
        self.selected = s.selected;
        self.sort = s.sort;
        self.asc = s.asc;
        self.filter = s.filter;
        self.view = s.view;
        self.tree_expanded = s.tree_expanded;
        self.scroll_top = s.scroll_top;
        self.error = s.error;
    }

    /// Bascule sur l'onglet `i` : l'état actif est instantané, la cible
    /// restaurée (aucune relecture disque — l'état est mémorisé).
    pub fn switch_tab(&mut self, i: usize) {
        if i == self.active || i >= self.tabs.len() {
            return;
        }
        self.tabs[self.active] = self.snapshot_current();
        self.active = i;
        let snap = self.tabs[i].clone();
        self.restore(snap);
        self.menu = None;
        self.dialog = None;
    }

    /// Nouvel onglet : l'accueil (l'état actif est instantané d'abord).
    pub fn new_tab(&mut self) {
        self.tabs[self.active] = self.snapshot_current();
        let home = home_dir();
        self.path = home.clone();
        self.history = vec![home];
        self.hist_pos = 0;
        self.selected = None;
        self.filter.clear();
        self.scroll_top = 0;
        self.load();
        self.tabs.push(self.snapshot_current());
        self.active = self.tabs.len() - 1;
        self.menu = None;
        self.dialog = None;
    }

    /// Ferme l'onglet `i` (jamais le dernier). L'onglet actif à plat est
    /// instantané d'abord ; si c'est lui qui ferme, le voisin est restauré.
    pub fn close_tab(&mut self, i: usize) {
        if self.tabs.len() <= 1 || i >= self.tabs.len() {
            return;
        }
        self.tabs[self.active] = self.snapshot_current();
        self.tabs.remove(i);
        if i < self.active {
            self.active -= 1;
        } else if i == self.active {
            self.active = self.active.min(self.tabs.len() - 1);
            let snap = self.tabs[self.active].clone();
            self.restore(snap);
        }
        self.menu = None;
        self.dialog = None;
    }

    /// Nombre d'onglets ouverts.
    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// Nom d'un onglet : le nom du dossier (« Ce PC » à la racine).
    /// L'onglet ACTIF lit le chemin VIVANT (les champs à plat) — son
    /// instantané dans `tabs` n'est resynchronisé qu'au changement
    /// d'onglet ; les autres lisent leur instantané.
    pub fn tab_name(&self, i: usize) -> String {
        let name_of = |p: &Path| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Ce PC".to_string())
        };
        if i == self.active {
            name_of(&self.path)
        } else {
            self.tabs
                .get(i)
                .map(|t| name_of(&t.path))
                .unwrap_or_default()
        }
    }

    /// Relit le dossier courant : entrées triées (dossiers d'abord) puis
    /// filtrées. Erreur lue (permis, disparu) : message + liste vide —
    /// jamais de panique.
    pub fn load(&mut self) {
        self.entries.clear();
        self.selected = None;
        self.scroll_top = 0;
        match std::fs::read_dir(&self.path) {
            Ok(rd) => {
                self.error = None;
                for res in rd.flatten() {
                    let name = res.file_name().to_string_lossy().into_owned();
                    let meta = res.metadata().ok();
                    let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                    let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                    let mtime = meta
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    self.entries.push(Entry {
                        name,
                        is_dir,
                        size,
                        mtime,
                    });
                }
            }
            Err(e) => {
                self.error = Some(e.to_string());
            }
        }
        self.apply_sort_filter();
    }

    /// Tri (dossiers d'abord, puis la clé) + filtre (sous-chaîne du nom,
    /// insensible à la casse).
    fn apply_sort_filter(&mut self) {
        let f = self.filter.to_lowercase();
        if !f.is_empty() {
            self.entries.retain(|e| e.name.to_lowercase().contains(&f));
        }
        sort_entries(&mut self.entries, self.sort, self.asc);
    }

    /// Navigue vers `path` (pousse l'historique, coupe le sens « avant »).
    /// La navigation efface le message d'état temporaire.
    pub fn navigate(&mut self, path: PathBuf) {
        if path == self.path {
            return;
        }
        self.history.truncate(self.hist_pos + 1);
        self.history.push(path.clone());
        self.hist_pos = self.history.len() - 1;
        self.path = path;
        self.menu = None;
        self.dialog = None;
        self.notice = None;
        // L'arbre repart de la nouvelle racine (les déplisements
        // portaient sur l'ancien dossier).
        self.tree_expanded.clear();
        self.load();
    }

    pub fn can_back(&self) -> bool {
        self.hist_pos > 0
    }
    pub fn can_fwd(&self) -> bool {
        self.hist_pos + 1 < self.history.len()
    }

    pub fn back(&mut self) {
        if self.can_back() {
            self.hist_pos -= 1;
            self.path = self.history[self.hist_pos].clone();
            self.menu = None;
            self.dialog = None;
            self.notice = None;
            self.load();
        }
    }

    pub fn fwd(&mut self) {
        if self.can_fwd() {
            self.hist_pos += 1;
            self.path = self.history[self.hist_pos].clone();
            self.menu = None;
            self.dialog = None;
            self.notice = None;
            self.load();
        }
    }

    /// Dossier parent (fil d'Ariane « haut ») — sans effet à la racine.
    pub fn up(&mut self) {
        if let Some(parent) = self.path.parent() {
            if parent != self.path {
                self.navigate(parent.to_path_buf());
            }
        }
    }

    // --- Arborescence (vue tiling/06) ------------------------------------------

    /// Rangées de la vue arborescence (racine = dossier courant).
    pub fn tree_rows(&self) -> Vec<TreeRow> {
        let mut visited = 0usize;
        tree_walk(
            &self.path,
            0,
            &self.filter.to_lowercase(),
            false,
            &self.tree_expanded,
            self.sort,
            self.asc,
            &mut visited,
        )
    }

    /// Nombre de rangées de la vue courante (entrées à plat, ou rangées
    /// d'arbre — la sélection, le défilement et le clics comptent des
    /// rangées).
    fn row_count(&self) -> usize {
        if self.view == ViewMode::Tree {
            self.tree_rows().len()
        } else {
            self.entries.len()
        }
    }

    /// La ligne sélectionnée : (entrée, chemin réel). Dans l'arbre, la
    /// rangée vient du parcours ; ailleurs, de la liste à plat.
    pub fn selected_row(&self) -> Option<(Entry, PathBuf)> {
        let i = self.selected?;
        if self.view == ViewMode::Tree {
            self.tree_rows()
                .into_iter()
                .nth(i)
                .map(|r| (r.entry, r.path))
        } else {
            let e = self.entries.get(i)?;
            Some((e.clone(), self.path.join(&e.name)))
        }
    }

    /// Garde la sélection dans la fenêtre visible (même ajustement que
    /// [`Model::move_sel`] — les touches de l'arbre en ont besoin aussi,
    /// revue 16/12/2026 MEDIUM-6 : → sur la dernière rangée visible
    /// semblait « ne rien faire »).
    fn keep_visible(&mut self, visible: usize) {
        if let Some(i) = self.selected {
            if i < self.scroll_top {
                self.scroll_top = i;
            }
            if visible > 0 && i >= self.scroll_top + visible {
                self.scroll_top = i + 1 - visible;
            }
        }
    }

    /// → (arbre) : déplie le dossier sélectionné, sinon descend à sa
    /// première enfant. Hors arbre : no-op.
    pub fn tree_right(&mut self, visible: usize) {
        if self.view != ViewMode::Tree {
            return;
        }
        let Some(i) = self.selected else { return };
        let rows = self.tree_rows();
        let Some(row) = rows.get(i) else { return };
        if !row.entry.is_dir {
            return;
        }
        if self.tree_expanded.contains(&row.path) {
            // Déplié : descendre à la première enfant.
            if rows.get(i + 1).is_some_and(|c| c.depth > row.depth) {
                self.selected = Some(i + 1);
                self.keep_visible(visible);
            }
        } else {
            self.tree_expanded.push(row.path.clone());
        }
    }

    /// ← (arbre) : replie le dossier sélectionné, sinon remonte à son
    /// ancêtre direct. Hors arbre : no-op.
    pub fn tree_left(&mut self, visible: usize) {
        if self.view != ViewMode::Tree {
            return;
        }
        let Some(i) = self.selected else { return };
        let rows = self.tree_rows();
        let Some(row) = rows.get(i) else { return };
        if row.entry.is_dir && self.tree_expanded.contains(&row.path) {
            self.tree_expanded.retain(|p| p != &row.path);
            return;
        }
        // Remonter : la rangée précédente de profondeur moindre.
        for j in (0..i).rev() {
            if let Some(prev) = rows.get(j) {
                if prev.depth < row.depth {
                    self.selected = Some(j);
                    self.keep_visible(visible);
                    return;
                }
            }
        }
    }

    /// Ouvre la sélection : un dossier navigue ; les fichiers restent
    /// inertes (palier 1 — l'ouverture externe suit avec le menu
    /// contextuel).
    pub fn open_selected(&mut self) {
        if let Some((e, path)) = self.selected_row() {
            if e.is_dir {
                self.navigate(path);
            }
        }
    }

    pub fn select(&mut self, i: Option<usize>) {
        self.selected = i.filter(|&i| i < self.row_count());
    }

    /// Déplace la sélection au clavier (±1 entrée) ; garde l'entrée dans
    /// la fenêtre visible `[scroll_top, scroll_top + visible)`. Uniforme
    /// aux trois vues (le défilement compte des entrées).
    pub fn move_sel(&mut self, delta: i32, visible: usize) {
        let count = self.row_count();
        if count == 0 {
            self.selected = None;
            return;
        }
        let n = count as i32;
        // Sans sélection : vers le bas → avant la première, vers le haut
        // → après la dernière.
        let cur = match self.selected {
            Some(i) => i as i32,
            None => {
                if delta > 0 {
                    -1
                } else {
                    n
                }
            }
        };
        let next = (cur + delta).clamp(0, n - 1);
        self.selected = Some(next as usize);
        // (parenthèses : `as usize <` serait lu comme des arguments
        // génériques — particularité d'analyse du Rust.)
        if (next as usize) < self.scroll_top {
            self.scroll_top = next as usize;
        }
        if visible > 0 && (next as usize) >= self.scroll_top + visible {
            self.scroll_top = next as usize + 1 - visible;
        }
    }

    /// Change le mode de vue : le défilement repart de zéro (la géométrie
    /// des rangées change), le menu se ferme. La sélection est effacée :
    /// un index de rangée d'une vue ne désigne pas la même entrée dans
    /// l'autre (revue 16/12/2026 LOW-8 — incohérence avec les siblings
    /// spotlight/palette qui remettent la sélection à zéro).
    pub fn set_view(&mut self, v: ViewMode) {
        if self.view != v {
            self.view = v;
            self.scroll_top = 0;
            self.selected = None;
            self.menu = None;
        }
    }

    /// Saisie au clavier : les caractères imputés filtrent (comportement
    /// Finder — taper lance la recherche). La sélection est effacée (la
    /// liste filtrée n'est plus la même).
    pub fn type_char(&mut self, c: char) {
        self.filter.push(c);
        self.menu = None;
        self.selected = None;
        self.apply_sort_filter();
        self.scroll_top = 0;
    }

    /// Retour arrière : efface un caractère du filtre, sinon remonte d'un
    /// dossier.
    pub fn backspace(&mut self) {
        if !self.filter.is_empty() {
            self.filter.pop();
            self.selected = None;
            self.apply_sort_filter();
            self.scroll_top = 0;
        } else {
            self.up();
        }
    }

    pub fn clear_filter(&mut self) {
        if !self.filter.is_empty() {
            self.filter.clear();
            self.selected = None;
            self.apply_sort_filter();
            self.scroll_top = 0;
        }
    }

    pub fn apply_sort(&mut self, action: SortAction) {
        match action {
            SortAction::ByName => self.sort = SortKey::Name,
            SortAction::ByDate => self.sort = SortKey::Date,
            SortAction::BySize => self.sort = SortKey::Size,
            SortAction::Asc => self.asc = true,
            SortAction::Desc => self.asc = false,
        }
        self.apply_sort_filter();
        self.scroll_top = 0;
    }

    /// Défile de `entries` entrées (borné à `[0, max_scroll]`).
    pub fn scroll_by(&mut self, entries: i32, visible: usize) {
        let max = self.max_scroll(visible);
        self.scroll_top = (self.scroll_top as i32 + entries).clamp(0, max) as usize;
    }

    pub fn max_scroll(&self, visible: usize) -> i32 {
        let count = self.row_count();
        if visible == 0 || count <= visible {
            0
        } else {
            (count - visible) as i32
        }
    }

    /// Entrées visibles à la taille (w, h) courante — le câblage la passe
    /// à [`Model::move_sel`] / [`Model::scroll_by`]. Dépend du mode de
    /// vue : lignes (liste/compacte) ou cases de tuiles (icônes).
    pub fn visible_count(&self, w: i32, h: i32) -> usize {
        self.visible_count_l(self.layout(w, h).list)
    }

    /// Entrées visibles pour un rect de liste donné (peinture).
    fn visible_count_l(&self, list: Rect) -> usize {
        match self.view {
            ViewMode::List => {
                ((list.h - widgets::TABLE_HEADER_H) / self.geom.row_h).max(0) as usize
            }
            ViewMode::Compact => (list.h / self.geom.row_compact).max(0) as usize,
            ViewMode::Tree => (list.h / self.geom.row_tree).max(0) as usize,
            ViewMode::Icons => {
                let cols = self.icon_cols_l(list.w);
                let rows =
                    ((list.h - 2 * ICON_PAD + ICON_GAP) / (ICON_TILE_H + ICON_GAP)).max(0) as usize;
                rows * cols
            }
        }
    }

    /// Colonne de la grille d'icônes pour une largeur de liste donnée.
    fn icon_cols_l(&self, list_w: i32) -> usize {
        ((list_w - 2 * ICON_PAD + ICON_GAP) / (ICON_TILE_W + ICON_GAP)).max(1) as usize
    }

    /// Entrées par cran de molette (une rangée : une entrée en
    /// liste/compacte, une ligne de tuiles en icônes).
    pub fn scroll_step(&self, w: i32) -> i32 {
        match self.view {
            ViewMode::Icons => self.icon_cols_l(self.layout(w, 0).list.w) as i32,
            _ => 1,
        }
    }

    /// Segments du fil d'Ariane : « Ce PC » puis chaque composant.
    pub fn crumbs(&self) -> Vec<(String, PathBuf)> {
        crumb_segments(&self.path)
    }

    pub fn side_items(&self) -> Vec<SideItem> {
        side_items_for(&home_dir())
    }

    /// Titre de la fenêtre : nom du dossier courant.
    pub fn title(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Ce PC".to_string())
    }

    /// Barre d'état : « 12 éléments · 1 sélection » — un message
    /// d'opération temporaire (`notice`) le remplace jusqu'à la
    /// navigation suivante.
    pub fn status_text(&self) -> String {
        if let Some(n) = &self.notice {
            return n.clone();
        }
        let n = self.entries.len();
        let mut s = fmt_count(n as u64, "élément", "éléments");
        if let Some(i) = self.selected {
            if i < n {
                s += &format!(" · {}", fmt_count(1, "sélection", "sélections"));
            }
        }
        s
    }

    // --- Menus (palier 2) ---------------------------------------------------------

    /// Ouvre un menu en (x, y) — la peinture le borne à la fenêtre. Un
    /// dialogue ouvert est écarté (jamais les deux).
    pub fn open_menu(&mut self, kind: MenuKind, x: i32, y: i32) {
        self.dialog = None;
        self.menu = Some(MenuState { kind, x, y });
    }

    /// Menu contextuel au point CLIQUÉ (clic droit, planche 06) : la
    /// rangée sous le curseur est sélectionnée, puis le menu s'ouvre ;
    /// hors rangée, aucun menu.
    pub fn context_menu_at(&mut self, x: i32, y: i32) {
        // Arbre : les opérations portent sur les `entries` à plat — dans
        // cette vue les rangées sont d'autres chemins : pas de menu
        // (règle YAOR : masqué, jamais simulé).
        if self.view == ViewMode::Tree {
            self.menu = None;
            return;
        }
        match self.hit(0, x, y) {
            Hit::Row(i) => {
                self.select(Some(i));
                self.menu = Some(MenuState {
                    kind: MenuKind::Ctx(i),
                    x,
                    y,
                });
            }
            _ => self.menu = None,
        }
    }

    /// Menu contextuel au CLAVIER (Maj+F10) : au centre de l'élément
    /// sélectionné, quelle que soit la vue.
    pub fn context_menu_selected(&mut self, w: i32, h: i32) {
        // Arbre : pas de menu contextuel (voir context_menu_at).
        if self.view == ViewMode::Tree {
            return;
        }
        let Some(i) = self.selected else { return };
        let l = self.layout(w, h);
        let slot = i.saturating_sub(self.scroll_top);
        let (x, y) = match self.view {
            ViewMode::List => (
                l.list.x + 40,
                l.list.y
                    + widgets::TABLE_HEADER_H
                    + slot as i32 * self.geom.row_h
                    + self.geom.row_h / 2,
            ),
            ViewMode::Compact => (
                l.list.x + 40,
                l.list.y + slot as i32 * self.geom.row_compact + self.geom.row_compact / 2,
            ),
            // Inatteignable (garde plus haut) — la forme reste exhaustive.
            ViewMode::Tree => (
                l.list.x + 40,
                l.list.y + slot as i32 * self.geom.row_tree + self.geom.row_tree / 2,
            ),
            ViewMode::Icons => {
                let cols = self.icon_cols_l(l.list.w);
                (
                    l.list.x
                        + ICON_PAD
                        + (slot % cols) as i32 * (ICON_TILE_W + ICON_GAP)
                        + ICON_TILE_W / 2,
                    l.list.y
                        + ICON_PAD
                        + (slot / cols) as i32 * (ICON_TILE_H + ICON_GAP)
                        + ICON_TILE_H / 2,
                )
            }
        };
        self.open_menu(MenuKind::Ctx(i), x, y);
    }

    // --- Dialogues (palier 2) ------------------------------------------------------

    pub fn open_rename(&mut self) {
        // Arbre : opérations masquées (voir context_menu_at).
        if self.view == ViewMode::Tree {
            return;
        }
        if let Some(i) = self.selected {
            if let Some(e) = self.entries.get(i) {
                self.menu = None;
                self.dialog = Some(Dialog::Rename {
                    target: i,
                    buffer: e.name.clone(),
                    cursor: e.name.len(),
                });
            }
        }
    }

    pub fn open_delete(&mut self) {
        if self.view == ViewMode::Tree {
            return;
        }
        if let Some(i) = self.selected {
            self.menu = None;
            self.dialog = Some(Dialog::Delete { target: i });
        }
    }

    pub fn open_properties(&mut self) {
        if self.view == ViewMode::Tree {
            return;
        }
        if let Some(i) = self.selected {
            self.menu = None;
            self.dialog = Some(Dialog::Properties { target: i });
        }
    }

    pub fn open_new(&mut self, kind: NewKind) {
        self.menu = None;
        self.dialog = Some(Dialog::New {
            kind,
            buffer: String::new(),
            cursor: 0,
        });
    }

    /// Saisie dans le champ du dialogue : insertion au curseur.
    pub fn dlg_insert(&mut self, c: char) {
        if let Some(d) = self.dialog.as_mut() {
            let (buffer, cursor) = match d {
                Dialog::Rename { buffer, cursor, .. } | Dialog::New { buffer, cursor, .. } => {
                    (buffer, cursor)
                }
                _ => return,
            };
            buffer.insert(*cursor, c);
            *cursor += c.len_utf8();
        }
    }

    /// Retour arrière : efface le caractère avant le curseur.
    pub fn dlg_backspace(&mut self) {
        if let Some(d) = self.dialog.as_mut() {
            let (buffer, cursor) = match d {
                Dialog::Rename { buffer, cursor, .. } | Dialog::New { buffer, cursor, .. } => {
                    (buffer, cursor)
                }
                _ => return,
            };
            if *cursor > 0 {
                let mut prev = *cursor - 1;
                while prev > 0 && !buffer.is_char_boundary(prev) {
                    prev -= 1;
                }
                buffer.remove(prev);
                *cursor = prev;
            }
        }
    }

    pub fn dlg_left(&mut self) {
        if let Some(d) = self.dialog.as_mut() {
            let (buffer, cursor) = match d {
                Dialog::Rename { buffer, cursor, .. } | Dialog::New { buffer, cursor, .. } => {
                    (buffer, cursor)
                }
                _ => return,
            };
            if *cursor > 0 {
                let mut prev = *cursor - 1;
                while prev > 0 && !buffer.is_char_boundary(prev) {
                    prev -= 1;
                }
                *cursor = prev;
            }
        }
    }

    pub fn dlg_right(&mut self) {
        if let Some(d) = self.dialog.as_mut() {
            let (buffer, cursor) = match d {
                Dialog::Rename { buffer, cursor, .. } | Dialog::New { buffer, cursor, .. } => {
                    (buffer, cursor)
                }
                _ => return,
            };
            if *cursor < buffer.len() {
                let mut next = (*cursor + 1).min(buffer.len());
                while next < buffer.len() && !buffer.is_char_boundary(next) {
                    next += 1;
                }
                *cursor = next;
            }
        }
    }

    /// Annuler / Fermer : clôt sans agir.
    pub fn dlg_cancel(&mut self) {
        self.dialog = None;
    }

    /// Le bouton action du dialogue (Renommer / Créer / Supprimer).
    pub fn dlg_go(&mut self) {
        match self.dialog.take() {
            Some(Dialog::Rename { target, buffer, .. }) => self.do_rename(target, &buffer),
            Some(Dialog::New { kind, buffer, .. }) => self.do_new(kind, &buffer),
            Some(Dialog::Delete { target }) => self.do_delete(target),
            _ => {}
        }
    }

    /// Entrée : agit pour Renommer/Créer ; ANNULE pour Supprimer
    /// (destructif — l'entrée ne supprime jamais, seul le bouton
    /// « Supprimer » le fait) et clôt Propriétés.
    pub fn dlg_validate(&mut self) {
        match &self.dialog {
            Some(Dialog::Delete { .. }) | Some(Dialog::Properties { .. }) => self.dialog = None,
            _ => self.dlg_go(),
        }
    }

    // --- Opérations de fichiers (palier 2) ------------------------------------------

    /// Nom de fichier accepté : non vide, pas « . »/« .. », sans
    /// séparateur ni NUL.
    fn valid_name(name: &str) -> bool {
        !name.is_empty()
            && name != "."
            && name != ".."
            && !name.contains('/')
            && !name.contains('\0')
    }

    fn do_rename(&mut self, target: usize, new_name: &str) {
        let name = new_name.trim();
        if !Self::valid_name(name) {
            self.notice = Some("Nom invalide".to_string());
            return;
        }
        let Some(e) = self.entries.get(target) else {
            return;
        };
        if name == e.name.as_str() {
            return; // renommage sans changement : rien à faire
        }
        let old = self.path.join(&e.name);
        let new = self.path.join(name);
        match std::fs::rename(&old, &new) {
            Ok(()) => {
                self.notice = Some(format!("Renommé en « {name} »"));
                self.load();
            }
            Err(err) => self.notice = Some(format!("Échec du renommage : {err}")),
        }
    }

    fn do_delete(&mut self, target: usize) {
        let Some(e) = self.entries.get(target) else {
            return;
        };
        let p = self.path.join(&e.name);
        let name = e.name.clone();
        let r = if e.is_dir {
            std::fs::remove_dir_all(&p)
        } else {
            std::fs::remove_file(&p)
        };
        match r {
            Ok(()) => {
                self.notice = Some(format!("Supprimé « {name} »"));
                self.load();
            }
            Err(err) => self.notice = Some(format!("Échec de la suppression : {err}")),
        }
    }

    fn do_new(&mut self, kind: NewKind, name: &str) {
        let name = name.trim();
        if !Self::valid_name(name) {
            self.notice = Some("Nom invalide".to_string());
            return;
        }
        let p = self.path.join(name);
        if p.exists() {
            self.notice = Some("Un élément porte déjà ce nom".to_string());
            return;
        }
        let r = match kind {
            NewKind::Folder => std::fs::create_dir(&p),
            NewKind::Document => std::fs::File::create(&p).map(|_| ()),
        };
        match r {
            Ok(()) => {
                self.notice = Some(format!("Créé « {name} »"));
                self.load();
                // La création est sélectionnée (retour visuel immédiat).
                if let Some(i) = self.entries.iter().position(|e| e.name == name) {
                    self.selected = Some(i);
                }
            }
            Err(err) => self.notice = Some(format!("Échec de la création : {err}")),
        }
    }

    // --- Presse-papiers (palier 3) ---------------------------------------------------

    /// Le presse-papiers contient-il quelque chose à coller ?
    pub fn has_clipboard(&self) -> bool {
        self.clipboard
            .as_ref()
            .map(|c| !c.paths.is_empty())
            .unwrap_or(false)
    }

    /// Copier la sélection (la source reste en place). Arbre : masqué
    /// (les rangées ne sont pas les `entries` — voir context_menu_at).
    pub fn clip_copy(&mut self) {
        if self.view == ViewMode::Tree {
            return;
        }
        if let Some(i) = self.selected {
            if let Some(e) = self.entries.get(i) {
                let path = self.path.join(&e.name);
                let name = e.name.clone();
                self.clipboard = Some(Clipboard {
                    action: ClipAction::Copy,
                    paths: vec![path],
                });
                self.notice = Some(format!("Copié « {name} »"));
            }
        }
    }

    /// Couper la sélection (la source est déplacée au collage).
    pub fn clip_cut(&mut self) {
        if self.view == ViewMode::Tree {
            return;
        }
        if let Some(i) = self.selected {
            if let Some(e) = self.entries.get(i) {
                let path = self.path.join(&e.name);
                let name = e.name.clone();
                self.clipboard = Some(Clipboard {
                    action: ClipAction::Cut,
                    paths: vec![path],
                });
                self.notice = Some(format!("Coupé « {name} »"));
            }
        }
    }

    /// Coller dans le dossier courant : copie (récursive) ou déplacement
    /// des sources. Collision de nom : ignorée (comptée). Le « couper »
    /// vide le presse-papiers une fois collé ; le « copier » persiste.
    pub fn clip_paste(&mut self) {
        let Some(clip) = self.clipboard.clone() else {
            return;
        };
        let mut done = 0usize;
        let mut skipped = 0usize;
        for src in &clip.paths {
            let Some(name) = src.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            let dst = self.path.join(&name);
            if dst.exists() {
                skipped += 1;
                continue;
            }
            let r = match clip.action {
                ClipAction::Copy => copy_path(src, &dst),
                ClipAction::Cut => move_path(src, &dst),
            };
            match r {
                Ok(()) => done += 1,
                Err(_) => skipped += 1,
            }
        }
        if clip.action == ClipAction::Cut {
            self.clipboard = None;
        }
        self.notice = Some(match (done, skipped) {
            (0, e) => format!("Collage échoué ({e} en conflit)"),
            (d, 0) => format!("Collé {}", fmt_count(d as u64, "élément", "éléments")),
            (d, e) => format!(
                "Collé {} · {e} ignoré(s)",
                fmt_count(d as u64, "élément", "éléments")
            ),
        });
        self.load();
    }

    /// Aperçu de la sélection (None : aucune sélection) — la rangée
    /// vient de l'arbre en vue arborescence, de la liste à plat ailleurs.
    pub fn preview(&self) -> Option<Preview> {
        let (e, path) = self.selected_row()?;
        Some(Preview {
            name: e.name.clone(),
            kind: type_of(&e),
            elements: e.is_dir.then(|| {
                std::fs::read_dir(&path)
                    .map(|rd| rd.count() as u64)
                    .unwrap_or(0)
            }),
            mtime: fmt_datetime(e.mtime),
            size: fmt_size(e.size, e.is_dir),
            path: path.display().to_string(),
        })
    }

    /// Test de clic : le menu (superposé) d'abord, puis les zones.
    pub fn hit(&self, _w: i32, x: i32, y: i32) -> Hit {
        for (r, h) in self.hits.iter().rev() {
            if x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h {
                return *h;
            }
        }
        Hit::None
    }

    // --- rendu ---------------------------------------------------------------------

    pub fn draw(&mut self, canvas: &mut [u8], w: i32, h: i32) {
        self.paint(&mut yaor_ui::CpuPainter::new(canvas, w, h));
    }

    /// Peint toute la fenêtre et mémorise les zones de clic
    /// (`self.hits`, lues par [`Model::hit`]).
    pub fn paint(&mut self, p: &mut dyn Painter) {
        let (w, h) = p.size();
        let th = &self.theme;
        let l = self.layout(w, h);
        let mut hits: Vec<(Rect, Hit)> = Vec::new();

        // Corps de fenêtre (surface) ; contenu de liste (surface contenu).
        p.fill_rect(Rect { x: 0, y: 0, w, h }, th.surface);
        p.fill_rect(l.list, th.surface_content);

        // Barres (onglets, commandes, fil d'Ariane, état) : filets de
        // séparation — chacun sous sa barre (positions via la layout).
        p.fill_rect(
            Rect {
                x: 0,
                y: l.tab_bar.y + l.tab_bar.h - 1,
                w,
                h: 1,
            },
            widgets::hairline(0x14),
        );
        p.fill_rect(
            Rect {
                x: 0,
                y: l.cmd.y + l.cmd.h - 1,
                w,
                h: 1,
            },
            widgets::hairline(0x14),
        );
        p.fill_rect(
            Rect {
                x: 0,
                y: l.crumb.y + l.crumb.h - 1,
                w,
                h: 1,
            },
            widgets::hairline(0x14),
        );
        p.fill_rect(
            Rect {
                x: 0,
                y: h - STATUS_H,
                w,
                h: STATUS_H,
            },
            th.surface,
        );
        p.fill_rect(
            Rect {
                x: 0,
                y: h - STATUS_H,
                w,
                h: 1,
            },
            widgets::hairline(0x14),
        );

        // Volets (navigation, aperçu) : surfaces élevées + filets.
        p.fill_rect(l.nav, th.surface_elevated);
        p.fill_rect(
            Rect {
                x: l.nav.w - 1,
                y: l.nav.y,
                w: 1,
                h: l.nav.h,
            },
            widgets::hairline(0x0A),
        );
        p.fill_rect(l.preview, th.surface_elevated);
        p.fill_rect(
            Rect {
                x: l.preview.x - 1,
                y: l.preview.y,
                w: 1,
                h: l.preview.h,
            },
            widgets::hairline(0x0A),
        );

        self.paint_tab_bar(p, &l, &mut hits);
        self.paint_command_bar(p, &l, &mut hits);
        self.paint_crumbs(p, &l, &mut hits);
        self.paint_nav(p, &l, &mut hits);
        self.paint_list(p, &l, &mut hits);
        self.paint_preview(p, &l, &mut hits);
        self.paint_status(p, &l);
        // Menus puis dialogue (superposés, au-dessus de tout).
        if self.menu.is_some() {
            self.paint_menu(p, w, h, &mut hits);
        }
        if self.dialog.is_some() {
            self.paint_dialog(p, w, h, &mut hits);
        }

        // Zones de clic : remplacées après peinture complète (le stock
        // n'est lu que par `hit`, hors peinture).
        self.hits = hits;
    }

    /// Barre d'onglets (40 px — planche 06) : un onglet par dossier
    /// ouvert (icône + nom tronqué + croix), l'actif teinté ambre, puis
    /// le bouton « + » (nouvel onglet). Les onglets qui débordent ne sont
    /// pas peints (cas rare — quelques onglets maximum).
    fn paint_tab_bar(&self, p: &mut dyn Painter, l: &Layout, hits: &mut Vec<(Rect, Hit)>) {
        let th = &self.theme;
        let ty = l.tab_bar.y + (TAB_H - TAB_ITEM_H) / 2;
        let mut x = 12;
        const MAX_NAME_W: i32 = 120;
        for i in 0..self.tabs.len() {
            let name = self.tab_name(i);
            let shown = yaor_ui::fit_text(p, &name, MAX_NAME_W, 12, Weight::Regular);
            let name_w = p.text_width(&shown, 12, Weight::Regular);
            let tw = 10 + 12 + 6 + name_w + 6 + 13 + 8;
            if x + tw > l.tab_bar.w - 44 {
                break;
            }
            let active = i == self.active;
            let tab = Rect {
                x,
                y: ty,
                w: tw,
                h: TAB_ITEM_H,
            };
            if active {
                p.fill_rrect(tab, 6, widgets::tint(th.accent, 0x14));
            }
            p.icon(
                Icon::Folder,
                x + 10,
                ty + (TAB_ITEM_H - 12) / 2,
                12,
                if active { th.accent } else { th.text_gray },
            );
            p.text(
                &shown,
                x + 28,
                ty + (TAB_ITEM_H - 14) / 2,
                12,
                Weight::Regular,
                if active { th.text_fg } else { th.text_gray },
            );
            // Croix de fermeture (zone de clic prioritaire sur l'onglet).
            let close = Rect {
                x: x + tw - 21,
                y: ty + (TAB_ITEM_H - 13) / 2,
                w: 13,
                h: 13,
            };
            p.icon(Icon::Close, close.x, close.y, 13, th.text_muted);
            hits.push((tab, Hit::Tab(i)));
            hits.push((close, Hit::TabClose(i)));
            x += tw + 6;
        }
        // Bouton « nouvel onglet ».
        let nb = Rect {
            x: x + 4,
            y: ty,
            w: 24,
            h: TAB_ITEM_H,
        };
        p.icon(
            Icon::Plus,
            nb.x + (nb.w - 13) / 2,
            nb.y + (nb.h - 13) / 2,
            13,
            th.text_gray,
        );
        hits.push((nb, Hit::NewTab));
    }

    fn paint_command_bar(&self, p: &mut dyn Painter, l: &Layout, hits: &mut Vec<(Rect, Hit)>) {
        let th = &self.theme;
        // « Nouveau » (palier 2 : menu Nouveau dossier / Nouveau document).
        // Couper / copier / coller (presse-papiers) et Affichage (vues) :
        // palier 3 — masqués tant qu'ils n'existent pas.
        widgets::button(
            p,
            th,
            widgets::ButtonKind::Secondary,
            widgets::ButtonState::Rest,
            "+ Nouveau",
            l.new_btn.x,
            l.new_btn.y,
        );
        hits.push((l.new_btn, Hit::NewBtn));
        // Couper / Copier / Coller : boutons icônes, grisés selon la
        // sélection (couper/copier) et le presse-papiers (coller).
        // Arborescence : couper/copier grisés (opérations hors vue —
        // aucun clic) ; coller reste (cible = dossier courant).
        let tree = self.view == ViewMode::Tree;
        let has_sel = self.selected.is_some() && !tree;
        let has_clip = self.has_clipboard();
        for (rect, icon, enabled, hit) in [
            (l.cut_btn, Icon::Cut, has_sel, Hit::CutBtn),
            (l.copy_btn, Icon::Copy, has_sel, Hit::CopyBtn),
            (l.paste_btn, Icon::Paste, has_clip, Hit::PasteBtn),
        ] {
            let col = if enabled { th.text_fg } else { th.text_muted };
            p.icon(
                icon,
                rect.x + (rect.w - 17) / 2,
                rect.y + (rect.h - 17) / 2,
                17,
                col,
            );
            if enabled {
                hits.push((rect, hit));
            }
        }
        // « Affichage » (modes de vue) à droite, « Trier » à sa gauche.
        p.icon(
            Icon::Grid,
            l.view_btn.x,
            l.view_btn.y + (l.view_btn.h - 13) / 2,
            13,
            th.text_gray,
        );
        p.text(
            "Affichage",
            l.view_btn.x + 17,
            l.view_btn.y + (l.view_btn.h - 14) / 2,
            12,
            Weight::Regular,
            th.text_fg,
        );
        hits.push((l.view_btn, Hit::ViewBtn));
        p.icon(
            Icon::ArrowUpDown,
            l.sort_btn.x,
            l.sort_btn.y + (l.sort_btn.h - 13) / 2,
            13,
            th.text_gray,
        );
        p.text(
            "Trier",
            l.sort_btn.x + 17,
            l.sort_btn.y + (l.sort_btn.h - 14) / 2,
            12,
            Weight::Regular,
            th.text_fg,
        );
        hits.push((l.sort_btn, Hit::SortBtn));
    }

    fn paint_crumbs(&self, p: &mut dyn Painter, l: &Layout, hits: &mut Vec<(Rect, Hit)>) {
        let th = &self.theme;
        // Navigation : précédent / suivant / parent.
        for (rect, icon, hit, enabled) in [
            (l.back, Icon::ArrowLeft, Hit::Back, self.can_back()),
            (l.fwd, Icon::ArrowRight, Hit::Fwd, self.can_fwd()),
            (
                l.up,
                Icon::ArrowUp,
                Hit::Up,
                self.path.parent().is_some_and(|q| q != &self.path),
            ),
        ] {
            let col = if enabled { th.text_fg } else { th.text_muted };
            p.icon(
                icon,
                rect.x + (rect.w - 13) / 2,
                rect.y + (rect.h - 13) / 2,
                13,
                col,
            );
            if enabled {
                hits.push((rect, hit));
            }
        }
        // Segments : « Ce PC › … › dossier », chevrons entre segments ;
        // le dernier segment qui ne tient plus est tronqué, puis on s'arrête.
        let crumbs = self.crumbs();
        let mut x = l.up.x + l.up.w + 12;
        let limit = l.search.x - 12;
        for (i, (label, _)) in crumbs.iter().enumerate() {
            if i > 0 {
                if x + 14 >= limit {
                    break;
                }
                p.icon(
                    Icon::ChevronRight,
                    x,
                    l.crumb.y + (CRUMB_H - 10) / 2,
                    10,
                    th.text_muted,
                );
                x += 14;
            }
            if x >= limit {
                break;
            }
            let is_last = i + 1 == crumbs.len();
            let weight = if is_last {
                Weight::Bold
            } else {
                Weight::Regular
            };
            let col = if is_last { th.text_fg } else { th.text_gray };
            let mut tx = x;
            if i == 0 {
                p.icon(
                    Icon::Window,
                    tx,
                    l.crumb.y + (CRUMB_H - 12) / 2,
                    12,
                    th.text_gray,
                );
                tx += 16;
            }
            let shown = yaor_ui::fit_text(p, label, (limit - tx).max(1), 12, weight);
            let tw = p.text_width(&shown, 12, weight);
            p.text(&shown, tx, l.crumb.y + (CRUMB_H - 14) / 2, 12, weight, col);
            let r = Rect {
                x: if i == 0 { x } else { x - 4 },
                y: l.crumb.y,
                w: tw + if i == 0 { 20 } else { 8 },
                h: CRUMB_H,
            };
            hits.push((r, Hit::Crumb(i)));
            x = tx + tw + 4;
        }
        // Champ de recherche (300 × 26, à droite).
        let active = !self.filter.is_empty();
        p.fill_rrect(l.search, 6, th.surface_content);
        p.stroke_rrect(
            l.search,
            6,
            1,
            if active {
                th.accent
            } else {
                widgets::hairline(0x14)
            },
        );
        p.icon(
            Icon::Search,
            l.search.x + 8,
            l.search.y + (SEARCH_H - 14) / 2,
            14,
            th.text_muted,
        );
        let tx = l.search.x + 28;
        if active {
            let t = yaor_ui::fit_text(
                p,
                &self.filter,
                (l.search.w - 36).max(1),
                12,
                Weight::Regular,
            );
            p.text(
                &t,
                tx,
                l.search.y + (SEARCH_H - 14) / 2,
                12,
                Weight::Regular,
                th.text_fg,
            );
        } else {
            p.text(
                "Rechercher",
                tx,
                l.search.y + (SEARCH_H - 14) / 2,
                12,
                Weight::Regular,
                th.text_muted,
            );
        }
        hits.push((l.search, Hit::Search));
    }

    fn paint_nav(&self, p: &mut dyn Painter, l: &Layout, hits: &mut Vec<(Rect, Hit)>) {
        let th = &self.theme;
        let items = self.side_items();
        let item_h = self.geom.nav_item_h;
        let mut y = l.nav.y + 10;
        // Sections : ACCÈS RAPIDE (dossiers existants) puis CE PC — une
        // étiquette par groupe, au premier élément de chacun.
        let mut last_group: Option<bool> = None;
        for (i, item) in items.iter().enumerate() {
            let quick = item.path != Path::new("/");
            if last_group != Some(quick) {
                let label = if quick { "ACCÈS RAPIDE" } else { "CE PC" };
                p.text(label, l.nav.x + 12, y, 10, Weight::Bold, th.text_muted);
                y += 24;
                last_group = Some(quick);
            }
            let current = self.path == item.path;
            let r = Rect {
                x: l.nav.x + 6,
                y,
                w: l.nav.w - 12,
                h: item_h,
            };
            if current {
                p.fill_rrect(r, self.geom.nav_radius, widgets::tint(th.accent, 0x1A));
                if self.geom.nav_accent_bar {
                    let bar = Rect {
                        x: r.x,
                        y: y + 5,
                        w: 2,
                        h: item_h - 10,
                    };
                    p.fill_rrect(bar, 1, th.accent);
                }
            }
            p.icon(
                item.icon,
                r.x + 8,
                y + (item_h - 14) / 2,
                14,
                if current { th.accent } else { th.text_gray },
            );
            let t = yaor_ui::fit_text(p, &item.label, (r.w - 36).max(1), 12, Weight::Regular);
            p.text(
                &t,
                r.x + 28,
                y + (item_h - 14) / 2,
                12,
                Weight::Regular,
                th.text_fg,
            );
            hits.push((r, Hit::Side(i)));
            y += item_h + 2;
        }
    }

    /// Zone de la liste selon le mode de vue (palier 3 : « le même
    /// principe sur tous les modes de vue »).
    fn paint_list(&self, p: &mut dyn Painter, l: &Layout, hits: &mut Vec<(Rect, Hit)>) {
        match self.view {
            ViewMode::List => self.paint_view_list(p, l, hits),
            ViewMode::Icons => self.paint_view_icons(p, l, hits),
            ViewMode::Compact => self.paint_view_compact(p, l, hits),
            ViewMode::Tree => self.paint_view_tree(p, l, hits),
        }
    }

    /// État vide / erreur (commun aux vues) : `true` si peint (la vue
    /// s'arrête ici).
    fn paint_empty_state(&self, p: &mut dyn Painter, l: &Layout) -> bool {
        let th = &self.theme;
        let top = match self.view {
            ViewMode::List => l.list.y + widgets::TABLE_HEADER_H + 12,
            _ => l.list.y + 12,
        };
        if let Some(err) = &self.error {
            let t = yaor_ui::fit_text(p, err, (l.list.w - 24).max(1), 11, Weight::Regular);
            p.text(&t, l.list.x + 12, top, 11, Weight::Regular, th.text_muted);
            return true;
        }
        // Arbre : c'est l'arbre filtré qui juge (les `entries` à plat
        // sont filtrées à plat — pas la rangée de l'arbre).
        let empty = if self.view == ViewMode::Tree {
            self.tree_rows().is_empty()
        } else {
            self.entries.is_empty()
        };
        if empty {
            let msg = if self.filter.is_empty() {
                "Dossier vide"
            } else {
                "Aucun résultat"
            };
            p.text(msg, l.list.x + 12, top, 11, Weight::Regular, th.text_muted);
            return true;
        }
        false
    }

    /// Piste de défilement minimaliste (indicative) — `track` : zone de
    /// la liste sous l'en-tête éventuel.
    fn paint_scroll_thumb(&self, p: &mut dyn Painter, track: Rect, visible: usize) {
        let max = self.max_scroll(visible);
        let count = self.row_count();
        if max <= 0 || count == 0 {
            return;
        }
        let th = &self.theme;
        let thumb_h = ((visible as f64 / count as f64) * track.h as f64).max(24.0) as i32;
        let thumb_y =
            track.y + (self.scroll_top as f64 / max as f64 * (track.h - thumb_h) as f64) as i32;
        p.fill_rect(
            Rect {
                x: track.x + track.w - 5,
                y: thumb_y,
                w: 3,
                h: thumb_h,
            },
            widgets::tint(th.text_muted, 0x40),
        );
    }

    /// Vue liste détaillée : en-tête triable NOM / MODIFIÉ LE / TAILLE,
    /// ligne 30 (icône, nom, date, taille tabulaire), filet 1 px.
    fn paint_view_list(&self, p: &mut dyn Painter, l: &Layout, hits: &mut Vec<(Rect, Hit)>) {
        let th = &self.theme;
        let cols = list_columns(l.list.w);
        widgets::table_header(
            p,
            th,
            l.list.x,
            l.list.y,
            l.list.w,
            &cols,
            Some(widgets::TableSort {
                column: match self.sort {
                    SortKey::Name => 0,
                    SortKey::Date => 1,
                    SortKey::Size => 2,
                },
                ascending: self.asc,
            }),
        );
        if self.paint_empty_state(p, l) {
            return;
        }
        let row_h = self.geom.row_h;
        let vis = self.visible_count_l(l.list);
        let rows_y = l.list.y + widgets::TABLE_HEADER_H;
        let xs = widgets::table_col_x(l.list.x, &cols);
        for (i, e) in self
            .entries
            .iter()
            .enumerate()
            .skip(self.scroll_top)
            .take(vis)
        {
            let y = rows_y + (i - self.scroll_top) as i32 * row_h;
            let selected = self.selected == Some(i);
            if selected {
                p.fill_rrect(
                    Rect {
                        x: l.list.x,
                        y,
                        w: l.list.w,
                        h: row_h,
                    },
                    self.geom.row_radius,
                    widgets::tint(th.accent, 0x1A),
                );
                p.fill_rect(
                    Rect {
                        x: l.list.x,
                        y: y + 4,
                        w: 2,
                        h: row_h - 8,
                    },
                    th.accent,
                );
            }
            p.icon(
                if e.is_dir {
                    Icon::Folder
                } else {
                    Icon::Document
                },
                xs[0] + 10,
                y + (row_h - 14) / 2,
                14,
                if e.is_dir { th.accent } else { th.text_gray },
            );
            let name = yaor_ui::fit_text(p, &e.name, (cols[0].w - 34).max(1), 12, Weight::Regular);
            p.text(
                &name,
                xs[0] + 30,
                y + (row_h - 14) / 2,
                12,
                Weight::Regular,
                th.text_fg,
            );
            let date = fmt_datetime(e.mtime);
            p.text(
                &date,
                xs[1] + 10,
                y + (row_h - 14) / 2,
                12,
                Weight::Regular,
                th.text_gray,
            );
            let size = fmt_size(e.size, e.is_dir);
            let sw = widgets::tabular_width(p, &size, 12, Weight::Regular);
            widgets::draw_tabular(
                p,
                &size,
                xs[2] + cols[2].w - 10 - sw,
                y + (row_h - 14) / 2,
                12,
                Weight::Regular,
                th.text_gray,
            );
            p.fill_rect(
                Rect {
                    x: l.list.x + 10,
                    y: y + row_h - 1,
                    w: l.list.w - 20,
                    h: 1,
                },
                widgets::hairline(0x0A),
            );
            hits.push((
                Rect {
                    x: l.list.x,
                    y,
                    w: l.list.w,
                    h: row_h,
                },
                Hit::Row(i),
            ));
        }
        self.paint_scroll_thumb(
            p,
            Rect {
                x: l.list.x,
                y: rows_y,
                w: l.list.w,
                h: (l.list.h - widgets::TABLE_HEADER_H).max(0),
            },
            vis,
        );
    }

    /// Vue icônes : grille de tuiles 96 × 112 (icône 24, libellé deux
    /// lignes centré), écart 18 ; sélection = tuile teintée.
    fn paint_view_icons(&self, p: &mut dyn Painter, l: &Layout, hits: &mut Vec<(Rect, Hit)>) {
        let th = &self.theme;
        if self.paint_empty_state(p, l) {
            return;
        }
        let cols = self.icon_cols_l(l.list.w);
        let vis = self.visible_count_l(l.list);
        let pitch_x = ICON_TILE_W + ICON_GAP;
        let pitch_y = ICON_TILE_H + ICON_GAP;
        for (i, e) in self
            .entries
            .iter()
            .enumerate()
            .skip(self.scroll_top)
            .take(vis)
        {
            let slot = i - self.scroll_top;
            let cx = l.list.x + ICON_PAD + (slot % cols) as i32 * pitch_x;
            let cy = l.list.y + ICON_PAD + (slot / cols) as i32 * pitch_y;
            let tile = Rect {
                x: cx,
                y: cy,
                w: ICON_TILE_W,
                h: ICON_TILE_H,
            };
            if self.selected == Some(i) {
                p.fill_rrect(tile, self.geom.tile_radius, widgets::tint(th.accent, 0x1A));
            }
            p.icon(
                if e.is_dir {
                    Icon::Folder
                } else {
                    Icon::Document
                },
                cx + (ICON_TILE_W - ICON_GLYPH) / 2,
                cy + 14,
                ICON_GLYPH,
                if e.is_dir { th.accent } else { th.text_gray },
            );
            // Libellé sur deux lignes, centré (planche 06).
            let lines = yaor_ui::wrap_text(p, &e.name, ICON_TILE_W - 8, 10, Weight::Regular, 2);
            let mut ly = cy + 14 + ICON_GLYPH + 8;
            for line in &lines {
                let lw = p.text_width(line, 10, Weight::Regular);
                p.text(
                    line,
                    cx + (ICON_TILE_W - lw).max(0) / 2,
                    ly,
                    10,
                    Weight::Regular,
                    th.text_fg,
                );
                ly += 13;
            }
            hits.push((tile, Hit::Row(i)));
        }
        self.paint_scroll_thumb(p, l.list, vis);
    }

    /// Vue compacte : lignes 24, densité maximale (icône + nom + date),
    /// sans filet ni colonne de taille.
    fn paint_view_compact(&self, p: &mut dyn Painter, l: &Layout, hits: &mut Vec<(Rect, Hit)>) {
        let th = &self.theme;
        if self.paint_empty_state(p, l) {
            return;
        }
        let row_compact = self.geom.row_compact;
        let vis = self.visible_count_l(l.list);
        for (i, e) in self
            .entries
            .iter()
            .enumerate()
            .skip(self.scroll_top)
            .take(vis)
        {
            let y = l.list.y + (i - self.scroll_top) as i32 * row_compact;
            if self.selected == Some(i) {
                p.fill_rrect(
                    Rect {
                        x: l.list.x,
                        y,
                        w: l.list.w,
                        h: row_compact,
                    },
                    self.geom.row_radius,
                    widgets::tint(th.accent, 0x1A),
                );
            }
            p.icon(
                if e.is_dir {
                    Icon::Folder
                } else {
                    Icon::Document
                },
                l.list.x + 8,
                y + (row_compact - 14) / 2,
                14,
                if e.is_dir { th.accent } else { th.text_gray },
            );
            let date = fmt_datetime(e.mtime);
            let dw = p.text_width(&date, 10, Weight::Regular);
            let name =
                yaor_ui::fit_text(p, &e.name, (l.list.w - 40 - dw).max(1), 12, Weight::Regular);
            p.text(
                &name,
                l.list.x + 28,
                y + (row_compact - 14) / 2,
                12,
                Weight::Regular,
                th.text_fg,
            );
            p.text(
                &date,
                l.list.x + l.list.w - 10 - dw,
                y + (row_compact - 12) / 2,
                10,
                Weight::Regular,
                th.text_muted,
            );
            hits.push((
                Rect {
                    x: l.list.x,
                    y,
                    w: l.list.w,
                    h: row_compact,
                },
                Hit::Row(i),
            ));
        }
        self.paint_scroll_thumb(p, l.list, vis);
    }

    /// Vue arborescence — planche `tiling/06` : « rangée 28 · retrait
    /// 14 », « le guide vertical d'un niveau mesure 1 px et court sur
    /// toute la hauteur des enfants », « la correspondance est
    /// surlignée en ambre ». Chevron déplié/replié sur les dossiers.
    fn paint_view_tree(&self, p: &mut dyn Painter, l: &Layout, hits: &mut Vec<(Rect, Hit)>) {
        let th = &self.theme;
        if self.paint_empty_state(p, l) {
            return;
        }
        let rows = self.tree_rows();
        let row_tree = self.geom.row_tree;
        let vis = self.visible_count_l(l.list);
        for (i, r) in rows.iter().enumerate().skip(self.scroll_top).take(vis) {
            let y = l.list.y + (i - self.scroll_top) as i32 * row_tree;
            if self.selected == Some(i) {
                p.fill_rect(
                    Rect {
                        x: l.list.x,
                        y,
                        w: l.list.w,
                        h: row_tree,
                    },
                    widgets::tint(th.accent, 0x1A),
                );
                p.fill_rect(
                    Rect {
                        x: l.list.x,
                        y: y + 3,
                        w: 2,
                        h: row_tree - 6,
                    },
                    th.accent,
                );
            }
            let indent = l.list.x + 8 + r.depth as i32 * TREE_INDENT;
            // Guides verticaux des niveaux parents (1 px, segment de la
            // rangée — continus entre rangées voisines).
            for d in 0..r.depth {
                p.fill_rect(
                    Rect {
                        x: l.list.x + 8 + d as i32 * TREE_INDENT + 5,
                        y,
                        w: 1,
                        h: row_tree,
                    },
                    widgets::hairline(0x14),
                );
            }
            // Chevron (dossier déplié/replié) puis icône dossier/fichier.
            let expanded = r.entry.is_dir && self.tree_expanded.contains(&r.path);
            let chev = if r.entry.is_dir {
                Some(if expanded {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                })
            } else {
                None
            };
            if let Some(ic) = chev {
                p.icon(ic, indent, y + (row_tree - 10) / 2, 10, th.text_muted);
            }
            p.icon(
                if r.entry.is_dir {
                    Icon::Folder
                } else {
                    Icon::Document
                },
                indent + 14,
                y + (row_tree - 14) / 2,
                14,
                if r.entry.is_dir {
                    th.accent
                } else {
                    th.text_gray
                },
            );
            // Correspondance du filtre : ambre (planche « surlignée en
            // ambre 600 » — le nom passe en accent).
            let name_col = if r.matched { th.accent } else { th.text_fg };
            let tw = (l.list.w - (indent - l.list.x) - 40).max(1);
            let name = yaor_ui::fit_text(
                p,
                &r.entry.name,
                tw,
                12,
                if r.matched {
                    Weight::Bold
                } else {
                    Weight::Regular
                },
            );
            p.text(
                &name,
                indent + 34,
                y + (row_tree - 14) / 2,
                12,
                if r.matched {
                    Weight::Bold
                } else {
                    Weight::Regular
                },
                name_col,
            );
            hits.push((
                Rect {
                    x: l.list.x,
                    y,
                    w: l.list.w,
                    h: row_tree,
                },
                Hit::Row(i),
            ));
        }
        self.paint_scroll_thumb(p, l.list, vis);
    }

    fn paint_preview(&self, p: &mut dyn Painter, l: &Layout, hits: &mut Vec<(Rect, Hit)>) {
        let th = &self.theme;
        match self.preview() {
            None => {
                let t = "Aucun élément sélectionné";
                p.text(
                    t,
                    l.preview.x + 16,
                    l.preview.y + 16,
                    11,
                    Weight::Regular,
                    th.text_muted,
                );
            }
            Some(pv) => {
                let x = l.preview.x + 20;
                let name =
                    yaor_ui::fit_text(p, &pv.name, (l.preview.w - 40).max(1), 14, Weight::Bold);
                p.text(&name, x, l.preview.y + 16, 14, Weight::Bold, th.text_fg);
                let mut y = l.preview.y + 44;
                p.fill_rect(
                    Rect {
                        x,
                        y,
                        w: l.preview.w - 40,
                        h: 1,
                    },
                    widgets::hairline(0x0A),
                );
                y += 14;
                for (label, value) in [
                    ("Type", pv.kind.to_string()),
                    (
                        "Éléments",
                        pv.elements
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| "—".into()),
                    ),
                    ("Modifié", pv.mtime.clone()),
                    ("Taille", pv.size.clone()),
                ] {
                    p.text(label, x, y, 12, Weight::Regular, th.text_gray);
                    let v = yaor_ui::fit_text(
                        p,
                        &value,
                        (l.preview.w - 160).max(1),
                        12,
                        Weight::Regular,
                    );
                    p.text(&v, x + 100, y, 12, Weight::Regular, th.text_fg);
                    y += 22;
                }
                y += 8;
                p.text("Chemin", x, y, 12, Weight::Regular, th.text_gray);
                y += 18;
                let path =
                    yaor_ui::fit_text(p, &pv.path, (l.preview.w - 40).max(1), 10, Weight::Regular);
                p.text(&path, x, y, 10, Weight::Regular, th.text_muted);
                // Bouton « Ouvrir » (dossiers uniquement — les fichiers
                // restent inertes au palier 1). Source de vérité : la
                // RANGÉE sélectionnée (arbre ou liste à plat) — l'index
                // à plat en vue arborescence désignait une autre entrée
                // (revue 16/12/2026 HIGH-4).
                if self.selected_row().is_some_and(|(e, _)| e.is_dir) {
                    let bw = widgets::button_width("Ouvrir");
                    let r = Rect {
                        x: l.preview.x + 20,
                        y: l.preview.y + l.preview.h - 56,
                        w: bw,
                        h: widgets::BUTTON_H,
                    };
                    widgets::button(
                        p,
                        th,
                        widgets::ButtonKind::Secondary,
                        widgets::ButtonState::Rest,
                        "Ouvrir",
                        r.x,
                        r.y,
                    );
                    hits.push((r, Hit::Open));
                }
            }
        }
    }

    fn paint_status(&self, p: &mut dyn Painter, l: &Layout) {
        let th = &self.theme;
        let t = self.status_text();
        p.text(
            &t,
            l.status.x + 12,
            l.status.y + 8,
            11,
            Weight::Regular,
            th.text_gray,
        );
    }

    /// Menu unifié : tri (bouton Trier), contextuel (clic droit sur une
    /// rangée — planche 06), nouveau (bouton Nouveau). Position bornée à
    /// la fenêtre ; les lignes mémorisent leurs zones de clic.
    fn paint_menu(&self, p: &mut dyn Painter, w: i32, h: i32, hits: &mut Vec<(Rect, Hit)>) {
        let th = &self.theme;
        let ms = self.menu.as_ref().expect("menu ouvert");
        let (entries, actions, mw): (Vec<widgets::MenuEntry>, Vec<MenuItem>, i32) = match ms.kind {
            MenuKind::Sort => (
                vec![
                    widgets::MenuEntry::Row(widgets::MenuRow {
                        label: "Nom",
                        shortcut: "",
                        checked: self.sort == SortKey::Name,
                    }),
                    widgets::MenuEntry::Row(widgets::MenuRow {
                        label: "Modifié le",
                        shortcut: "",
                        checked: self.sort == SortKey::Date,
                    }),
                    widgets::MenuEntry::Row(widgets::MenuRow {
                        label: "Taille",
                        shortcut: "",
                        checked: self.sort == SortKey::Size,
                    }),
                    widgets::MenuEntry::Sep,
                    widgets::MenuEntry::Row(widgets::MenuRow {
                        label: "Croissant",
                        shortcut: "",
                        checked: self.asc,
                    }),
                    widgets::MenuEntry::Row(widgets::MenuRow {
                        label: "Décroissant",
                        shortcut: "",
                        checked: !self.asc,
                    }),
                ],
                vec![
                    MenuItem::Sort(SortAction::ByName),
                    MenuItem::Sort(SortAction::ByDate),
                    MenuItem::Sort(SortAction::BySize),
                    MenuItem::Sort(SortAction::Asc),
                    MenuItem::Sort(SortAction::Desc),
                ],
                180,
            ),
            MenuKind::Ctx(row) => {
                // Planche 06 : Ouvrir / Copier / Coller / Propriétés /
                // Supprimer (+ Renommer…). « Modifier » (pas de rôle
                // éditeur) et « Partager » (pas de backend) : masqués tant
                // qu'ils n'existent pas. « Coller » : seulement si le
                // presse-papiers a de la substance.
                let is_dir = self.entries.get(row).map(|e| e.is_dir).unwrap_or(false);
                let mut entries = Vec::new();
                let mut actions = Vec::new();
                if is_dir {
                    entries.push(widgets::MenuEntry::Row(widgets::MenuRow {
                        label: "Ouvrir",
                        shortcut: "",
                        checked: false,
                    }));
                    actions.push(MenuItem::Ctx(CtxAction::Open));
                }
                entries.push(widgets::MenuEntry::Row(widgets::MenuRow {
                    label: "Renommer…",
                    shortcut: "",
                    checked: false,
                }));
                actions.push(MenuItem::Ctx(CtxAction::Rename));
                entries.push(widgets::MenuEntry::Row(widgets::MenuRow {
                    label: "Copier",
                    shortcut: "",
                    checked: false,
                }));
                actions.push(MenuItem::Ctx(CtxAction::Copy));
                if self.has_clipboard() {
                    entries.push(widgets::MenuEntry::Row(widgets::MenuRow {
                        label: "Coller",
                        shortcut: "",
                        checked: false,
                    }));
                    actions.push(MenuItem::Ctx(CtxAction::Paste));
                }
                entries.push(widgets::MenuEntry::Row(widgets::MenuRow {
                    label: "Propriétés…",
                    shortcut: "",
                    checked: false,
                }));
                actions.push(MenuItem::Ctx(CtxAction::Properties));
                entries.push(widgets::MenuEntry::Row(widgets::MenuRow {
                    label: "Supprimer…",
                    shortcut: "",
                    checked: false,
                }));
                actions.push(MenuItem::Ctx(CtxAction::Delete));
                (entries, actions, 170)
            }
            MenuKind::New => (
                vec![
                    widgets::MenuEntry::Row(widgets::MenuRow {
                        label: "Nouveau dossier",
                        shortcut: "",
                        checked: false,
                    }),
                    widgets::MenuEntry::Row(widgets::MenuRow {
                        label: "Nouveau document",
                        shortcut: "",
                        checked: false,
                    }),
                ],
                vec![
                    MenuItem::New(NewKind::Folder),
                    MenuItem::New(NewKind::Document),
                ],
                190,
            ),
            MenuKind::View => (
                vec![
                    widgets::MenuEntry::Row(widgets::MenuRow {
                        label: "Liste détaillée",
                        shortcut: "",
                        checked: self.view == ViewMode::List,
                    }),
                    widgets::MenuEntry::Row(widgets::MenuRow {
                        label: "Icônes",
                        shortcut: "",
                        checked: self.view == ViewMode::Icons,
                    }),
                    widgets::MenuEntry::Row(widgets::MenuRow {
                        label: "Compacte",
                        shortcut: "",
                        checked: self.view == ViewMode::Compact,
                    }),
                    widgets::MenuEntry::Row(widgets::MenuRow {
                        label: "Arborescence",
                        shortcut: "",
                        checked: self.view == ViewMode::Tree,
                    }),
                ],
                vec![
                    MenuItem::View(ViewMode::List),
                    MenuItem::View(ViewMode::Icons),
                    MenuItem::View(ViewMode::Compact),
                    MenuItem::View(ViewMode::Tree),
                ],
                180,
            ),
        };
        let seps = entries
            .iter()
            .filter(|e| matches!(e, widgets::MenuEntry::Sep))
            .count();
        let rows = entries.len() - seps;
        let mh = 2 * widgets::MENU_PAD + rows as i32 * widgets::MENU_ITEM_H + seps as i32 * 9;
        let x = ms.x.clamp(8, (w - mw - 8).max(8));
        let y = ms.y.clamp(8, (h - mh - 8).max(8));
        widgets::menu(p, th, x, y, mw, &entries, None);
        // Zones de clic des lignes (miroir de la mise en page du menu).
        // L'index d'action n'avance QUE sur les Rangées : le zip
        // positionnel faisait consommer une action au séparateur du
        // menu Trier (« Croissant » appliquait Décroissant, « Décroissant »
        // était mort — revue 16/12/2026 HIGH-3, préexistant fb68eb8).
        let mut iy = y + widgets::MENU_PAD;
        let mut ai = 0;
        for e in entries.iter() {
            match e {
                widgets::MenuEntry::Sep => iy += 9,
                widgets::MenuEntry::Row(_) => {
                    if let Some(a) = actions.get(ai) {
                        hits.push((
                            Rect {
                                x: x + widgets::MENU_PAD,
                                y: iy,
                                w: mw - 2 * widgets::MENU_PAD,
                                h: widgets::MENU_ITEM_H,
                            },
                            Hit::MenuItem(*a),
                        ));
                    }
                    ai += 1;
                    iy += widgets::MENU_ITEM_H;
                }
            }
        }
    }

    /// Dialogue modal (planche 09) : voile 60 % noir, carte (primitive du
    /// socle), champ + curseur (renommage/création), corps (suppression/
    /// propriétés), boutons — annuler à gauche, action à droite, 8 px
    /// d'écart, marge `DIALOG_PAD`.
    fn paint_dialog(&self, p: &mut dyn Painter, w: i32, h: i32, hits: &mut Vec<(Rect, Hit)>) {
        let th = &self.theme;
        let dlg = self.dialog.as_ref().expect("dialogue ouvert");
        // Voile (planche 09 : « 60 % noir »).
        p.fill_rect(Rect { x: 0, y: 0, w, h }, widgets::tint(0x00_00_00, 0x99));

        let (dw, dh, title, buttons): (
            i32,
            i32,
            &str,
            Vec<(&str, widgets::ButtonKind, DialogAction)>,
        ) = match dlg {
            Dialog::Rename { .. } => (
                380,
                170,
                "Renommer",
                vec![
                    (
                        "Annuler",
                        widgets::ButtonKind::Secondary,
                        DialogAction::Cancel,
                    ),
                    ("Renommer", widgets::ButtonKind::Primary, DialogAction::Go),
                ],
            ),
            Dialog::New { kind, .. } => (
                380,
                170,
                if matches!(kind, NewKind::Folder) {
                    "Nouveau dossier"
                } else {
                    "Nouveau document"
                },
                vec![
                    (
                        "Annuler",
                        widgets::ButtonKind::Secondary,
                        DialogAction::Cancel,
                    ),
                    ("Créer", widgets::ButtonKind::Primary, DialogAction::Go),
                ],
            ),
            Dialog::Delete { .. } => (
                380,
                180,
                "Supprimer ?",
                vec![
                    (
                        "Annuler",
                        widgets::ButtonKind::Secondary,
                        DialogAction::Cancel,
                    ),
                    ("Supprimer", widgets::ButtonKind::Danger, DialogAction::Go),
                ],
            ),
            Dialog::Properties { .. } => (
                420,
                280,
                "Propriétés",
                vec![("Fermer", widgets::ButtonKind::Primary, DialogAction::Close)],
            ),
        };
        let x = ((w - dw) / 2).max(8);
        let y = ((h - dh) / 2).max(8);
        let content = widgets::dialog(p, th, x, y, dw, dh, title);

        match dlg {
            Dialog::Rename { buffer, cursor, .. } | Dialog::New { buffer, cursor, .. } => {
                // Champ focalisé + curseur (1 px ambre à la position).
                widgets::field(
                    p,
                    th,
                    content.x,
                    content.y,
                    content.w,
                    buffer,
                    buffer.is_empty(),
                    true,
                    None,
                );
                let cx = content.x
                    + 11
                    + p.text_width(&buffer[..(*cursor).min(buffer.len())], 12, Weight::Regular);
                p.fill_rect(
                    Rect {
                        x: cx,
                        y: content.y + 8,
                        w: 1,
                        h: widgets::FIELD_H - 16,
                    },
                    th.accent,
                );
            }
            Dialog::Delete { target } => {
                // « Cette action est définitive. « X » sera perdu. » (planche 09).
                let name = self
                    .entries
                    .get(*target)
                    .map(|e| e.name.as_str())
                    .unwrap_or("?");
                let body = format!("Cette action est définitive. « {name} » sera perdu.");
                let lines = yaor_ui::wrap_text(p, &body, content.w, 12, Weight::Regular, 3);
                let mut by = content.y;
                for line in &lines {
                    p.text(line, content.x, by, 12, Weight::Regular, th.text_gray);
                    by += 18;
                }
            }
            Dialog::Properties { target } => {
                if let Some(e) = self.entries.get(*target) {
                    let path = if self.path == Path::new("/") {
                        format!("/{}", e.name)
                    } else {
                        format!("{}/{}", self.path.display(), e.name)
                    };
                    let elements = e.is_dir.then(|| {
                        std::fs::read_dir(self.path.join(&e.name))
                            .map(|rd| rd.count())
                            .unwrap_or(0)
                    });
                    let mut y0 = content.y;
                    for (label, value) in [
                        ("Nom", e.name.clone()),
                        ("Type", type_of(e).to_string()),
                        ("Taille", fmt_size(e.size, e.is_dir)),
                        ("Modifié", fmt_datetime(e.mtime)),
                        (
                            "Éléments",
                            elements
                                .map(|n| n.to_string())
                                .unwrap_or_else(|| "—".into()),
                        ),
                    ] {
                        p.text(label, content.x, y0, 12, Weight::Regular, th.text_gray);
                        let v = yaor_ui::fit_text(
                            p,
                            &value,
                            (content.w - 120).max(1),
                            12,
                            Weight::Regular,
                        );
                        p.text(&v, content.x + 110, y0, 12, Weight::Regular, th.text_fg);
                        y0 += 22;
                    }
                    y0 += 6;
                    p.text("Chemin", content.x, y0, 12, Weight::Regular, th.text_gray);
                    y0 += 18;
                    let shown = yaor_ui::fit_text(p, &path, content.w.max(1), 10, Weight::Regular);
                    p.text(&shown, content.x, y0, 10, Weight::Regular, th.text_muted);
                }
            }
        }

        // Boutons : annuler à gauche, action à droite (itération à
        // l'envers depuis le bord droit), 8 px d'écart.
        let mut bx = x + dw - widgets::DIALOG_PAD;
        for (label, kind, action) in buttons.iter().rev() {
            let bw = widgets::button_width(label);
            bx -= bw;
            let r = Rect {
                x: bx,
                y: y + dh - widgets::DIALOG_PAD - widgets::BUTTON_H,
                w: bw,
                h: widgets::BUTTON_H,
            };
            widgets::button(p, th, *kind, widgets::ButtonState::Rest, label, r.x, r.y);
            hits.push((r, Hit::DialogBtn(*action)));
            bx -= 8;
        }
    }
}

// --- Géométrie ---------------------------------------------------------------------

pub struct Layout {
    /// Barre d'onglets (haut, 40 px — planche 06).
    pub tab_bar: Rect,
    /// Barre de commandes (sous les onglets, 44 px).
    pub cmd: Rect,
    pub crumb: Rect,
    pub back: Rect,
    pub fwd: Rect,
    pub up: Rect,
    pub search: Rect,
    /// Bouton « Nouveau » (barre de commandes, à gauche — planche 06).
    pub new_btn: Rect,
    /// Boutons icônes « Couper / Copier / Coller » (planche 06, après
    /// Nouveau) — grisés selon la sélection et le presse-papiers.
    pub cut_btn: Rect,
    pub copy_btn: Rect,
    pub paste_btn: Rect,
    pub sort_btn: Rect,
    /// Bouton « Affichage » (modes de vue — planche 06, à droite de Trier).
    pub view_btn: Rect,
    pub nav: Rect,
    pub list: Rect,
    pub preview: Rect,
    pub status: Rect,
}

pub fn layout(w: i32, h: i32) -> Layout {
    layout_with(w, h, &Geometry::for_profile(None))
}

pub fn layout_with(w: i32, h: i32, geom: &Geometry) -> Layout {
    let tab_bar = Rect {
        x: 0,
        y: 0,
        w,
        h: TAB_H,
    };
    let cmd = Rect {
        x: 0,
        y: TAB_H,
        w,
        h: CMD_H,
    };
    let crumb = Rect {
        x: 0,
        y: TAB_H + CMD_H,
        w,
        h: CRUMB_H,
    };
    let body_y = TAB_H + CMD_H + CRUMB_H;
    let body_h = (h - body_y - STATUS_H).max(0);
    let nav_w = geom.nav_w.min(w);
    let nav = Rect {
        x: 0,
        y: body_y,
        w: nav_w,
        h: body_h,
    };
    let preview_x = (w - geom.preview_w).max(nav_w);
    let list = Rect {
        x: nav_w,
        y: body_y,
        w: (preview_x - nav_w).max(0),
        h: body_h,
    };
    let preview = Rect {
        x: preview_x,
        y: body_y,
        w: (w - preview_x).max(0),
        h: body_h,
    };
    let status = Rect {
        x: 0,
        y: h - STATUS_H,
        w,
        h: STATUS_H,
    };
    let back = Rect {
        x: 12,
        y: crumb.y + (CRUMB_H - 20) / 2,
        w: 20,
        h: 20,
    };
    let fwd = Rect {
        x: 36,
        y: crumb.y + (CRUMB_H - 20) / 2,
        w: 20,
        h: 20,
    };
    let up = Rect {
        x: 60,
        y: crumb.y + (CRUMB_H - 20) / 2,
        w: 20,
        h: 20,
    };
    let search = Rect {
        x: w - SEARCH_W - 12,
        y: crumb.y + (CRUMB_H - SEARCH_H) / 2,
        w: SEARCH_W,
        h: SEARCH_H,
    };
    // « Nouveau » à gauche (planche 06 : 96 × 30 à (12,7)) ; la primitive
    // du socle porte sa hauteur (34) centrée dans la barre de 44.
    let new_btn = Rect {
        x: 12,
        y: cmd.y + (CMD_H - widgets::BUTTON_H) / 2,
        w: 96,
        h: widgets::BUTTON_H,
    };
    // Couper / Copier / Coller : boutons icônes 28 × 28 après Nouveau.
    let cb_y = cmd.y + (CMD_H - 28) / 2;
    let mut cb_x = new_btn.x + new_btn.w + 10;
    let cut_btn = Rect {
        x: cb_x,
        y: cb_y,
        w: 28,
        h: 28,
    };
    cb_x += 28 + 6;
    let copy_btn = Rect {
        x: cb_x,
        y: cb_y,
        w: 28,
        h: 28,
    };
    cb_x += 28 + 6;
    let paste_btn = Rect {
        x: cb_x,
        y: cb_y,
        w: 28,
        h: 28,
    };
    // « Affichage » à droite (planche 06), « Trier » à sa gauche.
    let view_btn = Rect {
        x: w - 12 - 90,
        y: cmd.y + (CMD_H - 30) / 2,
        w: 90,
        h: 30,
    };
    let sort_btn = Rect {
        x: view_btn.x - 8 - 80,
        y: cmd.y + (CMD_H - 30) / 2,
        w: 80,
        h: 30,
    };
    Layout {
        tab_bar,
        cmd,
        crumb,
        back,
        fwd,
        up,
        search,
        new_btn,
        cut_btn,
        copy_btn,
        paste_btn,
        sort_btn,
        view_btn,
        nav,
        list,
        preview,
        status,
    }
}

/// Colonnes de la liste : NOM (flexible), MODIFIÉ LE, TAILLE.
pub fn list_columns(list_w: i32) -> Vec<TableColumn<'static>> {
    // Colonnes bornées à la largeur du volet liste : sur une fenêtre
    // étroite (min 720 px), les colonnes ne débordent pas sur le
    // panneau d'aperçu.
    let (date, size) = if list_w < 360 {
        (84, 56)
    } else if list_w < 520 {
        (112, 68)
    } else {
        (150, 90)
    };
    let name = (list_w - date - size).max(80);
    vec![
        TableColumn {
            label: "NOM",
            w: name,
            numeric: false,
        },
        TableColumn {
            label: "MODIFIÉ LE",
            w: date,
            numeric: false,
        },
        TableColumn {
            label: "TAILLE",
            w: size,
            numeric: true,
        },
    ]
}

// --- Formatage pur (testé) -----------------------------------------------------------

/// « — » (dossier), « 9 Ko », « 712 Mo », « 1,2 Go » — unités décimales
/// françaises (planche : « 4 Ko », « 712 Mo », « 1,2 Go »).
pub fn fmt_size(bytes: u64, is_dir: bool) -> String {
    if is_dir {
        return "—".to_string();
    }
    const MO: u64 = 1_000_000;
    const GO: u64 = 1_000_000_000;
    if bytes < 1_000 {
        format!("{bytes} o")
    } else if bytes < MO {
        format!("{} Ko", bytes / 1_000)
    } else if bytes < GO {
        let mo = bytes as f64 / MO as f64;
        if mo >= 100.0 {
            format!("{} Mo", mo as u64)
        } else {
            format!("{},{} Mo", (mo as u64), ((mo * 10.0) as u64 % 10))
        }
    } else {
        let go = bytes as f64 / GO as f64;
        format!("{},{} Go", (go as u64), ((go * 10.0) as u64 % 10))
    }
}

/// (année, mois, jour) depuis le 1er janvier 1970 — algorithme civil de
/// Hinnant (entier, sans dépendance).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// « 14/12/2026 11:02 » — epoch 0 : « 01/01/1970 00:00 » ; 0 = inconnu.
pub fn fmt_datetime(epoch: u64) -> String {
    if epoch == 0 {
        return "—".to_string();
    }
    let (y, m, d) = civil_from_days((epoch / 86400) as i64);
    let secs = epoch % 86400;
    format!(
        "{:02}/{:02}/{:04} {:02}:{:02}",
        d,
        m,
        y,
        secs / 3600,
        (secs % 3600) / 60
    )
}

/// « 1 élément » / « 12 éléments » — pluriel français.
pub fn fmt_count(n: u64, one: &str, many: &str) -> String {
    if n <= 1 {
        format!("{n} {one}")
    } else {
        format!("{n} {many}")
    }
}

/// Type lisible d'une entrée (aperçu).
pub fn type_of(e: &Entry) -> &'static str {
    if e.is_dir {
        return "Dossier";
    }
    let ext = e.name.rsplit('.').next().unwrap_or("").to_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" | "ico" => "Image",
        "md" | "txt" | "pdf" | "doc" | "odt" | "rtf" => "Document",
        _ => "Fichier",
    }
}

/// Tri : dossiers TOUJOURS d'abord, puis la clé (nom insensible à la
/// casse, date, taille) selon `asc`.
pub fn sort_entries(entries: &mut [Entry], key: SortKey, asc: bool) {
    entries.sort_by(|a, b| {
        let dir = b.is_dir.cmp(&a.is_dir); // dossier (true) avant fichier
        let key_cmp = match key {
            SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortKey::Date => a.mtime.cmp(&b.mtime),
            SortKey::Size => a.size.cmp(&b.size),
        };
        if asc {
            dir.then(key_cmp)
        } else {
            dir.then(key_cmp.reverse())
        }
    });
}

/// Entrées d'un dossier (lus depuis le disque) — la vue arborescence
/// lit le disque directement (les `entries` à plat sont le filtre du
/// dossier COURANT, pas l'arbre). Les erreurs (permis, disparu) sont
/// silencieuses : une branche illisible s'arrête, l'arbre ne panique
/// jamais. `file_type` (sans symlink suivi) : pas de boucle possible.
fn read_dir_entries(dir: &Path) -> Vec<Entry> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for res in rd.flatten() {
        let name = res.file_name().to_string_lossy().into_owned();
        let meta = res.metadata().ok();
        // Dossiers seuls — `file_type` (lstat : symlink JAMAIS suivi,
        // contrairement à metadata() = stat : une boucle de symlinks
        // épuisait la borne de visites et tronquait l'arbre, revue
        // 16/12/2026 MEDIUM-5). Les symlinks comptent comme fichiers.
        let is_dir = res.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let mtime = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        out.push(Entry {
            name,
            is_dir,
            size,
            mtime,
        });
    }
    out
}

/// Parcours récursif de l'arborescence (vue `tiling/06`) :
/// - **sans filtre** : tout est gardé ; les dossiers se déploient
///   seulement s'ils sont dans `expanded` ;
/// - **avec filtre** : un nœud est gardé s'il correspond (ou s'il mène à
///   une correspondance — les ancêtres restent pour situer le résultat,
///   planche) ; les correspondances et les ancêtres s'ouvrent ; les
///   descendants d'une correspondance sont tous gardés (`within`).
/// `matched` sinalise la correspondance (surlignage ambre, planche).
/// Borne `TREE_MAX_VISITED` : la peinture reste fluide.
fn tree_walk(
    dir: &Path,
    depth: usize,
    needle: &str,
    within: bool,
    expanded: &[PathBuf],
    sort: SortKey,
    asc: bool,
    visited: &mut usize,
) -> Vec<TreeRow> {
    let mut kids = read_dir_entries(dir);
    sort_entries(&mut kids, sort, asc);
    let filtering = !needle.is_empty();
    let mut out = Vec::new();
    for e in kids {
        *visited += 1;
        if *visited >= TREE_MAX_VISITED {
            break;
        }
        let path = dir.join(&e.name);
        let matched = within || (filtering && e.name.to_lowercase().contains(needle));
        // Dossiers dépliés : sans filtre, seulement `expanded` ; avec
        // filtre, tous (les ANCÊTRES d'une correspondance doivent rester
        // visibles — planche) : l'élagage se fait par la borne de
        // visites et la conservation ci-dessous.
        let open = e.is_dir
            && (if filtering {
                true
            } else {
                expanded.contains(&path)
            });
        let children = if open {
            tree_walk(
                &path,
                depth + 1,
                needle,
                matched,
                expanded,
                sort,
                asc,
                visited,
            )
        } else {
            Vec::new()
        };
        // Sans filtre : tout est gardé. Avec filtre : la correspondance
        // ou une descendance correspondante (la branche sans
        // correspondance est masquée).
        if filtering && !matched && children.is_empty() {
            continue;
        }
        out.push(TreeRow {
            depth,
            entry: e,
            path,
            matched,
        });
        out.extend(children);
    }
    out
}

/// Segments du fil d'Ariane : « Ce PC » (`/`) puis chaque composant —
/// la racine (`/`) est déjà « Ce PC », jamais un segment supplémentaire.
pub fn crumb_segments(path: &Path) -> Vec<(String, PathBuf)> {
    let mut out = vec![("Ce PC".to_string(), PathBuf::from("/"))];
    // Les segments sont des chemins ABSOLUS (la navigation les suit tels
    // quels) — un chemin absolu repart de la racine.
    let mut cur = if path.is_absolute() {
        PathBuf::from("/")
    } else {
        PathBuf::new()
    };
    for comp in path.components() {
        use std::path::Component;
        if matches!(comp, Component::RootDir | Component::Prefix(_)) {
            continue;
        }
        cur.push(comp.as_os_str());
        out.push((comp.as_os_str().to_string_lossy().into_owned(), cur.clone()));
    }
    out
}

/// Volet de navigation : accès rapide (dossiers EXISTANTS seulement —
// règle « une fonction indisponible est masquée ») puis Ce PC.
pub fn side_items_for(home: &Path) -> Vec<SideItem> {
    let mut out = Vec::new();
    for (label, names) in [
        ("Bureau", &["Bureau", "Desktop"][..]),
        ("Téléchargements", &["Téléchargements", "Downloads"][..]),
        ("Documents", &["Documents"][..]),
    ] {
        for n in names {
            let p = home.join(n);
            if p.is_dir() {
                out.push(SideItem {
                    label: label.to_string(),
                    path: p,
                    icon: Icon::Folder,
                });
                break;
            }
        }
    }
    out.push(SideItem {
        label: "Ce PC".to_string(),
        path: PathBuf::from("/"),
        icon: Icon::Window,
    });
    out
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/root"))
}

/// Copie récursive d'un chemin (dossier : arborescence complète, fichier
/// : `fs::copy`). Sans dépendance — std seulement.
fn copy_path(src: &Path, dst: &Path) -> std::io::Result<()> {
    if src.is_dir() {
        std::fs::create_dir_all(dst)?;
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            copy_path(&entry.path(), &dst.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(src, dst).map(|_| ())
    }
}

/// Déplacement : `rename` (même système de fichiers) ; en changement de
/// système (`EXDEV`), copie récursive puis suppression de la source.
fn move_path(src: &Path, dst: &Path) -> std::io::Result<()> {
    match std::fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
            copy_path(src, dst)?;
            if src.is_dir() {
                std::fs::remove_dir_all(src)
            } else {
                std::fs::remove_file(src)
            }
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tailles_en_unites_francaises() {
        assert_eq!(fmt_size(9_000, false), "9 Ko");
        assert_eq!(fmt_size(4_000, false), "4 Ko");
        assert_eq!(fmt_size(999, false), "999 o");
        assert_eq!(fmt_size(712_000_000, false), "712 Mo");
        assert_eq!(fmt_size(1_200_000_000, false), "1,2 Go");
        assert_eq!(fmt_size(0, true), "—", "dossier : taille masquée");
    }

    #[test]
    fn dates_au_format_de_la_planche() {
        // 10^9 secondes après l'époque Unix : 2001-09-09 01:46:40 UTC.
        assert_eq!(fmt_datetime(1_000_000_000), "09/09/2001 01:46");
        assert_eq!(fmt_datetime(0), "—", "epoch 0 = date inconnue");
        // Charnière d'année : 2027-01-01 = 20 819 jours depuis 1970-01-01
        // (57 × 365 + 14 années bissextiles).
        assert_eq!(civil_from_days(20_819), (2027, 1, 1));
        assert_eq!(civil_from_days(20_818), (2026, 12, 31));
    }

    #[test]
    fn pluriels_francais() {
        assert_eq!(fmt_count(1, "élément", "éléments"), "1 élément");
        assert_eq!(fmt_count(12, "élément", "éléments"), "12 éléments");
        // Le français met 0 AU SINGULIER (« 0 élément »).
        assert_eq!(fmt_count(0, "sélection", "sélections"), "0 sélection");
    }

    #[test]
    fn tri_dossiers_toujours_en_tete() {
        let mut e = vec![
            Entry {
                name: "zele".into(),
                is_dir: false,
                size: 5,
                mtime: 1,
            },
            Entry {
                name: "blier".into(),
                is_dir: true,
                size: 0,
                mtime: 2,
            },
            Entry {
                name: "aaier".into(),
                is_dir: false,
                size: 9,
                mtime: 3,
            },
        ];
        sort_entries(&mut e, SortKey::Name, true);
        assert_eq!(
            (e[0].name.as_str(), e[0].is_dir),
            ("blier", true),
            "dossier d'abord"
        );
        assert_eq!((e[1].name.as_str(), e[2].name.as_str()), ("aaier", "zele"));
        sort_entries(&mut e, SortKey::Name, false);
        assert_eq!(e[0].name, "blier", "dossier d'abord même décroissant");
        assert_eq!((e[1].name.as_str(), e[2].name.as_str()), ("zele", "aaier"));
    }

    #[test]
    fn fil_d_ariane_ce_pc_puis_composants() {
        let c = crumb_segments(Path::new("/home/yaor/Projets"));
        let labels: Vec<&str> = c.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(labels, ["Ce PC", "home", "yaor", "Projets"]);
        assert_eq!(c[3].1, PathBuf::from("/home/yaor/Projets"));
        // Racine : segment unique.
        assert_eq!(crumb_segments(Path::new("/")).len(), 1);
    }

    #[test]
    fn acces_rapide_masque_absent() {
        let dir = std::env::temp_dir().join(format!("yaor-explor-side-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Documents")).unwrap();
        let items = side_items_for(&dir);
        // Seul Documents existe : Bureau/Téléchargements masqués, Ce PC présent.
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, ["Documents", "Ce PC"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn types_lus_de_l_extension() {
        let dir = Entry {
            name: "Captures".into(),
            is_dir: true,
            size: 0,
            mtime: 0,
        };
        assert_eq!(type_of(&dir), "Dossier");
        let img = Entry {
            name: "photo.png".into(),
            is_dir: false,
            size: 0,
            mtime: 0,
        };
        assert_eq!(type_of(&img), "Image");
        let doc = Entry {
            name: "notes.md".into(),
            is_dir: false,
            size: 0,
            mtime: 0,
        };
        assert_eq!(type_of(&doc), "Document");
        let other = Entry {
            name: "binaire".into(),
            is_dir: false,
            size: 0,
            mtime: 0,
        };
        assert_eq!(type_of(&other), "Fichier");
    }

    #[test]
    fn geometrie_de_la_planche() {
        let l = layout(1120, 680);
        assert_eq!(TAB_H, 40, "barre d'onglets — planche 06");
        assert_eq!(l.tab_bar.h, 40);
        assert_eq!(CMD_H, 44);
        assert_eq!(l.crumb.h, 34);
        assert_eq!(l.nav.w, 240);
        assert_eq!(l.preview.w, 280);
        assert_eq!(l.status.h, 28);
        assert_eq!(l.search.w, 300);
        assert_eq!(l.search.h, 26);
        // Empilement : onglets (40) + commandes (44) + fil d'Ariane (34).
        assert_eq!(l.cmd.y, TAB_H);
        assert_eq!(l.crumb.y, TAB_H + CMD_H);
        // Le corps tient entre barres et état.
        assert_eq!(l.list.y, TAB_H + 44 + 34);
        assert!(l.list.y + l.list.h + 28 <= 680);
    }

    #[test]
    fn onglets_bascule_etat() {
        // Deux dossiers distincts, un onglet chacun : la bascule
        // restaure l'état de l'onglet (chemin + entrées), sans relecture.
        let root = dossier_test("tabs");
        std::fs::create_dir_all(root.join("d1")).unwrap();
        std::fs::create_dir_all(root.join("d2")).unwrap();
        std::fs::write(root.join("d1/un.txt"), b"1").unwrap();
        std::fs::write(root.join("d2/deux.txt"), b"2").unwrap();
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        // Onglet 0 : la racine, puis navigation vers d1.
        assert_eq!(m.tab_count(), 1);
        assert!(m.entries.iter().any(|e| e.name == "d1"), "racine lue");
        m.navigate(root.join("d1"));
        assert!(m.entries.iter().any(|e| e.name == "un.txt"));
        // Nouvel onglet (accueil), puis navigation de l'onglet 1 vers d2.
        m.new_tab();
        assert_eq!(m.tab_count(), 2);
        m.navigate(root.join("d2"));
        assert!(m.entries.iter().any(|e| e.name == "deux.txt"));
        // Bascule sur l'onglet 0 : son état (d1) est restauré — chaque
        // onglet mémorise où il en était.
        m.switch_tab(0);
        assert_eq!(m.path, root.join("d1"), "onglet 0 : chemin restauré");
        assert!(
            m.entries.iter().any(|e| e.name == "un.txt"),
            "onglet 0 : contenu restauré"
        );
        // Bascule retour : l'onglet 1 est à d2.
        m.switch_tab(1);
        assert_eq!(m.path, root.join("d2"), "onglet 1 : chemin restauré");
        assert!(
            m.entries.iter().any(|e| e.name == "deux.txt"),
            "onglet 1 : contenu restauré"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn onglets_nouveau_fermer() {
        let root = dossier_test("tabs2");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        assert_eq!(m.tab_count(), 1);
        m.new_tab();
        m.new_tab();
        assert_eq!(m.tab_count(), 3);
        // Fermer l'onglet actif (le dernier) : le voisin est activé.
        m.close_tab(2);
        assert_eq!(m.tab_count(), 2);
        // Fermer un onglet intermédiaire : l'actif reste le même dossier.
        let before = m.path.clone();
        m.close_tab(0);
        assert_eq!(m.tab_count(), 1);
        assert_eq!(m.path, before, "l'onglet actif est préservé");
        // Jamais le dernier : fermer l'unique onglet est un no-op.
        m.close_tab(0);
        assert_eq!(m.tab_count(), 1, "au moins un onglet");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn onglets_nom() {
        let root = dossier_test("tabs3");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        // L'onglet initial porte le nom du dossier d'accueil.
        let name = m.tab_name(0);
        assert!(!name.is_empty());
        m.navigate(root.join("sous"));
        assert_eq!(m.tab_name(0), "sous");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// `YAOR_PREVIEW_DIR=/tmp/x cargo test -p yaor-explorer apercu` :
    /// l'explorateur sur un dossier échantillon, dans les TROIS vues
    /// (liste / icônes / compacte), pour la revue visuelle hors QEMU.
    #[test]
    fn apercu_explorateur() {
        let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") else {
            return;
        };
        // Dossier échantillon : deux dossiers, trois fichiers.
        let root = std::env::temp_dir().join(format!("yaor-explor-apercu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("maquettes")).unwrap();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join("README.md"), b"# yaor-os\n").unwrap();
        std::fs::write(root.join("notes.md"), b"des notes\n").unwrap();
        std::fs::write(root.join("photo.png"), vec![0u8; 9_000]).unwrap();

        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        m.select(Some(0)); // premier dossier : l'aperçu est peint
        assert!(!m.entries.is_empty(), "dossier échantillon lu");
        assert!(m.entries[0].is_dir, "tri : dossiers d'abord");

        let (w, h) = (PREF_W, PREF_H);
        std::fs::create_dir_all(&dir).unwrap();
        for (view, name) in [
            (ViewMode::List, "explorateur-liste"),
            (ViewMode::Icons, "explorateur-icones"),
            (ViewMode::Compact, "explorateur-compacte"),
            (ViewMode::Tree, "explorateur-arbre"),
        ] {
            m.set_view(view);
            let mut buf = vec![0u8; (w * h * 4) as usize];
            m.draw(&mut buf, w, h);
            // Fenêtre opaque : volet de navigation et contenu peints.
            let mid = ((h / 2) * w) as usize * 4;
            assert_eq!(buf[mid + 100 * 4 + 3], 255, "{name} : volet peint");
            assert_eq!(
                buf[mid + (w / 2) as usize * 4 + 3],
                255,
                "{name} : contenu peint"
            );
            let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
            for px in buf.chunks_exact(4) {
                out.extend_from_slice(&[px[2], px[1], px[0]]);
            }
            std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn geometrie_des_trois_vues() {
        let (w, h) = (PREF_W, PREF_H);
        let l = layout(w, h);
        let root = dossier_test("vues");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        // Assez d'entrées pour défiler (30 fichiers).
        for i in 0..30 {
            std::fs::write(root.join(format!("f{i:02}.txt")), b"x").unwrap();
        }
        m.load();
        assert!(m.entries.len() >= 30);

        // Liste : lignes de 30 sous l'en-tête.
        m.set_view(ViewMode::List);
        assert_eq!(
            m.visible_count(w, h),
            ((l.list.h - widgets::TABLE_HEADER_H) / ROW_H) as usize
        );
        // Compacte : lignes de 24, sans en-tête.
        m.set_view(ViewMode::Compact);
        assert_eq!(m.visible_count(w, h), (l.list.h / ROW_COMPACT) as usize);
        // Icônes : grille de tuiles (colonnes déduites de la largeur).
        m.set_view(ViewMode::Icons);
        let cols = ((l.list.w - 2 * ICON_PAD + ICON_GAP) / (ICON_TILE_W + ICON_GAP)) as usize;
        let rows = ((l.list.h - 2 * ICON_PAD + ICON_GAP) / (ICON_TILE_H + ICON_GAP)) as usize;
        assert_eq!(m.visible_count(w, h), rows * cols);
        assert!(cols >= 2, "la grille tient au moins deux colonnes");

        // Défilement : maximum = entrées - visibles, borné à 0.
        m.set_view(ViewMode::List);
        let vis = m.visible_count(w, h);
        assert_eq!(m.max_scroll(vis) as usize, m.entries.len() - vis);
        m.scroll_by(5, vis);
        assert_eq!(m.scroll_top, 5);
        m.scroll_by(-100, vis);
        assert_eq!(m.scroll_top, 0, "borné à zéro");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn set_view_reinitialise_le_defilement() {
        let root = dossier_test("vue-scroll");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        m.scroll_top = 7;
        m.set_view(ViewMode::Icons);
        assert_eq!(m.scroll_top, 0, "le changement de vue repart de zéro");
        m.scroll_top = 3;
        m.set_view(ViewMode::Icons); // même vue : inchangé
        assert_eq!(m.scroll_top, 3);
        let _ = std::fs::remove_dir_all(&root);
    }

    // --- Arborescence (vue tiling/06) -------------------------------------------

    /// Arbre de test : racine/{a.txt, docs/notes.md, src/app/main.rs}.
    fn dossier_arbre(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("yaor-explor-arbre-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("src/app")).unwrap();
        std::fs::write(root.join("a.txt"), b"x\n").unwrap();
        std::fs::write(root.join("docs/notes.md"), b"# notes\n").unwrap();
        std::fs::write(root.join("src/app/main.rs"), b"fn main(){}\n").unwrap();
        root
    }

    #[test]
    fn arborescence_plie_deplie() {
        let root = dossier_arbre("plie");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        m.set_view(ViewMode::Tree);
        // Racine : dossiers d'abord, puis fichiers — 3 rangées, depth 0.
        let rows = m.tree_rows();
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r.depth == 0));
        assert_eq!(rows[0].entry.name, "docs");
        // → sur « docs » : déplie (notes.md apparaît en depth 1).
        m.select(Some(0));
        m.tree_right(0);
        let rows = m.tree_rows();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[1].entry.name, "notes.md");
        assert_eq!(rows[1].depth, 1);
        // ← : replie.
        m.tree_left(0);
        assert_eq!(m.tree_rows().len(), 3);
        // →→ sur « src » : déplie puis descend à la première enfant.
        m.select(Some(1)); // src
        m.tree_right(0);
        let rows = m.tree_rows();
        assert_eq!(rows[2].entry.name, "app");
        assert_eq!(m.selected, Some(1), "premier → : déplie seul");
        m.tree_right(0);
        assert_eq!(m.selected, Some(2), "second → : descend");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn arborescence_filtre_garde_ancetres() {
        let root = dossier_arbre("filtre");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        m.set_view(ViewMode::Tree);
        m.type_char('m');
        // « main.rs » correspond ; ses ancêtres (src, app) restent pour
        // situer le résultat (planche tiling/06) ; « docs »? « notes.md »
        // contient « m » → aussi. Les non-correspondances de la branche
        // « docs » (a.txt) sont masquées.
        let rows = m.tree_rows();
        let main = rows
            .iter()
            .find(|r| r.entry.name == "main.rs")
            .expect("main.rs");
        assert!(main.matched, "la correspondance est signalée");
        assert!(
            rows.iter().any(|r| r.entry.name == "src" && !r.matched),
            "ancêtre visible"
        );
        assert!(
            rows.iter().any(|r| r.entry.name == "app" && !r.matched),
            "ancêtre visible"
        );
        assert!(
            !rows.iter().any(|r| r.entry.name == "a.txt"),
            "branche sans correspondance masquée"
        );
        // ← remonte à l'ancêtre direct.
        let i = rows.iter().position(|r| r.entry.name == "main.rs").unwrap();
        m.select(Some(i));
        m.tree_left(0);
        assert_eq!(m.selected, Some(i - 1), "remonte au parent");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn arborescence_operations_masquees() {
        let root = dossier_arbre("ops-arbre");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        m.set_view(ViewMode::Tree);
        m.select(Some(0));
        // Renommer / supprimer / propriétés / couper / copier : aucun
        // effet dans l'arbre (règle YAOR : masqué, jamais simulé).
        m.open_rename();
        assert!(m.dialog.is_none());
        m.open_delete();
        assert!(m.dialog.is_none());
        m.open_properties();
        assert!(m.dialog.is_none());
        m.clip_copy();
        m.clip_cut();
        assert!(m.clipboard.is_none());
        // Menu contextuel (clic et clavier) : aucun menu.
        let (w, h) = (PREF_W, PREF_H);
        let mut buf = vec![0u8; (w * h * 4) as usize];
        m.draw(&mut buf, w, h);
        let l = layout(w, h);
        m.context_menu_at(l.list.x + 20, l.list.y + 10);
        assert!(m.menu.is_none());
        m.context_menu_selected(w, h);
        assert!(m.menu.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn arborescence_ouvrir_navigue_et_apercu() {
        let root = dossier_arbre("ouvre");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        m.set_view(ViewMode::Tree);
        // Ouvrir « docs » (rangée 0) : navigue, l'arbre repart à zéro.
        m.select(Some(0));
        m.tree_right(0); // déplie (notes.md visible)
        m.open_selected();
        assert_eq!(m.path, root.join("docs"));
        assert!(
            m.tree_expanded.is_empty(),
            "la navigation repart de la nouvelle racine"
        );
        // Aperçu sur une rangée profonde : le chemin EST le chemin réel.
        m.navigate(root.clone());
        m.set_view(ViewMode::Tree);
        m.select(Some(0)); // docs
        m.tree_right(0);
        m.select(Some(1)); // notes.md
        let pv = m.preview().expect("aperçu");
        assert_eq!(pv.name, "notes.md");
        assert!(
            pv.path.ends_with("docs/notes.md"),
            "chemin réel : {}",
            pv.path
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn arborescence_geometrie_rangue_28() {
        let root = dossier_arbre("geo");
        let (w, h) = (PREF_W, PREF_H);
        let l = layout(w, h);
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        m.set_view(ViewMode::Tree);
        assert_eq!(
            m.visible_count(w, h),
            (l.list.h / ROW_TREE) as usize,
            "rangée 28 (planche)"
        );
        assert_eq!(ROW_TREE, 28);
        assert_eq!(TREE_INDENT, 14, "retrait par niveau (planche)");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn menu_trier_jumage_actions() {
        // Le séparateur du menu Trier ne doit CONSOMMER aucune action
        // (revue 16/12/2026 HIGH-3 : « Croissant » appliquait
        // Décroissant, « Décroissant » était mort).
        let root = dossier_test("tri-menu");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        let (w, h) = (PREF_W, PREF_H);
        m.open_menu(MenuKind::Sort, 100, 100);
        let mut buf = vec![0u8; (w * h * 4) as usize];
        m.draw(&mut buf, w, h);
        let x = 100 + widgets::MENU_PAD + 4;
        // Rangée 4 (« Croissant ») : 3 rangées + le séparateur (9 px).
        let y = 100 + widgets::MENU_PAD + 3 * widgets::MENU_ITEM_H + 9 + widgets::MENU_ITEM_H / 2;
        match m.hit(w, x, y) {
            Hit::MenuItem(MenuItem::Sort(SortAction::Asc)) => {}
            other => panic!("Croissant → Asc, reçu {other:?}"),
        }
        // Rangée 5 (« Décroissant ») : zone vive.
        let y2 = y + widgets::MENU_ITEM_H;
        match m.hit(w, x, y2) {
            Hit::MenuItem(MenuItem::Sort(SortAction::Desc)) => {}
            other => panic!("Décroissant → Desc, reçu {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn vue_icones_menu_contextuel_sur_tuile() {
        let root = dossier_test("vue-ic");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        let (w, h) = (PREF_W, PREF_H);
        m.set_view(ViewMode::Icons);
        let mut buf = vec![0u8; (w * h * 4) as usize];
        m.draw(&mut buf, w, h);
        // Clic droit au centre de la première tuile → menu sur l'entrée 0.
        let l = layout(w, h);
        let x = l.list.x + ICON_PAD + ICON_TILE_W / 2;
        let y = l.list.y + ICON_PAD + ICON_TILE_H / 2;
        m.context_menu_at(x, y);
        match m.menu {
            Some(MenuState {
                kind: MenuKind::Ctx(0),
                ..
            }) => {}
            other => panic!("menu contextuel sur la tuile 0 : {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    // --- Presse-papiers (palier 3) ----------------------------------------------------

    #[test]
    fn presse_papiers_copier_coller() {
        let root = dossier_test("clip-copy");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        let ia = m.entries.iter().position(|e| e.name == "a.txt").unwrap();
        m.select(Some(ia));
        m.clip_copy();
        assert!(m.has_clipboard());
        assert_eq!(m.clipboard.as_ref().unwrap().action, ClipAction::Copy);

        // Coller dans le MÊME dossier : collision → ignorée, source préservée.
        m.clip_paste();
        assert!(root.join("a.txt").exists(), "source préservée (copie)");
        assert!(
            m.notice.as_deref().unwrap().contains("conflit"),
            "collision comptée"
        );

        // Coller dans un sous-dossier : la copie aboutit, l'original reste.
        m.navigate(root.join("sous"));
        m.clip_paste();
        assert!(
            root.join("sous/a.txt").exists(),
            "copié dans le sous-dossier"
        );
        assert!(root.join("a.txt").exists(), "original intact");
        assert!(m.has_clipboard(), "la copie persiste après collage");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn presse_papiers_couper_deplacer() {
        let root = dossier_test("clip-cut");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        let ia = m.entries.iter().position(|e| e.name == "a.txt").unwrap();
        m.select(Some(ia));
        m.clip_cut();
        assert_eq!(m.clipboard.as_ref().unwrap().action, ClipAction::Cut);

        // Coller dans un sous-dossier : DÉPLACEMENT (la source disparaît).
        m.navigate(root.join("sous"));
        m.clip_paste();
        assert!(!root.join("a.txt").exists(), "source déplacée");
        assert!(root.join("sous/a.txt").exists(), "destination présente");
        assert!(!m.has_clipboard(), "le couper se vide après collage");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn presse_papiers_copie_recursive() {
        let root = dossier_test("clip-rec");
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::create_dir_all(root.join("src/interieur")).unwrap();
        std::fs::write(root.join("src/fichier.txt"), b"x").unwrap();
        std::fs::write(root.join("src/interieur/profond.txt"), b"y").unwrap();
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        m.load();
        let isrc = m.entries.iter().position(|e| e.name == "src").unwrap();
        m.select(Some(isrc));
        m.clip_copy();
        m.navigate(root.join("a"));
        m.clip_paste();
        assert!(
            root.join("a/src/interieur/profond.txt").exists(),
            "copie récursive"
        );
        assert!(root.join("src/fichier.txt").exists(), "source préservée");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn presse_papiers_sans_selection() {
        let root = dossier_test("clip-etat");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        assert!(!m.has_clipboard(), "vide au démarrage");
        let ia = m.entries.iter().position(|e| e.name == "a.txt").unwrap();
        m.select(Some(ia));
        m.clip_copy();
        assert!(m.has_clipboard());
        // Sans sélection : couper est un no-op (le presse-papiers reste).
        m.select(None);
        m.clip_cut();
        assert!(m.has_clipboard(), "la copie persiste");
        assert_eq!(m.clipboard.as_ref().unwrap().action, ClipAction::Copy);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn statut_et_titre() {
        let theme = Theme::CANONIQUE;
        let mut m = Model::new(theme, PathBuf::from("/"));
        // Racine lisible : au moins une entrée ou un message (pas de panique).
        m.status_text();
        assert_eq!(m.title(), "Ce PC", "racine : « Ce PC »");
        m.path = PathBuf::from("/tmp");
        assert_eq!(m.title(), "tmp");
    }

    // --- Palier 2 : opérations de fichiers, dialogues, menus --------------------------

    /// Dossier d'essai — un suffixe par test (les tests courent en
    /// parallèle dans un même processus : pas de dossier partagé).
    fn dossier_test(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("yaor-explor-p2-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.txt"), b"contenu\n").unwrap();
        std::fs::create_dir_all(root.join("sous")).unwrap();
        root
    }

    #[test]
    fn operations_renommer_supprimer_creer() {
        let root = dossier_test("ops");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        // Tri : dossiers d'abord — [sous, a.txt].
        assert_eq!(m.entries[0].name, "sous");
        assert_eq!(m.entries[1].name, "a.txt");

        // Renommer a.txt (index 1) en b.txt.
        m.do_rename(1, "b.txt");
        assert!(root.join("b.txt").exists(), "renommé sur le disque");
        assert!(!root.join("a.txt").exists());
        assert_eq!(m.notice.as_deref(), Some("Renommé en « b.txt »"));

        // Supprimer le dossier (index 0).
        m.do_delete(0);
        assert!(!root.join("sous").exists(), "supprimé sur le disque");
        assert!(m.notice.as_deref().unwrap().starts_with("Supprimé"));

        // Créer un dossier — sélectionné après création.
        m.do_new(NewKind::Folder, "docs");
        assert!(root.join("docs").is_dir());
        assert_eq!(
            m.selected,
            Some(m.entries.iter().position(|e| e.name == "docs").unwrap())
        );

        // Nom invalide : refusé, disque intact.
        m.do_rename(0, "");
        assert_eq!(m.notice.as_deref(), Some("Nom invalide"));
        m.do_new(NewKind::Document, "a/b");
        assert_eq!(m.notice.as_deref(), Some("Nom invalide"));
        // Collision : refusé.
        m.do_new(NewKind::Folder, "docs");
        assert_eq!(m.notice.as_deref(), Some("Un élément porte déjà ce nom"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn dialogue_texte_curseur() {
        let root = dossier_test("texte");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        m.select(Some(1)); // a.txt
        m.open_rename();
        match &m.dialog {
            Some(Dialog::Rename { buffer, cursor, .. }) => {
                assert_eq!(buffer, "a.txt");
                assert_eq!(*cursor, 5);
            }
            _ => panic!("dialogue de renommage ouvert"),
        }
        // Insertion au curseur, retour arrière, déplacement.
        m.dlg_insert('-');
        m.dlg_backspace();
        m.dlg_left();
        m.dlg_insert('X');
        match &m.dialog {
            Some(Dialog::Rename { buffer, cursor, .. }) => {
                // « a.txt », curseur 5 : insert '-' (curseur 6),
                // backspace (« a.txt », 5), gauche (4), insert 'X' →
                // « a.txXt » (X avant le dernier « t »), curseur 5.
                assert_eq!(buffer, "a.txXt");
                assert_eq!(*cursor, 5);
            }
            _ => panic!("dialogue toujours ouvert"),
        }
        // Entrée sur Renommer : valide (a.txXt), dialogue clos.
        m.dlg_validate();
        assert!(m.dialog.is_none());
        assert!(root.join("a.txXt").exists());

        // Annuler : rien ne change.
        m.select(Some(0));
        m.open_rename();
        m.dlg_cancel();
        assert!(m.dialog.is_none());
        assert!(root.join("sous").exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn entree_ne_supprime_jamais() {
        let root = dossier_test("entree");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        m.select(Some(0)); // sous (dossier)
        m.open_delete();
        // Entrée sur une confirmation destructive : ANNULE (le bouton
        // « Supprimer » seul agit).
        m.dlg_validate();
        assert!(m.dialog.is_none());
        assert!(root.join("sous").exists(), "Entrée n'a rien supprimé");
        // Le bouton (dlg_go) supprime vraiment.
        m.select(Some(0));
        m.open_delete();
        m.dlg_go();
        assert!(!root.join("sous").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn menu_contextuel_sur_la_rangee() {
        let root = dossier_test("menu");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        // Un peinture complète mémorise les zones — on peint hors canvas.
        let (w, h) = (PREF_W, PREF_H);
        let mut buf = vec![0u8; (w * h * 4) as usize];
        m.draw(&mut buf, w, h);
        let l = layout(w, h);
        // Clic droit sur la première rangée (dossier « sous »).
        let y = l.list.y + widgets::TABLE_HEADER_H + ROW_H / 2;
        m.context_menu_at(l.list.x + 40, y);
        match m.menu {
            Some(MenuState {
                kind: MenuKind::Ctx(row),
                ..
            }) => {
                assert_eq!(row, 0);
                assert_eq!(m.selected, Some(0), "la rangée visée est sélectionnée");
            }
            other => panic!("menu contextuel attendu : {other:?}"),
        }
        // Hors rangée : pas de menu.
        m.menu = None;
        m.context_menu_at(l.nav.x + 40, l.nav.y + 40);
        assert!(m.menu.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn message_temporaire_remplace_le_compte() {
        let root = dossier_test("notice");
        let mut m = Model::new(Theme::CANONIQUE, root.clone());
        let compte = m.status_text();
        assert!(compte.contains("élément"), "compte normal : {compte}");
        m.notice = Some("Renommé en « b.txt »".into());
        assert_eq!(m.status_text(), "Renommé en « b.txt »");
        // La navigation efface le message.
        m.navigate(root.join("sous"));
        assert!(m.notice.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}
