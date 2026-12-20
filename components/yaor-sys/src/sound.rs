//! Sons d'évènements (cloche, notification) via les outils du système.
//! Ordre : `canberra-gtk-play` (thème de sons XDG), sinon `paplay` sur un
//! fichier du thème freedesktop. Jamais bloquant ni fatal.

use std::path::PathBuf;

/// Nom d'évènement XDG autorisé : lettres, chiffres, `-` ; évite toute
/// injection d'option ou de chemin.
pub fn valid_event(name: &str) -> bool {
    !name.is_empty() && name.len() <= 48 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !name.starts_with('-')
}

/// Fichiers candidats du thème freedesktop pour l'évènement.
pub fn theme_files(event: &str, dirs: &[&str]) -> Vec<PathBuf> {
    let mut v = Vec::new();
    for d in dirs {
        for ext in ["oga", "ogg", "wav"] {
            v.push(PathBuf::from(d).join("freedesktop/stereo").join(format!("{event}.{ext}")));
        }
    }
    v
}

/// Commande à lancer : (programme, arguments).
pub fn command_for(event: &str, have: impl Fn(&str) -> bool, exists: impl Fn(&std::path::Path) -> bool) -> Option<(String, Vec<String>)> {
    if !valid_event(event) {
        return None;
    }
    if have("canberra-gtk-play") {
        return Some(("canberra-gtk-play".into(), vec!["-i".into(), event.into()]));
    }
    if have("paplay") {
        let f = theme_files(event, &["/usr/share/sounds", "/usr/local/share/sounds"]).into_iter().find(|p| exists(p))?;
        return Some(("paplay".into(), vec![f.to_string_lossy().into_owned()]));
    }
    None
}

fn in_path(prog: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(prog).is_file()))
}

/// Joue l'évènement en arrière-plan (sans attendre). `false` si rien à lancer.
pub fn play_event(event: &str) -> bool {
    let Some((prog, args)) = command_for(event, in_path, |p| p.is_file()) else { return false };
    match std::process::Command::new(prog)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(mut c) => {
            // récolte du zombie sans bloquer l'appelant
            std::thread::spawn(move || {
                let _ = c.wait();
            });
            true
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_valides() {
        assert!(valid_event("bell") && valid_event("message-new-instant"));
        for bad in ["", "-x", "a b", "../x", "a;b", &"x".repeat(60)] {
            assert!(!valid_event(bad), "{bad}");
        }
    }

    #[test]
    fn choix_de_la_commande() {
        let all = |_: &str| true;
        let none = |_: &str| false;
        let ex = |_: &std::path::Path| true;
        assert_eq!(command_for("bell", all, ex).unwrap().0, "canberra-gtk-play");
        let pa = |p: &str| p == "paplay";
        let (prog, args) = command_for("bell", pa, ex).unwrap();
        assert_eq!(prog, "paplay");
        assert!(args[0].ends_with("freedesktop/stereo/bell.oga"));
        assert!(command_for("bell", pa, |_| false).is_none(), "pas de fichier");
        assert!(command_for("bell", none, ex).is_none());
        assert!(command_for("../etc", all, ex).is_none());
    }
}
