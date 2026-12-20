//! Catalogue des applications installées (freedesktop `.desktop`).
//!
//! Le menu Classique (v0.8, lot A) liste **toutes** les applications et
//! filtre par recherche — là où `icons.rs` résout une entrée à la fois
//! pour une icône. Mêmes répertoires de données (`XDG_DATA_HOME`,
//! `XDG_DATA_DIRS`, replis `/usr/local/share:/usr/share`), même lecture
//! du groupe `[Desktop Entry]`.
//!
//! Une application est retenue si `Type=Application` (ou absent), sans
//! `NoDisplay=true` ni `Hidden=true`. Les field codes d'`Exec=` (`%f`,
//! `%u`, `%c`…) sont retirés : le lanceur du panel exécute la commande
//! sans argument de fichier. Tri par nom, insensible à la casse.

use std::path::{Path, PathBuf};

/// Une application lançable du catalogue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    /// Identifiant : nom du fichier `.desktop` sans extension — sert à
    /// résoudre l'icône (`icons::app_icon`) et à dédupliquer.
    pub id: String,
    /// Nom affiché (`Name=`).
    pub name: String,
    /// Commande de lancement (`Exec=`, field codes retirés).
    pub exec: String,
    /// Nom d'icône (`Icon=`) s'il existe.
    pub icon: Option<String>,
}

/// Répertoires de données freedesktop, dans l'ordre de priorité (même
/// logique que `icons::data_dirs`).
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
    for dir in ["/usr/local/share", "/usr/share"] {
        let p = PathBuf::from(dir);
        if !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    dirs
}

/// Catalogue complet des applications visibles, trié par nom. Un même
/// `id` n'apparaît qu'une fois (le premier répertoire de données gagne).
pub fn applications() -> Vec<AppEntry> {
    let mut out: Vec<AppEntry> = Vec::new();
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
            let Some(app) = parse_app(&path) else {
                continue;
            };
            if !out.iter().any(|a| a.id == app.id) {
                out.push(app);
            }
        }
    }
    out.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

/// Filtre du catalogue par recherche : sous-chaîne du nom, insensible à
/// la casse. Recherche vide = catalogue entier.
pub fn filter<'a>(apps: &'a [AppEntry], search: &str) -> Vec<&'a AppEntry> {
    let needle = search.trim().to_lowercase();
    if needle.is_empty() {
        return apps.iter().collect();
    }
    apps.iter()
        .filter(|a| a.name.to_lowercase().contains(&needle))
        .collect()
}

/// Lit `[Desktop Entry]` et retourne l'application si elle est visible et
/// lançable. `None` sinon (fichier illisible, `NoDisplay`, `Hidden`,
/// `Type` autre qu'Application, `Name`/`Exec` absents).
fn parse_app(path: &Path) -> Option<AppEntry> {
    let text = std::fs::read_to_string(path).ok()?;
    let id = path.file_stem()?.to_string_lossy().to_string();
    let mut name = None;
    let mut exec = None;
    let mut icon = None;
    let mut kind = None;
    let mut nodisplay = false;
    let mut hidden = false;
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
        let value = value.trim();
        match key.trim() {
            "Name" => name = Some(value.to_string()),
            "Exec" => exec = Some(value.to_string()),
            "Icon" => icon = Some(value.to_string()),
            "Type" => kind = Some(value.to_string()),
            "NoDisplay" => nodisplay = value == "true",
            "Hidden" => hidden = value == "true",
            _ => {}
        }
    }
    if nodisplay || hidden {
        return None;
    }
    if kind.as_deref().is_some_and(|t| t != "Application") {
        return None;
    }
    let name = name.filter(|n| !n.is_empty())?;
    let exec = clean_exec(&exec?);
    if exec.is_empty() {
        return None;
    }
    Some(AppEntry {
        id,
        name,
        exec,
        icon,
    })
}

/// Retire les field codes d'une ligne `Exec=` (`%f %F %u %U %d %D %n %N
/// %i %c %k %v %m`, `%%` = pourcent littéral) et les quotes autour du
/// binaire. Le lanceur exécute la commande sans fichier ni URL.
fn clean_exec(exec: &str) -> String {
    let mut out = String::with_capacity(exec.len());
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            match chars.next() {
                Some('%') => out.push('%'),
                // Field code : ignoré (avec l'éventuel espace qui suit).
                Some(_) => {
                    if chars.peek() == Some(&' ') {
                        chars.next();
                    }
                }
                None => break,
            }
        } else {
            out.push(c);
        }
    }
    out.trim().trim_matches('"').trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exec_sans_field_codes() {
        assert_eq!(clean_exec("yaor-explorer %F"), "yaor-explorer");
        assert_eq!(clean_exec("yaor-terminal -e htop"), "yaor-terminal -e htop");
        assert_eq!(clean_exec("app %u --flag"), "app --flag");
        assert_eq!(clean_exec("app --name %c"), "app --name");
        assert_eq!(clean_exec("app 100%%"), "app 100%");
        assert_eq!(clean_exec("\"mon app\" %f"), "mon app");
    }

    #[test]
    fn filtre_no_display_et_hidden() {
        let dir = std::env::temp_dir().join("yaor-apps-test-nodisplay");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mk = |id: &str, body: &str| {
            let p = dir.join(format!("{id}.desktop"));
            std::fs::write(&p, body).unwrap();
            p
        };
        let visible = mk(
            "ok",
            "[Desktop Entry]\nName=Réglages\nExec=yaor-settings\nType=Application\n",
        );
        let cache = mk("cache", "[Desktop Entry]\nName=X\nExec=x\nNoDisplay=true\n");
        let supprime = mk("suppr", "[Desktop Entry]\nName=Y\nExec=y\nHidden=true\n");
        let autre = mk("lien", "[Desktop Entry]\nName=Z\nExec=z\nType=Link\n");
        assert!(parse_app(&visible).is_some());
        assert!(parse_app(&cache).is_none());
        assert!(parse_app(&supprime).is_none());
        assert!(parse_app(&autre).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn filtre_recherche_insensible_casse() {
        let apps = vec![
            AppEntry {
                id: "yaor-terminal".into(),
                name: "Terminal".into(),
                exec: "yaor-terminal".into(),
                icon: None,
            },
            AppEntry {
                id: "yaor-explorer".into(),
                name: "Fichiers".into(),
                exec: "yaor-explorer".into(),
                icon: None,
            },
        ];
        assert_eq!(filter(&apps, "").len(), 2);
        assert_eq!(filter(&apps, "terminal").len(), 1);
        assert_eq!(filter(&apps, "TERMINAL").len(), 1);
        assert_eq!(filter(&apps, "fichi")[0].id, "yaor-explorer");
        assert_eq!(filter(&apps, "zzz").len(), 0);
    }

    #[test]
    fn catalogue_non_vide_dans_le_rootfs() {
        // Dans le rootfs cible, les applications natives YAOR sont présentes ;
        // sur l'hôte de build le catalogue peut varier — on vérifie seulement
        // que le scan ne panique pas et que le tri est stable.
        let apps = applications();
        for pair in apps.windows(2) {
            assert!(pair[0].name.to_lowercase() <= pair[1].name.to_lowercase());
        }
        for app in &apps {
            assert!(!app.name.is_empty());
            assert!(!app.exec.is_empty());
        }
    }

    /// Les apps natives YAOR doivent être listées par le catalogue
    /// freedesktop : les `.desktop` livrés dans config/rootfs portent
    /// l'id = app_id mappé par le panel (ADR-034, note du 16/12/2026).
    /// Garde contre une coquille dans le rootfs livré (nom, Exec, champ
    /// obligatoire manquant).
    #[test]
    fn desktops_natifs_rootfs() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../config/rootfs/usr/share/applications");
        for (file, id, name, exec) in [
            (
                "yaor-files.desktop",
                "yaor-files",
                "Fichiers",
                "yaor-explorer",
            ),
            (
                "yaor-terminal.desktop",
                "yaor-terminal",
                "Terminal",
                "yaor-terminal",
            ),
            (
                "yaor-settings.desktop",
                "yaor-settings",
                "Réglages",
                "yaor-settings",
            ),
        ] {
            let app = parse_app(&dir.join(file))
                .unwrap_or_else(|| panic!("{file} absent ou illisible dans le rootfs livré"));
            assert_eq!(app.id, id);
            assert_eq!(app.name, name);
            assert_eq!(app.exec, exec);
        }
    }
}
