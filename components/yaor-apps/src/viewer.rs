//! Visionneuse d'images : PNG/JPEG, ajuster/zoom/déplacer, dossier suivant/précédent.

use std::path::{Path, PathBuf};

use yaor_app::{App, Key, KeyInput, Pointer, Reply, Sizes, BTN_LEFT};
use yaor_assets::ImageRgba;
use yaor_ui::text::Weight;
use yaor_ui::{Painter, Theme};

const EXTS: [&str; 6] = ["png", "jpg", "jpeg", "jpe", "jfif", "pdf"];

/// Échelle de rastérisation d'une page PDF (1.0 = 72 dpi) : confortable pour
/// un écran 1080p/HiDPI, borne la mémoire (une page A4 ≈ 6 Mo).
const PDF_SCALE: f32 = 2.0;

pub fn is_image(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Images du dossier, triées sans tenir compte de la casse.
pub fn siblings(path: &Path) -> Vec<PathBuf> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && is_image(p)).collect())
        .unwrap_or_default();
    v.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    v
}

/// Échelle « ajuster » : tout l'image visible, jamais agrandie au-delà de 1:1.
pub fn fit_scale(iw: u32, ih: u32, vw: i32, vh: i32) -> f64 {
    if iw == 0 || ih == 0 || vw <= 0 || vh <= 0 {
        return 1.0;
    }
    (vw as f64 / iw as f64).min(vh as f64 / ih as f64).min(1.0)
}

/// Document PDF ouvert (page courante rendue en image).
struct PdfDoc {
    pdf: hayro::hayro_syntax::Pdf,
    page: usize,
    count: usize,
}

pub fn is_pdf(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

/// Rend la page `index` (0-based) en RGBA8 opaque sur fond blanc.
fn render_pdf_page(pdf: &hayro::hayro_syntax::Pdf, index: usize) -> Option<ImageRgba> {
    use hayro::{hayro_interpret::InterpreterSettings, vello_cpu::color::palette::css::WHITE, PixmapSettings, RenderCache, RenderSettings};
    let pages = pdf.pages();
    let page = pages.get(index)?;
    let (w, h) = page.render_dimensions();
    // les pixmaps sont limités à 65535 px de côté
    if !(w > 0.0 && h > 0.0) || w * PDF_SCALE >= 16000.0 || h * PDF_SCALE >= 16000.0 {
        return None;
    }
    let px = hayro::render(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings { x_scale: PDF_SCALE, y_scale: PDF_SCALE, bg_color: WHITE },
    );
    Some(ImageRgba { w: px.width() as u32, h: px.height() as u32, data: px.data_as_u8_slice().to_vec() })
}

pub struct Viewer {
    pdf: Option<PdfDoc>,
    pub files: Vec<PathBuf>,
    pub index: usize,
    img: Option<ImageRgba>,
    /// None = ajuster à la fenêtre.
    pub zoom: Option<f64>,
    pub pan: (f64, f64),
    drag: Option<(i32, i32)>,
    pub error: Option<String>,
    cache: Option<(i32, i32, i64, Vec<u8>)>,
    version: i64,
}

impl Viewer {
    pub fn new(path: Option<PathBuf>) -> Viewer {
        let mut v = Viewer {
            pdf: None,
            files: Vec::new(),
            index: 0,
            img: None,
            zoom: None,
            pan: (0.0, 0.0),
            drag: None,
            error: None,
            cache: None,
            version: 0,
        };
        match path {
            Some(p) => {
                v.files = siblings(&p);
                match v.files.iter().position(|f| f.file_name() == p.file_name()) {
                    Some(i) => v.index = i,
                    None => {
                        v.files.insert(0, p);
                        v.index = 0;
                    }
                }
                v.load();
            }
            None => v.error = Some("Usage : yaor-view <image.png|jpg>".into()),
        }
        v
    }

    fn load(&mut self) {
        self.zoom = None;
        self.pan = (0.0, 0.0);
        self.cache = None;
        self.version += 1;
        self.pdf = None;
        let Some(p) = self.files.get(self.index).cloned() else { return };
        if is_pdf(&p) {
            let data = std::fs::read(&p);
            let doc = data.ok().and_then(|d| hayro::hayro_syntax::Pdf::new(d).ok());
            match doc {
                Some(pdf) if !pdf.pages().is_empty() => {
                    let count = pdf.pages().len();
                    self.pdf = Some(PdfDoc { pdf, page: 0, count });
                    self.load_pdf_page();
                }
                _ => {
                    self.img = None;
                    self.error = Some(format!("PDF illisible ou vide : {}", p.display()));
                }
            }
            return;
        }
        match yaor_assets::load_image(&p) {
            Some(i) => {
                self.img = Some(i);
                self.error = None;
            }
            None => {
                self.img = None;
                self.error = Some(format!("image illisible : {}", p.display()));
            }
        }
    }

    fn load_pdf_page(&mut self) {
        let Some(doc) = &self.pdf else { return };
        match render_pdf_page(&doc.pdf, doc.page) {
            Some(i) => {
                self.img = Some(i);
                self.error = None;
            }
            None => {
                self.img = None;
                self.error = Some(format!("page {} non rendable", doc.page + 1));
            }
        }
        self.zoom = None;
        self.pan = (0.0, 0.0);
        self.cache = None;
        self.version += 1;
    }

    /// Page courante / nombre de pages (PDF seulement).
    pub fn pdf_page(&self) -> Option<(usize, usize)> {
        self.pdf.as_ref().map(|d| (d.page + 1, d.count))
    }

    /// Suivant / précédent : pages d'un PDF, sinon fichiers du dossier.
    pub fn step(&mut self, d: i32) {
        if let Some(doc) = &mut self.pdf {
            let n = (doc.page as i32 + d).clamp(0, doc.count as i32 - 1) as usize;
            if n != doc.page {
                doc.page = n;
                self.load_pdf_page();
            }
            return;
        }
        if self.files.len() < 2 {
            return;
        }
        let n = self.files.len() as i32;
        self.index = (self.index as i32 + d).rem_euclid(n) as usize;
        self.load();
    }

    fn scale(&self, vw: i32, vh: i32) -> f64 {
        match (&self.img, self.zoom) {
            (_, Some(z)) => z,
            (Some(i), None) => fit_scale(i.w, i.h, vw, vh),
            _ => 1.0,
        }
    }

    pub fn zoom_by(&mut self, f: f64, vw: i32, vh: i32) {
        let s = (self.scale(vw, vh) * f).clamp(0.05, 16.0);
        self.zoom = Some(s);
    }

    fn title_now(&self) -> String {
        match self.files.get(self.index).and_then(|p| p.file_name()) {
            Some(n) => match self.pdf_page() {
                Some((p, c)) => format!("{} — page {p}/{c} — Visionneuse", n.to_string_lossy()),
                None => format!("{} — Visionneuse", n.to_string_lossy()),
            },
            None => "Visionneuse".into(),
        }
    }

    /// Rend l'image mise à l'échelle dans la zone (vw×vh) en BGRA non
    /// prémultiplié, plus proche voisin au zoom > 1, moyenne par pas sinon.
    fn render(&mut self, vw: i32, vh: i32) -> &[u8] {
        let key = (vw, vh, self.version);
        let sc = self.scale(vw, vh);
        let sig = (sc * 1000.0) as i64 * 1_000_003 + (self.pan.0 as i64) * 7 + (self.pan.1 as i64) * 13;
        if self.cache.as_ref().map(|c| (c.0, c.1, c.2)) != Some((key.0, key.1, key.2 * 1_000_000_007 + sig)) {
            let mut out = vec![0u8; (vw * vh * 4) as usize];
            if let Some(img) = &self.img {
                let (iw, ih) = (img.w as f64, img.h as f64);
                let (dw, dh) = (iw * sc, ih * sc);
                let ox = (vw as f64 - dw) / 2.0 + self.pan.0;
                let oy = (vh as f64 - dh) / 2.0 + self.pan.1;
                let step = (1.0 / sc).ceil().max(1.0) as i64;
                for y in 0..vh {
                    let sy = ((y as f64 - oy) / sc).floor();
                    if sy < 0.0 || sy >= ih {
                        continue;
                    }
                    for x in 0..vw {
                        let sx = ((x as f64 - ox) / sc).floor();
                        if sx < 0.0 || sx >= iw {
                            continue;
                        }
                        let (mut r, mut g, mut b, mut a, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
                        let (sx, sy) = (sx as i64, sy as i64);
                        let steps = step.min(4); // plafonné : coût borné
                        for j in 0..steps {
                            for i in 0..steps {
                                let (px, py) = ((sx + i * step / steps).min(img.w as i64 - 1), (sy + j * step / steps).min(img.h as i64 - 1));
                                let o = ((py as u32 * img.w + px as u32) * 4) as usize;
                                r += img.data[o] as u32;
                                g += img.data[o + 1] as u32;
                                b += img.data[o + 2] as u32;
                                a += img.data[o + 3] as u32;
                                n += 1;
                            }
                        }
                        let o = ((y * vw + x) * 4) as usize;
                        out[o] = (b / n) as u8;
                        out[o + 1] = (g / n) as u8;
                        out[o + 2] = (r / n) as u8;
                        out[o + 3] = (a / n) as u8;
                    }
                }
            }
            self.cache = Some((key.0, key.1, key.2 * 1_000_000_007 + sig, out));
        }
        &self.cache.as_ref().unwrap().3
    }
}

impl App for Viewer {
    fn app_id(&self) -> &'static str {
        "yaor-view"
    }
    fn title(&self) -> String {
        self.title_now()
    }
    fn sizes(&self) -> Sizes {
        Sizes { min: (320, 240), pref: (900, 640) }
    }

    fn paint(&mut self, p: &mut dyn Painter, th: &Theme, w: i32, h: i32) {
        let bar = 30;
        let vh = h - bar;
        if let Some(e) = self.error.clone() {
            let t = yaor_ui::fit_text(p, &e, w - 40, 15, Weight::Regular);
            let tw = p.text_width(&t, 15, Weight::Regular);
            p.text(&t, (w - tw) / 2, vh / 2 - 8, 15, Weight::Regular, th.text_gray);
        } else {
            let bytes = self.render(w, vh).to_vec();
            p.image(0, 0, w, vh, &bytes);
        }
        p.fill_rect(yaor_ui::Rect { x: 0, y: vh, w, h: bar }, th.surface_elevated);
        let (dims, pct) = match &self.img {
            Some(i) => (format!("{}×{}", i.w, i.h), format!("{:.0} %", self.scale(w, vh) * 100.0)),
            None => (String::new(), String::new()),
        };
        let n = if let Some((p, c)) = self.pdf_page() {
            format!("page {p}/{c}  ")
        } else if self.files.len() > 1 { format!("{}/{}  ", self.index + 1, self.files.len()) } else { String::new() };
        p.text(&format!("{n}{dims}"), 12, vh + 8, 12, Weight::Regular, th.text_gray);
        let hint = format!("{pct}   ←/→ images · +/− zoom · 0 ajuster · 1 = 100 %");
        let hw = p.text_width(&hint, 12, Weight::Regular);
        p.text(&hint, w - 12 - hw, vh + 8, 12, Weight::Regular, th.text_muted);
    }

    fn pointer(&mut self, e: Pointer, w: i32, h: i32) -> Reply {
        match e {
            Pointer::Press { x, y, button } if button == BTN_LEFT => {
                self.drag = Some((x, y));
                Reply::none()
            }
            Pointer::Motion { x, y } => {
                if let Some((lx, ly)) = self.drag {
                    self.pan.0 += (x - lx) as f64;
                    self.pan.1 += (y - ly) as f64;
                    self.drag = Some((x, y));
                    return Reply::redraw();
                }
                Reply::none()
            }
            Pointer::Release { .. } => {
                self.drag = None;
                Reply::none()
            }
            Pointer::Scroll { dy, .. } => {
                self.zoom_by(if dy < 0.0 { 1.15 } else { 1.0 / 1.15 }, w, h - 30);
                Reply::redraw()
            }
            _ => Reply::none(),
        }
    }

    fn key(&mut self, k: KeyInput) -> Reply {
        let (w, h) = (900, 610);
        match k.key {
            Key::Right | Key::PageDown | Key::Down => self.step(1),
            Key::Left | Key::PageUp | Key::Up => self.step(-1),
            Key::Home | Key::End if self.pdf.is_some() => {
                let last = self.pdf.as_ref().map(|d| d.count - 1).unwrap_or(0);
                self.step(if k.key == Key::Home { -(last as i32) } else { last as i32 });
            }
            Key::Home => {
                self.index = 0;
                self.load();
            }
            Key::End => {
                self.index = self.files.len().saturating_sub(1);
                self.load();
            }
            Key::Char('+') | Key::Char('=') => self.zoom_by(1.25, w, h),
            Key::Char('-') => self.zoom_by(0.8, w, h),
            Key::Char('0') => {
                self.zoom = None;
                self.pan = (0.0, 0.0);
            }
            Key::Char('1') => {
                self.zoom = Some(1.0);
                self.pan = (0.0, 0.0);
            }
            Key::Char('q') if k.ctrl => return Reply { quit: true, ..Default::default() },
            Key::Escape => return Reply { quit: true, ..Default::default() },
            _ => return Reply::none(),
        }
        self.cache = None;
        Reply { redraw: true, title: Some(self.title_now()), ..Default::default() }
    }
}

pub fn main() -> std::process::ExitCode {
    yaor_app::run(Viewer::new(std::env::args_os().nth(1).map(PathBuf::from)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("yaor-view-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// PNG minimal valide 2×1 (rouge, bleu) construit sans dépendance.
    fn png_2x1() -> Vec<u8> {
        fn crc(d: &[u8]) -> u32 {
            let mut c = 0xFFFF_FFFFu32;
            for b in d {
                c ^= *b as u32;
                for _ in 0..8 {
                    c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                }
            }
            !c
        }
        fn chunk(t: &[u8], d: &[u8]) -> Vec<u8> {
            let mut v = (d.len() as u32).to_be_bytes().to_vec();
            let mut body = t.to_vec();
            body.extend_from_slice(d);
            v.extend_from_slice(&body);
            v.extend_from_slice(&crc(&body).to_be_bytes());
            v
        }
        // IDAT : zlib « stored » d'une scanline filtre 0 + 2 pixels RGB
        let raw = [0u8, 255, 0, 0, 0, 0, 255];
        let mut z = vec![0x78, 0x01, 0x01, raw.len() as u8, 0, !(raw.len() as u8), 0xFF];
        z.extend_from_slice(&raw);
        let (mut a, mut b) = (1u32, 0u32);
        for x in raw {
            a = (a + x as u32) % 65521;
            b = (b + a) % 65521;
        }
        z.extend_from_slice(&((b << 16) | a).to_be_bytes());
        let mut ihdr = 2u32.to_be_bytes().to_vec();
        ihdr.extend_from_slice(&1u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        out.extend(chunk(b"IHDR", &ihdr));
        out.extend(chunk(b"IDAT", &z));
        out.extend(chunk(b"IEND", &[]));
        out
    }

    /// PDF d'une page contenant un grand carré noir, construit à la main
    /// (xref calculé) : pas de fichier externe.
    fn pdf_carre_noir(pages: usize) -> Vec<u8> {
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offs = Vec::new();
        let kids: String = (0..pages).map(|i| format!("{} 0 R ", 4 + i * 2)).collect();
        let mut objs: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            format!("<< /Type /Pages /Kids [{kids}] /Count {pages} >>"),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        ];
        for i in 0..pages {
            let content = "0 g 50 50 100 100 re f";
            objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>", 5 + i * 2));
            objs.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
        }
        for (i, o) in objs.iter().enumerate() {
            offs.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for o in &offs {
            out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
        out
    }

    #[test]
    fn pdf_pages_rendues_et_navigation() {
        let d = tmp("pdf");
        std::fs::write(d.join("doc.pdf"), pdf_carre_noir(3)).unwrap();
        let mut v = Viewer::new(Some(d.join("doc.pdf")));
        assert!(v.error.is_none(), "{:?}", v.error);
        assert_eq!(v.pdf_page(), Some((1, 3)));
        // page 200x200 pt à l'échelle 2 → 400x400, carré noir 200x200 au centre
        let img = v.img.as_ref().unwrap();
        assert_eq!((img.w, img.h), (400, 400));
        let px = |x: usize, y: usize| &img.data[(y * 400 + x) * 4..(y * 400 + x) * 4 + 4];
        assert_eq!(px(200, 200), [0, 0, 0, 255], "centre noir");
        assert_eq!(px(10, 10), [255, 255, 255, 255], "marge blanche");
        v.step(1);
        v.step(1);
        v.step(1);
        assert_eq!(v.pdf_page(), Some((3, 3)), "borné à la dernière page");
        v.key(KeyInput::plain(Key::Home));
        assert_eq!(v.pdf_page(), Some((1, 3)));
        assert!(v.title_now().contains("page 1/3"));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn pdf_corrompu_est_signale() {
        let d = tmp("pdfbad");
        std::fs::write(d.join("x.pdf"), b"%PDF-1.4 garbage").unwrap();
        let v = Viewer::new(Some(d.join("x.pdf")));
        assert!(v.error.as_deref().unwrap().contains("PDF"));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn echelle_ajustee_ne_grossit_pas() {
        assert_eq!(fit_scale(100, 100, 400, 400), 1.0);
        assert_eq!(fit_scale(1000, 500, 500, 500), 0.5);
        assert_eq!(fit_scale(0, 0, 10, 10), 1.0);
    }

    #[test]
    fn extensions_reconnues() {
        assert!(is_image(Path::new("a.PNG")) && is_image(Path::new("b.jpeg")));
        assert!(!is_image(Path::new("c.txt")) && !is_image(Path::new("noext")));
    }

    #[test]
    fn dossier_navigation_circulaire() {
        let d = tmp("nav");
        for n in ["b.png", "A.png", "c.png"] {
            std::fs::write(d.join(n), png_2x1()).unwrap();
        }
        std::fs::write(d.join("note.txt"), "x").unwrap();
        let mut v = Viewer::new(Some(d.join("b.png")));
        assert_eq!(v.files.len(), 3);
        assert_eq!(v.index, 1, "A, b, c");
        v.step(1);
        assert_eq!(v.index, 2);
        v.step(1);
        assert_eq!(v.index, 0, "circulaire");
        v.step(-1);
        assert_eq!(v.index, 2);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn decode_et_rendu_des_pixels() {
        let d = tmp("render");
        std::fs::write(d.join("x.png"), png_2x1()).unwrap();
        let mut v = Viewer::new(Some(d.join("x.png")));
        assert!(v.error.is_none(), "{:?}", v.error);
        v.zoom = Some(10.0); // 20×10 px
        let buf = v.render(20, 10).to_vec();
        let px = |x: usize, y: usize| &buf[(y * 20 + x) * 4..(y * 20 + x) * 4 + 4];
        assert_eq!(px(2, 5), [0, 0, 255, 255], "rouge → BGRA");
        assert_eq!(px(17, 5), [255, 0, 0, 255], "bleu → BGRA");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn image_corrompue_ou_absente_est_signalee() {
        let d = tmp("bad");
        std::fs::write(d.join("bad.png"), b"pas une image").unwrap();
        let v = Viewer::new(Some(d.join("bad.png")));
        assert!(v.error.as_deref().unwrap().contains("illisible"));
        let v = Viewer::new(None);
        assert!(v.error.as_deref().unwrap().contains("Usage"));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn zoom_borne_et_reinitialisation() {
        let mut v = Viewer::new(None);
        for _ in 0..100 {
            v.zoom_by(1.25, 800, 600);
        }
        assert!(v.zoom.unwrap() <= 16.0);
        for _ in 0..100 {
            v.zoom_by(0.8, 800, 600);
        }
        assert!(v.zoom.unwrap() >= 0.05);
        v.key(KeyInput::plain(Key::Char('0')));
        assert_eq!(v.zoom, None);
    }

    #[test]
    fn glisser_deplace_l_image() {
        let mut v = Viewer::new(None);
        v.pointer(Pointer::Press { x: 10, y: 10, button: BTN_LEFT }, 800, 600);
        v.pointer(Pointer::Motion { x: 25, y: 4 }, 800, 600);
        assert_eq!(v.pan, (15.0, -6.0));
        v.pointer(Pointer::Release { x: 25, y: 4, button: BTN_LEFT }, 800, 600);
        v.pointer(Pointer::Motion { x: 99, y: 99 }, 800, 600);
        assert_eq!(v.pan, (15.0, -6.0));
    }
}
