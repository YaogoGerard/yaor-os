//! Détection de la session logind de l'agent (lot J1, ADR-035).
//!
//! L'agent polkit s'enregistre auprès de polkitd avec un sujet
//! `unix-session` dont le `session-id` est celui de la session de bureau
//! (vérifié dans les sources polkit 124 : `polkit_unix_session_equal`
//! compare le session-id seul ; l'enregistrement n'est accepté que pour
//! les sujets `UnixProcess`/`UnixSession`).
//!
//! Ordre de résolution :
//!
//! 1. `XDG_SESSION_ID` — exporté par `pam_systemd` dans l'environnement de
//!    l'unité `yaor-session.service` (PAMName=) et hérité par le
//!    compositor puis par l'agent (constat QEMU du 20/12/2026 : `c1`) ;
//! 2. repli : lecture de `/run/systemd/sessions/*` (fichiers `CLE=valeur`,
//!    lisibles 0644) — la session dont le `SCOPE=` correspond au nôtre
//!    (`/proc/self/cgroup`, ex. `session-c1.scope`), sinon celle dont
//!    l'`UID=` est le nôtre.

use std::path::Path;

/// Scope systemd du processus courant (dernier composant de
/// `/proc/self/cgroup`, ex. `session-c1.scope`) — `None` si illisible.
pub fn self_cgroup_scope() -> Option<String> {
    let cgroup = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    cgroup.lines().find_map(|line| {
        // Format « hiérarchie:contrôleurs:cibles » ; la cible du contrôleur
        // unifié (0::/…) est la dernière composante.
        let target = line.rsplit('/').next()?;
        if target.is_empty() || target == "/" {
            return None;
        }
        Some(target.to_string())
    })
}

/// UID Effectif du processus appelant.
pub fn current_uid() -> u32 {
    unsafe { libc::geteuid() }
}

/// Nom d'utilisateur de l'UID effectif (repli : chaîne de l'UID).
pub fn current_username() -> String {
    unsafe {
        let pw = libc::getpwuid(current_uid());
        if pw.is_null() {
            return current_uid().to_string();
        }
        let name = (*pw).pw_name;
        if name.is_null() {
            return current_uid().to_string();
        }
        std::ffi::CStr::from_ptr(name).to_string_lossy().into_owned()
    }
}

/// Trouve le session-id dans un répertoire de sessions logind (le vrai
/// `/run/systemd/sessions` comme les répertoires de test) : priorité au
/// `SCOPE=` correspondant à notre cgroup, sinon au premier `UID=` qui est
/// le nôtre. Fonctions pures — testables sur des fichiers factices.
pub fn find_session_id(dir: &Path, our_scope: Option<&str>, our_uid: u32) -> Option<String> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut by_scope = None;
    let mut by_uid = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let content = std::fs::read_to_string(&path).ok()?;
        let field = |key: &str| -> Option<String> {
            content
                .lines()
                .find(|l| l.starts_with(&format!("{key}=")))
                .map(|l| l[key.len() + 1..].to_string())
        };
        let id = entry.file_name().to_string_lossy().into_owned();
        if let Some(scope) = our_scope {
            if field("SCOPE").as_deref() == Some(scope) {
                by_scope = Some(id);
                break;
            }
        }
        if by_uid.is_none() && field("UID").as_deref() == Some(&our_uid.to_string()) {
            by_uid = Some(id);
        }
    }
    by_scope.or(by_uid)
}

/// Session-id de l'agent : `XDG_SESSION_ID` sinon repli fichier
/// (`/run/systemd/sessions`). `None` si aucune session ne peut être
/// déterminée (l'agent ne peut pas s'enregistrer — le démon journalise et
/// s'arrête).
pub fn detect_session_id() -> Option<String> {
    if let Ok(id) = std::env::var("XDG_SESSION_ID") {
        if !id.is_empty() {
            return Some(id);
        }
    }
    find_session_id(
        Path::new("/run/systemd/sessions"),
        self_cgroup_scope().as_deref(),
        current_uid(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_session(dir: &Path, name: &str, content: &str) {
        std::fs::write(dir.join(name), content).unwrap();
    }

    #[test]
    fn la_porte_scoppee_emporte() {
        let dir = std::env::temp_dir().join(format!("yaor-sessions-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        write_session(
            &dir,
            "c2",
            "UID=0\nUSER=root\nTYPE=tty\nCLASS=user-early\nSCOPE=session-c2.scope\nSEAT=seat0\n",
        );
        write_session(
            &dir,
            "c1",
            "UID=1000\nUSER=yaor\nTYPE=unspecified\nCLASS=background\nSCOPE=session-c1.scope\n",
        );
        // Scope correspondante → c1 (même si c2 est lu en premier).
        assert_eq!(
            find_session_id(&dir, Some("session-c1.scope"), 1000).as_deref(),
            Some("c1")
        );
        // Pas de scope → premier UID match (c1, uid 1000).
        assert_eq!(find_session_id(&dir, None, 1000).as_deref(), Some("c1"));
        // UID inconnu, sans scope → rien.
        assert_eq!(find_session_id(&dir, None, 4242), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn le_repli_uid_choisit_notre_session_parmi_plusieurs() {
        let dir = std::env::temp_dir().join(format!("yaor-sessions2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        write_session(
            &dir,
            "c2",
            "UID=0\nUSER=root\nSCOPE=session-c2.scope\n",
        );
        write_session(
            &dir,
            "c4",
            "UID=1000\nUSER=yaor\nSCOPE=session-c4.scope\n",
        );
        write_session(
            &dir,
            "c5",
            "UID=1000\nUSER=yaor\nSCOPE=session-c5.scope\n",
        );
        // Sans scope : premier fichier UID=1000 (c4 ou c5 — l'ordre du
        // read_dir n'est pas garanti, mais toujours un 1000).
        let found = find_session_id(&dir, None, 1000).expect("session uid 1000");
        assert!(found == "c4" || found == "c5");
        // Scope exacte → la bonne.
        assert_eq!(
            find_session_id(&dir, Some("session-c5.scope"), 1000).as_deref(),
            Some("c5")
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn repertoire_absent_rend_none() {
        assert_eq!(
            find_session_id(Path::new("/run/systemd/sessions-inexistant-yaor"), None, 0),
            None
        );
    }
}
