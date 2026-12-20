//! Grille + machine à états VT du terminal YAOR (PUR : testé sans
//! terminal, sans Wayland).
//!
//! Sous-ensemble VT100/xterm assumé (palier 1) :
//! - contrôles : CR, LF (avec défilement), BS, TAB (tabulations 8),
//!   BEL ignoré ;
//! - UTF-8 complet (accents, CJK — largeur 1 cellule, limitation
//!   consignée) ;
//! - CSI : curseur (A-D, E, F, G, d, H/f), effacements (J, K, X),
//!   insertion/suppression de lignes (L, M) et de cellules (@, P),
//!   SGR (0, 7, 22, 27, couleurs 16, 256, 38/48 étendues) ;
//! - OSC (titres…) : séquence avalée, jamais affichée ;
//! - écrans alternés (?1049 — `less`/`man`/`vim`) : état principal écarté
//!   (historique compris) puis restauré au retour ;
//! - MASQUÉS (règle YAOR) : régions de défilement (`r`), graisse.
//!
//! Palette : 16 couleurs + 256 (cube 6×6×6 + gris), fond/surbrillance
//! par défaut du bureau sombre (prises sur les planches 2026 :
//! `#17171D`, `#E85C4A`…).

/// Couleur par défaut du premier plan / du fond (planches 2026).
pub const DEFAULT_FG: u32 = 0xFF_E8E4DA;
pub const DEFAULT_BG: u32 = 0xFF_17171D;

/// Palette ANSI 16 (index 0-7 normales, 8-15 vives).
pub const PALETTE: [u32; 16] = [
    0xFF_4C5263,
    0xFF_E85C4A,
    0xFF_7FB25C,
    0xFF_E8B04A, // noir, rouge, vert, jaune
    0xFF_5B8DEF,
    0xFF_B07ADF,
    0xFF_4AB8C4,
    0xFF_C8C4BA, // bleu, magenta, cyan, blanc
    0xFF_6B7288,
    0xFF_FF7A66,
    0xFF_9CD077,
    0xFF_FFCC66, // vives
    0xFF_7AA5FF,
    0xFF_CC99FF,
    0xFF_66D9E6,
    0xFFF_2EEE4,
];

/// Couleurs du terminal : premier plan/fond par défaut, palette ANSI et
/// sélection. Valeurs d'usine = consts ci-dessus ; le Caméléon les remplace
/// (`set_colors`) par une palette accordée au thème, à chaud.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colors {
    pub fg: u32,
    pub bg: u32,
    pub palette: [u32; 16],
    pub selection: u32,
}

impl Colors {
    pub const DEFAULT: Colors = Colors {
        fg: DEFAULT_FG,
        bg: DEFAULT_BG,
        palette: PALETTE,
        selection: SELECTION_BG,
    };

    /// Palette dérivée d'un thème : fond/texte du thème, ANSI recalculées
    /// pour rester lisibles sur ce fond (clair ou sombre), sélection =
    /// fond teinté d'accent.
    pub fn from_theme(bg: u32, fg: u32, accent: u32, light: bool) -> Colors {
        Colors {
            fg,
            bg,
            palette: yaor_config::chameleon::ansi_palette(bg, fg, light),
            selection: yaor_ui::icons::mix(bg, accent, 0.38),
        }
    }

    /// Équivalent de `c` (couleur d'un ancien jeu) dans le nouveau jeu ;
    /// les couleurs hors palette (truecolor, cube 256) sont conservées.
    fn remap(&self, old: &Colors, c: u32) -> u32 {
        if c == old.fg {
            return self.fg;
        }
        if c == old.bg {
            return self.bg;
        }
        match old.palette.iter().position(|p| *p == c) {
            Some(i) => self.palette[i],
            None => c,
        }
    }
}

static COLORS: std::sync::RwLock<Colors> = std::sync::RwLock::new(Colors::DEFAULT);

/// Jeu de couleurs courant (copie).
pub fn colors() -> Colors {
    *COLORS.read().unwrap_or_else(|e| e.into_inner())
}

/// Remplace le jeu de couleurs courant (nouvelles cellules, SGR).
pub fn set_colors(c: Colors) {
    *COLORS.write().unwrap_or_else(|e| e.into_inner()) = c;
}

/// Capacity of the scrollback (number of lines pushed out from the top).
pub const HISTORY_MAX: usize = 2000;

/// Selection blue (planche palette — accent family).
pub const SELECTION_BG: u32 = 0xFF_2F57C4;

/// Une cellule : caractère + couleurs résolues (jamais de Option — le
/// défaut est une couleur de la palette).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub c: char,
    pub fg: u32,
    pub bg: u32,
    /// Surbrillance (SGR 7) : fg et bg échangent à l'affichage.
    pub inverse: bool,
}

impl Cell {
    fn blank() -> Cell {
        Cell {
            c: ' ',
            fg: colors().fg,
            bg: colors().bg,
            inverse: false,
        }
    }
}

/// Couleur 256 (cube 6×6×6 + 24 gris + 16 bases) — sous-ensemble
/// standard xterm-256.
pub fn color256(n: u32) -> u32 {
    match n {
        0..=15 => colors().palette[n as usize],
        16..=231 => {
            let n = n - 16;
            let r = n / 36;
            let g = (n / 6) % 6;
            let b = n % 6;
            let step = |v: u32| if v == 0 { 0 } else { 55 + v * 40 };
            0xFF_000000 | (step(r) << 16) | (step(g) << 8) | step(b)
        }
        _ => {
            // 232-255 : échelle de gris.
            let v = 8 + (n - 232) * 10;
            0xFF_000000 | (v << 16) | (v << 8) | v
        }
    }
}

/// La grille du terminal : la fenêtre visible (cells) + le défilement
/// (history — palier 2) + la sélection (coordonnées « document » :
/// 0 = première ligne de l'historique, les lignes de la fenêtre suivent).
#[derive(Debug, Clone)]
pub struct Grid {
    pub cols: usize,
    pub rows: usize,
    cells: Vec<Cell>,
    /// Lignes évacuées du haut (le défilement les pousse ici au lieu
    /// de les jeter).
    history: std::collections::VecDeque<Vec<Cell>>,
    /// Lignes de défilement au-dessus de la vue (0 = live).
    pub view_off: usize,
    /// Sélection : (ancre, focus) en coordonnées document (ligne,
    /// colonne) — triées à la lecture.
    sel: Option<((usize, usize), (usize, usize))>,
    /// Curseur (0,0 = haut-gauche).
    pub cx: usize,
    pub cy: usize,
    /// Attributs courants (SGR).
    pub fg: u32,
    pub bg: u32,
    pub inverse: bool,
    pub cursor_visible: bool,
    /// Curseur + attributs sauvegardés (ESC 7 / 8).
    saved: (usize, usize, u32, u32, bool),
    /// Écran alternatif (?1049 — `less`, `man`, `vim`) : l'état principal
    /// est MIS DE CÔTÉ (historique compris) et restauré au retour.
    alt: Option<AltState>,
}

/// L'état principal écarté par l'écran alternatif.
#[derive(Debug, Clone)]
struct AltState {
    cells: Vec<Cell>,
    history: std::collections::VecDeque<Vec<Cell>>,
    cx: usize,
    cy: usize,
    fg: u32,
    bg: u32,
    inverse: bool,
    saved: (usize, usize, u32, u32, bool),
}

impl Grid {
    pub fn new(cols: usize, rows: usize) -> Grid {
        let cols = cols.max(1);
        let rows = rows.max(1);
        Grid {
            cols,
            rows,
            cells: vec![Cell::blank(); cols * rows],
            history: std::collections::VecDeque::new(),
            view_off: 0,
            sel: None,
            cx: 0,
            cy: 0,
            fg: colors().fg,
            bg: colors().bg,
            inverse: false,
            cursor_visible: true,
            saved: (0, 0, colors().fg, colors().bg, false),
            alt: None,
        }
    }

    /// ?1049 h : entre dans l'écran alternatif (état principal écarté,
    /// grille neuve, curseur maison). Déjà dedans : no-op.
    pub fn alt_enter(&mut self) {
        if self.alt.is_some() {
            return;
        }
        self.alt = Some(AltState {
            cells: self.cells.clone(),
            history: self.history.clone(),
            cx: self.cx,
            cy: self.cy,
            fg: self.fg,
            bg: self.bg,
            inverse: self.inverse,
            saved: self.saved,
        });
        self.cells = vec![Cell::blank(); self.cols * self.rows];
        self.history.clear();
        self.view_off = 0;
        self.sel = None;
        self.cx = 0;
        self.cy = 0;
    }

    /// ?1049 l : sort de l'écran alternatif (état principal restauré).
    pub fn alt_exit(&mut self) {
        let Some(a) = self.alt.take() else { return };
        self.cells = a.cells;
        self.history = a.history;
        self.view_off = 0;
        self.sel = None;
        self.cx = a.cx;
        self.cy = a.cy;
        self.fg = a.fg;
        self.bg = a.bg;
        self.inverse = a.inverse;
        self.saved = a.saved;
    }

    pub fn cell(&self, x: usize, y: usize) -> Option<&Cell> {
        self.cells.get(y * self.cols + x)
    }

    fn put_blank(&mut self, x: usize, y: usize) {
        if let Some(c) = self.cells.get_mut(y * self.cols + x) {
            *c = Cell::blank();
        }
    }

    /// Dépose le caractère au curseur (retour à la ligne automatique).
    pub fn put(&mut self, c: char) {
        if self.cx >= self.cols {
            self.cx = 0;
            self.line_feed();
        }
        if let Some(cell) = self.cells.get_mut(self.cy * self.cols + self.cx) {
            *cell = Cell {
                c,
                fg: self.fg,
                bg: self.bg,
                inverse: self.inverse,
            };
        }
        self.cx += 1;
    }

    pub fn carriage_return(&mut self) {
        self.cx = 0;
    }

    /// LF : ligne suivante, défilement si on dépasse le bas.
    pub fn line_feed(&mut self) {
        if self.cy + 1 >= self.rows {
            self.scroll_up(1);
        } else {
            self.cy += 1;
        }
    }

    /// RI (ESC M) : ligne précédente, défilement vers le bas si haut.
    pub fn reverse_index(&mut self) {
        if self.cy == 0 {
            self.scroll_down(1);
        } else {
            self.cy -= 1;
        }
    }

    pub fn backspace(&mut self) {
        self.cx = self.cx.saturating_sub(1);
    }

    /// TAB : tabulation suivante (multiple de 8).
    pub fn tab(&mut self) {
        let next = (self.cx / 8 + 1) * 8;
        self.cx = next.min(self.cols.saturating_sub(1));
    }

    /// Défile d'une ligne vers le haut : la ligne évacuée rejoint
    /// l'historique (au lieu d'être jetée — palier 2).
    pub fn scroll_up(&mut self, n: usize) {
        for _ in 0..n {
            let row: Vec<Cell> = self.cells.drain(0..self.cols).collect();
            self.push_history(row);
            self.cells.extend(vec![Cell::blank(); self.cols]);
        }
    }

    /// Pousse une ligne dans l'historique : capacité bornée (débordement
    /// = sélection effacée, indices décalés — rare et honnête), et la vue
    /// défilée reste sur le MÊME contenu (le document grandit dessous).
    fn push_history(&mut self, row: Vec<Cell>) {
        if self.history.len() >= HISTORY_MAX {
            self.history.pop_front();
            self.sel = None;
        }
        self.history.push_back(row);
        if self.view_off > 0 {
            self.view_off = (self.view_off + 1).min(self.history.len());
        }
    }

    /// Ligne du document affichée à la y de la vue (historique si défilé,
    /// fenêtre sinon).
    pub fn doc_of(&self, y: usize) -> usize {
        self.history.len().saturating_sub(self.view_off) + y
    }

    /// La ligne affichée à la y de la vue (slice continue : historique
    /// ou fenêtre).
    pub fn view_row(&self, y: usize) -> Option<&[Cell]> {
        if self.view_off == 0 {
            return self.cells.get(y * self.cols..(y + 1) * self.cols);
        }
        let doc = self.doc_of(y);
        if doc < self.history.len() {
            self.history.get(doc).map(|r| r.as_slice())
        } else {
            let g = doc - self.history.len();
            self.cells.get(g * self.cols..(g + 1) * self.cols)
        }
    }

    /// Molette : `delta` > 0 = vers le contenu récent (view_off réduit).
    pub fn scroll_view(&mut self, delta: i32) {
        let max = self.history.len() as i32;
        self.view_off = (self.view_off as i32 - delta).clamp(0, max) as usize;
    }

    pub fn selection(&self) -> Option<((usize, usize), (usize, usize))> {
        self.sel
    }

    pub fn sel_set(&mut self, anchor: (usize, usize), focus: (usize, usize)) {
        self.sel = Some((anchor, focus));
    }

    pub fn sel_clear(&mut self) {
        self.sel = None;
    }

    /// La cellule (document, colonne) est-elle sélectionnée ?
    pub fn sel_has(&self, doc: usize, col: usize) -> bool {
        let Some((a, f)) = self.sel else { return false };
        let (s, e) = if a.0 < f.0 || (a.0 == f.0 && a.1 <= f.1) {
            (a, f)
        } else {
            (f, a)
        };
        if doc < s.0 || doc > e.0 {
            return false;
        }
        if doc == s.0 && doc == e.0 {
            return col >= s.1 && col <= e.1;
        }
        if doc == s.0 {
            return col >= s.1;
        }
        if doc == e.0 {
            return col <= e.1;
        }
        true
    }

    /// Texte de la sélection (une ligne par ligne du document, espaces
    /// de bord retranchés) — copy (Ctrl+Maj+C).
    pub fn sel_text(&self) -> Option<String> {
        let (a, f) = self.sel?;
        let (s, e) = if a.0 < f.0 || (a.0 == f.0 && a.1 <= f.1) {
            (a, f)
        } else {
            (f, a)
        };
        let mut out = String::new();
        for doc in s.0..=e.0 {
            let row: &[Cell] = if doc < self.history.len() {
                &self.history[doc]
            } else {
                let g = doc - self.history.len();
                &self.cells[g * self.cols..(g + 1) * self.cols]
            };
            let c0 = if doc == s.0 { s.1.min(row.len()) } else { 0 };
            let c1 = if doc == e.0 {
                (e.1 + 1).min(row.len())
            } else {
                row.len()
            };
            let line: String = row[c0..c1].iter().map(|c| c.c).collect();
            out.push_str(line.trim_end());
            out.push('\n');
        }
        Some(out)
    }

    pub fn scroll_down(&mut self, n: usize) {
        let n = n.min(self.rows);
        let row = self.cols;
        self.cells.drain((self.rows - n) * row..);
        let mut blank = vec![Cell::blank(); row * n];
        // Les nouvelles lignes en haut.
        self.cells.splice(0..0, blank.drain(..));
    }

    /// Effacement de ligne : 0 = jusqu'à la fin, 1 = du début, 2 = tout.
    pub fn erase_line(&mut self, mode: u32) {
        let from = match mode {
            0 => self.cx.min(self.cols.saturating_sub(1)),
            1 => 0,
            _ => 0,
        };
        let to = if mode == 1 {
            self.cx.min(self.cols)
        } else {
            self.cols
        };
        for x in from..to {
            self.put_blank(x, self.cy);
        }
    }

    /// Effacement de l'écran : 0 = curseur→fin, 1 = début→curseur,
    /// 2/3 = tout (+ curseur conservé).
    pub fn erase_display(&mut self, mode: u32) {
        match mode {
            0 => {
                self.erase_line(0);
                for y in (self.cy + 1)..self.rows {
                    for x in 0..self.cols {
                        self.put_blank(x, y);
                    }
                }
            }
            1 => {
                for x in 0..self.cx.min(self.cols) {
                    self.put_blank(x, self.cy);
                }
                for y in 0..self.cy {
                    for x in 0..self.cols {
                        self.put_blank(x, y);
                    }
                }
            }
            _ => {
                for c in self.cells.iter_mut() {
                    *c = Cell::blank();
                }
            }
        }
    }

    /// IL : n lignes vierges à la ligne du curseur (les suivantes sont
    /// repoussées vers le bas, celles du bas disparaissent). Position
    /// d'insertion bornée à la longueur après drain — sans Shift, une
    /// grande n avec le curseur bas faisait sortir `splice` des bornes
    /// (panique prouvée, revue 16/12/2026).
    pub fn insert_lines(&mut self, n: usize) {
        let n = n.min(self.rows);
        if n == 0 {
            return;
        }
        let row = self.cols;
        // Les n lignes du bas disparaissent…
        self.cells.drain((self.rows - n) * row..);
        // …et n vierges naissent au curseur (ou en fin si le curseur et
        // n débordent de la grille).
        let at = (self.cy * row).min(self.cells.len());
        self.cells.splice(at..at, vec![Cell::blank(); row * n]);
    }

    /// DL : n lignes supprimées à la ligne du curseur (les suivantes
    /// remontent, le bas se remplit de vierges). n borné comme IL.
    pub fn delete_lines(&mut self, n: usize) {
        let n = n.min(self.rows.saturating_sub(self.cy));
        if n == 0 {
            return;
        }
        let row = self.cols;
        let start = self.cy * row;
        self.cells.drain(start..start + row * n);
        self.cells.extend(vec![Cell::blank(); row * n]);
    }

    /// ICH : n cellules vierges au curseur (la droite est repoussée, le
    /// bord droit disparaît).
    pub fn insert_blanks(&mut self, n: usize) {
        let n = n.min(self.cols.saturating_sub(self.cx));
        if n == 0 {
            return;
        }
        let line = self.cy * self.cols;
        self.cells.drain(line + self.cols - n..line + self.cols);
        self.cells
            .splice(line + self.cx..line + self.cx, vec![Cell::blank(); n]);
    }

    /// DCH : n cellules supprimées au curseur (la droite remplit à
    /// gauche, le bord DROIT de la ligne se remplit de vierges). Sur la
    /// DERNIÈRE ligne, la place libérée est la fin du vecteur : on
    /// étend plutôt que d'insérer (sinon `splice` hors bornes — panique
    /// prouvée, revue 16/12/2026).
    pub fn delete_chars(&mut self, n: usize) {
        let n = n.min(self.cols.saturating_sub(self.cx));
        if n == 0 {
            return;
        }
        let line = self.cy * self.cols;
        let start = line + self.cx;
        self.cells.drain(start..start + n);
        if self.cy + 1 == self.rows {
            self.cells.extend(vec![Cell::blank(); n]);
        } else {
            self.cells.splice(
                line + self.cols - n..line + self.cols,
                vec![Cell::blank(); n],
            );
        }
    }

    /// Redimensionnement : le contenu est conservé en haut-gauche ; si
    /// la grille rétrécit, les lignes débordantes défilent.
    pub fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        let mut next = vec![Cell::blank(); cols * rows];
        let keep_rows = self.rows.min(rows);
        for y in 0..keep_rows {
            for x in 0..self.cols.min(cols) {
                next[y * cols + x] = self.cells[y * self.cols + x];
            }
        }
        self.cols = cols;
        self.rows = rows;
        self.cells = next;
        self.cx = self.cx.min(cols - 1);
        self.cy = self.cy.min(rows - 1);
        // La sélection peut désigner des cellules disparues (colonnes
        // coupées) — effacée, comme au débordement d'historique (sinon
        // `sel_text` tranche hors bornes — panique prouvée, revue
        // 16/12/2026).
        self.sel = None;
    }

    fn reset_attrs(&mut self) {
        self.fg = colors().fg;
        self.bg = colors().bg;
        self.inverse = false;
    }

    /// Change de jeu de couleurs à chaud : chaque cellule (vue, historique,
    /// écran principal mis de côté), le stylo courant et le curseur
    /// sauvegardé gardent leur *rôle* (fond, texte, ANSI n) dans le nouveau
    /// jeu — le contenu déjà affiché suit le thème.
    pub fn retheme(&mut self, old: &Colors, new: &Colors) {
        let m = |c: u32| new.remap(old, c);
        let fix = |cells: &mut [Cell]| {
            for c in cells {
                c.fg = m(c.fg);
                c.bg = m(c.bg);
            }
        };
        fix(&mut self.cells);
        for row in self.history.iter_mut() {
            fix(row);
        }
        self.fg = m(self.fg);
        self.bg = m(self.bg);
        self.saved.2 = m(self.saved.2);
        self.saved.3 = m(self.saved.3);
        if let Some(a) = self.alt.as_mut() {
            fix(&mut a.cells);
            for row in a.history.iter_mut() {
                fix(row);
            }
            a.fg = m(a.fg);
            a.bg = m(a.bg);
            a.saved.2 = m(a.saved.2);
            a.saved.3 = m(a.saved.3);
        }
    }
}

/// Paramètre n-ième d'une séquence CSI (zéro/absent = `default`).
fn param(params: &[u32], i: usize, default: u32) -> u32 {
    params
        .get(i)
        .copied()
        .filter(|&v| v != 0)
        .unwrap_or(default)
}

/// Machine à états : octets du PTY → [`Grid`].
#[derive(Debug, Clone)]
pub struct Vt {
    pub grid: Grid,
    state: State,
    params: Vec<u32>,
    cur: u32,
    has_param: bool,
    private: bool,
    utf8: Vec<u8>,
    /// Dans une OSC (titres…) : tout avaler jusqu'à BEL ou ESC \.
    osc: bool,
    /// Dans une OSC : le dernier octet était ESC (terminaison ST =
    /// ESC \ — les OSC modernes — tmux, shell, hyperlians — l'utilisent).
    osc_esc: bool,
    /// Le caractère suivant d'un désignateur de jeu (ESC ( B…).
    charset: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Ground,
    Esc,
    Csi,
}

impl Vt {
    pub fn new(cols: usize, rows: usize) -> Vt {
        Vt {
            grid: Grid::new(cols, rows),
            state: State::Ground,
            params: Vec::new(),
            cur: 0,
            has_param: false,
            private: false,
            utf8: Vec::new(),
            osc: false,
            osc_esc: false,
            charset: false,
        }
    }

    /// N octets de sortie du shell.
    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.feed_byte(b);
        }
    }

    fn feed_byte(&mut self, b: u8) {
        // OSC : avaler jusqu'à BEL ou ST (ESC \). Deux terminaisons :
        // BEL (classique) et ST (ESC \ — tmux, intégrations de shell,
        // hyperlians OSC 8). Sans la seconde, tout le flux suivant est
        // avalé définitivement (revue 16/12/2026).
        if self.osc {
            if b == 0x07 {
                self.osc = false;
            } else if self.osc_esc {
                self.osc_esc = false;
                if b == b'\\' {
                    self.osc = false;
                }
            } else if b == 0x1b {
                self.osc_esc = true;
            }
            return;
        }
        if self.charset {
            // Désignateur de jeu de caractères (ESC ( B) : une lettre.
            self.charset = false;
            return;
        }
        match self.state {
            State::Ground => self.ground(b),
            State::Esc => self.esc(b),
            State::Csi => self.csi(b),
        }
    }

    fn ground(&mut self, b: u8) {
        match b {
            0x1b => self.state = State::Esc,
            b'\n' => self.grid.line_feed(),
            b'\r' => self.grid.carriage_return(),
            0x08 => self.grid.backspace(),
            0x09 => self.grid.tab(),
            0x07 => {}        // BEL
            0x00..=0x1f => {} // autres contrôles ignorés
            _ => {
                // UTF-8 : on accumule, on décode quand complet.
                self.utf8.push(b);
                let whole = std::str::from_utf8(&self.utf8);
                match whole {
                    Ok(s) => {
                        if let Some(c) = s.chars().next() {
                            self.grid.put(c);
                        }
                        self.utf8.clear();
                    }
                    Err(e) if e.error_len().is_none() => {} // multi-octets : attendre
                    Err(_) => self.utf8.clear(),            // invalide : on repart propre
                }
            }
        }
    }

    fn esc(&mut self, b: u8) {
        // CSI : ESC [ — les paramètres suivent jusqu'au final.
        if b == b'[' {
            self.state = State::Csi;
            return;
        }
        self.state = State::Ground;
        match b {
            b'(' | b')' | b'*' | b'+' => self.charset = true,
            b'M' => self.grid.reverse_index(),
            b'D' => self.grid.line_feed(),
            b'E' => {
                self.grid.carriage_return();
                self.grid.line_feed();
            }
            b'7' => {
                let g = &self.grid;
                self.grid.saved = (g.cx, g.cy, g.fg, g.bg, g.inverse);
            }
            b'8' => {
                let (cx, cy, fg, bg, inv) = self.grid.saved;
                self.grid.cx = cx.min(self.grid.cols - 1);
                self.grid.cy = cy.min(self.grid.rows - 1);
                self.grid.fg = fg;
                self.grid.bg = bg;
                self.grid.inverse = inv;
            }
            b'c' => {
                // Reset complet.
                let (cols, rows) = (self.grid.cols, self.grid.rows);
                *self = Vt::new(cols, rows);
            }
            b']' => self.osc = true,
            _ => {}
        }
    }

    fn csi(&mut self, b: u8) {
        match b {
            b'?' => self.private = true,
            b'0'..=b'9' => {
                self.cur = self.cur.saturating_mul(10) + (b - b'0') as u32;
                self.has_param = true;
            }
            b';' => {
                self.params.push(std::mem::take(&mut self.cur));
                self.has_param = false;
            }
            0x20..=0x2f => {} // intermédiaires : ignorés
            0x40..=0x7e => {
                if self.has_param {
                    self.params.push(self.cur);
                }
                self.state = State::Ground;
                let private = self.private;
                let params = std::mem::take(&mut self.params);
                self.cur = 0;
                self.has_param = false;
                self.private = false;
                self.execute(b, &params, private);
            }
            _ => self.state = State::Ground,
        }
    }

    fn execute(&mut self, final_byte: u8, params: &[u32], private: bool) {
        let g = &mut self.grid;
        match final_byte {
            b'A' => g.cy = g.cy.saturating_sub(param(params, 0, 1) as usize),
            b'B' => g.cy = (g.cy + param(params, 0, 1) as usize).min(g.rows - 1),
            b'C' => g.cx = (g.cx + param(params, 0, 1) as usize).min(g.cols - 1),
            b'D' => g.cx = g.cx.saturating_sub(param(params, 0, 1) as usize),
            b'E' => {
                g.cx = 0;
                g.cy = (g.cy + param(params, 0, 1) as usize).min(g.rows - 1);
            }
            b'F' => {
                g.cx = 0;
                g.cy = g.cy.saturating_sub(param(params, 0, 1) as usize);
            }
            b'G' | b'`' => {
                g.cx = (param(params, 0, 1) as usize)
                    .saturating_sub(1)
                    .min(g.cols - 1)
            }
            b'd' => {
                g.cy = (param(params, 0, 1) as usize)
                    .saturating_sub(1)
                    .min(g.rows - 1)
            }
            b'H' | b'f' => {
                let row = param(params, 0, 1);
                let col = params.get(1).copied().unwrap_or(row);
                g.cy = (row as usize).saturating_sub(1).min(g.rows - 1);
                g.cx = (col as usize).saturating_sub(1).min(g.cols - 1);
            }
            b'J' => g.erase_display(params.first().copied().unwrap_or(0)),
            b'K' => g.erase_line(params.first().copied().unwrap_or(0)),
            b'X' => {
                // Effacement de cellules (X = Espaces).
                let n = param(params, 0, 1) as usize;
                for i in 0..n {
                    let x = g.cx + i;
                    if x < g.cols {
                        g.put_blank(x, g.cy);
                    }
                }
            }
            b'L' => g.insert_lines(param(params, 0, 1) as usize),
            b'M' => g.delete_lines(param(params, 0, 1) as usize),
            b'@' => g.insert_blanks(param(params, 0, 1) as usize),
            b'P' => g.delete_chars(param(params, 0, 1) as usize),
            b'm' => self.sgr(params),
            b'h' | b'l' => {
                if private {
                    let on = final_byte == b'h';
                    for &p in params {
                        match p {
                            25 => g.cursor_visible = on,
                            // Écran alternatif (less/man/vim) : l'état
                            // principal est écarté puis restauré.
                            1049 => {
                                if on {
                                    g.alt_enter();
                                } else {
                                    g.alt_exit();
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            // r (région), s/u (save/restore cursor), S/T (défilement) : masqués.
            _ => {}
        }
    }

    fn sgr(&mut self, params: &[u32]) {
        let g = &mut self.grid;
        if params.is_empty() {
            g.reset_attrs();
            return;
        }
        let mut i = 0;
        while i < params.len() {
            match params[i] {
                0 => g.reset_attrs(),
                1 | 22 => {} // graisse : masquée (pas de synthèse)
                7 => g.inverse = true,
                27 => g.inverse = false,
                30..=37 => g.fg = colors().palette[(params[i] - 30) as usize],
                39 => g.fg = colors().fg,
                40..=47 => g.bg = colors().palette[(params[i] - 40) as usize],
                49 => g.bg = colors().bg,
                90..=97 => g.fg = colors().palette[(params[i] - 90 + 8) as usize],
                100..=107 => g.bg = colors().palette[(params[i] - 100 + 8) as usize],
                38 | 48 if i + 1 < params.len() => {
                    // Étendue : 38;5;n (256) ou 38;2;r;g;b (couleur
                    // vraie — quantifiée 6×6×6 pour tenir dans color256).
                    let color = match (params[i + 1], params.get(2).copied()) {
                        (5, Some(n)) => Some(color256(n)),
                        (2, Some(_)) if i + 4 < params.len() => {
                            let r = params[i + 2];
                            let gg = params[i + 3];
                            let b = params[i + 4];
                            Some(color256(16 + (r / 44) * 36 + (gg / 44) * 6 + b / 44))
                        }
                        _ => None,
                    };
                    if let Some(c) = color {
                        if params[i] == 38 {
                            g.fg = c;
                        } else {
                            g.bg = c;
                        }
                        i += 4;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vt() -> Vt {
        Vt::new(10, 4)
    }

    #[test]
    fn texte_et_retour_ligne_auto() {
        let mut t = vt();
        t.feed(b"0123456789ABC"); // 13 caractères, 10 par ligne
        assert_eq!(t.grid.cell(0, 0).unwrap().c, '0');
        assert_eq!(t.grid.cell(9, 0).unwrap().c, '9');
        assert_eq!(t.grid.cell(0, 1).unwrap().c, 'A');
        assert_eq!(t.grid.cell(2, 1).unwrap().c, 'C');
        assert_eq!((t.grid.cx, t.grid.cy), (3, 1));
    }

    #[test]
    fn defilement_en_bas() {
        let mut t = vt();
        // \r\n : c'est ce qu'envoie un PTY (ONLCR) — LF seul laisserait
        // la colonne (comportement VT exact).
        for i in 0..6 {
            t.feed(format!("ligne{i}\r\n").as_bytes());
        }
        // Chaque \r\n défile d'une ligne : après 6 lignes sur 4, le
        // dernier \r\n défile encore (comportement PTY réel) — lignes
        // visibles : ligne3, ligne4, ligne5, vierge.
        assert_eq!(t.grid.cell(0, 0).unwrap().c, 'l', "ligne3 en haut");
        assert_eq!(t.grid.cell(5, 2).unwrap().c, '5', "ligne5 visible");
        assert_eq!(
            t.grid.cell(4, 3).unwrap().c,
            ' ',
            "dernier \r\n : défile une fois"
        );
    }

    #[test]
    fn controle_cr_bs_tab() {
        let mut t = vt();
        t.feed(b"ab\rz");
        assert_eq!(t.grid.cell(0, 0).unwrap().c, 'z', "CR écrase");
        t.feed(b"\x08\x08q");
        assert_eq!(t.grid.cell(0, 0).unwrap().c, 'q');
        t.feed(b"\tx");
        assert_eq!(t.grid.cell(8, 0).unwrap().c, 'x', "TAB → colonne 8");
    }

    #[test]
    fn csi_curseur_et_effacements() {
        let mut t = vt();
        t.feed(b"ABCDEFGH");
        t.feed(b"\x1b[1;1H"); // haut-gauche
        assert_eq!((t.grid.cx, t.grid.cy), (0, 0));
        t.feed(b"\x1b[2C"); // 2 colonnes à droite
        assert_eq!(t.grid.cx, 2);
        t.feed(b"\x1b[2J"); // tout effacer
        assert_eq!(t.grid.cell(5, 0).unwrap().c, ' ');
        assert_eq!((t.grid.cx, t.grid.cy), (2, 0), "curseur conservé");
        t.feed(b"\x1b[1;1H\x1b[K");
        t.feed(b"XYZ");
        // Curseur en colonne 2, EL 1 : du début au curseur effacé,
        // « Z » (après le curseur) est conservé.
        t.feed(b"\x1b[1;3H\x1b[1K");
        assert_eq!(t.grid.cell(0, 0).unwrap().c, ' ');
        assert_eq!(t.grid.cell(1, 0).unwrap().c, ' ');
        assert_eq!(t.grid.cell(2, 0).unwrap().c, 'Z');
    }

    #[test]
    fn sgr_couleurs_et_reset() {
        let mut t = vt();
        // Rouge, reset, vert (graisse 1 avalée), blanc vif — chaque
        // caractère suit l'attribut courant (le curseur ne bouge pas).
        t.feed(b"\x1b[31mR\x1b[0mW\x1b[1;32mV\x1b[97mw");
        assert_eq!(t.grid.cell(0, 0).unwrap().fg, PALETTE[1], "rouge");
        assert_eq!(t.grid.cell(1, 0).unwrap().fg, DEFAULT_FG, "reset");
        assert_eq!(
            t.grid.cell(2, 0).unwrap().fg,
            PALETTE[2],
            "vert (graisse ignorée)"
        );
        assert_eq!(t.grid.cell(3, 0).unwrap().fg, PALETTE[15], "blanc vif");
        t.feed(b"\n\r\x1b[44m\x1b[7mB");
        let c = t.grid.cell(0, 1).unwrap();
        assert!(c.inverse, "surbrillance");
        assert_eq!(c.bg, PALETTE[4]);
    }

    #[test]
    fn couleur_256_et_vraie_couleur() {
        assert_eq!(color256(1), PALETTE[1]);
        assert_eq!(color256(16), 0xFF_000000, "cube : noir");
        assert_eq!(color256(231), 0xFF_FF_FFFF, "cube : blanc");
        let mut t = vt();
        t.feed(b"\x1b[38;5;196mX");
        assert_eq!(t.grid.cell(0, 0).unwrap().fg, color256(196));
        t.feed(b"\x1b[38;2;255;0;0mY");
        // 255/44 = 5 → cube 16 + 5×36 = 196 (rouge).
        assert_eq!(
            t.grid.cell(1, 0).unwrap().fg,
            color256(16 + 5 * 36),
            "rouge vrai → cube"
        );
    }

    #[test]
    fn utf8_complet() {
        let mut t = vt();
        t.feed("éàü漢".as_bytes());
        assert_eq!(t.grid.cell(0, 0).unwrap().c, 'é');
        assert_eq!(t.grid.cell(3, 0).unwrap().c, '漢');
        // Multi-octets coupé en deux feed : assemblé.
        let mut t2 = vt();
        let bytes = "é".as_bytes();
        t2.feed(&bytes[..1]);
        t2.feed(&bytes[1..]);
        assert_eq!(t2.grid.cell(0, 0).unwrap().c, 'é');
    }

    #[test]
    fn osc_avalee() {
        let mut t = vt();
        // Titre xterm : ESC ] 0 ; texte BEL — rien ne s'affiche.
        t.feed(b"\x1b]0;yaor-terminal\x07AB");
        assert_eq!(t.grid.cell(0, 0).unwrap().c, 'A');
        assert_eq!(t.grid.cell(1, 0).unwrap().c, 'B');
    }

    #[test]
    fn osc_terminee_par_st() {
        let mut t = vt();
        // ST = ESC \ (tmux, shell modernes, hyperlians OSC 8) : sans
        // cette terminaison, TOUT le flux suivant était avalé
        // définitivement (revue 16/12/2026).
        t.feed(b"\x1b]0;titre\x1b\\CD");
        assert_eq!(t.grid.cell(0, 0).unwrap().c, 'C');
        assert_eq!(t.grid.cell(1, 0).unwrap().c, 'D');
        // OSC 8 (hyperlien) : ESC]8;;URL ESC\ texte (retour au début).
        t.feed(b"\x1b[1;1H\x1b]8;;http://x\x1b\\lien");
        let row: String = (0..4).map(|x| t.grid.cell(x, 0).unwrap().c).collect();
        assert_eq!(row, "lien");
    }

    #[test]
    fn bornes_csi_sans_panique() {
        // Les quatre paniques prouvées par la revue 16/12/2026 (harnais
        // sur la vraie grille) : IL/DL/DCH/ICH en bord de grille, et
        // sel_text après reduction de fenêtre.
        let mut t = vt(); // 10×4
        t.feed(b"\x1b[4;1H\x1b[2L"); // IL sur la dernière ligne
        t.feed(b"\x1b[4;1H\x1b[2M"); // DL sur la dernière ligne
        t.feed(b"\x1b[4;1H\x1b[2P"); // DCH sur la dernière ligne
        t.feed(b"\x1b[4;1H\x1b[2@"); // ICH sur la dernière ligne
                                     // Sélection puis reduction : sel_text ne doit plus panic.
        t.feed(b"ab");
        let doc = t.grid.doc_of(0);
        t.grid.sel_set((doc, 0), (doc, 1));
        t.grid.resize(2, 2);
        let _ = t.grid.sel_text();
        assert!(
            t.grid.selection().is_none(),
            "sélection effacée au redimensionnement"
        );
    }

    #[test]
    fn lignes_inserees_supprimees() {
        let mut t = vt();
        t.feed(b"un\r\ndeux\r\ntrois\x1b[1;1H");
        // IL 1 : une ligne vierge au curseur (haut) — « un » descend,
        // « trois » (dernière) chute.
        t.feed(b"\x1b[1L");
        assert_eq!(t.grid.cell(0, 0).unwrap().c, ' ', "ligne insérée vide");
        assert_eq!(t.grid.cell(0, 1).unwrap().c, 'u', "« un » descend");
        // DL 1 : la ligne du curseur disparaît — « un » remonte.
        t.feed(b"\x1b[1M");
        assert_eq!(t.grid.cell(0, 0).unwrap().c, 'u');
        assert_eq!(t.grid.cell(0, 1).unwrap().c, 'd', "« deux » remonte");
    }

    #[test]
    fn cellules_inserees_supprimees() {
        let mut t = vt();
        t.feed(b"abcde\x1b[1;1H");
        // ICH 2 : deux vierges au curseur — « cde » repoussé à droite
        // (le bord droit chute).
        t.feed(b"\x1b[2@");
        assert_eq!(t.grid.cell(0, 0).unwrap().c, ' ');
        assert_eq!(t.grid.cell(1, 0).unwrap().c, ' ');
        assert_eq!(t.grid.cell(2, 0).unwrap().c, 'a');
        // DCH 2 : les deux vierges au curseur disparaissent — « abcde »
        // remplit à gauche, le bord droit se remplit de vierges.
        t.feed(b"\x1b[2P");
        assert_eq!(t.grid.cell(0, 0).unwrap().c, 'a');
        assert_eq!(t.grid.cell(1, 0).unwrap().c, 'b');
        assert_eq!(t.grid.cell(4, 0).unwrap().c, 'e');
        assert_eq!(t.grid.cell(5, 0).unwrap().c, ' ');
    }

    #[test]
    fn resize_conserve_le_contenu() {
        let mut t = vt();
        t.feed(b"abc");
        t.grid.resize(20, 6);
        assert_eq!(t.grid.cell(0, 0).unwrap().c, 'a');
        assert_eq!((t.grid.cols, t.grid.rows), (20, 6));
        t.grid.resize(2, 2);
        assert_eq!(t.grid.cell(0, 0).unwrap().c, 'a');
        assert_eq!((t.grid.cols, t.grid.rows), (2, 2));
        assert!(t.grid.cx < 2 && t.grid.cy < 2, "curseur recadré");
    }

    #[test]
    fn historique_et_molette() {
        let mut t = vt();
        // 6 lignes sur 4 : l0..l2 dans l'historique, vue = l3,l4,l5, vierge.
        for i in 0..6 {
            t.feed(format!("ligne{i}\r\n").as_bytes());
        }
        assert_eq!(t.grid.view_off, 0);
        // Molette vers le haut : la vue remonte dans l'historique.
        t.grid.scroll_view(-3);
        assert_eq!(t.grid.view_off, 3);
        let row0: String = (0..10).map(|x| t.grid.view_row(0).unwrap()[x].c).collect();
        assert_eq!(row0.trim_end(), "ligne0", "première ligne du document");
        // Retour live.
        t.grid.scroll_view(3);
        assert_eq!(t.grid.view_off, 0);
        // Sortie pendant le défilement : la vue reste sur le MÊME
        // contenu (view_off suit la croissance).
        t.grid.scroll_view(-2);
        let before: String = (0..10).map(|x| t.grid.view_row(0).unwrap()[x].c).collect();
        t.feed(b"nouveau\r\n");
        assert_eq!(t.grid.view_off, 3, "la vue défilée suit");
        let after: String = (0..10).map(|x| t.grid.view_row(0).unwrap()[x].c).collect();
        assert_eq!(before, after, "même contenu affiché");
        // Bornes : au-delà du haut, rien ne bouge.
        t.grid.scroll_view(-999);
        assert!(t.grid.view_off <= 3 + 1);
    }

    #[test]
    fn selection_texte() {
        let mut t = vt();
        for i in 0..6 {
            t.feed(format!("ligne{i}\r\n").as_bytes());
        }
        // doc 0..2 = historique (ligne0..2), doc 3+ = fenêtre (ligne3+).
        t.grid.sel_set((3, 0), (3, 3));
        assert_eq!(
            t.grid.sel_text().unwrap(),
            "lign\n",
            "sélection intra-ligne"
        );
        assert!(t.grid.sel_has(3, 0) && t.grid.sel_has(3, 3));
        assert!(!t.grid.sel_has(3, 4), "hors sélection");
        // Traversée historique ↔ fenêtre.
        t.grid.sel_set((1, 0), (3, 3));
        assert_eq!(t.grid.sel_text().unwrap(), "ligne1\nligne2\nlign\n");
        // Ancre/focus inversés : même résultat.
        t.grid.sel_set((3, 3), (1, 0));
        assert_eq!(t.grid.sel_text().unwrap(), "ligne1\nligne2\nlign\n");
        t.grid.sel_clear();
        assert_eq!(t.grid.sel_text(), None);
    }

    #[test]
    fn ecran_alternatif() {
        let mut t = vt();
        t.feed(b"principal");
        // ?1049 h : grille neuve, curseur maison.
        t.feed(b"\x1b[?1049h");
        assert_eq!(t.grid.cell(0, 0).unwrap().c, ' ', "écran alternatif neuf");
        assert_eq!((t.grid.cx, t.grid.cy), (0, 0));
        t.feed(b"less-ish");
        // ?1049 l : l'état principal revient.
        t.feed(b"\x1b[?1049l");
        let row: String = (0..10).map(|x| t.grid.cell(x, 0).unwrap().c).collect();
        assert_eq!(row.trim_end(), "principal", "état restauré");
        // Déjà dedans : no-op (pas de perte en cascade).
        t.feed(b"\x1b[?1049h\x1b[?1049h");
        t.feed(b"\x1b[?1049l");
    }

    #[test]
    fn historique_survit_ecran_alternatif() {
        let mut t = vt();
        // 6 lignes sur 4 : historique = ligne0..2, vue = ligne3..5.
        for i in 0..6 {
            t.feed(format!("ligne{i}\r\n").as_bytes());
        }
        t.grid.scroll_view(-3);
        assert!(t.grid.view_off > 0, "vue défilée dans l'historique");
        // Aller-retour écran alternatif : l'historique est écarté puis
        // restauré ; la vue repart de zéro (honnête — la position de
        // défilement n'est pas restaurée).
        t.feed(b"\x1b[?1049h");
        assert_eq!(t.grid.view_off, 0, "l'écran alternatif repart de zéro");
        t.feed(b"\x1b[?1049l");
        t.grid.scroll_view(-3);
        let row0: String = (0..10).map(|x| t.grid.view_row(0).unwrap()[x].c).collect();
        assert_eq!(row0.trim_end(), "ligne0", "historique restauré");
    }

    #[test]
    fn curseur_masque() {
        let mut t = vt();
        t.feed(b"\x1b[?25l");
        assert!(!t.grid.cursor_visible);
        t.feed(b"\x1b[?25h");
        assert!(t.grid.cursor_visible);
    }
}

#[cfg(test)]
mod retheme_tests {
    use super::*;

    fn clair() -> Colors {
        Colors::from_theme(0xFFFBF8F3, 0xFF1B1712, 0xFFC2651C, true)
    }

    #[test]
    fn retheme_remappe_roles_et_garde_le_truecolor() {
        let (old, new) = (Colors::DEFAULT, clair());
        let mut g = Grid::new(4, 2);
        g.cells[0].fg = old.palette[1]; // rouge ANSI
        g.cells[1].bg = old.palette[4]; // fond bleu ANSI
        g.cells[2].fg = 0xFF_12_34_56; // truecolor : intact
        g.retheme(&old, &new);
        assert_eq!(g.cells[0].fg, new.palette[1]);
        assert_eq!(g.cells[1].bg, new.palette[4]);
        assert_eq!(g.cells[2].fg, 0xFF_12_34_56);
        assert_eq!(g.cells[3].bg, new.bg, "fond par défaut suit");
        assert_eq!(g.cells[3].fg, new.fg, "texte par défaut suit");
        assert_eq!((g.fg, g.bg), (new.fg, new.bg), "stylo courant");
        assert_eq!((g.saved.2, g.saved.3), (new.fg, new.bg));
    }

    #[test]
    fn retheme_couvre_historique_et_ecran_alterne() {
        let (old, new) = (Colors::DEFAULT, clair());
        let mut g = Grid::new(3, 2);
        g.history.push_back(vec![Cell::blank(); 3]);
        g.alt_enter();
        g.retheme(&old, &new);
        assert_eq!(g.history.iter().next(), None, "historique vidé en alt");
        g.alt_exit();
        assert_eq!(g.history[0][0].bg, new.bg, "historique de l'écran principal");
    }

    #[test]
    fn palette_derivee_distingue_les_couleurs() {
        let c = clair();
        assert_ne!(c.palette[1], c.palette[2]);
        assert!(yaor_config::chameleon::contrast(c.fg, c.bg) >= 7.0);
    }
}
