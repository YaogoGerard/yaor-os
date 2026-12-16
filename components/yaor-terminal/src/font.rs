//! Police monospace du terminal : JetBrains Mono (TTF variable de
//! l'image live — `/usr/share/fonts/jetbrains-mono/JetBrainsMonoVariable.ttf`,
//! police prescrite par les planches tiling), rasterisée hors-ligne par
//! `ab_glyph` (crate déjà vendue dans l'arbre cargo — arbitrage porteur
//! 16/12/2026).
//!
//! Un glyphe = une bitmap ARGB **prémultipliée** (ordre BGRA — celui du
//! `wl_shm` Argb8888 et de [`yaor_ui::Painter::image`]), cachée par
//! (caractère, couleur) : la saisie d'un shell ne redessine jamais deux
//! fois le même glyphe de la même couleur.
//!
//! Graisse : MASQUÉE au palier 1 (pas de synthèse — la graisse SGR 1 est
//! avalée par la machine VT ; règle YAOR, jamais simulée).

use std::collections::HashMap;
use std::rc::Rc;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};

/// Un glyphe rasterisé : bitmap premultipliée (BGRA) + décalage depuis
/// l'origine de la cellule (dx depuis le bord gauche, dy depuis le haut
/// de la cellule — la baseline y est `baseline`).
#[derive(Debug, Clone)]
pub struct GlyphBitmap {
    pub w: u32,
    pub h: u32,
    pub dx: i32,
    pub dy: i32,
    /// BGRA prémultiplié, `w * h * 4` octets.
    pub bgra: Vec<u8>,
}

/// La police monospace du terminal : métriques de cellule + cache de
/// glyphes.
pub struct MonoFont {
    face: FontVec,
    size: f32,
    /// Avance (largeur de cellule) — identique pour tout glyphe
    /// (monospace), mesurée sur « m ».
    pub cell_w: i32,
    pub cell_h: i32,
    /// Ordonnée de la baseline dans la cellule.
    pub baseline: i32,
    /// Cache par (caractère, couleur) — `Rc` : le glyphe rendu est
    /// partagé sans clonage de bitmap (un seul emprunt par frame).
    cache: HashMap<(char, u32), Rc<GlyphBitmap>>,
}

impl MonoFont {
    /// Charge la police (TTF) à la taille `size` (px). `None` si le
    /// fichier est absent ou illisible — l'appelant replie sur la
    /// police bitmap yaor-ui (jamais de panique).
    pub fn load(path: &str, size: f32) -> Option<MonoFont> {
        let data = std::fs::read(path).ok()?;
        let mut face = FontVec::try_from_vec(data).ok()?;
        // Police VARIABLE : peso 400 (regular) — la graisse reste masquée.
        #[allow(deprecated)]
        let _ = ab_glyph::VariableFont::set_variation(&mut face, b"wght", 400.0);
        let scaled = face.as_scaled(size);
        let m_glyph = face.glyph_id('m');
        let cell_w = scaled.h_advance(m_glyph).ceil().max(1.0) as i32;
        let ascent = scaled.ascent();
        let descent = scaled.descent(); // négatif
        let content = (ascent - descent).ceil() as i32;
        // Cellule = contenu + 4 px d'air (respiration lisble).
        let cell_h = content + 4;
        let baseline = (cell_h - content) / 2 + ascent.ceil() as i32;
        Some(MonoFont {
            face,
            size,
            cell_w,
            cell_h,
            baseline,
            cache: HashMap::new(),
        })
    }

    /// Glyphe (cache par (caractère, couleur)) — `None` si absent de la
    /// police (avancé sans rien dessiner, comme la police embarquée).
    /// Retourne un `Rc` partagé : la peinture n'emprunte jamais le
    /// cache (un glyphe cloné par cellule ferait allouer par frame).
    pub fn glyph(&mut self, c: char, color: u32) -> Option<Rc<GlyphBitmap>> {
        if c == ' ' {
            return None;
        }
        if let Some(g) = self.cache.get(&(c, color)) {
            return Some(g.clone());
        }
        let gid = self.face.glyph_id(c);
        if gid == ab_glyph::GlyphId(0) {
            return None;
        }
        let scale = PxScale::from(self.size);
        // Position (0,0) = baseline : les coordonnées du gabarit sont
        // raménées dans la cellule plus bas (dx, dy).
        let glyph = gid.with_scale(scale);
        let outline = self.face.outline_glyph(glyph)?;
        let bounds = outline.px_bounds();
        let w = bounds.width().ceil().max(1.0) as u32;
        let h = bounds.height().ceil().max(1.0) as u32;
        // Couleur ARGB → composantes (r, g, b) pour la prémultiplication.
        let r = (color >> 16) & 0xFF;
        let g = (color >> 8) & 0xFF;
        let b = color & 0xFF;
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        outline.draw(|x, y, cov| {
            if x >= w || y >= h {
                return;
            }
            let a = (cov.clamp(0.0, 1.0) * 255.0).round() as u32;
            let i = ((y * w + x) * 4) as usize;
            // Prémultiplié, ordre BGRA (wl_shm Argb8888).
            bgra[i] = (b * a / 255) as u8;
            bgra[i + 1] = (g * a / 255) as u8;
            bgra[i + 2] = (r * a / 255) as u8;
            bgra[i + 3] = a as u8;
        });
        // Décalage : le gabarit (px_bounds) est en coordonnées « y vers
        // le haut, baseline = 0 » — on ramène dans la cellule.
        let dx = bounds.min.x.floor() as i32;
        let dy = self.baseline - bounds.max.y.ceil() as i32;
        let bmp = Rc::new(GlyphBitmap { w, h, dx, dy, bgra });
        // Borne simple (revue 16/12/2026 M4) : une sortie 256 couleurs
        // dense peut produire des dizaines de milliers d'entrées — on
        // vide au-delà (pas de LRU : honnête et suffisant).
        if self.cache.len() >= 4096 {
            self.cache.clear();
        }
        self.cache.insert((c, color), bmp.clone());
        Some(bmp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chemin de la police : variable d'environnement (QA/preview),
    /// sinon l'image live, sinon le rootfs de build (tests hors chroot).
    fn font_path() -> Option<String> {
        if let Ok(p) = std::env::var("YAOR_TERMINAL_FONT") {
            return Some(p);
        }
        for p in [
            "/usr/share/fonts/jetbrains-mono/JetBrainsMonoVariable.ttf",
            "build/rootfs/usr/share/fonts/jetbrains-mono/JetBrainsMonoVariable.ttf",
            "../build/rootfs/usr/share/fonts/jetbrains-mono/JetBrainsMonoVariable.ttf",
        ] {
            if std::path::Path::new(p).exists() {
                return Some(p.to_string());
            }
        }
        None
    }

    #[test]
    fn metrics_cellule_monospace() {
        let Some(path) = font_path() else {
            eprintln!("police absente — test de métriques sauté");
            return;
        };
        let f = MonoFont::load(&path, 14.0).expect("police lisible");
        assert!(
            f.cell_w >= 6 && f.cell_w <= 16,
            "largeur de cellule plausible : {}",
            f.cell_w
        );
        assert!(
            f.cell_h >= 14 && f.cell_h <= 28,
            "hauteur plausible : {}",
            f.cell_h
        );
        assert!(
            f.baseline > 0 && f.baseline < f.cell_h,
            "baseline dans la cellule"
        );
    }

    #[test]
    fn glyphe_rasterise_et_cache() {
        let Some(path) = font_path() else {
            eprintln!("police absente — test de rasterisation sauté");
            return;
        };
        let mut f = MonoFont::load(&path, 14.0).unwrap();
        let g = f.glyph('A', 0xFF_E8E4DA).expect("glyphe A");
        assert!(g.w > 0 && g.h > 0);
        assert_eq!(g.bgra.len(), (g.w * g.h * 4) as usize);
        // Au moins un pixel allumé (le « A » remplit sa boîte).
        assert!(g.bgra.iter().any(|&a| a > 0), "encre présente");
        // Cache : le même (caractère, couleur) revient (Rc partagé).
        let g1 = f.glyph('A', 0xFF_E8E4DA).unwrap();
        let g2 = f.glyph('A', 0xFF_E8E4DA).unwrap();
        assert_eq!(
            Rc::as_ptr(&g1),
            Rc::as_ptr(&g2),
            "cache par (caractère, couleur)"
        );
        // Une autre couleur : autre entrée.
        assert!(f.glyph('A', 0xFF_FF0000).is_some());
        // L'espace : jamais rasterisé.
        assert!(f.glyph(' ', 0xFF_E8E4DA).is_none());
    }
}
