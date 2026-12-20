//! Applications natives YAOR (logique pure + rendu yaor-ui).
pub mod calc;
pub mod editor;
pub mod monitor;
pub mod viewer;

use yaor_ui::{Painter, Rect};

/// Bouton plat arrondi avec libellé centré.
pub(crate) fn button(p: &mut dyn Painter, r: Rect, label: &str, bg: u32, fg: u32, size: u32) {
    p.fill_rrect(r, 10, bg);
    let tw = p.text_width(label, size, yaor_ui::text::Weight::Regular);
    let th = yaor_ui::text::text_height(size);
    p.text(label, r.x + (r.w - tw) / 2, r.y + (r.h - th) / 2, size, yaor_ui::text::Weight::Regular, fg);
}
