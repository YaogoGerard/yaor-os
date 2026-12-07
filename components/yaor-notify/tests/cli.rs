//! Le CLI `yaor-notify` parle bien au socket du démon (protocole YN1) quand
//! aucun service ne tient `org.freedesktop.Notifications`. Le bus de session
//! de l'hôte est neutralisé : sinon les tests enverraient de vraies
//! notifications au bureau, ou bloqueraient sur son démon.
use std::io::Read;
use std::os::unix::net::UnixListener;
use std::process::Command;

/// Adresse de bus volontairement injoignable : `sd_bus_open_user` échoue,
/// le CLI doit retomber sur YN1.
const NO_BUS: &str = "unix:path=/nonexistent/yaor-test-bus";

fn run_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("yaor-cli-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("yaor")).unwrap();
    d
}

#[test]
fn le_cli_envoie_une_notification_decodable() {
    let rt = run_dir("ok");
    let listener = UnixListener::bind(yaor_notify::socket_path(&rt.join("yaor"))).unwrap();
    let st = Command::new(env!("CARGO_BIN_EXE_yaor-notify"))
        .env("XDG_RUNTIME_DIR", &rt)
        .env("DBUS_SESSION_BUS_ADDRESS", NO_BUS)
        .args(["-a", "foot", "-u", "critique", "-t", "8000", "Compilation échouée", "3 erreurs", "dans main.rs"])
        .status()
        .unwrap();
    assert!(st.success());
    let (mut s, _) = listener.accept().unwrap();
    let mut buf = String::new();
    s.read_to_string(&mut buf).unwrap();
    let n = yaor_notify::decode(buf.trim_end()).unwrap();
    assert_eq!(n.app, "foot");
    assert_eq!(n.title, "Compilation échouée");
    assert_eq!(n.body, "3 erreurs dans main.rs");
    assert_eq!(n.urgency, yaor_notify::Urgency::Critical);
    assert_eq!(n.timeout_ms, 8000);
}

#[test]
fn codes_de_sortie_usage_et_demon_absent() {
    let rt = run_dir("ko");
    let bin = env!("CARGO_BIN_EXE_yaor-notify");
    let bus = ("DBUS_SESSION_BUS_ADDRESS", NO_BUS);
    let sans_titre = Command::new(bin)
        .env("XDG_RUNTIME_DIR", &rt)
        .env(bus.0, bus.1)
        .status()
        .unwrap();
    assert_eq!(sans_titre.code(), Some(2), "titre manquant : usage");
    let urg_ko = Command::new(bin)
        .env("XDG_RUNTIME_DIR", &rt)
        .env(bus.0, bus.1)
        .args(["-u", "enorme", "x"])
        .status()
        .unwrap();
    assert_eq!(urg_ko.code(), Some(2));
    let sans_demon = Command::new(bin)
        .env("XDG_RUNTIME_DIR", &rt)
        .env(bus.0, bus.1)
        .arg("Bonjour")
        .status()
        .unwrap();
    assert_eq!(sans_demon.code(), Some(1), "démon injoignable");
}
