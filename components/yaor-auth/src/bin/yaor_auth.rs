//! yaor-auth — CLI de vérification d'identité PAM (banc QA + dépannage).
//!
//! Usage :
//!
//! ```text
//! yaor-auth check <service> <user>   vérifie l'identité (service : yaor-auth,
//!                                    yaor-lock, yaor-login)
//! yaor-auth services                 liste les services PAM YAOR connus
//! ```
//!
//! Le secret est saisi par le terminal (écho coupé) — **jamais en argv,
//! jamais en variable d'environnement, jamais dans les journaux** (règle
//! ADR-035 décision C). Sans terminal (stdin pipé), la saisie vient de
//! stdin sans contrôle d'écho : réservé aux bancs automatisés.
//!
//! Codes de sortie : 0 identité vérifiée ; 1 identité invalide (mot de
//! passe incorrect, compte inconnu) ; 2 usage/paramètres ; 3 erreur système
//! d'authentification.

use std::io::Write;
use std::mem;

use yaor_auth::conversation::{Message, MessageKind};
use yaor_auth::policy::{self, SERVICE_AUTH, SERVICE_LOCK, SERVICE_LOGIN};
use yaor_auth::{authenticate, Outcome};

const PROG: &str = "yaor-auth";

fn usage(out: &mut dyn Write) {
    let _ = writeln!(
        out,
        "Usage : {PROG} check <service> <user>   vérifie l'identité PAM\n\
        \x20      {PROG} services                liste les services YAOR\n\
        \n\
        Services : {SERVICE_AUTH} (identité), {SERVICE_LOCK} (verrouillage),\n\
        {SERVICE_LOGIN} (ouverture de session) — ADR-035."
    );
}

/// Restaure les drapeaux termios d'origine à la sortie de la portée.
struct EchoGuard {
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
/// refuse le contrôle (la saisie ne doit alors pas avoir lieu).
fn disable_echo(fd: libc::c_int) -> Option<EchoGuard> {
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
/// octet ; sans le saut de ligne final. `None` en cas d'EOF immédiate.
fn read_line(fd: libc::c_int) -> Option<String> {
    let mut buf: Vec<u8> = Vec::new();
    let byte = [0u8; 1];
    loop {
        // SAFETY : lecture d'un octet dans un tampon de 1 octet ; errno
        // vérifié pour distinguer EINTR (reprise) de la fin.
        let n = unsafe { libc::read(fd, byte.as_ptr() as *mut libc::c_void, 1) };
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

fn cmd_services() -> i32 {
    println!("Services PAM YAOR (ADR-035 décision C) :");
    println!("  {SERVICE_AUTH}  — {}", policy::service_label(SERVICE_AUTH));
    println!("  {SERVICE_LOCK}  — {}", policy::service_label(SERVICE_LOCK));
    println!("  {SERVICE_LOGIN} — {}", policy::service_label(SERVICE_LOGIN));
    0
}

fn cmd_check(service: &str, user: &str) -> i32 {
    if !policy::is_known_service(service) {
        eprintln!(
            "Service inconnu : {service} (connus : {SERVICE_AUTH}, {SERVICE_LOCK}, {SERVICE_LOGIN})"
        );
        return 2;
    }

    let tty = unsafe { libc::isatty(libc::STDIN_FILENO) } == 1;
    let user_for_prompt = user.to_string();

    // Le rappel de saisie : affiche les messages PAM, lit le secret par le
    // terminal (écho coupé). Le secret rendu est recopié puis effacé par
    // yaor-auth (conversation::scrub) — rien n'est journalisé ici.
    let result = authenticate(service, user, move |message: Message| {
        match message.kind {
            MessageKind::Info | MessageKind::Error => {
                let _ = std::io::stderr().write_all(message.text.as_bytes());
                let _ = std::io::stderr().write_all(b"\n");
                None
            }
            MessageKind::PromptVisible => Some(user_for_prompt.clone()),
            MessageKind::PromptHidden => {
                if !tty {
                    // Sans terminal : stdin pipé (bancs automatisés).
                    return read_line(libc::STDIN_FILENO);
                }
                // Si l'écho ne peut pas être coupé, on annule plutôt que
                // d'exposer le secret.
                let Some(_guard) = disable_echo(libc::STDIN_FILENO) else {
                    eprintln!("Impossible de masquer la saisie (terminal indisponible).");
                    return None;
                };
                let _ = std::io::stdout().write_all(message.text.as_bytes());
                let _ = std::io::stdout().flush();
                let line = read_line(libc::STDIN_FILENO);
                let _ = std::io::stdout().write_all(b"\n");
                line
            }
        }
    });

    match result {
        Ok(()) => {
            println!(
                "Identité vérifiée ({} — {}).",
                policy::service_label(service),
                service
            );
            0
        }
        Err(err) => {
            eprintln!(
                "Échec ({} — code {}) : {}",
                policy::message_fr(err.outcome),
                err.code,
                err.libpam_text
            );
            match err.outcome {
                Outcome::AuthError | Outcome::UserUnknown => 1,
                _ => 3,
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.as_slice() {
        [] => {
            usage(&mut std::io::stdout());
            2
        }
        [a] if a == "-h" || a == "--help" || a == "help" => {
            usage(&mut std::io::stdout());
            0
        }
        [a] if a == "services" => cmd_services(),
        [sub, service, user] if sub == "check" => cmd_check(service, user),
        _ => {
            eprintln!("Argument inattendu.");
            usage(&mut std::io::stderr());
            2
        }
    };
    std::process::exit(code);
}
