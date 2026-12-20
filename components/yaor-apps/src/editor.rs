//! Éditeur de texte : tampon par lignes, sélection, copier/couper/coller,
//! annuler (instantanés), ouvrir/enregistrer, défilement.

use std::path::PathBuf;

use yaor_app::{App, Key, KeyInput, Pointer, Reply, Sizes, BTN_LEFT};
use yaor_ui::text::Weight;
use yaor_ui::{Painter, Rect, Theme};

const FS: u32 = 15;
const LH: i32 = 22;
const GUTTER: i32 = 52;
const TOP: i32 = 0;
const STATUS: i32 = 28;
const MAX_UNDO: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    pub row: usize,
    pub col: usize, // en caractères
}

#[derive(Debug, Clone, PartialEq)]
struct Snap {
    lines: Vec<String>,
    cur: Pos,
}

pub struct Editor {
    pub lines: Vec<String>,
    pub cur: Pos,
    pub anchor: Option<Pos>,
    pub scroll: usize,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub message: String,
    undo: Vec<Snap>,
    redo: Vec<Snap>,
    view_rows: usize,
    confirm_quit: bool,
}

fn byte_at(s: &str, col: usize) -> usize {
    s.char_indices().nth(col).map(|(i, _)| i).unwrap_or(s.len())
}

fn clen(s: &str) -> usize {
    s.chars().count()
}

impl Editor {
    pub fn new() -> Editor {
        Editor {
            lines: vec![String::new()],
            cur: Pos::default(),
            anchor: None,
            scroll: 0,
            path: None,
            dirty: false,
            message: String::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            view_rows: 20,
            confirm_quit: false,
        }
    }

    pub fn from_text(text: &str) -> Editor {
        let mut e = Editor::new();
        e.set_text(text);
        e
    }

    pub fn open(path: PathBuf) -> Editor {
        let mut e = Editor::new();
        match std::fs::read(&path) {
            Ok(b) => {
                e.set_text(&String::from_utf8_lossy(&b).replace("\r\n", "\n"));
                e.message = format!("{} ouvert", path.display());
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                e.message = "nouveau fichier".into();
            }
            Err(err) => e.message = format!("lecture impossible : {err}"),
        }
        e.path = Some(path);
        e
    }

    fn set_text(&mut self, text: &str) {
        self.lines = text.split('\n').map(str::to_string).collect();
        if self.lines.is_empty() {
            self.lines.push(String::new());
        }
        self.cur = Pos::default();
        self.anchor = None;
        self.dirty = false;
        self.undo.clear();
        self.redo.clear();
    }

    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    fn snap(&self) -> Snap {
        Snap { lines: self.lines.clone(), cur: self.cur }
    }

    fn checkpoint(&mut self) {
        let s = self.snap();
        if self.undo.last() != Some(&s) {
            self.undo.push(s);
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.dirty = true;
        self.confirm_quit = false;
    }

    pub fn undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            self.redo.push(self.snap());
            self.lines = s.lines;
            self.cur = s.cur;
            self.anchor = None;
            self.dirty = true;
        }
    }

    pub fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.undo.push(self.snap());
            self.lines = s.lines;
            self.cur = s.cur;
            self.anchor = None;
            self.dirty = true;
        }
    }

    fn clamp(&mut self) {
        self.cur.row = self.cur.row.min(self.lines.len() - 1);
        self.cur.col = self.cur.col.min(clen(&self.lines[self.cur.row]));
    }

    fn selection(&self) -> Option<(Pos, Pos)> {
        let a = self.anchor?;
        if a == self.cur {
            return None;
        }
        Some(if a < self.cur { (a, self.cur) } else { (self.cur, a) })
    }

    pub fn selected_text(&self) -> Option<String> {
        let (a, b) = self.selection()?;
        if a.row == b.row {
            let l = &self.lines[a.row];
            return Some(l[byte_at(l, a.col)..byte_at(l, b.col)].to_string());
        }
        let mut out = self.lines[a.row][byte_at(&self.lines[a.row], a.col)..].to_string();
        for r in a.row + 1..b.row {
            out.push('\n');
            out.push_str(&self.lines[r]);
        }
        out.push('\n');
        out.push_str(&self.lines[b.row][..byte_at(&self.lines[b.row], b.col)]);
        Some(out)
    }

    fn delete_selection(&mut self) -> bool {
        let Some((a, b)) = self.selection() else {
            self.anchor = None;
            return false;
        };
        let tail = self.lines[b.row][byte_at(&self.lines[b.row], b.col)..].to_string();
        let head = self.lines[a.row][..byte_at(&self.lines[a.row], a.col)].to_string();
        self.lines.splice(a.row..=b.row, [head + &tail]);
        self.cur = a;
        self.anchor = None;
        true
    }

    pub fn insert(&mut self, text: &str) {
        self.checkpoint();
        self.delete_selection();
        let row = self.cur.row;
        let at = byte_at(&self.lines[row], self.cur.col);
        let tail = self.lines[row].split_off(at);
        let mut parts = text.split('\n');
        self.lines[row].push_str(parts.next().unwrap_or(""));
        let mut r = row;
        for part in parts {
            r += 1;
            self.lines.insert(r, part.to_string());
        }
        self.cur = Pos { row: r, col: clen(&self.lines[r]) };
        self.lines[r].push_str(&tail);
    }

    fn backspace(&mut self) {
        self.checkpoint();
        if self.delete_selection() {
            return;
        }
        let Pos { row, col } = self.cur;
        if col > 0 {
            let l = &mut self.lines[row];
            let (s, e) = (byte_at(l, col - 1), byte_at(l, col));
            l.replace_range(s..e, "");
            self.cur.col -= 1;
        } else if row > 0 {
            let l = self.lines.remove(row);
            self.cur = Pos { row: row - 1, col: clen(&self.lines[row - 1]) };
            self.lines[row - 1].push_str(&l);
        }
    }

    fn delete(&mut self) {
        self.checkpoint();
        if self.delete_selection() {
            return;
        }
        let Pos { row, col } = self.cur;
        if col < clen(&self.lines[row]) {
            let l = &mut self.lines[row];
            let (s, e) = (byte_at(l, col), byte_at(l, col + 1));
            l.replace_range(s..e, "");
        } else if row + 1 < self.lines.len() {
            let n = self.lines.remove(row + 1);
            self.lines[row].push_str(&n);
        }
    }

    fn enter(&mut self) {
        // indentation reprise de la ligne courante
        let indent: String = self.lines[self.cur.row].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        self.insert(&format!("\n{indent}"));
    }

    fn word_left(&self, p: Pos) -> Pos {
        let mut p = p;
        if p.col == 0 {
            if p.row > 0 {
                p.row -= 1;
                p.col = clen(&self.lines[p.row]);
            }
            return p;
        }
        let cs: Vec<char> = self.lines[p.row].chars().collect();
        let mut c = p.col;
        while c > 0 && !cs[c - 1].is_alphanumeric() {
            c -= 1;
        }
        while c > 0 && cs[c - 1].is_alphanumeric() {
            c -= 1;
        }
        Pos { row: p.row, col: c }
    }

    fn word_right(&self, p: Pos) -> Pos {
        let cs: Vec<char> = self.lines[p.row].chars().collect();
        if p.col >= cs.len() {
            return if p.row + 1 < self.lines.len() { Pos { row: p.row + 1, col: 0 } } else { p };
        }
        let mut c = p.col;
        while c < cs.len() && !cs[c].is_alphanumeric() {
            c += 1;
        }
        while c < cs.len() && cs[c].is_alphanumeric() {
            c += 1;
        }
        Pos { row: p.row, col: c }
    }

    fn move_to(&mut self, p: Pos, extend: bool) {
        if extend {
            self.anchor.get_or_insert(self.cur);
        } else {
            self.anchor = None;
        }
        self.cur = p;
        self.clamp();
        self.reveal();
    }

    fn reveal(&mut self) {
        let rows = self.view_rows.max(1);
        if self.cur.row < self.scroll {
            self.scroll = self.cur.row;
        } else if self.cur.row >= self.scroll + rows {
            self.scroll = self.cur.row + 1 - rows;
        }
    }

    pub fn save(&mut self) -> Result<(), String> {
        let Some(path) = self.path.clone() else {
            return Err("aucun nom de fichier (lancez yaor-edit <fichier>)".into());
        };
        let mut data = self.text();
        if !data.ends_with('\n') {
            data.push('\n');
        }
        // écriture atomique : fichier temporaire voisin puis renommage
        let tmp = path.with_extension("yaor-tmp");
        std::fs::write(&tmp, data.as_bytes()).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            e.to_string()
        })?;
        self.dirty = false;
        Ok(())
    }

    fn title_now(&self) -> String {
        let name = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or("Sans titre".into());
        format!("{}{} — Éditeur", if self.dirty { "● " } else { "" }, name)
    }

    fn reply(&self) -> Reply {
        Reply { redraw: true, title: Some(self.title_now()), ..Default::default() }
    }

    fn pos_at(&self, x: i32, y: i32, p: Option<&dyn Painter>) -> Pos {
        let row = (self.scroll as i32 + (y - TOP).max(0) / LH) as usize;
        let row = row.min(self.lines.len() - 1);
        let line = &self.lines[row];
        let tx = (x - GUTTER - 8).max(0);
        let mut col = 0;
        if let Some(p) = p {
            let mut acc = String::new();
            for ch in line.chars() {
                acc.push(ch);
                let wch = p.text_width(&acc, FS, Weight::Regular);
                if wch - (p.text_width(&ch.to_string(), FS, Weight::Regular) / 2) >= tx {
                    break;
                }
                col += 1;
            }
        } else {
            col = (tx / 8) as usize;
        }
        Pos { row, col: col.min(clen(line)) }
    }
}

impl Default for Editor {
    fn default() -> Self {
        Editor::new()
    }
}

impl App for Editor {
    fn app_id(&self) -> &'static str {
        "yaor-edit"
    }
    fn title(&self) -> String {
        self.title_now()
    }
    fn sizes(&self) -> Sizes {
        Sizes { min: (360, 260), pref: (820, 560) }
    }

    fn resized(&mut self, _w: i32, h: i32) {
        self.view_rows = ((h - STATUS - TOP) / LH).max(1) as usize;
        self.reveal();
    }

    fn paint(&mut self, p: &mut dyn Painter, th: &Theme, w: i32, h: i32) {
        self.view_rows = ((h - STATUS - TOP) / LH).max(1) as usize;
        self.reveal();
        p.fill_rect(Rect { x: 0, y: 0, w: GUTTER, h: h - STATUS }, th.surface);
        let sel = self.selection();
        let text_w = w - GUTTER - 16;
        for i in 0..self.view_rows {
            let r = self.scroll + i;
            if r >= self.lines.len() {
                break;
            }
            let y = TOP + i as i32 * LH;
            let line = &self.lines[r];
            if r == self.cur.row {
                p.fill_rect(Rect { x: GUTTER, y, w: w - GUTTER, h: LH }, th.surface_card);
            }
            if let Some((a, b)) = sel {
                if r >= a.row && r <= b.row {
                    let c0 = if r == a.row { a.col } else { 0 };
                    let c1 = if r == b.row { b.col } else { clen(line) + 1 };
                    let pre: String = line.chars().take(c0).collect();
                    let mid: String = line.chars().skip(c0).take(c1.saturating_sub(c0)).collect();
                    let x = GUTTER + 8 + p.text_width(&pre, FS, Weight::Regular);
                    let mw = p.text_width(&mid, FS, Weight::Regular) + if c1 > clen(line) { 6 } else { 0 };
                    p.fill_rect(Rect { x, y, w: mw.max(2), h: LH }, th.accent_deep);
                }
            }
            let num = (r + 1).to_string();
            let nw = p.text_width(&num, 12, Weight::Regular);
            p.text(&num, GUTTER - 10 - nw, y + 5, 12, Weight::Regular, if r == self.cur.row { th.text_gray } else { th.text_muted });
            // ligne longue : on garde la fin visible autour du curseur
            let shown = if p.text_width(line, FS, Weight::Regular) > text_w && r == self.cur.row {
                let mut s: String = line.chars().take(self.cur.col).collect();
                while p.text_width(&s, FS, Weight::Regular) > text_w - 20 && !s.is_empty() {
                    s.remove(0);
                }
                s
            } else {
                yaor_ui::fit_text(p, line, text_w, FS, Weight::Regular)
            };
            p.text(&shown, GUTTER + 8, y + 3, FS, Weight::Regular, th.text_fg);
            if r == self.cur.row {
                let pre: String = if shown.chars().count() >= self.cur.col && !shown.ends_with('…') {
                    line.chars().take(self.cur.col).collect::<String>()
                } else {
                    shown.clone()
                };
                let pre = if p.text_width(line, FS, Weight::Regular) > text_w { shown.clone() } else { pre };
                let cx = GUTTER + 8 + p.text_width(&pre, FS, Weight::Regular);
                p.fill_rect(Rect { x: cx, y: y + 2, w: 2, h: LH - 4 }, th.accent);
            }
        }
        // barre d'état
        p.fill_rect(Rect { x: 0, y: h - STATUS, w, h: STATUS }, th.surface_elevated);
        let st = format!("Ln {}, Col {}   {} lignes", self.cur.row + 1, self.cur.col + 1, self.lines.len());
        p.text(&st, 12, h - STATUS + 7, 12, Weight::Regular, th.text_gray);
        let msg = if self.message.is_empty() {
            "Ctrl+S enregistrer · Ctrl+Z annuler · Ctrl+C/X/V".to_string()
        } else {
            self.message.clone()
        };
        let mw = p.text_width(&msg, 12, Weight::Regular);
        let col = if self.message.contains("impossible") { th.danger } else { th.text_muted };
        p.text(&msg, w - 12 - mw, h - STATUS + 7, 12, Weight::Regular, col);
    }

    fn pointer(&mut self, e: Pointer, _w: i32, _h: i32) -> Reply {
        match e {
            Pointer::Press { x, y, button } if button == BTN_LEFT => {
                let p = self.pos_at(x, y, None);
                self.cur = p;
                self.anchor = Some(p);
                Reply::redraw()
            }
            Pointer::Motion { x, y } if self.anchor.is_some() => {
                self.cur = self.pos_at(x, y, None);
                self.reveal();
                Reply::redraw()
            }
            Pointer::Release { .. } => {
                if self.anchor == Some(self.cur) {
                    self.anchor = None;
                }
                Reply::none()
            }
            Pointer::Scroll { dy, .. } => {
                let step = (dy / 20.0).round() as i64;
                let max = self.lines.len().saturating_sub(1) as i64;
                self.scroll = (self.scroll as i64 + step.signum() * step.abs().max(1)).clamp(0, max) as usize;
                Reply::redraw()
            }
            _ => Reply::none(),
        }
    }

    fn key(&mut self, k: KeyInput) -> Reply {
        self.message.clear();
        if k.ctrl {
            match k.key {
                Key::Char('s') => {
                    match self.save() {
                        Ok(()) => self.message = "enregistré".into(),
                        Err(e) => self.message = format!("enregistrement impossible : {e}"),
                    }
                }
                Key::Char('z') if k.shift => self.redo(),
                Key::Char('z') => self.undo(),
                Key::Char('y') => self.redo(),
                Key::Char('a') => {
                    self.anchor = Some(Pos::default());
                    let last = self.lines.len() - 1;
                    self.cur = Pos { row: last, col: clen(&self.lines[last]) };
                }
                Key::Char('c') => {
                    return Reply { copy: self.selected_text(), ..Default::default() };
                }
                Key::Char('x') => {
                    let t = self.selected_text();
                    if t.is_some() {
                        self.checkpoint();
                        self.delete_selection();
                    }
                    let mut r = self.reply();
                    r.copy = t;
                    return r;
                }
                Key::Char('v') => return Reply { want_paste: true, ..Default::default() },
                Key::Char('q') => {
                    if self.dirty && !self.confirm_quit {
                        self.confirm_quit = true;
                        self.message = "modifications non enregistrées — Ctrl+Q à nouveau pour quitter".into();
                        return Reply::redraw();
                    }
                    return Reply { quit: true, ..Default::default() };
                }
                Key::Left => {
                    let p = self.word_left(self.cur);
                    self.move_to(p, k.shift);
                }
                Key::Right => {
                    let p = self.word_right(self.cur);
                    self.move_to(p, k.shift);
                }
                Key::Home => self.move_to(Pos::default(), k.shift),
                Key::End => {
                    let last = self.lines.len() - 1;
                    self.move_to(Pos { row: last, col: clen(&self.lines[last]) }, k.shift);
                }
                _ => return Reply::none(),
            }
            return self.reply();
        }
        let Pos { row, col } = self.cur;
        match k.key {
            Key::Left => {
                let p = if col > 0 {
                    Pos { row, col: col - 1 }
                } else if row > 0 {
                    Pos { row: row - 1, col: clen(&self.lines[row - 1]) }
                } else {
                    self.cur
                };
                // une sélection non étendue se replie au bord gauche
                if !k.shift {
                    if let Some((a, _)) = self.selection() {
                        self.move_to(a, false);
                        return self.reply();
                    }
                }
                self.move_to(p, k.shift);
            }
            Key::Right => {
                let p = if col < clen(&self.lines[row]) {
                    Pos { row, col: col + 1 }
                } else if row + 1 < self.lines.len() {
                    Pos { row: row + 1, col: 0 }
                } else {
                    self.cur
                };
                if !k.shift {
                    if let Some((_, b)) = self.selection() {
                        self.move_to(b, false);
                        return self.reply();
                    }
                }
                self.move_to(p, k.shift);
            }
            Key::Up => self.move_to(Pos { row: row.saturating_sub(1), col }, k.shift),
            Key::Down => self.move_to(Pos { row: (row + 1).min(self.lines.len() - 1), col }, k.shift),
            Key::PageUp => self.move_to(Pos { row: row.saturating_sub(self.view_rows), col }, k.shift),
            Key::PageDown => self.move_to(Pos { row: (row + self.view_rows).min(self.lines.len() - 1), col }, k.shift),
            Key::Home => {
                // premier retour : début du texte indenté, second : colonne 0
                let first = self.lines[row].chars().take_while(|c| c.is_whitespace()).count();
                self.move_to(Pos { row, col: if col == first { 0 } else { first } }, k.shift)
            }
            Key::End => self.move_to(Pos { row, col: clen(&self.lines[row]) }, k.shift),
            Key::Enter => self.enter(),
            Key::Backspace => self.backspace(),
            Key::Delete => self.delete(),
            Key::Tab => self.insert("    "),
            Key::Escape => {
                self.anchor = None;
            }
            _ => {
                if let Some(c) = k.text() {
                    // frappes consécutives regroupées dans un même instantané
                    // d'annulation uniquement quand la dernière n'était pas un mot
                    if c == ' ' || self.undo.is_empty() || self.selection().is_some() {
                        self.insert(&c.to_string());
                    } else {
                        let before = self.snap();
                        self.insert(&c.to_string());
                        // fusion : si le dernier instantané ne diffère que d'un
                        // caractère de la même ligne, on garde le plus ancien
                        if let (Some(last), true) = (self.undo.last(), self.undo.len() >= 2) {
                            let prev = &self.undo[self.undo.len() - 2];
                            if last.cur.row == before.cur.row
                                && prev.cur.row == last.cur.row
                                && last.cur.col == prev.cur.col + 1
                                && last.lines.len() == prev.lines.len()
                                && c.is_alphanumeric()
                            {
                                self.undo.pop();
                            }
                        }
                    }
                } else {
                    return Reply::none();
                }
            }
        }
        self.reveal();
        self.reply()
    }

    fn paste(&mut self, text: &str) -> Reply {
        self.insert(text);
        self.reveal();
        self.reply()
    }
}

pub fn main() -> std::process::ExitCode {
    let ed = match std::env::args_os().nth(1) {
        Some(p) => Editor::open(PathBuf::from(p)),
        None => Editor::new(),
    };
    yaor_app::run(ed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typ(e: &mut Editor, s: &str) {
        for c in s.chars() {
            if c == '\n' {
                e.key(KeyInput::plain(Key::Enter));
            } else {
                e.key(KeyInput::plain(Key::Char(c)));
            }
        }
    }

    #[test]
    fn saisie_et_retour_ligne_avec_indentation() {
        let mut e = Editor::new();
        typ(&mut e, "  ab\ncd");
        assert_eq!(e.text(), "  ab\n  cd");
        assert_eq!(e.cur, Pos { row: 1, col: 4 });
    }

    #[test]
    fn caracteres_multioctets() {
        let mut e = Editor::from_text("été");
        e.cur.col = 2;
        e.key(KeyInput::plain(Key::Backspace));
        assert_eq!(e.text(), "éé");
        e.key(KeyInput::plain(Key::Char('€')));
        assert_eq!(e.text(), "é€é");
        e.key(KeyInput::plain(Key::Delete));
        assert_eq!(e.text(), "é€");
    }

    #[test]
    fn fusion_et_scission_de_lignes() {
        let mut e = Editor::from_text("ab\ncd");
        e.cur = Pos { row: 1, col: 0 };
        e.key(KeyInput::plain(Key::Backspace));
        assert_eq!(e.text(), "abcd");
        assert_eq!(e.cur, Pos { row: 0, col: 2 });
        e.key(KeyInput::plain(Key::Enter));
        assert_eq!(e.text(), "ab\ncd");
        e.cur = Pos { row: 0, col: 2 };
        e.key(KeyInput::plain(Key::Delete));
        assert_eq!(e.text(), "abcd");
    }

    #[test]
    fn selection_copier_couper_coller_multiligne() {
        let mut e = Editor::from_text("un\ndeux\ntrois");
        e.cur = Pos { row: 0, col: 1 };
        e.key(KeyInput { key: Key::Down, ctrl: false, shift: true, alt: false });
        e.key(KeyInput { key: Key::Down, ctrl: false, shift: true, alt: false });
        assert_eq!(e.selected_text().as_deref(), Some("n\ndeux\nt"));
        let r = e.key(KeyInput::ctrl('x'));
        assert_eq!(r.copy.as_deref(), Some("n\ndeux\nt"));
        assert_eq!(e.text(), "urois");
        e.paste("n\ndeux\nt");
        assert_eq!(e.text(), "un\ndeux\ntrois");
    }

    #[test]
    fn annuler_refaire() {
        let mut e = Editor::new();
        typ(&mut e, "bonjour monde");
        assert_eq!(e.text(), "bonjour monde");
        e.key(KeyInput::ctrl('z'));
        assert!(e.text().len() < "bonjour monde".len());
        let after = e.text();
        e.key(KeyInput::ctrl('y'));
        assert!(e.text().len() > after.len());
        for _ in 0..20 {
            e.key(KeyInput::ctrl('z'));
        }
        assert_eq!(e.text(), "");
    }

    #[test]
    fn deplacement_mots_et_debut_indente() {
        let mut e = Editor::from_text("  foo bar");
        e.cur.col = 9;
        e.key(KeyInput { key: Key::Left, ctrl: true, shift: false, alt: false });
        assert_eq!(e.cur.col, 6);
        e.key(KeyInput { key: Key::Left, ctrl: true, shift: false, alt: false });
        assert_eq!(e.cur.col, 2);
        e.cur.col = 5;
        e.key(KeyInput::plain(Key::Home));
        assert_eq!(e.cur.col, 2);
        e.key(KeyInput::plain(Key::Home));
        assert_eq!(e.cur.col, 0);
    }

    #[test]
    fn tout_selectionner_puis_remplacer() {
        let mut e = Editor::from_text("a\nb\nc");
        e.key(KeyInput::ctrl('a'));
        typ(&mut e, "x");
        assert_eq!(e.text(), "x");
    }

    #[test]
    fn enregistrement_atomique_et_relecture() {
        let dir = std::env::temp_dir().join(format!("yaor-edit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("t.txt");
        let mut e = Editor::open(f.clone());
        assert_eq!(e.message, "nouveau fichier");
        typ(&mut e, "salut\nmonde");
        assert!(e.dirty);
        e.key(KeyInput::ctrl('s'));
        assert!(!e.dirty);
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "salut\nmonde\n");
        assert!(!dir.join("t.yaor-tmp").exists());
        let e2 = Editor::open(f);
        assert_eq!(e2.lines, vec!["salut", "monde", ""]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn quitter_demande_confirmation_si_modifie() {
        let mut e = Editor::new();
        assert!(e.key(KeyInput::ctrl('q')).quit, "propre : quitte");
        typ(&mut e, "x");
        assert!(!e.key(KeyInput::ctrl('q')).quit);
        assert!(e.key(KeyInput::ctrl('q')).quit);
    }

    #[test]
    fn sans_fichier_l_enregistrement_echoue_proprement() {
        let mut e = Editor::new();
        typ(&mut e, "x");
        e.key(KeyInput::ctrl('s'));
        assert!(e.message.contains("impossible"));
        assert!(e.dirty);
    }

    #[test]
    fn defilement_suit_le_curseur() {
        let mut e = Editor::from_text(&"l\n".repeat(100));
        e.view_rows = 10;
        for _ in 0..30 {
            e.key(KeyInput::plain(Key::Down));
        }
        assert!(e.scroll >= 21 && e.scroll <= 30, "scroll {}", e.scroll);
        e.key(KeyInput::ctrl('a'));
        e.key(KeyInput { key: Key::Home, ctrl: true, shift: false, alt: false });
        assert_eq!(e.scroll, 0);
    }
}
