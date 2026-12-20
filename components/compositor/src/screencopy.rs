//! wlr-screencopy-unstable-v1 : capture d'une sortie (ou d'une région) dans
//! un tampon wl_shm — `grim`, enregistreurs d'écran, et le portail
//! xdg-desktop-portal-wlr (partage d'écran, ScreenCast/Screenshot).
//!
//! La capture expose TOUT ce qui est à l'écran : le global n'est visible que
//! des binaires de la liste blanche (`capture_allowed`, extensible par
//! `YAOR_CAPTURE_ALLOW`), jamais d'un client quelconque.
//!
//! Ce module porte le protocole ; la lecture des pixels (rendu hors écran
//! GLES + copie) est dans `session::process_screencopy`, appelée par la
//! boucle principale. Tampons shm uniquement (pas de dmabuf), sortie entière
//! ou région, curseur optionnel.

use std::sync::Mutex;

use smithay::{
    output::Output,
    reexports::wayland_protocols_wlr::screencopy::v1::server::{
        zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
        zwlr_screencopy_manager_v1::{self, ZwlrScreencopyManagerV1},
    },
    reexports::wayland_server::{
        backend::GlobalId,
        protocol::{wl_buffer::WlBuffer, wl_shm},
        Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
    },
    utils::{Physical, Rectangle},
    wayland::shm,
};

use crate::state::Yaor;

const VERSION: u32 = 3;

/// Clients autorisés à capturer l'écran (nom du binaire).
pub fn capture_allowed(exe: &str, extra: &str) -> bool {
    const BUILTIN: [&str; 6] =
        ["grim", "xdg-desktop-portal-wlr", "wf-recorder", "wayvnc", "wl-screenrec", "kooha"];
    let exe = exe.trim();
    if exe.is_empty() || exe.contains('/') {
        return false;
    }
    BUILTIN.contains(&exe)
        || exe.starts_with("yaor-")
        || extra.split(',').map(str::trim).any(|e| !e.is_empty() && e == exe)
}

pub struct GlobalData {
    dh: DisplayHandle,
}

pub struct ScreencopyState {
    #[allow(dead_code)]
    global: GlobalId,
    /// Copies demandées, traitées par la boucle principale au prochain tour.
    pub pending: Vec<Pending>,
}

pub struct Pending {
    pub frame: ZwlrScreencopyFrameV1,
    pub buffer: WlBuffer,
    pub output: Output,
    /// Région en pixels physiques de la sortie.
    pub region: Rectangle<i32, Physical>,
    pub overlay_cursor: bool,
}

pub struct FrameData {
    output: Output,
    region: Rectangle<i32, Physical>,
    overlay_cursor: bool,
    /// `copy` déjà demandé (une seule fois par frame).
    copied: Mutex<bool>,
}

impl ScreencopyState {
    pub fn new(dh: &DisplayHandle) -> Self {
        let global =
            dh.create_global::<Yaor, ZwlrScreencopyManagerV1, _>(VERSION, GlobalData { dh: dh.clone() });
        ScreencopyState { global, pending: Vec::new() }
    }
}

/// Taille physique (pixels du mode, rotation comprise) d'une sortie.
pub fn output_pixel_size(output: &Output) -> Option<(i32, i32)> {
    let m = output.current_mode()?;
    let s = output.current_transform().transform_size(m.size);
    Some((s.w, s.h))
}

/// Rectangle logique (relatif à la sortie) → pixels, borné à la sortie.
pub fn clamp_region(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    scale: f64,
    bounds: (i32, i32),
) -> Option<Rectangle<i32, Physical>> {
    if w <= 0 || h <= 0 {
        return None;
    }
    let px = |v: i32| (v as f64 * scale).round() as i32;
    let (x0, y0) = (px(x).max(0), px(y).max(0));
    let (x1, y1) = ((px(x) + px(w)).min(bounds.0), (px(y) + px(h)).min(bounds.1));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some(Rectangle::new((x0, y0).into(), (x1 - x0, y1 - y0).into()))
}

/// Une ligne RGBA (lecture GLES) → BGRX (wl_shm Xrgb8888, petit-boutiste).
pub fn rgba_to_bgrx_row(src: &[u8], dst: &mut [u8]) {
    for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        d[0] = s[2];
        d[1] = s[1];
        d[2] = s[0];
        d[3] = 0xFF;
    }
}

/// Indice de la ligne source pour la ligne destination `y` (lecture GLES
/// éventuellement à l'envers).
pub fn source_row(y: usize, h: usize, flipped: bool) -> usize {
    if flipped { h - 1 - y } else { y }
}

impl GlobalDispatch<ZwlrScreencopyManagerV1, GlobalData, Yaor> for Yaor {
    fn bind(
        _state: &mut Self,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<ZwlrScreencopyManagerV1>,
        _data: &GlobalData,
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }

    fn can_view(client: Client, data: &GlobalData) -> bool {
        let extra = std::env::var("YAOR_CAPTURE_ALLOW").unwrap_or_default();
        match crate::protocols::client_exe(&client, &data.dh) {
            Some(exe) => {
                let ok = capture_allowed(&exe, &extra);
                if !ok {
                    tracing::debug!("screencopy refusé à « {exe} » (hors liste blanche)");
                }
                ok
            }
            None => false,
        }
    }
}

impl Dispatch<ZwlrScreencopyManagerV1, (), Yaor> for Yaor {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &ZwlrScreencopyManagerV1,
        request: zwlr_screencopy_manager_v1::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        let (frame, overlay_cursor, wl_output, region) = match request {
            zwlr_screencopy_manager_v1::Request::CaptureOutput { frame, overlay_cursor, output } => {
                (frame, overlay_cursor != 0, output, None)
            }
            zwlr_screencopy_manager_v1::Request::CaptureOutputRegion { frame, overlay_cursor, output, x, y, width, height } => {
                (frame, overlay_cursor != 0, output, Some((x, y, width, height)))
            }
            _ => return,
        };
        let Some(output) = Output::from_resource(&wl_output) else {
            let f = data_init.init(frame, dead_frame());
            f.failed();
            return;
        };
        let Some(bounds) = output_pixel_size(&output) else {
            let f = data_init.init(frame, dead_frame());
            f.failed();
            return;
        };
        let scale = output.current_scale().fractional_scale();
        let rect = match region {
            None => Some(Rectangle::new((0, 0).into(), bounds.into())),
            Some((x, y, w, h)) => clamp_region(x, y, w, h, scale, bounds),
        };
        let Some(rect) = rect else {
            let f = data_init.init(frame, dead_frame());
            f.failed();
            return;
        };
        let f = data_init.init(
            frame,
            FrameData { output, region: rect, overlay_cursor, copied: Mutex::new(false) },
        );
        let (w, h) = (rect.size.w as u32, rect.size.h as u32);
        f.buffer(wl_shm::Format::Xrgb8888, w, h, w * 4);
        if f.version() >= 3 {
            f.buffer_done();
        }
    }
}

/// Frame invalide (sortie disparue…) : déjà signalée `failed`, ignore la suite.
fn dead_frame() -> FrameData {
    // Sortie factice jamais utilisée : `copied` à true neutralise `copy`.
    FrameData {
        output: Output::new(
            "yaor-dead".into(),
            smithay::output::PhysicalProperties {
                size: (0, 0).into(),
                subpixel: smithay::output::Subpixel::Unknown,
                make: String::new(),
                model: String::new(),
            },
        ),
        region: Rectangle::default(),
        overlay_cursor: false,
        copied: Mutex::new(true),
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, FrameData, Yaor> for Yaor {
    fn request(
        state: &mut Self,
        _client: &Client,
        frame: &ZwlrScreencopyFrameV1,
        request: zwlr_screencopy_frame_v1::Request,
        data: &FrameData,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        let buffer = match request {
            zwlr_screencopy_frame_v1::Request::Copy { buffer }
            | zwlr_screencopy_frame_v1::Request::CopyWithDamage { buffer } => buffer,
            _ => return,
        };
        {
            let mut done = data.copied.lock().unwrap();
            if *done {
                // frame neutralisée (échec déjà envoyé) ou second copy
                if data.region.size.w > 0 {
                    frame.post_error(zwlr_screencopy_frame_v1::Error::AlreadyUsed, "copy déjà demandé");
                }
                return;
            }
            *done = true;
        }
        let want = (data.region.size.w, data.region.size.h);
        let ok = shm::with_buffer_contents(&buffer, |_, _, m| {
            m.width == want.0 && m.height == want.1 && m.stride >= want.0 * 4 && m.format == wl_shm::Format::Xrgb8888
        })
        .unwrap_or(false);
        if !ok {
            frame.post_error(
                zwlr_screencopy_frame_v1::Error::InvalidBuffer,
                "tampon wl_shm Xrgb8888 de la taille annoncée requis",
            );
            return;
        }
        state.screencopy.pending.push(Pending {
            frame: frame.clone(),
            buffer,
            output: data.output.clone(),
            region: data.region,
            overlay_cursor: data.overlay_cursor,
        });
        crate::session::redraw_all(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liste_blanche_de_capture() {
        assert!(capture_allowed("grim", ""));
        assert!(capture_allowed("xdg-desktop-portal-wlr", ""));
        assert!(capture_allowed("yaor-capture", ""), "outils du bureau");
        assert!(!capture_allowed("firefox", ""));
        assert!(!capture_allowed("/usr/bin/grim", ""));
        assert!(!capture_allowed("", ""));
        assert!(capture_allowed("obs", "obs, autre"));
    }

    #[test]
    fn conversion_des_pixels_et_retournement() {
        let mut dst = [0u8; 8];
        rgba_to_bgrx_row(&[10, 20, 30, 0, 1, 2, 3, 9], &mut dst);
        assert_eq!(dst, [30, 20, 10, 255, 3, 2, 1, 255]);
        assert_eq!((source_row(0, 4, false), source_row(0, 4, true), source_row(3, 4, true)), (0, 3, 0));
    }

    #[test]
    fn region_bornee_et_mise_a_l_echelle() {
        let r = clamp_region(10, 20, 100, 50, 1.0, (1920, 1080)).unwrap();
        assert_eq!((r.loc.x, r.loc.y, r.size.w, r.size.h), (10, 20, 100, 50));
        let r = clamp_region(10, 20, 100, 50, 2.0, (1920, 1080)).unwrap();
        assert_eq!((r.loc.x, r.loc.y, r.size.w, r.size.h), (20, 40, 200, 100));
        let r = clamp_region(-50, -50, 100, 100, 1.0, (1920, 1080)).unwrap();
        assert_eq!((r.loc.x, r.size.w), (0, 50), "rognée à gauche");
        let r = clamp_region(1900, 1000, 100, 100, 1.0, (1920, 1080)).unwrap();
        assert_eq!((r.size.w, r.size.h), (20, 80), "rognée à droite/bas");
        assert!(clamp_region(0, 0, 0, 10, 1.0, (10, 10)).is_none());
        assert!(clamp_region(2000, 0, 10, 10, 1.0, (1920, 1080)).is_none(), "hors écran");
    }
}
