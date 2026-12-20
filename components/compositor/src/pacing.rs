// Cadence et mouvement du compositor (jalon fluidité).
//
// * Régulateur de cadence : chaque image rendue enregistre son coût
//   (`record_frame`) ; `yaor_motion::FramePacer` détecte les saccades et
//   recommande un niveau de qualité. `scale_ms` raccourcit (puis coupe) les
//   animations quand le bureau rame — la réactivité prime sur le décor — et
//   les rétablit après 180 images fluides (hystérésis).
// * Glissement des fenêtres : `tick_slides` est appelé une fois par image,
//   avant la construction des éléments de rendu. Il annonce à chaque
//   fenêtre sa position LOGIQUE réelle (indépendante de la sortie, donc sans
//   faux sauts en multi-écrans) et avance le ressort ; `render_elements`
//   n'a plus qu'à lire `slide_off`.

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use smithay::desktop::Space;
use yaor_motion::{FramePacer, Quality, SpringParams};

use crate::element::WindowElement;

struct Pace {
    pacer: FramePacer,
    last_tick: Option<Instant>,
}

fn pace() -> &'static Mutex<Pace> {
    static PACE: OnceLock<Mutex<Pace>> = OnceLock::new();
    PACE.get_or_init(|| Mutex::new(Pace { pacer: FramePacer::new(60.0), last_tick: None }))
}

/// Enregistre le coût de rendu d'une image. `refresh_mhz` : fréquence du
/// mode courant en mHz (convention Smithay/DRM), 0 si inconnue.
pub fn record_frame(cost: Duration, refresh_mhz: i32) {
    let Ok(mut p) = pace().lock() else { return };
    if refresh_mhz > 0 {
        p.pacer.set_refresh(refresh_mhz as f64 / 1000.0);
    }
    if let Some(q) = p.pacer.record(cost.as_secs_f64() * 1000.0) {
        let (frames, missed) = p.pacer.counters();
        tracing::info!(
            "cadence : qualité {:?} (images {frames}, ratées {missed}, moyenne {:.1} ms, budget {:.1} ms)",
            q,
            p.pacer.ema_ms(),
            p.pacer.budget_ms()
        );
    }
}

/// Niveau de qualité recommandé.
pub fn quality() -> Quality {
    pace().lock().map(|p| p.pacer.quality()).unwrap_or(Quality::Full)
}

/// Durée d'animation effective (ms) selon le niveau de qualité.
pub fn scale_ms(base_ms: u32) -> u32 {
    (base_ms as f32 * quality().anim_scale()).round() as u32
}

/// Avance les glissements de fenêtres d'une image. Voir l'en-tête.
pub fn tick_slides(space: &Space<WindowElement>) {
    let dt = {
        let Ok(mut p) = pace().lock() else { return };
        let now = Instant::now();
        match p.last_tick {
            None => {
                p.last_tick = Some(now);
                0.0
            }
            Some(t) => {
                let dt = now.duration_since(t).as_secs_f64();
                // Deuxième sortie dans la même image : ne pas avancer deux fois.
                if dt < 0.0005 {
                    0.0
                } else {
                    p.last_tick = Some(now);
                    dt.min(0.05) // une pause (veille, gel) ne doit pas téléporter
                }
            }
        }
    };
    let enabled = crate::config::anim_ms() > 0;
    let mut any = false;
    for w in space.elements() {
        let mut st = w.decoration_state();
        // Fenêtre neuve ou en attente de son recentrage : jamais de glissement
        // (elle apparaît directement à sa place, l'ouverture fait le reste).
        if !enabled || st.placement_pending || st.opened_at.is_none() {
            st.slide.cancel();
            st.slide_off = (0, 0);
            continue;
        }
        if let Some(loc) = space.element_location(w) {
            st.slide.retarget((loc.x, loc.y));
        }
        st.slide_off = st.slide.advance(dt, &SpringParams::WINDOW);
        any |= st.slide.active();
    }
    // Tant qu'un glissement est en cours, la boucle replanifie une image.
    crate::glass::note_animation(any);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echelle_de_duree_suit_la_qualite() {
        // Qualité pleine par défaut : durée inchangée, bornée par l'appelant.
        assert_eq!(scale_ms(250), (250.0 * quality().anim_scale()).round() as u32);
        assert_eq!(scale_ms(0), 0);
    }
}
