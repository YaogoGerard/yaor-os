//! Verrouillage de session (lot J3, ADR-035 décision D2).
//!
//! Déclencheurs du verrouillage :
//! - raccourci `keys.lock` (Mod+L par défaut — `policy::Action::Lock`) ;
//! - `yaor-ctl lock` : fichier trigger (`$XDG_RUNTIME_DIR/yaor-lock-
//!   trigger`) + SIGHUP au compositor, qui le constate à sa réveil ;
//! - inactivité automatique (`[session] idle-lock`, désactivé par
//!   défaut — `idle_check` toutes les 10 s).
//!
//! Le verrou lui-même est le client `yaor-lock` (ext-session-lock-v1,
//! mode `session_lock` de yaor-app), lancé par le lanceur dans un slot
//! dédié (`Launcher::spawn_lock`) : les déclencheurs peuvent se
//! succéder sans doublonner le client.
//!
//! **Déverrouillage d'urgence** (`keys.unlock`, Mod+Shift+L par
//! défaut) : intercepté par le compositor MÊME quand la session est
//! verrouillée (le client de verrou ne reçoit jamais la touche).
//! Porter de sortie quand le client de verrou est mort (smithay ne
//! déverrouille pas un client mort verrouillé) ou quand le mot de
//! passe est oublié — sans authentification, décision J3 documentée.
//! Le déverrouillage forcé : arrête le client de verrou, oublie les
//! sorties verrouillées côté smithay (sans cela le verrou suivant
//! échouerait sur « Output is already locked »), libère le focus et
//! redessine le bureau.

use std::sync::atomic::Ordering;

use smithay::input::keyboard::{KeysymHandle, ModifiersState};

use crate::state::Yaor;

/// Horodatage epoch en millisecondes (décompte d'inactivité — comparable
/// entre le compositor et les réveils, sans dépendance chrono).
pub fn epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Chemin du fichier trigger de verrouillage (`yaor-ctl lock` le pose,
/// le compositor le consomme au SIGHUP suivant).
fn trigger_path() -> std::path::PathBuf {
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    std::path::Path::new(&dir).join("yaor-lock-trigger")
}

/// Demande de verrouillage : le client `yaor-lock` est lancé (slot
/// dédié — un verrou déjà en cours n'est pas doublonné). Sans effet si
/// la session est déjà verrouillée.
pub fn request_lock(state: &mut Yaor) {
    if state.locked {
        tracing::debug!("verrou : demande ignorée (session déjà verrouillée)");
        return;
    }
    let socket = state.socket_name.clone();
    state.launcher.spawn_lock(&socket);
}

/// Déverrouillage D'URGENCE (raccourci `keys.unlock`, intercepté avant
/// le client de verrou) : sans authentification — porte de sortie du
/// client mort ou du mot de passe oublié (J3, ADR-035).
pub fn force_unlock(state: &mut Yaor) {
    if !state.locked {
        return;
    }
    tracing::warn!(
        "verrou : déverrouillage d'urgence ({} — client de verrou arrêté sans authentification)",
        crate::config::get().keys.unlock
    );
    // 1. Le client de verrou est arrêté : ses surfaces de verrou
    //    mourront avec lui, le slot est libéré.
    state.launcher.kill_lock();
    // 2. État smithay : les sorties verrouillées sont oubliées — le
    //    protocole n'a pas de déverrouillage serveur, seul
    //    `unlock_and_destroy` du client nettoie cette liste ; sans
    //    l'oubli, le verrou suivant échouerait sur « Output is already
    //    locked » (patch smithay `forget_locked_outputs`).
    state.session_lock_state.forget_locked_outputs();
    // 3. Notre état : bureau rendu de nouveau ; le focus clavier est
    //    libéré (la surface de verrou mourante ne doit pas y rester —
    //    le prochain clic ou raccourci refocusera).
    state.locked = false;
    state.lock_surfaces.clear();
    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
    state
        .seat
        .get_keyboard()
        .unwrap()
        .set_focus(state, None::<crate::focus::FocusTarget>, serial);
    state.redraw_all();
}

/// Le raccourci d'urgence correspond-il à la touche ? (même sémantique
/// que `policy::find_action` : sym brut d'abord, sym modifié en repli).
pub fn emergency_unlock_match(mods: &ModifiersState, handle: &KeysymHandle<'_>) -> bool {
    let cfg = crate::config::get();
    let Some((expected, key)) = crate::policy::parse_shortcut(&cfg.keys.unlock) else {
        return false;
    };
    let raw = handle
        .raw_syms()
        .first()
        .copied()
        .unwrap_or_else(|| handle.modified_sym());
    crate::policy::mods_match(expected, mods) && (key == raw || key == handle.modified_sym())
}

/// Fichier trigger de verrouillage (demande de `yaor-ctl lock`) : s'il
/// existe, il est consommé et le verrou se pose. Appelée au SIGHUP
/// (réveil du compositor) — le trigger est le canal : le SIGHUP seul
/// ne dit pas POURQUOI il est arrivé.
pub fn check_lock_trigger(state: &mut Yaor) {
    let path = trigger_path();
    if !path.exists() {
        return;
    }
    if let Err(e) = std::fs::remove_file(&path) {
        tracing::warn!("verrou : fichier trigger non supprimé : {e}");
        return;
    }
    tracing::info!("verrou : demande reçue (yaor-ctl lock)");
    request_lock(state);
}

/// Nettoyage au démarrage : un trigger oublié par une session
/// précédente ne doit pas verrouiller la session naissante.
pub fn clear_stale_trigger() {
    let _ = std::fs::remove_file(trigger_path());
}

/// Verrouillage automatique par inactivité (toutes les 10 s — minuterie
/// de la boucle) : `[session] idle-lock` activé, session déverrouillée,
/// aucun inhibiteur `idle-inhibit-v1` (vidéo, présentation) et
/// inactivité ≥ `idle_lock_after`. Toute entrée réarme le décompte
/// (`last_activity`, mis à jour par `process_input_event`).
pub fn idle_check(state: &mut Yaor) {
    let cfg = crate::config::get();
    if !cfg.session.idle_lock || state.locked {
        return;
    }
    if !state.idle_inhibitors.is_empty() {
        return;
    }
    let after = cfg.session.idle_lock_after.saturating_mul(1000);
    if after == 0 {
        return;
    }
    let idle_ms = epoch_ms().saturating_sub(state.last_activity.load(Ordering::Relaxed));
    if idle_ms >= after {
        tracing::info!(
            "verrou : inactivité de {} s — verrouillage automatique",
            idle_ms / 1000
        );
        request_lock(state);
    }
}

