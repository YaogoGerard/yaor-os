//! Configuration des écrans (`[output.NOM]`) : échelle, rotation, miroir,
//! position, mode, extinction. La décision est prise par
//! `yaor_config::access::plan` (pure, testée) ; ce module ne fait que
//! l'appliquer aux `Output` Smithay.
//!
//! Mode et extinction s'appliquent à la connexion de l'écran (modeset DRM).
//! Échelle, rotation et position sont ré-appliquées à chaud au SIGHUP.

use smithay::{
    output::{Output, Scale},
    utils::Transform,
};
use yaor_config::access::{self, ModeInfo, OutputPlan};

use crate::state::Yaor;

pub fn transform_of(t: (u32, bool)) -> Transform {
    match t {
        (0, false) => Transform::Normal,
        (90, false) => Transform::_90,
        (180, false) => Transform::_180,
        (270, false) => Transform::_270,
        (0, true) => Transform::Flipped,
        (90, true) => Transform::Flipped90,
        (180, true) => Transform::Flipped180,
        (270, true) => Transform::Flipped270,
        _ => Transform::Normal,
    }
}

/// Plan d'un écran d'après la configuration courante.
pub fn plan_for(name: &str, avail: &[ModeInfo]) -> OutputPlan {
    let cfg = crate::config::get();
    let plan = access::plan(cfg.output.get(name), avail);
    for w in &plan.warnings {
        tracing::warn!("écran {name} : {w}");
    }
    plan
}

/// Ré-applique échelle, rotation et position (SIGHUP). Les écrans sans
/// position explicite sont rangés de gauche à droite en pixels logiques.
pub fn reapply(state: &mut Yaor) {
    // Taille du pointeur (accessibilité) : suit la configuration à chaud.
    let k = crate::config::get().accessibility.cursor_scale_clamped();
    if let Some(bd) = state.backend_data.as_mut() {
        bd.pointer_image = crate::render::CursorImage::arrow_scaled(k);
    }
    let outputs: Vec<Output> = state.space.outputs().cloned().collect();
    let mut rows = Vec::new();
    let mut plans = Vec::new();
    for o in &outputs {
        let name = o.name();
        let avail: Vec<ModeInfo> = o.modes().iter().map(|m| (m.size.w, m.size.h, m.refresh)).collect();
        let plan = plan_for(&name, &avail);
        // Mode demandé (ou préféré si la contrainte a été retirée), à chaud.
        let wanted = plan.mode.or_else(|| o.preferred_mode().map(|m| (m.size.w, m.size.h, m.refresh)));
        if let Some(w) = wanted {
            crate::session::apply_output_mode(state, o, w);
        }
        let (pw, ph) = o.current_mode().map(|m| (m.size.w, m.size.h)).unwrap_or((1920, 1080));
        rows.push((name, pw, ph, plan.scale, plan.position));
        plans.push(plan);
    }
    let layout = access::auto_layout(&rows);
    for ((o, plan), (_, x, y)) in outputs.iter().zip(plans).zip(layout) {
        let pos = (x, y).into();
        o.change_current_state(None, Some(transform_of(plan.transform)), Some(Scale::Fractional(plan.scale)), Some(pos));
        state.space.map_output(o, pos);
    }
}
