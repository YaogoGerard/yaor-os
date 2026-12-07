// yaor-notify — envoie une notification au démon (comme notify-send).
// Codes de sortie : 0 envoyée, 1 démon injoignable, 2 usage.
//
//   yaor-notify [-a app] [-u basse|normale|critique] [-t ms] titre [corps]
//
// Passerelle D-Bus d'abord (`org.freedesktop.Notifications`, donc mako ou
// yaor-notifyd), repli sur le socket YN1 pour une session sans bus.
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::process::ExitCode;

use yaor_notify::{encode, socket_path, Notification, Urgency};

const USAGE: &str = "usage : yaor-notify [-a app] [-u basse|normale|critique] [-t ms] titre [corps]";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut n = Notification::new("", "", "");
    let mut positional: Vec<String> = Vec::new();
    while let Some(a) = args.next() {
        match a.as_str() {
            "-a" | "--app" => match args.next() {
                Some(v) => n.app = v,
                None => return usage("-a attend un nom d'application"),
            },
            "-u" | "--urgency" => match args.next().as_deref().and_then(Urgency::parse) {
                Some(u) => n.urgency = u,
                None => return usage("-u attend basse, normale ou critique"),
            },
            "-t" | "--timeout" => match args.next().and_then(|v| v.parse().ok()) {
                Some(ms) => n.timeout_ms = ms,
                None => return usage("-t attend une durée en millisecondes"),
            },
            "-h" | "--help" => {
                eprintln!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            _ => positional.push(a),
        }
    }
    let mut it = positional.into_iter();
    let Some(title) = it.next() else {
        return usage("titre manquant");
    };
    n.title = title;
    n.body = it.collect::<Vec<_>>().join(" ");

    // Canal standard : n'importe quel démon qui implémente la spécification
    // (yaor-notifyd, mako) le reçoit, sans connaître YAOR.
    if yaor_notify::dbus::notify(&n).is_ok() {
        return ExitCode::SUCCESS;
    }

    // Repli : session sans bus, ou démon qui n'écoute que YN1.
    let path = socket_path(&yaor_sys::runtime_dir());
    match UnixStream::connect(&path) {
        Ok(mut s) => {
            if let Err(e) = writeln!(s, "{}", encode(&n)) {
                eprintln!("yaor-notify: envoi impossible : {e}");
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("yaor-notify: démon injoignable ({}) : {e}", path.display());
            ExitCode::from(1)
        }
    }
}

fn usage(msg: &str) -> ExitCode {
    eprintln!("yaor-notify: {msg}\n{USAGE}");
    ExitCode::from(2)
}
