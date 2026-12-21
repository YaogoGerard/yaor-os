//! Agent D-Bus polkit + orchestration helper/invite (lot J1, ADR-035).
//!
//! # Mécanique polkit (sources 124)
//!
//! - L'agent exporte `org.freedesktop.PolicyKit1.AuthenticationAgent` sur le
//!   **bus système** (constat `polkitagentlistener.c` : l'objet vit sur la
//!   connexion système de l'agent, chemin par défaut
//!   `/org/freedesktop/PolicyKit1/AuthenticationAgent`) et s'enregistre via
//!   `Authority.RegisterAuthenticationAgent(sujet, locale, chemin)`.
//! - Le sujet d'enregistrement n'est accepté que pour `UnixProcess` ou
//!   `UnixSession` ; polkitd résout le sujet de chaque vérification vers sa
//!   **session** (`get_authentication_agent_for_subject` : sujet exact →
//!   processus → session) — l'agent s'enregistre donc avec le sujet
//!   `unix-session` de la session de bureau (`session-id`, seule clé du
//!   variant ; égalité sur le session-id seul).
//! - `BeginAuthentication` : l'agent conduit la conversation (helper setuid
//!   + invite graphique) ; c'est le **helper** qui appelle
//!   `AuthenticationAgentResponse2` en cas de succès. L'agent répond par le
//!   vide (conduit) ou par une erreur D-Bus (annulation/échec — protocole
//!   attendu : « If the user dismisses the authentication dialog, the
//!   authentication agent should return an error »).
//!
//! # Fils
//!
//! - **principal** : park (la connexion blocking zbus tient son propre fil
//!   d'exécution interne) ;
//! - **dispatch zbus** : appelle `begin_authentication`/`cancel_authentication`
//!   (dispatch sériel : une `CancelAuthentication` émise pendant un dialogue
//!   est mise en file d'attente. L'annulation effective passe donc par
//!   l'invite — Échap ou fenêtre fermée → `CANCEL` → le fil travail tue le
//!   helper — ou par le délai [AUTH_TIMEOUT], qui appelle
//!   [AuthState::request_cancel]) ;
//! - **par authentification** : fil travail (relais helper ↔ invite via un
//!   canal fusionné alimenté par deux fils de lecture) + fil du processus
//!   d'invite (`yaor-polkit-agent --prompt`, fenêtre yaor-app) ;
//! - **surveillant polkitd** : si polkitd redémarre (crash, maintenance), sa
//!   table d'agents est vidée — le fil ré-enregistre l'agent dès que le nom
//!   `org.freedesktop.PolicyKit1` réapparaît sur le bus (sinon plus aucune
//!   authentification jusqu'au prochain départ de session).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use zbus::interface;
use zbus::zvariant::{OwnedValue, Value};

use crate::helper::{parse_line, write_cookie, HELPER_PATH, ParsedLine};
use crate::protocol::{self, PromptReply};
use crate::session;

/// Chemin de l'objet agent (défaut polkit — `polkitagentlistener.c`).
pub const AGENT_OBJECT_PATH: &str = "/org/freedesktop/PolicyKit1/AuthenticationAgent";
/// Nom du service polkit sur le bus système.
const POLKITD_NAME: &str = "org.freedesktop.PolicyKit1";
/// Interface de l'autorité polkitd.
const AUTHORITY_INTERFACE: &str = "org.freedesktop.PolicyKit1.Authority";
/// Chemin de l'autorité polkitd (bus système).
const AUTHORITY_PATH: &str = "/org/freedesktop/PolicyKit1/Authority";
/// Durée maximale d'une authentification (saisie + retries PAM) ; au-delà,
/// `BeginAuthentication` répond par une erreur.
const AUTH_TIMEOUT: Duration = Duration::from_secs(180);

/// Résultat d'une authentification (fil travail → `begin_authentication`).
#[derive(Debug)]
pub enum AuthOutcome {
    /// Le helper a appelé `AuthenticationAgentResponse2` (SUCCESS).
    Success,
    /// Échec/annulation — le message motive l'erreur D-Bus rendue.
    Failure(String),
}

/// État partagé d'authentification : annulation depuis le fil dispatch
/// (tue le helper directement) et flag consulté par le fil travail.
#[derive(Default)]
pub struct AuthState {
    cancel_requested: AtomicBool,
    helper_pid: AtomicU32,
}

impl AuthState {
    /// Réinitialise pour une nouvelle authentification.
    pub fn reset(&self) {
        self.cancel_requested.store(false, Ordering::SeqCst);
        self.helper_pid.store(0, Ordering::SeqCst);
    }

    /// Le fil travail publishes le pid du helper (annulation possible).
    pub fn set_helper_pid(&self, pid: u32) {
        self.helper_pid.store(pid, Ordering::SeqCst);
    }

    /// Annulation demandée (CancelAuthentication ou fin de dialogue) : tue
    /// le helper s'il tourne — sa lecture obtient alors une EOF et le fil
    /// travail conclut à l'échec.
    pub fn request_cancel(&self) {
        self.cancel_requested.store(true, Ordering::SeqCst);
        let pid = self.helper_pid.load(Ordering::SeqCst);
        if pid != 0 {
            // SAFETY : kill(2) sur un pid stocké (0 exclu ci-dessus) ; le
            // helper est un processus enfant du présent agent.
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGKILL);
            }
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel_requested.load(Ordering::SeqCst)
    }
}

/// Évènements du relais fusionné (fils de lecture → fil travail).
enum RelayEvent {
    /// Ligne du helper setuid (protocol [crate::helper]).
    HelperLine(String),
    /// Ligne du processus d'invite (protocol [crate::protocol]).
    PromptLine(String),
    /// Le helper est mort sans ligne terminale.
    HelperEof,
    /// L'invite est morte (fenêtre fermée, démon mort…).
    PromptEof,
}

/// Objet D-Bus exporté (`org.freedesktop.PolicyKit1.AuthenticationAgent`).
pub struct AgentObject {
    state: Arc<AuthState>,
    /// Utilisateur de la session (repli si aucune identité n'est fournie).
    session_user: String,
    /// Récepteur du résultat du fil travail courant (posée par
    /// begin_authentication, consommée une fois).
    outcome_rx: Mutex<Option<Receiver<AuthOutcome>>>,
}

impl AgentObject {
    pub fn new(state: Arc<AuthState>, session_user: String) -> Self {
        Self { state, session_user, outcome_rx: Mutex::new(None) }
    }
}

/// Utilisateur à authentifier : première identité `unix-user` (clé `user`),
/// sinon l'utilisateur de la session.
fn pick_user(identities: &[(String, HashMap<String, OwnedValue>)]) -> Option<String> {
    for (kind, details) in identities {
        if kind != "unix-user" {
            continue;
        }
        if let Some(value) = details.get("user") {
            if let Ok(text) = String::try_from(value.try_clone().ok()?) {
                if !text.is_empty() {
                    return Some(text);
                }
            }
        }
    }
    None
}

/// Erreur D-Bus rendue à polkitd quand l'authentification n'aboutit pas
/// (annulation, échec PAM, délai) — le protocole attend une erreur de
/// `BeginAuthentication` dans ce cas.
fn method_error(message: &str) -> zbus::fdo::Error {
    zbus::fdo::Error::Failed(message.to_string())
}

#[interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl AgentObject {
    /// polkitd demande une authentification : conduit helper + invite, puis
    /// répond par le vide (succès — le helper a déjà appelé
    /// Response2) ou par une erreur (annulation/échec/délai).
    #[allow(clippy::too_many_arguments)]
    fn begin_authentication(
        &mut self,
        action_id: &str,
        message: &str,
        _icon_name: &str,
        _details: HashMap<String, String>,
        cookie: &str,
        identities: Vec<(String, HashMap<String, OwnedValue>)>,
    ) -> zbus::fdo::Result<()> {
        eprintln!("yaor-polkit-agent : authentification demandée ({action_id})");
        let user = pick_user(&identities).unwrap_or_else(|| self.session_user.clone());
        if user.is_empty() {
            return Err(method_error("aucun utilisateur disponible pour l'authentification"));
        }
        if cookie.is_empty() {
            return Err(method_error("cookie d'authentification vide"));
        }
        self.state.reset();
        let (tx, rx) = mpsc::channel();
        *self.outcome_rx.lock().unwrap() = Some(rx);

        let state = self.state.clone();
        let action = action_id.to_string();
        let msg = message.to_string();
        let cookie_bg = cookie.to_string();
        thread::spawn(move || {
            let outcome = run_authentication(&action, &msg, &cookie_bg, &user, state);
            let _ = tx.send(outcome);
        });

        // Le dispatch zbus est sériel : ce bloc dure jusqu'au résultat
        // (limite documentée — l'annulation passe par AuthState).
        let rx = self.outcome_rx.lock().unwrap().take();
        match rx.and_then(|r| r.recv_timeout(AUTH_TIMEOUT).ok()) {
            Some(AuthOutcome::Success) => Ok(()),
            Some(AuthOutcome::Failure(msg)) => Err(method_error(&msg)),
            None => {
                // Délai dépassé (ou canal perdu) : annuler la session en
                // cours — tuer le helper libère le fil travail (EOF → il
                // se retire) et le processus d'invite se ferme (stdin
                // coupé). Sans ce nettoyage, le fil travail survivrait à
                // begin_authentication (orphelin).
                self.state.request_cancel();
                Err(method_error("authentification expirée"))
            }
        }
    }

    /// polkitd demande l'annulation du dialogue courant.
    fn cancel_authentication(&mut self, _cookie: &str) {
        eprintln!("yaor-polkit-agent : annulation demandée");
        self.state.request_cancel();
    }
}

/// Conduit une authentification de bout en bout : helper setuid + processus
/// d'invite, relais fusionné, nettoyage. Tourne sur le fil travail.
fn run_authentication(
    _action_id: &str,
    message: &str,
    cookie: &str,
    user: &str,
    state: Arc<AuthState>,
) -> AuthOutcome {
    // 1. Helper setuid (PAM `polkit-1`).
    let mut helper: Child = match Command::new(HELPER_PATH)
        .arg(user)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(err) => {
            return AuthOutcome::Failure(format!("lancement du helper impossible : {err}"));
        }
    };
    let mut helper_stdin = match helper.stdin.take() {
        Some(stdin) => stdin,
        None => return AuthOutcome::Failure("stdin du helper absent".to_string()),
    };
    let helper_stdout = match helper.stdout.take() {
        Some(stdout) => stdout,
        None => return AuthOutcome::Failure("stdout du helper absent".to_string()),
    };
    let helper_stderr = match helper.stderr.take() {
        Some(stderr) => stderr,
        None => return AuthOutcome::Failure("stderr du helper absent".to_string()),
    };
    // Cookie sur la première ligne de stdin (jamais en argv — ADR-035).
    if let Err(err) = write_cookie(&mut helper_stdin, cookie) {
        let _ = helper.kill();
        return AuthOutcome::Failure(format!("écriture du cookie impossible : {err}"));
    }
    state.set_helper_pid(helper.id());
    if state.is_cancelled() {
        let _ = helper.kill();
        return AuthOutcome::Failure("annulé".to_string());
    }

    // 2. Processus d'invite (même binaire, mode --prompt : fenêtre yaor-app).
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(err) => {
            let _ = helper.kill();
            return AuthOutcome::Failure(format!("chemin du binaire introuvable : {err}"));
        }
    };
    let mut prompt: Child = match Command::new(exe)
        .arg("--prompt")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit()) // journal via le stdio hérité du démon
        .spawn()
    {
        Ok(child) => child,
        Err(err) => {
            let _ = helper.kill();
            return AuthOutcome::Failure(format!("lancement de l'invite impossible : {err}"));
        }
    };
    let mut prompt_stdin = match prompt.stdin.take() {
        Some(stdin) => stdin,
        None => {
            let _ = helper.kill();
            return AuthOutcome::Failure("stdin de l'invite absent".to_string());
        }
    };
    let prompt_stdout = BufReader::new(match prompt.stdout.take() {
        Some(stdout) => stdout,
        None => {
            let _ = helper.kill();
            return AuthOutcome::Failure("stdout de l'invite absent".to_string());
        }
    });
    // Message de contexte polkit (pour quoi l'authentification).
    let _ = writeln!(prompt_stdin, "{}", protocol::line("MESSAGE", message));

    // 3. Relais fusionné : deux fils de lecture → un canal.
    let (tx, rx) = mpsc::channel::<RelayEvent>();
    spawn_reader(tx.clone(), BufReader::new(helper_stdout), RelayKind::Helper);
    spawn_reader(tx, prompt_stdout, RelayKind::Prompt);

    // 4. Boucle de travail sur le canal fusionné — chaque sortie porte le
    //    résultat (la boucle n'a pas de sortie sans assignation).
    let outcome: AuthOutcome = loop {
        if state.is_cancelled() {
            break AuthOutcome::Failure("annulé".to_string());
        }
        match rx.recv() {
            Ok(RelayEvent::HelperLine(line)) => match parse_line(&line) {
                ParsedLine::Prompt { hidden, text } => {
                    let kind = if hidden { "PROMPT" } else { "VISIBLE" };
                    let _ = writeln!(prompt_stdin, "{}", protocol::line(kind, &text));
                }
                ParsedLine::Info(text) => {
                    let _ = writeln!(prompt_stdin, "{}", protocol::line("INFO", &text));
                }
                ParsedLine::Error(text) => {
                    let _ = writeln!(prompt_stdin, "{}", protocol::line("ERROR", &text));
                }
                ParsedLine::Success => {
                    let _ = writeln!(prompt_stdin, "DONE success");
                    break AuthOutcome::Success;
                }
                ParsedLine::Failure => {
                    let _ = writeln!(prompt_stdin, "DONE failure");
                    break AuthOutcome::Failure("authentification PAM échouée".to_string());
                }
                ParsedLine::Unknown(_) => {
                    eprintln!("yaor-polkit-agent : ligne helper inconnue (ignorée)");
                }
            },
            Ok(RelayEvent::PromptLine(line)) => {
                match protocol::parse_prompt_line(&line) {
                    Some(PromptReply::Response(value)) => {
                        // Le secret ne voyage que par ce pipe ; les
                        // retours chariot casseraient le protocole ligne du
                        // helper (la saisie GUI n'en produit pas — garde
                        // défensive).
                        let sanitized: String = value
                            .chars()
                            .filter(|c| *c != '\n' && *c != '\r')
                            .collect();
                        if writeln!(helper_stdin, "{sanitized}").is_err() {
                            break AuthOutcome::Failure(
                                "écriture de la réponse sur le helper impossible".to_string(),
                            );
                        }
                        let _ = helper_stdin.flush();
                    }
                    Some(PromptReply::Cancel) => {
                        let _ = helper.kill();
                        break AuthOutcome::Failure("annulé par l'utilisateur".to_string());
                    }
                    None => {}
                }
            }
            Ok(RelayEvent::HelperEof) => {
                break AuthOutcome::Failure(
                    "le helper est mort sans ligne terminale".to_string(),
                );
            }
            Ok(RelayEvent::PromptEof) => {
                let _ = helper.kill();
                break AuthOutcome::Failure("l'invite s'est fermée".to_string());
            }
            Err(_) => break AuthOutcome::Failure("canal de relais fermé".to_string()),
        }
    };

    // 5. Nettoyage : tuer le helper s'il vit encore, fermer l'invite, vider
    //    stderr (diagnostic), récolter les deux enfants.
    //
    //    Fermer stdin de l'invite (drop) est indispensable hors succès/échec
    //    PAM : sans ligne DONE (annulation utilisateur, helper mort, délai
    //    dépassé), l'invite resterait ouverte et prompt.wait() bloquerait
    //    éternellement le fil travail — dialogue orphelin à l'écran et
    //    begin_authentication prisonnier de son délai. Sur stdin fermé,
    //    l'invite reçoit Eof et se ferme d'elle-même.
    let _ = helper.kill();
    drop(prompt_stdin);
    let mut stderr_text = String::new();
    {
        use std::io::Read;
        let _ = BufReader::new(helper_stderr).read_to_string(&mut stderr_text);
    }
    let _ = helper.wait();
    let _ = prompt.wait();
    if !stderr_text.trim().is_empty() {
        eprintln!(
            "yaor-polkit-agent : stderr du helper : {}",
            stderr_text.trim()
        );
    }
    outcome
}

/// Quelle source alimente le fil de lecture.
enum RelayKind {
    Helper,
    Prompt,
}

/// Fil de lecture : lignes d'un pipe → évènements du canal fusionné ; EOF →
/// évènement de mort. Ne retourne jamais d'erreur (le fil travail tranche).
fn spawn_reader<R: BufRead + Send + 'static>(tx: Sender<RelayEvent>, reader: R, kind: RelayKind) {
    thread::spawn(move || {
        let mut reader = reader;
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => {
                    let _ = tx.send(match kind {
                        RelayKind::Helper => RelayEvent::HelperEof,
                        RelayKind::Prompt => RelayEvent::PromptEof,
                    });
                    break;
                }
                Ok(_) => {
                    let event = match kind {
                        RelayKind::Helper => RelayEvent::HelperLine(line.clone()),
                        RelayKind::Prompt => RelayEvent::PromptLine(line.clone()),
                    };
                    if tx.send(event).is_err() {
                        break; // le fil travail est mort
                    }
                }
                Err(_) => {
                    let _ = tx.send(match kind {
                        RelayKind::Helper => RelayEvent::HelperEof,
                        RelayKind::Prompt => RelayEvent::PromptEof,
                    });
                    break;
                }
            }
        }
    });
}

/// Sujet D-Bus `unix-session` : `("unix-session", {"session-id": <id>})`
/// (seule clé attendue par `polkit_subject_from_variant`, polkit 124). Les
/// valeurs du dictionnaire `a{sv}` sont des variants — `Value` owned.
fn build_subject(session_id: &str) -> (String, HashMap<String, Value<'static>>) {
    let mut dict = HashMap::new();
    dict.insert("session-id".to_string(), Value::from(session_id.to_string()));
    ("unix-session".to_string(), dict)
}

/// Enregistre l'agent auprès de polkitd pour le sujet donné. polkitd refuse
/// un doublon pour un même sujet (« An authentication agent already exists
/// for the given subject », `polkitbackendinteractiveauthority.c`) :
/// l'appelant interprète l'erreur.
fn register_with_polkitd(
    connection: &zbus::blocking::Connection,
    subject: &(String, HashMap<String, Value<'static>>),
    locale: &str,
) -> zbus::Result<()> {
    connection.call_method(
        Some(POLKITD_NAME),
        AUTHORITY_PATH,
        Some(AUTHORITY_INTERFACE),
        "RegisterAuthenticationAgent",
        &(subject, locale, AGENT_OBJECT_PATH),
    )?;
    Ok(())
}

/// Fil surveillant : ré-enregistre l'agent quand polkitd (ré)apparaît sur le
/// bus. Au redémarrage de polkitd, sa table `subject → agent` est vidée ;
/// sans ré-enregistrement, plus aucune authentification n'aboutirait
/// (« no available authentication agent ») jusqu'au prochain départ de
/// session. L'évènement « perte » n'appelle rien : l'enregistrement
/// accompagne la mort du porteur ; on attend la ré-apparition (`Some`). Les
/// évènements intermédiaires peuvent être fusionnés (zbus ne les file pas) :
/// seul le dernier compte, et c'est justement celui qui mérite action.
fn spawn_polkitd_watcher(
    connection: zbus::blocking::Connection,
    session_id: String,
    locale: String,
) {
    thread::spawn(move || {
        // L'interface n'est qu'une métadonnée : receive_owner_changed suit
        // la destination (le nom well-known), pas l'interface.
        let proxy = match zbus::blocking::Proxy::new(
            &connection,
            POLKITD_NAME,
            "/",
            AUTHORITY_INTERFACE,
        ) {
            Ok(proxy) => proxy,
            Err(err) => {
                eprintln!("yaor-polkit-agent : surveillant polkitd impossible : {err}");
                return;
            }
        };
        let owners = match proxy.receive_owner_changed() {
            Ok(iter) => iter,
            Err(err) => {
                eprintln!(
                    "yaor-polkit-agent : surveillance de polkitd impossible : {err}"
                );
                return;
            }
        };
        for event in owners {
            match event {
                Some(owner) => {
                    let subject = build_subject(&session_id);
                    match register_with_polkitd(&connection, &subject, &locale) {
                        Ok(()) => eprintln!(
                            "yaor-polkit-agent : polkitd réapparu ({owner}) — agent ré-enregistré (sujet unix-session:{session_id})"
                        ),
                        Err(err) => eprintln!(
                            "yaor-polkit-agent : polkitd réapparu ({owner}) mais ré-enregistrement impossible : {err}"
                        ),
                    }
                }
                None => eprintln!(
                    "yaor-polkit-agent : polkitd a quitté le bus — enregistrement perdu, attente de sa ré-apparition"
                ),
            }
        }
        eprintln!("yaor-polkit-agent : surveillance polkitd terminée (bus système fermé ?)");
    });
}

/// Démarre le démon : détection de session, connexion au bus système,
/// export de l'objet agent, enregistrement auprès de polkitd, puis park.
pub fn run_daemon() -> std::process::ExitCode {
    let session_id = match session::detect_session_id() {
        Some(id) => id,
        None => {
            eprintln!(
                "yaor-polkit-agent : aucune session logind déterminable — agent non démarré"
            );
            return std::process::ExitCode::FAILURE;
        }
    };
    let user = session::current_username();
    let locale =
        std::env::var("LANG").unwrap_or_else(|_| "en_US.UTF-8".to_string());
    eprintln!("yaor-polkit-agent : session {session_id} · utilisateur {user} · locale {locale}");

    let connection = match zbus::blocking::Connection::system() {
        Ok(conn) => conn,
        Err(err) => {
            eprintln!("yaor-polkit-agent : bus système inaccessible : {err}");
            return std::process::ExitCode::FAILURE;
        }
    };

    let state = Arc::new(AuthState::default());
    let object = AgentObject::new(state.clone(), user.clone());
    if let Err(err) = connection.object_server().at(AGENT_OBJECT_PATH, object) {
        eprintln!("yaor-polkit-agent : export de l'objet agent impossible : {err}");
        return std::process::ExitCode::FAILURE;
    }

    let subject = build_subject(&session_id);
    if let Err(err) = register_with_polkitd(&connection, &subject, &locale) {
        eprintln!("yaor-polkit-agent : enregistrement auprès de polkitd impossible : {err}");
        return std::process::ExitCode::FAILURE;
    }
    eprintln!("yaor-polkit-agent : enregistré auprès de polkitd (sujet unix-session:{session_id})");

    // polkitd peut redémarrer (crash, maintenance) : le surveillant
    // ré-enregistre l'agent dès que son nom réapparaît sur le bus.
    spawn_polkitd_watcher(connection.clone(), session_id.clone(), locale.clone());

    // Park : la connexion blocking zbus tient son fil interne (dispatch +
    // IO) ; le démon ne fait rien d'autre.
    loop {
        thread::sleep(Duration::from_secs(3600));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_user_prend_la_premiere_identite_unix_user() {
        let mut d1 = HashMap::new();
        // OwnedValue n'a pas de From<&str> : construction via Value + TryFrom.
        d1.insert(
            "user".to_string(),
            OwnedValue::try_from(&Value::from("yaor".to_string())).expect("valeur D-Bus valide"),
        );
        let identities = vec![
            ("unix-process".to_string(), HashMap::new()),
            ("unix-user".to_string(), d1),
        ];
        assert_eq!(pick_user(&identities).as_deref(), Some("yaor"));
    }

    #[test]
    fn pick_user_repli_sans_identite_utile() {
        assert_eq!(pick_user(&[]), None);
        let mut vide = HashMap::new();
        vide.insert(
            "autre".to_string(),
            OwnedValue::try_from(&Value::from(42)).expect("valeur D-Bus valide"),
        );
        assert_eq!(pick_user(&[("unix-user".to_string(), vide)]), None);
    }

    #[test]
    fn le_sujet_unix_session_porte_la_bonne_cle() {
        let (kind, dict) = build_subject("c1");
        assert_eq!(kind, "unix-session");
        assert_eq!(dict.len(), 1);
        assert!(dict.contains_key("session-id"));
    }

    #[test]
    fn letat_partage_transmet_annulation_et_pid() {
        let state = AuthState::default();
        assert!(!state.is_cancelled());
        state.set_helper_pid(4321);
        state.request_cancel();
        assert!(state.is_cancelled());
        state.reset();
        assert!(!state.is_cancelled());
    }
}
