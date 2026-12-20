//! Liaisons FFI manuelles vers libpam (Linux-PAM 1.7 — ADR-035 décision C).
//!
//! Valeurs, structures et signatures relevées de `<security/_pam_types.h>` et
//! `<security/pam_appl.h>` livrés dans l'image (phase `linux-pam` du build) :
//! aucun crate de bindings tiers, la surface utile est petite et stable.
//!
//! Avertissement : ce module est `unsafe` par nature (FFI). L'unsafe est
//! confiné ici et dans `conversation` (pont vers le rappel C) ; le reste de
//! la crate n'expose que de l'API sûre.

use libc::c_char;

// ---------------------------------------------------------------------------
// Codes de retour (Linux-PAM 1.7 — `_pam_types.h`, valeurs POSITIVES)
// ---------------------------------------------------------------------------

pub const SUCCESS: i32 = 0;
pub const OPEN_ERR: i32 = 1;
pub const SYMBOL_ERR: i32 = 2;
pub const SERVICE_ERR: i32 = 3;
pub const SYSTEM_ERR: i32 = 4;
pub const BUF_ERR: i32 = 5;
pub const PERM_DENIED: i32 = 6;
pub const AUTH_ERR: i32 = 7;
pub const CRED_INSUFFICIENT: i32 = 8;
pub const AUTHINFO_UNAVAIL: i32 = 9;
pub const USER_UNKNOWN: i32 = 10;
pub const MAXTRIES: i32 = 11;
pub const NEW_AUTHTOK_REQD: i32 = 12;
pub const ACCT_EXPIRED: i32 = 13;
pub const SESSION_ERR: i32 = 14;
pub const CRED_UNAVAIL: i32 = 15;
pub const CRED_EXPIRED: i32 = 16;
pub const CRED_ERR: i32 = 17;
pub const NO_MODULE_DATA: i32 = 18;
pub const CONV_ERR: i32 = 19;
pub const AUTHTOK_ERR: i32 = 20;
pub const AUTHTOK_EXPIRED: i32 = 27;
pub const MODULE_UNKNOWN: i32 = 28;
pub const BAD_ITEM: i32 = 29;
pub const CONV_AGAIN: i32 = 30;
pub const INCOMPLETE: i32 = 31;

// ---------------------------------------------------------------------------
// Drapeaux d'authentification
// ---------------------------------------------------------------------------

/// Refuse un jeton d'authentification nul (compte sans mot de passe) :
/// indispensable pour un compte desktop (ADR-035 décision A).
pub const DISALLOW_NULL_AUTHTOK: i32 = 0x0001;
/// N'émet aucun message pendant l'authentification.
pub const SILENT: i32 = 0x8000;

// ---------------------------------------------------------------------------
// Styles de message de la conversation (`_pam_types.h`)
// ---------------------------------------------------------------------------

pub const PROMPT_ECHO_OFF: i32 = 1;
pub const PROMPT_ECHO_ON: i32 = 2;
pub const ERROR_MSG: i32 = 3;
pub const TEXT_INFO: i32 = 4;

// ---------------------------------------------------------------------------
// Types d'items (`pam_set_item`/`pam_get_item`) — utiles auxJ1/J4
// ---------------------------------------------------------------------------

pub const ITEM_SERVICE: i32 = 1;
pub const ITEM_USER: i32 = 2;
pub const ITEM_TTY: i32 = 3;
pub const ITEM_RHOST: i32 = 4;
pub const ITEM_CONV: i32 = 5;
pub const ITEM_AUTHTOK: i32 = 6;
pub const ITEM_OLDAUTHTOK: i32 = 7;
pub const ITEM_RUSER: i32 = 8;
pub const ITEM_USER_PROMPT: i32 = 9;

// ---------------------------------------------------------------------------
// Structures (repr(C), miroir de `_pam_types.h`)
// ---------------------------------------------------------------------------

/// Poignée opaque de session PAM (struct pam_handle non visible).
#[repr(C)]
pub struct PamHandle {
    _private: [u8; 0],
}

/// Message émis par la pile PAM vers l'application.
#[repr(C)]
pub struct PamMessage {
    pub msg_style: i32,
    pub msg: *const c_char,
}

/// Réponse de l'application à un message. `resp` est alloué par l'application
/// (allocation système) et **libéré par libpam** (`free`) — d'où l'usage de
/// `CString::into_raw` côté `conversation`.
#[repr(C)]
pub struct PamResponse {
    pub resp: *mut c_char,
    pub resp_retcode: i32,
}

/// Fonction de conversation PAM (rappel C).
pub type PamConvFn =
    Option<extern "C" fn(num_msg: libc::c_int, msg: *const *const PamMessage,
                         resp: *mut *mut PamResponse, appdata_ptr: *mut libc::c_void) -> i32>;

/// Structure de conversation passée à `pam_start`.
#[repr(C)]
pub struct PamConv {
    pub conv: PamConvFn,
    pub appdata_ptr: *mut libc::c_void,
}

// ---------------------------------------------------------------------------
// Fonctions (signatures de `pam_appl.h` / `_pam_types.h`)
// ---------------------------------------------------------------------------

#[link(name = "pam")]
unsafe extern "C" {
    pub fn pam_start(
        service_name: *const c_char,
        user: *const c_char,
        pam_conversation: *const PamConv,
        pamh: *mut *mut PamHandle,
    ) -> i32;

    pub fn pam_end(pamh: *mut PamHandle, pam_status: i32) -> i32;

    pub fn pam_authenticate(pamh: *mut PamHandle, flags: i32) -> i32;

    pub fn pam_acct_mgmt(pamh: *mut PamHandle, flags: i32) -> i32;

    pub fn pam_setcred(pamh: *mut PamHandle, flags: i32) -> i32;

    pub fn pam_set_item(pamh: *mut PamHandle, item_type: i32, item: *const libc::c_void) -> i32;

    pub fn pam_get_item(
        pamh: *const PamHandle,
        item_type: i32,
        item: *mut *const libc::c_void,
    ) -> i32;

    pub fn pam_strerror(pamh: *const PamHandle, errnum: i32) -> *const c_char;
}

/// Texte d'erreur libpam pour un code (peut être nul si libpam ne le connaît
/// pas). Retourne une copie owned — jamais de référence vers la mémoire de
/// libpam (qui peut changer entre deux appels).
pub fn strerror(code: i32) -> String {
    // SAFETY : pam_strerror ne conserve pas le pointeur ; on le recopie
    // immédiatement. Un pointeur nul renvoie une chaîne de repli.
    let ptr = unsafe { pam_strerror(std::ptr::null(), code) };
    if ptr.is_null() {
        return format!("erreur PAM inconnue (code {code})");
    }
    // SAFETY : ptr pointe vers une chaîne C NUL-terminée tant que libpam est
    // chargé (contractuel pam_strerror).
    unsafe { std::ffi::CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pam_start_puis_pam_end_sont_sans_effet_de_bord() {
        // Un service inconnu ne charge aucun module : pam_start n'échoue pas
        // (la pile est résolue paresseusement), pam_end referme proprement.
        // Test sans authentification — aucune dépendance à la config PAM de
        // l'hôte ou de l'image.
        let conv = PamConv { conv: None, appdata_ptr: std::ptr::null_mut() };
        let mut pamh: *mut PamHandle = std::ptr::null_mut();
        let service = std::ffi::CString::new("yaor-auth-sonde-unitaire").unwrap();
        let user = std::ffi::CString::new("nobody").unwrap();
        // SAFETY : appels FFI avec des pointeurs valides et une conversation
        // vide (aucun module ne sera chargé — pas d'appel de conversation).
        let rc = unsafe {
            pam_start(
                service.as_ptr(),
                user.as_ptr(),
                &conv,
                &mut pamh,
            )
        };
        assert_eq!(rc, SUCCESS, "pam_start doit réussir pour un service inconnu");
        // SAFETY : pamh a été initialisé par pam_start.
        let rc_end = unsafe { pam_end(pamh, SUCCESS) };
        assert_eq!(rc_end, SUCCESS, "pam_end doit réussir");
    }

    #[test]
    fn strerror_rend_une_chaine_pour_les_codes_connus() {
        for code in [SUCCESS, AUTH_ERR, USER_UNKNOWN, MAXTRIES, MODULE_UNKNOWN] {
            let text = strerror(code);
            assert!(!text.is_empty(), "strerror({code}) ne doit pas être vide");
        }
    }
}
