//! CLI `yaor-keyring` — gestion du trousseau de clés (lot J2, ADR-035
//! décisions B/C).
//!
//! Chaque opération : saisie du mot de passe (tty écho coupé, ou stdin
//! pipé pour les bancs), vérification d'identité PAM (crate [yaor_auth],
//! service `yaor-auth`), puis ouverture du coffre chiffré. Le même mot de
//! passe alimente la dérivation de la clé maîtresse (modèle « un seul
//! mot de passe », auto-déverrouillage en J3).
//!
//! **Aucun secret en argv, en environnement ni dans les journaux**
//! (décision C ADR-035) : `show` n'écrit le secret que sur stdout
//! explicite (scripts) ; les secrets capturés sont effacés (scrub).
//!
//! Usage :
//!   yaor-keyring init                          crée le coffre (PAM + confirmation)
//!   yaor-keyring add <label> [--attr k=v]...   ajoute un secret (saisie masquée)
//!   yaor-keyring list                          liste les entrées (id + libellé)
//!   yaor-keyring search <label> [--attr k=v]…  recherche (libellé et/ou attributs)
//!   yaor-keyring show <id>                      révèle un secret (stdout seul)
//!   yaor-keyring rm <id>                        supprime une entrée
//!   yaor-keyring check                          vérifie le mot de passe
//!
//! Codes de sortie : 0 succès, 1 authentification, 2 usage, 3 autre.

use std::collections::BTreeMap;
use std::io::Write;
use std::process::ExitCode;

use yaor_auth::conversation::{Message, MessageKind};
use yaor_auth::policy::SERVICE_AUTH;
use yaor_auth::tty::{disable_echo, is_tty, read_line};
use yaor_auth::{authenticate, Outcome, PamFailure};
use yaor_keyring::store::{self, Keyring, StoreError};

const PROG: &str = "yaor-keyring";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        // Modes internes — hors CLI : activation D-Bus
        // (org.yaor.keyring.service, bus de session) et dialogue lancé par
        // le démon au déverrouillage.
        Some("--daemon") => yaor_keyring::daemon::run_daemon(),
        Some("--prompt") => yaor_keyring::prompt::run(),
        _ => cli(&args),
    }
}

fn cli(args: &[String]) -> ExitCode {
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            // Les erreurs d'usage portent leur message ; l'usage nu (aucune
            // commande) l'a déjà affiché ; les autres sont préfices.
            match &err {
                CliError::Usage(msg) if !msg.is_empty() => eprintln!("{msg}"),
                CliError::Usage(_) => {}
                other => eprintln!("{PROG} : {other}"),
            }
            ExitCode::from(err.code())
        }
    }
}

/// Erreurs CLI et codes de sortie (convention yaor-auth : 0 ok, 1
/// authentification, 2 usage, 3 autre).
enum CliError {
    /// Erreur d'usage (message affiché sur stderr).
    Usage(String),
    /// Échec d'authentification PAM.
    Pam(PamFailure),
    /// Coffre : fichier, format ou crypto.
    Store(StoreError),
    /// Autre erreur (message français).
    Message(String),
}

impl CliError {
    fn code(&self) -> u8 {
        match self {
            CliError::Usage(_) => 2,
            CliError::Pam(PamFailure {
                outcome: Outcome::AuthError | Outcome::UserUnknown,
                ..
            }) => 1,
            CliError::Pam(_) => 3,
            CliError::Store(_) | CliError::Message(_) => 3,
        }
    }
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CliError::Usage(msg) => write!(f, "{msg}"),
            CliError::Pam(err) => write!(f, "authentification PAM : {err}"),
            CliError::Store(err) => write!(f, "{err}"),
            CliError::Message(msg) => write!(f, "{msg}"),
        }
    }
}

fn run(args: &[String]) -> Result<(), CliError> {
    match args.first().map(String::as_str) {
        None => {
            usage(&mut std::io::stderr());
            Err(CliError::Usage(String::new()))
        }
        Some("-h" | "--help" | "help") => {
            usage(&mut std::io::stdout());
            Ok(())
        }
        Some("init") => cmd_init(),
        Some("add") => cmd_add(&args[1..]),
        Some("list") => cmd_list(),
        Some("search") => cmd_search(&args[1..]),
        Some("show") => cmd_show(&args[1..]),
        Some("rm") => cmd_rm(&args[1..]),
        Some("check") => cmd_check(),
        Some(other) => {
            usage(&mut std::io::stderr());
            Err(CliError::Usage(format!("commande inconnue : {other}")))
        }
    }
}

fn usage(out: &mut dyn Write) {
    let _ = writeln!(
        out,
        "Usage : {PROG} init                          crée le coffre (mot de passe PAM + confirmation)\n\
        \x20      {PROG} add <label> [--attr k=v]...      ajoute un secret (saisie masquée)\n\
        \x20      {PROG} list                           liste les entrées (id + libellé)\n\
        \x20      {PROG} search <label> [--attr k=v]...   recherche (libellé et/ou attributs)\n\
        \x20      {PROG} show <id>                        révèle un secret (stdout seul)\n\
        \x20      {PROG} rm <id>                          supprime une entrée\n\
        \x20      {PROG} check                           vérifie le mot de passe (PAM + coffre)\n\
        \n\
        Coffre : ~/.local/share/yaor/keyring/login.ykr (XDG) — 0600, chiffré\n\
        argon2id + ChaCha20-Poly1305. Ouverture : mot de passe vérifié PAM\n\
        (service yaor-auth) et dérivé pour la clé maîtresse (lot J2, ADR-035).\n\
        Codes de sortie : 0 succès, 1 authentification, 2 usage, 3 autre."
    );
}

/// Utilisateur courant — helper partagé [yaor_keyring::current_username].
fn current_user() -> Result<String, CliError> {
    yaor_keyring::current_username()
        .ok_or_else(|| CliError::Message("utilisateur courant introuvable dans la base passwd".to_string()))
}

/// Saisie masquée : tty à écho coupé, ou stdin pipé (bancs automatisés).
/// `None` si le terminal refuse de masquer la saisie (on annule plutôt que
/// d'exposer le secret).
fn read_hidden(prompt: &str) -> Option<String> {
    if !is_tty(libc::STDIN_FILENO) {
        return read_line(libc::STDIN_FILENO);
    }
    let _guard = disable_echo(libc::STDIN_FILENO)?;
    let _ = std::io::stdout().write_all(prompt.as_bytes());
    let _ = std::io::stdout().flush();
    let line = read_line(libc::STDIN_FILENO);
    let _ = std::io::stdout().write_all(b"\n");
    line
}

/// Demande le mot de passe par la conversation PAM (écho coupé), vérifie
/// l'identité (service [yaor_auth::policy::SERVICE_AUTH]) et rend le
/// secret capturé — le même alimente la dérivation de la clé maîtresse
/// (modèle « un seul mot de passe », ADR-035 décision C).
fn prompt_password_via_pam(user: &str) -> Result<String, CliError> {
    use std::sync::{Arc, Mutex};
    let captured = Arc::new(Mutex::new(None::<String>));
    let cap = Arc::clone(&captured);
    let result = authenticate(SERVICE_AUTH, user, move |message: Message| {
        match message.kind {
            MessageKind::Info | MessageKind::Error => {
                let _ = std::io::stderr().write_all(message.text.as_bytes());
                let _ = std::io::stderr().write_all(b"\n");
                None
            }
            MessageKind::PromptVisible => {
                // Le trousseau ne demande jamais de secret visible.
                None
            }
            MessageKind::PromptHidden => match read_hidden(&message.text) {
                Some(line) => {
                    // Capture pour la dérivation KDF. Le mutex se remonte
                    // en cas d'empoisonnement (jamais de panique à
                    // travers la frontière FFI).
                    let mut guard = cap.lock().unwrap_or_else(|e| e.into_inner());
                    *guard = Some(line.clone());
                    Some(line)
                }
                None => None,
            },
        }
    });
    if let Err(err) = result {
        return Err(CliError::Pam(err));
    }
    let password = captured
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    password.ok_or_else(|| CliError::Message("aucun mot de passe saisi".to_string()))
}

/// Ouvre le coffre par défaut : mot de passe PAM (capturé) → ouverture.
/// Rend le coffre ET le mot de passe — l'appelant l'efface (scrub) en fin
/// de traitement.
fn open_keyring() -> Result<(Keyring, String), CliError> {
    let user = current_user()?;
    let mut password = prompt_password_via_pam(&user)?;
    let path = Keyring::default_path();
    let keyring = match Keyring::unlock(&path, password.as_bytes()) {
        Ok(keyring) => keyring,
        Err(StoreError::Io(err)) if err.kind() == std::io::ErrorKind::NotFound => {
            let err = CliError::Message(format!(
                "coffre non créé ({}) — lancer « {PROG} init » d'abord",
                path.display()
            ));
            yaor_auth::conversation::scrub(&mut password);
            return Err(err);
        }
        Err(other) => {
            let err = CliError::Store(other);
            yaor_auth::conversation::scrub(&mut password);
            return Err(err);
        }
    };
    Ok((keyring, password))
}

fn cmd_init() -> Result<(), CliError> {
    let user = current_user()?;
    let mut password = prompt_password_via_pam(&user)?;
    // Confirmation : une frappe fausse à la création = coffre définitivement
    // inaccessible (la clé est dérivée de ce mot de passe).
    let mut confirm = read_hidden("Confirmation : ")
        .ok_or_else(|| CliError::Message("aucune confirmation saisie".to_string()))?;
    let mismatch = confirm != password;
    yaor_auth::conversation::scrub(&mut confirm);
    if mismatch {
        yaor_auth::conversation::scrub(&mut password);
        return Err(CliError::Message("les mots de passe ne correspondent pas".to_string()));
    }
    let path = Keyring::default_path();
    let keyring = Keyring::create(&path, password.as_bytes()).map_err(CliError::Store)?;
    drop(keyring); // create a déjà écrit le coffre (0600, atomique).
    yaor_auth::conversation::scrub(&mut password);
    println!("Coffre créé : {}", path.display());
    Ok(())
}

fn cmd_add(args: &[String]) -> Result<(), CliError> {
    let (label, attributes) = parse_label_attrs(args, true)?;
    let (mut keyring, mut password) = open_keyring()?;
    let secret = read_hidden("Secret (saisie masquée) : ")
        .ok_or_else(|| CliError::Message("aucun secret saisi".to_string()))?;
    let item = keyring
        .add(&label, &attributes, secret.into_bytes())
        .map_err(CliError::Store)?;
    keyring.save().map_err(CliError::Store)?;
    println!(
        "Entrée ajoutée : {} «{}»",
        store::to_hex(&item.id),
        item.label
    );
    yaor_auth::conversation::scrub(&mut password);
    Ok(())
}

fn cmd_list() -> Result<(), CliError> {
    let (keyring, mut password) = open_keyring()?;
    print_items(keyring.items().iter().collect());
    yaor_auth::conversation::scrub(&mut password);
    Ok(())
}

fn cmd_search(args: &[String]) -> Result<(), CliError> {
    let (label, attributes) = parse_label_attrs(args, false)?;
    let (keyring, mut password) = open_keyring()?;
    // Attributs (égalité exacte, sémantique Secret Service) d'abord ;
    // libellé (contient, insensible à la casse) ensuite — commodité CLI.
    let mut positions: Vec<usize> = if attributes.is_empty() {
        (0..keyring.items().len()).collect()
    } else {
        keyring.search_attrs(&attributes)
    };
    if !label.is_empty() {
        let needle = label.to_lowercase();
        positions.retain(|&pos| keyring.items()[pos].label.to_lowercase().contains(&needle));
    }
    print_items(positions.iter().map(|&pos| &keyring.items()[pos]).collect::<Vec<_>>());
    yaor_auth::conversation::scrub(&mut password);
    Ok(())
}

fn cmd_show(args: &[String]) -> Result<(), CliError> {
    let id = parse_id(args.first())?;
    let (keyring, mut password) = open_keyring()?;
    match keyring.find(&id) {
        Some(item) => {
            // Le secret ne part QUE vers le stdout explicite (scripts) ;
            // rien n'est journalisé (décision C ADR-035).
            println!("{}", String::from_utf8_lossy(&item.secret));
        }
        None => {
            yaor_auth::conversation::scrub(&mut password);
            return Err(CliError::Message(format!(
                "aucune entrée avec l'identifiant {}",
                args[0]
            )));
        }
    }
    yaor_auth::conversation::scrub(&mut password);
    Ok(())
}

fn cmd_rm(args: &[String]) -> Result<(), CliError> {
    let id = parse_id(args.first())?;
    let (mut keyring, mut password) = open_keyring()?;
    if keyring.delete(&id) {
        keyring.save().map_err(CliError::Store)?;
        println!("Entrée {} supprimée", args[0]);
    } else {
        yaor_auth::conversation::scrub(&mut password);
        return Err(CliError::Message(format!(
            "aucune entrée avec l'identifiant {}",
            args[0]
        )));
    }
    yaor_auth::conversation::scrub(&mut password);
    Ok(())
}

fn cmd_check() -> Result<(), CliError> {
    let (mut keyring, mut password) = open_keyring()?;
    let count = keyring.items().len();
    keyring.zeroize();
    yaor_auth::conversation::scrub(&mut password);
    println!("Mot de passe OK — coffre ouvert ({count} entrée(s))");
    Ok(())
}

fn print_items(items: Vec<&yaor_keyring::store::Item>) {
    if items.is_empty() {
        println!("(aucune entrée)");
        return;
    }
    for item in items {
        println!("{}  {}", store::to_hex(&item.id), item.label);
    }
}

fn parse_id(text: Option<&String>) -> Result<[u8; store::ID_LEN], CliError> {
    let text = text.ok_or_else(|| CliError::Usage("identifiant manquant".to_string()))?;
    store::parse_hex(text)
        .ok_or_else(|| CliError::Usage(format!("identifiant hexadécimal attendu (32 caractères) : {text}")))
}

/// Parse « <label> [--attr k=v]... » ; `label_required` : true pour add,
/// false pour search (recherche par attributs seuls possible).
fn parse_label_attrs(
    args: &[String],
    label_required: bool,
) -> Result<(String, BTreeMap<String, String>), CliError> {
    let mut label: Option<String> = None;
    let mut attributes = BTreeMap::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--attr" {
            let pair = iter
                .next()
                .ok_or_else(|| CliError::Usage("--attr attend k=v".to_string()))?;
            let (k, v) = pair
                .split_once('=')
                .ok_or_else(|| CliError::Usage(format!("attribut non k=v : {pair}")))?;
            if k.is_empty() || v.is_empty() {
                return Err(CliError::Usage("--attr attend k=v non vides".to_string()));
            }
            attributes.insert(k.to_string(), v.to_string());
        } else if label.is_none() {
            label = Some(arg.clone());
        } else {
            return Err(CliError::Usage(format!("argument inattendu : {arg}")));
        }
    }
    let label = label.unwrap_or_default();
    if label_required && label.is_empty() {
        return Err(CliError::Usage("libellé manquant".to_string()));
    }
    Ok((label, attributes))
}