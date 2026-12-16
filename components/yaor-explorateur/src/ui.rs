// yaor-explorateur — modèle et rendu (PURS, testables sans session).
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
/// Ligne de liste — planche : « Ligne de liste 30 ».
pub const ROW_H: i32 = 30;
/// Champ de recherche — planche : 300 × 26, à droite du fil d'Ariane.
pub const SEARCH_W: i32 = 300;
pub const SEARCH_H: i32 = 26;

pub const MIN_W: i32 = 720;
pub const MIN_H: i32 = 480;
pub const PREF_W: i32 = 1120;
pub const PREF_H: i32 = 680;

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
    Properties,
    Delete,
}

/// Nouveau créé par le bouton « Nouveau » (menu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewKind {
    Folder,
    Document,
}

/// Item de menu (tri, contextuel, nouveau) — cible de clic unifiée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    Sort(SortAction),
    Ctx(CtxAction),
    New(NewKind),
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
}

/// Dialogue modal (voile 60 % noir — planche 09) : renommage, création,
/// confirmation de suppression (destructive) ou propriétés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
    Rename { target: usize, buffer: String, cursor: usize },
    New { kind: NewKind, buffer: String, cursor: usize },
    Delete { target: usize },
    Properties { target: usize },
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

pub struct Model {
    pub theme: Theme,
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
    /// Menu ouvert (tri, contextuel, nouveau) — `None` : aucun.
    pub menu: Option<MenuState>,
    /// Dialogue modal ouvert (renommage, création, suppression, propriétés).
    pub dialog: Option<Dialog>,
    /// Message d'état temporaire (résultat d'une opération) — affiché à
    /// la place du compte jusqu'à la navigation suivante.
    pub notice: Option<String>,
    /// Majuscules maintenues (Maj+F10 : menu contextuel clavier).
    pub shift: bool,
    /// Défilement par rangées (palier 1 : pas de défilement libre).
    pub scroll_row: usize,
    hits: Vec<(Rect, Hit)>,
}

impl Model {
    pub fn new(theme: Theme, start: PathBuf) -> Model {
        let mut m = Model {
            theme,
            path: start.clone(),
            entries: Vec::new(),
            selected: None,
            sort: SortKey::Name,
            asc: true,
            filter: String::new(),
            error: None,
            history: vec![start],
            hist_pos: 0,
            menu: None,
            dialog: None,
            notice: None,
            shift: false,
            scroll_row: 0,
            hits: Vec::new(),
        };
        m.load();
        m
    }

    /// Relit le dossier courant : entrées triées (dossiers d'abord) puis
    /// filtrées. Erreur lue (permis, disparu) : message + liste vide —
    /// jamais de panique.
    pub fn load(&mut self) {
        self.entries.clear();
        self.selected = None;
        self.scroll_row = 0;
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
                    self.entries.push(Entry { name, is_dir, size, mtime });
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

    /// Ouvre la sélection : un dossier navigue ; les fichiers restent
    /// inertes (palier 1 — l'ouverture externe suit avec le menu
    /// contextuel).
    pub fn open_selected(&mut self) {
        if let Some(i) = self.selected {
            if let Some(e) = self.entries.get(i) {
                if e.is_dir {
                    self.navigate(self.path.join(&e.name));
                }
            }
        }
    }

    pub fn select(&mut self, i: Option<usize>) {
        self.selected = i.filter(|&i| i < self.entries.len());
    }

    /// Déplace la sélection au clavier (±1) ; garde la rangée visible.
    pub fn move_sel(&mut self, delta: i32, visible_rows: usize) {
        if self.entries.is_empty() {
            self.selected = None;
            return;
        }
        let n = self.entries.len() as i32;
        // Sans sélection : vers le bas → avant la première rangée, vers
        // le haut → après la dernière.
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
        if (next as usize) < self.scroll_row {
            self.scroll_row = next as usize;
        }
        if visible_rows > 0 && (next as usize) >= self.scroll_row + visible_rows {
            self.scroll_row = next as usize + 1 - visible_rows;
        }
    }

    /// Saisie au clavier : les caractères imputés filtrent (comportement
    /// Finder — taper lance la recherche).
    pub fn type_char(&mut self, c: char) {
        self.filter.push(c);
        self.menu = None;
        self.apply_sort_filter();
        self.scroll_row = 0;
    }

    /// Retour arrière : efface un caractère du filtre, sinon remonte d'un
    /// dossier.
    pub fn backspace(&mut self) {
        if !self.filter.is_empty() {
            self.filter.pop();
            self.apply_sort_filter();
            self.scroll_row = 0;
        } else {
            self.up();
        }
    }

    pub fn clear_filter(&mut self) {
        if !self.filter.is_empty() {
            self.filter.clear();
            self.apply_sort_filter();
            self.scroll_row = 0;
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
        self.scroll_row = 0;
    }

    pub fn scroll_by(&mut self, rows: i32, visible_rows: usize) {
        let max = self.max_scroll(visible_rows);
        self.scroll_row = (self.scroll_row as i32 + rows).clamp(0, max) as usize;
    }

    pub fn max_scroll(&self, visible_rows: usize) -> i32 {
        if visible_rows == 0 || self.entries.len() <= visible_rows {
            0
        } else {
            (self.entries.len() - visible_rows) as i32
        }
    }

    /// Rangées de la liste visibles à la taille (w, h) courante — le
    /// câblage la passe à [`Model::move_sel`] (garde la sélection visible).
    pub fn visible_rows(&self, w: i32, h: i32) -> usize {
        let l = layout(w, h);
        ((l.list.h - widgets::TABLE_HEADER_H) / ROW_H).max(0) as usize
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
        match self.hit(0, x, y) {
            Hit::Row(i) => {
                self.select(Some(i));
                self.menu = Some(MenuState { kind: MenuKind::Ctx(i), x, y });
            }
            _ => self.menu = None,
        }
    }

    /// Menu contextuel au CLAVIER (Maj+F10) : sur la rangée sélectionnée.
    pub fn context_menu_selected(&mut self, w: i32, h: i32) {
        let Some(i) = self.selected else { return };
        let l = layout(w, h);
        let y = l.list.y
            + widgets::TABLE_HEADER_H
            + (i.saturating_sub(self.scroll_row) as i32) * ROW_H
            + ROW_H / 2;
        self.open_menu(MenuKind::Ctx(i), l.list.x + 40, y);
    }

    // --- Dialogues (palier 2) ------------------------------------------------------

    pub fn open_rename(&mut self) {
        if let Some(i) = self.selected {
            if let Some(e) = self.entries.get(i) {
                self.menu = None;
                self.dialog = Some(Dialog::Rename { target: i, buffer: e.name.clone(), cursor: e.name.len() });
            }
        }
    }

    pub fn open_delete(&mut self) {
        if let Some(i) = self.selected {
            self.menu = None;
            self.dialog = Some(Dialog::Delete { target: i });
        }
    }

    pub fn open_properties(&mut self) {
        if let Some(i) = self.selected {
            self.menu = None;
            self.dialog = Some(Dialog::Properties { target: i });
        }
    }

    pub fn open_new(&mut self, kind: NewKind) {
        self.menu = None;
        self.dialog = Some(Dialog::New { kind, buffer: String::new(), cursor: 0 });
    }

    /// Saisie dans le champ du dialogue : insertion au curseur.
    pub fn dlg_insert(&mut self, c: char) {
        if let Some(d) = self.dialog.as_mut() {
            let (buffer, cursor) = match d {
                Dialog::Rename { buffer, cursor, .. } | Dialog::New { buffer, cursor, .. } => (buffer, cursor),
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
                Dialog::Rename { buffer, cursor, .. } | Dialog::New { buffer, cursor, .. } => (buffer, cursor),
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
                Dialog::Rename { buffer, cursor, .. } | Dialog::New { buffer, cursor, .. } => (buffer, cursor),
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
                Dialog::Rename { buffer, cursor, .. } | Dialog::New { buffer, cursor, .. } => (buffer, cursor),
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
        !name.is_empty() && name != "." && name != ".." && !name.contains('/') && !name.contains('\0')
    }

    fn do_rename(&mut self, target: usize, new_name: &str) {
        let name = new_name.trim();
        if !Self::valid_name(name) {
            self.notice = Some("Nom invalide".to_string());
            return;
        }
        let Some(e) = self.entries.get(target) else { return };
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
        let Some(e) = self.entries.get(target) else { return };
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

    /// Aperçu de la sélection (None : aucune sélection).
    pub fn preview(&self) -> Option<Preview> {
        let i = self.selected?;
        let e = self.entries.get(i)?;
        let path = if self.path == Path::new("/") {
            format!("/{}", e.name)
        } else {
            format!("{}/{}", self.path.display(), e.name)
        };
        Some(Preview {
            name: e.name.clone(),
            kind: type_of(e),
            elements: e.is_dir.then(|| {
                std::fs::read_dir(self.path.join(&e.name))
                    .map(|rd| rd.count() as u64)
                    .unwrap_or(0)
            }),
            mtime: fmt_datetime(e.mtime),
            size: fmt_size(e.size, e.is_dir),
            path,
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
        let l = layout(w, h);
        let mut hits: Vec<(Rect, Hit)> = Vec::new();

        // Corps de fenêtre (surface) ; contenu de liste (surface contenu).
        p.fill_rect(Rect { x: 0, y: 0, w, h }, th.surface);
        p.fill_rect(l.list, th.surface_content);

        // Barres (commandes, fil d'Ariane, état) : filets de séparation.
        p.fill_rect(Rect { x: 0, y: CMD_H - 1, w, h: 1 }, widgets::hairline(0x14));
        p.fill_rect(Rect { x: 0, y: CMD_H + CRUMB_H - 1, w, h: 1 }, widgets::hairline(0x14));
        p.fill_rect(Rect { x: 0, y: h - STATUS_H, w, h: STATUS_H }, th.surface);
        p.fill_rect(Rect { x: 0, y: h - STATUS_H, w, h: 1 }, widgets::hairline(0x14));

        // Volets (navigation, aperçu) : surfaces élevées + filets.
        p.fill_rect(l.nav, th.surface_elevated);
        p.fill_rect(Rect { x: l.nav.w - 1, y: l.nav.y, w: 1, h: l.nav.h }, widgets::hairline(0x0A));
        p.fill_rect(l.preview, th.surface_elevated);
        p.fill_rect(Rect { x: l.preview.x - 1, y: l.preview.y, w: 1, h: l.preview.h }, widgets::hairline(0x0A));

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

    fn paint_command_bar(&self, p: &mut dyn Painter, l: &Layout, hits: &mut Vec<(Rect, Hit)>) {
        let th = &self.theme;
        // « Nouveau » (palier 2 : menu Nouveau dossier / Nouveau document).
        // Couper / copier / coller (presse-papiers) et Affichage (vues) :
        // palier 3 — masqués tant qu'ils n'existent pas.
        widgets::button(p, th, widgets::ButtonKind::Secondary, widgets::ButtonState::Rest, "+ Nouveau", l.new_btn.x, l.new_btn.y);
        hits.push((l.new_btn, Hit::NewBtn));
        // « Trier » à droite (icône flèches croisées + libellé).
        p.icon(Icon::ArrowUpDown, l.sort_btn.x, l.sort_btn.y + (l.sort_btn.h - 13) / 2, 13, th.text_gray);
        p.text("Trier", l.sort_btn.x + 17, l.sort_btn.y + (l.sort_btn.h - 14) / 2, 12, Weight::Regular, th.text_fg);
        hits.push((l.sort_btn, Hit::SortBtn));
    }

    fn paint_crumbs(&self, p: &mut dyn Painter, l: &Layout, hits: &mut Vec<(Rect, Hit)>) {
        let th = &self.theme;
        // Navigation : précédent / suivant / parent.
        for (rect, icon, hit, enabled) in [
            (l.back, Icon::ArrowLeft, Hit::Back, self.can_back()),
            (l.fwd, Icon::ArrowRight, Hit::Fwd, self.can_fwd()),
            (l.up, Icon::ArrowUp, Hit::Up, self.path.parent().is_some_and(|q| q != &self.path)),
        ] {
            let col = if enabled { th.text_fg } else { th.text_muted };
            p.icon(icon, rect.x + (rect.w - 13) / 2, rect.y + (rect.h - 13) / 2, 13, col);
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
                p.icon(Icon::ChevronRight, x, l.crumb.y + (CRUMB_H - 10) / 2, 10, th.text_muted);
                x += 14;
            }
            if x >= limit {
                break;
            }
            let is_last = i + 1 == crumbs.len();
            let weight = if is_last { Weight::Bold } else { Weight::Regular };
            let col = if is_last { th.text_fg } else { th.text_gray };
            let mut tx = x;
            if i == 0 {
                p.icon(Icon::Window, tx, l.crumb.y + (CRUMB_H - 12) / 2, 12, th.text_gray);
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
        p.stroke_rrect(l.search, 6, 1, if active { th.accent } else { widgets::hairline(0x14) });
        p.icon(Icon::Search, l.search.x + 8, l.search.y + (SEARCH_H - 14) / 2, 14, th.text_muted);
        let tx = l.search.x + 28;
        if active {
            let t = yaor_ui::fit_text(p, &self.filter, (l.search.w - 36).max(1), 12, Weight::Regular);
            p.text(&t, tx, l.search.y + (SEARCH_H - 14) / 2, 12, Weight::Regular, th.text_fg);
        } else {
            p.text("Rechercher", tx, l.search.y + (SEARCH_H - 14) / 2, 12, Weight::Regular, th.text_muted);
        }
        hits.push((l.search, Hit::Search));
    }

    fn paint_nav(&self, p: &mut dyn Painter, l: &Layout, hits: &mut Vec<(Rect, Hit)>) {
        let th = &self.theme;
        let items = self.side_items();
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
            let r = Rect { x: l.nav.x + 6, y, w: l.nav.w - 12, h: 28 };
            if current {
                p.fill_rrect(r, 6, widgets::tint(th.accent, 0x1A));
            }
            p.icon(item.icon, r.x + 8, y + 7, 14, if current { th.accent } else { th.text_gray });
            let t = yaor_ui::fit_text(p, &item.label, (r.w - 36).max(1), 12, Weight::Regular);
            p.text(&t, r.x + 28, y + 7, 12, Weight::Regular, th.text_fg);
            hits.push((r, Hit::Side(i)));
            y += 30;
        }
    }

    fn paint_list(&self, p: &mut dyn Painter, l: &Layout, hits: &mut Vec<(Rect, Hit)>) {
        let th = &self.theme;
        // En-tête triable : NOM / MODIFIÉ LE / TAILLE.
        let cols = list_columns(l.list.w);
        widgets::table_header(p, th, l.list.x, l.list.y, l.list.w, &cols, Some(widgets::TableSort {
            column: match self.sort {
                SortKey::Name => 0,
                SortKey::Date => 1,
                SortKey::Size => 2,
            },
            ascending: self.asc,
        }));

        // Erreur de lecture : message au lieu de la liste.
        if let Some(err) = &self.error {
            let t = yaor_ui::fit_text(p, err, (l.list.w - 24).max(1), 11, Weight::Regular);
            p.text(&t, l.list.x + 12, l.list.y + widgets::TABLE_HEADER_H + 12, 11, Weight::Regular, th.text_muted);
            return;
        }
        if self.entries.is_empty() {
            let msg = if self.filter.is_empty() {
                "Dossier vide"
            } else {
                "Aucun résultat"
            };
            p.text(msg, l.list.x + 12, l.list.y + widgets::TABLE_HEADER_H + 12, 11, Weight::Regular, th.text_muted);
            return;
        }

        // Rangées (défilement par rangées — palier 1).
        let vis = ((l.list.h - widgets::TABLE_HEADER_H) / ROW_H).max(0);
        let rows_y = l.list.y + widgets::TABLE_HEADER_H;
        let xs = widgets::table_col_x(l.list.x, &cols);
        for (i, e) in self.entries.iter().enumerate().skip(self.scroll_row).take(vis as usize) {
            let y = rows_y + (i - self.scroll_row) as i32 * ROW_H;
            let selected = self.selected == Some(i);
            if selected {
                p.fill_rect(Rect { x: l.list.x, y, w: l.list.w, h: ROW_H }, widgets::tint(th.accent, 0x1A));
                p.fill_rect(Rect { x: l.list.x, y: y + 4, w: 2, h: ROW_H - 8 }, th.accent);
            }
            // Icône dossier / fichier.
            p.icon(if e.is_dir { Icon::Folder } else { Icon::Document }, xs[0] + 10, y + (ROW_H - 14) / 2, 14, if e.is_dir { th.accent } else { th.text_gray });
            let name = yaor_ui::fit_text(p, &e.name, (cols[0].w - 34).max(1), 12, Weight::Regular);
            p.text(&name, xs[0] + 30, y + (ROW_H - 14) / 2, 12, Weight::Regular, th.text_fg);
            // Date (texte).
            let date = fmt_datetime(e.mtime);
            p.text(&date, xs[1] + 10, y + (ROW_H - 14) / 2, 12, Weight::Regular, th.text_gray);
            // Taille (chiffres tabulaires, alignés à droite).
            let size = fmt_size(e.size, e.is_dir);
            let sw = widgets::tabular_width(p, &size, 12, Weight::Regular);
            widgets::draw_tabular(p, &size, xs[2] + cols[2].w - 10 - sw, y + (ROW_H - 14) / 2, 12, Weight::Regular, th.text_gray);
            // Filet de séparation.
            p.fill_rect(Rect { x: l.list.x + 10, y: y + ROW_H - 1, w: l.list.w - 20, h: 1 }, widgets::hairline(0x0A));
            hits.push((Rect { x: l.list.x, y, w: l.list.w, h: ROW_H }, Hit::Row(i)));
        }

        // Piste de défilement (minimaliste : indicatif — palier 1).
        let max = self.max_scroll(vis as usize);
        if max > 0 {
            let track_h = l.list.h - widgets::TABLE_HEADER_H;
            let thumb_h = ((vis as f64 / (self.entries.len() as f64)) * track_h as f64).max(24.0) as i32;
            let thumb_y = l.list.y + widgets::TABLE_HEADER_H + (self.scroll_row as f64 / max as f64 * (track_h - thumb_h) as f64) as i32;
            p.fill_rect(Rect { x: l.list.x + l.list.w - 5, y: thumb_y, w: 3, h: thumb_h }, widgets::tint(th.text_muted, 0x40));
        }
    }

    fn paint_preview(&self, p: &mut dyn Painter, l: &Layout, hits: &mut Vec<(Rect, Hit)>) {
        let th = &self.theme;
        match self.preview() {
            None => {
                let t = "Aucun élément sélectionné";
                p.text(t, l.preview.x + 16, l.preview.y + 16, 11, Weight::Regular, th.text_muted);
            }
            Some(pv) => {
                let x = l.preview.x + 20;
                let name = yaor_ui::fit_text(p, &pv.name, (l.preview.w - 40).max(1), 14, Weight::Bold);
                p.text(&name, x, l.preview.y + 16, 14, Weight::Bold, th.text_fg);
                let mut y = l.preview.y + 44;
                p.fill_rect(Rect { x, y, w: l.preview.w - 40, h: 1 }, widgets::hairline(0x0A));
                y += 14;
                for (label, value) in [
                    ("Type", pv.kind.to_string()),
                    ("Éléments", pv.elements.map(|n| n.to_string()).unwrap_or_else(|| "—".into())),
                    ("Modifié", pv.mtime.clone()),
                    ("Taille", pv.size.clone()),
                ] {
                    p.text(label, x, y, 12, Weight::Regular, th.text_gray);
                    let v = yaor_ui::fit_text(p, &value, (l.preview.w - 160).max(1), 12, Weight::Regular);
                    p.text(&v, x + 100, y, 12, Weight::Regular, th.text_fg);
                    y += 22;
                }
                y += 8;
                p.text("Chemin", x, y, 12, Weight::Regular, th.text_gray);
                y += 18;
                let path = yaor_ui::fit_text(p, &pv.path, (l.preview.w - 40).max(1), 10, Weight::Regular);
                p.text(&path, x, y, 10, Weight::Regular, th.text_muted);
                // Bouton « Ouvrir » (dossiers uniquement — les fichiers
                // restent inertes au palier 1).
                if let Some(i) = self.selected {
                    if self.entries.get(i).map(|e| e.is_dir).unwrap_or(false) {
                        let bw = widgets::button_width("Ouvrir");
                        let r = Rect { x: l.preview.x + 20, y: l.preview.y + l.preview.h - 56, w: bw, h: widgets::BUTTON_H };
                        widgets::button(p, th, widgets::ButtonKind::Secondary, widgets::ButtonState::Rest, "Ouvrir", r.x, r.y);
                        hits.push((r, Hit::Open));
                    }
                }
            }
        }
    }

    fn paint_status(&self, p: &mut dyn Painter, l: &Layout) {
        let th = &self.theme;
        let t = self.status_text();
        p.text(&t, l.status.x + 12, l.status.y + 8, 11, Weight::Regular, th.text_gray);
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
                    widgets::MenuEntry::Row(widgets::MenuRow { label: "Nom", shortcut: "", checked: self.sort == SortKey::Name }),
                    widgets::MenuEntry::Row(widgets::MenuRow { label: "Modifié le", shortcut: "", checked: self.sort == SortKey::Date }),
                    widgets::MenuEntry::Row(widgets::MenuRow { label: "Taille", shortcut: "", checked: self.sort == SortKey::Size }),
                    widgets::MenuEntry::Sep,
                    widgets::MenuEntry::Row(widgets::MenuRow { label: "Croissant", shortcut: "", checked: self.asc }),
                    widgets::MenuEntry::Row(widgets::MenuRow { label: "Décroissant", shortcut: "", checked: !self.asc }),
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
                // Planche 06 : Ouvrir / Renommer / Propriétés / Supprimer.
                // « Modifier » (pas de rôle éditeur) et « Partager » (pas
                // de backend) : masqués tant qu'ils n'existent pas.
                let is_dir = self.entries.get(row).map(|e| e.is_dir).unwrap_or(false);
                let mut entries = Vec::new();
                let mut actions = Vec::new();
                if is_dir {
                    entries.push(widgets::MenuEntry::Row(widgets::MenuRow { label: "Ouvrir", shortcut: "", checked: false }));
                    actions.push(MenuItem::Ctx(CtxAction::Open));
                }
                entries.push(widgets::MenuEntry::Row(widgets::MenuRow { label: "Renommer…", shortcut: "", checked: false }));
                actions.push(MenuItem::Ctx(CtxAction::Rename));
                entries.push(widgets::MenuEntry::Row(widgets::MenuRow { label: "Propriétés…", shortcut: "", checked: false }));
                actions.push(MenuItem::Ctx(CtxAction::Properties));
                entries.push(widgets::MenuEntry::Row(widgets::MenuRow { label: "Supprimer…", shortcut: "", checked: false }));
                actions.push(MenuItem::Ctx(CtxAction::Delete));
                (entries, actions, 170)
            }
            MenuKind::New => (
                vec![
                    widgets::MenuEntry::Row(widgets::MenuRow { label: "Nouveau dossier", shortcut: "", checked: false }),
                    widgets::MenuEntry::Row(widgets::MenuRow { label: "Nouveau document", shortcut: "", checked: false }),
                ],
                vec![MenuItem::New(NewKind::Folder), MenuItem::New(NewKind::Document)],
                190,
            ),
        };
        let seps = entries.iter().filter(|e| matches!(e, widgets::MenuEntry::Sep)).count();
        let rows = entries.len() - seps;
        let mh = 2 * widgets::MENU_PAD + rows as i32 * widgets::MENU_ITEM_H + seps as i32 * 9;
        let x = ms.x.clamp(8, (w - mw - 8).max(8));
        let y = ms.y.clamp(8, (h - mh - 8).max(8));
        widgets::menu(p, th, x, y, mw, &entries, None);
        // Zones de clic des lignes (miroir de la mise en page du menu).
        let mut iy = y + widgets::MENU_PAD;
        for (e, a) in entries.iter().zip(actions.iter()) {
            match e {
                widgets::MenuEntry::Sep => iy += 9,
                widgets::MenuEntry::Row(_) => {
                    hits.push((
                        Rect { x: x + widgets::MENU_PAD, y: iy, w: mw - 2 * widgets::MENU_PAD, h: widgets::MENU_ITEM_H },
                        Hit::MenuItem(*a),
                    ));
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

        let (dw, dh, title, buttons): (i32, i32, &str, Vec<(&str, widgets::ButtonKind, DialogAction)>) = match dlg {
            Dialog::Rename { .. } => (
                380,
                170,
                "Renommer",
                vec![
                    ("Annuler", widgets::ButtonKind::Secondary, DialogAction::Cancel),
                    ("Renommer", widgets::ButtonKind::Primary, DialogAction::Go),
                ],
            ),
            Dialog::New { kind, .. } => (
                380,
                170,
                if matches!(kind, NewKind::Folder) { "Nouveau dossier" } else { "Nouveau document" },
                vec![
                    ("Annuler", widgets::ButtonKind::Secondary, DialogAction::Cancel),
                    ("Créer", widgets::ButtonKind::Primary, DialogAction::Go),
                ],
            ),
            Dialog::Delete { .. } => (
                380,
                180,
                "Supprimer ?",
                vec![
                    ("Annuler", widgets::ButtonKind::Secondary, DialogAction::Cancel),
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
                widgets::field(p, th, content.x, content.y, content.w, buffer, buffer.is_empty(), true, None);
                let cx = content.x + 11 + p.text_width(&buffer[..(*cursor).min(buffer.len())], 12, Weight::Regular);
                p.fill_rect(Rect { x: cx, y: content.y + 8, w: 1, h: widgets::FIELD_H - 16 }, th.accent);
            }
            Dialog::Delete { target } => {
                // « Cette action est définitive. « X » sera perdu. » (planche 09).
                let name = self.entries.get(*target).map(|e| e.name.as_str()).unwrap_or("?");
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
                    let elements = e.is_dir
                        .then(|| std::fs::read_dir(self.path.join(&e.name)).map(|rd| rd.count()).unwrap_or(0));
                    let mut y0 = content.y;
                    for (label, value) in [
                        ("Nom", e.name.clone()),
                        ("Type", type_of(e).to_string()),
                        ("Taille", fmt_size(e.size, e.is_dir)),
                        ("Modifié", fmt_datetime(e.mtime)),
                        ("Éléments", elements.map(|n| n.to_string()).unwrap_or_else(|| "—".into())),
                    ] {
                        p.text(label, content.x, y0, 12, Weight::Regular, th.text_gray);
                        let v = yaor_ui::fit_text(p, &value, (content.w - 120).max(1), 12, Weight::Regular);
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
    pub crumb: Rect,
    pub back: Rect,
    pub fwd: Rect,
    pub up: Rect,
    pub search: Rect,
    /// Bouton « Nouveau » (barre de commandes, à gauche — planche 06).
    pub new_btn: Rect,
    pub sort_btn: Rect,
    pub nav: Rect,
    pub list: Rect,
    pub preview: Rect,
    pub status: Rect,
}

pub fn layout(w: i32, h: i32) -> Layout {
    let crumb = Rect { x: 0, y: CMD_H, w, h: CRUMB_H };
    let body_y = CMD_H + CRUMB_H;
    let body_h = (h - body_y - STATUS_H).max(0);
    let nav_w = NAV_W.min(w);
    let nav = Rect { x: 0, y: body_y, w: nav_w, h: body_h };
    let preview_x = (w - PREVIEW_W).max(nav_w);
    let list = Rect { x: nav_w, y: body_y, w: (preview_x - nav_w).max(0), h: body_h };
    let preview = Rect { x: preview_x, y: body_y, w: (w - preview_x).max(0), h: body_h };
    let status = Rect { x: 0, y: h - STATUS_H, w, h: STATUS_H };
    let back = Rect { x: 12, y: crumb.y + (CRUMB_H - 20) / 2, w: 20, h: 20 };
    let fwd = Rect { x: 36, y: crumb.y + (CRUMB_H - 20) / 2, w: 20, h: 20 };
    let up = Rect { x: 60, y: crumb.y + (CRUMB_H - 20) / 2, w: 20, h: 20 };
    let search = Rect {
        x: w - SEARCH_W - 12,
        y: crumb.y + (CRUMB_H - SEARCH_H) / 2,
        w: SEARCH_W,
        h: SEARCH_H,
    };
    // « Nouveau » à gauche (planche 06 : 96 × 30 à (12,7)) ; la primitive
    // du socle porte sa hauteur (34) centrée dans la barre de 44.
    let new_btn = Rect { x: 12, y: (CMD_H - widgets::BUTTON_H) / 2, w: 96, h: widgets::BUTTON_H };
    let sort_btn = Rect { x: w - 12 - 80, y: (CMD_H - 30) / 2, w: 80, h: 30 };
    Layout { crumb, back, fwd, up, search, new_btn, sort_btn, nav, list, preview, status }
}

/// Colonnes de la liste : NOM (flexible), MODIFIÉ LE, TAILLE.
pub fn list_columns(list_w: i32) -> Vec<TableColumn<'static>> {
    let date = 150;
    let size = 90;
    let name = (list_w - date - size).max(120);
    vec![
        TableColumn { label: "NOM", w: name, numeric: false },
        TableColumn { label: "MODIFIÉ LE", w: date, numeric: false },
        TableColumn { label: "TAILLE", w: size, numeric: true },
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
    format!("{:02}/{:02}/{:04} {:02}:{:02}", d, m, y, secs / 3600, (secs % 3600) / 60)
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
                out.push(SideItem { label: label.to_string(), path: p, icon: Icon::Folder });
                break;
            }
        }
    }
    out.push(SideItem { label: "Ce PC".to_string(), path: PathBuf::from("/"), icon: Icon::Window });
    out
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/root"))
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
            Entry { name: "zele".into(), is_dir: false, size: 5, mtime: 1 },
            Entry { name: "blier".into(), is_dir: true, size: 0, mtime: 2 },
            Entry { name: "aaier".into(), is_dir: false, size: 9, mtime: 3 },
        ];
        sort_entries(&mut e, SortKey::Name, true);
        assert_eq!((e[0].name.as_str(), e[0].is_dir), ("blier", true), "dossier d'abord");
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
        let dir = Entry { name: "Captures".into(), is_dir: true, size: 0, mtime: 0 };
        assert_eq!(type_of(&dir), "Dossier");
        let img = Entry { name: "photo.png".into(), is_dir: false, size: 0, mtime: 0 };
        assert_eq!(type_of(&img), "Image");
        let doc = Entry { name: "notes.md".into(), is_dir: false, size: 0, mtime: 0 };
        assert_eq!(type_of(&doc), "Document");
        let other = Entry { name: "binaire".into(), is_dir: false, size: 0, mtime: 0 };
        assert_eq!(type_of(&other), "Fichier");
    }

    #[test]
    fn geometrie_de_la_planche() {
        let l = layout(1120, 680);
        assert_eq!(CMD_H, 44);
        assert_eq!(l.crumb.h, 34);
        assert_eq!(l.nav.w, 240);
        assert_eq!(l.preview.w, 280);
        assert_eq!(l.status.h, 28);
        assert_eq!(l.search.w, 300);
        assert_eq!(l.search.h, 26);
        // Le corps tient entre barres et état.
        assert_eq!(l.list.y, 44 + 34);
        assert!(l.list.y + l.list.h + 28 <= 680);
    }

    /// `YAOR_PREVIEW_DIR=/tmp/x cargo test -p yaor-explorateur apercu` :
    /// l'explorateur sur un dossier échantillon, pour la revue visuelle
    /// hors QEMU (même convention que yaor-dock / yaor-ui).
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
        let mut buf = vec![0u8; (w * h * 4) as usize];
        m.draw(&mut buf, w, h);

        // Zones peintes (fenêtre opaque) : volet de navigation à gauche,
        // contenu de liste au centre — les deux portent un alpha plein.
        let mid = ((h / 2) * w) as usize * 4;
        assert_eq!(buf[mid + 100 * 4 + 3], 255, "volet de navigation peint");
        assert_eq!(buf[mid + (w / 2) as usize * 4 + 3], 255, "liste peinte");

        let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
        for px in buf.chunks_exact(4) {
            out.extend_from_slice(&[px[2], px[1], px[0]]);
        }
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(format!("{dir}/explorateur.ppm"), out).unwrap();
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
        let root = std::env::temp_dir().join(format!("yaor-explor-p2-{}-{name}", std::process::id()));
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
        assert_eq!(m.selected, Some(m.entries.iter().position(|e| e.name == "docs").unwrap()));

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
            Some(MenuState { kind: MenuKind::Ctx(row), .. }) => {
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
