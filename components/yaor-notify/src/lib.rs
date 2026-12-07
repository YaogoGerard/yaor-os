//! Notifications du bureau YAOR : protocole, file de cartes, historique.
//!
//! Pur et testable : aucun accès Wayland ni socket ici (voir les binaires).

pub mod dbus;
pub mod ui;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

/// Urgence d'une notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Urgency {
    Low,
    Normal,
    /// Critique : traverse « ne pas déranger » et reste jusqu'au clic.
    Critical,
}

impl Urgency {
    fn code(self) -> &'static str {
        match self {
            Urgency::Low => "0",
            Urgency::Normal => "1",
            Urgency::Critical => "2",
        }
    }

    pub fn parse(s: &str) -> Option<Urgency> {
        match s.trim().to_ascii_lowercase().as_str() {
            "0" | "low" | "basse" => Some(Urgency::Low),
            "1" | "normal" | "normale" => Some(Urgency::Normal),
            "2" | "critical" | "critique" => Some(Urgency::Critical),
            _ => None,
        }
    }
}

/// Une notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub id: u64,
    /// Application émettrice (`yaor-files`…) : choisit l'icône de la carte.
    pub app: String,
    pub title: String,
    pub body: String,
    pub urgency: Urgency,
    /// Durée d'affichage en ms ; 0 = défaut selon l'urgence.
    pub timeout_ms: u32,
    /// Horodatage Unix en ms (posé par le démon à la réception).
    pub created_ms: u64,
}

impl Notification {
    pub fn new(app: &str, title: &str, body: &str) -> Notification {
        Notification {
            id: 0,
            app: app.to_string(),
            title: title.to_string(),
            body: body.to_string(),
            urgency: Urgency::Normal,
            timeout_ms: 0,
            created_ms: 0,
        }
    }

    /// Durée d'affichage effective (`None` = reste jusqu'au clic).
    pub fn effective_timeout(&self) -> Option<u64> {
        if self.urgency == Urgency::Critical && self.timeout_ms == 0 {
            return None;
        }
        Some(if self.timeout_ms > 0 {
            self.timeout_ms as u64
        } else if self.urgency == Urgency::Low {
            3_000
        } else {
            5_000
        })
    }
}

// --- protocole filaire ----------------------------------------------------------------

/// Séparateur de champs (US) ; jamais présent dans un champ (retiré).
const SEP: char = '\u{1f}';
const MAGIC: &str = "YN1";

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => {}
            c if c == SEP => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

fn unesc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => o.push('\n'),
                Some('\\') => o.push('\\'),
                Some(x) => {
                    o.push('\\');
                    o.push(x);
                }
                None => o.push('\\'),
            }
        } else {
            o.push(c);
        }
    }
    o
}

/// Encode une notification en UNE ligne (sans le `\n` final).
pub fn encode(n: &Notification) -> String {
    [
        MAGIC.to_string(),
        esc(&n.app),
        esc(&n.title),
        esc(&n.body),
        n.urgency.code().to_string(),
        n.timeout_ms.to_string(),
        n.created_ms.to_string(),
    ]
    .join(&SEP.to_string())
}

/// Décode une ligne ; erreur explicite sinon (jamais de panique).
pub fn decode(line: &str) -> Result<Notification, String> {
    let parts: Vec<&str> = line.trim_end_matches(['\n', '\r']).split(SEP).collect();
    if parts.first() != Some(&MAGIC) {
        return Err("ligne inconnue (magie YN1 absente)".to_string());
    }
    if parts.len() != 7 {
        return Err(format!("7 champs attendus, {} reçus", parts.len()));
    }
    Ok(Notification {
        id: 0,
        app: unesc(parts[1]),
        title: unesc(parts[2]),
        body: unesc(parts[3]),
        urgency: Urgency::parse(parts[4]).ok_or_else(|| format!("urgence invalide : {}", parts[4]))?,
        timeout_ms: parts[5].parse().map_err(|_| format!("délai invalide : {}", parts[5]))?,
        created_ms: parts[6].parse().map_err(|_| format!("horodatage invalide : {}", parts[6]))?,
    })
}

/// Chemin du socket du démon.
pub fn socket_path(dir: &Path) -> PathBuf {
    dir.join("notify.sock")
}

// --- file des cartes ----------------------------------------------------------------

/// Nombre maximal de cartes visibles ; les suivantes attendent.
pub const MAX_VISIBLE: usize = 4;

/// Une carte à l'écran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub n: Notification,
    /// Échéance (ms, même horloge que `now`) ; `None` = jusqu'au clic.
    pub expires: Option<u64>,
}

/// Résultat d'un `push`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pushed {
    pub id: u64,
    /// Vrai si une carte est apparue (faux : « ne pas déranger » ou file).
    pub shown: bool,
}

/// Gestionnaire de cartes : délais, file d'attente, « ne pas déranger ».
#[derive(Debug, Default)]
pub struct Center {
    toasts: Vec<Toast>,
    queue: VecDeque<Notification>,
    next_id: u64,
    pub dnd: bool,
}

impl Center {
    pub fn new() -> Center {
        Center { next_id: 1, ..Default::default() }
    }

    /// Reçoit une notification à l'instant `now` (ms).
    pub fn push(&mut self, mut n: Notification, now: u64) -> Pushed {
        let id = self.next_id;
        self.next_id += 1;
        n.id = id;
        self.insert(n, now)
    }

    /// Reçoit une notification avec un identifiant imposé par l'émetteur
    /// (D-Bus) : la réponse `Notify` doit rendre cet identifiant, et le canal
    /// YN1 partage le même espace pour que `CloseNotification` le retrouve.
    pub fn push_id(&mut self, id: u64, mut n: Notification, now: u64) -> Pushed {
        n.id = id;
        self.next_id = self.next_id.max(id.saturating_add(1));
        self.insert(n, now)
    }

    fn insert(&mut self, n: Notification, now: u64) -> Pushed {
        let id = n.id;
        if self.dnd && n.urgency != Urgency::Critical {
            return Pushed { id, shown: false };
        }
        if self.toasts.len() < MAX_VISIBLE {
            let expires = n.effective_timeout().map(|t| now + t);
            self.toasts.push(Toast { n, expires });
            Pushed { id, shown: true }
        } else {
            self.queue.push_back(n);
            Pushed { id, shown: false }
        }
    }

    fn promote(&mut self, now: u64) {
        while self.toasts.len() < MAX_VISIBLE {
            let Some(n) = self.queue.pop_front() else { break };
            let expires = n.effective_timeout().map(|t| now + t);
            self.toasts.push(Toast { n, expires });
        }
    }

    /// Retire les cartes échues et promeut la file. Rend les identifiants
    /// expirés, pour que le démon émette `NotificationClosed` (raison 1).
    pub fn expire(&mut self, now: u64) -> Vec<u64> {
        let mut expired = Vec::new();
        self.toasts.retain(|t| {
            let done = t.expires.is_some_and(|e| e <= now);
            if done {
                expired.push(t.n.id);
            }
            !done
        });
        self.promote(now);
        expired
    }

    /// Fait avancer l'horloge ; vrai si l'affichage a changé.
    pub fn tick(&mut self, now: u64) -> bool {
        let before: Vec<u64> = self.toasts.iter().map(|t| t.n.id).collect();
        self.expire(now);
        let after: Vec<u64> = self.toasts.iter().map(|t| t.n.id).collect();
        before != after
    }

    /// Ferme une carte (clic) ; vrai si elle existait.
    pub fn dismiss(&mut self, id: u64, now: u64) -> bool {
        let before = self.toasts.len();
        self.toasts.retain(|t| t.n.id != id);
        let ok = self.toasts.len() != before;
        if ok {
            self.promote(now);
        }
        ok
    }

    /// Retire une notification sans émettre de signal : carte visible et
    /// entrée en file (remplacement D-Bus, `CloseNotification`). Rend vrai
    /// si quelque chose a été retiré.
    pub fn forget(&mut self, id: u64, now: u64) -> bool {
        let toasts = self.toasts.len();
        let queue = self.queue.len();
        self.toasts.retain(|t| t.n.id != id);
        self.queue.retain(|n| n.id != id);
        let removed = self.toasts.len() != toasts || self.queue.len() != queue;
        if self.toasts.len() != toasts {
            self.promote(now);
        }
        removed
    }

    pub fn toasts(&self) -> &[Toast] {
        &self.toasts
    }

    pub fn queued(&self) -> usize {
        self.queue.len()
    }

    /// Prochaine échéance (pour dormir exactement jusque-là).
    pub fn next_deadline(&self) -> Option<u64> {
        self.toasts.iter().filter_map(|t| t.expires).min()
    }
}

// --- historique -----------------------------------------------------------------------

const HISTORY_MAX_LINES: usize = 200;
const HISTORY_KEEP: usize = 100;

fn history_path(dir: &Path) -> PathBuf {
    dir.join("history.log")
}

fn seen_path(dir: &Path) -> PathBuf {
    dir.join("seen")
}

fn read_lines(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .map(|s| s.lines().filter(|l| !l.is_empty()).map(|l| l.to_string()).collect())
        .unwrap_or_default()
}

fn read_seen(dir: &Path) -> usize {
    std::fs::read_to_string(seen_path(dir)).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

/// Ajoute une notification à l'historique (borné : au-delà de 200 lignes on
/// garde les 100 dernières et on décale le compteur « vu »).
pub fn append_history(dir: &Path, n: &Notification) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let path = history_path(dir);
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
    writeln!(f, "{}", encode(n))?;
    drop(f);
    let lines = read_lines(&path);
    if lines.len() > HISTORY_MAX_LINES {
        let dropped = lines.len() - HISTORY_KEEP;
        std::fs::write(&path, lines[dropped..].join("\n") + "\n")?;
        let seen = read_seen(dir).saturating_sub(dropped);
        std::fs::write(seen_path(dir), seen.to_string())?;
    }
    Ok(())
}

/// Les `max` dernières notifications, la plus récente d'abord.
pub fn read_history(dir: &Path, max: usize) -> Vec<Notification> {
    let mut v: Vec<Notification> = read_lines(&history_path(dir)).iter().filter_map(|l| decode(l).ok()).collect();
    v.reverse();
    v.truncate(max);
    v
}

/// Efface tout l'historique.
pub fn clear_history(dir: &Path) -> std::io::Result<()> {
    for p in [history_path(dir), seen_path(dir)] {
        match std::fs::remove_file(p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// Notifications arrivées depuis la dernière ouverture du centre.
pub fn unread_count(dir: &Path) -> usize {
    read_lines(&history_path(dir)).len().saturating_sub(read_seen(dir))
}

/// Marque tout l'historique comme vu.
pub fn mark_seen(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(seen_path(dir), read_lines(&history_path(dir)).len().to_string())
}

/// « il y a 5 min », « il y a 2 h »… depuis un horodatage en ms.
pub fn ago(now_ms: u64, then_ms: u64) -> String {
    let s = now_ms.saturating_sub(then_ms) / 1000;
    match s {
        0..=44 => "maintenant".to_string(),
        45..=3599 => format!("il y a {} min", (s / 60).max(1)),
        3600..=86_399 => format!("il y a {} h", s / 3600),
        _ => format!("il y a {} j", s / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("yaor-notify-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn n(title: &str) -> Notification {
        Notification::new("yaor-files", title, "corps")
    }

    #[test]
    fn protocole_aller_retour_avec_accents_sauts_et_barres() {
        let mut a = Notification::new("foot", "Téléchargé : 100 % ✓", "ligne 1\nligne 2 \\ fin");
        a.urgency = Urgency::Critical;
        a.timeout_ms = 7000;
        a.created_ms = 1_700_000_000_123;
        let b = decode(&encode(&a)).unwrap();
        assert_eq!(b, a);
        assert!(!encode(&a).contains('\n'), "une seule ligne");
    }

    #[test]
    fn decodage_refuse_proprement() {
        assert!(decode("").is_err());
        assert!(decode("YN2\u{1f}a\u{1f}b\u{1f}c\u{1f}1\u{1f}0\u{1f}0").is_err());
        assert!(decode("YN1\u{1f}a\u{1f}b").unwrap_err().contains("7 champs"));
        assert!(decode("YN1\u{1f}a\u{1f}b\u{1f}c\u{1f}9\u{1f}0\u{1f}0").unwrap_err().contains("urgence"));
        assert!(decode("YN1\u{1f}a\u{1f}b\u{1f}c\u{1f}1\u{1f}x\u{1f}0").unwrap_err().contains("délai"));
    }

    #[test]
    fn le_separateur_ne_peut_pas_casser_la_ligne() {
        let a = Notification::new("x", "a\u{1f}b", "c");
        let b = decode(&encode(&a)).unwrap();
        assert_eq!(b.title, "a b");
    }

    #[test]
    fn delais_par_urgence() {
        let mut x = n("t");
        assert_eq!(x.effective_timeout(), Some(5000));
        x.urgency = Urgency::Low;
        assert_eq!(x.effective_timeout(), Some(3000));
        x.urgency = Urgency::Critical;
        assert_eq!(x.effective_timeout(), None, "critique : jusqu'au clic");
        x.timeout_ms = 9000;
        assert_eq!(x.effective_timeout(), Some(9000), "délai explicite respecté");
    }

    #[test]
    fn cartes_expirent_et_la_file_avance() {
        let mut c = Center::new();
        for i in 0..6 {
            c.push(n(&format!("n{i}")), 1000);
        }
        assert_eq!(c.toasts().len(), MAX_VISIBLE);
        assert_eq!(c.queued(), 2);
        assert_eq!(c.next_deadline(), Some(6000));
        assert!(!c.tick(5999), "rien n'a expiré");
        assert!(c.tick(6000), "les 4 premières expirent, la file monte");
        assert_eq!(c.toasts().len(), 2);
        assert_eq!(c.queued(), 0);
        assert_eq!(c.toasts()[0].expires, Some(11_000), "délai compté depuis la promotion");
        assert!(c.tick(11_000));
        assert!(c.toasts().is_empty());
    }

    #[test]
    fn clic_ferme_une_carte_et_promeut_la_suivante() {
        let mut c = Center::new();
        let ids: Vec<u64> = (0..5).map(|i| c.push(n(&format!("n{i}")), 0).id).collect();
        assert_eq!(c.queued(), 1);
        assert!(c.dismiss(ids[1], 500));
        assert_eq!(c.toasts().len(), MAX_VISIBLE);
        assert_eq!(c.queued(), 0);
        assert!(!c.dismiss(999, 500), "id inconnu");
    }

    #[test]
    fn ne_pas_deranger_filtre_sauf_critique() {
        let mut c = Center::new();
        c.dnd = true;
        assert!(!c.push(n("calme"), 0).shown);
        let mut crit = n("urgent");
        crit.urgency = Urgency::Critical;
        assert!(c.push(crit, 0).shown);
        assert_eq!(c.toasts().len(), 1);
        assert_eq!(c.toasts()[0].expires, None, "reste jusqu'au clic");
    }

    #[test]
    fn identifiants_croissants() {
        let mut c = Center::new();
        let a = c.push(n("a"), 0).id;
        let b = c.push(n("b"), 0).id;
        assert!(b > a);
    }

    #[test]
    fn historique_ajout_lecture_non_lus_et_effacement() {
        let d = tmp("hist");
        assert_eq!(unread_count(&d), 0);
        for i in 0..3 {
            let mut x = n(&format!("h{i}"));
            x.created_ms = 1000 + i;
            append_history(&d, &x).unwrap();
        }
        assert_eq!(unread_count(&d), 3);
        let h = read_history(&d, 2);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].title, "h2", "la plus récente d'abord");
        mark_seen(&d).unwrap();
        assert_eq!(unread_count(&d), 0);
        append_history(&d, &n("h3")).unwrap();
        assert_eq!(unread_count(&d), 1);
        clear_history(&d).unwrap();
        assert!(read_history(&d, 10).is_empty());
        assert_eq!(unread_count(&d), 0);
        clear_history(&d).unwrap(); // idempotent
    }

    #[test]
    fn historique_borne_et_compteur_vu_decale() {
        let d = tmp("trim");
        for i in 0..201 {
            append_history(&d, &n(&format!("n{i}"))).unwrap();
            if i == 150 {
                mark_seen(&d).unwrap();
            }
        }
        let all = read_history(&d, 1000);
        assert_eq!(all.len(), HISTORY_KEEP, "borné à 100 après dépassement");
        assert_eq!(all[0].title, "n200");
        // 151 vus avant la coupe de 101 lignes : il reste 50 « vus » ; 100 - 50 = 50 non lus
        assert_eq!(unread_count(&d), 50);
    }

    #[test]
    fn horodatage_relatif() {
        assert_eq!(ago(10_000, 10_000), "maintenant");
        assert_eq!(ago(100_000, 10_000), "il y a 1 min");
        assert_eq!(ago(10_000 + 7_200_000, 10_000), "il y a 2 h");
        assert_eq!(ago(10_000 + 3 * 86_400_000, 10_000), "il y a 3 j");
        assert_eq!(ago(5, 10), "maintenant", "horloge à l'envers : pas de panique");
    }
}
