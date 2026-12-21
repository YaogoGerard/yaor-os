//! yaor-auth — authentification PAM partagée YAOR (lot J0, ADR-035 décision C).
//!
//! Bibliothèque d'authentification unique pour :
//!
//! - l'agent polkit (J1) — vérification d'identité pour élever des
//!   privilèges (service PAM `yaor-auth`) ;
//! - l'écran de verrouillage (J4, `yaor-lock`) — déverrouillage de session
//!   (service PAM `yaor-lock`) ;
//! - le gestionnaire de connexion (J4, `yaor-sessiond` + greeter) —
//!   ouverture de session (service PAM `yaor-login`).
//!
//! # Règles ADR-035
//!
//! - **Aucun secret en argv, en variable d'environnement ni dans les
//!   journaux** : le mot de passe voyage uniquement par la conversation PAM
//!   (mémoire) et la copie rendue à libpam est effacée au mieux
//!   ([conversation::scrub]) ;
//! - services PAM **dédiés** ([policy::SERVICE_AUTH], [policy::SERVICE_LOCK],
//!   [policy::SERVICE_LOGIN] — fichiers `config/rootfs/etc/pam.d/`) ;
//! - l'authentification polkit passera par un `polkit-agent-helper-1`
//!   dédié (J1), distinct de cette crate.
//!
//! # Exemple
//!
//! ```no_run
//! use std::rc::Rc;
//! use yaor_auth::{authenticate, conversation::MessageKind, policy};
//!
//! let secret = Rc::new(String::new()); // saisi par l'UI (jamais en argv)
//! let s = Rc::clone(&secret);
//! // Le rappel est 'static (frontière C) : captures partagées par Rc.
//! let result = authenticate(policy::SERVICE_AUTH, "yaor", move |message| {
//!     match message.kind {
//!         MessageKind::PromptHidden => Some((*s).clone()),
//!         MessageKind::PromptVisible => Some("yaor".to_string()),
//!         MessageKind::Info | MessageKind::Error => {
//!             eprintln!("{}", message.text);
//!             None
//!         }
//!     }
//! });
//! assert!(result.is_ok());
//! ```
//!
//! # Portée J0
//!
//! `authenticate` (vérification d'identité) et les briques de résultat typé
//! sont livrées en J0. L'ouverture de session (`yaor-login`, J4) ajoutera
//! `open_session` (pam_open_session/pam_setcred) ; l'agent polkit (J1)
//! branchera `yaor-auth` sur `polkit-agent-helper-1`. `zbus`/`zvariant`
//! (épinglés dès J0, décision B) seront consommés à partir de J1/J4 pour
//! les intégrations D-Bus logind/polkit.

pub mod conversation;
pub mod pam;
pub mod policy;
pub mod tty;

/// Utilisateur courant : `getpwuid(getuid())` — l'environnement n'est pas
/// fiable (et le secret/utilisateur ne vit pas dans les variables). Utilisé
/// par `yaor-lock` et `yaor-greeter` (J3) pour l'authentification PAM ;
/// `yaor-keyring` (J2) porte sa copie équivalente.
pub fn current_username() -> Option<String> {
    let uid = unsafe { libc::getuid() };
    // SAFETY : getpwuid renvoie un pointeur valide ou NULL ; la structure
    // pointée est un stockage statique qu'il ne faut pas libérer —
    // pw_name est une chaîne C valide tant que la structure l'est.
    let pwd = unsafe { libc::getpwuid(uid) };
    if pwd.is_null() {
        return None;
    }
    // SAFETY : voir ci-dessus — pw_name valide.
    let name = unsafe { std::ffi::CStr::from_ptr((*pwd).pw_name) }
        .to_string_lossy()
        .into_owned();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

pub use conversation::{Message, MessageKind, Prompt};
pub use policy::{Outcome, SERVICE_AUTH, SERVICE_LOCK, SERVICE_LOGIN};

use std::ffi::CString;

/// Échec d'authentification : code PAM brut + résultat typé + message
/// français (le secret n'y figure jamais — ADR-035).
#[derive(Debug, Clone)]
pub struct PamFailure {
    /// Code de retour libpam (Linux-PAM 1.7, valeurs positives).
    pub code: i32,
    /// Résultat typé ([policy::outcome_of]).
    pub outcome: Outcome,
    /// Texte libpam brut (`pam_strerror`) pour le diagnostic.
    pub libpam_text: String,
}

impl std::fmt::Display for PamFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} (code {} : {})",
            policy::message_fr(self.outcome),
            self.code,
            self.libpam_text
        )
    }
}

impl std::error::Error for PamFailure {}

/// Vérifie l'identité de `user` pour le service PAM `service` (liste fermée
/// : [SERVICE_AUTH], [SERVICE_LOCK], [SERVICE_LOGIN]).
///
/// `prompt` est appelé pour chaque message de la conversation PAM : il rend
/// le jeton pour une invite ([MessageKind::PromptHidden] /
/// [MessageKind::PromptVisible]) ou `None` pour un message informationnel ;
/// `None` sur une invite **annule** la vérification (PAM_CONV_ERR). Le
/// rappel doit être `'static` (il survit à travers la frontière C jusqu'à
/// `pam_end`) : captures partagées par `Rc`/`Arc` + `RefCell`/`Mutex`.
///
/// Drapeaux : [pam::DISALLOW_NULL_AUTHTOK] — un compte sans mot de passe
/// échoue (compte desktop yaor, ADR-035 décision A).
///
/// # Erreurs
///
/// - service inconnu → [PamFailure] (code [pam::SERVICE_ERR], sans appel
///   libpam) ;
/// - échec libpam → [PamFailure] (code + [Outcome] + texte).
pub fn authenticate<F>(service: &str, user: &str, prompt: F) -> Result<(), PamFailure>
where
    F: FnMut(Message) -> Option<String> + 'static,
{
    if !policy::is_known_service(service) {
        return Err(PamFailure {
            code: pam::SERVICE_ERR,
            outcome: Outcome::System,
            libpam_text: format!("service PAM inconnu : {service}"),
        });
    }
    if user.is_empty() {
        return Err(PamFailure {
            code: pam::SERVICE_ERR,
            outcome: Outcome::System,
            libpam_text: "utilisateur vide".to_string(),
        });
    }

    let service_c = CString::new(service).map_err(|_| PamFailure {
        code: pam::SERVICE_ERR,
        outcome: Outcome::System,
        libpam_text: "nom de service invalide".to_string(),
    })?;
    let user_c = CString::new(user).map_err(|_| PamFailure {
        code: pam::SERVICE_ERR,
        outcome: Outcome::System,
        libpam_text: "nom d'utilisateur invalide".to_string(),
    })?;

    // Le rappel traverse la frontière C via un *mut Box<Prompt> : la C
    // n'emporte que des pointeurs fins, le Box<Prompt> (gras) est alloué au
    // tas. Invariant de survie (documenté dans conversation) : le holder vit
    // tant que la session PAM est ouverte et est récupéré après pam_end.
    let inner: Box<Prompt> = Box::new(prompt);
    let holder: *mut Box<Prompt> = Box::into_raw(Box::new(inner));
    let conv = pam::PamConv {
        conv: Some(conversation::c_conv),
        appdata_ptr: holder as *mut libc::c_void,
    };

    let mut pamh: *mut pam::PamHandle = std::ptr::null_mut();
    // SAFETY : pointeurs valides (CStr owned), conv valide, pamh écrit par
    // pam_start.
    let start_rc = unsafe {
        pam::pam_start(
            service_c.as_ptr(),
            user_c.as_ptr(),
            &conv,
            &mut pamh,
        )
    };
    if start_rc != pam::SUCCESS || pamh.is_null() {
        // Pas de session ouverte : la pile n'a jamais reçu le holder.
        drop(unsafe { Box::from_raw(holder) });
        return Err(PamFailure {
            code: start_rc,
            outcome: policy::outcome_of(start_rc),
            libpam_text: pam::strerror(start_rc),
        });
    }

    // SAFETY : pamh initialisé par pam_start ; la conversation (et donc le
    // holder) est sous contrôle de la pile jusqu'à pam_end.
    let auth_rc = unsafe { pam::pam_authenticate(pamh, pam::DISALLOW_NULL_AUTHTOK) };

    // Fermeture de la session PAM — après quoi plus aucun appel de
    // conversation n'est possible : le holder est récupéré.
    // SAFETY : pam_end referme la pile ; appdata n'est plus appelé ensuite.
    let _end_rc = unsafe { pam::pam_end(pamh, auth_rc) };
    // SAFETY : invariant — le holder a été donné à pam_start et pam_end a
    // rendu la main ; on récupère la possession unique (Box<Box<Prompt>>).
    drop(unsafe { Box::from_raw(holder) });

    if auth_rc == pam::SUCCESS {
        Ok(())
    } else {
        Err(PamFailure {
            code: auth_rc,
            outcome: policy::outcome_of(auth_rc),
            libpam_text: pam::strerror(auth_rc),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_service_inconnu_est_refuse_sans_appeler_libpam() {
        let result = authenticate("sudo", "root", |_m| None::<String>);
        let err = result.expect_err("sudo n'est pas un service YAOR");
        assert_eq!(err.code, pam::SERVICE_ERR);
        assert_eq!(err.outcome, Outcome::System);
    }

    #[test]
    fn un_utilisateur_vide_est_refuse() {
        let result = authenticate(SERVICE_AUTH, "", |_m| None::<String>);
        let err = result.expect_err("utilisateur vide refusé");
        assert_eq!(err.code, pam::SERVICE_ERR);
    }

    #[test]
    fn pam_failure_affiche_un_message_francais_sans_secret() {
        let failure = PamFailure {
            code: pam::AUTH_ERR,
            outcome: Outcome::AuthError,
            libpam_text: "Authentication failure".to_string(),
        };
        let text = failure.to_string();
        assert!(text.contains("mot de passe incorrect"), "message français : {text}");
        assert!(text.contains(&pam::AUTH_ERR.to_string()));
    }

    #[test]
    fn authenticate_avec_un_service_connu_ne_plante_pas() {
        // Plumbing de bout en bout : box du rappel ('static), pam_start,
        // pam_authenticate, pam_end, récupération du box — sans UB ni panic.
        //
        // Le résultat dépend de la configuration PAM locale : sur l'hôte de
        // CI comme dans l'image avant J0, « yaor-lock » n'a pas de fichier
        // /etc/pam.d — la pile est vide et libpam peut répondre SUCCESS
        // (rien à vérifier) comme une erreur typée. Seule la non-régression
        // est vérifiée ici ; l'authentification réelle est validée en QEMU
        // (lot J0/J1) contre les fichiers PAM de l'image.
        let result = authenticate(SERVICE_LOCK, "nobody", |_m| None::<String>);
        if let Err(err) = result {
            assert_ne!(err.code, pam::SUCCESS);
            let _ = policy::message_fr(err.outcome);
        }
    }
}
