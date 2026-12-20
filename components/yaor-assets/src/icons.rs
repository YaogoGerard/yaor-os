//! Résolution des icônes du système (freedesktop) pour le bureau YAOR.
//!
//! Jusqu'à la v0.7, le panel et le dock dessinaient des glyphes maison par
//! *catégorie* d'application (dossier, terminal, globe…). Ce module branche
//! l'icône **réelle** de l'application : on lit le fichier `.desktop`
//! (`Icon=`), puis on résout ce nom dans le thème d'icônes (`hicolor`,
//! `NxN/apps/<nom>.png`, `pixmaps/`). Les SVG sont pré-rendus en PNG au
//! build (phase 04) : le runtime ne décode que du PNG, via `image`.
//!
//! Aucune icône disponible → `None` ; le consommateur garde son glyphe de
//! repli et le bureau reste fonctionnel.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::{load_image, resize, ImageRgba};

/// Résout l'icône de `app_id` (identifiant Wayland, nom de fichier desktop
/// ou nom d'icône) et la rend carrée à `size` pixels. Résultat mémoïsé.
pub fn app_icon(app_id: &str, size: u32) -> Option<ImageRgba> {
    let size = size.max(1);
    let key = (app_id.to_string(), size);
    let cache = ICONS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(cache) = cache.lock() {
        if let Some(hit) = cache.get(&key) {
            return hit.clone();
        }
    }
    let found = resolve(app_id, size);
    if let Ok(mut cache) = cache.lock() {
        cache.insert(key, found.clone());
    }
    found
}

static ICONS: OnceLock<Mutex<HashMap<(String, u32), Option<ImageRgba>>>> = OnceLock::new();

static NAMES: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();

/// Nom d'affichage (`Name=`) de l'application, pour la barre de menus
/// macOS (nom de l'app active en gras). `None` si aucun `.desktop` ne
/// correspond — l'appelant retombe sur un libellé dérivé de l'app_id.
pub fn app_name(app_id: &str) -> Option<String> {
    let key = app_id.to_string();
    let cache = NAMES.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(cache) = cache.lock() {
        if let Some(hit) = cache.get(&key) {
            return hit.clone();
        }
    }
    let found = best_entry(app_id).and_then(|e| e.name);
    if let Ok(mut cache) = cache.lock() {
        cache.insert(key, found.clone());
    }
    found
}

/// Répertoires de données freedesktop, dans l'ordre de priorité.
fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("XDG_DATA_HOME") {
        dirs.push(PathBuf::from(home));
    }
    let list = std::env::var("XDG_DATA_DIRS")
        .unwrap_or_else(|_| "/usr/local/share:/usr/share".to_string());
    for dir in list.split(':').filter(|d| !d.is_empty()) {
        dirs.push(PathBuf::from(dir));
    }
    // Replis de l'image : le chroot n'expose pas toujours XDG_DATA_DIRS.
    for dir in ["/usr/local/share", "/usr/share"] {
        let p = PathBuf::from(dir);
        if !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    dirs
}

/// Une entrée `[Desktop Entry]` réduite à ce qui sert à la résolution.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct DesktopEntry {
    stem: String,
    icon: Option<String>,
    wm_class: Option<String>,
    name: Option<String>,
}

impl DesktopEntry {
    /// Score de correspondance avec un identifiant d'application (0 =
    /// aucune). Le nom de fichier et `StartupWMClass` sont les clés
    /// fiables ; `Icon=` et `Name=` servent de repli.
    fn score(&self, app_id: &str) -> u32 {
        let id = normalize(app_id);
        if id.is_empty() {
            return 0;
        }
        let stem = normalize(&self.stem);
        if stem == id {
            return 50;
        }
        if self.wm_class.as_deref().map(normalize) == Some(id.clone()) {
            return 45;
        }
        // app_id en DNS inversé (org.exemple.yaor-files) ou nom court
        // (« yaor-files ») : le dernier segment du fichier desktop est le nom
        // d'application.
        if stem.rsplit('.').next() == Some(id.as_str())
            || id.rsplit('.').next() == Some(stem.as_str())
        {
            return 30;
        }
        if let Some(icon) = &self.icon {
            if normalize(icon) == id {
                return 20;
            }
        }
        if let Some(name) = &self.name {
            if normalize(name) == id {
                return 10;
            }
        }
        0
    }
}

fn normalize(s: &str) -> String {
    s.trim().trim_end_matches(".desktop").to_ascii_lowercase()
}

/// Meilleure entrée `.desktop` pour `app_id` (score le plus haut, arrêt
/// dès une correspondance forte de 45).
fn best_entry(app_id: &str) -> Option<DesktopEntry> {
    let mut best: Option<(u32, DesktopEntry)> = None;
    for dir in data_dirs() {
        let apps = dir.join("applications");
        let Ok(entries) = std::fs::read_dir(&apps) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(entry) = parse_desktop(&path) else {
                continue;
            };
            let score = entry.score(app_id);
            if score == 0 {
                continue;
            }
            if best.as_ref().is_none_or(|(s, _)| score > *s) {
                best = Some((score, entry));
            }
        }
        if best.as_ref().is_some_and(|(s, _)| *s >= 45) {
            break; // correspondance forte : inutile de parcourir la suite
        }
    }
    best.map(|(_, entry)| entry)
}

/// Cherche le `Icon=` de l'application : meilleure correspondance parmi les
/// `.desktop` installés, sinon l'identifiant lui-même (convention courante
/// où le nom d'icône égale l'app_id).
fn icon_name(app_id: &str) -> String {
    best_entry(app_id)
        .and_then(|e| e.icon)
        .unwrap_or_else(|| app_id.trim().trim_end_matches(".desktop").to_string())
}

/// Lit `[Desktop Entry]` d'un fichier `.desktop` (les groupes suivants sont
/// ignorés). `None` si le fichier est illisible.
fn parse_desktop(path: &Path) -> Option<DesktopEntry> {
    let text = std::fs::read_to_string(path).ok()?;
    let stem = path.file_stem()?.to_string_lossy().to_string();
    let mut entry = DesktopEntry {
        stem,
        ..Default::default()
    };
    let mut in_entry = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "Icon" => entry.icon = Some(unquote(value)),
            "StartupWMClass" => entry.wm_class = Some(unquote(value)),
            "Name" => entry.name = Some(unquote(value)),
            _ => {}
        }
    }
    Some(entry)
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

/// Résout un nom d'icône vers un PNG lisible, puis le rend à `size`.
fn resolve(app_id: &str, size: u32) -> Option<ImageRgba> {
    let name = icon_name(app_id);
    let path = icon_path(&name, size)?;
    let img = load_image(&path)?;
    Some(resize(&img, size, size))
}

/// Cherche `<nom>.png` : chemin absolu, thème d'icônes puis `pixmaps`.
fn icon_path(name: &str, size: u32) -> Option<PathBuf> {
    if let Some(path) = absolute_icon(name) {
        return Some(path);
    }
    let plain = name.trim();
    let stem = plain
        .trim_end_matches(".png")
        .trim_end_matches(".svg")
        .trim_end_matches(".xpm");
    if stem.is_empty() {
        return None;
    }

    // Tailles candidates : la demandée d'abord, puis les standards.
    let mut sizes = vec![size];
    for s in [512, 256, 128, 96, 64, 48, 32, 24, 22, 16] {
        if !sizes.contains(&s) {
            sizes.push(s);
        }
    }

    for base in data_dirs() {
        let icons = base.join("icons");
        // hicolor d'abord (thème de repli standard), puis les autres thèmes.
        let mut themes = vec![icons.join("hicolor")];
        if let Ok(entries) = std::fs::read_dir(&icons) {
            let mut others: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir() && p.file_name().and_then(|n| n.to_str()) != Some("hicolor"))
                .collect();
            others.sort();
            themes.extend(others);
        }
        for theme in themes {
            for s in &sizes {
                let dir = theme.join(format!("{s}x{s}")).join("apps");
                if let Some(p) = png_in(&dir, stem) {
                    return Some(p);
                }
                // Certains thèmes posent l'icône directement dans la
                // taille, sans sous-dossier `apps`.
                if let Some(p) = png_in(&theme.join(format!("{s}x{s}")), stem) {
                    return Some(p);
                }
            }
            // Icône symbolique monochrome : dernier repli lisible.
            if let Some(p) = png_in(&theme.join("symbolic").join("apps"), stem) {
                return Some(p);
            }
        }
        if let Some(p) = png_in(&base.join("pixmaps"), stem) {
            return Some(p);
        }
    }
    None
}

fn absolute_icon(name: &str) -> Option<PathBuf> {
    let path = Path::new(name);
    if !path.is_absolute() {
        return None;
    }
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    // Un `Icon=` absolu peut pointer un SVG : le PNG pré-rendu du build
    // porte le même nom.
    if path.extension().and_then(|e| e.to_str()) == Some("svg") {
        let png = path.with_extension("png");
        if png.is_file() {
            return Some(png);
        }
    }
    None
}

fn png_in(dir: &Path, stem: &str) -> Option<PathBuf> {
    let p = dir.join(format!("{stem}.png"));
    p.is_file().then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_reconnait_le_fichier_et_la_classe_wm() {
        let e = DesktopEntry {
            stem: "org.exemple.yaor-files".to_string(),
            icon: Some("org.exemple.yaor-files".to_string()),
            wm_class: None,
            name: None,
        };
        assert_eq!(e.score("org.exemple.yaor-files"), 50);
        assert_eq!(e.score("yaor-files"), 30, "dernier segment DNS");
        assert_eq!(e.score("inconnu"), 0);
    }

    #[test]
    fn parse_desktop_ne_lit_que_le_groupe_principal() {
        let dir = std::env::temp_dir().join(format!("yaor-icons-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("yaor-terminal.desktop");
        std::fs::write(
            &path,
            "[Desktop Entry]\nName=Terminal\nIcon=yaor-terminal\nStartupWMClass=yaor-terminal\n\n\
             [Desktop Action new]\nIcon=ignored\n",
        )
        .unwrap();
        let e = parse_desktop(&path).unwrap();
        assert_eq!(e.icon.as_deref(), Some("yaor-terminal"));
        assert_eq!(e.wm_class.as_deref(), Some("yaor-terminal"));
        assert_eq!(e.score("yaor-terminal"), 50);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn png_introuvable_renvoie_none() {
        assert!(icon_path("__yaor_icone_absente__", 32).is_none());
    }
}
