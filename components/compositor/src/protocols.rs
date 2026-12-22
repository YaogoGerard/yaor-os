//! Protocoles de confort attendus par les applications de bureau.
//!
//! Ces globals ne changent pas la politique de fenêtrage YAOR : ils
//! suppriment des refus qui rendaient certaines applications bancales ou
//! inutilisables (jeux, machines virtuelles, lecteurs vidéo, lancement
//! depuis le lanceur).
//!
//! - `xdg-activation-v1` : un client demande le focus (lanceur, notification,
//!   ouverture de lien) ; le compositor valide le jeton puis active la
//!   fenêtre par le même chemin que la taskbar.
//! - `idle-inhibit-v1` : une vidéo ou une présentation empêche la mise en
//!   veille ; YAOR n'éteint pas encore l'écran, l'inhibition est donc
//!   satisfaite par construction mais l'état est conservé.
//! - `pointer-constraints-v1` + `relative-pointer-v1` : capture du pointeur
//!   (jeux, émulateurs, bureaux distants).
//! - `keyboard-shortcuts-inhibit-v1` : une VM ou un jeu peut avaler les
//!   raccourcis YAOR.
//! - `xdg-system-bell-v1` : cloche du terminal, acceptée sans erreur.

use smithay::{
    input::{pointer::PointerHandle, Seat},
    output::Output,
    reexports::wayland_server::{
        protocol::{wl_output::WlOutput, wl_surface::WlSurface},
        Resource,
    },
    utils::{Logical, Point},
    wayland::{
        idle_inhibit::IdleInhibitHandler,
        idle_notify::{IdleNotifierHandler, IdleNotifierState},
        session_lock::{
            LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker,
        },
        selection::ext_data_control::{DataControlHandler, DataControlState},
        keyboard_shortcuts_inhibit::{
            KeyboardShortcutsInhibitHandler, KeyboardShortcutsInhibitState,
            KeyboardShortcutsInhibitor,
        },
        pointer_constraints::{with_pointer_constraint, PointerConstraintsHandler},
        xdg_activation::{
            XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData,
        },
        xdg_system_bell::XdgSystemBellHandler,
    },
};

use crate::state::Yaor;

impl XdgActivationHandler for Yaor {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.xdg_activation_state
    }

    /// Un jeton n'est valide que s'il porte une saisie récente du siège :
    /// un client ne peut pas voler le focus sans interaction utilisateur.
    fn token_created(&mut self, _token: XdgActivationToken, data: XdgActivationTokenData) -> bool {
        let Some((serial, seat)) = data.serial else {
            return false;
        };
        let Some(keyboard) = self.seat.get_keyboard() else {
            return false;
        };
        Seat::from_resource(&seat) == Some(self.seat.clone())
            && keyboard
                .last_enter()
                .map(|last_enter| serial.is_no_older_than(&last_enter))
                .unwrap_or(false)
    }

    fn request_activation(
        &mut self,
        _token: XdgActivationToken,
        token_data: XdgActivationTokenData,
        surface: WlSurface,
    ) {
        // Jeton de plus de dix secondes : demande périmée, ignorée
        // (même garde que la référence anvil).
        if token_data.timestamp.elapsed().as_secs() >= 10 {
            return;
        }
        crate::policy::activate_surface(self, &surface);
    }
}

smithay::delegate_xdg_activation!(Yaor);

impl IdleInhibitHandler for Yaor {
    fn inhibit(&mut self, surface: WlSurface) {
        if !self.idle_inhibitors.iter().any(|known| known.id() == surface.id()) {
            self.idle_inhibitors.push(surface);
        }
        // Une vidéo/VM au premier plan gèle le décompte d'inactivité :
        // le client d'écran de veille ne doit pas s'activer pendant.
        self.idle_notifier
            .set_is_inhibited(!self.idle_inhibitors.is_empty());
    }

    fn uninhibit(&mut self, surface: WlSurface) {
        self.idle_inhibitors
            .retain(|known| known.id() != surface.id());
        self.idle_notifier
            .set_is_inhibited(!self.idle_inhibitors.is_empty());
    }
}

smithay::delegate_idle_inhibit!(Yaor);

impl IdleNotifierHandler for Yaor {
    fn idle_notifier_state(&mut self) -> &mut IdleNotifierState<Self> {
        &mut self.idle_notifier
    }
}

smithay::delegate_idle_notify!(Yaor);

impl SessionLockHandler for Yaor {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.session_lock_state
    }

    /// Verrouillage demandé : on cache tout de suite le contenu (le rendu
    /// suivant est noir, sans espace ni shell), puis on confirme au client
    /// qu'il peut créer ses surfaces de verrou.
    fn lock(&mut self, confirmation: SessionLocker) {
        self.locked = true;
        self.lock_surfaces.clear();
        confirmation.lock();
        self.redraw_all();
    }

    fn unlock(&mut self) {
        tracing::info!("verrou : déverrouillage propre reçu (unlock_and_destroy du client)");
        self.locked = false;
        self.lock_surfaces.clear();
        // Le focus clavier reste sur la surface de verrou (en train de
        // mourir avec le client) : il est libéré — le prochain clic ou
        // raccourci refocusera (même garde que le déverrouillage
        // d'urgence, crate::lock).
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        self.seat
            .get_keyboard()
            .unwrap()
            .set_focus(self, None::<crate::focus::FocusTarget>, serial);
        self.redraw_all();
    }

    /// Une sortie reçoit sa surface de verrou : taille de la sortie en
    /// configure, puis rendu plein écran au-dessus d'un fond noir.
    fn new_surface(&mut self, surface: LockSurface, output: WlOutput) {
        if !self.locked {
            return;
        }
        let Some(output) = Output::from_resource(&output) else {
            return;
        };
        if let Some(mode) = output.current_mode() {
            // Taille logique = pixels physiques / échelle de la sortie.
            let s = output.current_scale().fractional_scale().max(1.0);
            let size = smithay::utils::Size::<u32, smithay::utils::Logical>::from((
                (mode.size.w as f64 / s).round().max(1.0) as u32,
                (mode.size.h as f64 / s).round().max(1.0) as u32,
            ));
            surface.with_pending_state(|state| state.size = Some(size));
            surface.send_configure();
        }
        self.lock_surfaces.push((output, surface));
        self.redraw_all();
    }
}

smithay::delegate_session_lock!(Yaor);

impl DataControlHandler for Yaor {
    fn data_control_state(&self) -> &DataControlState {
        &self.data_control_state
    }
}

smithay::delegate_ext_data_control!(Yaor);

impl KeyboardShortcutsInhibitHandler for Yaor {
    fn keyboard_shortcuts_inhibit_state(&mut self) -> &mut KeyboardShortcutsInhibitState {
        &mut self.keyboard_shortcuts_inhibit_state
    }

    fn new_inhibitor(&mut self, inhibitor: KeyboardShortcutsInhibitor) {
        // Une VM ou un jeu au focus reçoit toutes les touches : c'est la
        // sémantique attendue, YAOR n'a pas de raccourci « réservé ».
        inhibitor.activate();
    }
}

smithay::delegate_keyboard_shortcuts_inhibit!(Yaor);

impl PointerConstraintsHandler for Yaor {
    fn new_constraint(&mut self, surface: &WlSurface, pointer: &PointerHandle<Self>) {
        use smithay::wayland::seat::WaylandFocus;
        let Some(focus) = pointer.current_focus() else {
            return;
        };
        if focus.wl_surface().as_deref() != Some(surface) {
            return;
        }
        with_pointer_constraint(surface, pointer, |constraint| {
            if let Some(constraint) = constraint {
                constraint.activate();
            }
        });
    }

    fn cursor_position_hint(
        &mut self,
        surface: &WlSurface,
        pointer: &PointerHandle<Self>,
        location: Point<f64, Logical>,
    ) {
        let active = with_pointer_constraint(surface, pointer, |constraint| {
            constraint.is_some_and(|constraint| constraint.is_active())
        });
        if !active {
            return;
        }
        let origin = self
            .space
            .elements()
            .find_map(|window| {
                (window.wl_surface().as_deref() == Some(surface)).then(|| window.geometry())
            })
            .unwrap_or_default()
            .loc
            .to_f64();
        pointer.set_location(origin + location);
    }
}

smithay::delegate_pointer_constraints!(Yaor);
smithay::delegate_relative_pointer!(Yaor);

impl XdgSystemBellHandler for Yaor {
    fn ring(&mut self, _surface: Option<WlSurface>) {
        // Pas encore de moteur de lecture audio côté compositor : la
        // cloche est acceptée et journalisée plutôt que refusée.
        tracing::debug!("cloche système demandée");
        // Son du thème XDG, hors boucle principale (processus enfant).
        yaor_sys::sound::play_event("bell");
    }
}

smithay::delegate_xdg_system_bell!(Yaor);

// ---------------------------------------------------------------------------
// Méthodes de saisie (text-input-v3 ↔ input-method-v2) : clavier virtuel,
// saisie CJK / emoji (fcitx5, ibus…). Les applications parlent text-input ;
// le moteur de saisie parle input-method et reçoit un grab clavier — il voit
// donc TOUTES les frappes. Le global input-method n'est donc offert qu'aux
// binaires d'une liste blanche (`ime_allowed`), jamais à un client quelconque.
// ---------------------------------------------------------------------------

/// Programmes autorisés à devenir méthode de saisie (nom du binaire, sans
/// chemin). Extensible via `YAOR_IME_ALLOW` (liste séparée par des virgules).
pub fn ime_allowed(exe: &str, extra: &str) -> bool {
    const BUILTIN: [&str; 9] = [
        "fcitx5",
        "fcitx",
        "ibus-daemon",
        "ibus-engine-simple",
        "ibus-engine-anthy",
        "ibus-engine-hangul",
        "ibus-ui-gtk3",
        "maliit-server",
        "yaor-ime",
    ];
    let exe = exe.trim();
    if exe.is_empty() || exe.contains('/') {
        return false;
    }
    BUILTIN.contains(&exe) || extra.split(',').map(str::trim).any(|e| !e.is_empty() && e == exe)
}

/// Binaire du processus client (via /proc/<pid>/exe), si lisible.
pub(crate) fn client_exe(client: &smithay::reexports::wayland_server::Client, dh: &smithay::reexports::wayland_server::DisplayHandle) -> Option<String> {
    let cred = client.get_credentials(dh).ok()?;
    let exe = std::fs::read_link(format!("/proc/{}/exe", cred.pid)).ok()?;
    exe.file_name().map(|n| n.to_string_lossy().trim_end_matches(" (deleted)").to_string())
}

pub fn input_method_filter(dh: smithay::reexports::wayland_server::DisplayHandle) -> impl Fn(&smithay::reexports::wayland_server::Client) -> bool + Send + Sync + 'static {
    move |client| {
        let extra = std::env::var("YAOR_IME_ALLOW").unwrap_or_default();
        match client_exe(client, &dh) {
            Some(exe) => {
                let ok = ime_allowed(&exe, &extra);
                if !ok {
                    tracing::debug!("input-method refusé à « {exe} » (hors liste blanche)");
                }
                ok
            }
            None => false,
        }
    }
}

impl smithay::wayland::input_method::InputMethodHandler for Yaor {
    fn new_popup(&mut self, surface: smithay::wayland::input_method::PopupSurface) {
        let _ = self.popups.track_popup(smithay::desktop::PopupKind::from(surface));
    }

    fn dismiss_popup(&mut self, surface: smithay::wayland::input_method::PopupSurface) {
        if let Some(parent) = surface.get_parent().map(|p| p.surface.clone()) {
            let _ = smithay::desktop::PopupManager::dismiss_popup(
                &parent,
                &smithay::desktop::PopupKind::from(surface),
            );
        }
    }

    fn popup_repositioned(&mut self, _surface: smithay::wayland::input_method::PopupSurface) {}

    fn parent_geometry(&self, parent: &WlSurface) -> smithay::utils::Rectangle<i32, smithay::utils::Logical> {
        self.space
            .elements()
            .find(|w| w.wl_surface().is_some_and(|s| &*s == parent))
            .and_then(|w| self.space.element_geometry(w))
            .unwrap_or_default()
    }
}

smithay::delegate_input_method_manager!(Yaor);
smithay::delegate_text_input_manager!(Yaor);

#[cfg(test)]
mod ime_tests {
    use super::ime_allowed;

    #[test]
    fn liste_blanche_des_methodes_de_saisie() {
        assert!(ime_allowed("fcitx5", ""));
        assert!(ime_allowed("ibus-daemon", ""));
        assert!(!ime_allowed("firefox", ""), "un navigateur ne lit pas le clavier");
        assert!(!ime_allowed("", ""));
        assert!(!ime_allowed("/usr/bin/fcitx5", ""), "nom nu uniquement");
        assert!(!ime_allowed("fcitx5-evil", ""));
        assert!(ime_allowed("mon-ime", "autre, mon-ime"));
        assert!(!ime_allowed("mon-ime", " ,"));
    }
}
