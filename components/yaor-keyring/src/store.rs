//! Coffre chiffré du trousseau (lot J2, ADR-035 décisions B/C).
//!
//! # Format de fichier (versionné — [crate::crypto::FORMAT_VERSION])
//!
//! Un fichier par trousseau, par défaut
//! `~/.local/share/yaor/keyring/login.ykr` (XDG), posé 0600, écriture
//! atomique (temporaire + `rename`, `fsync` avant) :
//!
//! ```text
//! en-tête en clair (50 octets) :
//!   magie 8 o   « YAORKEY1 »
//!   version u16 LE
//!   m_cost u32 LE · t_cost u32 LE · p_cost u32 LE   (paramètres argon2id)
//!   sel 16 o     (fixe par coffre)
//!   nonce 12 o   (NEUF à chaque écriture — jamais réutilisé avec la même clé)
//! corps : entrées sérialisées puis scellées ChaCha20-Poly1305
//! ```
//!
//! La sérialisation des entrées est binaire, longueurs en LE (u16 pour
//! libellés/attributs, u32 pour les secrets) — format interne versionné,
//! sans dépendance (pas de JSON) : un coffre se lit toujours avec le même
//! code qui l'a écrit.
//!
//! # Hygiène des secrets
//!
//! Chaque [Item] efface son secret au drop ; [Keyring] efface les siens
//! (via le drop de ses items) et la clé maîtresse ([crate::crypto::
//! MasterKey]) s'efface au drop du coffre. Rien n'est journalisé.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::crypto::{self, CryptoError, MasterKey};

/// Longueur d'un identifiant d'entrée (octets — affichés en hexadécimal).
pub const ID_LEN: usize = 16;

/// Entrée du trousseau : libellé, attributs (appariements clé/valeur —
/// sémantique Secret Service : recherche par égalité exacte), secret brut.
#[derive(Debug, Clone)]
pub struct Item {
    /// Identifiant unique (16 octets d'aléa système).
    pub id: [u8; ID_LEN],
    /// Libellé lisible (ex. « Wi-Fi maison », « identifiant Git »).
    pub label: String,
    /// Attributs d'appariement (ex. `service=git`, `user=gerard`).
    pub attributes: BTreeMap<String, String>,
    /// Création (secondes Unix).
    pub created: i64,
    /// Dernière modification (secondes Unix).
    pub modified: i64,
    /// Secret brut — effacé au drop.
    pub secret: Vec<u8>,
}

impl Drop for Item {
    fn drop(&mut self) {
        // SAFETY : zéros dans le tampon owned ; aucune autre référence
        // n'existe pendant l'appel (style yaor-auth::conversation::scrub).
        unsafe {
            let len = self.secret.len();
            if len > 0 {
                std::ptr::write_bytes(self.secret.as_mut_ptr(), 0, len);
            }
        }
    }
}

/// Erreurs du coffre.
#[derive(Debug)]
pub enum StoreError {
    /// Entrée/sortie fichier illisible.
    Io(std::io::Error),
    /// En-tête invalide (magie, version, troncature) ou blobs incohérents.
    Format(String),
    /// Échec crypto (mot de passe erroné, fichier altéré).
    Crypto(CryptoError),
    /// [Keyring::create] sur un coffre déjà existant.
    AlreadyExists(PathBuf),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Io(err) => write!(f, "erreur fichier : {err}"),
            StoreError::Format(msg) => write!(f, "coffre invalide : {msg}"),
            StoreError::Crypto(err) => write!(f, "{err}"),
            StoreError::AlreadyExists(path) => {
                write!(f, "coffre déjà créé : {}", path.display())
            }
        }
    }
}

impl std::error::Error for StoreError {}

impl From<std::io::Error> for StoreError {
    fn from(err: std::io::Error) -> Self {
        StoreError::Io(err)
    }
}

impl From<CryptoError> for StoreError {
    fn from(err: CryptoError) -> Self {
        StoreError::Crypto(err)
    }
}

/// Coffre ouvert : entrées en mémoire, clé maîtresse dérivée.
pub struct Keyring {
    path: PathBuf,
    master: MasterKey,
    items: Vec<Item>,
}

impl Keyring {
    /// Chemin par défaut : `$XDG_DATA_HOME/yaor/keyring/login.ykr` sinon
    /// `$HOME/.local/share/yaor/keyring/login.ykr`.
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::var_os("HOME")
                    .map(|home| Path::new(&home).join(".local/share"))
                    .unwrap_or_else(|| PathBuf::from("."))
            });
        base.join("yaor").join("keyring").join("login.ykr")
    }

    /// Ouvre un coffre existant : en-tête → dérivation (sel du fichier) →
    /// ouverture AEAD (nonce du fichier) → désérialisation.
    pub fn unlock(path: &Path, password: &[u8]) -> Result<Self, StoreError> {
        let raw = std::fs::read(path)?;
        let (header, body) = split_header(&raw)?;
        let master = crypto::derive_key(password, &header.salt)?;
        let plain = crypto::open(&master, &header.nonce, body)?;
        let items = deserialize_items(&plain)?;
        Ok(Self {
            path: path.to_path_buf(),
            master,
            items,
        })
    }

    /// Crée un coffre neuf (sel + nonce aléatoires, aucune entrée) et
    /// l'écrit immédiatement. Refuse un chemin existant.
    pub fn create(path: &Path, password: &[u8]) -> Result<Self, StoreError> {
        if path.exists() {
            return Err(StoreError::AlreadyExists(path.to_path_buf()));
        }
        let salt: [u8; crypto::SALT_LEN] = crypto::random_bytes(crypto::SALT_LEN)?
            .try_into()
            .map_err(|_| StoreError::Format("sel interne".to_string()))?;
        let keyring = Self {
            path: path.to_path_buf(),
            master: crypto::derive_key(password, &salt)?,
            items: Vec::new(),
        };
        keyring.save_with_salt(&salt)?;
        Ok(keyring)
    }

    /// Réécrit le coffre : sel conservé, nonce NEUF, corps re-scellé,
    /// écriture atomique 0600.
    pub fn save(&mut self) -> Result<(), StoreError> {
        let salt: [u8; crypto::SALT_LEN] = self.read_salt()?;
        self.save_with_salt(&salt)
    }

    /// Efface les entrées en mémoire (les secrets suivent le drop de
    /// chaque [Item]) ; la clé maîtresse s'efface au drop du coffre.
    pub fn zeroize(&mut self) {
        self.items.clear();
    }

    /// Ajoute une entrée (secret moved) ; renvoie la copie conservée.
    pub fn add(
        &mut self,
        label: &str,
        attributes: &BTreeMap<String, String>,
        secret: Vec<u8>,
    ) -> Result<Item, StoreError> {
        let mut id = [0u8; ID_LEN];
        let rnd = crypto::random_bytes(ID_LEN)?;
        id.copy_from_slice(&rnd);
        let now = unix_now();
        let item = Item {
            id,
            label: label.to_string(),
            attributes: attributes.clone(),
            created: now,
            modified: now,
            secret,
        };
        self.items.push(item.clone());
        Ok(item)
    }

    /// Remplace le secret d'une entrée (modifié = maintenant).
    pub fn set_secret(&mut self, id: &[u8; ID_LEN], secret: Vec<u8>) -> Result<(), StoreError> {
        let item = self
            .find(id)
            .ok_or_else(|| StoreError::Format("entrée introuvable".to_string()))?;
        let now = unix_now();
        // Remplacement (l'ancien secret est effacé avec l'Item remplacé).
        let mut replacement = item.clone();
        replacement.secret = secret;
        replacement.modified = now;
        let pos = self.items.iter().position(|i| i.id == *id).expect("trouvé ci-dessus");
        self.items[pos] = replacement;
        Ok(())
    }

    /// Supprime une entrée ; `false` si absente. Le secret de l'entrée
    /// supprimée est effacé (drop de l'Item).
    pub fn delete(&mut self, id: &[u8; ID_LEN]) -> bool {
        if let Some(pos) = self.items.iter().position(|i| i.id == *id) {
            self.items.remove(pos);
            true
        } else {
            false
        }
    }

    /// Entrée par identifiant.
    pub fn find(&self, id: &[u8; ID_LEN]) -> Option<&Item> {
        self.items.iter().find(|i| i.id == *id)
    }

    /// Toutes les entrées (ordre de création).
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Recherche par attributs — sémantique Secret Service : une entrée
    /// correspond si elle porte TOUS les appariements (égalité exacte
    /// clé ET valeur) ; une recherche vide renvoie tout.
    pub fn search_attrs(&self, attributes: &BTreeMap<String, String>) -> Vec<usize> {
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                attributes
                    .iter()
                    .all(|(k, v)| item.attributes.get(k).is_some_and(|iv| iv == v))
            })
            .map(|(pos, _)| pos)
            .collect()
    }

    /// Recherche par libellé (contient, insensible à la casse) —
    /// commodité CLI ; le protocole Secret Service, lui, n'interroge que
    /// les attributs.
    pub fn search_label(&self, needle: &str) -> Vec<usize> {
        let needle = needle.to_lowercase();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.label.to_lowercase().contains(&needle))
            .map(|(pos, _)| pos)
            .collect()
    }

    /// Sel du coffre (relu du fichier — stable entre les écritures).
    fn read_salt(&self) -> Result<[u8; crypto::SALT_LEN], StoreError> {
        let raw = std::fs::read(&self.path)?;
        let (header, _) = split_header(&raw)?;
        Ok(header.salt)
    }

    fn save_with_salt(&self, salt: &[u8; crypto::SALT_LEN]) -> Result<(), StoreError> {
        let plain = serialize_items(&self.items);
        let nonce: [u8; crypto::NONCE_LEN] = crypto::random_bytes(crypto::NONCE_LEN)?
            .try_into()
            .map_err(|_| StoreError::Format("nonce interne".to_string()))?;
        let sealed = crypto::seal(&self.master, &nonce, &plain)?;

        let mut file = Vec::with_capacity(HEADER_LEN + sealed.len());
        file.extend_from_slice(&crypto::MAGIC);
        file.extend_from_slice(&crypto::FORMAT_VERSION.to_le_bytes());
        file.extend_from_slice(&crypto::M_COST_KIB.to_le_bytes());
        file.extend_from_slice(&crypto::T_COST.to_le_bytes());
        file.extend_from_slice(&crypto::P_COST.to_le_bytes());
        file.extend_from_slice(salt);
        file.extend_from_slice(&nonce);
        file.extend_from_slice(&sealed);

        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        atomic_write(&self.path, &file)?;
        Ok(())
    }
}

/// Taille de l'en-tête en clair (magie 8 + version 2 + 3×u32 12 + sel 16
/// + nonce 12).
const HEADER_LEN: usize = 8 + 2 + 12 + crypto::SALT_LEN + crypto::NONCE_LEN;

/// En-tête en clair du fichier.
struct Header {
    salt: [u8; crypto::SALT_LEN],
    nonce: [u8; crypto::NONCE_LEN],
}

fn split_header(raw: &[u8]) -> Result<(Header, &[u8]), StoreError> {
    if raw.len() < HEADER_LEN {
        return Err(StoreError::Format("fichier tronqué".to_string()));
    }
    if raw[..8] != crypto::MAGIC {
        return Err(StoreError::Format("magie absente — pas un coffre YAOR".to_string()));
    }
    let version = u16::from_le_bytes(raw[8..10].try_into().expect("10 octets"));
    if version != crypto::FORMAT_VERSION {
        return Err(StoreError::Format(format!(
            "version de format inconnue ({version}) — coffre illisible"
        )));
    }
    let m_cost = u32::from_le_bytes(raw[10..14].try_into().expect("4 octets"));
    let t_cost = u32::from_le_bytes(raw[14..18].try_into().expect("4 octets"));
    let p_cost = u32::from_le_bytes(raw[18..22].try_into().expect("4 octets"));
    if (m_cost, t_cost, p_cost)
        != (
            crypto::M_COST_KIB,
            crypto::T_COST,
            crypto::P_COST,
        )
    {
        return Err(StoreError::Format(format!(
            "paramètres argon2id inattendus ({m_cost}/{t_cost}/{p_cost})"
        )));
    }
    let mut salt = [0u8; crypto::SALT_LEN];
    salt.copy_from_slice(&raw[22..22 + crypto::SALT_LEN]);
    let mut nonce = [0u8; crypto::NONCE_LEN];
    let nonce_start = 22 + crypto::SALT_LEN;
    nonce.copy_from_slice(&raw[nonce_start..nonce_start + crypto::NONCE_LEN]);
    Ok((
        Header { salt, nonce },
        &raw[HEADER_LEN..],
    ))
}

/// Écriture atomique : temporaire (0600) dans le même répertoire,
/// `fsync`, puis `rename` (remplacement atomique de la destination).
fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    let tmp = path.with_file_name(format!(
        ".{}.tmp-{}",
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "coffre".to_string()),
        std::process::id()
    ));
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(StoreError::Io)?;
    // Permissions forcées : le mode d'`open` se soumet à l'umask et
    // ne s'applique qu'à la création — un temporaire résiduel d'une
    // exécution antérieure porterait sinon ses anciens droits.
    file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

// --- sérialisation binaire des entrées (longueurs LE, format interne) -----

fn serialize_items(items: &[Item]) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&(items.len() as u32).to_le_bytes());
    for item in items {
        buf.extend_from_slice(&item.id);
        push_str16(&mut buf, &item.label);
        buf.extend_from_slice(&(item.attributes.len() as u16).to_le_bytes());
        for (k, v) in &item.attributes {
            push_str16(&mut buf, k);
            push_str16(&mut buf, v);
        }
        buf.extend_from_slice(&item.created.to_le_bytes());
        buf.extend_from_slice(&item.modified.to_le_bytes());
        buf.extend_from_slice(&(item.secret.len() as u32).to_le_bytes());
        buf.extend_from_slice(&item.secret);
    }
    buf
}

fn push_str16(buf: &mut Vec<u8>, s: &str) {
    buf.extend_from_slice(&(s.len() as u16).to_le_bytes());
    buf.extend_from_slice(s.as_bytes());
}

fn deserialize_items(plain: &[u8]) -> Result<Vec<Item>, StoreError> {
    let mut r = Reader {
        bytes: plain,
        pos: 0,
    };
    let count = r.u32()? as usize;
    let mut items = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let mut id = [0u8; ID_LEN];
        id.copy_from_slice(r.take(ID_LEN)?);
        let label = r.string16()?;
        let attr_count = r.u16()? as usize;
        let mut attributes = BTreeMap::new();
        for _ in 0..attr_count {
            let k = r.string16()?;
            let v = r.string16()?;
            attributes.insert(k, v);
        }
        let created = r.i64()?;
        let modified = r.i64()?;
        let secret_len = r.u32()? as usize;
        let secret = r.take(secret_len)?.to_vec();
        items.push(Item {
            id,
            label,
            attributes,
            created,
            modified,
            secret,
        });
    }
    if r.pos != plain.len() {
        return Err(StoreError::Format("blob : octets en trop".to_string()));
    }
    Ok(items)
}

/// Lecteur borné (blob tronqué/corrompu ⇒ erreur de format, jamais de
/// panique ni de débordement).
struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], StoreError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| StoreError::Format("blob : longueur folle".to_string()))?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| StoreError::Format("blob : troncature".to_string()))?;
        self.pos = end;
        Ok(slice)
    }

    fn u16(&mut self) -> Result<u16, StoreError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32, StoreError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn i64(&mut self) -> Result<i64, StoreError> {
        let b = self.take(8)?;
        let mut arr = [0u8; 8];
        arr.copy_from_slice(b);
        Ok(i64::from_le_bytes(arr))
    }

    fn string16(&mut self) -> Result<String, StoreError> {
        let len = self.u16()? as usize;
        let s = self.take(len)?;
        String::from_utf8(s.to_vec())
            .map_err(|_| StoreError::Format("blob : UTF-8 invalide".to_string()))
    }
}

/// Hexadécimal minuscule (identifiants d'entrées — affichés/parsés par le
/// CLI ; pas de dépendance hex).
pub fn to_hex(id: &[u8; ID_LEN]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(ID_LEN * 2);
    for byte in id {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

/// Parse un identifiant hexadécimal (32 caractères) ; `None` si invalide.
pub fn parse_hex(text: &str) -> Option<[u8; ID_LEN]> {
    let bytes = text.as_bytes();
    if bytes.len() != ID_LEN * 2 {
        return None;
    }
    let mut id = [0u8; ID_LEN];
    for (i, pair) in bytes.chunks(2).enumerate() {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        id[i] = (hi * 16 + lo) as u8;
    }
    Some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("yaor-keyring-test-{}-{}", std::process::id(), name));
        p
    }

    fn attrs(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn create_ecrit_un_fichier_0600() {
        let path = temp_path("create");
        let _ = std::fs::remove_file(&path);
        let keyring = Keyring::create(&path, b"mot-de-passe").expect("création");
        drop(keyring);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).expect("métadonnées").permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "coffre posé 0600");
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn create_refuse_un_coffre_existant() {
        let path = temp_path("existe");
        let keyring = Keyring::create(&path, b"mot-de-passe").expect("création");
        drop(keyring);
        let again = Keyring::create(&path, b"mot-de-passe");
        assert!(matches!(again, Err(StoreError::AlreadyExists(_))));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn round_trip_entrées() {
        let path = temp_path("roundtrip");
        let _ = std::fs::remove_file(&path);
        let mut keyring = Keyring::create(&path, b"correct-chemin").expect("création");
        let a = keyring
            .add(
                "Wi-Fi maison",
                &attrs(&[("ssid", "maison"), ("security", "wpa2")]),
                b"secret-wifi".to_vec(),
            )
            .expect("ajout");
        let b = keyring
            .add("identifiant Git", &attrs(&[("service", "git")]), b"token-perso".to_vec())
            .expect("ajout");
        keyring.save().expect("sauvegarde");
        drop(keyring);

        let reopened = Keyring::unlock(&path, b"correct-chemin").expect("ouverture");
        assert_eq!(reopened.items().len(), 2);
        let found = reopened.find(&a.id).expect("entrée a");
        assert_eq!(found.label, "Wi-Fi maison");
        assert_eq!(found.secret, b"secret-wifi");
        assert_eq!(found.attributes.get("ssid").map(String::as_str), Some("maison"));
        let found_b = reopened.find(&b.id).expect("entrée b");
        assert_eq!(found_b.secret, b"token-perso");
        drop(reopened);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn mauvais_mot_de_passe_echoue() {
        let path = temp_path("mauvais");
        let _ = std::fs::remove_file(&path);
        let mut keyring = Keyring::create(&path, b"bon-mot-de-passe").expect("création");
        keyring
            .add("entrée", &attrs(&[]), b"secret".to_vec())
            .expect("ajout");
        keyring.save().expect("sauvegarde");
        drop(keyring);

        let result = Keyring::unlock(&path, b"mauvais-mot-de-passe");
        assert!(matches!(result, Err(StoreError::Crypto(CryptoError::Decryption))));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn fichier_altere_ou_tronque_echoue() {
        let path = temp_path("altere");
        let _ = std::fs::remove_file(&path);
        let mut keyring = Keyring::create(&path, b"mot-de-passe").expect("création");
        keyring.save().expect("sauvegarde");
        drop(keyring);

        // Corps altéré (un octet du milieu).
        let mut raw = std::fs::read(&path).expect("lecture");
        let milieu = HEADER_LEN + 3;
        raw[milieu] ^= 0x01;
        std::fs::write(&path, &raw).expect("réécriture");
        assert!(matches!(
            Keyring::unlock(&path, b"mot-de-passe"),
            Err(StoreError::Crypto(CryptoError::Decryption))
        ));

        // Troncature.
        let raw = std::fs::read(&path).expect("lecture");
        std::fs::write(&path, &raw[..raw.len() / 2]).expect("réécriture");
        assert!(matches!(
            Keyring::unlock(&path, b"mot-de-passe"),
            Err(StoreError::Crypto(_)) | Err(StoreError::Format(_))
        ));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn magie_et_version_verifiees() {
        let path = temp_path("magie");
        let mut raw = vec![0u8; HEADER_LEN + 4];
        raw[..8].copy_from_slice(b"PASBONNE");
        std::fs::write(&path, &raw).expect("écriture");
        assert!(matches!(
            Keyring::unlock(&path, b"x"),
            Err(StoreError::Format(_))
        ));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn suppression_et_recherche() {
        let path = temp_path("recherche");
        let _ = std::fs::remove_file(&path);
        let mut keyring = Keyring::create(&path, b"mot-de-passe").expect("création");
        let wifi = keyring
            .add("Wi-Fi maison", &attrs(&[("ssid", "maison")]), b"a".to_vec())
            .expect("ajout");
        keyring
            .add("Wi-Fi bureau", &attrs(&[("ssid", "bureau")]), b"b".to_vec())
            .expect("ajout");
        keyring
            .add("token Git", &attrs(&[("service", "git")]), b"c".to_vec())
            .expect("ajout");

        // Attributs : égalité exacte, tous les appariements.
        assert_eq!(keyring.search_attrs(&attrs(&[("ssid", "maison")])).len(), 1);
        assert_eq!(keyring.search_attrs(&attrs(&[("service", "git")])).len(), 1);
        assert_eq!(keyring.search_attrs(&attrs(&[])).len(), 3);
        assert_eq!(keyring.search_attrs(&attrs(&[("ssid", "inconnu")])).len(), 0);
        // Libellé : contient, insensible à la casse.
        assert_eq!(keyring.search_label("wi-fi").len(), 2);
        assert_eq!(keyring.search_label("WI-FI MAISON").len(), 1);
        assert_eq!(keyring.search_label("bureau").len(), 1);

        // Suppression : sérialisée cohérente après save/unlock.
        assert!(keyring.delete(&wifi.id));
        assert!(!keyring.delete(&wifi.id));
        keyring.save().expect("sauvegarde");
        let reopened = Keyring::unlock(&path, b"mot-de-passe").expect("ouverture");
        assert_eq!(reopened.items().len(), 2);
        assert!(reopened.find(&wifi.id).is_none());
        drop(reopened);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn set_secret_met_a_jour() {
        let path = temp_path("setsecret");
        let _ = std::fs::remove_file(&path);
        let mut keyring = Keyring::create(&path, b"mot-de-passe").expect("création");
        let item = keyring
            .add("jeton", &attrs(&[]), b"ancien".to_vec())
            .expect("ajout");
        keyring.set_secret(&item.id, b"nouveau".to_vec()).expect("remplacement");
        keyring.save().expect("sauvegarde");
        let reopened = Keyring::unlock(&path, b"mot-de-passe").expect("ouverture");
        let found = reopened.find(&item.id).expect("entrée");
        assert_eq!(found.secret, b"nouveau");
        assert!(found.modified >= item.modified);
        drop(reopened);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn hex_identifiants() {
        let id = [0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x11, 2, 3, 4, 5, 6, 7, 8, 9, 0xA0, 0xB1];
        let hex = to_hex(&id);
        assert_eq!(hex, "deadbeef00110203040506070809a0b1");
        assert_eq!(parse_hex(&hex), Some(id));
        assert_eq!(parse_hex("court"), None);
        assert_eq!(parse_hex("zzadbeef00110203040506070809a0b1"), None);
    }

    #[test]
    fn blob_serialisation_bornée() {
        // Blob tronqué au milieu d'une chaîne : erreur de format, pas de panique.
        let item = Item {
            id: [1; ID_LEN],
            label: "libellé".to_string(),
            attributes: attrs(&[("k", "v")]),
            created: 0,
            modified: 0,
            secret: vec![7; 64],
        };
        let blob = serialize_items(std::slice::from_ref(&item));
        for cut in [0, 1, 5, blob.len() / 2, blob.len() - 1] {
            // Toute troncature stricte est refusée (lecture bornée :
            // jamais de panique ni de débordement).
            assert!(deserialize_items(&blob[..cut]).is_err(), "troncature à {cut} octets");
        }
        // Blob complet : identique.
        let back = deserialize_items(&blob).expect("blob complet");
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].label, item.label);
        assert_eq!(back[0].secret, item.secret);
    }
}