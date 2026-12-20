//! Moniteur système : CPU, mémoire, processus (tri, fin de processus).

use std::collections::HashMap;
use std::time::Duration;

use yaor_app::{App, Key, KeyInput, Pointer, Reply, Sizes, BTN_LEFT};
use yaor_ui::text::Weight;
use yaor_ui::{Painter, Rect, Theme};

#[derive(Debug, Clone, PartialEq)]
pub struct ProcStat {
    pub pid: i32,
    pub comm: String,
    pub state: char,
    pub ticks: u64,
    pub rss_pages: u64,
}

/// Analyse `/proc/<pid>/stat`. Le nom entre parenthèses peut contenir
/// espaces et parenthèses : on coupe à la DERNIÈRE « ) ».
pub fn parse_stat(s: &str) -> Option<ProcStat> {
    let open = s.find('(')?;
    let close = s.rfind(')')?;
    if close < open {
        return None;
    }
    let pid = s[..open].trim().parse().ok()?;
    let comm = s[open + 1..close].to_string();
    let rest: Vec<&str> = s[close + 1..].split_whitespace().collect();
    // rest[0] = état (champ 3) ; utime = champ 14 → rest[11] ; stime → rest[12] ; rss = champ 24 → rest[21]
    let state = rest.first()?.chars().next()?;
    let utime: u64 = rest.get(11)?.parse().ok()?;
    let stime: u64 = rest.get(12)?.parse().ok()?;
    let rss: i64 = rest.get(21)?.parse().ok()?;
    Some(ProcStat { pid, comm, state, ticks: utime + stime, rss_pages: rss.max(0) as u64 })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub pid: i32,
    pub name: String,
    pub state: char,
    pub cpu: f64,
    pub mem_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Cpu,
    Mem,
    Pid,
    Name,
}

pub fn read_procs() -> Vec<ProcStat> {
    let mut v = Vec::new();
    let Ok(rd) = std::fs::read_dir("/proc") else { return v };
    for e in rd.flatten() {
        let name = e.file_name();
        let Some(n) = name.to_str() else { continue };
        if !n.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Ok(s) = std::fs::read_to_string(e.path().join("stat")) {
            if let Some(p) = parse_stat(&s) {
                v.push(p);
            }
        }
    }
    v
}

/// % CPU d'un processus (100 % = un cœur plein) à partir de deux relevés.
pub fn cpu_pct(prev_ticks: u64, cur_ticks: u64, dtotal: u64, ncpu: usize) -> f64 {
    if dtotal == 0 {
        return 0.0;
    }
    cur_ticks.saturating_sub(prev_ticks) as f64 / dtotal as f64 * ncpu as f64 * 100.0
}

pub fn sort_rows(rows: &mut [Row], by: Sort) {
    match by {
        Sort::Cpu => rows.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap().then(b.mem_bytes.cmp(&a.mem_bytes))),
        Sort::Mem => rows.sort_by(|a, b| b.mem_bytes.cmp(&a.mem_bytes).then(a.pid.cmp(&b.pid))),
        Sort::Pid => rows.sort_by_key(|r| r.pid),
        Sort::Name => rows.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.pid.cmp(&b.pid))),
    }
}

pub fn human_bytes(b: u64) -> String {
    const U: [&str; 5] = ["o", "Ko", "Mo", "Go", "To"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} o")
    } else {
        format!("{v:.1} {}", U[i]).replace('.', ",")
    }
}

/// Refuse init (1), le noyau (0), soi-même et les pid invalides.
pub fn can_signal(pid: i32, me: i32) -> bool {
    pid > 1 && pid != me
}

const HISTORY: usize = 60;
const ROW_H: i32 = 26;
const HEAD: i32 = 148;
const LIST_HEAD: i32 = 28;

pub struct Monitor {
    pub rows: Vec<Row>,
    pub sort: Sort,
    pub selected: Option<i32>,
    pub scroll: usize,
    pub cpu_hist: Vec<f64>,
    pub mem_hist: Vec<f64>,
    pub mem: Option<yaor_sys::MemoryUsage>,
    pub message: String,
    prev_total: Option<(u64, u64)>,
    prev_ticks: HashMap<i32, u64>,
    ncpu: usize,
    page: u64,
    view_rows: usize,
}

impl Monitor {
    pub fn new() -> Monitor {
        // SAFETY : sysconf sans effet de bord.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) as u64;
        let mut m = Monitor {
            rows: Vec::new(),
            sort: Sort::Cpu,
            selected: None,
            scroll: 0,
            cpu_hist: Vec::new(),
            mem_hist: Vec::new(),
            mem: None,
            message: String::new(),
            prev_total: None,
            prev_ticks: HashMap::new(),
            ncpu: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
            page,
            view_rows: 12,
        };
        m.refresh();
        m
    }

    pub fn refresh(&mut self) {
        let total = yaor_sys::read_proc_stat();
        let dtotal = match (self.prev_total, total) {
            (Some(p), Some(c)) => c.1.saturating_sub(p.1),
            _ => 0,
        };
        if let (Some(p), Some(c)) = (self.prev_total, total) {
            let v = yaor_sys::cpu_percent(p, c).unwrap_or(0.0);
            push(&mut self.cpu_hist, v);
        }
        self.prev_total = total;
        self.mem = yaor_sys::read_memory();
        if let Some(m) = &self.mem {
            push(&mut self.mem_hist, m.percent);
        }
        let procs = read_procs();
        let mut next_ticks = HashMap::with_capacity(procs.len());
        self.rows = procs
            .iter()
            .map(|p| {
                next_ticks.insert(p.pid, p.ticks);
                let prev = self.prev_ticks.get(&p.pid).copied().unwrap_or(p.ticks);
                Row {
                    pid: p.pid,
                    name: p.comm.clone(),
                    state: p.state,
                    cpu: cpu_pct(prev, p.ticks, dtotal, self.ncpu),
                    mem_bytes: p.rss_pages * self.page,
                }
            })
            .collect();
        self.prev_ticks = next_ticks;
        sort_rows(&mut self.rows, self.sort);
        if let Some(s) = self.selected {
            if !self.rows.iter().any(|r| r.pid == s) {
                self.selected = None;
            }
        }
    }

    fn select_offset(&mut self, d: i32) {
        if self.rows.is_empty() {
            return;
        }
        let idx = self.selected.and_then(|s| self.rows.iter().position(|r| r.pid == s));
        let n = match idx {
            Some(i) => (i as i32 + d).clamp(0, self.rows.len() as i32 - 1) as usize,
            None => 0,
        };
        self.selected = Some(self.rows[n].pid);
        if n < self.scroll {
            self.scroll = n;
        } else if n >= self.scroll + self.view_rows {
            self.scroll = n + 1 - self.view_rows;
        }
    }

    pub fn terminate(&mut self, force: bool) {
        let Some(pid) = self.selected else { return };
        // SAFETY : getpid sans effet de bord.
        let me = unsafe { libc::getpid() };
        if !can_signal(pid, me) {
            self.message = "ce processus ne peut pas être arrêté ici".into();
            return;
        }
        let sig = if force { libc::SIGKILL } else { libc::SIGTERM };
        // SAFETY : signal vers un pid validé ci-dessus.
        let r = unsafe { libc::kill(pid, sig) };
        self.message = if r == 0 {
            format!("signal {} envoyé à {pid}", if force { "KILL" } else { "TERM" })
        } else {
            format!("échec : {}", std::io::Error::last_os_error())
        };
    }

    fn header_cells(w: i32) -> [(Sort, i32, &'static str); 4] {
        [(Sort::Name, 16, "Nom"), (Sort::Pid, w - 290, "PID"), (Sort::Cpu, w - 210, "% CPU"), (Sort::Mem, w - 120, "Mémoire")]
    }
}

impl Default for Monitor {
    fn default() -> Self {
        Monitor::new()
    }
}

fn push(v: &mut Vec<f64>, x: f64) {
    v.push(x.clamp(0.0, 100.0));
    if v.len() > HISTORY {
        v.remove(0);
    }
}

fn graph(p: &mut dyn Painter, r: Rect, hist: &[f64], color: u32, bg: u32) {
    p.fill_rrect(r, 10, bg);
    if hist.len() < 2 {
        return;
    }
    let step = (r.w - 8) as f64 / (HISTORY - 1) as f64;
    let x0 = r.x + r.w - 4 - ((hist.len() - 1) as f64 * step) as i32;
    for (i, v) in hist.iter().enumerate() {
        let hh = ((r.h - 8) as f64 * v / 100.0).round() as i32;
        let x = x0 + (i as f64 * step) as i32;
        p.fill_rect(Rect { x, y: r.y + r.h - 4 - hh, w: step.ceil() as i32, h: hh.max(1) }, color);
    }
}

impl App for Monitor {
    fn app_id(&self) -> &'static str {
        "yaor-monitor"
    }
    fn title(&self) -> String {
        "Moniteur système".into()
    }
    fn sizes(&self) -> Sizes {
        Sizes { min: (480, 400), pref: (720, 600) }
    }
    fn tick_interval(&self) -> Option<Duration> {
        Some(Duration::from_secs(1))
    }
    fn tick(&mut self) -> Reply {
        self.refresh();
        Reply::redraw()
    }

    fn paint(&mut self, p: &mut dyn Painter, th: &Theme, w: i32, h: i32) {
        self.view_rows = ((h - HEAD - LIST_HEAD - 30) / ROW_H).max(1) as usize;
        let half = (w - 36) / 2;
        let cpu_now = self.cpu_hist.last().copied().unwrap_or(0.0);
        let mem_now = self.mem.as_ref().map(|m| m.percent).unwrap_or(0.0);
        p.text("Processeur", 16, 14, 13, Weight::Regular, th.text_gray);
        p.text(&format!("{cpu_now:.0} %"), 16, 30, 22, Weight::Bold, th.text_fg);
        graph(p, Rect { x: 16, y: 62, w: half, h: 72 }, &self.cpu_hist, th.accent, th.surface_card);
        let x2 = 20 + half;
        p.text("Mémoire", x2, 14, 13, Weight::Regular, th.text_gray);
        let detail = self
            .mem
            .as_ref()
            .map(|m| format!("{} / {}", human_bytes(m.used_bytes), human_bytes(m.total_bytes)))
            .unwrap_or_default();
        p.text(&format!("{mem_now:.0} %"), x2, 30, 22, Weight::Bold, th.text_fg);
        let dw = p.text_width(&detail, 12, Weight::Regular);
        p.text(&detail, x2 + half - dw, 40, 12, Weight::Regular, th.text_muted);
        graph(p, Rect { x: x2, y: 62, w: half, h: 72 }, &self.mem_hist, th.accent_light, th.surface_card);

        // en-têtes triables
        p.fill_rect(Rect { x: 0, y: HEAD, w, h: LIST_HEAD }, th.surface);
        for (s, x, label) in Monitor::header_cells(w) {
            let on = s == self.sort;
            let t = label.to_string();
            p.text(&t, x, HEAD + 7, 12, if on { Weight::Bold } else { Weight::Regular }, if on { th.accent_light } else { th.text_gray });
            if on {
                let tw = p.text_width(&t, 12, Weight::Bold);
                p.fill_rect(Rect { x, y: HEAD + LIST_HEAD - 3, w: tw, h: 2 }, th.accent);
            }
        }
        let top = HEAD + LIST_HEAD;
        for i in 0..self.view_rows {
            let Some(r) = self.rows.get(self.scroll + i) else { break };
            let y = top + i as i32 * ROW_H;
            if Some(r.pid) == self.selected {
                p.fill_rect(Rect { x: 6, y, w: w - 12, h: ROW_H }, th.accent_deep);
            } else if i % 2 == 1 {
                p.fill_rect(Rect { x: 6, y, w: w - 12, h: ROW_H }, th.surface);
            }
            let name = yaor_ui::fit_text(p, &r.name, w - 320, 13, Weight::Regular);
            p.text(&name, 16, y + 5, 13, Weight::Regular, th.text_fg);
            p.text(&r.pid.to_string(), w - 290, y + 5, 13, Weight::Regular, th.text_gray);
            let c = if r.cpu >= 50.0 { th.warn } else { th.text_fg };
            p.text(&format!("{:.1}", r.cpu).replace('.', ","), w - 210, y + 5, 13, Weight::Regular, c);
            p.text(&human_bytes(r.mem_bytes), w - 120, y + 5, 13, Weight::Regular, th.text_fg);
        }
        p.fill_rect(Rect { x: 0, y: h - 28, w, h: 28 }, th.surface_elevated);
        let msg = if self.message.is_empty() {
            format!("{} processus · Suppr = arrêter · Maj+Suppr = forcer", self.rows.len())
        } else {
            self.message.clone()
        };
        p.text(&msg, 12, h - 21, 12, Weight::Regular, th.text_gray);
    }

    fn pointer(&mut self, e: Pointer, w: i32, _h: i32) -> Reply {
        match e {
            Pointer::Press { x, y, button } if button == BTN_LEFT => {
                if (HEAD..HEAD + LIST_HEAD).contains(&y) {
                    // l'en-tête le plus proche à gauche du clic
                    let mut best = None;
                    for (s, cx, _) in Monitor::header_cells(w) {
                        if x >= cx - 6 {
                            best = Some(s);
                        }
                    }
                    if let Some(s) = best {
                        self.sort = s;
                        sort_rows(&mut self.rows, s);
                        return Reply::redraw();
                    }
                } else if y >= HEAD + LIST_HEAD {
                    let i = self.scroll + ((y - HEAD - LIST_HEAD) / ROW_H) as usize;
                    if let Some(r) = self.rows.get(i) {
                        self.selected = Some(r.pid);
                        self.message.clear();
                        return Reply::redraw();
                    }
                }
                Reply::none()
            }
            Pointer::Scroll { dy, .. } => {
                let max = self.rows.len().saturating_sub(self.view_rows);
                let step = (dy / 20.0).round() as i64;
                self.scroll = (self.scroll as i64 + step.signum() * step.abs().max(1)).clamp(0, max as i64) as usize;
                Reply::redraw()
            }
            _ => Reply::none(),
        }
    }

    fn key(&mut self, k: KeyInput) -> Reply {
        match k.key {
            Key::Down => self.select_offset(1),
            Key::Up => self.select_offset(-1),
            Key::PageDown => self.select_offset(self.view_rows as i32),
            Key::PageUp => self.select_offset(-(self.view_rows as i32)),
            Key::Delete => self.terminate(k.shift),
            Key::F(5) => self.refresh(),
            Key::Char('q') if k.ctrl => return Reply { quit: true, ..Default::default() },
            Key::Char('c') if k.ctrl => {
                let t = self.selected.and_then(|s| self.rows.iter().find(|r| r.pid == s)).map(|r| format!("{} {}", r.pid, r.name));
                return Reply { copy: t, ..Default::default() };
            }
            _ => return Reply::none(),
        }
        Reply::redraw()
    }
}

pub fn main() -> std::process::ExitCode {
    yaor_app::run(Monitor::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyse_stat_avec_nom_pathologique() {
        let s = "1234 (my (weird) app) S 1 1234 1234 0 -1 4194304 100 0 0 0 150 50 0 0 20 0 1 0 5000 10000000 777 18446744073709551615 0 0 0 0 0 0 0 0 0 0 0 0 17 0 0 0 0 0 0";
        let p = parse_stat(s).unwrap();
        assert_eq!((p.pid, p.comm.as_str(), p.state), (1234, "my (weird) app", 'S'));
        assert_eq!(p.ticks, 200);
        assert_eq!(p.rss_pages, 777);
        assert!(parse_stat("garbage").is_none());
        assert!(parse_stat("1 (x) S 1").is_none());
    }

    #[test]
    fn lecture_reelle_de_proc_contient_ce_processus() {
        let me = std::process::id() as i32;
        let all = read_procs();
        assert!(all.iter().any(|p| p.pid == me), "le test doit se voir lui-même");
    }

    #[test]
    fn cpu_pour_cent() {
        // 4 cœurs, 100 ticks sur 400 → un cœur plein = 100 %
        assert!((cpu_pct(0, 100, 400, 4) - 100.0).abs() < 1e-9);
        assert_eq!(cpu_pct(10, 5, 400, 4), 0.0, "compteur qui recule");
        assert_eq!(cpu_pct(0, 100, 0, 4), 0.0);
    }

    #[test]
    fn tris() {
        let mk = |pid, n: &str, cpu, mem| Row { pid, name: n.into(), state: 'S', cpu, mem_bytes: mem };
        let mut v = vec![mk(3, "b", 1.0, 10), mk(1, "A", 9.0, 5), mk(2, "c", 1.0, 50)];
        sort_rows(&mut v, Sort::Cpu);
        assert_eq!(v.iter().map(|r| r.pid).collect::<Vec<_>>(), [1, 2, 3]);
        sort_rows(&mut v, Sort::Mem);
        assert_eq!(v[0].pid, 2);
        sort_rows(&mut v, Sort::Name);
        assert_eq!(v[0].name, "A");
        sort_rows(&mut v, Sort::Pid);
        assert_eq!(v[0].pid, 1);
    }

    #[test]
    fn unites() {
        assert_eq!(human_bytes(512), "512 o");
        assert_eq!(human_bytes(1536), "1,5 Ko");
        assert_eq!(human_bytes(3 * 1024 * 1024 * 1024), "3,0 Go");
    }

    #[test]
    fn garde_fous_des_signaux() {
        assert!(!can_signal(0, 99) && !can_signal(1, 99) && !can_signal(-5, 99));
        assert!(!can_signal(99, 99), "pas de suicide accidentel");
        assert!(can_signal(1000, 99));
    }

    #[test]
    fn arret_reel_d_un_processus_enfant() {
        let mut child = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let mut m = Monitor::new();
        m.selected = Some(child.id() as i32);
        m.terminate(false);
        let st = child.wait().unwrap();
        assert!(!st.success());
        assert!(m.message.contains("TERM"));
    }

    #[test]
    fn rafraichissement_et_selection_clavier() {
        let mut m = Monitor::new();
        m.refresh();
        assert!(!m.rows.is_empty());
        m.key(KeyInput::plain(Key::Down));
        let first = m.selected.unwrap();
        m.key(KeyInput::plain(Key::Down));
        assert_ne!(m.selected.unwrap(), first);
        m.key(KeyInput::plain(Key::Up));
        assert_eq!(m.selected.unwrap(), first);
    }

    #[test]
    fn clic_en_tete_change_le_tri() {
        let mut m = Monitor::new();
        m.pointer(Pointer::Press { x: 20, y: HEAD + 5, button: BTN_LEFT }, 720, 600);
        assert_eq!(m.sort, Sort::Name);
        m.pointer(Pointer::Press { x: 720 - 100, y: HEAD + 5, button: BTN_LEFT }, 720, 600);
        assert_eq!(m.sort, Sort::Mem);
    }
}
