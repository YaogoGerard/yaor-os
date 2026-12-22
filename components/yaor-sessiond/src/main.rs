//! yaor-sessiond — cycle de vie du trousseau de la session (J4, ADR-036 D4).
//!
//! Le greeter **ouvre** le trousseau à la connexion (J3 — `UnlockWithSecret`
//! avec le secret de session ; le secret ne transite jamais par argv ni par
//! l'environnement, et le PAM reste la porte). Ce démon tient l'autre bout
//! du cycle :
//!
//! - **suspension** : `PrepareForSleep(true)` de logind → verrouillage ;
//! - **fin de session** : SIGTERM/SIGINT (l'unité de session emporte son
//!   groupe) → verrouillage avant de partir.
//!
//! Verrouiller = appeler `Lock` sur `org.yaor.keyring` : la clé maîtresse
//! quitte la mémoire, le coffre redevient un fichier chiffré.
//!
//! Rien n'est **ouvert** ici : un démon qui déverrouillerait devrait détenir
//! le secret — ce n'est pas son rôle (et serait une porte dérobée).
//!
//! Journal : « yaor-sessiond : … ».

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use zbus::blocking::Connection;

/// Service du trousseau sur le bus de session.
const KEYRING: &str = "org.yaor.keyring";
/// Objet exporté par le démon du trousseau.
const KEYRING_PATH: &str = "/org/yaor/keyring";

/// Fin de session demandée (SIGTERM/SIGINT) : le handler ne fait que
/// basculer ce drapeau (asynchrone-sûr), la boucle principale verrouille.
static STOP: AtomicBool = AtomicBool::new(false);

unsafe extern "C" fn on_stop(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

/// Verrouille le trousseau (best effort : déjà verrouillé ou démon absent,
/// ce n'est pas une erreur — la session se referme de toute façon).
fn lock_keyring() {
    let Ok(conn) = Connection::session() else {
        eprintln!("yaor-sessiond : bus de session inaccessible — trousseau non verrouillé");
        return;
    };
    let Ok(proxy) =
        zbus::blocking::Proxy::new(&conn, KEYRING, KEYRING_PATH, KEYRING)
    else {
        eprintln!("yaor-sessiond : trousseau injoignable — rien à verrouiller");
        return;
    };
    match proxy.call_method("Lock", &()) {
        Ok(_) => eprintln!("yaor-sessiond : trousseau verrouillé"),
        Err(e) => eprintln!("yaor-sessiond : verrouillage impossible : {e}"),
    }
}

/// logind : annonce de la mise en veille (signal, pas propriété).
#[zbus::proxy(
    interface = "org.freedesktop.login1.Manager",
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1",
    gen_async = false
)]
trait Logind {
    #[zbus(signal)]
    fn prepare_for_sleep(&self, preparing: bool) -> zbus::fdo::Result<()>;
}

/// Suit la mise en veille jusqu'à la fin du processus.
fn watch_sleep() {
    let Ok(conn) = Connection::session() else {
        eprintln!("yaor-sessiond : bus de session inaccessible — veille non suivie");
        return;
    };
    let Ok(proxy) = LogindProxy::new(&conn) else {
        eprintln!("yaor-sessiond : logind injoignable — veille non suivie");
        return;
    };
    let Ok(iter) = proxy.receive_prepare_for_sleep() else {
        eprintln!("yaor-sessiond : abonnement à PrepareForSleep impossible");
        return;
    };
    for message in iter {
        match message.args() {
            Ok(args) if *args.preparing() => {
                eprintln!("yaor-sessiond : suspension annoncée");
                lock_keyring();
            }
            Ok(_) => {}
            Err(e) => {
                eprintln!("yaor-sessiond : signal logind illisible : {e}");
                return;
            }
        }
    }
}

fn main() -> std::process::ExitCode {
    let handler = on_stop as *const () as libc::sighandler_t;
    unsafe {
        libc::signal(libc::SIGTERM, handler);
        libc::signal(libc::SIGINT, handler);
    }
    std::thread::spawn(watch_sleep);
    eprintln!("yaor-sessiond : cycle de vie du trousseau suivi");
    // Le fil de veille bloque sur le bus ; la boucle principale n'attend que
    // la fin de session (l'unité de session enverra SIGTERM à tout le groupe).
    while !STOP.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(200));
    }
    eprintln!("yaor-sessiond : fin de session");
    lock_keyring();
    std::process::ExitCode::SUCCESS
}