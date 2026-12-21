// État commun du compositor YAOR (jalon v0.4).
//
// Modèle anvil/src/state.rs (licence MIT © Smithay contributors) :
// globals Wayland, socket de session, seat (clavier + pointeur), espace
// de fenêtres. Les helpers de presentation / scanout sont des
// transpositions simplifiées d'anvil (pas de layer-shell en v0.4).

use std::{
    ffi::OsString,
    os::unix::fs::PermissionsExt,
    sync::{atomic::AtomicBool, Arc},
    time::Duration,
};

use smithay::{
    backend::{
        renderer::element::{default_primary_scanout_output_compare, RenderElementStates},
        session::Session,
    },
    desktop::utils::{
        surface_presentation_feedback_flags_from_states, surface_primary_scanout_output,
        update_surface_primary_scanout_output, with_surfaces_surface_tree,
        OutputPresentationFeedback,
    },
    desktop::{
        layer_map_for_output, PopupManager, Space, WindowSurfaceType,
    },
    input::{Seat, SeatState},
    output::Output,
    reexports::{
        calloop::{generic::Generic, Interest, LoopHandle, LoopSignal, Mode, PostAction},
        wayland_server::{
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::wl_surface::WlSurface,
            Display, DisplayHandle,
        },
    },
    utils::{Logical, Point},
    wayland::{
        compositor::{CompositorClientState, CompositorState},
        output::OutputManagerState,
        selection::data_device::DataDeviceState,
        shell::wlr_layer::{KeyboardInteractivity, Layer as WlrLayer, WlrLayerShellState},
        shell::xdg::XdgShellState,
        shm::ShmState,
        socket::ListeningSocketSource,
        xwayland_shell::XWaylandShellState,
        selection::primary_selection::PrimarySelectionState,
        selection::ext_data_control::DataControlState,
        xdg_activation::XdgActivationState,
        keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitState,
        idle_notify::IdleNotifierState,
        session_lock::{LockSurface, SessionLockManagerState},
    },
    xwayland::{X11Wm, XWayland, XWaylandEvent},
};

use crate::session::UdevData;

/// Type du contenu de l'espace : fenêtres enveloppées avec
/// décorations serveur (jalon v0.6 étape 1b.b — modèle anvil
/// WindowElement). Point de changement unique : tout le compositor
/// passe par cet alias.
pub type SpaceWindow = Space<crate::element::WindowElement>;

/// Client data : l'état par client du compositor.
#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

/// L'état du compositor : globals Wayland, espace de fenêtres, seat.
pub struct Yaor {
    /// Horodatage de démarrage (diagnostic).
    #[allow(dead_code)]
    pub start_time: std::time::Instant,
    pub socket_name: Option<OsString>,
    /// Lanceur du shell (jalon v0.6) : panel et dock (profil macOS-like)
    /// enfants du compositor, réconciliés au SIGHUP.
    pub launcher: crate::launcher::Launcher,
    pub display_handle: DisplayHandle,
    pub handle: LoopHandle<'static, Yaor>,
    /// Signal de boucle, pour les arrêts demandés par un raccourci.
    #[allow(dead_code)]
    pub loop_signal: LoopSignal,
    /// Fin de session propre (Ctrl+Alt+Suppr etc. l'arrêteront).
    pub running: AtomicBool,

    pub space: SpaceWindow,
    /// Disposition automatique (v0.5 « Desktop Core ») : liste tiling
    /// (maître + pile) et fenêtres flottantes — moteur crate::policy.
    pub layout: crate::policy::LayoutState,
    /// Fenêtres récemment créées qui n'ont pas encore pris le clavier :
    /// au premier commit de leur surface, elles reçoivent le focus sans
    /// attendre un clic (barre macOS-like : app active ; tiling : titre
    /// de la fenêtre focusée). Vide en régime établi.
    pub pending_focus: Vec<crate::element::WindowElement>,
    /// Fantômes de fenêtres en cours de fermeture (écart E-12) :
    /// instantanés CPU rejoués en fade-scale miroir jusqu'à épuisement,
    /// puis purgés par la boucle de rendu. Vide en régime établi.
    pub closing: Vec<crate::closing::ClosingGhost>,
    pub popups: PopupManager,

    pub pointer_location: Point<f64, Logical>,
    pub cursor_status: crate::render::CursorImageStatus,

    // Smithay states
    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    /// Protocole wlr_layer_shell_v1 : panneaux/docks/barres (clients
    /// layer-shell — v0.6 Caméléon, UI Engine de l'HLD).
    pub layer_shell_state: WlrLayerShellState,
    pub shm_state: ShmState,
    /// wp_viewporter : les outils superposés v0.7 étirent un tampon de 1×1
    /// pixel plein écran (bouchon) au lieu d'allouer 8 Mo.
    #[allow(dead_code)] // gardé pour la durée de vie du global
    pub viewporter_state: smithay::wayland::viewporter::ViewporterState,
    /// Global wl_output manager (conservé vivant pendant la session).
    #[allow(dead_code)]
    pub output_manager_state: OutputManagerState,
    pub seat_state: SeatState<Yaor>,
    pub data_device_state: DataDeviceState,
    /// Protocole xwayland_shell_v1 : association surfaces wayland ↔ fenêtres
    /// X11 d'un client (gestion des demandes d'override-redirect).
    pub xwayland_shell_state: XWaylandShellState,
    /// Sélection primaire (bouton du milieu — x11 copie dans les deux).
    pub primary_selection_state: PrimarySelectionState,
    /// ext-data-control-v1 : gestionnaires de presse-papiers (historique,
    /// synchronisation) sans lire les touches ni voler le focus.
    pub data_control_state: DataControlState,
    /// Protocole wlr-foreign-toplevel-management : la taskbar (panel)
    /// liste les fenêtres et leur envoie activate/minimize/close
    /// (jalon v0.6 étape 1b.c).
    pub foreign_toplevel: crate::toplevels::ForeignToplevelState,
    /// Protocole privé yaor_workspace_v1 : indicateurs du panel et
    /// yaor-ctl (conservé pour compatibilité).
    pub workspace_state: crate::workspaces::WorkspaceState,
    /// Protocole public ext_workspace_v1 pour clients de bureau génériques.
    pub ext_workspace_state: crate::ext_workspaces::WorkspaceState,
    /// xdg-activation-v1 : demande de focus motivée par une interaction.
    pub xdg_activation_state: XdgActivationState,
    /// keyboard-shortcuts-inhibit-v1 : une VM/jeu peut avaler les raccourcis.
    pub keyboard_shortcuts_inhibit_state: KeyboardShortcutsInhibitState,
    /// Surfaces qui retiennent l'inhibition de veille (idle-inhibit-v1).
    pub idle_inhibitors: Vec<WlSurface>,
    /// ext-idle-notify-v1 : les clients (écran de veille, verrouillage
    /// automatique) savent depuis quand l'utilisateur n'a pas agi.
    pub idle_notifier: IdleNotifierState<Yaor>,
    /// Gestes à plusieurs doigts du pavé tactile (yaor_motion::gesture).
    pub swipe: yaor_motion::gesture::SwipeTracker,
    /// Capture d'écran (wlr-screencopy), liste blanche de clients.
    pub screencopy: crate::screencopy::ScreencopyState,
    /// ext-session-lock-v1 : verrouillage de session (client de verrou).
    pub session_lock_state: SessionLockManagerState,
    /// Vrai entre `lock` et `unlock` : l'espace et le shell ne sont plus
    /// rendus, seules les surfaces de verrouillage le sont.
    pub locked: bool,
    /// Surfaces de verrouillage par sortie, dans l'ordre d'arrivée.
    pub lock_surfaces: Vec<(Output, LockSurface)>,
    /// Dernière activité (epoch ms) — décompte du verrouillage
    /// automatique par inactivité (lot J3, `[session] idle-lock`) :
    /// réarmée par toute entrée (`process_input_event`), comparée par
    /// la minuterie d'inactivité.
    pub last_activity: std::sync::atomic::AtomicU64,

    pub seat: Seat<Self>,

    pub backend_data: Option<UdevData>,

    /// WM X11 d'une instance Xwayland vivante (Option : pas encore prête —
    /// XWayland::spawn, puis XWaylandEvent::Ready quand le socket X11
    /// est connecté).
    pub xwm: Option<X11Wm>,
    /// Numéro du display X11 (::N) choisi par Xwayland (QA : `DISP-0`).
    pub xdisplay: Option<u32>,
}

impl Yaor {
    pub fn init(
        display: Display<Yaor>,
        dh: DisplayHandle,
        handle: LoopHandle<'static, Yaor>,
        loop_signal: LoopSignal,
        backend_data: UdevData,
        listen_on_socket: bool,
    ) -> Self {
        // Socket des clients compositor (comme anvil avec listen_on_socket).
        let socket_name = if listen_on_socket {
            let source = ListeningSocketSource::new_auto().expect("source de socket wayland");
            let socket_name = source.socket_name().to_os_string();
            handle
                .insert_source(source, |client_stream, _, data| {
                    if let Err(err) = data
                        .display_handle
                        .insert_client(client_stream, Arc::new(ClientState::default()))
                    {
                        tracing::warn!("client wayland refusé : {}", err);
                    };
                })
                .expect("insertion de la source socket");
            Some(socket_name)
        } else {
            None
        };

        handle
            .insert_source(
                Generic::new(display, Interest::READ, Mode::Level),
                |_, display, data| {
                    // Safety: on ne dépose pas le display
                    unsafe {
                        display.get_mut().dispatch_clients(data).unwrap();
                    }
                    Ok(PostAction::Continue)
                },
            )
            .expect("insertion de la source display");

        let compositor_state = CompositorState::new::<Yaor>(&dh);
        let xdg_shell_state = XdgShellState::new::<Yaor>(&dh);
        let layer_shell_state = WlrLayerShellState::new::<Yaor>(&dh);
        let shm_state = ShmState::new::<Yaor>(&dh, vec![]);
        let viewporter_state = smithay::wayland::viewporter::ViewporterState::new::<Yaor>(&dh);
        let output_manager_state = OutputManagerState::new_with_xdg_output::<Yaor>(&dh);
        let mut seat_state = SeatState::new();
        let data_device_state = DataDeviceState::new::<Yaor>(&dh);
        let xwayland_shell_state = XWaylandShellState::new::<Yaor>(&dh);
        let primary_selection_state = PrimarySelectionState::new::<Yaor>(&dh);
        // ext-data-control-v1 : lecture/écriture du presse-papiers par un
        // gestionnaire (historique type cliphist) ; le protocole public
        // remplace wlr-data-control côté clients récents.
        let data_control_state = DataControlState::new::<Yaor, _>(
            &dh,
            Some(&primary_selection_state),
            |_| true,
        );
        let foreign_toplevel = crate::toplevels::ForeignToplevelState::new(&dh);
        let workspace_state = crate::workspaces::WorkspaceState::new(&dh);
        let ext_workspace_state = crate::ext_workspaces::new(&dh);
        let xdg_activation_state = XdgActivationState::new::<Yaor>(&dh);
        let keyboard_shortcuts_inhibit_state = KeyboardShortcutsInhibitState::new::<Yaor>(&dh);
        // Globals sans état côté compositor : la création suffit.
        let _ = smithay::wayland::idle_inhibit::IdleInhibitManagerState::new::<Yaor>(&dh);
        let _ = smithay::wayland::pointer_constraints::PointerConstraintsState::new::<Yaor>(&dh);
        let _ = smithay::wayland::relative_pointer::RelativePointerManagerState::new::<Yaor>(&dh);
        let _ = smithay::wayland::xdg_system_bell::XdgSystemBellState::new::<Yaor>(&dh);
        // Méthodes de saisie : text-input-v3 pour les applications, input-method-v2
        // réservé à la liste blanche (cf. protocols::ime_allowed).
        let _ = smithay::wayland::text_input::TextInputManagerState::new::<Yaor>(&dh);
        let _ = smithay::wayland::input_method::InputMethodManagerState::new::<Yaor, _>(
            &dh,
            crate::protocols::input_method_filter(dh.clone()),
        );
        let screencopy = crate::screencopy::ScreencopyState::new(&dh);
        // ext-idle-notify-v1 : état requis (globals + minuteries par seat).
        let idle_notifier = IdleNotifierState::new(&dh, handle.clone());
        // ext-session-lock-v1 : global + filtre (tous les clients honnêtes
        // peuvent demander le verrou ; le client de verrou est lancé par
        // l'utilisateur).
        let session_lock_state = SessionLockManagerState::new::<Yaor, _>(&dh, |_| true);
        let popups = PopupManager::default();

        let seat_name = backend_data.session.seat().clone();
        let mut seat: Seat<Yaor> = seat_state.new_wl_seat(&dh, seat_name);
        // Clavier + pointeur branchés d'office (les dispositifs libinput
        // sont reconnus à chaud dans session.rs).
        seat.add_keyboard(Default::default(), 200, 25).expect("clavier du seat");
        seat.add_pointer();

        Yaor {
            start_time: std::time::Instant::now(),
            socket_name,
            launcher: Default::default(),
            display_handle: dh,
            handle,
            loop_signal,
            running: true.into(),
            layout: Default::default(),
            pending_focus: Vec::new(),
            closing: Vec::new(),
            space: Space::default(),
            popups,
            pointer_location: (0.0, 0.0).into(),
            cursor_status: crate::render::CursorImageStatus::default_named(),
            compositor_state,
            xdg_shell_state,
            layer_shell_state,
            shm_state,
            viewporter_state,
            output_manager_state,
            seat_state,
            data_device_state,
            xwayland_shell_state,
            primary_selection_state,
            data_control_state,
            foreign_toplevel,
            workspace_state,
            ext_workspace_state,
            xdg_activation_state,
            keyboard_shortcuts_inhibit_state,
            idle_inhibitors: Vec::new(),
            idle_notifier,
            swipe: yaor_motion::gesture::SwipeTracker::new(),
            screencopy,
            session_lock_state,
            locked: false,
            lock_surfaces: Vec::new(),
            // Décompte d'inactivité armé à l'ouverture de session (lot
            // J3) : pas de verrouillage automatique immédiat.
            last_activity: std::sync::atomic::AtomicU64::new(crate::lock::epoch_ms()),
            seat,
            backend_data: Some(backend_data),
            xwm: None,
            xdisplay: None,
        }
    }

    /// Démarrage de Xwayland (v0.4 étape 4, portage anvil start_xwayland).
    ///
    /// Smithay prépare les sockets UNIX `/tmp/.X11-unix/X%N`
    /// (`prepare_x11_sockets`) et le verrou `/tmp/.X%N-lock`, puis lance le
    /// binaire ; le client Wayland correspondant est inséré par spawn. Le
    /// WM (X11Wm) n'existe qu'à l'événement Ready, quand les sockets X11
    /// sont connectées (x11rb) — d'ici là les clients X11 n'ont rien à
    /// attaquer.
    pub fn start_xwayland(&mut self) {
        use std::process::Stdio;

        // Le répertoire des sockets X11 des sessions locales : smithay le
        // suppose existant (convention FHS fixée par l'amont Xorg) ; le
        // live ne crée que /tmp au boot. Mode 1777 (collaboratif, comme
        // /tmp) pour un partage multi-sessions ultérieur.
        match std::fs::create_dir_all("/tmp/.X11-unix") {
            Ok(()) => {
                if let Err(err) = std::fs::set_permissions(
                    "/tmp/.X11-unix",
                    std::fs::Permissions::from_mode(0o1777),
                ) {
                    tracing::warn!("permissions /tmp/.X11-unix : {}", err);
                }
            }
            Err(err) => tracing::warn!("répertoire /tmp/.X11-unix : {}", err),
        }

        let (xwayland, client) = match XWayland::spawn(
            &self.display_handle,
            None,
            std::iter::empty::<(String, String)>(),
            true,
            Stdio::null(),
            Stdio::null(),
            |_| (),
        ) {
            Ok(ret) => ret,
            Err(err) => {
                tracing::error!("échec du démarrage de Xwayland : {}", err);
                return;
            }
        };

        let ret = self.handle.insert_source(xwayland, move |event, _, data| match event {
            XWaylandEvent::Ready {
                x11_socket,
                display_number,
            } => match X11Wm::start_wm(data.handle.clone(), x11_socket, client.clone()) {
                Ok(wm) => {
                    tracing::info!("WM X11 attaché (display :{display_number})");
                    data.xdisplay = Some(display_number);
                    data.xwm = Some(wm);
                }
                Err(err) => {
                    tracing::error!("échec du WM X11 : {err}");
                }
            },
            XWaylandEvent::Error => {
                tracing::warn!("Xwayland a planté au démarrage");
            }
        });

        if let Err(err) = ret {
            tracing::error!("source Xwayland : {}", err);
        }
    }

    /// Nom du seat (attribué par libseat à l'ouverture de session).
    pub fn seat_name(&self) -> String {
        self.backend_data.as_ref().unwrap().session.seat().clone()
    }

    /// Surface (ou décoration) sous le pointeur : l'élément le plus
    /// haut (xdg_popup inclus), avec sa position absolue en logique
    /// f64 (convention smallvil pour le focus pointeur). Jalon 1b.b :
    /// le survol de la barre de titre renvoie la cible décoration
    /// [`crate::focus::FocusTarget::Ssd`] (boutons + grab move).
    ///
    /// Ordre de superposition (v0.6 étape 1) : layers Overlay/Top
    /// au-dessus des fenêtres (panneaux, docks), puis fenêtres de
    /// l'espace, puis layers Bottom/Background (fond — atteint
    /// seulement là où aucune fenêtre ne couvre le point ; conforme
    /// à nos clients : panneaux en Top, aucun client Background en
    /// v0.6).
    pub fn surface_under(
        &self,
        pos: Point<f64, Logical>,
    ) -> Option<(crate::focus::FocusTarget, Point<f64, Logical>)> {
        // 1) couches hautes (panneaux) — au-dessus des fenêtres
        if let Some(found) = self.layer_under(pos, &[WlrLayer::Overlay, WlrLayer::Top]) {
            return Some((crate::focus::FocusTarget::Wl(found.0), found.1));
        }
        // 2) fenêtres de l'espace (décorations incluses — 1b.b)
        if let Some(found) = self.space.element_under(pos).and_then(|(window, location)| {
            window
                .surface_under(pos - location.to_f64(), WindowSurfaceType::ALL)
                .map(|(t, p)| (t, (p + location).to_f64()))
        }) {
            return Some(found);
        }
        // 3) couches basses (fond, décor éventuel)
        self.layer_under(pos, &[WlrLayer::Bottom, WlrLayer::Background])
            .map(|(s, p)| (crate::focus::FocusTarget::Wl(s), p))
    }

    /// Recherche d'une surface layer-shell sous le pointeur, dans les
    /// couches demandées, sortie par sortie (coordonnées locales de
    /// sortie, comme anvil input_handler).
    pub(crate) fn layer_under(
        &self,
        pos: Point<f64, Logical>,
        kinds: &[WlrLayer],
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        for output in self.space.outputs() {
            let output_geo = match self.space.output_geometry(output) {
                Some(geo) => geo,
                None => continue,
            };
            let local = pos - output_geo.loc.to_f64();
            let map = layer_map_for_output(output);
            for kind in kinds {
                if let Some(layer) = map.layer_under(*kind, local) {
                    let layer_geo = map.layer_geometry(layer).unwrap_or_default();
                    if let Some((s, p)) = layer.surface_under(
                        local - layer_geo.loc.to_f64(),
                        WindowSurfaceType::ALL,
                    ) {
                        let abs = p.to_f64() + layer_geo.loc.to_f64() + output_geo.loc.to_f64();
                        return Some((s, abs));
                    }
                }
            }
        }
        None
    }

    /// La surface est-elle un layer-shell à clavier exclusif (Top ou
    /// Overlay) ? Les touches lui sont routées AVANT les fenêtres
    /// (menu de panneau ouvert — modèle anvil input_handler).
    pub fn exclusive_layer_surface(&self) -> Option<smithay::desktop::LayerSurface> {
        use smithay::wayland::shell::wlr_layer::LayerSurfaceCachedState;
        for layer in self.layer_shell_state.layer_surfaces().rev() {
            let data = smithay::wayland::compositor::with_states(layer.wl_surface(), |states| {
                *states.cached_state.get::<LayerSurfaceCachedState>().current()
            });
            if data.keyboard_interactivity == KeyboardInteractivity::Exclusive
                && (data.layer == WlrLayer::Top || data.layer == WlrLayer::Overlay)
            {
                return self.space.outputs().find_map(|o| {
                    layer_map_for_output(o)
                        .layers()
                        .find(|l| l.layer_surface() == &layer)
                        .cloned()
                });
            }
        }
        None
    }
}

/// Mise à jour de la sortie de scan-out primaire de chaque surface
/// (utilisé pour les frame callbacks et la presentation, anvil).
pub fn update_primary_scanout_output(
    space: &SpaceWindow,
    output: &Output,
    cursor_status: &crate::render::CursorImageStatus,
    render_element_states: &RenderElementStates,
) {
    space.elements().for_each(|window| {
        window.with_surfaces(|surface, states| {
            update_surface_primary_scanout_output(
                surface,
                output,
                states,
                render_element_states,
                default_primary_scanout_output_compare,
            );
        });
    });

    // Couches layer-shell : elles sont rendues hors de l'espace, mais un
    // client qui ne redessine qu'à la frame (fuzzel) a besoin de la même
    // comptabilité de sortie que les fenêtres — sans elle, ses frame
    // callbacks sont traités comme « non visibles » et bridés à 1 Hz.
    for layer in layer_map_for_output(output).layers() {
        layer.with_surfaces(|surface, states| {
            update_surface_primary_scanout_output(
                surface,
                output,
                states,
                render_element_states,
                default_primary_scanout_output_compare,
            );
        });
    }

    if let crate::render::CursorImageStatus::Surface(ref surface) = cursor_status {
        with_surfaces_surface_tree(surface, |surface, states| {
            update_surface_primary_scanout_output(
                surface,
                output,
                states,
                render_element_states,
                default_primary_scanout_output_compare,
            );
        });
    }
}

/// Feedback de présentation agrégé d'une sortie (anvil, sans layer).
pub fn take_presentation_feedback(
    output: &Output,
    space: &SpaceWindow,
    render_element_states: &RenderElementStates,
) -> OutputPresentationFeedback {
    let mut output_presentation_feedback = OutputPresentationFeedback::new(output);

    space.elements().for_each(|window| {
        if space.outputs_for_element(window).contains(output) {
            window.take_presentation_feedback(
                &mut output_presentation_feedback,
                surface_primary_scanout_output,
                |surface, _| {
                    surface_presentation_feedback_flags_from_states(surface, render_element_states)
                },
            );
        }
    });

    output_presentation_feedback
}

impl Yaor {
    /// Surface de verrouillage vivante, s'il y en a une : c'est la seule
    /// cible clavier et pointeur tant que la session est verrouillée.
    pub fn lock_keyboard_target(&self) -> Option<WlSurface> {
        self.lock_surfaces
            .iter()
            .find(|(_, surface)| surface.alive())
            .map(|(_, surface)| surface.wl_surface().clone())
    }

    /// Repeint toutes les sorties après un changement d'état global
    /// (verrouillage/déverrouillage) : le rendu est différé hors du
    /// dispatch Wayland pour ne pas le réentrer. Implémenté dans
    /// `session.rs`, qui possède les backends DRM.
    pub fn redraw_all(&mut self) {
        crate::session::redraw_all(self);
    }
}

/// Post-rendu : échelle fractionnelle + frame callbacks + feedback
/// dmabuf (adapté d'anvil post_repaint, sans layer ni fifo).
pub fn post_repaint(
    state: &mut Yaor,
    output: &Output,
    time: impl Into<Duration>,
    dmabuf_feedback: Option<crate::session::SurfaceDmabufFeedback>,
    render_element_states: &RenderElementStates,
) {
    let time = time.into();
    let throttle = Some(Duration::from_secs(1));

    state.space.elements().for_each(|window| {
        window.with_surfaces(|surface, states| {
            let primary_scanout_output = surface_primary_scanout_output(surface, states);

            if let Some(output) = primary_scanout_output.as_ref() {
                smithay::wayland::fractional_scale::with_fractional_scale(states, |fraction_scale| {
                    fraction_scale.set_preferred_scale(output.current_scale().fractional_scale());
                });
            }
        });

        if state.space.outputs_for_element(window).contains(output) {
            window.send_frame(output, time, throttle, surface_primary_scanout_output);
            if let Some(dmabuf_feedback) = dmabuf_feedback.as_ref() {
                window.send_dmabuf_feedback(
                    output,
                    surface_primary_scanout_output,
                    |surface, _| {
                        smithay::backend::renderer::element::utils::select_dmabuf_feedback(
                            surface,
                            render_element_states,
                            &dmabuf_feedback.render_feedback,
                            &dmabuf_feedback.scanout_feedback,
                        )
                    },
                );
            }
        }
    });

    // Couches layer-shell (barre, notifications, lanceur, sélecteur) : rendues
    // hors de l'espace, elles doivent recevoir la frame comme les fenêtres.
    // Sans cela, un client piloté par les frame callbacks (fuzzel) dessine sa
    // première image puis se fige — texte et frappe jamais repeints.
    for layer in layer_map_for_output(output).layers() {
        layer.send_frame(output, time, throttle, surface_primary_scanout_output);
    }
}
