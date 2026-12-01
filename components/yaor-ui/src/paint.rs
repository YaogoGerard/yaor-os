//! `Painter` — la couture entre les widgets du bureau et le moteur de rendu.
//!
//! Les composants de l'identité v0.7 (notifications, centre de contrôle,
//! lanceur, sélecteur de fenêtres, Réglages…) ne dessinent PAS directement
//! dans un tampon : ils émettent des ordres (rectangle arrondi, verre,
//! ombre, texte, icône, tuile, image) vers un `Painter`. Aujourd'hui,
//! `CpuPainter` les rastérise (c'est l'ÉTALON et le REPLI) ; demain un
//! `GlPainter` pourra les convertir en commandes GPU SANS toucher aux widgets.
//!
//! `Recorder` capture les ordres sous forme de liste (`Cmd`) : on teste ainsi
//! ce qu'un widget émet sans rien rastériser, et la même liste est le format
//! naturel d'envoi vers un backend GPU. `Recorder::replay` rejoue sur
//! n'importe quel `Painter` (preuve d'équivalence enregistré ↔ direct).
//!
//! Mode prémultiplié : une surface layer-shell transparente exige une
//! composition « source-over » exacte (alpha de sortie correct, coins
//! arrondis et ombres translucides). `CpuPainter::new_premul` la fournit pour
//! les formes ; texte, icônes, tuiles et images supposent un fond déjà opaque
//! (l'intérieur d'une carte) — limite documentée, vraie pour tous les widgets.

use crate::glass::{GlassKit, Rect};
use crate::icons::{self, AppStyle, Icon};
use crate::raster::{blend, rrect_cov};
use crate::text::{self, Weight};

/// Ordres de dessin. Coordonnées en pixels de la surface, couleurs 0xAARRGGBB
/// (l'alpha de la couleur module la couverture).
pub trait Painter {
    /// Taille de la surface (largeur, hauteur).
    fn size(&self) -> (i32, i32);
    fn fill_rect(&mut self, r: Rect, color: u32);
    fn fill_rrect(&mut self, r: Rect, radius: i32, color: u32);
    /// Contour intérieur de `width` px.
    fn stroke_rrect(&mut self, r: Rect, radius: i32, width: i32, color: u32);
    fn fill_circle(&mut self, cx: i32, cy: i32, radius: i32, color: u32);
    /// Surface de verre ; sans kit (thème plat) : aplat `fallback`.
    fn glass(&mut self, r: Rect, radius: i32, fallback: u32);
    /// Ombre douce derrière un rectangle arrondi : `blur` px de dégradé,
    /// décalée de `offset_y` px vers le bas. À dessiner AVANT la carte.
    fn shadow(&mut self, r: Rect, radius: i32, blur: i32, offset_y: i32, color: u32);
    fn text(&mut self, s: &str, x: i32, y: i32, size: u32, weight: Weight, color: u32);
    fn text_width(&self, s: &str, size: u32, weight: Weight) -> i32;
    fn icon(&mut self, icon: Icon, x: i32, y: i32, size: i32, color: u32);
    fn tile(&mut self, x: i32, y: i32, size: i32, style: AppStyle, glyph: u32);
    /// Image Argb8888 non prémultipliée `w`×`h` (logo…).
    fn image(&mut self, x: i32, y: i32, w: i32, h: i32, bgra: &[u8]);
}

/// Tronque `s` avec « … » pour tenir dans `max_w` pixels.
pub fn fit_text(p: &dyn Painter, s: &str, max_w: i32, size: u32, weight: Weight) -> String {
    if p.text_width(s, size, weight) <= max_w {
        return s.to_string();
    }
    let mut chars: Vec<char> = s.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let cand: String = chars.iter().collect::<String>() + "…";
        if p.text_width(&cand, size, weight) <= max_w {
            return cand;
        }
    }
    String::from("…")
}

/// Découpe `s` en lignes d'au plus `max_w` pixels (au plus `max_lines`).
/// Coupe aux espaces, casse les mots plus larges qu'une ligne, et termine la
/// dernière ligne par « … » si du texte reste. Les `\n` forcent un saut.
pub fn wrap_text(p: &dyn Painter, s: &str, max_w: i32, size: u32, weight: Weight, max_lines: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut truncated = false;
    'outer: for para in s.split('\n') {
        let mut cur = String::new();
        for word in para.split_whitespace() {
            let mut word = word.to_string();
            loop {
                let cand = if cur.is_empty() { word.clone() } else { format!("{cur} {word}") };
                if p.text_width(&cand, size, weight) <= max_w {
                    cur = cand;
                    break;
                }
                if !cur.is_empty() {
                    lines.push(std::mem::take(&mut cur));
                    if lines.len() >= max_lines {
                        truncated = true;
                        break 'outer;
                    }
                    continue;
                }
                // mot seul plus large qu'une ligne : on le casse
                let mut cut = String::new();
                let mut rest = String::new();
                for (i, c) in word.chars().enumerate() {
                    let t = format!("{cut}{c}");
                    if p.text_width(&t, size, weight) > max_w && !cut.is_empty() {
                        rest = word.chars().skip(i).collect();
                        break;
                    }
                    cut = t;
                }
                lines.push(cut);
                if lines.len() >= max_lines {
                    truncated = !rest.is_empty();
                    break 'outer;
                }
                if rest.is_empty() {
                    break;
                }
                word = rest;
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
        if lines.len() >= max_lines {
            // reste-t-il des paragraphes ?
            truncated = truncated || s.split('\n').count() > 1 && lines.len() > max_lines;
            break;
        }
    }
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        truncated = true;
    }
    if truncated {
        if let Some(last) = lines.last_mut() {
            let mut t = last.clone();
            t.push('…');
            *last = fit_text(p, &t, max_w, size, weight);
            if !last.ends_with('…') {
                *last = fit_text(p, &format!("{last}…"), max_w, size, weight);
            }
        }
    }
    lines
}

/// Profondeur signée à l'intérieur d'un rectangle arrondi (>0 dedans).
fn depth_in(px: f32, py: f32, r: &Rect, radius: f32) -> f32 {
    let (cx, cy) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0);
    let (hx, hy) = (r.w as f32 / 2.0 - radius, r.h as f32 / 2.0 - radius);
    let (qx, qy) = ((px - cx).abs() - hx, (py - cy).abs() - hy);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    -(outside + qx.max(qy).min(0.0) - radius)
}

// --- rastérisation CPU ---------------------------------------------------------

/// Rastériseur logiciel : l'étalon et le repli.
pub struct CpuPainter<'a> {
    canvas: &'a mut [u8],
    w: i32,
    h: i32,
    premul: bool,
    kit: Option<&'a GlassKit>,
    origin: (i32, i32),
}

impl<'a> CpuPainter<'a> {
    /// Surface OPAQUE (fenêtre d'application) : mélange classique.
    pub fn new(canvas: &'a mut [u8], w: i32, h: i32) -> Self {
        CpuPainter { canvas, w, h, premul: false, kit: None, origin: (0, 0) }
    }

    /// Surface TRANSPARENTE prémultipliée (layer-shell : notifications,
    /// lanceur, centre) : composition source-over exacte.
    pub fn new_premul(canvas: &'a mut [u8], w: i32, h: i32) -> Self {
        CpuPainter { canvas, w, h, premul: true, kit: None, origin: (0, 0) }
    }

    /// Active le verre : `origin` = position écran du pixel (0,0).
    pub fn with_glass(mut self, kit: Option<&'a GlassKit>, origin: (i32, i32)) -> Self {
        self.kit = kit;
        self.origin = origin;
        self
    }

    /// Compose `color` (alpha inclus) avec la couverture `cov` au pixel (x, y).
    fn over(&mut self, x: i32, y: i32, color: u32, cov: f64) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let a = cov.clamp(0.0, 1.0) * ((color >> 24) & 0xFF) as f64 / 255.0;
        if a <= 0.0 {
            return;
        }
        let i = ((y * self.w + x) * 4) as usize;
        if i + 3 >= self.canvas.len() {
            return;
        }
        if self.premul {
            let inv = 1.0 - a;
            for k in 0..3 {
                let fg = ((color >> (8 * k)) & 0xFF) as f64 * a;
                self.canvas[i + k] = (fg + self.canvas[i + k] as f64 * inv).round().min(255.0) as u8;
            }
            let da = self.canvas[i + 3] as f64 / 255.0;
            self.canvas[i + 3] = ((a + da * inv) * 255.0).round().min(255.0) as u8;
        } else {
            blend(self.canvas, self.w, self.h, x, y, color | 0xFF00_0000, a);
        }
    }

    fn rrect_pass(&mut self, r: Rect, radius: i32, color: u32, inner: Option<(Rect, i32)>) {
        let rad = radius.max(0).min(r.w.min(r.h) / 2) as f64;
        for y in r.y.max(0)..(r.y + r.h).min(self.h) {
            for x in r.x.max(0)..(r.x + r.w).min(self.w) {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let mut cov = rrect_cov(px, py, r.x as f64, r.y as f64, r.w as f64, r.h as f64, rad);
                if let Some((ir, irad)) = inner {
                    let ic = rrect_cov(px, py, ir.x as f64, ir.y as f64, ir.w as f64, ir.h as f64, irad as f64);
                    cov = (cov - ic).max(0.0);
                }
                self.over(x, y, color, cov);
            }
        }
    }
}

impl Painter for CpuPainter<'_> {
    fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }

    fn fill_rect(&mut self, r: Rect, color: u32) {
        for y in r.y.max(0)..(r.y + r.h).min(self.h) {
            for x in r.x.max(0)..(r.x + r.w).min(self.w) {
                self.over(x, y, color, 1.0);
            }
        }
    }

    fn fill_rrect(&mut self, r: Rect, radius: i32, color: u32) {
        self.rrect_pass(r, radius, color, None);
    }

    fn stroke_rrect(&mut self, r: Rect, radius: i32, width: i32, color: u32) {
        let w = width.max(1);
        let inner = Rect { x: r.x + w, y: r.y + w, w: (r.w - 2 * w).max(0), h: (r.h - 2 * w).max(0) };
        self.rrect_pass(r, radius, color, Some((inner, (radius - w).max(0))));
    }

    fn fill_circle(&mut self, cx: i32, cy: i32, radius: i32, color: u32) {
        // Même formule que `raster::fill_circle` (disque centré SUR le pixel
        // (cx, cy)) : les rendus existants ne bougent pas d'un pixel.
        for y in cy - radius - 1..=cy + radius + 1 {
            for x in cx - radius - 1..=cx + radius + 1 {
                let d = ((x - cx) as f64).hypot((y - cy) as f64);
                self.over(x, y, color, (radius as f64 + 0.5 - d).clamp(0.0, 1.0));
            }
        }
    }

    fn glass(&mut self, r: Rect, radius: i32, fallback: u32) {
        match self.kit {
            Some(k) => k.paint(self.canvas, self.w, self.h, r, radius, self.origin, self.premul),
            None => self.fill_rrect(r, radius, fallback),
        }
    }

    fn shadow(&mut self, r: Rect, radius: i32, blur: i32, offset_y: i32, color: u32) {
        let blur = blur.max(1);
        let sr = Rect { x: r.x, y: r.y + offset_y, w: r.w, h: r.h };
        let rad = radius.max(0).min(sr.w.min(sr.h) / 2) as f32;
        let (x0, y0) = ((sr.x - blur).max(0), (sr.y - blur).max(0));
        let (x1, y1) = ((sr.x + sr.w + blur).min(self.w), (sr.y + sr.h + blur).min(self.h));
        for y in y0..y1 {
            for x in x0..x1 {
                let d = -depth_in(x as f32 + 0.5, y as f32 + 0.5, &sr, rad);
                let t = (d / blur as f32).clamp(0.0, 1.0);
                let a = (1.0 - t) * (1.0 - t);
                self.over(x, y, color, a as f64);
            }
        }
    }

    fn text(&mut self, s: &str, x: i32, y: i32, size: u32, weight: Weight, color: u32) {
        text::draw_text(self.canvas, self.w, self.h, s, x, y, size, weight, color);
    }

    fn text_width(&self, s: &str, size: u32, weight: Weight) -> i32 {
        text::text_width(s, size, weight)
    }

    fn icon(&mut self, icon: Icon, x: i32, y: i32, size: i32, color: u32) {
        icons::draw_icon(self.canvas, self.w, self.h, icon, x, y, size, color);
    }

    fn tile(&mut self, x: i32, y: i32, size: i32, style: AppStyle, glyph: u32) {
        icons::draw_tile(self.canvas, self.w, self.h, x, y, size, style, glyph);
    }

    fn image(&mut self, x: i32, y: i32, w: i32, h: i32, bgra: &[u8]) {
        crate::raster::blit(self.canvas, self.w, self.h, x, y, bgra, w, h);
    }
}

// --- peintre décalé ---------------------------------------------------------------

/// Décale toutes les coordonnées d'un autre `Painter` : les widgets écrits en
/// coordonnées ÉCRAN (menu, centre, lanceur…) se dessinent dans une surface
/// plus petite (la carte et sa marge d'ombre) sans changer une ligne.
/// `Translated::new(p, -x0, -y0)` place le point écran (x0, y0) en (0, 0).
pub struct Translated<'a> {
    inner: &'a mut dyn Painter,
    dx: i32,
    dy: i32,
}

impl<'a> Translated<'a> {
    pub fn new(inner: &'a mut dyn Painter, dx: i32, dy: i32) -> Self {
        Translated { inner, dx, dy }
    }

    fn r(&self, r: Rect) -> Rect {
        Rect { x: r.x + self.dx, y: r.y + self.dy, w: r.w, h: r.h }
    }
}

impl Painter for Translated<'_> {
    fn size(&self) -> (i32, i32) {
        self.inner.size()
    }
    fn fill_rect(&mut self, r: Rect, c: u32) {
        let r = self.r(r);
        self.inner.fill_rect(r, c)
    }
    fn fill_rrect(&mut self, r: Rect, rad: i32, c: u32) {
        let r = self.r(r);
        self.inner.fill_rrect(r, rad, c)
    }
    fn stroke_rrect(&mut self, r: Rect, rad: i32, w: i32, c: u32) {
        let r = self.r(r);
        self.inner.stroke_rrect(r, rad, w, c)
    }
    fn fill_circle(&mut self, cx: i32, cy: i32, r: i32, c: u32) {
        let (dx, dy) = (self.dx, self.dy);
        self.inner.fill_circle(cx + dx, cy + dy, r, c)
    }
    fn glass(&mut self, r: Rect, rad: i32, fb: u32) {
        let r = self.r(r);
        self.inner.glass(r, rad, fb)
    }
    fn shadow(&mut self, r: Rect, rad: i32, blur: i32, oy: i32, c: u32) {
        let r = self.r(r);
        self.inner.shadow(r, rad, blur, oy, c)
    }
    fn text(&mut self, s: &str, x: i32, y: i32, size: u32, w: Weight, c: u32) {
        let (dx, dy) = (self.dx, self.dy);
        self.inner.text(s, x + dx, y + dy, size, w, c)
    }
    fn text_width(&self, s: &str, size: u32, w: Weight) -> i32 {
        self.inner.text_width(s, size, w)
    }
    fn icon(&mut self, i: Icon, x: i32, y: i32, size: i32, c: u32) {
        let (dx, dy) = (self.dx, self.dy);
        self.inner.icon(i, x + dx, y + dy, size, c)
    }
    fn tile(&mut self, x: i32, y: i32, size: i32, st: AppStyle, g: u32) {
        let (dx, dy) = (self.dx, self.dy);
        self.inner.tile(x + dx, y + dy, size, st, g)
    }
    fn image(&mut self, x: i32, y: i32, w: i32, h: i32, bgra: &[u8]) {
        let (dx, dy) = (self.dx, self.dy);
        self.inner.image(x + dx, y + dy, w, h, bgra)
    }
}

// --- enregistreur ---------------------------------------------------------------

/// Un ordre de dessin enregistré.
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    FillRect(Rect, u32),
    FillRRect(Rect, i32, u32),
    StrokeRRect(Rect, i32, i32, u32),
    FillCircle(i32, i32, i32, u32),
    Glass(Rect, i32, u32),
    Shadow(Rect, i32, i32, i32, u32),
    Text(String, i32, i32, u32, Weight, u32),
    Icon(Icon, i32, i32, i32, u32),
    Tile(i32, i32, i32, AppStyle, u32),
    Image(i32, i32, i32, i32, Vec<u8>),
}

/// Painter qui ne dessine rien : il ENREGISTRE. Sert aux tests de widgets et
/// de format d'échange vers un backend GPU.
pub struct Recorder {
    w: i32,
    h: i32,
    pub cmds: Vec<Cmd>,
}

impl Recorder {
    pub fn new(w: i32, h: i32) -> Recorder {
        Recorder { w, h, cmds: Vec::new() }
    }

    /// Rejoue les ordres sur un autre painter.
    pub fn replay(&self, p: &mut dyn Painter) {
        for c in &self.cmds {
            match c {
                Cmd::FillRect(r, col) => p.fill_rect(*r, *col),
                Cmd::FillRRect(r, rad, col) => p.fill_rrect(*r, *rad, *col),
                Cmd::StrokeRRect(r, rad, w, col) => p.stroke_rrect(*r, *rad, *w, *col),
                Cmd::FillCircle(x, y, r, col) => p.fill_circle(*x, *y, *r, *col),
                Cmd::Glass(r, rad, fb) => p.glass(*r, *rad, *fb),
                Cmd::Shadow(r, rad, b, oy, col) => p.shadow(*r, *rad, *b, *oy, *col),
                Cmd::Text(s, x, y, sz, wt, col) => p.text(s, *x, *y, *sz, *wt, *col),
                Cmd::Icon(i, x, y, sz, col) => p.icon(*i, *x, *y, *sz, *col),
                Cmd::Tile(x, y, sz, st, g) => p.tile(*x, *y, *sz, *st, *g),
                Cmd::Image(x, y, w, h, px) => p.image(*x, *y, *w, *h, px),
            }
        }
    }

    /// Textes émis, dans l'ordre (assertions de widgets).
    pub fn texts(&self) -> Vec<&str> {
        self.cmds
            .iter()
            .filter_map(|c| if let Cmd::Text(s, ..) = c { Some(s.as_str()) } else { None })
            .collect()
    }
}

impl Painter for Recorder {
    fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }
    fn fill_rect(&mut self, r: Rect, c: u32) {
        self.cmds.push(Cmd::FillRect(r, c));
    }
    fn fill_rrect(&mut self, r: Rect, rad: i32, c: u32) {
        self.cmds.push(Cmd::FillRRect(r, rad, c));
    }
    fn stroke_rrect(&mut self, r: Rect, rad: i32, w: i32, c: u32) {
        self.cmds.push(Cmd::StrokeRRect(r, rad, w, c));
    }
    fn fill_circle(&mut self, cx: i32, cy: i32, r: i32, c: u32) {
        self.cmds.push(Cmd::FillCircle(cx, cy, r, c));
    }
    fn glass(&mut self, r: Rect, rad: i32, fb: u32) {
        self.cmds.push(Cmd::Glass(r, rad, fb));
    }
    fn shadow(&mut self, r: Rect, rad: i32, blur: i32, oy: i32, c: u32) {
        self.cmds.push(Cmd::Shadow(r, rad, blur, oy, c));
    }
    fn text(&mut self, s: &str, x: i32, y: i32, size: u32, w: Weight, c: u32) {
        self.cmds.push(Cmd::Text(s.to_string(), x, y, size, w, c));
    }
    fn text_width(&self, s: &str, size: u32, w: Weight) -> i32 {
        text::text_width(s, size, w) // métriques réelles : la mise en page ne change pas
    }
    fn icon(&mut self, i: Icon, x: i32, y: i32, size: i32, c: u32) {
        self.cmds.push(Cmd::Icon(i, x, y, size, c));
    }
    fn tile(&mut self, x: i32, y: i32, size: i32, st: AppStyle, g: u32) {
        self.cmds.push(Cmd::Tile(x, y, size, st, g));
    }
    fn image(&mut self, x: i32, y: i32, w: i32, h: i32, bgra: &[u8]) {
        self.cmds.push(Cmd::Image(x, y, w, h, bgra.to_vec()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn opaque_egal_au_rastériseur_historique() {
        let (w, h) = (80, 50);
        let mut a = vec![10u8; (w * h * 4) as usize];
        let mut b = a.clone();
        crate::raster::fill_rrect(&mut a, w, h, 6, 5, 60, 36, 12, 0xFFFF7A1A);
        CpuPainter::new(&mut b, w, h).fill_rrect(r(6, 5, 60, 36), 12, 0xFFFF7A1A);
        assert_eq!(a, b, "même couverture, même mélange");
    }

    #[test]
    fn chaque_primitive_opaque_egale_l_ancien_rastériseur() {
        let (w, h) = (90, 70);
        let base = vec![37u8; (w * h * 4) as usize];
        let cmp = |nom: &str, old: &dyn Fn(&mut [u8]), new: &dyn Fn(&mut CpuPainter)| {
            let mut a = base.clone();
            let mut b = base.clone();
            old(&mut a);
            new(&mut CpuPainter::new(&mut b, w, h));
            let n = a.iter().zip(&b).filter(|(x, y)| x != y).count();
            assert_eq!(n, 0, "{nom} : {n} octets diffèrent");
        };
        cmp("fill_rect", &|c| crate::raster::fill_rect(c, w, h, 5, 6, 40, 30, 0xFF336699),
            &|p| p.fill_rect(r(5, 6, 40, 30), 0xFF336699));
        cmp("fill_rrect", &|c| crate::raster::fill_rrect(c, w, h, 5, 6, 40, 30, 9, 0xFF336699),
            &|p| p.fill_rrect(r(5, 6, 40, 30), 9, 0xFF336699));
        cmp("fill_circle", &|c| crate::raster::fill_circle(c, w, h, 40, 30, 11, 0xFFAA5533),
            &|p| p.fill_circle(40, 30, 11, 0xFFAA5533));
        cmp("pilule (rayon = h/2)", &|c| crate::raster::fill_rrect(c, w, h, 5, 6, 60, 28, 14, 0xFF336699),
            &|p| p.fill_rrect(r(5, 6, 60, 28), 14, 0xFF336699));
    }

    #[test]
    fn premul_coins_transparents_et_alpha_de_couleur() {
        let (w, h) = (60, 40);
        let mut cv = vec![0u8; (w * h * 4) as usize];
        let mut p = CpuPainter::new_premul(&mut cv, w, h);
        p.fill_rrect(r(0, 0, w, h), 16, 0xFFFF7A1A);
        assert_eq!(&cv[0..4], &[0, 0, 0, 0], "coin transparent");
        let c = ((20 * w + 30) * 4) as usize;
        assert_eq!(&cv[c..c + 4], &[0x1A, 0x7A, 0xFF, 255], "centre opaque (B,G,R,A)");

        let mut cv2 = vec![0u8; (w * h * 4) as usize];
        CpuPainter::new_premul(&mut cv2, w, h).fill_rrect(r(0, 0, w, h), 0, 0x80FFFFFF);
        let c = ((20 * w + 30) * 4) as usize;
        assert!((cv2[c + 3] as i32 - 128).abs() <= 1, "alpha 50 %");
        assert!((cv2[c] as i32 - 128).abs() <= 1, "prémultiplié : 255 × 0,5");
    }

    #[test]
    fn premul_deux_couches_translucides_composent_exactement() {
        let (w, h) = (4, 4);
        let mut cv = vec![0u8; (w * h * 4) as usize];
        let mut p = CpuPainter::new_premul(&mut cv, w, h);
        p.fill_rect(r(0, 0, 4, 4), 0x80FF0000); // rouge 50 %
        p.fill_rect(r(0, 0, 4, 4), 0x800000FF); // bleu 50 %
        // alpha = 0,5 + 0,5·0,5 = 0,75
        assert!((cv[3] as i32 - 191).abs() <= 1, "alpha {}", cv[3]);
    }

    #[test]
    fn contour_laisse_le_centre_vide() {
        let (w, h) = (60, 40);
        let mut cv = vec![0u8; (w * h * 4) as usize];
        CpuPainter::new_premul(&mut cv, w, h).stroke_rrect(r(0, 0, w, h), 10, 2, 0xFFFFFFFF);
        let centre = ((20 * w + 30) * 4 + 3) as usize;
        let bord = ((20 * w + 0) * 4 + 3) as usize;
        assert_eq!(cv[centre], 0, "intérieur non rempli");
        assert!(cv[bord] > 200, "trait de 2 px au bord");
    }

    #[test]
    fn ombre_decroit_et_s_arrete_au_flou() {
        let (w, h) = (120, 100);
        let mut cv = vec![0u8; (w * h * 4) as usize];
        CpuPainter::new_premul(&mut cv, w, h).shadow(r(30, 30, 60, 40), 10, 16, 4, 0xFF000000);
        let a = |x: i32, y: i32| cv[((y * w + x) * 4 + 3) as usize];
        assert!(a(60, 50) > 240, "sous la carte : dense");
        assert!(a(60, 75) > a(60, 82) && a(60, 82) > a(60, 88), "décroissance vers l'extérieur");
        assert_eq!(a(60, 99), 0, "hors du flou : rien");
        assert_eq!(a(2, 2), 0);
    }

    #[test]
    fn verre_sans_kit_retombe_sur_l_aplat() {
        let (w, h) = (40, 30);
        let mut cv = vec![0u8; (w * h * 4) as usize];
        CpuPainter::new_premul(&mut cv, w, h).glass(r(0, 0, w, h), 8, 0xFF0B0D12);
        let c = ((15 * w + 20) * 4) as usize;
        assert_eq!(&cv[c..c + 4], &[0x12, 0x0D, 0x0B, 255]);
    }

    #[test]
    fn verre_avec_kit_peint_et_garde_les_coins() {
        let kit = crate::glass::GlassKit::build(&yaor_config::presets::glass_braise(), (120, 80), None).unwrap();
        let (w, h) = (120, 80);
        let mut cv = vec![0u8; (w * h * 4) as usize];
        CpuPainter::new_premul(&mut cv, w, h)
            .with_glass(Some(&kit), (0, 0))
            .glass(r(0, 0, w, h), 14, 0xFF000000);
        assert_eq!(&cv[0..4], &[0, 0, 0, 0]);
        assert_eq!(cv[((40 * w + 60) * 4 + 3) as usize], 255);
    }

    #[test]
    fn peintre_decale_egal_au_dessin_dans_une_grande_surface_decoupee() {
        // Une scène dessinée en coordonnées « écran » dans une grande surface,
        // puis la même scène dessinée dans une petite surface via Translated :
        // la zone commune doit être IDENTIQUE au pixel.
        fn scene(p: &mut dyn Painter) {
            p.shadow(r(220, 130, 120, 70), 14, 16, 4, 0xB0000000);
            p.fill_rrect(r(220, 130, 120, 70), 14, 0xFF181C25);
            p.stroke_rrect(r(220, 130, 120, 70), 14, 1, 0x40FFFFFF);
            p.fill_circle(250, 160, 8, 0xFFFF7A1A);
            p.text("Salut", 270, 150, 13, Weight::Regular, 0xFFF4F1EC);
            p.icon(Icon::Bell, 300, 140, 18, 0xFFF4F1EC);
        }
        let (bw, bh) = (400, 300);
        let mut grand = vec![0u8; (bw * bh * 4) as usize];
        scene(&mut CpuPainter::new_premul(&mut grand, bw, bh));
        let (ox, oy, sw, sh) = (180, 100, 200, 140);
        let mut petit = vec![0u8; (sw * sh * 4) as usize];
        {
            let mut cpu = CpuPainter::new_premul(&mut petit, sw, sh);
            scene(&mut Translated::new(&mut cpu, -ox, -oy));
        }
        for y in 0..sh {
            for x in 0..sw {
                let g = ((y + oy) * bw + (x + ox)) * 4;
                let p = (y * sw + x) * 4;
                assert_eq!(&grand[g as usize..g as usize + 4], &petit[p as usize..p as usize + 4], "pixel ({x},{y})");
            }
        }
    }

    #[test]
    fn enregistre_puis_rejoue_egal_au_direct() {
        fn scene(p: &mut dyn Painter) {
            p.shadow(r(10, 10, 80, 40), 12, 10, 3, 0xA0000000);
            p.fill_rrect(r(10, 10, 80, 40), 12, 0xFF181C25);
            p.stroke_rrect(r(10, 10, 80, 40), 12, 1, 0x40FFFFFF);
            p.fill_circle(30, 30, 6, 0xFFFF7A1A);
            p.text("Bonjour", 44, 22, 13, Weight::Regular, 0xFFF4F1EC);
            p.icon(Icon::Bell, 60, 14, 16, 0xFFF4F1EC);
        }
        let (w, h) = (100, 60);
        let mut direct = vec![0u8; (w * h * 4) as usize];
        scene(&mut CpuPainter::new_premul(&mut direct, w, h));

        let mut rec = Recorder::new(w, h);
        scene(&mut rec);
        assert_eq!(rec.cmds.len(), 6);
        assert_eq!(rec.texts(), vec!["Bonjour"]);
        let mut replayed = vec![0u8; (w * h * 4) as usize];
        rec.replay(&mut CpuPainter::new_premul(&mut replayed, w, h));
        assert_eq!(direct, replayed, "l'enregistreur est transparent");
    }

    #[test]
    fn wrap_coupe_aux_espaces_et_respecte_la_largeur() {
        let rec = Recorder::new(10, 10);
        let txt = "Le téléchargement de la mise à jour système est terminé avec succès";
        let lines = wrap_text(&rec, txt, 150, 12, Weight::Regular, 10);
        assert!(lines.len() >= 3);
        for l in &lines {
            assert!(rec.text_width(l, 12, Weight::Regular) <= 150, "{l}");
        }
        assert_eq!(lines.join(" "), txt, "aucun mot perdu");
    }

    #[test]
    fn wrap_limite_les_lignes_avec_ellipse() {
        let rec = Recorder::new(10, 10);
        let txt = "un deux trois quatre cinq six sept huit neuf dix onze douze treize quatorze quinze";
        let lines = wrap_text(&rec, txt, 100, 12, Weight::Regular, 2);
        assert_eq!(lines.len(), 2);
        assert!(lines[1].ends_with('…'));
        assert!(rec.text_width(&lines[1], 12, Weight::Regular) <= 100);
        // texte court : pas d'ellipse
        assert_eq!(wrap_text(&rec, "Salut", 100, 12, Weight::Regular, 2), vec!["Salut"]);
    }

    #[test]
    fn wrap_casse_un_mot_trop_long_et_garde_les_sauts() {
        let rec = Recorder::new(10, 10);
        let l = wrap_text(&rec, "abcdefghijklmnopqrstuvwxyzabcdefghijklmnop", 60, 12, Weight::Regular, 8);
        assert!(l.len() >= 2);
        for x in &l {
            assert!(rec.text_width(x, 12, Weight::Regular) <= 60);
        }
        let l = wrap_text(&rec, "ligne un\nligne deux", 300, 12, Weight::Regular, 5);
        assert_eq!(l, vec!["ligne un", "ligne deux"]);
        assert!(wrap_text(&rec, "", 100, 12, Weight::Regular, 3).is_empty());
    }

    #[test]
    fn fit_text_ajoute_l_ellipse_et_respecte_la_largeur() {
        let rec = Recorder::new(10, 10);
        let long = "Une notification au titre vraiment très très long";
        let max = 120;
        let cut = fit_text(&rec, long, max, 13, Weight::Regular);
        assert!(cut.ends_with('…') && cut.len() < long.len());
        assert!(rec.text_width(&cut, 13, Weight::Regular) <= max);
        assert_eq!(fit_text(&rec, "Court", max, 13, Weight::Regular), "Court");
        assert_eq!(fit_text(&rec, "xxxxxxxxxx", 1, 13, Weight::Regular), "…");
    }
}
