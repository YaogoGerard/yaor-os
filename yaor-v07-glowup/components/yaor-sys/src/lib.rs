//! État et commandes système du bureau YAOR (v0.7).
//!
//! Aucune dépendance : lectures de `/sys`, `/proc` et appels à de petits
//! binaires standards (`amixer`, `systemctl`). Tout est facultatif — une
//! machine sans batterie, sans rétroéclairage ou sans `amixer` renvoie
//! `None`, et l'interface masque simplement le contrôle correspondant.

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
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("BAT")))
        .collect();
    dirs.sort();
    let dir = dirs.first()?;
    let percent: u32 = std::fs::read_to_string(dir.join("capacity")).ok()?.trim().parse().ok()?;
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
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root).ok()?.flatten().map(|e| e.path()).collect();
    dirs.sort();
    let dir = dirs.into_iter().find(|d| d.join("max_brightness").exists())?;
    let rd = |f: &str| -> Option<u32> { std::fs::read_to_string(dir.join(f)).ok()?.trim().parse().ok() };
    Some(Backlight { value: rd("brightness")?, max: rd("max_brightness")?, dir })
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
        if name == "lo" || name.starts_with("veth") || name.starts_with("docker") || name.starts_with("br-") {
            continue;
        }
        let dir = root.join(&name);
        let wifi = dir.join("wireless").exists() || dir.join("phy80211").exists();
        let up = std::fs::read_to_string(dir.join("operstate"))
            .map(|s| s.trim() == "up")
            .unwrap_or(false);
        found.push(Network { iface: name, kind: if wifi { NetKind::Wifi } else { NetKind::Ethernet }, up });
    }
    found
        .iter()
        .filter(|n| n.up)
        .min_by_key(|n| n.kind == NetKind::Wifi)
        .or_else(|| found.first())
        .cloned()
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
        let Some(pct_end) = rest.find("%]") else { continue };
        let pct: u32 = rest[1..pct_end].trim().parse().ok()?;
        let muted = rest[pct_end..].contains("[off]");
        return Some(Volume { percent: pct.min(100) as u8, muted });
    }
    None
}

fn amixer(args: &[&str]) -> Option<String> {
    let out = Command::new("amixer").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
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

// --- ne pas déranger --------------------------------------------------------------

/// Répertoire d'exécution du bureau (`$XDG_RUNTIME_DIR/yaor`, repli `/tmp`).
pub fn runtime_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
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
        assert_eq!(read_battery(&root), Some(Battery { percent: 82, charging: false }));
        fs::write(root.join("BAT0/status"), "Charging\n").unwrap();
        fs::write(root.join("BAT0/capacity"), "150").unwrap();
        assert_eq!(read_battery(&root), Some(Battery { percent: 100, charging: true }));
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
        for (n, wifi, state) in [("lo", false, "unknown"), ("eth0", false, "up"), ("wlan0", true, "up"), ("veth12", false, "up")] {
            let d = root.join(n);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("operstate"), state).unwrap();
            if wifi {
                fs::create_dir_all(d.join("wireless")).unwrap();
            }
        }
        let n = read_network(&root).unwrap();
        assert_eq!((n.iface.as_str(), n.kind, n.up), ("eth0", NetKind::Ethernet, true));
        fs::write(root.join("eth0/operstate"), "down").unwrap();
        let n = read_network(&root).unwrap();
        assert_eq!((n.iface.as_str(), n.kind), ("wlan0", NetKind::Wifi));
        fs::write(root.join("wlan0/operstate"), "down").unwrap();
        let n = read_network(&root).unwrap();
        assert!(!n.up, "rien d'actif : première interface physique, marquée hors ligne");
        assert_eq!(read_network(&root.join("absent")), None);
    }

    #[test]
    fn amixer_analyse() {
        let sample = "Simple mixer control 'Master',0\n  Capabilities: pvolume pswitch\n  Front Left: Playback 29 [45%] [on]\n  Front Right: Playback 29 [45%] [on]\n";
        assert_eq!(parse_amixer(sample), Some(Volume { percent: 45, muted: false }));
        let muted = "  Mono: Playback 0 [0%] [off]\n";
        assert_eq!(parse_amixer(muted), Some(Volume { percent: 0, muted: true }));
        assert_eq!(parse_amixer("rien d'utile"), None);
        assert_eq!(parse_amixer(""), None);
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
    fn commandes_d_alimentation_exactes() {
        assert_eq!(PowerAction::PowerOff.command(), ("systemctl", &["poweroff"][..]));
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
        assert!(single_instance(&d, "demo").is_some(), "pid inexistant : fichier périmé");
        drop(g);
        assert!(!d.join("demo.pid").exists(), "retiré à la destruction");
    }
}
