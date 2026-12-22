//! État et commandes système du bureau YAOR (v0.7).
//!
//! Lectures de `/sys`, `/proc`, appels à de petits binaires standards
//! (`amixer`, `systemctl`, `stat`) et, depuis J4 (ADR-036), D-Bus pour le
//! Wi-Fi (NetworkManager). Tout est facultatif — une machine sans batterie,
//! sans rétroéclairage, sans `amixer` ou sans adaptateur Wi-Fi renvoie
//! `None`, et l'interface masque simplement le contrôle correspondant.

pub mod sound;
use std::path::{Path, PathBuf};
use std::process::Command;

// --- batterie ---------------------------------------------------------------------

/// État de la batterie principale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

/// Lit la première batterie (`BAT*`) sous `root` (= `/sys/class/power_supply`).
pub fn read_battery(root: &Path) -> Option<Battery> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("BAT"))
        })
        .collect();
    dirs.sort();
    let dir = dirs.first()?;
    let percent: u32 = std::fs::read_to_string(dir.join("capacity"))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    let status = std::fs::read_to_string(dir.join("status")).unwrap_or_default();
    let status = status.trim();
    Some(Battery {
        percent: percent.min(100) as u8,
        charging: status == "Charging" || status == "Full",
    })
}

// --- rétroéclairage ---------------------------------------------------------------

/// Rétroéclairage d'écran : dossier du périphérique + niveau courant/max.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backlight {
    pub dir: PathBuf,
    pub value: u32,
    pub max: u32,
}

impl Backlight {
    /// Niveau en pourcentage (0..=100).
    pub fn percent(&self) -> u8 {
        if self.max == 0 {
            return 0;
        }
        ((self.value as u64 * 100 + self.max as u64 / 2) / self.max as u64).min(100) as u8
    }

    /// Valeur brute pour un pourcentage (jamais 0 : un écran noir est un piège).
    pub fn raw_for_percent(&self, pct: u8) -> u32 {
        let pct = pct.clamp(0, 100) as u64;
        let v = (self.max as u64 * pct + 50) / 100;
        (v as u32).clamp(1.min(self.max), self.max)
    }

    /// Applique un pourcentage ; renvoie la valeur écrite.
    pub fn set_percent(&mut self, pct: u8) -> std::io::Result<u32> {
        let raw = self.raw_for_percent(pct);
        std::fs::write(self.dir.join("brightness"), raw.to_string())?;
        self.value = raw;
        Ok(raw)
    }
}

/// Lit le premier rétroéclairage sous `root` (= `/sys/class/backlight`).
pub fn read_backlight(root: &Path) -> Option<Backlight> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    dirs.sort();
    let dir = dirs
        .into_iter()
        .find(|d| d.join("max_brightness").exists())?;
    let rd = |f: &str| -> Option<u32> {
        std::fs::read_to_string(dir.join(f))
            .ok()?
            .trim()
            .parse()
            .ok()
    };
    Some(Backlight {
        value: rd("brightness")?,
        max: rd("max_brightness")?,
        dir,
    })
}

// --- réseau -----------------------------------------------------------------------

/// Type de la liaison réseau active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetKind {
    Wifi,
    Ethernet,
}

/// Liaison réseau : interface, type, active ou non.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    pub iface: String,
    pub kind: NetKind,
    pub up: bool,
}

/// Choisit la meilleure interface sous `root` (= `/sys/class/net`) : une
/// interface active d'abord (Ethernet avant Wi-Fi), sinon la première
/// interface physique connue (hors `lo`), sinon `None`.
pub fn read_network(root: &Path) -> Option<Network> {
    let mut found: Vec<Network> = Vec::new();
    let mut names: Vec<String> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort();
    for name in names {
        if name == "lo"
            || name.starts_with("veth")
            || name.starts_with("docker")
            || name.starts_with("br-")
        {
            continue;
        }
        let dir = root.join(&name);
        let wifi = dir.join("wireless").exists() || dir.join("phy80211").exists();
        let up = std::fs::read_to_string(dir.join("operstate"))
            .map(|s| s.trim() == "up")
            .unwrap_or(false);
        found.push(Network {
            iface: name,
            kind: if wifi {
                NetKind::Wifi
            } else {
                NetKind::Ethernet
            },
            up,
        });
    }
    found
        .iter()
        .filter(|n| n.up)
        .min_by_key(|n| n.kind == NetKind::Wifi)
        .or_else(|| found.first())
        .cloned()
}

// --- Wi-Fi (NetworkManager, D-Bus) ------------------------------------------------

/// Réseau Wi-Fi découvert (scan NetworkManager).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: String,
    /// Force du signal 0..=100 (`Strength` de NetworkManager).
    pub signal: u8,
    pub secured: bool,
    pub connected: bool,
}

/// État réel d'une station Wi-Fi (pilotée par NetworkManager).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiState {
    pub device: String,
    pub powered: bool,
    /// Libellé NetworkManager : `connected`, `disconnected`, `connecting`…
    pub state: String,
    pub connected: Option<String>,
    pub networks: Vec<WifiNetwork>,
}

/// Adaptateur Wi-Fi tel que NetworkManager le décrit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiDevice {
    pub iface: String,
    pub powered: bool,
    /// `NMDeviceState` brut (30 = déconnecté, 100 = activé).
    pub state: u32,
    pub connected: Option<String>,
}

/// `NM_DEVICE_TYPE_WIFI` (l'énumération D-Bus de NetworkManager).
const NM_DEVICE_TYPE_WIFI: u32 = 2;

/// Libellé stable d'un `NMDeviceState` (l'interface ne voit jamais l'entier brut).
pub fn nm_state_label(state: u32) -> &'static str {
    match state {
        10 => "unmanaged",
        20 => "unavailable",
        30 => "disconnected",
        40..=90 => "connecting",
        100 => "connected",
        110 => "disconnecting",
        120 => "failed",
        _ => "unknown",
    }
}

/// Accès Wi-Fi : NetworkManager par D-Bus en production, factice en test.
pub trait WifiBackend {
    /// Premier adaptateur Wi-Fi — `None` = pas de matériel (l'interface masque
    /// alors le contrôle).
    fn device(&self) -> Option<WifiDevice>;
    /// Réseaux vus par `iface` (liste du scan courant).
    fn networks(&self, iface: &str, connected: Option<&str>) -> Vec<WifiNetwork>;
    fn scan(&self, iface: &str) -> Result<(), String>;
    fn connect(&self, iface: &str, ssid: &str, passphrase: Option<&str>) -> Result<(), String>;
    fn disconnect(&self, iface: &str) -> Result<(), String>;
    fn set_powered(&self, iface: &str, on: bool) -> Result<(), String>;
}

/// Lit l'état Wi-Fi avec un backend injectable (`NetworkManager` en
/// production, factice en test). `None` = pas de matériel ou réseau
/// injoignable : l'interface masque le contrôle (jamais de simulation).
pub fn read_wifi_with(backend: &dyn WifiBackend) -> Option<WifiState> {
    let dev = backend.device()?;
    let networks = backend.networks(&dev.iface, dev.connected.as_deref());
    Some(WifiState {
        device: dev.iface,
        powered: dev.powered,
        state: nm_state_label(dev.state).to_string(),
        connected: dev.connected,
        networks,
    })
}

/// État Wi-Fi réel de la machine (`None` sans adaptateur, sans NetworkManager
/// ou sur un bus injoignable).
pub fn read_wifi() -> Option<WifiState> {
    read_wifi_with(&NmWifi)
}

/// Déclenche un scan Wi-Fi réel.
pub fn wifi_scan(device: &str) -> Result<(), String> {
    NmWifi.scan(device)
}

/// Connecte l'adaptateur `device` au réseau `ssid` (phrase secrète fournie
/// pour un réseau protégé ; le profil NetworkManager est créé, ou mis à jour
/// si le secret a changé).
pub fn wifi_connect(device: &str, ssid: &str, passphrase: Option<&str>) -> Result<(), String> {
    NmWifi.connect(device, ssid, passphrase)
}

/// Déconnecte l'adaptateur.
pub fn wifi_disconnect(device: &str) -> Result<(), String> {
    NmWifi.disconnect(device)
}

/// Allume/éteint la radio Wi-Fi (`WirelessEnabled` de NetworkManager — un
/// interrupteur par machine, l'adaptateur n'est pas un paramètre).
pub fn wifi_set_powered(_device: &str, on: bool) -> Result<(), String> {
    NmWifi.set_powered(_device, on)
}

/// Proxies D-Bus de NetworkManager. Générés par zbus en version **bloquante**
/// (`gen_async = false`) : les appelants de `yaor-sys` sont synchrones.
///
/// Les propriétés sont lues sans cache (`emits_changed_signal = "false"`) :
/// chaque rafraîchissement de l'interface doit voir l'état courant, pas une
/// valeur mémorisée.
mod nm {
    use std::collections::HashMap;
    use zbus::zvariant::OwnedValue;

    #[zbus::proxy(
        interface = "org.freedesktop.NetworkManager",
        default_service = "org.freedesktop.NetworkManager",
        default_path = "/org/freedesktop/NetworkManager",
        gen_async = false
    )]
    pub trait NetworkManager {
        fn get_devices(&self) -> zbus::Result<Vec<zbus::zvariant::OwnedObjectPath>>;

        fn activate_connection(
            &self,
            connection: &zbus::zvariant::ObjectPath<'_>,
            device: &zbus::zvariant::ObjectPath<'_>,
            specific_object: &zbus::zvariant::ObjectPath<'_>,
        ) -> zbus::Result<zbus::zvariant::OwnedObjectPath>;

        fn add_and_activate_connection(
            &self,
            connection: HashMap<String, HashMap<String, OwnedValue>>,
            device: &zbus::zvariant::ObjectPath<'_>,
            specific_object: &zbus::zvariant::ObjectPath<'_>,
        ) -> zbus::Result<(zbus::zvariant::OwnedObjectPath, zbus::zvariant::OwnedObjectPath)>;

        #[zbus(property(emits_changed_signal = "false"))]
        fn wireless_enabled(&self) -> zbus::Result<bool>;

        #[zbus(property)]
        fn set_wireless_enabled(&self, on: bool) -> zbus::Result<()>;
    }

    // Les chemins sont fixés à l'exécution (un objet par périphérique) :
    // `assume_defaults` ne fournit qu'un gabarit jamais utilisé.
    #[zbus::proxy(
        interface = "org.freedesktop.NetworkManager.Device",
        default_service = "org.freedesktop.NetworkManager",
        assume_defaults = true,
        gen_async = false
    )]
    pub trait Device {
        #[zbus(property(emits_changed_signal = "false"))]
        fn interface(&self) -> zbus::Result<String>;

        #[zbus(property(emits_changed_signal = "false"))]
        fn device_type(&self) -> zbus::Result<u32>;

        #[zbus(property(emits_changed_signal = "false"))]
        fn state(&self) -> zbus::Result<u32>;

        fn disconnect(&self) -> zbus::Result<()>;
    }

    #[zbus::proxy(
        interface = "org.freedesktop.NetworkManager.Device.Wireless",
        default_service = "org.freedesktop.NetworkManager",
        assume_defaults = true,
        gen_async = false
    )]
    pub trait Wireless {
        fn get_access_points(&self) -> zbus::Result<Vec<zbus::zvariant::OwnedObjectPath>>;

        fn request_scan(&self, options: HashMap<String, OwnedValue>) -> zbus::Result<()>;

        #[zbus(property(emits_changed_signal = "false"))]
        fn active_access_point(&self) -> zbus::Result<zbus::zvariant::OwnedObjectPath>;
    }

    #[zbus::proxy(
        interface = "org.freedesktop.NetworkManager.AccessPoint",
        default_service = "org.freedesktop.NetworkManager",
        assume_defaults = true,
        gen_async = false
    )]
    pub trait AccessPoint {
        #[zbus(property(emits_changed_signal = "false"))]
        fn ssid(&self) -> zbus::Result<Vec<u8>>;

        #[zbus(property(emits_changed_signal = "false"))]
        fn strength(&self) -> zbus::Result<u8>;

        #[zbus(property(emits_changed_signal = "false"))]
        fn flags(&self) -> zbus::Result<u32>;

        #[zbus(property(emits_changed_signal = "false"))]
        fn wpa_flags(&self) -> zbus::Result<u32>;

        #[zbus(property(emits_changed_signal = "false"))]
        fn rsn_flags(&self) -> zbus::Result<u32>;
    }

    #[zbus::proxy(
        interface = "org.freedesktop.NetworkManager.Settings",
        default_service = "org.freedesktop.NetworkManager",
        default_path = "/org/freedesktop/NetworkManager/Settings",
        gen_async = false
    )]
    pub trait Settings {
        fn list_connections(&self) -> zbus::Result<Vec<zbus::zvariant::OwnedObjectPath>>;
    }

    #[zbus::proxy(
        interface = "org.freedesktop.NetworkManager.Settings.Connection",
        default_service = "org.freedesktop.NetworkManager",
        assume_defaults = true,
        gen_async = false
    )]
    pub trait Connection {
        fn get_settings(&self) -> zbus::Result<HashMap<String, HashMap<String, OwnedValue>>>;

        fn update(&self, settings: HashMap<String, HashMap<String, OwnedValue>>) -> zbus::Result<()>;
    }
}

/// Connexion D-Bus système partagée (NetworkManager, BlueZ) : zbus tient son
/// fil de dispatch et les interfaces relisent l'état à chaque action — on ne
/// rouvre pas une connexion à chaque lecture.
fn bus() -> Result<&'static zbus::blocking::Connection, String> {
    static CONN: std::sync::OnceLock<zbus::blocking::Connection> = std::sync::OnceLock::new();
    if let Some(conn) = CONN.get() {
        return Ok(conn);
    }
    let conn = zbus::blocking::Connection::system()
        .map_err(|e| format!("bus système injoignable : {e}"))?;
    let _ = CONN.set(conn);
    CONN.get().ok_or_else(|| "connexion D-Bus indisponible".to_string())
}

/// Message d'erreur lisible : le texte D-Bus du service d'abord (« Secrets
/// were required… »), sinon le nom de l'erreur.
fn dbus_error(e: zbus::Error) -> String {
    match e {
        zbus::Error::MethodError(name, message, _) => message
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| name.to_string()),
        other => other.to_string(),
    }
}

fn device_proxy<'a>(
    conn: &'a zbus::blocking::Connection,
    path: &zbus::zvariant::OwnedObjectPath,
) -> Option<nm::DeviceProxy<'a>> {
    nm::DeviceProxy::builder(conn)
        .path(path.as_str().to_string())
        .ok()?
        .build()
        .ok()
}

fn wireless_proxy<'a>(
    conn: &'a zbus::blocking::Connection,
    path: &zbus::zvariant::OwnedObjectPath,
) -> Option<nm::WirelessProxy<'a>> {
    nm::WirelessProxy::builder(conn)
        .path(path.as_str().to_string())
        .ok()?
        .build()
        .ok()
}

fn access_point_proxy<'a>(
    conn: &'a zbus::blocking::Connection,
    path: &zbus::zvariant::OwnedObjectPath,
) -> Option<nm::AccessPointProxy<'a>> {
    nm::AccessPointProxy::builder(conn)
        .path(path.as_str().to_string())
        .ok()?
        .build()
        .ok()
}

fn connection_proxy<'a>(
    conn: &'a zbus::blocking::Connection,
    path: &zbus::zvariant::OwnedObjectPath,
) -> Option<nm::ConnectionProxy<'a>> {
    nm::ConnectionProxy::builder(conn)
        .path(path.as_str().to_string())
        .ok()?
        .build()
        .ok()
}

fn obj_path(path: &zbus::zvariant::OwnedObjectPath) -> Result<zbus::zvariant::ObjectPath<'_>, String> {
    zbus::zvariant::ObjectPath::try_from(path.as_str())
        .map_err(|e| format!("chemin D-Bus : {e}"))
}

/// Chemin D-Bus du périphérique réseau nommé `iface`.
fn device_path(conn: &zbus::blocking::Connection, iface: &str) -> Result<zbus::zvariant::OwnedObjectPath, String> {
    let nm = nm::NetworkManagerProxy::new(conn).map_err(dbus_error)?;
    for path in nm.get_devices().map_err(dbus_error)? {
        let Some(dev) = device_proxy(conn, &path) else {
            continue;
        };
        if dev.interface().ok().as_deref() == Some(iface) {
            return Ok(path);
        }
    }
    Err(format!("« {iface} » inconnu de NetworkManager"))
}

/// SSID du point d'accès actif de l'adaptateur (`None` = déconnecté).
fn active_ssid(
    conn: &zbus::blocking::Connection,
    device: &zbus::zvariant::OwnedObjectPath,
) -> Result<Option<String>, String> {
    let Some(wl) = wireless_proxy(conn, device) else {
        return Err("adaptateur sans interface Wireless".to_string());
    };
    let ap = wl.active_access_point().map_err(dbus_error)?;
    if ap.as_str() == "/" {
        return Ok(None);
    }
    let Some(ap) = access_point_proxy(conn, &ap) else {
        return Ok(None);
    };
    let ssid = String::from_utf8_lossy(&ap.ssid().map_err(dbus_error)?).into_owned();
    Ok(if ssid.is_empty() { None } else { Some(ssid) })
}

fn setting_str(section: &std::collections::HashMap<String, zbus::zvariant::OwnedValue>, key: &str) -> Option<String> {
    String::try_from(&**section.get(key)?).ok()
}

/// Valeur `ay` (le SSID d'un profil NetworkManager est un tableau d'octets).
fn value_bytes(value: &zbus::zvariant::OwnedValue) -> Option<Vec<u8>> {
    Vec::<u8>::try_from(value.try_clone().ok()?).ok()
}

/// Profil NetworkManager existant pour `ssid` — on le réutilise plutôt que
/// d'empiler un doublon à chaque connexion.
fn find_profile(
    conn: &zbus::blocking::Connection,
    ssid: &str,
) -> Result<Option<zbus::zvariant::OwnedObjectPath>, String> {
    let settings = nm::SettingsProxy::new(conn).map_err(dbus_error)?;
    for path in settings.list_connections().map_err(dbus_error)? {
        let Some(profile) = connection_proxy(conn, &path) else {
            continue;
        };
        let Ok(settings) = profile.get_settings() else {
            continue;
        };
        let Some(connection) = settings.get("connection") else {
            continue;
        };
        if setting_str(connection, "type").as_deref() != Some("802-11-wireless") {
            continue;
        }
        let Some(wireless) = connection.get("802-11-wireless") else {
            continue;
        };
        if value_bytes(wireless).as_deref() != Some(ssid.as_bytes()) {
            continue;
        }
        return Ok(Some(path));
    }
    Ok(None)
}

fn ov<T>(value: T) -> zbus::zvariant::OwnedValue
where
    T: Into<zbus::zvariant::Value<'static>>,
{
    zbus::zvariant::OwnedValue::try_from(value.into()).unwrap_or_else(|_| zbus::zvariant::OwnedValue::from(0u8))
}

fn section(key: &str, value: &str) -> std::collections::HashMap<String, zbus::zvariant::OwnedValue> {
    let mut m = std::collections::HashMap::new();
    m.insert(key.to_string(), ov(value.to_string()));
    m
}

/// Profil `802-11-wireless` (`a{sa{sv}}`) : ouvert sans section sécurité,
/// WPA-PSK sinon (les secrets restent dans `system-connections`, ADR-036 D3).
fn connection_settings(ssid: &str, passphrase: Option<&str>) -> std::collections::HashMap<String, std::collections::HashMap<String, zbus::zvariant::OwnedValue>> {
    let mut settings: std::collections::HashMap<String, std::collections::HashMap<String, zbus::zvariant::OwnedValue>> =
        std::collections::HashMap::new();
    let mut connection = std::collections::HashMap::new();
    connection.insert("id".to_string(), ov(ssid.to_string()));
    connection.insert("type".to_string(), ov("802-11-wireless"));
    connection.insert("uuid".to_string(), ov(new_uuid()));
    connection.insert("autoconnect".to_string(), ov(true));
    settings.insert("connection".to_string(), connection);

    let mut wireless = std::collections::HashMap::new();
    wireless.insert("ssid".to_string(), ov(ssid.as_bytes().to_vec()));
    wireless.insert("mode".to_string(), ov("infrastructure"));
    settings.insert("802-11-wireless".to_string(), wireless);

    if let Some(passphrase) = passphrase {
        let mut security = std::collections::HashMap::new();
        security.insert("key-mgmt".to_string(), ov("wpa-psk"));
        security.insert("psk".to_string(), ov(passphrase.to_string()));
        settings.insert("802-11-wireless-security".to_string(), security);
    }

    settings.insert("ipv4".to_string(), section("method", "auto"));
    settings.insert("ipv6".to_string(), section("method", "auto"));
    settings
}

/// Identifiant de profil (UUID v4) : `/dev/urandom`, sinon dérivation du
/// temps et du pid — jamais deux profils portant le même identifiant.
fn new_uuid() -> String {
    use std::io::Read as _;
    let mut bytes = [0u8; 16];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes)).is_err() {
        let mut x = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
            ^ ((std::process::id() as u128) << 64);
        for byte in bytes.iter_mut() {
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            *byte = (x >> 33) as u8;
        }
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let mut text = String::with_capacity(36);
    for (i, byte) in bytes.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

/// Backend NetworkManager : D-Bus système, API bloquante.
struct NmWifi;

impl WifiBackend for NmWifi {
    fn device(&self) -> Option<WifiDevice> {
        let conn = bus().ok()?;
        let nm = nm::NetworkManagerProxy::new(conn).ok()?;
        let powered = nm.wireless_enabled().unwrap_or(true);
        for path in nm.get_devices().ok()? {
            let Some(dev) = device_proxy(conn, &path) else {
                continue;
            };
            if dev.device_type().unwrap_or(0) != NM_DEVICE_TYPE_WIFI {
                continue;
            }
            let iface = dev.interface().ok()?;
            return Some(WifiDevice {
                iface,
                powered,
                state: dev.state().unwrap_or(0),
                connected: active_ssid(conn, &path).ok().flatten(),
            });
        }
        None
    }

    fn networks(&self, iface: &str, connected: Option<&str>) -> Vec<WifiNetwork> {
        let Some(conn) = bus().ok() else {
            return Vec::new();
        };
        let Ok(device) = device_path(conn, iface) else {
            return Vec::new();
        };
        let Some(wl) = wireless_proxy(conn, &device) else {
            return Vec::new();
        };
        let Ok(access_points) = wl.get_access_points() else {
            return Vec::new();
        };
        // Un SSID peut apparaître plusieurs fois (plages, canaux) : on garde
        // la plus forte, puis on trie par force décroissante.
        let mut seen: std::collections::HashMap<String, WifiNetwork> = std::collections::HashMap::new();
        for path in access_points {
            let Some(ap) = access_point_proxy(conn, &path) else {
                continue;
            };
            let Ok(raw) = ap.ssid() else {
                continue;
            };
            let ssid = String::from_utf8_lossy(&raw).into_owned();
            if ssid.is_empty() {
                continue;
            }
            let network = WifiNetwork {
                ssid: ssid.clone(),
                signal: ap.strength().unwrap_or(0),
                secured: ap.flags().unwrap_or(0) & 1 != 0
                    || ap.wpa_flags().unwrap_or(0) != 0
                    || ap.rsn_flags().unwrap_or(0) != 0,
                connected: connected == Some(ssid.as_str()),
            };
            let keep = match seen.get(&ssid) {
                Some(old) => network.signal > old.signal,
                None => true,
            };
            if keep {
                seen.insert(ssid, network);
            }
        }
        let mut networks: Vec<WifiNetwork> = seen.into_values().collect();
        networks.sort_by(|a, b| b.signal.cmp(&a.signal).then_with(|| a.ssid.cmp(&b.ssid)));
        networks
    }

    fn scan(&self, iface: &str) -> Result<(), String> {
        let conn = bus()?;
        let device = device_path(conn, iface)?;
        let Some(wl) = wireless_proxy(conn, &device) else {
            return Err("adaptateur sans interface Wireless".to_string());
        };
        match wl.request_scan(std::collections::HashMap::new()) {
            Ok(()) => Ok(()),
            Err(e) => {
                let message = dbus_error(e);
                // Scan déjà en cours : rien à faire de plus.
                if message.contains("not allowed immediately") {
                    Ok(())
                } else {
                    Err(message)
                }
            }
        }
    }

    fn connect(&self, iface: &str, ssid: &str, passphrase: Option<&str>) -> Result<(), String> {
        let conn = bus()?;
        let device = device_path(conn, iface)?;
        let dev = obj_path(&device)?;
        let root = zbus::zvariant::ObjectPath::try_from("/")
            .map_err(|e| format!("chemin D-Bus : {e}"))?;
        let nm = nm::NetworkManagerProxy::new(conn).map_err(dbus_error)?;
        if let Some(profile) = find_profile(conn, ssid)? {
            if let Some(passphrase) = passphrase {
                let Some(connection) = connection_proxy(conn, &profile) else {
                    return Err(format!("profil « {ssid} » illisible"));
                };
                let mut settings = connection.get_settings().map_err(dbus_error)?;
                let mut security = std::collections::HashMap::new();
                security.insert("key-mgmt".to_string(), ov("wpa-psk"));
                security.insert("psk".to_string(), ov(passphrase.to_string()));
                settings.insert("802-11-wireless-security".to_string(), security);
                connection.update(settings).map_err(dbus_error)?;
            }
            let existing = obj_path(&profile)?;
            nm.activate_connection(&existing, &dev, &root).map_err(dbus_error)?;
            return Ok(());
        }
        nm.add_and_activate_connection(connection_settings(ssid, passphrase), &dev, &root)
            .map_err(dbus_error)?;
        Ok(())
    }

    fn disconnect(&self, iface: &str) -> Result<(), String> {
        let conn = bus()?;
        let device = device_path(conn, iface)?;
        let Some(dev) = device_proxy(conn, &device) else {
            return Err(format!("« {iface} » inconnu de NetworkManager"));
        };
        dev.disconnect().map_err(dbus_error)
    }

    fn set_powered(&self, _iface: &str, on: bool) -> Result<(), String> {
        let conn = bus()?;
        let nm = nm::NetworkManagerProxy::new(conn).map_err(dbus_error)?;
        nm.set_wireless_enabled(on).map_err(dbus_error)
    }
}

// --- Bluetooth (org.bluez, D-Bus) -------------------------------------------------

/// Adaptateur Bluetooth tel que BlueZ le décrit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BtAdapter {
    /// Chemin D-Bus (`/org/bluez/hci0`).
    pub path: String,
    /// Adresse matérielle (`AA:BB:CC:DD:EE:FF`).
    pub address: String,
    /// Nom visible (`Alias` de BlueZ).
    pub alias: String,
    pub powered: bool,
    pub discoverable: bool,
    /// Recherche d'appareils en cours.
    pub discovering: bool,
}

/// Périphérique Bluetooth connu ou vu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BtDevice {
    pub address: String,
    /// Chemin D-Bus (`/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF`).
    pub path: String,
    /// Nom annoncé, ou l'adresse si l'appareil ne se nomme pas.
    pub name: String,
    pub paired: bool,
    pub connected: bool,
}

/// État du Bluetooth de la machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BtState {
    pub adapter: BtAdapter,
    pub devices: Vec<BtDevice>,
}

/// Accès Bluetooth : BlueZ par D-Bus en production, factice en test.
pub trait BtBackend {
    /// Adaptateur et appareils — `None` = pas d'adaptateur ou bluetoothd
    /// injoignable (l'interface masque alors le contrôle).
    fn state(&self) -> Option<BtState>;
    fn set_powered(&self, on: bool) -> Result<(), String>;
    fn set_discoverable(&self, on: bool) -> Result<(), String>;
    fn start_discovery(&self) -> Result<(), String>;
    fn connect(&self, address: &str) -> Result<(), String>;
    fn disconnect(&self, address: &str) -> Result<(), String>;
    fn pair(&self, address: &str) -> Result<(), String>;
    fn remove(&self, address: &str) -> Result<(), String>;
}

/// État Bluetooth lu via un backend injectable (`Bluez` en production,
/// factice en test). `None` = pas d'adaptateur : l'interface masque le
/// contrôle (jamais de simulation).
pub fn read_bluetooth_with(backend: &dyn BtBackend) -> Option<BtState> {
    backend.state()
}

/// État Bluetooth réel de la machine (`None` sans adaptateur, sans
/// bluetoothd ou sur un bus injoignable).
pub fn read_bluetooth() -> Option<BtState> {
    read_bluetooth_with(&Bluez)
}

/// Allume/éteint l'adaptateur.
pub fn bt_set_powered(on: bool) -> Result<(), String> {
    Bluez.set_powered(on)
}

/// Rend l'adaptateur découvrable (appairage possible).
pub fn bt_set_discoverable(on: bool) -> Result<(), String> {
    Bluez.set_discoverable(on)
}

/// Lance la recherche d'appareils autour de la machine.
pub fn bt_start_discovery() -> Result<(), String> {
    Bluez.start_discovery()
}

/// Appaire l'appareil `address` (requiert un agent d'appairage enregistré).
pub fn bt_pair(address: &str) -> Result<(), String> {
    Bluez.pair(address)
}

/// Connecte un appareil déjà appairé.
pub fn bt_connect(address: &str) -> Result<(), String> {
    Bluez.connect(address)
}

/// Déconnecte un appareil.
pub fn bt_disconnect(address: &str) -> Result<(), String> {
    Bluez.disconnect(address)
}

/// Oublie un appareil (retire le profil et les clés).
pub fn bt_remove(address: &str) -> Result<(), String> {
    Bluez.remove(address)
}

/// Noms des enfants immédiats d'un objet D-Bus. BlueZ n'expose ni
/// `ObjectManager` ni méthode de liste : l'introspection (`<node
/// name="dev_AA_BB_CC_DD_EE_FF"/>`) est le seul moyen de voir les appareils.
///
/// Le premier `<node>` du document décrit l'objet lui-même : il est écarté.
pub fn bluez_children(introspection: &str) -> Vec<String> {
    let mut names = Vec::new();
    for chunk in introspection.split("<node").skip(2) {
        let Some(after) = chunk.split_once("name=\"").map(|(_, rest)| rest) else {
            continue;
        };
        let Some(end) = after.find('"') else {
            continue;
        };
        names.push(after[..end].to_string());
    }
    names
}

/// Proxies D-Bus de BlueZ (version bloquante uniquement, cf. `nm`).
mod bluez {
    #[zbus::proxy(
        interface = "org.bluez.Adapter1",
        default_service = "org.bluez",
        assume_defaults = true,
        gen_async = false
    )]
    pub trait Adapter {
        #[zbus(property(emits_changed_signal = "false"))]
        fn address(&self) -> zbus::Result<String>;

        #[zbus(property(emits_changed_signal = "false"))]
        fn alias(&self) -> zbus::Result<String>;

        #[zbus(property(emits_changed_signal = "false"))]
        fn powered(&self) -> zbus::Result<bool>;

        #[zbus(property(emits_changed_signal = "false"))]
        fn discoverable(&self) -> zbus::Result<bool>;

        #[zbus(property(emits_changed_signal = "false"))]
        fn discovering(&self) -> zbus::Result<bool>;

        #[zbus(property)]
        fn set_powered(&self, on: bool) -> zbus::Result<()>;

        #[zbus(property)]
        fn set_discoverable(&self, on: bool) -> zbus::Result<()>;

        fn start_discovery(&self) -> zbus::Result<()>;

        fn stop_discovery(&self) -> zbus::Result<()>;
    }

    /// Gestion des agents d'appairage : BlueZ a déplacé l'enregistrement des
    /// agents (anciens `Adapter1.RegisterAgent`) vers cette interface, à la
    /// racine `/org/bluez`.
    #[zbus::proxy(
        interface = "org.bluez.AgentManager1",
        default_service = "org.bluez",
        default_path = "/org/bluez",
        gen_async = false
    )]
    pub trait AgentManager {
        /// Enregistre l'agent en déclarant sa capacité (`KeyboardDisplay` :
        /// écran **et** clavier — code affiché à confirmer, ou épinglé à
        /// saisir pour les appareils anciens).
        fn register_agent(
            &self,
            agent: &zbus::zvariant::ObjectPath<'_>,
            capability: &str,
        ) -> zbus::Result<()>;

        fn unregister_agent(&self, agent: &zbus::zvariant::ObjectPath<'_>) -> zbus::Result<()>;

        /// Fait de l'agent celui qui traite les autorisations de service.
        fn request_default_agent(&self, agent: &zbus::zvariant::ObjectPath<'_>) -> zbus::Result<()>;
    }

    #[zbus::proxy(
        interface = "org.bluez.Device1",
        default_service = "org.bluez",
        assume_defaults = true,
        gen_async = false
    )]
    pub trait Device {
        #[zbus(property(emits_changed_signal = "false"))]
        fn address(&self) -> zbus::Result<String>;

        #[zbus(property(emits_changed_signal = "false"))]
        fn name(&self) -> zbus::Result<String>;

        #[zbus(property(emits_changed_signal = "false"))]
        fn paired(&self) -> zbus::Result<bool>;

        #[zbus(property(emits_changed_signal = "false"))]
        fn connected(&self) -> zbus::Result<bool>;

        fn connect(&self) -> zbus::Result<()>;

        fn disconnect(&self) -> zbus::Result<()>;

        fn pair(&self) -> zbus::Result<()>;

        fn remove(&self) -> zbus::Result<()>;
    }
}

fn bt_adapter_proxy<'a>(
    conn: &'a zbus::blocking::Connection,
    path: &str,
) -> Option<bluez::AdapterProxy<'a>> {
    bluez::AdapterProxy::builder(conn)
        .path(path.to_string())
        .ok()?
        .build()
        .ok()
}

fn bt_device_proxy<'a>(
    conn: &'a zbus::blocking::Connection,
    path: &str,
) -> Option<bluez::DeviceProxy<'a>> {
    bluez::DeviceProxy::builder(conn)
        .path(path.to_string())
        .ok()?
        .build()
        .ok()
}

/// Chemin de l'adaptateur (`/org/bluez/hci0`) : premier enfant de `/org/bluez`
/// dont le nom commence par `hci`. (L'arbre D-Bus complet est `/` → `org` →
/// `bluez` → `hci0` : on se place directement à la racine des adaptateurs.)
fn bluez_adapter_path(conn: &zbus::blocking::Connection) -> Result<String, String> {
    let root = bluez::AdapterProxy::builder(conn)
        .path("/org/bluez")
        .map_err(dbus_error)?
        .build()
        .map_err(dbus_error)?;
    // `introspect()` renvoie une erreur D-Bus (`fdo::Error`), pas `zbus::Error`.
    let xml = root.inner().introspect().map_err(|e| e.to_string())?;
    bluez_children(&xml)
        .into_iter()
        .find(|name| name.starts_with("hci"))
        .map(|name| format!("/org/bluez/{name}"))
        .ok_or_else(|| "aucun adaptateur Bluetooth".to_string())
}

/// Chemin D-Bus de l'appareil `address` — convention BlueZ : `dev_AA_BB_...`.
fn device_for(conn: &zbus::blocking::Connection, address: &str) -> Result<String, String> {
    let adapter = bluez_adapter_path(conn)?;
    let direct = format!("{adapter}/dev_{}", address.replace(':', "_"));
    if let Some(dev) = bt_device_proxy(conn, &direct) {
        if dev.address().ok().as_deref() == Some(address) {
            return Ok(direct);
        }
    }
    Err(format!("appareil « {address} » inconnu de l'adaptateur"))
}

/// Appareils connus ou vus par l'adaptateur : connectés d'abord, puis
/// appairés, puis le reste — puis par nom.
fn devices_of(conn: &zbus::blocking::Connection, adapter: &str) -> Vec<BtDevice> {
    let Some(proxy) = bt_adapter_proxy(conn, adapter) else {
        return Vec::new();
    };
    let Ok(xml) = proxy.inner().introspect() else {
        return Vec::new();
    };
    let mut devices = Vec::new();
    for node in bluez_children(&xml).into_iter().filter(|n| n.starts_with("dev_")) {
        let path = format!("{adapter}/{node}");
        let Some(dev) = bt_device_proxy(conn, &path) else {
            continue;
        };
        let Ok(address) = dev.address() else {
            continue;
        };
        if address.is_empty() {
            continue;
        }
        let name = dev.name().unwrap_or_default();
        devices.push(BtDevice {
            name: if name.is_empty() {
                address.clone()
            } else {
                name
            },
            address,
            path,
            paired: dev.paired().unwrap_or(false),
            connected: dev.connected().unwrap_or(false),
        });
    }
    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then(b.paired.cmp(&a.paired))
            .then(a.name.cmp(&b.name))
    });
    devices
}

/// Backend BlueZ : D-Bus système, API bloquante.
struct Bluez;

impl BtBackend for Bluez {
    fn state(&self) -> Option<BtState> {
        let conn = bus().ok()?;
        let path = bluez_adapter_path(conn).ok()?;
        let adapter = bt_adapter_proxy(conn, &path)?;
        let devices = devices_of(conn, &path);
        Some(BtState {
            adapter: BtAdapter {
                address: adapter.address().unwrap_or_default(),
                alias: adapter.alias().unwrap_or_default(),
                powered: adapter.powered().unwrap_or(false),
                discoverable: adapter.discoverable().unwrap_or(false),
                discovering: adapter.discovering().unwrap_or(false),
                path,
            },
            devices,
        })
    }

    fn set_powered(&self, on: bool) -> Result<(), String> {
        let conn = bus()?;
        let path = bluez_adapter_path(conn)?;
        let Some(adapter) = bt_adapter_proxy(conn, &path) else {
            return Err("adaptateur Bluetooth injoignable".to_string());
        };
        adapter.set_powered(on).map_err(dbus_error)
    }

    fn set_discoverable(&self, on: bool) -> Result<(), String> {
        let conn = bus()?;
        let path = bluez_adapter_path(conn)?;
        let Some(adapter) = bt_adapter_proxy(conn, &path) else {
            return Err("adaptateur Bluetooth injoignable".to_string());
        };
        adapter.set_discoverable(on).map_err(dbus_error)
    }

    fn start_discovery(&self) -> Result<(), String> {
        let conn = bus()?;
        let path = bluez_adapter_path(conn)?;
        let Some(adapter) = bt_adapter_proxy(conn, &path) else {
            return Err("adaptateur Bluetooth injoignable".to_string());
        };
        adapter.start_discovery().map_err(dbus_error)
    }

    fn connect(&self, address: &str) -> Result<(), String> {
        let conn = bus()?;
        let path = device_for(conn, address)?;
        let Some(dev) = bt_device_proxy(conn, &path) else {
            return Err(format!("appareil « {address} » injoignable"));
        };
        dev.connect().map_err(dbus_error)
    }

    fn disconnect(&self, address: &str) -> Result<(), String> {
        let conn = bus()?;
        let path = device_for(conn, address)?;
        let Some(dev) = bt_device_proxy(conn, &path) else {
            return Err(format!("appareil « {address} » injoignable"));
        };
        dev.disconnect().map_err(dbus_error)
    }

    fn pair(&self, address: &str) -> Result<(), String> {
        let conn = bus()?;
        let path = device_for(conn, address)?;
        let Some(dev) = bt_device_proxy(conn, &path) else {
            return Err(format!("appareil « {address} » injoignable"));
        };
        dev.pair().map_err(dbus_error)
    }

    fn remove(&self, address: &str) -> Result<(), String> {
        let conn = bus()?;
        let path = device_for(conn, address)?;
        let Some(dev) = bt_device_proxy(conn, &path) else {
            return Err(format!("appareil « {address} » injoignable"));
        };
        dev.remove().map_err(dbus_error)
    }
}

/// Chemin D-Bus de l'adaptateur Bluetooth (`/org/bluez/hci0`) — `None` s'il
/// n'y a pas d'adaptateur. Sert aux clients qui pilotent BlueZ directement
/// (agent d'appairage).
pub fn bt_adapter_path() -> Option<String> {
    let conn = bus().ok()?;
    bluez_adapter_path(conn).ok()
}

// --- agent d'appairage Bluetooth (org.bluez.Agent1) -------------------------------

/// Chemin D-Bus de l'agent exporté par YAOR.
pub const BT_AGENT_PATH: &str = "/yaor/bluetooth/agent";

/// Délai maximum d'une demande sans réponse de l'utilisateur : on refuse
/// plutôt que d'accepter d'office (pas d'appairage automatique).
const AGENT_DELAI: std::time::Duration = std::time::Duration::from_secs(60);

/// Demande d'appairage adressée à l'interface (carte du centre de contrôle).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BtRequest {
    /// Code à afficher puis à confirmer (association numérique).
    Display { device: String, passkey: u32 },
    /// BlueZ demande la confirmation de l'utilisateur.
    Confirm { device: String, passkey: u32 },
    /// Code épinglé à saisir sur l'appareil distant (associations anciennes).
    Pin { device: String, pin: String },
    /// L'appareil a annulé la procédure : plus de réponse attendue.
    Cancel { device: String },
}

/// Réponse de l'utilisateur à une demande d'appairage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtDecision {
    Confirm,
    Refuse,
}

/// Code épinglé de six chiffres : `/dev/urandom`, sinon horloge et pid.
fn pin_code() -> String {
    use std::io::Read as _;
    let mut bytes = [0u8; 4];
    let random = std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .is_ok();
    if !random {
        let mut x = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
            ^ ((std::process::id() as u128) << 64);
        for byte in bytes.iter_mut() {
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            *byte = (x >> 33) as u8;
        }
    }
    format!("{:06}", u32::from_be_bytes(bytes) % 1_000_000)
}

/// Objet D-Bus de l'agent. Il vit sur sa **propre** connexion D-Bus : ses
/// rappels (qui attendent l'utilisateur) ne bloquent ni la lecture d'état,
/// ni NetworkManager.
struct BtAgentObject {
    requests: std::sync::mpsc::Sender<BtRequest>,
    /// Le récepteur mpsc n'est pas `Sync` : l'objet D-Bus est partagé entre
    /// le fil de dispatch de zbus et l'appelant — d'où le verrou.
    decisions: std::sync::Mutex<std::sync::mpsc::Receiver<BtDecision>>,
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl BtAgentObject {
    /// Code affiché à l'écran : l'utilisateur le compare à celui montré par
    /// l'appareil distant.
    fn display_passkey(&mut self, device: &str, passkey: u32, _entered: u16) {
        let _ = self
            .requests
            .send(BtRequest::Display { device: device.to_string(), passkey });
    }

    /// BlueZ demande confirmation : l'utilisateur valide le code affiché.
    /// Sans réponse dans le délai, la demande est **refusée**.
    fn request_confirmation(&mut self, device: &str, passkey: u32) -> zbus::fdo::Result<()> {
        let _ = self
            .requests
            .send(BtRequest::Confirm { device: device.to_string(), passkey });
        let reply = self
            .decisions
            .lock()
            .expect("verrou des réponses")
            .recv_timeout(AGENT_DELAI);
        match reply {
            Ok(BtDecision::Confirm) => Ok(()),
            // refus explicite, expiration du délai ou fil parti : on refuse.
            _ => Err(zbus::fdo::Error::Failed(
                "appairage refusé par l'utilisateur".to_string(),
            )),
        }
    }

    /// Code épinglé à saisir sur l'appareil distant (associations anciennes).
    fn request_pin_code(&mut self, device: &str) -> zbus::fdo::Result<String> {
        let pin = pin_code();
        let _ = self
            .requests
            .send(BtRequest::Pin { device: device.to_string(), pin: pin.clone() });
        Ok(pin)
    }

    /// Autorisation d'un service (PAN, …) : acceptée et journalisée.
    fn authorize_service(&mut self, device: &str, uuid: &str) {
        eprintln!("yaor-sys : agent Bluetooth : service « {uuid} » demandé par {device}");
    }

    /// Autorisation ponctuelle : acceptée et journalisée.
    fn request_authorization(&mut self, device: &str) {
        eprintln!("yaor-sys : agent Bluetooth : autorisation demandée par {device}");
    }

    /// L'appareil a annulé la procédure.
    fn cancel(&mut self, device: &str) {
        let _ = self.requests.send(BtRequest::Cancel { device: device.to_string() });
    }
}

/// Session d'agent : la connexion D-Bus **doit rester vivante** (elle tient
/// le fil qui sert BlueZ) — à conserver tant que l'appairage doit marcher.
pub struct BtAgentSession {
    /// Connexion D-Bus de l'agent : **à conserver vivante** — elle tient le
    /// fil qui sert BlueZ. La détruire (drop) tuerait l'agent.
    #[allow(dead_code)]
    connection: zbus::blocking::Connection,
    requests: std::sync::mpsc::Receiver<BtRequest>,
    decisions: std::sync::mpsc::Sender<BtDecision>,
}

impl BtAgentSession {
    /// Demandes d'appairage reçues de BlueZ (l'interface les lit et redraw).
    pub fn requests(&self) -> &std::sync::mpsc::Receiver<BtRequest> {
        &self.requests
    }

    /// Canaux pour répondre à l'agent (plus d'une copie : l'interface peut
    /// recevoir plusieurs demandes avant d'y répondre).
    pub fn decisions(&self) -> std::sync::mpsc::Sender<BtDecision> {
        self.decisions.clone()
    }
}

/// Démarre l'agent d'appairage et l'enregistre auprès de l'adaptateur.
///
/// `None` si le bus, BlueZ ou l'adaptateur est injoignable : le Bluetooth
/// reste gérable (radio, appareils déjà appairés), seul l'appairage d'un
/// appareil inconnu devient indisponible — jamais d'acceptation automatique.
pub fn bt_agent_start() -> Option<BtAgentSession> {
    let (requests_tx, requests_rx) = std::sync::mpsc::channel();
    let (decisions_tx, decisions_rx) = std::sync::mpsc::channel();
    let object = BtAgentObject {
        requests: requests_tx,
        decisions: std::sync::Mutex::new(decisions_rx),
    };
    let connection = match zbus::blocking::connection::Builder::system() {
        Ok(b) => b,
        Err(e) => {
            eprintln!("yaor-sys : agent : builder système : {e}");
            return None;
        }
    };
    let connection = match connection.serve_at(BT_AGENT_PATH, object) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("yaor-sys : agent : serve_at : {e}");
            return None;
        }
    };
    let connection = match connection.build() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("yaor-sys : agent : build : {e}");
            return None;
        }
    };
    let managers = match bluez::AgentManagerProxy::new(&connection) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("yaor-sys : agent : org.bluez.AgentManager1 : {e}");
            return None;
        }
    };
    let path = match zbus::zvariant::ObjectPath::try_from(BT_AGENT_PATH) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("yaor-sys : agent : chemin {BT_AGENT_PATH} : {e}");
            return None;
        }
    };
    if let Err(e) = managers.register_agent(&path, "KeyboardDisplay") {
        eprintln!("yaor-sys : agent : enregistrement refusé : {e}");
        return None;
    }
    // Agent par défaut : c'est lui qui répond aux autorisations de service
    // (PAN, …). Échec non bloquant — l'appairage reste possible.
    if let Err(e) = managers.request_default_agent(&path) {
        eprintln!("yaor-sys : agent : agent par défaut non acquis : {e}");
    }
    Some(BtAgentSession {
        connection,
        requests: requests_rx,
        decisions: decisions_tx,
    })
}

// --- volume (amixer) --------------------------------------------------------------

/// Volume de sortie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volume {
    pub percent: u8,
    pub muted: bool,
}

/// Analyse la sortie de `amixer sget Master` : « [45%] [on] ».
pub fn parse_amixer(out: &str) -> Option<Volume> {
    for line in out.lines() {
        let Some(p) = line.find('[') else { continue };
        let rest = &line[p..];
        let Some(pct_end) = rest.find("%]") else {
            continue;
        };
        let pct: u32 = rest[1..pct_end].trim().parse().ok()?;
        let muted = rest[pct_end..].contains("[off]");
        return Some(Volume {
            percent: pct.min(100) as u8,
            muted,
        });
    }
    None
}

fn amixer(args: &[&str]) -> Option<String> {
    let out = Command::new("amixer").args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Volume courant, ou `None` sans `amixer`/carte son.
pub fn read_volume() -> Option<Volume> {
    parse_amixer(&amixer(&["sget", "Master"])?)
}

/// Règle le volume (0..=100).
pub fn set_volume(pct: u8) -> bool {
    amixer(&["sset", "Master", &format!("{}%", pct.min(100))]).is_some()
}

/// Bascule le muet.
pub fn toggle_mute() -> bool {
    amixer(&["sset", "Master", "toggle"]).is_some()
}

// --- CPU ------------------------------------------------------------------------

/// Première ligne de `/proc/stat` (`cpu …`) : (idle, total) en jiffies —
/// idle inclut iowait, total est la somme de tous les champs.
pub fn parse_proc_stat(sample: &str) -> Option<(u64, u64)> {
    let line = sample.lines().find(|l| l.starts_with("cpu "))?;
    let mut idle = 0u64;
    let mut total = 0u64;
    for (i, v) in line.split_whitespace().skip(1).enumerate() {
        let n: u64 = v.parse().ok()?;
        total += n;
        if i == 3 || i == 4 {
            idle += n; // idle + iowait
        }
    }
    Some((idle, total))
}

/// Usage CPU (%) entre deux échantillons (idle, total) — `None` si les
/// compteurs n'ont pas avancé (deux lectures consécutives sans délai).
pub fn cpu_percent(prev: (u64, u64), cur: (u64, u64)) -> Option<f64> {
    let dt = cur.1.saturating_sub(prev.1);
    if dt == 0 {
        return None;
    }
    let di = cur.0.saturating_sub(prev.0).min(dt);
    Some(((dt - di) as f64 / dt as f64 * 100.0).clamp(0.0, 100.0))
}

/// Première ligne de `/proc/stat`.
pub fn read_proc_stat() -> Option<(u64, u64)> {
    parse_proc_stat(&std::fs::read_to_string("/proc/stat").ok()?)
}

// --- mémoire ---------------------------------------------------------------------

/// État de la mémoire : pourcentage d'usage + octets total/utilisés.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MemoryUsage {
    pub percent: f64,
    pub total_bytes: u64,
    pub used_bytes: u64,
}

/// Analyse `/proc/meminfo` (en kB) : utilisés = MemTotal − MemAvailable.
pub fn parse_meminfo(txt: &str) -> Option<MemoryUsage> {
    let mut total = 0u64;
    let mut avail = 0u64;
    for line in txt.lines() {
        let Some((key, val)) = line.split_once(':') else {
            continue;
        };
        let Ok(kb) = val
            .trim()
            .split_whitespace()
            .next()
            .unwrap_or("")
            .parse::<u64>()
        else {
            continue;
        };
        match key.trim() {
            "MemTotal" => total = kb,
            "MemAvailable" => avail = kb,
            _ => {}
        }
    }
    if total == 0 {
        return None;
    }
    let total_b = total * 1024;
    let used_b = total_b - avail.min(total) * 1024;
    Some(MemoryUsage {
        percent: (used_b as f64 / total_b as f64 * 100.0).clamp(0.0, 100.0),
        total_bytes: total_b,
        used_bytes: used_b,
    })
}

/// Lit `/proc/meminfo`.
pub fn read_memory() -> Option<MemoryUsage> {
    parse_meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

// --- disque -----------------------------------------------------------------------

/// État d'un point de montage : pourcentage d'usage + octets total/utilisés.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiskUsage {
    pub percent: f64,
    pub total_bytes: u64,
    pub used_bytes: u64,
}

/// Pourcentage (%) d'après les nombres de blocs — `None` si le total est nul.
pub fn disk_percent(total: u64, avail: u64) -> Option<f64> {
    if total == 0 {
        return None;
    }
    let used = total.saturating_sub(avail);
    Some((used as f64 / total as f64 * 100.0).clamp(0.0, 100.0))
}

/// `stat -f` de `path` (typiquement `/`) : blocs totaux, blocs disponibles
/// et taille de bloc — utilisés = total − disponibles (blocs réservés
/// exclus). Sans `stat` (image minimale) : `None` — l'interface masque la
/// jauge, jamais elle ne simule une valeur.
pub fn read_disk(path: &Path) -> Option<DiskUsage> {
    let out = Command::new("stat")
        .args(["-f", "-c", "%b %a %s", &path.display().to_string()])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let txt = String::from_utf8_lossy(&out.stdout);
    let mut f = txt.split_whitespace();
    let blocks: u64 = f.next()?.parse().ok()?;
    let avail: u64 = f.next()?.parse().ok()?;
    let frag: u64 = f.next()?.parse().ok()?;
    if frag == 0 {
        return None;
    }
    let total = blocks * frag;
    let avail_b = avail * frag;
    Some(DiskUsage {
        percent: disk_percent(total, avail_b)?,
        total_bytes: total,
        used_bytes: total.saturating_sub(avail_b),
    })
}

// --- ne pas déranger --------------------------------------------------------------

/// Répertoire d'exécution du bureau (`$XDG_RUNTIME_DIR/yaor`, repli `/tmp`).
pub fn runtime_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("yaor")
}

/// Le mode « ne pas déranger » est un simple fichier-drapeau.
pub fn dnd_enabled(dir: &Path) -> bool {
    dir.join("dnd").exists()
}

/// Active/désactive le mode « ne pas déranger ».
pub fn set_dnd(dir: &Path, on: bool) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let flag = dir.join("dnd");
    if on {
        std::fs::write(flag, b"1")
    } else {
        match std::fs::remove_file(flag) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

// --- alimentation -----------------------------------------------------------------

/// Actions d'alimentation proposées par le centre de contrôle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Suspend,
    Reboot,
    PowerOff,
}

impl PowerAction {
    /// Commande exacte (programme + arguments).
    pub fn command(self) -> (&'static str, &'static [&'static str]) {
        match self {
            PowerAction::Suspend => ("systemctl", &["suspend"]),
            PowerAction::Reboot => ("systemctl", &["reboot"]),
            PowerAction::PowerOff => ("systemctl", &["poweroff"]),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PowerAction::Suspend => "Veille",
            PowerAction::Reboot => "Redémarrer",
            PowerAction::PowerOff => "Éteindre",
        }
    }

    /// Exécute l'action ; vrai si la commande a pu être lancée.
    pub fn run(self) -> bool {
        let (prog, args) = self.command();
        Command::new(prog).args(args).spawn().is_ok()
    }
}

// --- instantané -------------------------------------------------------------------

/// Tout l'état affiché par le centre de contrôle.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    pub battery: Option<Battery>,
    pub backlight: Option<Backlight>,
    pub network: Option<Network>,
    pub volume: Option<Volume>,
    pub dnd: bool,
}

/// Lit l'état réel de la machine.
pub fn snapshot() -> Snapshot {
    Snapshot {
        battery: read_battery(Path::new("/sys/class/power_supply")),
        backlight: read_backlight(Path::new("/sys/class/backlight")),
        network: read_network(Path::new("/sys/class/net")),
        volume: read_volume(),
        dnd: dnd_enabled(&runtime_dir()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("yaor-sys-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn batterie_lue_et_bornee() {
        let root = tmp("bat");
        fs::create_dir_all(root.join("BAT0")).unwrap();
        fs::create_dir_all(root.join("AC")).unwrap();
        fs::write(root.join("BAT0/capacity"), "82\n").unwrap();
        fs::write(root.join("BAT0/status"), "Discharging\n").unwrap();
        assert_eq!(
            read_battery(&root),
            Some(Battery {
                percent: 82,
                charging: false
            })
        );
        fs::write(root.join("BAT0/status"), "Charging\n").unwrap();
        fs::write(root.join("BAT0/capacity"), "150").unwrap();
        assert_eq!(
            read_battery(&root),
            Some(Battery {
                percent: 100,
                charging: true
            })
        );
    }

    #[test]
    fn pas_de_batterie_donne_none() {
        let root = tmp("nobat");
        fs::create_dir_all(root.join("AC")).unwrap();
        assert_eq!(read_battery(&root), None);
        assert_eq!(read_battery(&root.join("inexistant")), None);
    }

    #[test]
    fn retroeclairage_pourcentage_et_ecriture_jamais_noire() {
        let root = tmp("bl");
        let dir = root.join("intel_backlight");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("max_brightness"), "1000\n").unwrap();
        fs::write(dir.join("brightness"), "250\n").unwrap();
        let mut bl = read_backlight(&root).unwrap();
        assert_eq!(bl.percent(), 25);
        assert_eq!(bl.raw_for_percent(0), 1, "jamais 0 : écran noir");
        assert_eq!(bl.raw_for_percent(100), 1000);
        assert_eq!(bl.set_percent(60).unwrap(), 600);
        assert_eq!(fs::read_to_string(dir.join("brightness")).unwrap(), "600");
        assert_eq!(bl.percent(), 60);
        assert_eq!(read_backlight(&root.join("absent")), None);
    }

    #[test]
    fn reseau_prefere_l_actif_et_l_ethernet() {
        let root = tmp("net");
        for (n, wifi, state) in [
            ("lo", false, "unknown"),
            ("eth0", false, "up"),
            ("wlan0", true, "up"),
            ("veth12", false, "up"),
        ] {
            let d = root.join(n);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("operstate"), state).unwrap();
            if wifi {
                fs::create_dir_all(d.join("wireless")).unwrap();
            }
        }
        let n = read_network(&root).unwrap();
        assert_eq!(
            (n.iface.as_str(), n.kind, n.up),
            ("eth0", NetKind::Ethernet, true)
        );
        fs::write(root.join("eth0/operstate"), "down").unwrap();
        let n = read_network(&root).unwrap();
        assert_eq!((n.iface.as_str(), n.kind), ("wlan0", NetKind::Wifi));
        fs::write(root.join("wlan0/operstate"), "down").unwrap();
        let n = read_network(&root).unwrap();
        assert!(
            !n.up,
            "rien d'actif : première interface physique, marquée hors ligne"
        );
        assert_eq!(read_network(&root.join("absent")), None);
    }

    #[test]
    fn amixer_analyse() {
        let sample = "Simple mixer control 'Master',0\n  Capabilities: pvolume pswitch\n  Front Left: Playback 29 [45%] [on]\n  Front Right: Playback 29 [45%] [on]\n";
        assert_eq!(
            parse_amixer(sample),
            Some(Volume {
                percent: 45,
                muted: false
            })
        );
        let muted = "  Mono: Playback 0 [0%] [off]\n";
        assert_eq!(
            parse_amixer(muted),
            Some(Volume {
                percent: 0,
                muted: true
            })
        );
        assert_eq!(parse_amixer("rien d'utile"), None);
        assert_eq!(parse_amixer(""), None);
    }

    #[test]
    fn proc_stat_analyse() {
        let sample =
            "cpu  100 20 30 400 50 10 5 0 0 0\ncpu0 50 10 15 200 25 5 2 0 0 0\nintr 1 2 3\n";
        // idle = 400 + 50 (iowait) ; total = 100+20+30+400+50+10+5 = 615
        assert_eq!(parse_proc_stat(sample), Some((450, 615)));
        assert_eq!(parse_proc_stat("cpu"), None);
        assert_eq!(parse_proc_stat(""), None);
        assert_eq!(parse_proc_stat("cpu x"), None, "champ non numérique");
    }

    #[test]
    fn cpu_usage_entre_echantillons() {
        // 100 jiffies d'ouvrage sur 200 écoulés => 50 %.
        assert_eq!(cpu_percent((0, 0), (100, 200)), Some(50.0));
        assert_eq!(cpu_percent((10, 100), (10, 100)), None, "compteurs figés");
        assert_eq!(cpu_percent((0, 0), (0, 200)), Some(100.0));
        assert_eq!(
            cpu_percent((0, 0), (300, 200)),
            Some(0.0),
            "idle > delta : clampé à 0"
        );
    }

    #[test]
    fn meminfo_analyse() {
        let txt = "MemTotal:       16384000 kB\nMemFree:         1024000 kB\nMemAvailable:    8192000 kB\n";
        let m = parse_meminfo(txt).unwrap();
        assert_eq!(m.total_bytes, 16384000 * 1024);
        assert_eq!(m.used_bytes, 8192000 * 1024);
        assert!((m.percent - 50.0).abs() < 1e-9);
        assert!(parse_meminfo("MemTotal: 0 kB\n").is_none());
        assert!(parse_meminfo("").is_none());
        assert!(parse_meminfo("lignes sans deux-points\n").is_none());
    }

    #[test]
    fn disque_pourcentage() {
        assert_eq!(disk_percent(1000, 250), Some(75.0));
        assert_eq!(disk_percent(0, 0), None);
        assert_eq!(disk_percent(100, 0), Some(100.0));
        assert_eq!(disk_percent(100, 300), Some(0.0), "dispo > total : saturé");
    }

    #[test]
    fn ne_pas_deranger_par_fichier_drapeau() {
        let d = tmp("dnd");
        assert!(!dnd_enabled(&d));
        set_dnd(&d, true).unwrap();
        assert!(dnd_enabled(&d));
        set_dnd(&d, false).unwrap();
        assert!(!dnd_enabled(&d));
        set_dnd(&d, false).unwrap(); // idempotent
    }

    #[test]
    fn etiquettes_etat_networkmanager() {
        assert_eq!(nm_state_label(20), "unavailable");
        assert_eq!(nm_state_label(30), "disconnected");
        assert_eq!(nm_state_label(40), "connecting");
        assert_eq!(nm_state_label(100), "connected");
        assert_eq!(nm_state_label(110), "disconnecting");
        assert_eq!(nm_state_label(999), "unknown");
    }

    /// Backend factice : l'état lu par l'interface vient de NetworkManager,
    /// pas de la machine — les tests ne touchent pas le bus.
    struct WifiFactice {
        device: Option<WifiDevice>,
    }

    impl WifiBackend for WifiFactice {
        fn device(&self) -> Option<WifiDevice> {
            self.device.clone()
        }
        fn networks(&self, _iface: &str, _connected: Option<&str>) -> Vec<WifiNetwork> {
            vec![
                WifiNetwork {
                    ssid: "Cafe".into(),
                    signal: 50,
                    secured: false,
                    connected: false,
                },
                WifiNetwork {
                    ssid: "Lab".into(),
                    signal: 75,
                    secured: true,
                    connected: true,
                },
            ]
        }
        fn scan(&self, _iface: &str) -> Result<(), String> {
            unreachable!("le scan passe par le backend réseau, hors test")
        }
        fn connect(&self, _iface: &str, _ssid: &str, _pass: Option<&str>) -> Result<(), String> {
            unreachable!("la connexion passe par le backend réseau, hors test")
        }
        fn disconnect(&self, _iface: &str) -> Result<(), String> {
            unreachable!("la déconnexion passe par le backend réseau, hors test")
        }
        fn set_powered(&self, _iface: &str, _on: bool) -> Result<(), String> {
            unreachable!("l'alimentation passe par le backend réseau, hors test")
        }
    }

    #[test]
    fn wifi_composé_depuis_le_backend() {
        let backend = WifiFactice {
            device: Some(WifiDevice {
                iface: "wlan0".into(),
                powered: true,
                state: 30,
                connected: Some("Lab".into()),
            }),
        };
        let state = read_wifi_with(&backend).expect("état wi-fi");
        assert_eq!(state.device, "wlan0");
        assert!(state.powered);
        assert_eq!(state.state, "disconnected");
        assert_eq!(state.connected.as_deref(), Some("Lab"));
        assert_eq!(state.networks.len(), 2);
        assert!(state.networks.iter().any(|n| n.ssid == "Lab" && n.signal == 75));
    }

    #[test]
    fn wifi_masqué_sans_materiel() {
        let backend = WifiFactice { device: None };
        assert!(
            read_wifi_with(&backend).is_none(),
            "pas d'adaptateur : contrôle masqué"
        );
    }

    #[test]
    fn enfants_dbus_lus_par_introspection() {
        let xml = "<!DOCTYPE node>\n\
<node name=\"/\">\n  \
  <node name=\"hci0\"/>\n  \
  <node name=\"hci1\"/>\n\
</node>\n";
        assert_eq!(
            bluez_children(xml),
            vec!["hci0".to_string(), "hci1".to_string()]
        );
        assert!(bluez_children("<node name=\"/\"/>").is_empty());
        assert!(bluez_children("").is_empty());
    }

    /// Backend factice : même contrat que le Wi-Fi, sans bus ni matériel.
    struct BtFactice;

    impl BtBackend for BtFactice {
        fn state(&self) -> Option<BtState> {
            Some(BtState {
                adapter: BtAdapter {
                    path: "/org/bluez/hci0".into(),
                    address: "AA:BB:CC:DD:EE:FF".into(),
                    alias: "yaor".into(),
                    powered: true,
                    discoverable: false,
                    discovering: false,
                },
                devices: vec![BtDevice {
                    address: "11:22:33:44:55:66".into(),
                    path: "/org/bluez/hci0/dev_11_22_33_44_55_66".into(),
                    name: "Casque".into(),
                    paired: true,
                    connected: false,
                }],
            })
        }
        fn set_powered(&self, _on: bool) -> Result<(), String> {
            Ok(())
        }
        fn set_discoverable(&self, _on: bool) -> Result<(), String> {
            Ok(())
        }
        fn start_discovery(&self) -> Result<(), String> {
            Ok(())
        }
        fn connect(&self, _address: &str) -> Result<(), String> {
            Ok(())
        }
        fn disconnect(&self, _address: &str) -> Result<(), String> {
            Ok(())
        }
        fn pair(&self, _address: &str) -> Result<(), String> {
            Ok(())
        }
        fn remove(&self, _address: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn bluetooth_composé_depuis_le_backend() {
        let state = read_bluetooth_with(&BtFactice).expect("état bluetooth");
        assert_eq!(state.adapter.alias, "yaor");
        assert!(state.adapter.powered);
        assert_eq!(state.devices.len(), 1);
        assert_eq!(state.devices[0].name, "Casque");
        assert!(state.devices[0].paired);
    }

    #[test]
    fn bluetooth_masqué_sans_adaptateur() {
        struct Vide;
        impl BtBackend for Vide {
            fn state(&self) -> Option<BtState> {
                None
            }
            fn set_powered(&self, _: bool) -> Result<(), String> {
                unreachable!("hors test")
            }
            fn set_discoverable(&self, _: bool) -> Result<(), String> {
                unreachable!("hors test")
            }
            fn start_discovery(&self) -> Result<(), String> {
                unreachable!("hors test")
            }
            fn connect(&self, _: &str) -> Result<(), String> {
                unreachable!("hors test")
            }
            fn disconnect(&self, _: &str) -> Result<(), String> {
                unreachable!("hors test")
            }
            fn pair(&self, _: &str) -> Result<(), String> {
                unreachable!("hors test")
            }
            fn remove(&self, _: &str) -> Result<(), String> {
                unreachable!("hors test")
            }
        }
        assert!(read_bluetooth_with(&Vide).is_none());
    }

    #[test]
    fn commandes_d_alimentation_exactes() {
        assert_eq!(
            PowerAction::PowerOff.command(),
            ("systemctl", &["poweroff"][..])
        );
        assert_eq!(PowerAction::Reboot.command().1, &["reboot"]);
        assert_eq!(PowerAction::Suspend.label(), "Veille");
    }
}

// --- instance unique --------------------------------------------------------------

/// Garde d'instance unique (fichier `NOM.pid` dans le répertoire d'exécution).
/// Le fichier est retiré à la destruction du garde.
#[derive(Debug)]
pub struct SingleInstance {
    path: PathBuf,
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Tente de devenir l'unique instance de `name` : `None` si un autre
/// processus VIVANT la détient (un fichier d'un processus mort est
/// récupéré). Sert à ne pas empiler deux calques sur un double raccourci.
pub fn single_instance(dir: &Path, name: &str) -> Option<SingleInstance> {
    let path = dir.join(format!("{name}.pid"));
    if let Ok(txt) = std::fs::read_to_string(&path) {
        if let Ok(pid) = txt.trim().parse::<u32>() {
            if pid != std::process::id() && Path::new(&format!("/proc/{pid}")).exists() {
                return None;
            }
        }
    }
    std::fs::create_dir_all(dir).ok()?;
    std::fs::write(&path, std::process::id().to_string()).ok()?;
    Some(SingleInstance { path })
}

#[cfg(test)]
mod single_tests {
    use super::*;

    #[test]
    fn deuxieme_instance_refusee_puis_reprise_apres_liberation() {
        let d = std::env::temp_dir().join(format!("yaor-single-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let g = single_instance(&d, "demo").expect("première instance");
        // même processus : accepté (pid identique) — la garde ne se bloque pas elle-même
        assert!(single_instance(&d, "demo").is_some());
        // un autre processus vivant (init, pid 1) détient le fichier : refus
        std::fs::write(d.join("demo.pid"), "1").unwrap();
        assert!(single_instance(&d, "demo").is_none(), "pid 1 est vivant");
        // processus mort : récupéré
        std::fs::write(d.join("demo.pid"), "4294967").unwrap();
        assert!(
            single_instance(&d, "demo").is_some(),
            "pid inexistant : fichier périmé"
        );
        drop(g);
        assert!(!d.join("demo.pid").exists(), "retiré à la destruction");
    }
}
