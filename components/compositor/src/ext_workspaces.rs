//! Adaptateur Wayland standard pour les espaces de travail YAOR.
//!
//! Le modèle de profil reste la source de vérité du compositor. Les clients
//! génériques ne voient que les espaces que le profil effectif leur expose.

use yaor_config::LayoutMode;

const WORKSPACE_COUNT: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WorkspacePresentation {
    active: bool,
    hidden: bool,
    can_activate: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiling_exposes_five_workspaces_and_only_current_is_active() {
        let workspaces = workspace_presentations(LayoutMode::MasterStack, 2);

        assert_eq!(workspaces.len(), WORKSPACE_COUNT);
        for (index, workspace) in workspaces.iter().enumerate() {
            assert!(!workspace.hidden, "workspace {index} should be visible in tiling");
            assert!(workspace.can_activate);
            assert_eq!(workspace.active, index == 2);
        }
    }

    #[test]
    fn floating_profile_exposes_only_current_workspace_without_switch_capability() {
        for mode in [LayoutMode::Floating, LayoutMode::Cascade] {
            let workspaces = workspace_presentations(mode, 3);

            assert_eq!(workspaces.len(), WORKSPACE_COUNT);
            for (index, workspace) in workspaces.iter().enumerate() {
                assert_eq!(workspace.active, index == 3);
                assert_eq!(workspace.hidden, index != 3);
                assert!(!workspace.can_activate);
            }
        }
    }
}
