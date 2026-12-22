//! Fumage **sans danger** du backend Bluetooth (QA terrain) : état de
//! l'adaptateur et liste des appareils, puis aller-retour découvrabilité
//! (réversible). N'allume/éteint jamais la radio et ne touche à aucun
//! appareil (pas de connexion, pas d'appairage, pas de retrait).
//!
//!     cargo run -p yaor-sys --example bt-smoke --release

fn main() {
    match yaor_sys::read_bluetooth() {
        None => println!(
            "read_bluetooth() -> None (pas d'adaptateur ou bluetoothd injoignable)"
        ),
        Some(state) => {
            println!(
                "adaptateur {} ({}) powered={} discoverable={} discovering={}",
                state.adapter.alias,
                state.adapter.address,
                state.adapter.powered,
                state.adapter.discoverable,
                state.adapter.discovering
            );
            println!("appareils : {}", state.devices.len());
            for device in &state.devices {
                println!(
                    "  {:<28} {} {:<8} {}",
                    device.name,
                    device.address,
                    if device.paired { "appairé" } else { "" },
                    if device.connected { "(connecté)" } else { "" }
                );
            }
            match yaor_sys::bt_set_discoverable(true) {
                Ok(()) => println!("bt_set_discoverable(true) -> Ok"),
                Err(e) => println!("bt_set_discoverable(true) -> Err : {e}"),
            }
            match yaor_sys::bt_set_discoverable(false) {
                Ok(()) => println!("bt_set_discoverable(false) -> Ok"),
                Err(e) => println!("bt_set_discoverable(false) -> Err : {e}"),
            }
            if let Some(state) = yaor_sys::read_bluetooth() {
                println!(
                    "après aller-retour : discoverable={}",
                    state.adapter.discoverable
                );
            }
        }
    }
}