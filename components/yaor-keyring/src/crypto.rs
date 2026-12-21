//! Chiffrement du coffre du trousseau (lot J2, ADR-035 décision B).
//!
//! - **KDF** : argon2id (RFC 9106), m=64 Mio / t=3 / p=1 — paramètres
//!   validés par le porteur le 21/12/2026 : pic de mémoire *transitoire* à
//!   l'ouverture seulement, rien de résident (ADR-031, écart E-10) ;
//! - **AEAD** : ChaCha20-Poly1305 (RFC 8439) — rapidité logicielle
//!   constante, aucune dépendance à AES-NI ;
//! - **aléa** : `rand`/getrandom (sel, nonce, identifiants) — déjà dans
//!   l'arbre depuis J0.
//!
//! Le sel et le nonce vivent dans l'en-tête en clair du fichier
//! ([crate::store]) ; la clé maîtresse n'existe qu'en mémoire
//! ([MasterKey], effacée au drop — style yaor-auth, sans dépendance).

use std::fmt;

/// Magie de l'en-tête de fichier (8 octets).
pub const MAGIC: [u8; 8] = *b"YAORKEY1";
/// Version du format de coffre (incrémentée par tout changement cassant).
pub const FORMAT_VERSION: u16 = 1;
/// Longueur du sel (octets).
pub const SALT_LEN: usize = 16;
/// Longueur du nonce ChaCha20-Poly1305 (octets).
pub const NONCE_LEN: usize = 12;
/// Longueur de la clé maîtresse dérivée (octets).
pub const KEY_LEN: usize = 32;
/// Coût mémoire argon2id (KiB) — 64 Mio.
pub const M_COST_KIB: u32 = 64 * 1024;
/// Coût temporel argon2id (itérations).
pub const T_COST: u32 = 3;
/// Degré de parallélisme argon2id.
pub const P_COST: u32 = 1;

/// Erreurs du module crypto.
#[derive(Debug)]
pub enum CryptoError {
    /// Paramètres argon2id rejetés (ou mémoire insuffisante).
    KeyDerivation,
    /// Déchiffrement/authentification échoué : clé maîtresse erronée,
    /// fichier altéré ou en-tête incohérent.
    Decryption,
    /// Source d'aléa système indisponible (getrandom).
    Entropy,
}

impl fmt::Display for CryptoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CryptoError::KeyDerivation => {
                write!(f, "dérivation de clé impossible (argon2id)")
            }
            CryptoError::Decryption => {
                write!(f, "déchiffrement impossible : mot de passe erroné ou coffre altéré")
            }
            CryptoError::Entropy => {
                write!(f, "source d'aléa système indisponible (getrandom)")
            }
        }
    }
}

impl std::error::Error for CryptoError {}

/// Clé maîtresse dérivée : effacée au drop (écriture de zéros ciblée,
/// style [yaor_auth::conversation::scrub] — pas de dépendance zeroize).
pub struct MasterKey([u8; KEY_LEN]);

impl MasterKey {
    /// Emboîte une clé dérivée (recopie — l'appelant efface sa copie).
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }

    /// La clé sous forme de tranche (usage AEAD uniquement).
    pub fn as_slice(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

impl Drop for MasterKey {
    fn drop(&mut self) {
        // SAFETY : on écrit des zéros dans le tableau owned ; aucune autre
        // référence n'existe pendant l'appel.
        unsafe {
            std::ptr::write_bytes(self.0.as_mut_ptr(), 0, KEY_LEN);
        }
    }
}

/// Dérive la clé maîtresse : argon2id brut (sortie binaire — pas
/// d'encodage texte, l'usage est une clé AEAD).
pub fn derive_key(password: &[u8], salt: &[u8]) -> Result<MasterKey, CryptoError> {
    use argon2::{Algorithm, Argon2, Params, Version};
    let params = Params::new(M_COST_KIB, T_COST, P_COST, Some(KEY_LEN))
        .map_err(|_| CryptoError::KeyDerivation)?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = [0u8; KEY_LEN];
    argon2
        .hash_password_into(password, salt, &mut out)
        .map_err(|_| CryptoError::KeyDerivation)?;
    Ok(MasterKey::from_bytes(out))
}

/// N octets d'aléa système (sel, nonce, identifiants d'entrées).
pub fn random_bytes(n: usize) -> Result<Vec<u8>, CryptoError> {
    let mut buf = vec![0u8; n];
    getrandom::fill(&mut buf).map_err(|_| CryptoError::Entropy)?;
    Ok(buf)
}

/// Chiffre + authentifie. Le nonce est fourni par l'appelant : un nonce
/// neuf par écriture, jamais réutilisé avec la même clé maîtresse.
pub fn seal(
    key: &MasterKey,
    nonce: &[u8; NONCE_LEN],
    plaintext: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    use chacha20poly1305::{aead::Aead, ChaCha20Poly1305, Key, KeyInit, Nonce};
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key.as_slice()));
    cipher
        .encrypt(Nonce::from_slice(nonce), plaintext)
        .map_err(|_| CryptoError::Decryption)
}

/// Déchiffre + vérifie l'authenticité (échec ⇒ clé erronée ou fichier
/// altéré — l'AEAD ne distingue pas les deux, voulu).
pub fn open(
    key: &MasterKey,
    nonce: &[u8; NONCE_LEN],
    ciphertext: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    use chacha20poly1305::{aead::Aead, ChaCha20Poly1305, Key, KeyInit, Nonce};
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key.as_slice()));
    cipher
        .decrypt(Nonce::from_slice(nonce), ciphertext)
        .map_err(|_| CryptoError::Decryption)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Aléa de test (une panne d'entropie ferait échouer la suite —
    /// visible, jamais silencieuse).
    fn rnd(n: usize) -> Vec<u8> {
        random_bytes(n).expect("aléa système")
    }

    fn nonce12() -> [u8; NONCE_LEN] {
        rnd(NONCE_LEN).try_into().expect("12 octets")
    }

    #[test]
    fn derive_est_deterministe_et_sel_dependant() {
        let salt = rnd(SALT_LEN);
        let a = derive_key(b"mot-de-passe", &salt).expect("dérivation");
        let b = derive_key(b"mot-de-passe", &salt).expect("dérivation");
        assert_eq!(a.as_slice(), b.as_slice());
        let autre_sel = rnd(SALT_LEN);
        let c = derive_key(b"mot-de-passe", &autre_sel).expect("dérivation");
        assert_ne!(a.as_slice(), c.as_slice());
    }

    #[test]
    fn derive_change_avec_le_mot_de_passe() {
        let salt = rnd(SALT_LEN);
        let a = derive_key(b"correct", &salt).expect("dérivation");
        let b = derive_key(b"faux", &salt).expect("dérivation");
        assert_ne!(a.as_slice(), b.as_slice());
    }

    #[test]
    fn seal_open_round_trip() {
        let key = derive_key(b"secret", &rnd(SALT_LEN)).expect("dérivation");
        let nonce = nonce12();
        let clair = b"contenu du trousseau";
        let scelle = seal(&key, &nonce, clair).expect("chiffrement");
        assert_ne!(&scelle[..], &clair[..]);
        let ouvert = open(&key, &nonce, &scelle).expect("déchiffrement");
        assert_eq!(ouvert, clair);
    }

    #[test]
    fn mauvaise_cle_ou_nonce_echoue() {
        let key = derive_key(b"secret", &rnd(SALT_LEN)).expect("dérivation");
        let autre = derive_key(b"autre", &rnd(SALT_LEN)).expect("dérivation");
        let nonce = nonce12();
        let scelle = seal(&key, &nonce, b"donnees").expect("chiffrement");
        assert!(matches!(
            open(&autre, &nonce, &scelle),
            Err(CryptoError::Decryption)
        ));
        let nonce2 = nonce12();
        assert!(matches!(
            open(&key, &nonce2, &scelle),
            Err(CryptoError::Decryption)
        ));
    }

    #[test]
    fn fichier_altere_echoue() {
        let key = derive_key(b"secret", &rnd(SALT_LEN)).expect("dérivation");
        let nonce = nonce12();
        let mut scelle = seal(&key, &nonce, b"donnees").expect("chiffrement");
        let dernier = scelle.len() - 1;
        scelle[dernier] ^= 0x01;
        assert!(matches!(
            open(&key, &nonce, &scelle),
            Err(CryptoError::Decryption)
        ));
    }

    #[test]
    fn random_bytes_est_bien_aleatoire() {
        let a = rnd(32);
        let b = rnd(32);
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }
}