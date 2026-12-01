//! Squelette des outils superposés YAOR (v0.7).
//!
//! Avant : chaque outil ouvrait une surface PLEIN ÉCRAN (8 Mo de mémoire
//! partagée à 1080p, autant de texture côté compositor) pour dessiner une
//! carte de 400×600 px et capter le clic « dehors ». Maintenant :
//!
//! * un **bouchon** plein écran, transparent, dont le tampon fait 1×1 pixel
//!   étiré à l'écran par `wp_viewporter` (sans cette extension : un tampon
//!   plein écran jamais écrit, donc jamais résident) — il ne sert qu'à capter
//!   le clic hors de la carte, et porte au besoin un voile (sa teinte) ;
//! * une **carte** : surface layer-shell placée au pixel près (ancrée en
//!   haut à gauche avec des marges), de la taille de la carte + une marge
//!   d'ombre ; ses clics ne couvrent que la carte (région d'entrée).
//!
//! Le bouchon est créé en premier, donc empilé SOUS la carte.

use smithay_client_toolkit::{
    compositor::{CompositorState, Region, SurfaceData},
    shell::{
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerSurface, LayerSurfaceData},
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm},
};
use wayland_client::{
    protocol::{wl_shm, wl_surface::WlSurface},
    Dispatch, QueueHandle,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::ZwlrLayerSurfaceV1;
use yaor_ui::Rect;

/// Marge d'ombre autour de la carte (px) : la surface déborde de la carte de
/// cette valeur, sa région d'entrée non.
pub const SHADOW_PAD: i32 = 48;

/// Surface d'une carte : le rectangle de la carte élargi de `SHADOW_PAD`,
/// borné à l'écran.
pub fn surface_for(card: Rect, screen: (i32, i32)) -> Rect {
    let x0 = (card.x - SHADOW_PAD).max(0);
    let y0 = (card.y - SHADOW_PAD).max(0);
    let x1 = (card.x + card.w + SHADOW_PAD).min(screen.0);
    let y1 = (card.y + card.h + SHADOW_PAD).min(screen.1);
    Rect { x: x0, y: y0, w: (x1 - x0).max(1), h: (y1 - y0).max(1) }
}

/// Octets B,G,R,A prémultipliés d'une couleur 0xAARRGGBB.
pub fn premul_bytes(argb: u32) -> [u8; 4] {
    let a = (argb >> 24) & 0xFF;
    let m = |c: u32| ((c * a + 127) / 255) as u8;
    [m(argb & 0xFF), m((argb >> 8) & 0xFF), m((argb >> 16) & 0xFF), a as u8]
}

/// Le bouchon + la carte d'un outil superposé.
pub struct Overlay {
    catcher: LayerSurface,
    /// Teinte ARGB (non prémultipliée) du bouchon : 0 = transparent ; sert au
    /// voile de la vue d'ensemble (étiré par wp_viewporter, 4 octets).
    tint: u32,
    viewport: Option<WpViewport>,
    catcher_pool: SlotPool,
    card: Option<LayerSurface>,
    card_pool: Option<SlotPool>,
    screen: (i32, i32),
    surf: Rect,
}

impl Overlay {
    /// Crée le bouchon (calque Overlay, tous bords). `viewporter` est lié par
    /// l'appelant (`globals.bind`) : `None` si le compositor ne l'offre pas.
    pub fn new<D>(
        qh: &QueueHandle<D>,
        compositor: &CompositorState,
        layer_shell: &LayerShell,
        shm: &Shm,
        viewporter: Option<&WpViewporter>,
        namespace: &str,
        tint: u32,
    ) -> Overlay
    where
        D: Dispatch<WlSurface, SurfaceData>
            + Dispatch<ZwlrLayerSurfaceV1, LayerSurfaceData>
            + Dispatch<WpViewport, ()>
            + 'static,
    {
        let surface = compositor.create_surface(qh);
        let viewport = viewporter.map(|v| v.get_viewport(&surface, qh, ()));
        let catcher = layer_shell.create_layer_surface(qh, surface, Layer::Overlay, Some(namespace), None);
        catcher.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        catcher.set_exclusive_zone(-1);
        catcher.set_keyboard_interactivity(KeyboardInteractivity::None);
        catcher.commit();
        Overlay {
            catcher,
            tint,
            viewport,
            catcher_pool: SlotPool::new(4096, shm).expect("pool du bouchon"),
            card: None,
            card_pool: None,
            screen: (0, 0),
            surf: Rect { x: 0, y: 0, w: 0, h: 0 },
        }
    }

    pub fn is_catcher(&self, s: &WlSurface) -> bool {
        self.catcher.wl_surface() == s
    }

    pub fn is_card(&self, s: &WlSurface) -> bool {
        self.card.as_ref().is_some_and(|c| c.wl_surface() == s)
    }

    pub fn card_surface(&self) -> Option<&WlSurface> {
        self.card.as_ref().map(|c| c.wl_surface())
    }

    /// Taille de l'écran (connue après la configuration du bouchon).
    pub fn screen(&self) -> (i32, i32) {
        self.screen
    }

    /// Rectangle écran de la surface-carte (marge d'ombre comprise).
    pub fn surf(&self) -> Rect {
        self.surf
    }

    /// Le bouchon est configuré : on lui donne son tampon invisible. Renvoie
    /// `true` à la PREMIÈRE configuration (c'est là qu'on ouvre la carte).
    pub fn on_catcher_configure(&mut self, size: (i32, i32), shm: &Shm) -> bool {
        let first = self.screen == (0, 0);
        self.screen = size;
        let surface = self.catcher.wl_surface().clone();
        match &self.viewport {
            Some(v) => {
                // 1×1 pixel (transparent ou voilé), étiré à l'écran par le compositor.
                v.set_destination(size.0, size.1);
                let (buf, canvas) = self
                    .catcher_pool
                    .create_buffer(1, 1, 4, wl_shm::Format::Argb8888)
                    .expect("tampon du bouchon");
                canvas[..4].copy_from_slice(&premul_bytes(self.tint));
                buf.attach_to(&surface).expect("attach du bouchon");
                surface.damage_buffer(0, 0, 1, 1);
            }
            None => {
                // Sans wp_viewporter : tampon plein écran… jamais écrit (donc
                // jamais résident chez nous ; le compositor le lit comme des
                // zéros). Pas de voile dans ce repli.
                if let Ok(mut pool) = SlotPool::new((size.0 * size.1 * 4) as usize, shm) {
                    if let Ok((buf, _)) = pool.create_buffer(size.0, size.1, size.0 * 4, wl_shm::Format::Argb8888) {
                        let _ = buf.attach_to(&surface);
                        surface.damage_buffer(0, 0, size.0, size.1);
                        self.catcher_pool = pool;
                    }
                }
            }
        }
        self.catcher.commit();
        first
    }

    /// Ouvre la carte : surface `surf` (coordonnées écran), clavier exclusif.
    pub fn open_card<D>(
        &mut self,
        qh: &QueueHandle<D>,
        compositor: &CompositorState,
        layer_shell: &LayerShell,
        shm: &Shm,
        surf: Rect,
        namespace: &str,
    ) where
        D: Dispatch<WlSurface, SurfaceData> + Dispatch<ZwlrLayerSurfaceV1, LayerSurfaceData> + 'static,
    {
        self.surf = surf;
        let surface = compositor.create_surface(qh);
        let card = layer_shell.create_layer_surface(qh, surface, Layer::Overlay, Some(namespace), None);
        // placement au pixel : ancrée en haut à gauche, marges = position
        card.set_anchor(Anchor::TOP | Anchor::LEFT);
        card.set_margin(surf.y, 0, 0, surf.x);
        card.set_size(surf.w as u32, surf.h as u32);
        card.set_exclusive_zone(-1);
        card.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        card.commit();
        self.card_pool = SlotPool::new((surf.w * surf.h * 4) as usize, shm).ok();
        self.card = Some(card);
    }

    /// Les clics ne touchent que `rects` (coordonnées locales à la surface) :
    /// la marge d'ombre laisse passer le clic jusqu'au bouchon.
    pub fn set_input_rects(&self, compositor: &CompositorState, rects: &[Rect]) {
        let Some(card) = &self.card else { return };
        if let Ok(region) = Region::new(compositor) {
            for r in rects {
                region.add(r.x, r.y, r.w, r.h);
            }
            card.wl_surface().set_input_region(Some(region.wl_region()));
        }
    }

    /// Dessine la carte : `f(canvas, largeur, hauteur)` reçoit un tampon
    /// premultiplié REMIS À ZÉRO de la taille de la surface.
    pub fn draw_card(&mut self, f: impl FnOnce(&mut [u8], i32, i32)) {
        let (Some(card), Some(pool)) = (&self.card, self.card_pool.as_mut()) else { return };
        let (w, h) = (self.surf.w, self.surf.h);
        let Ok((buffer, canvas)) = pool.create_buffer(w, h, w * 4, wl_shm::Format::Argb8888) else { return };
        canvas.fill(0);
        f(canvas, w, h);
        card.wl_surface().damage_buffer(0, 0, w, h);
        let _ = buffer.attach_to(card.wl_surface());
        card.commit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_surface_deborde_de_la_carte_et_reste_a_l_ecran() {
        let card = Rect { x: 1500, y: 40, w: 392, h: 560 };
        let s = surface_for(card, (1920, 1080));
        assert_eq!((s.x, s.y), (1500 - SHADOW_PAD, 0), "borné en haut");
        assert_eq!(s.x + s.w, 1920, "borné à droite");
        assert!(s.y + s.h <= 1080);
        let milieu = surface_for(Rect { x: 500, y: 300, w: 640, h: 400 }, (1920, 1080));
        assert_eq!((milieu.w, milieu.h), (640 + 2 * SHADOW_PAD, 400 + 2 * SHADOW_PAD));
        let z = surface_for(Rect { x: 5000, y: 5000, w: 10, h: 10 }, (1920, 1080));
        assert!(z.w >= 1 && z.h >= 1, "jamais de taille nulle");
    }

    #[test]
    fn teinte_premultipliee() {
        assert_eq!(premul_bytes(0), [0, 0, 0, 0]);
        assert_eq!(premul_bytes(0x99000000), [0, 0, 0, 0x99]);
        assert_eq!(premul_bytes(0xFFFF7A1A), [0x1A, 0x7A, 0xFF, 0xFF]);
        assert_eq!(premul_bytes(0x80FFFFFF), [0x80, 0x80, 0x80, 0x80]);
    }
}
