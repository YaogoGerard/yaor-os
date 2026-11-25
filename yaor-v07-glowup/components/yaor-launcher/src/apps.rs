//! Applications proposées : intégrées au bureau + fichiers `.desktop`.

use std::path::{Path, PathBuf};

/// Une application lançable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    pub name: String,
    /// Commande à exécuter (codes de champ `%f`, `%u`… déjà retirés).
    pub exec: String,
    /// Identifiant pour l'icône de la tuile (`yaor-files`, nom du .desktop…).
    pub app_id: String,
    pub comment: String,
}

/// Applications du bureau YAOR, toujours disponibles.
pub fn builtins() -> Vec<AppEntry> {
    let e = |name: &str, exec: &str, id: &str, c: &str| AppEntry {
        name: name.into(),
        exec: exec.into(),
        app_id: id.into(),
        comment: c.into(),
    };
    vec![
        e("Fichiers", "yaor-files", "yaor-files", "Explorateur de fichiers"),
        e("Terminal", "yaor-term", "yaor-term", "Ligne de commande"),
        e("Réglages", "yaor-settings", "yaor-settings", "Apparence et thème du bureau"),
        e("Centre de contrôle", "yaor-center", "yaor-center", "Réseau, son, luminosité, notifications"),
    ]
}

/// Retire les codes de champ de la clé `Exec` (%f %F %u %U %i %c %k, %% -> %).
pub fn clean_exec(exec: &str) -> String {
    let mut out = String::new();
    let mut it = exec.chars().peekable();
    while let Some(c) = it.next() {
        if c == '%' {
            match it.next() {
                Some('%') => out.push('%'),
                Some(_) | None => {} // code de champ supprimé
            }
        } else {
            out.push(c);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Analyse un fichier `.desktop` ; `None` si ce n'est pas une application
/// affichable (NoDisplay, Hidden, pas de Name/Exec, pas Type=Application).
pub fn parse_desktop(text: &str, stem: &str) -> Option<AppEntry> {
    let mut in_entry = false;
    let (mut name, mut name_fr, mut exec, mut comment) = (None, None, None, String::new());
    let (mut typ, mut hidden) = (None, false);
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "Name" => name = Some(v.to_string()),
            "Name[fr]" => name_fr = Some(v.to_string()),
            "Exec" => exec = Some(clean_exec(v)),
            "Comment" if comment.is_empty() => comment = v.to_string(),
            "Comment[fr]" => comment = v.to_string(),
            "Type" => typ = Some(v.to_string()),
            "NoDisplay" | "Hidden" if v.eq_ignore_ascii_case("true") => hidden = true,
            _ => {}
        }
    }
    if hidden || typ.as_deref() != Some("Application") {
        return None;
    }
    let exec = exec.filter(|e| !e.is_empty())?;
    Some(AppEntry { name: name_fr.or(name)?, exec, app_id: stem.to_string(), comment })
}

/// Lit tous les `.desktop` des dossiers donnés ; une application déjà vue
/// (même nom) n'est pas dupliquée ; résultat trié par nom.
pub fn load_desktop_entries(dirs: &[PathBuf]) -> Vec<AppEntry> {
    let mut out: Vec<AppEntry> = Vec::new();
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(d) else { continue };
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "desktop")).collect();
        files.sort();
        for f in files {
            let Ok(text) = std::fs::read_to_string(&f) else { continue };
            let stem = f.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if let Some(e) = parse_desktop(&text, stem) {
                if !out.iter().any(|o| o.name == e.name) {
                    out.push(e);
                }
            }
        }
    }
    out.sort_by(|a, b| crate::search::normalize(&a.name).cmp(&crate::search::normalize(&b.name)));
    out
}

/// Dossiers standard des applications.
pub fn default_dirs() -> Vec<PathBuf> {
    let mut v = vec![PathBuf::from("/usr/share/applications"), PathBuf::from("/usr/local/share/applications")];
    if let Some(home) = std::env::var_os("HOME") {
        v.push(Path::new(&home).join(".local/share/applications"));
    }
    v
}

/// Intégrées d'abord, puis le reste ; un `.desktop` du même nom qu'une
/// intégrée est écarté.
pub fn all_entries(dirs: &[PathBuf]) -> Vec<AppEntry> {
    let mut v = builtins();
    for e in load_desktop_entries(dirs) {
        if !v.iter().any(|b| crate::search::normalize(&b.name) == crate::search::normalize(&e.name)) {
            v.push(e);
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_de_champ_retires() {
        assert_eq!(clean_exec("firefox %u"), "firefox");
        assert_eq!(clean_exec("gimp-2.10 %U --new-instance"), "gimp-2.10 --new-instance");
        assert_eq!(clean_exec("sh -c 'echo 100%%'"), "sh -c 'echo 100%'");
        assert_eq!(clean_exec("  vlc   --started-from-file  %U "), "vlc --started-from-file");
    }

    const FF: &str = "[Desktop Entry]\nType=Application\nName=Firefox Web Browser\nName[fr]=Firefox\nComment=Browse the web\nComment[fr]=Naviguer sur le web\nExec=firefox %u\nIcon=firefox\n\n[Desktop Action new-window]\nName=Nouvelle fenêtre\nExec=firefox --new-window\n";

    #[test]
    fn analyse_d_un_desktop_et_nom_francais_prefere() {
        let e = parse_desktop(FF, "firefox").unwrap();
        assert_eq!(e.name, "Firefox");
        assert_eq!(e.exec, "firefox");
        assert_eq!(e.app_id, "firefox");
        assert_eq!(e.comment, "Naviguer sur le web");
    }

    #[test]
    fn entrees_non_affichables_ecartees() {
        assert!(parse_desktop("[Desktop Entry]\nType=Application\nName=X\nExec=x\nNoDisplay=true\n", "x").is_none());
        assert!(parse_desktop("[Desktop Entry]\nType=Application\nName=X\nExec=x\nHidden=true\n", "x").is_none());
        assert!(parse_desktop("[Desktop Entry]\nType=Link\nName=X\nExec=x\n", "x").is_none());
        assert!(parse_desktop("[Desktop Entry]\nType=Application\nName=X\n", "x").is_none(), "sans Exec");
        assert!(parse_desktop("n'importe quoi", "x").is_none());
    }

    #[test]
    fn chargement_depuis_des_dossiers_sans_doublon() {
        let d = std::env::temp_dir().join(format!("yaor-launcher-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("firefox.desktop"), FF).unwrap();
        std::fs::write(d.join("terminal2.desktop"), "[Desktop Entry]\nType=Application\nName=Terminal\nExec=xterm\n").unwrap();
        std::fs::write(d.join("note.txt"), "pas un desktop").unwrap();
        let all = all_entries(&[d.clone(), d.join("absent")]);
        assert_eq!(all[0].name, "Fichiers", "intégrées d'abord");
        assert!(all.iter().any(|e| e.name == "Firefox"));
        assert_eq!(all.iter().filter(|e| e.name == "Terminal").count(), 1, "l'intégrée l'emporte");
        assert!(!all.iter().any(|e| e.exec == "xterm"));
    }
}
