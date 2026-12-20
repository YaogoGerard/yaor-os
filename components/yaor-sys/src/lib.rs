//! État et commandes système du bureau YAOR (v0.7).
//!
//! Aucune dépendance : lectures de `/sys`, `/proc` et appels à de petits
//! binaires standards (`amixer`, `systemctl`, `stat`). Tout est facultatif — une
//! machine sans batterie, sans rétroéclairage ou sans `amixer` renvoie
//! `None`, et l'interface masque simplement le contrôle correspondant.

pub mod sound;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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

// --- Wi-Fi (iwd / iwctl) ----------------------------------------------------------

/// Réseau Wi-Fi découvert (scan iwd).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: String,
    /// Force du signal 0..=100 (étoiles iwctl × 25).
    pub signal: u8,
    pub secured: bool,
    pub connected: bool,
}

/// État réel d'une station Wi-Fi (pilotée par iwd via `iwctl`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiState {
    pub device: String,
    pub powered: bool,
    /// État iwd brut : `connected`, `disconnected`, `connecting`, `off`…
    pub state: String,
    pub connected: Option<String>,
    pub networks: Vec<WifiNetwork>,
}

/// Première interface Wi-Fi sous `root` (`/sys/class/net`) : dossier
/// `wireless` ou `phy80211`. `None` = pas de matériel Wi-Fi.
pub fn find_wifi_iface(root: &Path) -> Option<String> {
    let mut names: Vec<String> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort();
    names.into_iter().find(|name| {
        let dir = root.join(name);
        dir.join("wireless").exists() || dir.join("phy80211").exists()
    })
}

/// Découpe une ligne en `(clé, valeur)` iwctl (≥ 2 espaces séparent les
/// colonnes ; la valeur peut contenir des espaces, ex. un SSID).
fn iwctl_kv(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('-') || line.contains('*') {
        return None;
    }
    let bytes = line.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b' ' && bytes[i + 1] == b' ' {
            let key = line[..i].trim();
            let val = line[i..].trim();
            if key.is_empty() || val.is_empty() {
                return None;
            }
            return Some((key.to_string(), val.to_string()));
        }
        i += 1;
    }
    None
}

/// Analyse `iwctl station <dev> show` : (état, réseau connecté, alimentation).
pub fn parse_iwctl_station_show(out: &str) -> (String, Option<String>, Option<bool>) {
    let mut state = String::new();
    let mut connected = None;
    let mut powered = None;
    for line in out.lines() {
        let Some((k, v)) = iwctl_kv(line) else {
            continue;
        };
        match k.as_str() {
            "State" => state = v.to_ascii_lowercase(),
            "Connected network" => connected = Some(v),
            "Powered" => powered = Some(matches!(v.as_str(), "on" | "true" | "yes")),
            _ => {}
        }
    }
    (state, connected, powered)
}

/// Analyse `iwctl station <dev> get-networks`. Les colonnes sont repérées
/// sur l'en-tête (`Name  Security  Signal`) : un SSID peut contenir des
/// espaces. `connected` marque la ligne active.
pub fn parse_iwctl_networks(out: &str, connected: Option<&str>) -> Vec<WifiNetwork> {
    let lines: Vec<&str> = out.lines().collect();
    let Some(hdr_idx) = lines.iter().position(|l| {
        let t = l.trim_start();
        t.starts_with("Name") && t.contains("Security") && t.contains("Signal")
    }) else {
        return Vec::new();
    };
    let hdr = lines[hdr_idx];
    let Some(sec_col) = hdr.find("Security") else {
        return Vec::new();
    };
    let Some(sig_col) = hdr.find("Signal") else {
        return Vec::new();
    };
    let mut out_nets = Vec::new();
    for &line in &lines[hdr_idx + 1..] {
        if line.trim().is_empty() || line.trim().starts_with('-') {
            continue;
        }
        let slice = |a: usize, b: Option<usize>| -> &str {
            let bytes = line.as_bytes();
            if a >= bytes.len() {
                return "";
            }
            let end = b.unwrap_or(bytes.len()).min(bytes.len());
            let start = a.min(end);
            std::str::from_utf8(&bytes[start..end]).unwrap_or("").trim()
        };
        let ssid = slice(0, Some(sec_col));
        if ssid.is_empty() {
            continue;
        }
        let security = slice(sec_col, Some(sig_col));
        let signal_s = slice(sig_col, None);
        let stars = signal_s.chars().filter(|c| *c == '*').count().min(4);
        let signal = if stars > 0 { (stars * 25) as u8 } else { 0 };
        out_nets.push(WifiNetwork {
            ssid: ssid.to_string(),
            signal,
            secured: !security.is_empty() && !security.eq_ignore_ascii_case("open"),
            connected: connected.is_some_and(|c| c == ssid),
        });
    }
    out_nets
}

/// Lit l'état Wi-Fi réel avec un exécuteur injectable (`iwctl` en prod,
/// fermeture factice en test). `None` = pas de matériel Wi-Fi ou iwctl
/// injoignable : l'interface masque le contrôle (jamais de simulation).
pub fn read_wifi_with(root: &Path, iwctl: &dyn Fn(&[&str]) -> Option<String>) -> Option<WifiState> {
    let device = find_wifi_iface(root)?;
    let show = iwctl(&["station", &device, "show"])?;
    let (state, connected, _) = parse_iwctl_station_show(&show);
    let powered = iwctl(&["device", &device, "show"])
        .and_then(|o| parse_iwctl_station_show(&o).2)
        .unwrap_or(state != "off");
    let networks = iwctl(&["station", &device, "get-networks"])
        .map(|o| parse_iwctl_networks(&o, connected.as_deref()))
        .unwrap_or_default();
    Some(WifiState {
        device,
        powered,
        state,
        connected,
        networks,
    })
}

/// Exécute `iwctl` en mode non interactif ; renvoie la sortie standard ou
/// `None` (binaire absent / échec).
fn iwctl_stdout(args: &[&str]) -> Option<String> {
    let out = Command::new("iwctl")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// État Wi-Fi réel de la machine (`None` sans adaptateur/iwctl).
pub fn read_wifi() -> Option<WifiState> {
    read_wifi_with(Path::new("/sys/class/net"), &iwctl_stdout)
}

fn run_iwctl(args: &[&str]) -> Result<(), String> {
    let out = Command::new("iwctl")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("iwctl indisponible : {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let err = err.trim();
        let msg = if err.is_empty() {
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        } else {
            err.to_string()
        };
        Err(if msg.is_empty() {
            format!("iwctl a échoué ({})", out.status)
        } else {
            msg
        })
    }
}

/// Déclenche un scan Wi-Fi réel.
pub fn wifi_scan(device: &str) -> Result<(), String> {
    run_iwctl(&["station", device, "scan"])
}

/// Connecte la station `device` au réseau `ssid` (phrase secrète fournie
/// pour un réseau protégé ; `iwctl` non interactif, échec rapporté).
pub fn wifi_connect(device: &str, ssid: &str, passphrase: Option<&str>) -> Result<(), String> {
    let mut args: Vec<&str> = Vec::new();
    if let Some(p) = passphrase {
        args.push("--passphrase");
        args.push(p);
    }
    args.extend(["station", device, "connect", ssid]);
    run_iwctl(&args)
}

/// Déconnecte la station.
pub fn wifi_disconnect(device: &str) -> Result<(), String> {
    run_iwctl(&["station", device, "disconnect"])
}

/// Allume/éteint la radio Wi-Fi.
pub fn wifi_set_powered(device: &str, on: bool) -> Result<(), String> {
    run_iwctl(&[
        "device",
        device,
        "set-property",
        "Powered",
        if on { "on" } else { "off" },
    ])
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
    fn wifi_decoupage_et_analyse_iwctl() {
        let show =
            "                                 Station wlan0                                 *
--------------------------------------------------------------------------------
Property                            Value
--------------------------------------------------------------------------------
Scanning                            no
State                               connected
Connected network                   Mon WiFi
IPv4 address                        192.168.1.20
";
        let (state, conn, powered) = parse_iwctl_station_show(show);
        assert_eq!(state, "connected");
        assert_eq!(conn.as_deref(), Some("Mon WiFi"));
        assert_eq!(powered, None);
        let dev = "Name                Address             Powered     Adapter     Mode\nwlan0 00:11  on  phy0  station\n";
        let _ = dev;
        let devshow = "Powered                             on\n";
        assert_eq!(parse_iwctl_station_show(devshow).2, Some(true));
        let nets = "                              Networks                                  *
--------------------------------------------------------------------------------
Name            Security        Signal
--------------------------------------------------------------------------------
Mon WiFi        psk             ****
Cafe            open            **
";
        let parsed = parse_iwctl_networks(nets, Some("Mon WiFi"));
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].ssid, "Mon WiFi");
        assert_eq!(
            (parsed[0].signal, parsed[0].secured, parsed[0].connected),
            (100, true, true)
        );
        assert_eq!(parsed[1].ssid, "Cafe");
        assert_eq!(
            (parsed[1].signal, parsed[1].secured, parsed[1].connected),
            (50, false, false)
        );
        assert!(parse_iwctl_networks("rien", None).is_empty());
    }

    #[test]
    fn wifi_masque_sans_materiel_ou_sans_iwctl() {
        let root = tmp("wifi-none");
        std::fs::create_dir_all(root.join("eth0")).unwrap();
        let jamais = |_: &[&str]| Some(String::new());
        assert!(
            read_wifi_with(&root, &jamais).is_none(),
            "pas d'interface Wi-Fi : masqué"
        );
        std::fs::create_dir_all(root.join("wlan0/wireless")).unwrap();
        let absent = |_: &[&str]| None;
        assert!(
            read_wifi_with(&root, &absent).is_none(),
            "iwctl absent : masqué"
        );
        let present = |args: &[&str]| -> Option<String> {
            match args {
                ["station", "wlan0", "show"] => Some("State    disconnected\n".into()),
                ["device", "wlan0", "show"] => Some("Powered    on\n".into()),
                ["station", "wlan0", "get-networks"] => Some(
                    "Name  Security  Signal\n----  --------  ------\nLab   psk       ***\n".into(),
                ),
                _ => None,
            }
        };
        let st = read_wifi_with(&root, &present).expect("état wi-fi");
        assert_eq!(st.device, "wlan0");
        assert!(st.powered);
        assert_eq!(st.state, "disconnected");
        assert_eq!(st.networks.len(), 1);
        assert_eq!(st.networks[0].signal, 75);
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
