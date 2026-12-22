//! Fumage **lecture seule** du backend NetworkManager (QA terrain) :
//! état de la station et réseaux vus. N'active aucune connexion.
//!
//!     cargo run -p yaor-sys --example nm-smoke --release

fn main() {
    if let Some(state) = yaor_sys::read_wifi() {
        match yaor_sys::wifi_scan(&state.device) {
            Ok(()) => println!("wifi_scan({}) -> Ok", state.device),
            Err(e) => println!("wifi_scan({}) -> Err : {e}", state.device),
        }
        std::thread::sleep(std::time::Duration::from_secs(4));
    }
    match yaor_sys::read_wifi() {
        None => println!("read_wifi() -> None (pas d'adaptateur / bus injoignable)"),
        Some(state) => {
            println!(
                "device={} powered={} state={} connected={:?}",
                state.device, state.powered, state.state, state.connected
            );
            println!("réseaux vus : {}", state.networks.len());
            for net in state.networks.iter().take(6) {
                println!(
                    "  {:<24} signal={:>3}  {}  {}",
                    net.ssid,
                    net.signal,
                    if net.secured { "protégé" } else { "ouvert" },
                    if net.connected { "(connecté)" } else { "" }
                );
            }
        }
    }
}