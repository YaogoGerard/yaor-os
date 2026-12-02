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
        self.locked = false;
        self.lock_surfaces.clear();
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
    }
}

smithay::delegate_xdg_system_bell!(Yaor);
