//! Test d'intégration : conversation PAM FFI réelle (hôte de développement).
//!
//! Conduit `pam_start`/`pam_authenticate` **directement** (module public
//! [yaor_auth::pam]) contre un service PAM de l'hôte qui invite — la liste
//! fermée de [yaor_auth::policy] (yaor-auth/yaor-lock/yaor-login) n'existe
//! que sur l'image, ce test vise le plumbing FFI lui-même :
//!
//! ```text
//! YAOR_PAM_SERVICE=sudo YAOR_PAM_USER=mon-user \
//!   cargo test -p yaor-auth --test real_conv -- --ignored --nocapture
//! ```
//!
//! Un faux mot de passe : l'échec `AUTH_ERR` attendu prouve que la
//! conversation a fonctionné dans les deux sens (invite reçue, réponse
//! rendue à libpam, vérification effectuée).

use std::ffi::CString;
use std::rc::Rc;
use std::cell::RefCell;

use yaor_auth::conversation::{self, MessageKind, Prompt};
use yaor_auth::pam::{self, PamConv};
use yaor_auth::{policy, Outcome};

#[test]
#[ignore = "exige YAOR_PAM_SERVICE + un service PAM hôte qui invite (voir l'en-tête)"]
fn la_conversation_ffi_est_atteinte_par_un_service_reel() {
    let service = std::env::var("YAOR_PAM_SERVICE").expect("YAOR_PAM_SERVICE défini");
    let user = std::env::var("YAOR_PAM_USER").unwrap_or_else(|_| "root".to_string());

    let service_c = CString::new(service.clone()).unwrap();
    let user_c = CString::new(user.clone()).unwrap();

    // Le rappel est 'static (frontière C) : captures partagées par Rc.
    let collected = Rc::new(RefCell::new(Vec::new()));
    let journal = Rc::clone(&collected);
    let inner: Box<Prompt> = Box::new(move |m| {
        journal.borrow_mut().push((m.kind, m.text.clone()));
        eprintln!("[real_conv] message {:?} : {:?}", m.kind, m.text);
        match m.kind {
            MessageKind::PromptHidden => Some("mdp-test-faux".to_string()),
            _ => None,
        }
    });
    // Double boxage identique à yaor_auth::authenticate (pointeur fin à la
    // frontière C — *mut Box<Prompt>).
    let holder: *mut Box<Prompt> = Box::into_raw(Box::new(inner));
    let conv = PamConv {
        conv: Some(conversation::c_conv),
        appdata_ptr: holder as *mut libc::c_void,
    };

    let mut pamh: *mut pam::PamHandle = std::ptr::null_mut();
    // SAFETY : pointeurs valides ; pamh écrit par pam_start.
    let start_rc = unsafe {
        pam::pam_start(service_c.as_ptr(), user_c.as_ptr(), &conv, &mut pamh)
    };
    assert_eq!(start_rc, pam::SUCCESS, "pam_start doit réussir");

    // SAFETY : pamh initialisé.
    let auth_rc = unsafe { pam::pam_authenticate(pamh, pam::DISALLOW_NULL_AUTHTOK) };

    // SAFETY : pam_end referme la pile — plus aucun appel de conversation.
    unsafe { pam::pam_end(pamh, auth_rc) };
    // SAFETY : le holder a vécu tant que la pile était ouverte.
    drop(unsafe { Box::from_raw(holder) });

    let prompts = collected.borrow();
    eprintln!("[real_conv] prompts={prompts:?}");
    eprintln!("[real_conv] auth_rc={auth_rc}");
    assert!(
        !prompts.is_empty(),
        "la conversation FFI n'a jamais été appelée (auth_rc={auth_rc})"
    );
    assert!(
        prompts.iter().any(|(kind, _)| *kind == MessageKind::PromptHidden),
        "une invite masquée attendu (prompts={prompts:?})"
    );
    assert_eq!(
        policy::outcome_of(auth_rc),
        Outcome::AuthError,
        "un faux mot de passe doit donner AUTH_ERR (code {auth_rc} : {})",
        pam::strerror(auth_rc)
    );
}
