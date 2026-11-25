//! Renderer GLES sans écran (EGL « device ») pour les tests, le banc de
//! parité et les mesures. Choisit le périphérique logiciel (llvmpipe) s'il
//! existe, sinon le premier disponible ; renvoie `Err` — sans paniquer — si
//! aucun EGL n'est utilisable, pour que les tests puissent s'ignorer
//! explicitement.

use smithay::backend::egl::{EGLContext, EGLDevice, EGLDisplay};
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::{ExportMem, ImportMem};
use smithay::utils::{Buffer as BufferCoord, Rectangle};

use crate::{Programs, FORMAT};

/// Renderer headless + programmes compilés.
pub struct Headless {
    pub renderer: GlesRenderer,
    pub programs: Programs,
    /// Vrai si le périphérique EGL est logiciel (llvmpipe) : les mesures de
    /// temps ne sont alors PAS représentatives d'un GPU.
    pub software: bool,
}

impl Headless {
    pub fn new() -> Result<Headless, String> {
        let mut devices = EGLDevice::enumerate().map_err(|e| format!("énumération EGL : {e}"))?.collect::<Vec<_>>();
        if devices.is_empty() {
            return Err("aucun périphérique EGL".to_string());
        }
        // logiciel d'abord : déterministe, présent partout
        devices.sort_by_key(|d| !d.is_software());
        let device = devices.remove(0);
        let software = device.is_software();
        // SAFETY : le périphérique vient de l'énumération EGL ci-dessus.
        let display = unsafe { EGLDisplay::new(device) }.map_err(|e| format!("EGLDisplay : {e}"))?;
        let context = EGLContext::new(&display).map_err(|e| format!("EGLContext : {e}"))?;
        // SAFETY : le contexte vient d'être créé et n'est utilisé que par ce renderer.
        let mut renderer = unsafe { GlesRenderer::new(context) }.map_err(|e| format!("GlesRenderer : {e}"))?;
        let programs = Programs::compile(&mut renderer).map_err(|e| format!("shaders : {e}"))?;
        Ok(Headless { renderer, programs, software })
    }

    /// Téléverse des pixels RGBA (ordre mémoire R,G,B,A) en texture.
    pub fn upload(&mut self, rgba: &[u8], w: i32, h: i32) -> Result<GlesTexture, String> {
        let tex = self
            .renderer
            .import_memory(rgba, FORMAT, (w, h).into(), false)
            .map_err(|e| format!("import : {e}"))?;
        crate::clamp_to_edge(&mut self.renderer, &tex).map_err(|e| format!("clamp : {e}"))?;
        Ok(tex)
    }

    /// Relit une texture en RGBA (R,G,B,A).
    pub fn download(&mut self, tex: &GlesTexture, w: i32, h: i32) -> Result<Vec<u8>, String> {
        let region = Rectangle::<i32, BufferCoord>::from_size((w, h).into());
        let mapping = self
            .renderer
            .copy_texture(tex, region, FORMAT)
            .map_err(|e| format!("copy_texture : {e}"))?;
        let bytes = self
            .renderer
            .map_texture(&mapping)
            .map_err(|e| format!("map_texture : {e}"))?;
        Ok(bytes.to_vec())
    }
}

/// BGRA (Argb8888 CPU) → RGBA (texture GL).
pub fn bgra_to_rgba(src: &[u8]) -> Vec<u8> {
    let mut out = src.to_vec();
    for p in out.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    out
}

/// RGBA → BGRA.
pub fn rgba_to_bgra(src: &[u8]) -> Vec<u8> {
    bgra_to_rgba(src)
}
