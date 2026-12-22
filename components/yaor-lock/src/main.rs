//! yaor-lock — écran de verrouillage de session YAOR (lot J3, ADR-035
//! décision D).
//!
//! Client ext-session-lock-v1 en mode `session_lock` de yaor-app : le
//! compositor verrouille la session, la fenêtre devient surface de verrou
//! (plein écran, clavier capté) et cet écran s'affiche : horloge, date,
//! utilisateur, champ masqué. Déverrouillage : mot de passe vérifié PAM
//! (crate [yaor_auth], service `yaor-lock` — identité seule, pas de
//! session) sur un fil dédié (libpam est bloquant), puis
//! [yaor_app::Reply::unlock] (unlock_and_destroy) + sortie.
//!
//! **Le secret ne transite jamais par argv, l'environnement ni les
//! journaux** (décision C ADR-035) : saisie GUI → fermeture → PAM. Échap ne
//! déverrouille pas (rien à annuler sur un écran de verrou).

use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use yaor_app::{App, Key, KeyInput, Reply, Sizes};
use yaor_auth::conversation::MessageKind;
use yaor_auth::policy;
use yaor_auth::PamFailure;
use yaor_ui::text::Weight;
use yaor_ui::widgets;
use yaor_ui::{Painter, Rect, Theme};

/// Dialogue d'écran de verrou (App yaor-app, mode session_lock).
struct LockDialog {
    /// Utilisateur à authentifier (utilisateur de la session).
    user: String,
    /// Saisie masquée — jamais journalisée.
    input: String,
    /// Dernière erreur PAM (français).
    error: Option<String>,
    /// Vérification PAM en cours (fil dédié).
    checking: bool,
    /// Canal du résultat PAM (rien tant que la vérification court).
    pam_rx: Option<Receiver<Result<(), PamFailure>>>,
    /// Verrou terminé sans déverrouillage (déni du compositor) — sortie.
    finished: bool,
}

impl LockDialog {
    fn new(user: String) -> Self {
        Self {
            user,
            input: String::new(),
            error: None,
            checking: false,
            pam_rx: None,
            finished: false,
        }
    }

    /// Vérification PAM sur un fil dédié (libpam est bloquant — jamais sur
    /// la boucle Wayland). Le secret ne voyage que par la fermeture
    /// (Arc+Mutex : le fil est `'static + Send`, la copie du fil est
    /// effacée au mieux après l'appel ; les copies libpam sont effacées
    /// par `yaor_auth::conversation`).
    fn start_pam_check(&mut self) {
        let (tx, rx) = mpsc::channel();
        let secret = std::sync::Arc::new(std::sync::Mutex::new(self.input.clone()));
        let user_call = self.user.clone();
        self.checking = true;
        self.pam_rx = Some(rx);
        thread::spawn(move || {
            let secret_c = std::sync::Arc::clone(&secret);
            let result =
                yaor_auth::authenticate(policy::SERVICE_LOCK, &user_call, move |message| {
                    match message.kind {
                        // Le mot de passe capturé par la GUI : rendu tel
                        // quel à la conversation PAM.
                        MessageKind::PromptHidden => {
                            let guard = secret_c.lock().unwrap_or_else(|e| e.into_inner());
                            Some(guard.clone())
                        }
                        // La pile yaor-lock demande le mot de passe masqué
                        // (utilisateur connu) ; toute invite visible
                        // annulerait proprement.
                        MessageKind::PromptVisible | MessageKind::Info | MessageKind::Error => None,
                    }
                });
            {
                let mut guard = secret.lock().unwrap_or_else(|e| e.into_inner());
                yaor_auth::conversation::scrub(&mut guard);
            }
            let _ = tx.send(result);
        });
    }
}

impl App for LockDialog {
    fn app_id(&self) -> &'static str {
        "yaor-lock"
    }

    fn title(&self) -> String {
        "Verrouillage de la session".to_string()
    }

    fn sizes(&self) -> Sizes {
        // Mode session_lock : le compositor impose la taille (plein écran
        // via le configure de la surface de verrou) — min/pref ne servent
        // qu'en repli (verrou dénié).
        Sizes { min: (440, 240), pref: (520, 280) }
    }

    fn session_lock(&self) -> bool {
        true
    }

    fn tick_interval(&self) -> Option<Duration> {
        Some(Duration::from_secs(1)) // horloge
    }

    fn locked(&mut self) {
        // Verrou fraîchement accordé : état neuf.
        self.input.clear();
        self.error = None;
        self.checking = false;
        self.pam_rx = None;
    }

    fn lock_finished(&mut self) {
        self.finished = true;
    }

    fn tick(&mut self) -> Reply {
        if self.finished {
            return Reply { quit: true, ..Default::default() };
        }
        if self.checking {
            if let Some(rx) = self.pam_rx.take() {
                match rx.try_recv() {
                    Ok(Ok(())) => {
                        self.checking = false;
                        // Déverrouille + sort ; l'évènement finished
                        // suivra (ou le processus sera déjà quitte — les
                        // deux sont sains). Le roundtrip de synchronisation
                        // (yaor-app) garantit que le compositor traite
                        // `unlock_and_destroy` avant la fermeture.
                        return Reply { unlock: true, quit: true, redraw: true, ..Default::default() };
                    }
                    Ok(Err(failure)) => {
                        self.checking = false;
                        self.error = Some(pam_message_fr(&failure));
                        self.input.clear();
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        // Encore en vérification.
                        self.pam_rx = Some(rx);
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.checking = false;
                        self.error = Some("vérification interrompue".to_string());
                    }
                }
            }
        }
        Reply::redraw() // horloge : rafraîchissement chaque seconde
    }

    fn key(&mut self, k: KeyInput) -> Reply {
        if self.finished {
            return Reply::none();
        }
        match k.key {
            Key::Enter => {
                if !self.checking && !self.input.is_empty() {
                    self.start_pam_check();
                    Reply::redraw()
                } else {
                    Reply::none()
                }
            }
            Key::Backspace => {
                if !self.checking && !self.input.is_empty() {
                    self.input.pop();
                    self.error = None;
                    Reply::redraw()
                } else {
                    Reply::none()
                }
            }
            // Échap ne déverrouille pas : rien à annuler sur un écran de
            // verrou (et aucune porte de sortie sans PAM).
            Key::Escape => Reply::none(),
            _ => {
                if let Some(c) = k.text() {
                    if !self.checking {
                        self.input.push(c);
                        self.error = None;
                        Reply::redraw()
                    } else {
                        Reply::none()
                    }
                } else {
                    Reply::none()
                }
            }
        }
    }

    fn paint(&mut self, p: &mut dyn Painter, th: &Theme, w: i32, h: i32) {
        // Fond : le shell pose déjà panel_bg — voile opaque pour l'écran
        // de verrou (contenu de session invisible).
        p.fill_rect(Rect { x: 0, y: 0, w, h }, th.panel_bg);

        // — Horloge (haut, centrée, taille proportionnée à l'écran).
        let (hh, mm, year, mon, day) = local_time();
        let clock = format!("{hh:02}:{mm:02}");
        let clock_size: u32 = ((h / 9).clamp(40, 88)) as u32;
        let cw = yaor_ui::text::text_width(&clock, clock_size, Weight::Bold);
        let cy = (h / 6).max(16);
        p.text(&clock, ((w - cw).max(0)) / 2, cy, clock_size, Weight::Bold, th.text_fg);
        let date = format!("{year}-{mon:02}-{day:02}");
        let dw = yaor_ui::text::text_width(&date, 16, Weight::Regular);
        let date_y = cy + yaor_ui::text::text_height(clock_size) + 6;
        p.text(&date, ((w - dw).max(0)) / 2, date_y, 16, Weight::Regular, th.text_gray);

        // — Utilisateur + champ masqué (centre).
        let field_w = (w * 2 / 5).clamp(240, 400);
        let fx = ((w - field_w).max(0)) / 2;
        let fy = (h / 2).max(date_y + yaor_ui::text::text_height(18) + 24);
        let uw = yaor_ui::text::text_width(&self.user, 18, Weight::Bold);
        p.text(
            &self.user,
            ((w - uw).max(0)) / 2,
            fy - yaor_ui::text::text_height(18) - 14,
            18,
            Weight::Bold,
            th.text_fg,
        );
        let display = if self.input.is_empty() {
            "Mot de passe".to_string()
        } else {
            "•".repeat(self.input.chars().count())
        };
        widgets::field(p, th, fx, fy, field_w, &display, self.input.is_empty(), !self.checking, None);

        // — Ligne d'état (erreur / vérification / indication).
        let (note, color) = if let Some(err) = &self.error {
            (err.as_str(), th.danger)
        } else if self.checking {
            ("Vérification…", th.text_muted)
        } else {
            ("Entrée : valider", th.text_muted)
        };
        let fitted = yaor_ui::fit_text(p, note, (w - 48).max(1), 12, Weight::Regular);
        let nw = yaor_ui::text::text_width(&fitted, 12, Weight::Regular);
        p.text(
            &fitted,
            ((w - nw).max(0)) / 2,
            fy + widgets::FIELD_H + 18,
            12,
            Weight::Regular,
            color,
        );
    }
}

/// Heure et date locales (h, m, a, mois, jour) — `localtime_r` (pas de
/// dépendance chrono ; fuseau horaire de l'environnement/système).
fn local_time() -> (i32, i32, i32, u32, u32) {
    let secs = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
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
fn pam_message_fr(failure: &PamFailure) -> String {
    match failure.outcome {
        yaor_auth::Outcome::AuthError => "Mot de passe incorrect.".to_string(),
        _ => policy::message_fr(failure.outcome).to_string(),
    }
}

fn main() -> std::process::ExitCode {
    let user = match yaor_auth::current_username() {
        Some(u) => u,
        None => {
            eprintln!("yaor-lock : utilisateur courant introuvable — verrouillage impossible");
            return std::process::ExitCode::FAILURE;
        }
    };
    yaor_app::run(LockDialog::new(user))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let failure = PamFailure {
            code: 7,
            outcome: yaor_auth::Outcome::AuthError,
            libpam_text: "Authentication failure".to_string(),
        };
        assert_eq!(pam_message_fr(&failure), "Mot de passe incorrect.");
    }
}