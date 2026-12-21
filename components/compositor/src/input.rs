// Traitement des entrées du compositor YAOR (jalon v0.4).
//
// Adapté de smallvil/src/input.rs et anvil/src/input_handler.rs (MIT) :
// clavier (filtre « forward », le policy des raccourcis viendra d'une
// étape ultérieure), pointeur en mouvement RELATIF (contrairement à
// smallvil dont la session winit produit de l'absolu — la session
// libinput produit du relatif), boutons (focus clavier à la presse),
// molette. Les demandes de grab passent par crate::grabs.

use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, GestureBeginEvent,
        GestureEndEvent, GestureSwipeUpdateEvent, InputBackend, InputEvent,
        KeyboardKeyEvent, KeyState, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
    },
    input::{
        keyboard::FilterResult,
        pointer::{AxisFrame, ButtonEvent, MotionEvent},
    },
    utils::{Point, Rectangle, SERIAL_COUNTER},
    wayland::shell::wlr_layer::Layer as WlrLayer,
};

use crate::state::Yaor;

/// Entrées libinput → seat wayland (clavier + pointeur).
pub fn process_input_event<I: InputBackend>(
    data: &mut Yaor,
    event: InputEvent<I>,
) {
    // Toute entrée réarme le décompte d'inactivité (ext-idle-notify-v1) :
    // un client d'écran de veille ou de verrouillage automatique reçoit
    // « actif » puis « inactif » au bout de son propre délai. Le
    // décompte du verrouillage automatique (lot J3, `[session]
    // idle-lock`) est armé au même endroit.
    let seat = data.seat.clone();
    data.idle_notifier.notify_activity(&seat);
    data.last_activity
        .store(crate::lock::epoch_ms(), std::sync::atomic::Ordering::Relaxed);

    // Session verrouillée : seul le client de verrou reçoit les entrées.
    // Le pointeur est gelé — aucune fenêtre cachée derrière le verrou ne
    // doit recevoir un clic.
    if data.locked {
        if let InputEvent::Keyboard { event, .. } = event {
            let serial = SERIAL_COUNTER.next_serial();
            let time = event.time_msec();
            let key_state = event.state();
            if let Some(surface) = data.lock_keyboard_target() {
                let keyboard = data.seat.get_keyboard().unwrap();
                keyboard.set_focus(
                    data,
                    Some(crate::focus::FocusTarget::Wl(surface)),
                    serial,
                );
                keyboard.input::<(), _>(
                    data,
                    event.key_code(),
                    key_state,
                    serial,
                    time,
                    // Le raccourci de déverrouillage D'URGENCE (lot J3,
                    // `keys.unlock`) est intercepté ICI : le client de
                    // verrou ne le voit jamais — c'est la porte de sortie
                    // du client mort verrouillé (smithay ne déverrouille
                    // pas) et du mot de passe oublié.
                    |data, mods, handle| {
                        if key_state == KeyState::Pressed
                            && crate::lock::emergency_unlock_match(mods, &handle)
                        {
                            crate::lock::force_unlock(data);
                            return FilterResult::Intercept(());
                        }
                        FilterResult::Forward
                    },
                );
            }
        }
        return;
    }

    match event {
        InputEvent::Keyboard { event, .. } => {
            let serial = SERIAL_COUNTER.next_serial();
            let time = event.time_msec();

            // Raccourcis du bureau (v0.5, affectations desktop.toml —
            // REQ-SW-015) : évalués à la presse ; une touche reconnue
            // est consommée (pas de transmission au client — modèle
            // anvil, FilterResult::Intercept).
            let key_state = event.state();
            let keyboard = data.seat.get_keyboard().unwrap();

            // v0.6 étape 1 : layer-shell à clavier exclusif (Top ou
            // Overlay — menu de panneau ouvert) — les touches lui sont
            // routées AVANT les fenêtres ET les raccourcis du bureau
            // (modèle anvil input_handler : KeyAction::NonEscalate).
            if let Some(layer) = data.exclusive_layer_surface() {
                // Cible maison : la wl_surface du layer (le focus
                // clavier Smithay délivre les touches à son arbre).
                let surface = layer.wl_surface().clone();
                keyboard.set_focus(data, Some(crate::focus::FocusTarget::Wl(surface)), serial);
                keyboard.input::<(), _>(data, event.key_code(), key_state, serial, time, |_, _, _| {
                    FilterResult::Forward
                });
                return;
            }

            keyboard.input::<(), _>(
                data,
                event.key_code(),
                key_state,
                serial,
                time,
                |data, mods, handle| {
                    if key_state == KeyState::Pressed {
                        let raw = handle
                            .raw_syms()
                            .first()
                            .copied()
                            .unwrap_or_else(|| handle.modified_sym());
                        let modified = handle.modified_sym();
                        if let Some(action) =
                            crate::policy::find_action(mods, raw, modified)
                        {
                            crate::policy::run_action(data, action);
                            return FilterResult::Intercept(());
                        }
                    }
                    FilterResult::Forward
                },
            );
        }
        InputEvent::PointerMotion { event, .. } => {
            // Mouvement relatif (libinput) : accumulation dans la
            // position du pointeur, bornée au rectangle des sorties.
            // Delta BRUT (delta_unaccel) : le déplacement du pointeur
            // vaut le delta du dispositif, sans accélération
            // matérielle — mouvement reproductible (QA positionnelle)
            // et 1:1 sur PS/2 ; la politique d'accélération viendra
            // avec la configuration v0.5.
            let serial = SERIAL_COUNTER.next_serial();
            let mut location = data.pointer_location + event.delta_unaccel();

            if let Some(rect) = combined_output_geometry(data) {
                location.x = location.x.clamp(rect.loc.x as f64, (rect.loc.x + rect.size.w) as f64);
                location.y = location.y.clamp(rect.loc.y as f64, (rect.loc.y + rect.size.h) as f64);
            }
            data.pointer_location = location;

            let under = data.surface_under(location);
            let pointer = data.seat.get_pointer().unwrap();
            pointer.motion(
                data,
                under,
                &MotionEvent {
                    location,
                    serial,
                    time: event.time_msec(),
                },
            );
            pointer.frame(data);
        }
        InputEvent::PointerMotionAbsolute { event, .. } => {
            let output = data.space.outputs().next().unwrap();

            let output_geo = data.space.output_geometry(output).unwrap();

            let pos: Point<f64, smithay::utils::Logical> =
                event.position_transformed(output_geo.size) + output_geo.loc.to_f64();

            // L'état du pointeur du compositor suit la position ABS
            // (le handler RELATIF le fait déjà) : sinon les clics
            // posés sur la position Smithay divergent de
            // pointer_location — leçon QA t-yaor-espaces (pilote
            // usb-tablet absolu).
            data.pointer_location = pos;

            let serial = SERIAL_COUNTER.next_serial();

            let pointer = data.seat.get_pointer().unwrap();

            let under = data.surface_under(pos);

            pointer.motion(
                data,
                under,
                &MotionEvent {
                    location: pos,
                    serial,
                    time: event.time_msec(),
                },
            );
            pointer.frame(data);
        }
        InputEvent::PointerButton { event, .. } => {
            let pointer = data.seat.get_pointer().unwrap();
            let keyboard = data.seat.get_keyboard().unwrap();

            let serial = SERIAL_COUNTER.next_serial();

            let button = event.button_code();

            let button_state = event.state();

            if ButtonState::Pressed == button_state && !pointer.is_grabbed() {
                if let Some((window, _loc)) = data
                    .space
                    .element_under(pointer.current_location())
                    .map(|(w, l)| (w.clone(), l))
                {
                    data.space.raise_element(&window, true);
                    // Décorations (1b.b) : la fenêtre cliquée porte la
                    // bordure de focus accent ; les autres au repos.
                    crate::element::update_focused_decoration(data, Some(&window));
                    // Fenêtre X11 : on demande à Xwayland de la remonter
                    // côté X aussi (sinon stacking du serveur diverge).
                    let focus = if let Some(surface) = window.x11_surface().cloned() {
                        if let Some(xwm) = data.xwm.as_mut() {
                            let _ = xwm.raise_window(&surface);
                        }
                        crate::focus::FocusTarget::X11(surface)
                    } else {
                        crate::focus::FocusTarget::Wl(
                            window.wl_surface().map(|w| w.into_owned()).expect(
                                "adversaire : fenêtre wayland sans surface",
                            ),
                        )
                    };
                    keyboard.set_focus(data, Some(focus), serial);
                    data.space.elements().for_each(|window| {
                        if let Some(toplevel) = window.toplevel() {
                            toplevel.send_pending_configure();
                        }
                    });
                    // publication foreign-toplevel : état activated (1b.c).
                    crate::toplevels::publish_all(data);
                } else {
                    // Diagnostic 1b.c : le clic dans la bande basse
                    // (taskbar) doit router vers la layer du panel —
                    // jeton QA pour vérifier le hit-test layer-shell.
                    let loc = pointer.current_location();
                    let couche = data
                        .layer_under(
                            loc,
                            &[WlrLayer::Overlay, WlrLayer::Top],
                        )
                        .is_some();
                    tracing::info!(
                        "clic hors fenetre a ({}, {}) couche_top={}",
                        loc.x as i32,
                        loc.y as i32,
                        if couche { "O" } else { "N" }
                    );
                    data.space.elements().for_each(|window| {
                        window.set_activated(false);
                        if let Some(toplevel) = window.toplevel() {
                            toplevel.send_pending_configure();
                        }
                    });
                    keyboard.set_focus(
                        data,
                        Option::<crate::focus::FocusTarget>::None,
                        serial,
                    );
                    // clic sur le bureau : aucune fenêtre décorée focusée
                    crate::element::update_focused_decoration(data, None);
                }
            }

            pointer.button(
                data,
                &ButtonEvent {
                    button,
                    state: button_state,
                    serial,
                    time: event.time_msec(),
                },
            );
            pointer.frame(data);
        }
        InputEvent::PointerAxis { event, .. } => {
            let source = event.source();

            let horizontal_amount = event
                .amount(Axis::Horizontal)
                .unwrap_or_else(|| event.amount_v120(Axis::Horizontal).unwrap_or(0.0) * 15.0 / 120.);
            let vertical_amount = event
                .amount(Axis::Vertical)
                .unwrap_or_else(|| event.amount_v120(Axis::Vertical).unwrap_or(0.0) * 15.0 / 120.);
            let horizontal_amount_discrete = event.amount_v120(Axis::Horizontal);
            let vertical_amount_discrete = event.amount_v120(Axis::Vertical);

            let mut frame = AxisFrame::new(event.time_msec()).source(source);
            if horizontal_amount != 0.0 {
                frame = frame.value(Axis::Horizontal, horizontal_amount);
                if let Some(discrete) = horizontal_amount_discrete {
                    frame = frame.v120(Axis::Horizontal, discrete as i32);
                }
            }
            if vertical_amount != 0.0 {
                frame = frame.value(Axis::Vertical, vertical_amount);
                if let Some(discrete) = vertical_amount_discrete {
                    frame = frame.v120(Axis::Vertical, discrete as i32);
                }
            }

            if source == AxisSource::Finger {
                if event.amount(Axis::Horizontal) == Some(0.0) {
                    frame = frame.stop(Axis::Horizontal);
                }
                if event.amount(Axis::Vertical) == Some(0.0) {
                    frame = frame.stop(Axis::Vertical);
                }
            }

            let pointer = data.seat.get_pointer().unwrap();
            pointer.axis(data, frame);
            pointer.frame(data);
        }
        // Gestes du pavé tactile (3-4 doigts) : espaces et vue d'ensemble.
        // Machine à états pure et testée : yaor_motion::gesture.
        InputEvent::GestureSwipeBegin { event, .. } => {
            data.swipe.begin(event.fingers());
        }
        InputEvent::GestureSwipeUpdate { event, .. } => {
            let d = event.delta();
            data.swipe.update(d.x, d.y);
        }
        InputEvent::GestureSwipeEnd { event, .. } => {
            use yaor_motion::gesture::{target_workspace, Swipe};
            if let Some(s) = data.swipe.end(event.cancelled()) {
                match s {
                    Swipe::Overview => {
                        crate::policy::run_action(
                            data,
                            crate::policy::Action::Tool(crate::policy::Tool::Overview),
                        );
                    }
                    Swipe::Back => {}
                    s => {
                        let cur = data.layout.current_workspace;
                        if let Some(n) =
                            target_workspace(cur, crate::policy::WORKSPACE_COUNT, s)
                        {
                            crate::policy::run_action(data, crate::policy::Action::Workspace(n));
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

/// Rectangle couvrant toutes les sorties (pour borner le pointeur).
fn combined_output_geometry(data: &mut Yaor) -> Option<Rectangle<i32, smithay::utils::Logical>> {
    let mut rect: Option<Rectangle<i32, smithay::utils::Logical>> = None;
    for output in data.space.outputs().cloned().collect::<Vec<_>>() {
        let geo = data.space.output_geometry(&output);
        rect = match (rect, geo) {
            (None, geo) => geo,
            (Some(r), Some(g)) => Some(r.merge(g)),
            (Some(r), None) => Some(r),
        };
    }
    rect
}
