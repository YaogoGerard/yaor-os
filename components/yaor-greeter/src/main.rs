//! yaor-greeter — écran de connexion de la session YAOR (lot J3,
//! ADR-035 décisions D2/D3).
//!
//! Fenêtre yaor-app (D3 : fenêtre centrée, pas un démon greeter
//! dédié) : liste des utilisateurs de session (uid ≥ 1000, shell
//! réel), champ masqué, vérification PAM (crate [yaor_auth], service
//! `yaor-auth` — identité seule, pas de session : la session logind
//! est déjà ouverte par l'unité `yaor-session`, J4 la corrigera).
//!
//! # Séquence de succès
//!
//! 1. fichier done (`$XDG_RUNTIME_DIR/yaor-greeter-done`) — le
//!    lanceur du compositor en sort (mode greeter levé) ;
//! 2. réveil du compositor (SIGHUP — `yaor_config::hup`) : **d'abord**
//!    — la session s'ouvre sans attendre le trousseau ;
//! 3. ouverture du trousseau avec le secret (`UnlockWithSecret` via
//!    D-Bus — le démon re-vérifie PAM, **jamais de contournement**),
//!    tentative **bornée à 5 s** : meilleur-effort — un appel suspendu
//!    (démon lent, activation) ne bloque jamais la session ;
//! 4. sortie.
//!
//! **Le secret ne transite jamais par argv, l'environnement ni les
//! journaux** (décision C ADR-035) : saisie GUI → fil interne → PAM →
//! D-Bus → effacement.
//!
//! Échap ne ferme jamais l'écran de connexion : c'est la porte de la
//! session (un essai annulé remet simplement le champ à zéro). Un
//! greeter mort sans fichier done est relancé par le lanceur du
//! compositor (récolte, toutes les 5 s).

use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use yaor_app::{App, Key, KeyInput, Pointer, Reply, Sizes, BTN_LEFT};
use yaor_ui::text::Weight;
use yaor_ui::widgets::{self, ButtonKind, ButtonState};
use yaor_ui::{Painter, Rect, Theme};

// ---------------------------------------------------------------------------
// Utilisateurs de session (/etc/passwd)
// ---------------------------------------------------------------------------

/// Utilisateur de session (extrait de `/etc/passwd`).
struct UserEntry {
    name: String,
    /// Commentaire (gecos) — nom lisible affiché en métadonnée.
    comment: String,
}

/// Shells qui ne représentent pas un utilisateur de session.
const NON_SHELLS: [&str; 5] = [
    "/usr/sbin/nologin",
    "/sbin/nologin",
    "/bin/false",
    "/usr/bin/false",
    "/bin/sync",
];

/// Analyse le contenu de `/etc/passwd` : utilisateurs de session
/// (uid ≥ 1000, shell réel), triés par nom. Pure — testable.
fn parse_passwd(content: &str) -> Vec<UserEntry> {
    let mut users: Vec<UserEntry> = Vec::new();
    for line in content.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        if fields.len() < 7 {
            continue;
        }
        let uid: u32 = match fields[2].parse() {
            Ok(u) => u,
            Err(_) => continue,
        };
        let shell = fields[6];
        if uid < 1000 || NON_SHELLS.contains(&shell) {
            continue;
        }
        users.push(UserEntry {
            name: fields[0].to_string(),
            comment: fields[4].to_string(),
        });
    }
    users.sort_by(|a, b| a.name.cmp(&b.name));
    users
}

/// Liste les utilisateurs de session (lire `/etc/passwd` ; vide si
/// illisible — l'app refuse alors de démarrer).
fn list_users() -> Vec<UserEntry> {
    match std::fs::read_to_string("/etc/passwd") {
        Ok(content) => parse_passwd(&content),
        Err(err) => {
            eprintln!("yaor-greeter : /etc/passwd illisible : {err}");
            Vec::new()
        }
    }
}

// ---------------------------------------------------------------------------
// Géométrie du dialogue (pure — partagée par paint et pointer)
// ---------------------------------------------------------------------------

struct Layout {
    title: Rect,
    /// Ordonnée de la première ligne d'utilisateur.
    list_y: i32,
    /// Nombre de lignes affichables (la liste ne déborde jamais sur le
    /// champ ; au-delà, seules les premières sont atteignables).
    rows: usize,
    field: Rect,
    note: Rect,
    ok: Rect,
}

/// Taille de l'horloge : proportionnée à la fenêtre, bornée.
fn clock_size(h: i32) -> u32 {
    ((h / 12).clamp(36, 64)) as u32
}

/// Ordonnée où commence la zone « titre + liste » : sous l'horloge et
/// la date (calculées par paint avec les mêmes constantes).
fn top_zone(h: i32) -> i32 {
    28 + yaor_ui::text::text_height(clock_size(h)) + 4 + yaor_ui::text::text_height(14) + 18
}

fn layout(w: i32, h: i32, count: usize, top: i32) -> Layout {
    const PAD: i32 = 28;
    const GAP: i32 = 12;
    let inner_w = (w - 2 * PAD).max(1);
    let btn_h = widgets::BUTTON_H;
    let ok_w = widgets::button_width("Connexion");
    let ok = Rect { x: w - PAD - ok_w, y: h - PAD - btn_h, w: ok_w, h: btn_h };
    let note_h = yaor_ui::text::text_height(11);
    let note = Rect { x: PAD, y: ok.y - GAP - note_h, w: inner_w, h: note_h };
    let field = Rect { x: PAD, y: note.y - GAP - widgets::FIELD_H, w: inner_w, h: widgets::FIELD_H };
    let title_h = yaor_ui::text::text_height(16);
    let title = Rect { x: PAD, y: top, w: inner_w, h: title_h };
    let list_y = title.y + title_h + 8;
    // La liste tient entre le titre et le champ (jamais de chevauchement).
    let room = (field.y - GAP - list_y).max(widgets::LIST_ROW_H);
    let rows = count.min((room / widgets::LIST_ROW_H) as usize);
    Layout { title, list_y, rows, field, note, ok }
}

fn inside(r: Rect, x: i32, y: i32) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}

// ---------------------------------------------------------------------------
// Dialogue
// ---------------------------------------------------------------------------

/// Dialogue de connexion (App yaor-app).
struct GreeterDialog {
    users: Vec<UserEntry>,
    /// Indice de l'utilisateur sélectionné.
    selected: usize,
    /// Saisie masquée — jamais journalisée.
    input: String,
    /// Dernière erreur (français).
    error: Option<String>,
    /// Séquence de connexion en cours (fil dédié : PAM + D-Bus + SIGHUP).
    checking: bool,
    /// Canal du résultat (rien tant que la séquence court).
    result_rx: Option<Receiver<Result<(), String>>>,
}

impl GreeterDialog {
    fn new(users: Vec<UserEntry>) -> Self {
        Self {
            users,
            selected: 0,
            input: String::new(),
            error: None,
            checking: false,
            result_rx: None,
        }
    }

    fn move_selection(&mut self, delta: i32) -> Reply {
        if self.users.is_empty() {
            return Reply::none();
        }
        let n = self.users.len() as i32;
        let next = (self.selected as i32 + delta).rem_euclid(n) as usize;
        if next == self.selected {
            return Reply::none();
        }
        self.selected = next;
        self.input.clear();
        self.error = None;
        Reply::redraw()
    }

    /// Soumission : PAM + ouverture de session sur un fil dédié
    /// (libpam et D-Bus sont bloquants — jamais sur la boucle
    /// Wayland). Le secret ne voyage que par la fermeture
    /// (Arc+Mutex : le fil est `'static + Send`, la copie du fil est
    /// effacée au mieux après usage).
    fn submit(&mut self) -> Reply {
        if self.checking {
            return Reply::none();
        }
        let Some(user) = self.users.get(self.selected) else {
            return Reply::none();
        };
        if self.input.is_empty() {
            return Reply::none();
        }
        let (tx, rx) = mpsc::channel();
        let user_name = user.name.clone();
        let secret = std::sync::Arc::new(std::sync::Mutex::new(self.input.clone()));
        self.checking = true;
        self.result_rx = Some(rx);
        thread::spawn(move || {
            // 1. Vérification PAM (service yaor-auth — identité seule,
            //    pas de session : la session logind est déjà ouverte).
            let pam = {
                let secret_c = std::sync::Arc::clone(&secret);
                yaor_auth::authenticate(
                    yaor_auth::policy::SERVICE_AUTH,
                    &user_name,
                    move |message| {
                        match message.kind {
                            // Le mot de passe capturé par la GUI : rendu
                            // tel quel à la conversation PAM.
                            yaor_auth::conversation::MessageKind::PromptHidden => {
                                let guard = secret_c.lock().unwrap_or_else(|e| e.into_inner());
                                Some(guard.clone())
                            }
                            // Toute invite visible annulerait proprement.
                            _ => None,
                        }
                    },
                )
            };
            if let Err(failure) = pam {
                // Échec : la copie du fil est effacée, l'erreur remonte
                // (nouvel essai possible — le dialogue reste ouvert).
                {
                    let mut guard = secret.lock().unwrap_or_else(|e| e.into_inner());
                    yaor_auth::conversation::scrub(&mut guard);
                }
                let _ = tx.send(Err(pam_message_fr(&failure)));
                return;
            }
            // 2. Succès — fichier done : le lanceur du compositor sort
            //    du mode greeter à son prochain réveil.
            let _ = std::fs::write(done_path(), b"ok\n");
            // 3. Réveil du compositor D'ABORD : la session s'ouvre
            //    immédiatement. Le trousseau est meilleur-effort et ne
            //    doit jamais la bloquer — un appel D-Bus suspendu (démon
            //    lent, activation) laisserait la session sur le greeter.
            yaor_config::hup::notify_compositor();
            // 4. Trousseau : tentative bornée (≤ 5 s) — le démon re-vérifie
            //    PAM ; coffre absent (première connexion) ou démon
            //    injoignable ne bloquent pas la session. Passé le délai,
            //    la tentative est abandonnée (le fil part avec le
            //    processus ; le trousseau s'ouvrira plus tard, à la
            //    demande). La copie du secret est effacée par le fil
            //    après l'appel.
            let (tx2, rx2) = mpsc::channel();
            let secret_k = std::sync::Arc::clone(&secret);
            thread::spawn(move || {
                let mut guard = secret_k.lock().unwrap_or_else(|e| e.into_inner());
                unlock_keyring(&guard);
                yaor_auth::conversation::scrub(&mut guard);
                let _ = tx2.send(());
            });
            let _ = rx2.recv_timeout(std::time::Duration::from_secs(5));
            let _ = tx.send(Ok(()));
        });
        Reply::redraw()
    }
}

impl App for GreeterDialog {
    fn app_id(&self) -> &'static str {
        "yaor-greeter"
    }

    fn title(&self) -> String {
        "Session YAOR".to_string()
    }

    fn sizes(&self) -> Sizes {
        // Fenêtre centrée (décision D3) — portrait : liste + champ.
        Sizes { min: (420, 480), pref: (460, 560) }
    }

    fn tick_interval(&self) -> Option<Duration> {
        Some(Duration::from_secs(1)) // horloge
    }

    fn tick(&mut self) -> Reply {
        if self.checking {
            if let Some(rx) = self.result_rx.take() {
                match rx.try_recv() {
                    Ok(Ok(())) => {
                        // Séquence réussie : done posé, compositor réveillé,
                        // trousseau tenté (borné) — la fenêtre se retire.
                        return Reply { quit: true, ..Default::default() };
                    }
                    Ok(Err(message)) => {
                        self.checking = false;
                        self.error = Some(message);
                        self.input.clear();
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        // Encore en cours.
                        self.result_rx = Some(rx);
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.checking = false;
                        self.error = Some("séquence de connexion interrompue".to_string());
                    }
                }
            }
        }
        Reply::redraw() // horloge : rafraîchissement chaque seconde
    }

    fn key(&mut self, k: KeyInput) -> Reply {
        if self.checking {
            return Reply::none();
        }
        match k.key {
            Key::Enter => self.submit(),
            Key::Up => self.move_selection(-1),
            Key::Down | Key::Tab => self.move_selection(1),
            Key::Backspace => {
                if !self.input.is_empty() {
                    self.input.pop();
                    self.error = None;
                    Reply::redraw()
                } else {
                    Reply::none()
                }
            }
            // Échap : remet le champ à zéro — ne ferme jamais l'écran
            // de connexion (c'est la porte de la session ; un greeter
            // mort sans done est relancé par le compositor).
            Key::Escape => {
                self.input.clear();
                self.error = None;
                Reply::redraw()
            }
            _ => {
                if let Some(c) = k.text() {
                    self.input.push(c);
                    self.error = None;
                    Reply::redraw()
                } else {
                    Reply::none()
                }
            }
        }
    }

    fn pointer(&mut self, e: Pointer, w: i32, h: i32) -> Reply {
        let Pointer::Press { x, y, button } = e else {
            return Reply::none();
        };
        if button != BTN_LEFT || self.checking {
            return Reply::none();
        }
        let l = layout(w, h, self.users.len(), top_zone(h));
        if inside(l.ok, x, y) {
            return self.submit();
        }
        for i in 0..l.rows {
            let ry = l.list_y + i as i32 * widgets::LIST_ROW_H;
            let row = Rect { x: l.title.x, y: ry, w: l.title.w, h: widgets::LIST_ROW_H };
            if inside(row, x, y) {
                if self.selected != i {
                    self.selected = i;
                    self.input.clear();
                    self.error = None;
                }
                return Reply::redraw();
            }
        }
        Reply::none()
    }

    fn paint(&mut self, p: &mut dyn Painter, th: &Theme, w: i32, h: i32) {
        // Fond : voile opaque (le contenu de session derrière la porte
        // de connexion ne doit transparaître).
        p.fill_rect(Rect { x: 0, y: 0, w, h }, th.panel_bg);

        // — Horloge + date (haut, centrées).
        let (hh, mm, year, mon, day) = local_time();
        let clock = format!("{hh:02}:{mm:02}");
        let size = clock_size(h);
        let cw = yaor_ui::text::text_width(&clock, size, Weight::Bold);
        let clock_y = 28;
        p.text(&clock, ((w - cw).max(0)) / 2, clock_y, size, Weight::Bold, th.text_fg);
        let date = format!("{year}-{mon:02}-{day:02}");
        let dw = yaor_ui::text::text_width(&date, 14, Weight::Regular);
        let date_y = clock_y + yaor_ui::text::text_height(size) + 4;
        p.text(&date, ((w - dw).max(0)) / 2, date_y, 14, Weight::Regular, th.text_gray);

        let l = layout(w, h, self.users.len(), top_zone(h));

        // — Titre + liste d'utilisateurs (sélection teinte, socle 11).
        p.text("Session YAOR", l.title.x, l.title.y, 16, Weight::Bold, th.text_fg);
        for (i, user) in self.users.iter().enumerate().take(l.rows) {
            let y = l.list_y + i as i32 * widgets::LIST_ROW_H;
            widgets::list_row(
                p,
                th,
                l.title.x,
                y,
                l.title.w,
                i == self.selected,
                &user.name,
                &user.comment,
            );
        }

        // — Champ de mot de passe (masqué).
        let display = if self.input.is_empty() {
            "Mot de passe".to_string()
        } else {
            "•".repeat(self.input.chars().count())
        };
        widgets::field(
            p,
            th,
            l.field.x,
            l.field.y,
            l.field.w,
            &display,
            self.input.is_empty(),
            !self.checking,
            None,
        );

        // — Ligne d'état (erreur / en cours / indication).
        let (note, color) = if let Some(err) = &self.error {
            (err.as_str(), th.danger)
        } else if self.checking {
            ("Connexion…", th.text_muted)
        } else {
            ("Entrée : valider", th.text_muted)
        };
        let fitted = yaor_ui::fit_text(p, note, (w - 48).max(1), 11, Weight::Regular);
        p.text(&fitted, l.note.x, l.note.y, 11, Weight::Regular, color);

        // — Bouton Connexion (primaire).
        widgets::button(
            p,
            th,
            ButtonKind::Primary,
            ButtonState::Rest,
            "Connexion",
            l.ok.x,
            l.ok.y,
        );
    }
}

// ---------------------------------------------------------------------------
// Effets de bord de la séquence de succès (fil dédié)
// ---------------------------------------------------------------------------

/// Chemin du fichier done — doit correspondre au contrôle du lanceur
/// du compositor (`launcher::greeter_pending`).
fn done_path() -> std::path::PathBuf {
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    std::path::Path::new(&dir).join("yaor-greeter-done")
}

/// Ouvre le trousseau avec le secret (`UnlockWithSecret` — le démon
/// re-vérifie PAM). Meilleur-effort : bus inaccessible, démon absent
/// ou coffre inexistant (première connexion) ne bloquent pas la
/// session — le trousseau s'ouvrira plus tard, à la demande.
fn unlock_keyring(secret: &str) {
    let connection = match zbus::blocking::Connection::session() {
        Ok(c) => c,
        Err(err) => {
            eprintln!("yaor-greeter : bus de session inaccessible — trousseau non ouvert : {err}");
            return;
        }
    };
    let proxy = match zbus::blocking::Proxy::new(
        &connection,
        "org.yaor.keyring",
        "/org/yaor/keyring",
        "org.yaor.keyring",
    ) {
        Ok(p) => p,
        Err(err) => {
            eprintln!("yaor-greeter : trousseau injoignable — non ouvert : {err}");
            return;
        }
    };
    let result: Result<(), zbus::Error> = proxy.call("UnlockWithSecret", &(secret.to_string(),));
    match result {
        Ok(()) => eprintln!("yaor-greeter : trousseau ouvert (UnlockWithSecret)"),
        Err(err) => {
            eprintln!("yaor-greeter : trousseau non ouvert ({err}) — sera ouvert à la demande")
        }
    }
}

/// Heure et date locales (h, m, a, mois, jour) — `localtime_r` (pas de
/// dépendance chrono ; fuseau horaire de l'environnement/système).
fn local_time() -> (i32, i32, i32, u32, u32) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY : tm zeroed valide ; localtime_r remplit tm et renvoie son
    // adresse (ou NULL — tm reste zeroed, affichée par repli).
    unsafe { libc::localtime_r(&secs as *const i64, &mut tm) };
    (tm.tm_hour, tm.tm_min, tm.tm_year + 1900, (tm.tm_mon + 1) as u32, tm.tm_mday as u32)
}

/// Message français d'un échec PAM (le texte libpam brut ne va pas à
/// l'écran).
fn pam_message_fr(failure: &yaor_auth::PamFailure) -> String {
    match failure.outcome {
        yaor_auth::Outcome::AuthError => "Mot de passe incorrect.".to_string(),
        _ => yaor_auth::policy::message_fr(failure.outcome).to_string(),
    }
}

fn main() -> std::process::ExitCode {
    let users = list_users();
    if users.is_empty() {
        eprintln!("yaor-greeter : aucun utilisateur de session (uid ≥ 1000, shell réel) — ouverture impossible");
        return std::process::ExitCode::FAILURE;
    }
    yaor_app::run(GreeterDialog::new(users))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwd_ne_garde_que_les_utilisateurs_de_session() {
        let content = "\
root:x:0:0:root:/root:/bin/bash
daemon:x:1:1:daemon:/usr/sbin:/usr/sbin/nologin
systemd-network:x:193:193:systemd Network Management,,,:/run/systemd:/usr/sbin/nologin
yaor:x:1000:1000:Compte desktop YAOR:/home/yaor:/bin/bash
invite:x:1001:1001::/home/invite:/bin/false
autre:x:1002:1002::/home/autre:/bin/sh
lignecassee
";
        let users = parse_passwd(content);
        let names: Vec<&str> = users.iter().map(|u| u.name.as_str()).collect();
        assert_eq!(names, vec!["autre", "yaor"], "uid ≥ 1000 + shell réel, tri par nom");
        assert_eq!(users[1].comment, "Compte desktop YAOR");
    }

    #[test]
    fn la_geometrie_tient_dans_la_fenetre() {
        let top = top_zone(560);
        let l = layout(460, 560, 3, top);
        assert!(l.ok.x + l.ok.w <= 460);
        assert!(l.ok.y + l.ok.h <= 560);
        assert!(l.title.y < l.list_y);
        assert!(l.list_y + 3 * widgets::LIST_ROW_H <= l.field.y, "la liste ne chevauche pas le champ");
        assert!(l.field.y < l.note.y);
        assert!(l.note.y < l.ok.y);
    }

    #[test]
    fn une_fenetre_minimale_ne_chevaute_pas() {
        let top = top_zone(480);
        let l = layout(420, 480, 8, top);
        assert!(l.rows >= 1, "au moins une ligne d'utilisateur");
        assert!(l.field.w > 100);
        assert!(l.list_y + (l.rows as i32) * widgets::LIST_ROW_H <= l.field.y);
    }

    #[test]
    fn local_time_sans_epoque() {
        let (h, m, year, mon, day) = local_time();
        assert!((0..24).contains(&h));
        assert!((0..60).contains(&m));
        assert!(year >= 2024);
        assert!((1..=12).contains(&mon));
        assert!((1..=31).contains(&day));
    }

    #[test]
    fn message_pam_francais() {
        let failure = yaor_auth::PamFailure {
            code: 7,
            outcome: yaor_auth::Outcome::AuthError,
            libpam_text: "Authentication failure".to_string(),
        };
        assert_eq!(pam_message_fr(&failure), "Mot de passe incorrect.");
    }
}