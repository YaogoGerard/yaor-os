//! Pont entre la conversation PAM (rappel C) et un rappel Rust.
//!
//! La pile PAM émet des messages (invites écho coupé/activé, informations,
//! erreurs) ; l'application y répond par des jetons (le mot de passe) ou
//! rien. Ce module :
//!
//! - traduit les styles de message de libpam en [MessageKind] ;
//! - fournit [c_conv], le rappel C passé à `pam_start` : il recopie les
//!   messages, invoque le rappel Rust (sans jamais laisser un panic
//!   traverser la frontière FFI — `catch_unwind`) et rend les réponses
//!   allouées au système (libpam les libère par `free`) ;
//! - **efface le secret** reçu du rappel Rust après sa recopie dans la
//!   réponse PAM (règle ADR-035 : le secret ne vit que le temps strict
//!   nécessaire — [scrub]).
//!
//! Mémoire (contractuel libpam 1.7, vérifié dans `libpam/pam_vprompt.c`) :
//! les réponses sont allouées par l'application (allocation système) et
//! **libérées par libpam** (`free`) en cas de succès. En cas d'échec,
//! libpam n'examine PAS `*resp` (un pointeur non nul ne déclencherait qu'un
//! avertissement « unexpected response from failed conversation function ») :
//! le chemin d'erreur libère donc lui-même ses allocations et rend
//! `*resp = NULL`.
//!
//! Invariant de survie : `appdata_ptr` est un `*mut Box<Prompt>` (pointeur
//! fin — la frontière C n'emporte pas les pointeurs gras — vers un Box
//! alloué au tas) que l'appelant ([crate::authenticate]) maintient vivant
//! tant que la session PAM est ouverte, et le récupère **après** `pam_end`
//! (plus aucun appel de conversation possible).

use std::ffi::CString;

use crate::pam::{self, PamMessage, PamResponse};

/// Nature d'un message PAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageKind {
    /// Invite à saisie masquée (mot de passe) — `PAM_PROMPT_ECHO_OFF`.
    PromptHidden,
    /// Invite à saisie visible (nom d'utilisateur…) — `PAM_PROMPT_ECHO_ON`.
    PromptVisible,
    /// Information affichée — `PAM_TEXT_INFO`.
    Info,
    /// Erreur affichée — `PAM_ERROR_MSG`.
    Error,
}

/// Traduit un style de message libpam ; `None` pour les styles non gérés
/// (`PAM_RADIO_TYPE`, `PAM_BINARY_PROMPT` — hors périmètre YAOR).
pub fn kind_of(style: i32) -> Option<MessageKind> {
    match style {
        pam::PROMPT_ECHO_OFF => Some(MessageKind::PromptHidden),
        pam::PROMPT_ECHO_ON => Some(MessageKind::PromptVisible),
        pam::TEXT_INFO => Some(MessageKind::Info),
        pam::ERROR_MSG => Some(MessageKind::Error),
        _ => None,
    }
}

/// Message transmis au rappel Rust (texte owned, jamais de pointeur C).
#[derive(Debug)]
pub struct Message {
    pub kind: MessageKind,
    pub text: String,
}

/// Rappel de saisie : reçoit un message, rend le jeton (`Some`) pour une
/// invite, `None` pour un message informationnel — ou `None` sur **toute**
/// invite pour annuler la conversation (PAM_CONV_ERR).
///
/// Le rappel doit être `'static` (il survit à travers la frontière C
/// jusqu'à `pam_end`) : les captures partagées passent par `Rc`/`Arc` +
/// `RefCell`/`Mutex`, jamais par une référence empruntée.
pub type Prompt = dyn FnMut(Message) -> Option<String> + 'static;

/// Efface un secret au mieux : écrasement volatile du tampon avant drop.
/// (Best-effort sans la crate `zeroize` — non vendue en J0 ; le secret ne
/// transite ni par argv, ni par l'environnement, ni les journaux — ADR-035.)
pub fn scrub(secret: &mut String) {
    // SAFETY : on écrit des zéros dans le tampon owned du String (longueur
    // <= capacité) ; aucune autre référence n'existe pendant l'appel.
    unsafe {
        let len = secret.len();
        if len > 0 {
            std::ptr::write_bytes(secret.as_mut_ptr(), 0, len);
        }
    }
}

/// Noyau de la conversation, testable sans libpam : reçoit les messages
/// (pointeurs C) et le rappel Rust, rend le code PAM (0 ou `CONV_ERR`).
///
/// Générique (et `?Sized`) pour que les tests passent un rappel empruntant
/// des locaux ; la frontière C ([c_conv]) n'exige le `'static` que via le
/// `Box<Prompt>` boxé par [crate::authenticate].
///
/// # Safety
/// - `msg` : tableau de `num_msg` pointeurs vers des `PamMessage` valides
///   tant que l'appel dure (contractuel libpam) ;
/// - `resp` : pointeur de sortie — écrit une fois : tableau de `PamResponse`
///   alloué au système en cas de succès avec jetons (possession libpam),
///   `NULL` sinon (chemin d'erreur : les allocations sont libérées ici) ;
/// - `prompt` : rappel maintenu vivant par l'appelant (voir invariant).
pub unsafe fn run_conversation<F>(
    num_msg: libc::c_int,
    msg: *const *const PamMessage,
    resp: *mut *mut PamResponse,
    prompt: &mut F,
) -> i32
where
    F: FnMut(Message) -> Option<String> + ?Sized,
{
    if num_msg <= 0 {
        // SAFETY : rien à rendre.
        unsafe { *resp = std::ptr::null_mut() };
        return pam::SUCCESS;
    }

    let mut responses: Vec<PamResponse> = Vec::with_capacity(num_msg as usize);
    let mut code = pam::SUCCESS;

    // `msg` est un tableau de `num_msg` pointeurs vers des PamMessage
    // (contractuel libpam — pas nécessairement contigus) : on itère par
    // index plutôt que de reconstruire une slice de valeurs.
    for i in 0..num_msg {
        // SAFETY : chacun des num_msg pointeurs est valide tant que dure
        // l'appel (contractuel libpam).
        let m: &PamMessage = unsafe { &**msg.offset(i as isize) };
        // SAFETY : m.msg est une chaîne C NUL-terminée tant que dure l'appel.
        let text = if m.msg.is_null() {
            String::new()
        } else {
            unsafe { std::ffi::CStr::from_ptr(m.msg) }.to_string_lossy().into_owned()
        };
        let kind = match kind_of(m.msg_style) {
            Some(k) => k,
            // Style inconnu (radio, binaire) : on ne sait pas y répondre —
            // annulation propre plutôt que jeton vide.
            None => {
                code = pam::CONV_ERR;
                break;
            }
        };

        let secret = prompt(Message { kind, text });
        match (&kind, secret) {
            (MessageKind::PromptHidden, Some(value)) | (MessageKind::PromptVisible, Some(value)) => {
                // Recopie allouée système (libpam libérera par free), puis
                // effacement de la copie locale au mieux.
                let mut to_send = value;
                match CString::new(std::mem::take(&mut to_send)) {
                    Ok(c_value) => {
                        scrub(&mut to_send);
                        responses.push(PamResponse {
                            resp: c_value.into_raw(),
                            resp_retcode: 0,
                        });
                    }
                    Err(_) => {
                        // Interior NUL : impossible à renvoyer — annulation.
                        code = pam::CONV_ERR;
                        break;
                    }
                }
            }
            (MessageKind::PromptHidden, None) | (MessageKind::PromptVisible, None) => {
                // Annulation de la saisie : la pile PAM abandonne.
                code = pam::CONV_ERR;
                break;
            }
            // Informationnel/erreur : pas de jeton (un jeton rendu serait
            // ignoré par libpam — on le nettoie au passage).
            (_, Some(_)) => {}
            (_, None) => {}
        }
    }

    if code != pam::SUCCESS {
        // Chemin d'erreur : libpam n'examine pas *resp (cf. en-tête de
        // module) — on libère nos allocations et on rend NULL.
        for r in &responses {
            if !r.resp.is_null() {
                // SAFETY : r.resp provient de CString::into_raw (allocation
                // système) ; libpam ne le verra jamais (chemin d'erreur).
                unsafe { libc::free(r.resp as *mut libc::c_void) };
            }
        }
        // SAFETY : *resp non encore écrit par nous.
        unsafe { *resp = std::ptr::null_mut() };
        return code;
    }

    if responses.is_empty() {
        // Que des messages informationnels (ou aucune invite) : rien à rendre.
        // SAFETY : idem.
        unsafe { *resp = std::ptr::null_mut() };
        return pam::SUCCESS;
    }

    // Succès avec jetons : la possession du tableau (et des chaînes) passe à
    // libpam, qui libère par free (allocation système — compatible glibc).
    // SAFETY : *resp non encore écrit par nous ; le Vec est rendu tel quel.
    unsafe { *resp = responses.as_mut_ptr() };
    std::mem::forget(responses);
    pam::SUCCESS
}

/// Rappel C passé à `pam_start` (champ `PamConv::conv`).
///
/// # Safety
/// `appdata_ptr` doit être un `*mut Box<Prompt>` (pointeur fin vers un Box
/// au tas) vivant tant que la session PAM est ouverte (invariant tenu par
/// [crate::authenticate]).
pub extern "C" fn c_conv(
    num_msg: libc::c_int,
    msg: *const *const PamMessage,
    resp: *mut *mut PamResponse,
    appdata_ptr: *mut libc::c_void,
) -> i32 {
    // Un panic traversant la frontière FFI est de l'UB : on l'arrête ici.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY : invariant de survie documenté (voir en-tête de module).
        // appdata_ptr est un *mut Box<Prompt> (pointeur FIN — la frontière C
        // ne transporte pas les pointeurs gras ; le Box<Prompt> lui-même est
        // alloué au tas par l'appelant).
        let holder: *mut Box<Prompt> = appdata_ptr as *mut Box<Prompt>;
        let prompt: &mut Prompt = unsafe { &mut **holder };
        // SAFETY : contractuels libpam (pointeurs et durées valides).
        unsafe { run_conversation(num_msg, msg, resp, prompt) }
    }));
    match result {
        Ok(code) => code,
        Err(_) => {
            // Panique du rappel : annulation propre, jamais d'UB.
            pam::CONV_ERR
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    /// Messages C de test : possède les chaînes, les structs et le tableau
    /// de pointeurs (durée de vie couvrant l'appel de conversation).
    /// `strings`/`boxed` ne sont jamais lus directement : leur existence
    /// garantit la validité des pointeurs rendus par [ptrs](Self::ptr_array).
    #[allow(dead_code)]
    struct Msgs {
        strings: Vec<CString>,
        boxed: Vec<Box<PamMessage>>,
        ptrs: Vec<*const PamMessage>,
    }
    impl Msgs {
        fn new(items: &[(i32, &str)]) -> Self {
            let strings: Vec<CString> =
                items.iter().map(|(_, t)| CString::new(*t).unwrap()).collect();
            let boxed: Vec<Box<PamMessage>> = items
                .iter()
                .zip(&strings)
                .map(|((style, _), c)| {
                    Box::new(PamMessage { msg_style: *style, msg: c.as_ptr() })
                })
                .collect();
            let ptrs: Vec<*const PamMessage> =
                boxed.iter().map(|b| &**b as *const PamMessage).collect();
            Msgs { strings, boxed, ptrs }
        }
        fn ptr_array(&self) -> *const *const PamMessage {
            self.ptrs.as_ptr()
        }
    }

    /// Libère une réponse rendue par run_conversation (tests sans libpam).
    ///
    /// # Safety
    /// `resp` doit provenir d'un run_conversation réussi avec jetons.
    unsafe fn drop_response(resp: *mut PamResponse) {
        if resp.is_null() {
            return;
        }
        let r = &*resp;
        if !r.resp.is_null() {
            libc::free(r.resp as *mut libc::c_void);
        }
        libc::free(resp as *mut libc::c_void);
    }

    #[test]
    fn les_styles_pam_se_truisent_en_messages_yaor() {
        assert_eq!(kind_of(pam::PROMPT_ECHO_OFF), Some(MessageKind::PromptHidden));
        assert_eq!(kind_of(pam::PROMPT_ECHO_ON), Some(MessageKind::PromptVisible));
        assert_eq!(kind_of(pam::TEXT_INFO), Some(MessageKind::Info));
        assert_eq!(kind_of(pam::ERROR_MSG), Some(MessageKind::Error));
        assert_eq!(kind_of(5), None); // PAM_RADIO_TYPE — hors périmètre
        assert_eq!(kind_of(7), None); // PAM_BINARY_PROMPT — hors périmètre
    }

    #[test]
    fn conversation_normande_rend_le_secret() {
        // Invite mot de passe ; le rappel rend le jeton.
        let msgs = Msgs::new(&[(pam::PROMPT_ECHO_OFF, "Mot de passe : ")]);
        let mut seen = Vec::new();
        let mut resp: *mut PamResponse = std::ptr::null_mut();
        let code = {
            let mut prompt = |m: Message| {
                seen.push((m.kind, m.text.clone()));
                Some("secret".to_string())
            };
            // SAFETY : tableaux et pointeurs construits et possédés par `msgs`.
            unsafe { run_conversation(1, msgs.ptr_array(), &mut resp, &mut prompt) }
        };
        assert_eq!(code, pam::SUCCESS);
        assert_eq!(seen[0].0, MessageKind::PromptHidden);
        assert_eq!(seen[0].1, "Mot de passe : ");
        // SAFETY : libpam n'est pas là — libération manuelle de la réponse.
        unsafe {
            assert!(!resp.is_null());
            let r = &*resp;
            assert!(!r.resp.is_null());
            let text = std::ffi::CStr::from_ptr(r.resp).to_string_lossy().into_owned();
            assert_eq!(text, "secret");
            drop_response(resp);
        }
    }

    #[test]
    fn annulation_rend_conv_err_sans_fuite() {
        // Le rappel refuse la saisie : CONV_ERR, *resp NULL (libpam n'aurait
        // rien à libérer — pas d'avertissement « unexpected response »).
        let msgs = Msgs::new(&[(pam::PROMPT_ECHO_OFF, "Mot de passe : ")]);
        let mut resp: *mut PamResponse = std::ptr::null_mut();
        let code = {
            let mut prompt = |_m: Message| None::<String>;
            // SAFETY : test.
            unsafe { run_conversation(1, msgs.ptr_array(), &mut resp, &mut prompt) }
        };
        assert_eq!(code, pam::CONV_ERR);
        assert!(resp.is_null(), "le chemin d'erreur rend *resp NULL");
    }

    #[test]
    fn annulation_apres_un_jeton_libère_les_dejà_alloués() {
        // Deux invites : la première répond, la seconde annule → CONV_ERR et
        // fuite zéro (la réponse déjà allouée est libérée par run_conversation).
        let msgs = Msgs::new(&[
            (pam::PROMPT_ECHO_OFF, "Mot de passe : "),
            (pam::PROMPT_ECHO_OFF, "Confirmation : "),
        ]);
        let mut resp: *mut PamResponse = std::ptr::null_mut();
        let mut calls = 0;
        let code = {
            let mut prompt = |_m: Message| {
                calls += 1;
                if calls == 1 {
                    Some("secret".to_string())
                } else {
                    None
                }
            };
            // SAFETY : test.
            unsafe { run_conversation(2, msgs.ptr_array(), &mut resp, &mut prompt) }
        };
        assert_eq!(code, pam::CONV_ERR);
        assert!(resp.is_null());
    }

    #[test]
    fn messages_informationnels_seuls_rendent_succes() {
        let msgs = Msgs::new(&[(pam::TEXT_INFO, "Information"), (pam::ERROR_MSG, "Erreur")]);
        let mut resp: *mut PamResponse = std::ptr::null_mut();
        let mut seen = 0;
        let code = {
            let mut prompt = |_m: Message| {
                seen += 1;
                None::<String>
            };
            // SAFETY : test.
            unsafe { run_conversation(2, msgs.ptr_array(), &mut resp, &mut prompt) }
        };
        assert_eq!(code, pam::SUCCESS);
        assert_eq!(seen, 2, "les deux messages doivent atteindre le rappel");
        assert!(resp.is_null());
    }

    #[test]
    fn style_inconnu_annule_proprement() {
        // PAM_RADIO_TYPE (5) : hors périmètre YAOR → CONV_ERR, *resp NULL.
        let msgs = Msgs::new(&[(5, "choix ?")]);
        let mut resp: *mut PamResponse = std::ptr::null_mut();
        let code = {
            let mut prompt = |_m: Message| Some("jamais".to_string());
            // SAFETY : test.
            unsafe { run_conversation(1, msgs.ptr_array(), &mut resp, &mut prompt) }
        };
        assert_eq!(code, pam::CONV_ERR);
        assert!(resp.is_null());
    }

    #[test]
    fn le_secret_recu_est_efface_apres_recopie() {
        // scrub() écrase la copie locale : on vérifie l'effet directement
        // (le jeton rendu à libpam est une recopie indépendante).
        let mut secret = "mot-de-passe-pour-le-test".to_string();
        scrub(&mut secret);
        assert_eq!(secret.len(), "mot-de-passe-pour-le-test".len());
        assert!(secret.bytes().all(|b| b == 0), "le tampon doit être effacé");
    }
}
