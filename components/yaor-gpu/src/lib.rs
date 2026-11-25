//! yaor-gpu — chemin GPU du matériau « verre » (préparation v0.7 → v0.8).
//!
//! Trois shaders GLSL ES 1.00 pour le `GlesRenderer` de Smithay :
//!
//! * `blur_down` / `blur_up` : flou dual Kawase (réduction ÷2, agrandissement
//!   ×2). Définition de référence : `yaor_ui::blur` (CPU).
//! * `glass` : composition du verre (teinte adaptative, reflet, liseré
//!   spéculaire, grain, coins arrondis, sortie prémultipliée). Référence :
//!   `yaor_ui::glass::paint` (CPU).
//!
//! Le CPU reste l'ÉTALON : le banc de parité (`tests/parity.rs`) exécute ces
//! shaders pour de vrai (llvmpipe en CI, GPU sur machine réelle) et exige
//! qu'ils reproduisent le code CPU à quelques niveaux 8 bits près. Il reste
//! aussi le REPLI (pas de GL, QEMU sans accélération, pilote cassé) : le
//! bureau s'affiche toujours.
//!
//! Aucun crate existant ne dépend de celui-ci : le brancher est une décision
//! du compositor (voir docs/GL-PREPARATION.md).

pub mod headless;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::gles::{
    ffi, GlesError, GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName, UniformType,
};
use smithay::backend::renderer::{Bind, Color32F, Frame, Offscreen, Renderer};
use smithay::utils::{Buffer as BufferCoord, Physical, Rectangle, Transform};

use yaor_ui::glass::GlassParams;

/// Sources GLSL embarquées.
pub const BLUR_DOWN: &str = include_str!("../shaders/blur_down.frag");
pub const BLUR_UP: &str = include_str!("../shaders/blur_up.frag");
pub const GLASS: &str = include_str!("../shaders/glass.frag");

/// Format des textures intermédiaires : RGBA8 (ordre mémoire R,G,B,A).
pub const FORMAT: Fourcc = Fourcc::Abgr8888;

/// Programmes compilés pour UN renderer (un contexte GL).
pub struct Programs {
    down: GlesTexProgram,
    up: GlesTexProgram,
    glass: GlesTexProgram,
}

impl Programs {
    /// Compile les trois shaders. À appeler une fois, au démarrage du
    /// renderer ; échoue proprement (jamais de panique) si le pilote refuse
    /// un shader — l'appelant retombe alors sur le chemin CPU.
    pub fn compile(r: &mut GlesRenderer) -> Result<Programs, GlesError> {
        let blur_uniforms = [
            UniformName::new("u_texel", UniformType::_2f),
            UniformName::new("u_offset", UniformType::_1f),
        ];
        let down = r.compile_custom_texture_shader(BLUR_DOWN, &blur_uniforms)?;
        let up = r.compile_custom_texture_shader(BLUR_UP, &blur_uniforms)?;
        let glass = r.compile_custom_texture_shader(
            GLASS,
            &[
                UniformName::new("u_src_origin", UniformType::_2f),
                UniformName::new("u_src_extent", UniformType::_2f),
                UniformName::new("u_rect", UniformType::_2f),
                UniformName::new("u_radius", UniformType::_1f),
                UniformName::new("u_tint", UniformType::_4f),
                UniformName::new("u_border", UniformType::_4f),
                UniformName::new("u_saturation", UniformType::_1f),
                UniformName::new("u_highlight", UniformType::_1f),
                UniformName::new("u_grain", UniformType::_1f),
                UniformName::new("u_origin_px", UniformType::_2f),
            ],
        )?;
        Ok(Programs { down, up, glass })
    }
}

/// Force `CLAMP_TO_EDGE` + filtrage bilinéaire sur une texture. Le flou lit
/// des texels HORS de l'image (prises décalées au bord) : sans clamp, le
/// bord gauche s'infiltre de la couleur du bord droit (mode « répétition »).
/// On ne présume pas de l'état laissé par le renderer : on le pose.
pub fn clamp_to_edge(r: &mut GlesRenderer, tex: &GlesTexture) -> Result<(), GlesError> {
    let id = tex.tex_id();
    r.with_context(|gl| unsafe {
        gl.BindTexture(ffi::TEXTURE_2D, id);
        gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_WRAP_S, ffi::CLAMP_TO_EDGE as i32);
        gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_WRAP_T, ffi::CLAMP_TO_EDGE as i32);
        gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_MIN_FILTER, ffi::LINEAR as i32);
        gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_MAG_FILTER, ffi::LINEAR as i32);
        gl.BindTexture(ffi::TEXTURE_2D, 0);
    })
}

fn full(w: i32, h: i32) -> Rectangle<i32, Physical> {
    Rectangle::from_size((w, h).into())
}

/// Une passe plein cadre : dessine `src` (taille `sw`×`sh`) dans une
/// nouvelle texture `dw`×`dh` avec `program`.
fn pass(
    r: &mut GlesRenderer,
    program: &GlesTexProgram,
    src: &GlesTexture,
    (sw, sh): (i32, i32),
    (dw, dh): (i32, i32),
    uniforms: &[Uniform<'_>],
) -> Result<GlesTexture, GlesError> {
    let mut dst: GlesTexture = Offscreen::<GlesTexture>::create_buffer(r, FORMAT, (dw, dh).into())?;
    clamp_to_edge(r, &dst)?;
    {
        let mut target = r.bind(&mut dst)?;
        let mut frame = r.render(&mut target, (dw, dh).into(), Transform::Normal)?;
        frame.clear(Color32F::TRANSPARENT, &[full(dw, dh)])?;
        frame.render_texture_from_to(
            src,
            Rectangle::<f64, BufferCoord>::from_size((sw as f64, sh as f64).into()),
            full(dw, dh),
            &[full(dw, dh)],
            &[],
            Transform::Normal,
            1.0,
            Some(program),
            uniforms,
        )?;
        let _ = frame.finish()?;
    }
    Ok(dst)
}

/// Flou dual Kawase : `passes` réductions puis `passes` agrandissements,
/// retour à la taille d'origine. Mêmes tailles de niveaux que
/// `yaor_ui::blur::dual_kawase` (ceil(n/2)).
pub fn blur(
    r: &mut GlesRenderer,
    p: &Programs,
    src: &GlesTexture,
    size: (i32, i32),
    passes: u32,
    offset: f32,
) -> Result<GlesTexture, GlesError> {
    let mut sizes = vec![size];
    let mut chain: Vec<GlesTexture> = vec![src.clone()];
    for _ in 0..passes {
        let (sw, sh) = *sizes.last().unwrap();
        let (dw, dh) = (((sw + 1) / 2).max(1), ((sh + 1) / 2).max(1));
        let cur = chain.last().unwrap().clone();
        let t = pass(
            r,
            &p.down,
            &cur,
            (sw, sh),
            (dw, dh),
            &[
                Uniform::new("u_texel", (1.0 / sw as f32, 1.0 / sh as f32)),
                Uniform::new("u_offset", offset),
            ],
        )?;
        sizes.push((dw, dh));
        chain.push(t);
    }
    let mut cur = chain.pop().unwrap();
    for k in (0..passes as usize).rev() {
        let (sw, sh) = sizes[k + 1];
        let (dw, dh) = sizes[k];
        cur = pass(
            r,
            &p.up,
            &cur,
            (sw, sh),
            (dw, dh),
            &[
                Uniform::new("u_texel", (1.0 / sw as f32, 1.0 / sh as f32)),
                Uniform::new("u_offset", offset),
            ],
        )?;
    }
    Ok(cur)
}

/// Rectangle de verre dans une texture destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlassRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub radius: i32,
    /// Position écran du pixel (0,0) de la destination (aligne le fond).
    pub origin: (i32, i32),
}

/// Peint une surface de verre dans une nouvelle texture `dst_size`
/// (transparente hors du rectangle), sortie prémultipliée — l'équivalent GPU
/// de `yaor_ui::glass::paint(.., premul = true)`.
pub fn glass(
    r: &mut GlesRenderer,
    p: &Programs,
    backdrop: &GlesTexture,
    backdrop_size: (i32, i32),
    dst_size: (i32, i32),
    g: GlassRect,
    params: &GlassParams,
) -> Result<GlesTexture, GlesError> {
    let (bw, bh) = (backdrop_size.0 as f32, backdrop_size.1 as f32);
    let (cx, cy) = ((g.origin.0 + g.x) as f32, (g.origin.1 + g.y) as f32);
    let rgb = |c: u32| ((c >> 16 & 0xFF) as f32 / 255.0, (c >> 8 & 0xFF) as f32 / 255.0, (c & 0xFF) as f32 / 255.0);
    let (tr, tg, tb) = rgb(params.tint);
    let (br, bg, bb) = rgb(params.border);
    let ta = (params.tint >> 24 & 0xFF) as f32 / 255.0;
    let ba = (params.border >> 24 & 0xFF) as f32 / 255.0;

    let mut dst: GlesTexture =
        Offscreen::<GlesTexture>::create_buffer(r, FORMAT, dst_size.into())?;
    clamp_to_edge(r, &dst)?;
    {
        let mut target = r.bind(&mut dst)?;
        let mut frame = r.render(&mut target, dst_size.into(), Transform::Normal)?;
        frame.clear(Color32F::TRANSPARENT, &[full(dst_size.0, dst_size.1)])?;
        let dest = Rectangle::<i32, Physical>::new((g.x, g.y).into(), (g.w, g.h).into());
        frame.render_texture_from_to(
            backdrop,
            Rectangle::<f64, BufferCoord>::new(
                (cx as f64, cy as f64).into(),
                (g.w as f64, g.h as f64).into(),
            ),
            dest,
            // `damage` est RELATIF au rectangle de destination (pas au
            // cadre) : passer `dest` le décalait de deux fois (x, y) et
            // rognait le coin haut-gauche — attrapé par le banc de parité.
            &[Rectangle::<i32, Physical>::from_size(dest.size)],
            &[],
            Transform::Normal,
            1.0,
            Some(&p.glass),
            &[
                Uniform::new("u_src_origin", (cx / bw, cy / bh)),
                Uniform::new("u_src_extent", (g.w as f32 / bw, g.h as f32 / bh)),
                Uniform::new("u_rect", (g.w as f32, g.h as f32)),
                Uniform::new("u_radius", g.radius as f32),
                Uniform::new("u_tint", (tr, tg, tb, ta)),
                Uniform::new("u_border", (br, bg, bb, ba)),
                Uniform::new("u_saturation", params.saturation),
                Uniform::new("u_highlight", params.highlight),
                Uniform::new("u_grain", params.grain),
                Uniform::new("u_origin_px", ((g.origin.0 + g.x) as f32, (g.origin.1 + g.y) as f32)),
            ],
        )?;
        let _ = frame.finish()?;
    }
    Ok(dst)
}
