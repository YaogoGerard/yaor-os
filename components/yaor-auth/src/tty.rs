//! Saisie de secret par terminal (tty) — sans écho, ligne par ligne
//! (lot J0/J1 ; réutilisé par `yaor-lock` et le greeter en J4, ADR-035).
//!
//! Le secret est lu octet par octet depuis le descripteur fourni (stdin du
//! processus d'authentification) ; l'écho est coupé le temps de la saisie
//! (tcgetattr/tcsetattr, ECHO retiré de c_lflag, ICANON conservé : la ligne
//! reste éditable). **Le secret ne transite jamais par argv, l'environnement
//! ni les journaux** (ADR-035 décision C).

use std::mem;

/// Restaure les drapeaux termios d'origine à la sortie de la portée.
pub struct EchoGuard {
    fd: libc::c_int,
    saved: libc::termios,
}

impl Drop for EchoGuard {
    fn drop(&mut self) {
        // SAFETY : termios `saved` capturée avant modification ; le
        // descripteur reste valide pour la durée du processus.
        unsafe { libc::tcsetattr(self.fd, libc::TCSANOW, &self.saved) };
    }
}

/// Désactive l'écho sur `fd` (saisie masquée) ; `None` si le terminal
/// refuse le contrôle (la saisie ne doit alors pas avoir lieu — un secret
/// visible serait pire qu'une annulation).
pub fn disable_echo(fd: libc::c_int) -> Option<EchoGuard> {
    let mut term: libc::termios = unsafe { mem::zeroed() };
    // SAFETY : tcgetattr vers un termios zeroed valide.
    if unsafe { libc::tcgetattr(fd, &mut term) } != 0 {
        return None;
    }
    let saved = term;
    term.c_lflag &= !libc::ECHO;
    // SAFETY : tcsetattr avec le termios modifié (ICANON conservé : la
    // saisie reste éditable, ligne à ligne).
    if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &term) } != 0 {
        return None;
    }
    Some(EchoGuard { fd, saved })
}

/// Lit une ligne sur `fd` (écho déjà coupé par l'appelant), octet par
/// octet ; sans le saut de ligne final. `None` en cas d'EOF immédiate ou de
/// saisie vide. Les interruptions (EINTR) sont reprises.
///
/// **Piège UB (bug J2, 21/12/2026)** : le tampon DOIT être `mut` et lu via
/// `as_mut_ptr()`. Un local immuable (`let byte = [0u8; 1]` + `as_ptr()`
/// recasté en `*mut`) est de l'UB : l'optimiseur release (LTO) présume la
/// valeur initiale travers l'appel FFI opaque — `byte[0]` restait alors à
/// 0, le `\n` n'était jamais reconnu, et `read_line` rendait des NUL à la
/// place du contenu du pipe (« conversation failed » PAM en VM ; le test
/// unitaire ci-dessous ne le voit qu'en profil release).
pub fn read_line(fd: libc::c_int) -> Option<String> {
    let mut buf: Vec<u8> = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        // SAFETY : lecture d'un octet dans un tampon de 1 octet MUTABLE
        // (voir le piège UB ci-dessus) ; errno vérifié pour distinguer
        // EINTR (reprise) de la fin.
        let n = unsafe { libc::read(fd, byte.as_mut_ptr() as *mut libc::c_void, 1) };
        if n > 0 {
            if byte[0] == b'\n' {
                break;
            }
            buf.push(byte[0]);
        } else if n < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            break;
        } else {
            break; // EOF
        }
    }
    if buf.is_empty() {
        return None;
    }
    String::from_utf8(buf).ok()
}

/// Vrai si `fd` est un terminal (saisie interactive possible).
pub fn is_tty(fd: libc::c_int) -> bool {
    // SAFETY : isatty sur un descripteur quelconque.
    let rc = unsafe { libc::isatty(fd) };
    rc == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_line_lect_un_tuyau() {
        // Pipe : écriture puis lecture octet par octet (chemin « stdin pipé »
        // du CLI — bancs automatisés).
        let mut fds: [libc::c_int; 2] = [0; 2];
        // SAFETY : pipe(2) standard.
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0, "pipe créé");
        // SAFETY : écriture dans le descripteur d'écriture.
        let data = b"yaor2026\n";
        assert_eq!(
            unsafe { libc::write(fds[1], data.as_ptr() as *const libc::c_void, data.len()) },
            data.len() as isize
        );
        // SAFETY : fermeture de l'écriture — la lecture verra l'EOF après.
        unsafe { libc::close(fds[1]) };
        let line = read_line(fds[0]);
        // SAFETY : fermeture de la lecture.
        unsafe { libc::close(fds[0]) };
        assert_eq!(line.as_deref(), Some("yaor2026"));
    }

    #[test]
    fn read_line_lect_un_tuyau_vide_en_eof() {
        let mut fds: [libc::c_int; 2] = [0; 2];
        // SAFETY : pipe(2) standard.
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        // SAFETY : fermeture immédiate de l'écriture → EOF.
        unsafe { libc::close(fds[1]) };
        assert_eq!(read_line(fds[0]), None);
        // SAFETY : fermeture de la lecture.
        unsafe { libc::close(fds[0]) };
    }

    /// Ouvre un pseudo-terminal (maître/esclave) — le test de saisie tty
    /// rejoue le scénario du console série de l'invité.
    struct Pty {
        master: libc::c_int,
        slave: libc::c_int,
    }
    impl Drop for Pty {
        fn drop(&mut self) {
            // SAFETY : fermeture des deux descripteurs.
            unsafe {
                libc::close(self.master);
                libc::close(self.slave);
            }
        }
    }

    fn open_pty() -> Option<Pty> {
        let mut master: libc::c_int = 0;
        let mut slave: libc::c_int = 0;
        // SAFETY : openpty alloue la paire (termios nul = valeurs par
        // défaut du noyau).
        let rc = unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if rc != 0 {
            return None;
        }
        Some(Pty { master, slave })
    }

    #[test]
    fn disable_echo_puis_read_line_sur_pty() {
        // Scénario exact du CLI en console : écho coupé, saisie ligne.
        let Some(pty) = open_pty() else {
            eprintln!("openpty indisponible — test sauté");
            return;
        };
        assert!(is_tty(pty.slave), "l'esclave du pty est un tty");
        // L'écho est-il coupé ? (c_lflag sans ECHO après disable_echo.)
        let mut term: libc::termios = unsafe { mem::zeroed() };
        // SAFETY : tcgetattr sur l'esclave.
        assert_eq!(unsafe { libc::tcgetattr(pty.slave, &mut term) }, 0);
        let echo_avant = term.c_lflag & libc::ECHO != 0;
        let _guard = disable_echo(pty.slave).expect("disable_echo sur pty");
        // SAFETY : tcgetattr après modification.
        assert_eq!(unsafe { libc::tcgetattr(pty.slave, &mut term) }, 0);
        assert_eq!(term.c_lflag & libc::ECHO, 0, "ECHO doit être retiré");
        assert!(echo_avant, "le pty neuf a l'écho par défaut");

        // Écriture côté maître → lecture côté esclave (comme la console).
        // SAFETY : écriture sur le maître.
        let data = b"yaor2026\n";
        assert_eq!(
            unsafe { libc::write(pty.master, data.as_ptr() as *const libc::c_void, data.len()) },
            data.len() as isize
        );
        let line = read_line(pty.slave);
        assert_eq!(line.as_deref(), Some("yaor2026"), "ligne lue sur le pty");

        // L'écho est restauré à la drop du garde.
        drop(_guard);
        // SAFETY : tcgetattr après restauration.
        assert_eq!(unsafe { libc::tcgetattr(pty.slave, &mut term) }, 0);
        assert_ne!(term.c_lflag & libc::ECHO, 0, "ECHO restauré après la saisie");
    }
}
