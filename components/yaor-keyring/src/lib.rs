//! yaor-keyring — trousseau de clés du bureau YAOR (lot J2, ADR-035
//! décisions B et C).
//!
//! # Rôle
//!
//! Provider **Secret Service freedesktop** natif (`org.freedesktop.secrets`)
//! : les navigateurs, Git et les clients mail en dépendent via libsecret ;
//! NetworkManager (lot J4) y stockera les PSK Wi-Fi. Coffre chiffré unique
//! par utilisateur, déverrouillé par le mot de passe du compte — vérifié
//! par PAM (crate [yaor_auth], service `yaor-auth`) **et** dérivé pour la
//! clé maîtresse : un seul secret, jamais en argv, en variable d'environnement
//! ni dans les journaux (décision C ADR-035).
//!
//! # Crypto (décision B ADR-035)
//!
//! - [crypto] : argon2id (KDF — m=64 Mio/t=3/p=1, pic transitoire à
//!   l'ouverture seulement : ADR-031, écart E-10) + ChaCha20-Poly1305
//!   (AEAD) ; clés/sel/nonce effacés au drop, aléa système `rand` ;
//! - [store] : coffre versionné (`~/.local/share/yaor/keyring/login.ykr`,
//!   XDG), 0600, écriture atomique ; entrées = id (16 o) + libellé +
//!   attributs (sémantique Secret Service : égalité exacte) + secret brut ;
//!   sérialisation binaire interne (pas de dépendance JSON).
//!
//! # CLI (binaire `yaor-keyring`)
//!
//! `init` / `add` / `list` / `search` / `show` / `rm` / `check` — chaque
//! opération authentifie d'abord l'identité (PAM), puis ouvre le coffre.
//! `show` ne écrit le secret que sur stdout explicite (scripts).
//!
//! # Phase 2 — démon natif (option B, validée par le porteur 21/12/2026)
//!
//! - [daemon] : API native `org.yaor.keyring` sur le bus de session
//!   (activation D-Bus standard) — unlock/lock, add/search/get/set/delete
//!   d'entrées. Le dialecte Secret Service freedesktop (gnome-keyring /
//!   libsecret, sessions DH) est reporté en incrément dédié au J4
//!   (NetworkManager), quand un client réel validera la compatibilité ;
//! - [prompt] : dialogue de saisie yaor-app (`yaor-keyring --prompt`,
//!   pattern J1) lancé par le démon au déverrouillage.
//!
//! Auto-déverrouillage à la connexion : hook conçu (note [daemon]),
//! implémentation J3 (le greeter détiendra le secret de session).

pub mod crypto;
pub mod daemon;
pub mod prompt;
pub mod store;

/// Utilisateur courant : `getpwuid(getuid())` — jamais l'environnement
/// (non fiable). Partagé par le CLI et le démon.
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