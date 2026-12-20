// Fermeture animée de fenêtre (écart E-12, spec motion § 3).
//
// Le client détruit sa surface à la fermeture : il ne reste rien à rendre.
// On prend donc un INSTANTANÉ HORS ÉCRAN de la fenêtre décorée (rendu
// pixman — CPU — dans une image Argb8888 ; smithay 0.7 n'expose aucune
// lecture GPU → CPU, d'où le rendu pixman plutôt qu'un blit de texture),
// on retire la fenêtre de l'espace, puis on rejoue sur l'instantané le
// miroir du fade-scale d'ouverture : fondu 1 → 0 + échelle 1.0 → 0.95,
// ease-in, durée `[theme] anim_ms` (0 = aucune animation).
//
// Déclenchement : les fermetures INITIÉES PAR LE COMPOSITOR (bouton
// fermer de la barre SSD, fermeture de la taskbar wlr-foreign-toplevel)
// ont lieu surface encore vivante — l'instantané est fidèle. Une
// fermeture initiée par le client (l'app quitte) n'a pas de signal
// préalable fiable : la fenêtre sort immédiatement, sans animation
// (limite documentée dans docs/08-ui-ux/03-components/02-motion.md).

use std::time::Instant;

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                memory::MemoryRenderBuffer, AsRenderElements, Element, RenderElement,
            },
            pixman::PixmanRenderer,
            Bind, Color32F, Frame, Offscreen, Renderer,
        },
    },
    desktop::space::SpaceElement,
    output::Output,
    utils::{Logical, Physical, Point, Rectangle, Scale, Size, Transform},
};

use crate::{element::WindowRenderElement, element::WindowElement, policy, state::Yaor, ssd};

/// Fantôme d'une fenêtre en cours de fermeture : instantané CPU +
/// géométrie en pixels physiques de la sortie + horloge. Dessiné au-dessus
/// de l'espace tant que la progression n'a pas atteint 1, puis purgé.
pub struct ClosingGhost {
    pub buffer: MemoryRenderBuffer,
    /// Position en pixels physiques de la sortie (0,0 = origine sortie).
    pub loc: Point<i32, Physical>,
    pub size: Size<i32, Physical>,
    /// Sortie sur laquelle la fenêtre était au moment de la fermeture.
    pub output: Output,
    pub started_at: Instant,
    /// Sortie d'espace de travail : décalage horizontal final (px physiques)
    /// au lieu du fondu-réduction de la fermeture.
    pub exit_dx: Option<i32>,
}

impl ClosingGhost {
    /// Progression 0..1 (ease-in) ; 1 si les animations sont coupées.
    pub fn progress(&self, anim_ms: u32) -> f32 {
        crate::glass::close_progress(self.started_at.elapsed().as_millis() as u64, anim_ms)
    }
}

/// Géométrie du fantôme : l'image couvre la fenêtre (barre comprise) plus
/// la marge d'ombre de chaque côté ; la position est relative à la sortie
/// (coordonnées de rendu de `output_elements`). `None` si dégénérée.
pub(crate) fn ghost_geometry(
    win_loc: Point<i32, Logical>,
    output_loc: Point<i32, Logical>,
    win_size: Size<i32, Logical>,
    scale: Scale<f64>,
    margin: i32,
) -> Option<(Point<i32, Physical>, Size<i32, Physical>)> {
    let w = win_size.w + 2 * margin;
    let h = win_size.h + 2 * margin;
    if w <= 0 || h <= 0 {
        return None;
    }
    let px = |v: i32, s: f64| (v as f64 * s).round() as i32;
    let size = Size::from((px(w, scale.x), px(h, scale.y)));
    let rel = win_loc - output_loc;
    let loc = Point::from((
        px(rel.x, scale.x) - px(margin, scale.x),
        px(rel.y, scale.y) - px(margin, scale.y),
    ));
    Some((loc, size))
}

/// Instantané hors écran de la fenêtre décorée (barre SSD, bordures,
/// ombre et surface cliente comprises) rendu par pixman dans une image
/// Argb8888, puis encapsulé dans un `MemoryRenderBuffer`. `None` si la
/// fenêtre n'a ni sortie ni géométrie, ou si le rendu pixman échoue
/// (alors : fermeture sans animation, jamais de blocage).
fn snapshot_ghost(state: &Yaor, window: &WindowElement) -> Option<ClosingGhost> {
    let win_geo = state.space.element_geometry(window)?;
    let output = state
        .space
        .outputs_for_element(window)
        .into_iter()
        .next()
        .or_else(|| state.space.outputs().next().cloned())?;
    let output_geo = state.space.output_geometry(&output)?;
    let scale = Scale::from(output.current_scale().fractional_scale());

    let bbox = window.bbox();
    let is_ssd = window.decoration_state().is_ssd;
    // Marge d'ombre : les fenêtres décorées peignent un halo (w+2M)x(h+2M).
    let margin = if is_ssd { ssd::SHADOW_M } else { 0 };
    let (loc, size) = ghost_geometry(win_geo.loc, output_geo.loc, bbox.size, scale, margin)?;

    let mut pixman = match PixmanRenderer::new() {
        Ok(r) => r,
        Err(err) => {
            tracing::warn!("fermeture : renderer pixman indisponible : {}", err);
            return None;
        }
    };
    let mut image = match pixman.create_buffer(Fourcc::Argb8888, Size::from((size.w, size.h))) {
        Ok(img) => img,
        Err(err) => {
            tracing::warn!("fermeture : buffer pixman refusé : {}", err);
            return None;
        }
    };

    // La fenêtre est rendue à la position (marge, marge) de l'image :
    // l'ombre (décalée de -M autour de la fenêtre) tombe à (0,0).
    let margin_px = Point::<i32, Physical>::from((
        (margin as f64 * scale.x).round() as i32,
        (margin as f64 * scale.y).round() as i32,
    ));
    // Les éléments d'abord (ils n'empruntent le renderer que le temps de
    // leur construction — les textures pixman sont possédées), puis la
    // frame (qui emprunte le renderer pour sa durée de vie).
    let elements = window.render_elements::<WindowRenderElement<PixmanRenderer>>(
        &mut pixman,
        margin_px,
        scale,
        1.0,
    );
    let result = (|| -> Result<(), smithay::backend::renderer::pixman::PixmanError> {
        let mut target = pixman.bind(&mut image)?;
        let mut frame = pixman.render(&mut target, size, Transform::Normal)?;
        frame.clear(Color32F::TRANSPARENT, &[Rectangle::from_size(size)])?;
        // Ordre de peinture : le vec est « premier = dessus » (convention
        // du rendu YAOR/Smithay) — on dessine de bas en haut.
        for element in elements.iter().rev() {
            let geo = element.geometry(scale);
            let full = Rectangle::from_size(geo.size);
            element.draw(&mut frame, element.src(), geo, &[full], &[])?;
        }
        // pixman : le rendu est synchrone — le point de synchronisation
        // est déjà signalé (on l'ignore volontairement).
        let _ = frame.finish()?;
        Ok(())
    })();
    if let Err(err) = result {
        tracing::warn!("fermeture : instantané pixman impossible : {}", err);
        return None;
    }

    // Copie ligne à ligne (le stride pixman peut comporter un remplissage).
    let (iw, ih, stride) = (image.width(), image.height(), image.stride());
    let mut px = vec![0u8; (4 * iw * ih) as usize];
    unsafe {
        let src = image.data();
        for y in 0..ih {
            std::ptr::copy_nonoverlapping(
                (src as *const u8).add(y * stride),
                px.as_mut_ptr().add(y * iw * 4),
                iw * 4,
            );
        }
    }
    let buffer = MemoryRenderBuffer::from_slice(
        &px,
        Fourcc::Argb8888,
        (iw as i32, ih as i32),
        1,
        Transform::Normal,
        None,
    );
    Some(ClosingGhost {
        buffer,
        loc,
        size,
        output,
        started_at: Instant::now(),
        exit_dx: None,
    })
}

/// Fantôme de SORTIE d'espace de travail : instantané de la fenêtre qui
/// quitte l'écran et glisse de `dx` px (physiques) en s'effaçant. À appeler
/// AVANT de retirer la fenêtre de l'espace ; no-op si les animations sont
/// coupées (accessibilité, bureau qui rame) ou si l'instantané échoue.
pub fn push_workspace_exit(state: &mut Yaor, window: &WindowElement, dx: i32) {
    if crate::config::anim_ms() == 0 {
        return;
    }
    if let Some(mut g) = snapshot_ghost(state, window) {
        g.exit_dx = Some(dx);
        state.closing.push(g);
    }
}

/// Ouvre une fermeture de fenêtre : instantané hors écran (si la fenêtre
/// était visible et les animations activées), retrait de l'espace et de
/// la disposition, report du focus, génération du fantôme.
///
/// Idempotent : une fenêtre déjà retirée (ni dans l'espace, ni minimisée)
/// est ignorée — bouton SSD et taskbar peuvent se succéder sans doublon.
pub fn begin_close(state: &mut Yaor, window: &WindowElement) {
    let was_mapped = state.space.element_geometry(window).is_some();
    let was_minimized = state
        .layout
        .minimized
        .iter()
        .any(|(w, _, _)| policy::same_window(w, window));
    if !was_mapped && !was_minimized {
        return;
    }

    let anim_ms = crate::config::anim_ms();
    let ghost = if anim_ms > 0 && was_mapped {
        match snapshot_ghost(state, window) {
            Some(g) => Some(g),
            None => {
                tracing::warn!("fermeture : sortie sans animation (instantané indisponible)");
                None
            }
        }
    } else {
        None
    };

    if was_mapped {
        state.space.unmap_elem(window);
    }
    state.layout.tiled.retain(|w| !policy::same_window(w, window));
    state.layout.floating.retain(|w| !policy::same_window(w, window));
    state.layout.minimized.retain(|(w, _, _)| !policy::same_window(w, window));
    for slot in &mut state.layout.workspaces {
        slot.retain(|(w, _, _)| !policy::same_window(w, window));
    }
    state.pending_focus.retain(|w| !policy::same_window(w, window));

    // Focus : si la fenêtre fermée portait le clavier, le report sur la
    // sommet de pile restant (miroir de `policy::minimize_window`).
    let had_focus = state
        .seat
        .get_keyboard()
        .and_then(|k| k.current_focus())
        .map(|focus| match &focus {
            crate::focus::FocusTarget::Wl(ws) => window
                .toplevel()
                .map(|t| t.wl_surface() == ws)
                .unwrap_or(false),
            crate::focus::FocusTarget::X11(xs) => {
                window.x11_surface().map(|s| s == xs).unwrap_or(false)
            }
            _ => false,
        })
        .unwrap_or(false);
    if had_focus {
        let next = state.space.elements().last().cloned();
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        if let Some(keyboard) = state.seat.get_keyboard() {
            match next.as_ref() {
                Some(w) => {
                    let focus = w
                        .wl_surface()
                        .map(|s| crate::focus::FocusTarget::Wl(s.into_owned()))
                        .or_else(|| w.x11_surface().cloned().map(crate::focus::FocusTarget::X11));
                    if let Some(focus) = focus {
                        keyboard.set_focus(state, Some(focus), serial);
                    }
                    crate::element::update_focused_decoration(state, Some(w));
                }
                None => {
                    keyboard.set_focus(state, None::<crate::focus::FocusTarget>, serial);
                    crate::element::update_focused_decoration(state, None);
                }
            }
        }
    }

    if let Some(ghost) = ghost {
        state.closing.push(ghost);
    }

    // La taskbar doit perdre l'entrée immédiatement (handle `closed`).
    crate::toplevels::publish_all(state);
    // Repeindre tout de suite : le fantôme démarre sans attendre un commit.
    crate::session::redraw_all(state);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometrie_fantome_avec_marge_ombre() {
        // Fenêtre 100x50 à (200,100), sortie à (0,0), échelle 1, marge 16 :
        // image 132x82, position (184,84) — la marge tombe hors fenêtre.
        let (loc, size) =
            ghost_geometry(
                Point::from((200, 100)),
                Point::from((0, 0)),
                Size::from((100, 50)),
                Scale::from(1.0),
                16,
            )
            .unwrap();
        assert_eq!(size, Size::from((132, 82)));
        assert_eq!(loc, Point::from((184, 84)));
    }

    #[test]
    fn geometrie_fantome_sans_marge() {
        let (loc, size) =
            ghost_geometry(
                Point::from((10, 10)),
                Point::from((0, 0)),
                Size::from((64, 48)),
                Scale::from(1.0),
                0,
            )
            .unwrap();
        assert_eq!(size, Size::from((64, 48)));
        assert_eq!(loc, Point::from((10, 10)));
    }

    #[test]
    fn geometrie_fantome_relative_a_la_sortie() {
        // Fenêtre à (1920,0) sur une sortie placée à (1920,0) : position
        // locale (0,0) moins la marge.
        let (loc, size) =
            ghost_geometry(
                Point::from((1920, 0)),
                Point::from((1920, 0)),
                Size::from((100, 100)),
                Scale::from(1.0),
                16,
            )
            .unwrap();
        assert_eq!(size, Size::from((132, 132)));
        assert_eq!(loc, Point::from((-16, -16)));
    }

    #[test]
    fn geometrie_fantome_degeneree() {
        assert!(ghost_geometry(
            Point::from((0, 0)),
            Point::from((0, 0)),
            Size::from((0, 50)),
            Scale::from(1.0),
            0
        )
        .is_none());
    }
}
