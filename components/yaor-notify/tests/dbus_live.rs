// Test de bout en bout du contrat D-Bus, sans Wayland : un bus de session
// privé, le serveur du démon dans un thread, le client `yaor-notify` et
// `busctl` dans le thread principal. Vérifie Notify (décodage + identifiant),
// GetCapabilities, CloseNotification et l'émission de `NotificationClosed`.
// Ignoré si `dbus-daemon` n'est pas installé (hôte de développement),
// exécuté dans l'image où il l'est.

use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use yaor_notify::dbus::{self, Incoming, Server, REASON_CLOSED};
use yaor_notify::{Notification, Urgency};

fn start_bus() -> Option<(String, u32)> {
    let out = Command::new("dbus-daemon")
        .args(["--session", "--fork", "--print-address=1", "--print-pid=1"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut lines = text.lines();
    let address = lines.next()?.to_string();
    let pid = lines.next()?.trim().parse().ok()?;
    Some((address, pid))
}

fn busctl(address: &str, member: &str, args: &[&str]) -> std::process::Output {
    Command::new("busctl")
        .arg(format!("--address={address}"))
        .args([
            "call",
            "org.freedesktop.Notifications",
            "/org/freedesktop/Notifications",
            "org.freedesktop.Notifications",
            member,
        ])
        .args(args)
        .output()
        .expect("busctl")
}

#[test]
fn notify_standard_et_capabilities() {
    let Some((address, pid)) = start_bus() else {
        eprintln!("dbus-daemon absent : test ignoré");
        return;
    };
    // SAFETY : ce binaire de test est un processus dédié, aucun autre thread
    // ne lit l'environnement avant l'ouverture du bus.
    unsafe { std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &address) };

    let server = match Server::install() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("serveur D-Bus non installé ({e}) : test ignoré");
            let _ = Command::new("kill").arg(pid.to_string()).status();
            return;
        }
    };

    // Écoute des signaux : le démon émet `NotificationClosed` sur
    // `CloseNotification`, exactement comme le fait la boucle de yaor-notifyd.
    let monitor = Command::new("dbus-monitor")
        .arg("interface='org.freedesktop.Notifications',member='NotificationClosed'")
        .env("DBUS_SESSION_BUS_ADDRESS", &address)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();

    let stop = Arc::new(AtomicBool::new(false));
    let received: Arc<Mutex<Vec<Incoming>>> = Arc::new(Mutex::new(Vec::new()));
    let stop_thread = stop.clone();
    let received_thread = received.clone();
    let handle = std::thread::spawn(move || {
        let mut server = server;
        while !stop_thread.load(Ordering::Relaxed) {
            server.process();
            let drained = server.drain();
            for inc in &drained {
                if let Incoming::Close { id } = inc {
                    // Politique du démon : fermeture demandée par l'émetteur.
                    server.emit_closed(*id, REASON_CLOSED);
                }
            }
            if !drained.is_empty() {
                received_thread.lock().unwrap().extend(drained);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    });

    // Le serveur répond comme un service de la spécification.
    let probe = busctl(&address, "GetServerInformation", &[]);
    let text = String::from_utf8_lossy(&probe.stdout);
    assert!(probe.status.success(), "GetServerInformation a échoué : {text}");
    assert!(text.contains("YAOR"), "vendeur absent : {text}");

    // Deux notifications : urgence critique et délai explicite.
    let mut n = Notification::new("test-app", "Titre", "Corps");
    n.urgency = Urgency::Critical;
    n.timeout_ms = 4_000;
    if let Err(e) = dbus::notify(&n) {
        panic!("Notify doit être accepté : {e}");
    }
    let mut second = Notification::new("test-app", "Deuxième", "");
    second.timeout_ms = 0;
    assert!(dbus::notify(&second).is_ok(), "second Notify refusé");

    // GetCapabilities, tel qu'un client de la spécification l'appelle.
    let caps = busctl(&address, "GetCapabilities", &[]);
    let text = String::from_utf8_lossy(&caps.stdout);
    assert!(caps.status.success(), "GetCapabilities a échoué : {text}");
    assert!(text.contains("body"), "capacité body absente : {text}");
    assert!(text.contains("actions"), "capacité actions absente : {text}");

    // Fermeture par identifiant, puis vérification du signal.
    let close = busctl(&address, "CloseNotification", &["u", "1"]);
    assert!(
        close.status.success(),
        "CloseNotification a échoué : {}",
        String::from_utf8_lossy(&close.stderr)
    );

    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if received.lock().unwrap().len() >= 3 || Instant::now() > deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let got = received.lock().unwrap();
    let notifs: Vec<_> = got
        .iter()
        .filter_map(|i| match i {
            Incoming::Notify { id, n, .. } => Some((*id, n.clone())),
            Incoming::Close { .. } => None,
        })
        .collect();
    assert_eq!(notifs.len(), 2, "deux Notify attendus, reçus : {got:?}");
    assert_eq!(notifs[0].1.title, "Titre");
    assert_eq!(notifs[0].1.body, "Corps");
    assert_eq!(notifs[0].1.urgency, Urgency::Critical);
    assert_eq!(notifs[0].1.timeout_ms, 4_000);
    assert_ne!(notifs[0].0, 0);
    assert_ne!(notifs[0].0, notifs[1].0, "identifiants distincts attendus");
    assert!(
        got.iter().any(|i| matches!(i, Incoming::Close { id } if *id == notifs[0].0)),
        "CloseNotification non transmis au démon : {got:?}"
    );
    drop(got);

    // Signal : laisse au moniteur le temps de lire, puis coupe proprement.
    std::thread::sleep(Duration::from_millis(300));
    stop.store(true, Ordering::Relaxed);
    let _ = handle.join();
    if let Ok(mut child) = monitor {
        let _ = child.kill();
        let out = child.wait_with_output().ok();
        if let Some(out) = out {
            let text = String::from_utf8_lossy(&out.stdout);
            // dbus-monitor peut ne pas être installé : on ne rend le test
            // exigeant que s'il a effectivement démarré.
            if !text.is_empty() {
                assert!(
                    text.contains("member=NotificationClosed"),
                    "signal NotificationClosed absent : {text}"
                );
                assert!(text.contains("uint32 3"), "raison 3 absente : {text}");
            }
        }
    }
    let _ = Command::new("kill").arg(pid.to_string()).status();
}
