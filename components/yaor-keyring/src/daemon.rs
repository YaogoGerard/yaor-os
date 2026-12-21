//! Démon `org.yaor.keyring` — API native du trousseau YAOR (lot J2,
//! option B validée par le porteur le 21/12/2026).
//!
//! # Périmètre (décision J2)
//!
//! API **native YAOR** sur le bus de session : pas de session DH ni de
//! secrets chiffrés côté D-Bus (le bus de session est local, aux
//! identifiants vérifiés par le noyau). Le dialecte Secret Service
//! freedesktop (gnome-keyring/libsecret — sessions `dh-ietf1024-…`) est
//! reporté en incrément dédié au J4 (NetworkManager), quand un client réel
//! sera dans l'image pour valider la compatibilité (constats d'enquête du
//! 21/12/2026 : ni libsecret ni libgcrypt dans l'image ; gnome-keyring
//! parle l'ancienne API à sessions chiffrées).
//!
//! # Mécanique
//!
//! - **Activation D-Bus standard** : `org.yaor.keyring.service` (bus de
//!   session) — le démon ne coûte rien tant qu'aucun client ne l'appelle ;
//! - **déverrouillage** : [KeyringDaemon::unlock] lance l'invite GUI
//!   (`yaor-keyring --prompt`, dialogue yaor-app — pattern J1), vérifie le
//!   mot de passe par PAM (crate [yaor_auth], service `yaor-auth` —
//!   `unix_chkpwd` setuid côté image) puis ouvre le coffre ; trois essais,
//!   annulation = erreur ;
//! - **siège** : l'activation D-Bus n'hérite pas de l'environnement du
//!   compositeur — le socket Wayland de la session est détecté
//!   (`$XDG_RUNTIME_DIR/wayland-*`, repli `/run/user/<uid>`) et passé
//!   explicitement au processus d'invite ;
//! - **dispatch sériel** zbus : un `Unlock` en cours met les autres appels
//!   en file (limite documentée, même moule que l'agent polkit J1).
//!
//! # Auto-déverrouillage à la connexion (J3)
//!
//! Hook prévu : le greeter (`yaor-sessiond`, J3) détiendra le secret de
//! session et l'injectera au démon après ouverture de session — méthode
//! D-Bus dédiée à ajouter en J3 (le PAM reste la porte : vérification
//! systématique, jamais de contournement).

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use zbus::interface;

use yaor_auth::conversation::{Message, MessageKind};
use yaor_auth::policy::SERVICE_AUTH;
use yaor_auth::{authenticate, Outcome, PamFailure};
use crate::store::{self, Keyring};

/// Nom du service sur le bus de session.
pub const SERVICE_NAME: &str = "org.yaor.keyring";
/// Chemin de l'objet exporté.
pub const OBJECT_PATH: &str = "/org/yaor/keyring";
/// Nombre maximal d'essais de mot de passe par déverrouillage.
const MAX_ATTEMPTS: u32 = 3;

/// Objet D-Bus exporté (`org.yaor.keyring`).
pub struct KeyringDaemon {
    user: String,
    path: PathBuf,
    /// Coffre ouvert — `None` : verrouillé.
    keyring: Option<Keyring>,
}

impl KeyringDaemon {
    pub fn new(user: String, path: PathBuf) -> Self {
        Self { user, path, keyring: None }
    }

    fn require_open(&self) -> zbus::fdo::Result<&Keyring> {
        self.keyring.as_ref().ok_or_else(|| {
            zbus::fdo::Error::Failed("trousseau verrouillé — Unlock() d'abord".to_string())
        })
    }

    fn require_open_mut(&mut self) -> zbus::fdo::Result<&mut Keyring> {
        self.keyring.as_mut().ok_or_else(|| {
            zbus::fdo::Error::Failed("trousseau verrouillé — Unlock() d'abord".to_string())
        })
    }
}

#[interface(name = "org.yaor.keyring")]
impl KeyringDaemon {
    /// Le coffre est-il verrouillé ?
    #[zbus(property)]
    fn locked(&self) -> bool {
        self.keyring.is_none()
    }

    /// Déverrouille le coffre : invite GUI (si besoin), vérification PAM,
    /// ouverture. Déjà ouvert : succès immédiat (idempotent).
    fn unlock(&mut self) -> zbus::fdo::Result<()> {
        if self.keyring.is_some() {
            return Ok(());
        }
        let password = prompt_for_password(
            &self.user,
            "Ouverture du trousseau de clés YAOR.",
            "Mot de passe :",
        )?;
        let keyring = Keyring::unlock(&self.path, password.as_bytes())
            .map_err(|err| zbus::fdo::Error::Failed(format!("{err}")))?;
        self.keyring = Some(keyring);
        Ok(())
    }

    /// Déverrouille le coffre avec un secret fourni par l'appelant
    /// (écran de connexion YAOR — lot J3) : **re-vérification PAM
    /// obligatoire**. Le greeter a déjà vérifié l'identité de
    /// l'utilisateur, mais le démon ne lui fait jamais confiance : le
    /// secret est re-présenté à la pile yaor-auth (identité seule, pas
    /// de session) AVANT toute ouverture — un mot de passe faux laisse
    /// le coffre verrouillé. Aucune porte de contournement de
    /// l'authentification (ADR-035 décision C). Déjà ouvert : succès
    /// immédiat (idempotent, comme `Unlock`).
    ///
    /// Meilleur-effort côté greeter : un coffre absent (première
    /// connexion) ou le démon injoignable ne bloquent pas l'ouverture
    /// de session — le trousseau s'ouvrira plus tard, à la demande.
    fn unlock_with_secret(&mut self, secret: String) -> zbus::fdo::Result<()> {
        if self.keyring.is_some() {
            return Ok(());
        }
        // 1. Re-vérification PAM : le secret est rendu tel quel à la
        //    conversation (pas de tty côté démon). La copie du fil est
        //    effacée après l'appel ; les copies libpam le sont par
        //    `yaor_auth::conversation`.
        {
            let mut probe = secret.clone();
            let feed = probe.clone();
            let result = authenticate(SERVICE_AUTH, &self.user, move |message: Message| {
                match message.kind {
                    MessageKind::PromptHidden => Some(feed.clone()),
                    // Le trousseau ne demande jamais de secret visible ;
                    // les messages informatifs ne sont pas journalisés
                    // ici (le démon tourne hors journal d'invite).
                    MessageKind::PromptVisible | MessageKind::Info | MessageKind::Error => None,
                }
            });
            yaor_auth::conversation::scrub(&mut probe);
            result
                .map_err(|failure| zbus::fdo::Error::Failed(pam_message_fr(&failure)))?;
        }
        // 2. Ouverture du coffre : le secret fourni est le mot de passe
        //    de la clé maîtresse (argon2id + ChaCha20-Poly1305).
        let keyring = Keyring::unlock(&self.path, secret.as_bytes())
            .map_err(|err| zbus::fdo::Error::Failed(format!("{err}")))?;
        self.keyring = Some(keyring);
        Ok(())
    }

    /// Verrouille le coffre (secrets effacés de la mémoire).
    fn lock(&mut self) -> zbus::fdo::Result<()> {
        if let Some(mut keyring) = self.keyring.take() {
            keyring.zeroize();
        }
        Ok(())
    }

    /// Ajoute une entrée ; rend l'identifiant (hexadécimal, 32 caractères).
    fn add_item(
        &mut self,
        label: String,
        attributes: HashMap<String, String>,
        secret: Vec<u8>,
    ) -> zbus::fdo::Result<String> {
        let keyring = self.require_open_mut()?;
        let item = keyring
            .add(&label, &to_btree(&attributes), secret)
            .map_err(|err| zbus::fdo::Error::Failed(format!("{err}")))?;
        keyring
            .save()
            .map_err(|err| zbus::fdo::Error::Failed(format!("{err}")))?;
        Ok(store::to_hex(&item.id))
    }

    /// Recherche : attributs (égalité exacte, tous les appariements —
    /// vocation Secret Service) puis libellé (contient, insensible à la
    /// casse — commodité). Vide/vide : tout. Rend (id, libellé, attributs,
    /// création, modification) — jamais les secrets.
    fn search_items(
        &self,
        attributes: HashMap<String, String>,
        label: String,
    ) -> zbus::fdo::Result<Vec<(String, String, HashMap<String, String>, i64, i64)>> {
        let keyring = self.require_open()?;
        let attributes = to_btree(&attributes);
        let mut positions: Vec<usize> = if attributes.is_empty() {
            (0..keyring.items().len()).collect()
        } else {
            keyring.search_attrs(&attributes)
        };
        if !label.is_empty() {
            let needle = label.to_lowercase();
            positions.retain(|&pos| keyring.items()[pos].label.to_lowercase().contains(&needle));
        }
        Ok(positions
            .iter()
            .map(|&pos| {
                let item = &keyring.items()[pos];
                (
                    store::to_hex(&item.id),
                    item.label.clone(),
                    to_hash(&item.attributes),
                    item.created,
                    item.modified,
                )
            })
            .collect())
    }

    /// Secret d'une entrée (id hexadécimal).
    fn get_secret(&self, id: String) -> zbus::fdo::Result<Vec<u8>> {
        let keyring = self.require_open()?;
        let parsed = parse_id(&id)?;
        keyring
            .find(&parsed)
            .map(|item| item.secret.clone())
            .ok_or_else(|| {
                zbus::fdo::Error::Failed(format!(
                    "entrée introuvable : {}",
                    store::to_hex(&parsed)
                ))
            })
    }

    /// Remplace le secret d'une entrée.
    fn set_secret(&mut self, id: String, secret: Vec<u8>) -> zbus::fdo::Result<()> {
        let keyring = self.require_open_mut()?;
        let id = parse_id(&id)?;
        keyring
            .set_secret(&id, secret)
            .map_err(|err| zbus::fdo::Error::Failed(format!("{err}")))?;
        keyring
            .save()
            .map_err(|err| zbus::fdo::Error::Failed(format!("{err}")))
    }

    /// Supprime une entrée ; `false` si absente.
    fn delete_item(&mut self, id: String) -> zbus::fdo::Result<bool> {
        let keyring = self.require_open_mut()?;
        let id = parse_id(&id)?;
        let deleted = keyring.delete(&id);
        if deleted {
            keyring
                .save()
                .map_err(|err| zbus::fdo::Error::Failed(format!("{err}")))?;
        }
        Ok(deleted)
    }
}

/// Identifiant hexadécimal → [u8; 16] (erreur D-Bus sinon).
fn parse_id(text: &str) -> zbus::fdo::Result<[u8; store::ID_LEN]> {
    store::parse_hex(text)
        .ok_or_else(|| zbus::fdo::Error::Failed(format!("identifiant hexadécimal attendu : {text}")))
}

/// a{ss} D-Bus (HashMap) → attributs du coffre (BTreeMap, ordre stable).
fn to_btree(map: &HashMap<String, String>) -> BTreeMap<String, String> {
    map.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// Attributs du coffre (BTreeMap) → a{ss} D-Bus (HashMap).
fn to_hash(map: &BTreeMap<String, String>) -> HashMap<String, String> {
    map.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// Démarre le démon : bus de session, nom du service, objet, park.
pub fn run_daemon() -> std::process::ExitCode {
    let user = match crate::current_username() {
        Some(user) => user,
        None => {
            eprintln!("yaor-keyring : utilisateur courant introuvable — démon non démarré");
            return std::process::ExitCode::FAILURE;
        }
    };
    let path = Keyring::default_path();
    let connection = match zbus::blocking::Connection::session() {
        Ok(connection) => connection,
        Err(err) => {
            eprintln!("yaor-keyring : bus de session inaccessible : {err}");
            return std::process::ExitCode::FAILURE;
        }
    };
    if let Err(err) = connection.request_name(SERVICE_NAME) {
        eprintln!("yaor-keyring : nom {SERVICE_NAME} non acquis : {err}");
        return std::process::ExitCode::FAILURE;
    }
    let daemon = KeyringDaemon::new(user.clone(), path.clone());
    if let Err(err) = connection.object_server().at(OBJECT_PATH, daemon) {
        eprintln!("yaor-keyring : export de l'objet impossible : {err}");
        return std::process::ExitCode::FAILURE;
    }
    eprintln!(
        "yaor-keyring : démon prêt (utilisateur {user}, coffre {})",
        path.display()
    );

    // Park : la connexion blocking zbus tient son fil interne (dispatch +
    // IO) ; le démon ne fait rien d'autre.
    loop {
        thread::sleep(Duration::from_secs(3600));
    }
}

/// Lance l'invite GUI et rend le mot de passe saisi — après vérification
/// PAM (trois essais ; annulation ou épuisement = erreur D-Bus).
fn prompt_for_password(
    user: &str,
    context: &str,
    label: &str,
) -> zbus::fdo::Result<String> {
    // Siège : l'activation D-Bus n'hérite pas de l'environnement du
    // compositeur — détection du socket Wayland de la session.
    let runtime = runtime_dir();
    let wayland = detect_wayland_display(&runtime)
        .ok_or_else(|| zbus::fdo::Error::Failed(
            "aucun siège Wayland détecté — l'invite GUI est impossible".to_string(),
        ))?;

    let exe = std::env::current_exe()
        .map_err(|err| zbus::fdo::Error::Failed(format!("chemin du binaire introuvable : {err}")))?;
    let mut child = Command::new(exe)
        .arg("--prompt")
        .env("WAYLAND_DISPLAY", &wayland)
        .env("XDG_RUNTIME_DIR", &runtime)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit()) // journal via le stdio hérité du démon
        .spawn()
        .map_err(|err| zbus::fdo::Error::Failed(format!("lancement de l'invite impossible : {err}")))?;
    let mut prompt_stdin = child
        .stdin
        .take()
        .ok_or_else(|| zbus::fdo::Error::Failed("stdin de l'invite absent".to_string()))?;
    let mut prompt_stdout = BufReader::new(
        child
            .stdout
            .take()
            .ok_or_else(|| zbus::fdo::Error::Failed("stdout de l'invite absent".to_string()))?,
    );

    let outcome = converse(user, &mut prompt_stdin, &mut prompt_stdout, context, label);

    // Nettoyage : DONE + stdin coupé — l'invite se ferme d'elle-même
    // (leçon J1 : sans cela, prompt.wait() bloquerait avec une fenêtre
    // orpheline).
    let _ = writeln!(prompt_stdin, "DONE");
    drop(prompt_stdin);
    let _ = child.wait();

    match outcome {
        Ok(password) => Ok(password),
        Err(err) => Err(err),
    }
}

/// Conversation démon ↔ invite : boucle RESPONSE → vérification PAM →
/// ERROR (retry) ou CANCEL/épuisement (échec).
fn converse(
    user: &str,
    prompt_stdin: &mut dyn Write,
    prompt_stdout: &mut BufReader<std::process::ChildStdout>,
    context: &str,
    label: &str,
) -> Result<String, zbus::fdo::Error> {
    let _ = writeln!(prompt_stdin, "MESSAGE {}", escape(context));
    let _ = writeln!(prompt_stdin, "PROMPT {}", escape(label));

    let mut attempts = 0u32;
    loop {
        let mut line = String::new();
        match prompt_stdout.read_line(&mut line) {
            Ok(0) => {
                return Err(zbus::fdo::Error::Failed(
                    "l'invite s'est fermée sans réponse".to_string(),
                ))
            }
            Ok(_) => {
                let line = line.trim_end();
                if let Some(rest) = line.strip_prefix("RESPONSE ") {
                    let password = unescape(rest);
                    match verify_password(user, &password) {
                        Ok(()) => return Ok(password),
                        Err(failure) => {
                            attempts += 1;
                            let message = pam_message_fr(&failure);
                            if attempts >= MAX_ATTEMPTS {
                                return Err(zbus::fdo::Error::Failed(format!(
                                    "{message} (essais épuisés)"
                                )));
                            }
                            let _ = writeln!(prompt_stdin, "ERROR {}", escape(&message));
                        }
                    }
                } else if line == "CANCEL" {
                    return Err(zbus::fdo::Error::Failed(
                        "annulé par l'utilisateur".to_string(),
                    ));
                }
                // Autres lignes : ignorées (protocole ouvert).
            }
            Err(err) => {
                return Err(zbus::fdo::Error::Failed(format!(
                    "lecture de l'invite impossible : {err}"
                )))
            }
        }
    }
}

/// Vérifie le mot de passe par PAM (service [SERVICE_AUTH]) — le rappel
/// rend le secret capturé par l'invite GUI (pas de tty côté démon).
fn verify_password(user: &str, password: &str) -> Result<(), PamFailure> {
    let mut secret = password.to_string();
    let feed = secret.clone();
    let result = authenticate(SERVICE_AUTH, user, move |message: Message| {
        match message.kind {
            MessageKind::Info | MessageKind::Error => {
                // Messages PAM informatifs : journal du démon (le secret
                // n'y figure jamais).
                eprintln!("yaor-keyring : PAM : {}", message.text);
                None
            }
            MessageKind::PromptHidden => Some(feed.clone()),
            // Le trousseau ne demande jamais de secret visible.
            MessageKind::PromptVisible => None,
        }
    });
    yaor_auth::conversation::scrub(&mut secret);
    result.map(|_| ())
}

/// Message français d'un échec PAM (politique yaor-auth).
fn pam_message_fr(failure: &PamFailure) -> String {
    match failure.outcome {
        Outcome::AuthError => "Mot de passe incorrect.".to_string(),
        Outcome::UserUnknown => "Utilisateur inconnu.".to_string(),
        Outcome::MaxTrials => "Tentatives épuisées.".to_string(),
        _ => yaor_auth::policy::message_fr(failure.outcome).to_string(),
    }
}

/// Répertoire d'exécution : `$XDG_RUNTIME_DIR` sinon `/run/user/<uid>`.
fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let uid = unsafe { libc::getuid() };
            PathBuf::from(format!("/run/user/{uid}"))
        })
}

/// Détecte le socket Wayland de la session : premier `wayland-*` de
/// `$XDG_RUNTIME_DIR` (tri par nom — `wayland-1` avant `wayland-10`).
fn detect_wayland_display(runtime: &std::path::Path) -> Option<String> {
    let entries = std::fs::read_dir(runtime).ok()?;
    let mut sockets: Vec<String> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("wayland-"))
        .collect();
    sockets.sort();
    sockets.into_iter().next()
}

/// Échappe une valeur pour le protocole (miroir du dialogue --prompt).
fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            other => out.push(other),
        }
    }
    out
}

/// Déchappe une valeur protocole (miroir du dialogue --prompt).
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echappement_protocole_miroir() {
        assert_eq!(escape("a\\b\nc"), "a\\\\b\\nc");
        assert_eq!(unescape("a\\\\b\\nc"), "a\\b\nc");
        assert_eq!(unescape(&escape("§ ü mot de passe")), "§ ü mot de passe");
    }

    #[test]
    fn identifiants_hex() {
        let id = store::parse_hex("deadbeef00110203040506070809a0b1").expect("id valide");
        assert_eq!(store::to_hex(&id), "deadbeef00110203040506070809a0b1");
        assert!(store::parse_hex("invalide").is_none());
    }
}