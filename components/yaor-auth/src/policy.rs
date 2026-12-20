//! Politique d'authentification YAOR (ADR-035 décision C).
//!
//! Trois services PAM dédiés (fichiers `config/rootfs/etc/pam.d/`) :
//!
//! - `yaor-auth`  — vérification d'identité générale (agent polkit J1,
//!   opérations sensibles du bureau) ;
//! - `yaor-lock`  — déverrouillage de l'écran verrouillé (J4, yaor-lock) ;
//! - `yaor-login` — ouverture de session (J4, yaor-sessiond + greeter).
//!
//! Le résultat est typé ([Outcome]) et traduit en message français ; le code
//! PAM brut reste accessible pour les journaux de diagnostic (jamais le
//! secret — règle ADR-035 : aucun secret en argv/env/journaux).

/// Service PAM de vérification d'identité (polkit, opérations sensibles).
pub const SERVICE_AUTH: &str = "yaor-auth";
/// Service PAM de déverrouillage de l'écran verrouillé (J4).
pub const SERVICE_LOCK: &str = "yaor-lock";
/// Service PAM d'ouverture de session (J4, gestionnaire de connexion).
pub const SERVICE_LOGIN: &str = "yaor-login";

const KNOWN_SERVICES: [&str; 3] = [SERVICE_AUTH, SERVICE_LOCK, SERVICE_LOGIN];

/// Vrai si `name` est un service PAM YAOR connu (liste fermée — décision C).
pub fn is_known_service(name: &str) -> bool {
    KNOWN_SERVICES.contains(&name)
}

/// Libellé français d'un service YAOR (UI, messages).
pub fn service_label(name: &str) -> &'static str {
    match name {
        SERVICE_AUTH => "vérification d'identité",
        SERVICE_LOCK => "déverrouillage de l'écran",
        SERVICE_LOGIN => "ouverture de session",
        _ => "service inconnu",
    }
}

/// Résultat typé d'une tentative d'authentification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Identité vérifiée (`PAM_SUCCESS`).
    Success,
    /// Mot de passe incorrect (`PAM_AUTH_ERR`).
    AuthError,
    /// Compte inconnu (`PAM_USER_UNKNOWN`).
    UserUnknown,
    /// Tentatives épuisées (`PAM_MAXTRIES`).
    MaxTrials,
    /// Mot de passe à changer/recommencer (`PAM_NEW_AUTHTOK_REQD`).
    NewAuthtokRequired,
    /// Compte expiré (`PAM_ACCT_EXPIRED`).
    AcctExpired,
    /// Jeton expiré (`PAM_AUTHTOK_EXPIRED`).
    AuthtokExpired,
    /// Permission refusée (`PAM_PERM_DENIED`).
    PermDenied,
    /// Erreur de conversation (`PAM_CONV_ERR`) — saisie annulée ou invalide.
    ConvError,
    /// Autre erreur (système, module, jeton...).
    System,
}

/// Traduit un code de retour PAM (Linux-PAM 1.7, valeurs positives) en
/// résultat typé. Les codes non listés retombent sur [Outcome::System].
pub fn outcome_of(code: i32) -> Outcome {
    use crate::pam;
    match code {
        pam::SUCCESS => Outcome::Success,
        pam::AUTH_ERR => Outcome::AuthError,
        pam::USER_UNKNOWN => Outcome::UserUnknown,
        pam::MAXTRIES => Outcome::MaxTrials,
        pam::NEW_AUTHTOK_REQD => Outcome::NewAuthtokRequired,
        pam::ACCT_EXPIRED => Outcome::AcctExpired,
        pam::AUTHTOK_EXPIRED => Outcome::AuthtokExpired,
        pam::PERM_DENIED => Outcome::PermDenied,
        pam::CONV_ERR => Outcome::ConvError,
        _ => Outcome::System,
    }
}

/// Message français associé à un résultat (UI de saisie, journaux sûrs).
pub fn message_fr(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Success => "identité vérifiée",
        Outcome::AuthError => "mot de passe incorrect",
        Outcome::UserUnknown => "compte inconnu",
        Outcome::MaxTrials => "tentatives épuisées",
        Outcome::NewAuthtokRequired => "le mot de passe doit être modifié",
        Outcome::AcctExpired => "compte expiré",
        Outcome::AuthtokExpired => "mot de passe expiré",
        Outcome::PermDenied => "permission refusée",
        Outcome::ConvError => "saisie annulée",
        Outcome::System => "erreur du système d'authentification",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pam;

    #[test]
    fn les_trois_services_yaor_sont_connus() {
        assert!(is_known_service(SERVICE_AUTH));
        assert!(is_known_service(SERVICE_LOCK));
        assert!(is_known_service(SERVICE_LOGIN));
        assert!(!is_known_service("sudo"));
        assert!(!is_known_service(""));
        assert!(!is_known_service("YAOR-AUTH"));
    }

    #[test]
    fn chaque_code_pam_connu_tombe_bien() {
        assert_eq!(outcome_of(pam::SUCCESS), Outcome::Success);
        assert_eq!(outcome_of(pam::AUTH_ERR), Outcome::AuthError);
        assert_eq!(outcome_of(pam::USER_UNKNOWN), Outcome::UserUnknown);
        assert_eq!(outcome_of(pam::MAXTRIES), Outcome::MaxTrials);
        assert_eq!(outcome_of(pam::NEW_AUTHTOK_REQD), Outcome::NewAuthtokRequired);
        assert_eq!(outcome_of(pam::ACCT_EXPIRED), Outcome::AcctExpired);
        assert_eq!(outcome_of(pam::AUTHTOK_EXPIRED), Outcome::AuthtokExpired);
        assert_eq!(outcome_of(pam::PERM_DENIED), Outcome::PermDenied);
        assert_eq!(outcome_of(pam::CONV_ERR), Outcome::ConvError);
    }

    #[test]
    fn les_codes_inconnus_retombent_sur_systeme() {
        assert_eq!(outcome_of(pam::OPEN_ERR), Outcome::System);
        assert_eq!(outcome_of(pam::SERVICE_ERR), Outcome::System);
        assert_eq!(outcome_of(-1), Outcome::System);
        assert_eq!(outcome_of(9999), Outcome::System);
    }

    #[test]
    fn chaque_resulte_a_un_message_francais_non_vide() {
        for outcome in [
            Outcome::Success,
            Outcome::AuthError,
            Outcome::UserUnknown,
            Outcome::MaxTrials,
            Outcome::NewAuthtokRequired,
            Outcome::AcctExpired,
            Outcome::AuthtokExpired,
            Outcome::PermDenied,
            Outcome::ConvError,
            Outcome::System,
        ] {
            assert!(!message_fr(outcome).is_empty());
        }
    }

    #[test]
    fn les_libelles_de_services_sont_distincts() {
        assert_ne!(service_label(SERVICE_AUTH), service_label(SERVICE_LOCK));
        assert_ne!(service_label(SERVICE_LOCK), service_label(SERVICE_LOGIN));
        assert_eq!(service_label("inconnu"), "service inconnu");
    }
}
