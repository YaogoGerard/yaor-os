//! Adaptateur Wayland standard pour les espaces de travail YAOR.
//!
//! Le modèle de profil reste la source de vérité du compositor. Les clients
//! génériques ne voient que les espaces que le profil effectif leur expose.

use std::sync::{Arc, Mutex};

use smithay::{
    output::Output,
    reexports::wayland_server::{
        backend::{ClientId, GlobalId},
        protocol::wl_output::WlOutput,
        Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
    },
};
use wayland_protocols::ext::workspace::v1::server::{
    ext_workspace_group_handle_v1::{ExtWorkspaceGroupHandleV1, GroupCapabilities},
    ext_workspace_handle_v1::{
        self, ExtWorkspaceHandleV1, State as WorkspaceStateFlags, WorkspaceCapabilities,
    },
    ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
};

use crate::{config, policy, state::Yaor};

const VERSION: u32 = 1;
const WORKSPACE_COUNT: usize = policy::WORKSPACE_COUNT;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WorkspacePresentation {
    active: bool,
    hidden: bool,
    can_activate: bool,
}

/// Décrit ce qu'un client Wayland générique doit afficher pour le mode
/// effectif du compositor. Hors maître+pile, YAOR garde l'espace courant
/// mais masque les espaces secondaires et refuse leur activation.
fn workspace_presentations(mode: config::LayoutMode, current: usize) -> Vec<WorkspacePresentation> {
    let current = current.min(WORKSPACE_COUNT - 1);
    let tiling = mode == config::LayoutMode::MasterStack;

    (0..WORKSPACE_COUNT)
        .map(|index| {
            let active = index == current;
            WorkspacePresentation {
                active,
                hidden: !tiling && !active,
                can_activate: tiling,
            }
        })
        .collect()
}

/// Handles des ressources d'un client `ext_workspace_manager_v1`.
pub struct ManagerHandles {
    group: Option<ExtWorkspaceGroupHandleV1>,
    workspaces: Vec<(usize, ExtWorkspaceHandleV1)>,
    outputs: Vec<WlOutput>,
    pending_activation: Option<usize>,
}

impl Default for ManagerHandles {
    fn default() -> Self {
        Self {
            group: None,
            workspaces: Vec::with_capacity(WORKSPACE_COUNT),
            outputs: Vec::new(),
            pending_activation: None,
        }
    }
}

type SharedManagerHandles = Arc<Mutex<ManagerHandles>>;

/// Données attachées à chaque handle workspace.
pub struct WorkspaceHandleData {
    index: usize,
    manager: SharedManagerHandles,
}

/// État global du protocole public (staging) et gestionnaires liés.
pub struct WorkspaceState {
    #[allow(dead_code)]
    pub global: GlobalId,
    pub managers: Vec<ExtWorkspaceManagerV1>,
}

/// Crée le global standard `ext_workspace_manager_v1`.
pub fn new(dh: &DisplayHandle) -> WorkspaceState {
    let global = dh.create_global::<Yaor, ExtWorkspaceManagerV1, _>(VERSION, ());
    WorkspaceState {
        global,
        managers: Vec::new(),
    }
}

/// Publie les changements de profil et d'espace courant à tous les clients liés.
pub fn publish_all(state: &mut Yaor) {
    state
        .ext_workspace_state
        .managers
        .retain(Resource::is_alive);
    for manager in state.ext_workspace_state.managers.clone() {
        publish_manager_state(state, &manager);
    }
}

/// Appelé quand un client lie un nouveau `wl_output` : les groupes d'espaces
/// utilisent le même ensemble de sorties, les espaces YAOR couvrant toutes
/// les sorties.
pub fn output_bound(state: &mut Yaor, output: &WlOutput) {
    let Some(output_client) = output.client() else {
        return;
    };
    let mut changed = false;

    for manager in &state.ext_workspace_state.managers {
        if manager.client().map(|client| client.id()) != Some(output_client.id()) {
            continue;
        }
        let Some(handles) = manager.data::<SharedManagerHandles>() else {
            continue;
        };
        let mut handles = handles.lock().unwrap();
        if handles
            .outputs
            .iter()
            .any(|existing| existing.id() == output.id())
        {
            continue;
        }
        if let Some(group) = handles.group.as_ref() {
            group.output_enter(output);
            handles.outputs.push(output.clone());
            manager.done();
            changed = true;
        }
    }

    if changed {
        tracing::debug!("espaces Wayland : sortie ajoutée au groupe workspace");
    }
}

/// Retire une sortie du groupe d'espaces de chaque client avant que Smithay
/// ne détruise les ressources `wl_output` correspondantes.
pub fn output_removed(state: &mut Yaor, output: &Output) {
    for manager in &state.ext_workspace_state.managers {
        let Some(client) = manager.client() else {
            continue;
        };
        let leaving: Vec<_> = output.client_outputs(&client).collect();
        if leaving.is_empty() {
            continue;
        }
        let Some(handles) = manager.data::<SharedManagerHandles>() else {
            continue;
        };
        let mut handles = handles.lock().unwrap();
        let Some(group) = handles.group.clone() else {
            continue;
        };

        let mut changed = false;
        for resource in leaving {
            if handles
                .outputs
                .iter()
                .any(|existing| Resource::id(existing) == Resource::id(&resource))
            {
                group.output_leave(&resource);
                changed = true;
            }
            handles
                .outputs
                .retain(|existing| Resource::id(existing) != Resource::id(&resource));
        }
        if changed {
            manager.done();
        }
    }
}

fn publish_manager_state(state: &Yaor, manager: &ExtWorkspaceManagerV1) {
    let Some(handles) = manager.data::<SharedManagerHandles>() else {
        return;
    };
    let handles = handles.lock().unwrap();
    let presentations =
        workspace_presentations(config::layout_mode(), state.layout.current_workspace);

    for (index, workspace) in &handles.workspaces {
        if let Some(presentation) = presentations.get(*index) {
            publish_workspace(workspace, *presentation);
        }
    }
    manager.done();
}

fn publish_workspace(workspace: &ExtWorkspaceHandleV1, presentation: WorkspacePresentation) {
    let mut flags = WorkspaceStateFlags::empty();
    if presentation.active {
        flags |= WorkspaceStateFlags::Active;
    }
    if presentation.hidden {
        flags |= WorkspaceStateFlags::Hidden;
    }
    workspace.state(flags);
    workspace.capabilities(if presentation.can_activate {
        WorkspaceCapabilities::Activate
    } else {
        WorkspaceCapabilities::empty()
    });
}

fn publish_initial_workspace(
    workspace: &ExtWorkspaceHandleV1,
    index: usize,
    presentation: WorkspacePresentation,
) {
    let number = index + 1;
    workspace.id(format!("yaor-workspace-{number}"));
    workspace.name(number.to_string());
    workspace.coordinates((index as u32).to_ne_bytes().to_vec());
    publish_workspace(workspace, presentation);
}

impl GlobalDispatch<ExtWorkspaceManagerV1, (), Yaor> for Yaor {
    fn bind(
        state: &mut Self,
        dh: &DisplayHandle,
        client: &Client,
        resource: New<ExtWorkspaceManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        let handles: SharedManagerHandles = Arc::new(Mutex::new(ManagerHandles::default()));
        let manager = data_init.init(resource, handles.clone());
        let presentations =
            workspace_presentations(config::layout_mode(), state.layout.current_workspace);

        let Ok(group) =
            client.create_resource::<ExtWorkspaceGroupHandleV1, _, Yaor>(dh, manager.version(), ())
        else {
            tracing::warn!("espaces Wayland : création du groupe impossible");
            return;
        };
        manager.workspace_group(&group);
        group.capabilities(GroupCapabilities::empty()); // création non prise en charge

        let outputs: Vec<_> = state
            .space
            .outputs()
            .flat_map(|output| output.client_outputs(client))
            .collect();
        for output in &outputs {
            group.output_enter(output);
        }

        let mut workspaces = Vec::with_capacity(WORKSPACE_COUNT);
        for (index, presentation) in presentations.into_iter().enumerate() {
            let Ok(workspace) = client.create_resource::<ExtWorkspaceHandleV1, _, Yaor>(
                dh,
                manager.version(),
                WorkspaceHandleData {
                    index,
                    manager: handles.clone(),
                },
            ) else {
                tracing::warn!(
                    "espaces Wayland : création du workspace {} impossible",
                    index + 1
                );
                continue;
            };
            manager.workspace(&workspace);
            publish_initial_workspace(&workspace, index, presentation);
            group.workspace_enter(&workspace);
            workspaces.push((index, workspace));
        }

        {
            let mut data = handles.lock().unwrap();
            data.group = Some(group);
            data.workspaces = workspaces;
            data.outputs = outputs;
        }
        manager.done();
        tracing::info!("espaces Wayland : client lié ({} espaces)", WORKSPACE_COUNT);
        state.ext_workspace_state.managers.push(manager);
    }
}

impl Dispatch<ExtWorkspaceManagerV1, SharedManagerHandles, Yaor> for Yaor {
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &ExtWorkspaceManagerV1,
        request: <ExtWorkspaceManagerV1 as Resource>::Request,
        data: &SharedManagerHandles,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            ext_workspace_manager_v1::Request::Commit => {
                let requested = data.lock().unwrap().pending_activation.take();
                if config::layout_mode() == config::LayoutMode::MasterStack {
                    if let Some(index) = requested {
                        policy::switch_workspace(state, index);
                    }
                }
            }
            ext_workspace_manager_v1::Request::Stop => {
                resource.finished();
                state
                    .ext_workspace_state
                    .managers
                    .retain(|manager| manager.id() != resource.id());
            }
            _ => {}
        }
    }

    fn destroyed(
        state: &mut Self,
        _client: ClientId,
        resource: &ExtWorkspaceManagerV1,
        _data: &SharedManagerHandles,
    ) {
        state
            .ext_workspace_state
            .managers
            .retain(|manager| manager.id() != resource.id());
    }
}

impl Dispatch<ExtWorkspaceGroupHandleV1, (), Yaor> for Yaor {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &ExtWorkspaceGroupHandleV1,
        _request: <ExtWorkspaceGroupHandleV1 as Resource>::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        // YAOR a un nombre fixe d'espaces : création et destruction ne sont pas
        // annoncées comme capacités.
    }
}

impl Dispatch<ExtWorkspaceHandleV1, WorkspaceHandleData, Yaor> for Yaor {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &ExtWorkspaceHandleV1,
        request: <ExtWorkspaceHandleV1 as Resource>::Request,
        data: &WorkspaceHandleData,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, ext_workspace_handle_v1::Request::Activate)
            && config::layout_mode() == config::LayoutMode::MasterStack
        {
            data.manager.lock().unwrap().pending_activation = Some(data.index);
        }
    }

    fn destroyed(
        _state: &mut Self,
        _client: ClientId,
        resource: &ExtWorkspaceHandleV1,
        data: &WorkspaceHandleData,
    ) {
        let mut manager = data.manager.lock().unwrap();
        let resource_id = Resource::id(resource);
        if let Some(index) = manager
            .workspaces
            .iter()
            .position(|(_, workspace)| Resource::id(workspace) == resource_id)
        {
            manager.workspaces.remove(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiling_exposes_five_workspaces_and_only_current_is_active() {
        let workspaces = workspace_presentations(config::LayoutMode::MasterStack, 2);

        assert_eq!(workspaces.len(), WORKSPACE_COUNT);
        for (index, workspace) in workspaces.iter().enumerate() {
            assert!(
                !workspace.hidden,
                "workspace {index} should be visible in tiling"
            );
            assert!(workspace.can_activate);
            assert_eq!(workspace.active, index == 2);
        }
    }

    #[test]
    fn floating_profiles_hide_secondary_workspaces_and_disable_activation() {
        for mode in [config::LayoutMode::Floating, config::LayoutMode::Cascade] {
            let workspaces = workspace_presentations(mode, 3);

            assert_eq!(workspaces.len(), WORKSPACE_COUNT);
            for (index, workspace) in workspaces.iter().enumerate() {
                assert_eq!(workspace.active, index == 3);
                assert_eq!(workspace.hidden, index != 3);
                assert!(!workspace.can_activate);
            }
        }
    }

    #[test]
    fn switching_profiles_keeps_the_current_workspace_identity() {
        let tiling = workspace_presentations(config::LayoutMode::MasterStack, 4);
        let floating = workspace_presentations(config::LayoutMode::Floating, 4);
        let back_to_tiling = workspace_presentations(config::LayoutMode::MasterStack, 4);

        assert!(tiling[4].active && !tiling[4].hidden);
        assert!(floating[4].active && !floating[4].hidden);
        assert!(back_to_tiling[4].active && !back_to_tiling[4].hidden);
        assert!(floating[..4].iter().all(|workspace| workspace.hidden));
    }
}
