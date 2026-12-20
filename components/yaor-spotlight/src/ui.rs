//! Modèle et rendu du Spotlight YAOR (pur : testé sans Wayland).
//!
//! Planche `cupertino/05` : Spotlight 640 × 400, rayon 16, « rangée 44 ·
//! rayon 8 », ombre `0 24 60 #000000A6`, liseré `#FFFFFF8C`. « Sélection
//! clavier = ambre 20 % + filet. Jamais les deux à la fois » (survol =
//! blanc 9 % — le survol pointeur n'est pas peint au premier palier :
//! sélection clavier seule).
//!
//! Palier 1 : recherche d'APPLICATIONS (rôle `launcher`, REQ-SW-030) via
//! le catalogue yaor-assets. Palier 2 : résultats FICHIERS (nom + chemin,
//! planche) sous les applications ; Entrée ouvre un dossier dans
//! l'explorateur YAOR (rôle `files`) ; « Ouvrir un terminal ici »
//! (planche) = Mod+T sur un dossier, rôle `terminal`. L'équivalent
//! « ⌘↩ Afficher dans le Finder » de la planche retombe sur le rôle
//! `files` (le dossier parent d'un fichier est ouvert).

use std::path::{Path, PathBuf};

use yaor_assets::AppEntry;
use yaor_ui::icons::Icon;
use yaor_ui::text::Weight;
use yaor_ui::widgets::{hairline, tint};
use yaor_ui::{app_style, fit_text, Painter, Rect, Theme};

/// Géométrie de la carte — planche `cupertino/05`.
pub const CARD_W: i32 = 640;
pub const CARD_H: i32 = 400;
pub const RADIUS: i32 = 16;
/// Rangée de résultat — planche : « rangée 44 · rayon 8 ».
pub const ROW_H: i32 = 44;
pub const ROW_RADIUS: i32 = 8;

/// Géométrie de la carte Spotlight selon le profil courant : macOS-like
/// = planche `cupertino/05` (640 × 400, rayon 16, rangée 8) ; Classique
/// = 600 / rayon 16 (menu Démarrer des jetons) ; Tiling = 560 / rayon 12
/// (planche tiling/03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpotStyle {
    pub card_w: i32,
    pub radius: i32,
    pub row_radius: i32,
}

impl SpotStyle {
    pub const fn for_profile(profile: Option<yaor_config::Profile>) -> Self {
        match profile {
            Some(yaor_config::Profile::Classic) => Self {
                card_w: 600,
                radius: 16,
                row_radius: 6,
            },
            Some(yaor_config::Profile::Tiling) => Self {
                card_w: 560,
                radius: 12,
                row_radius: 6,
            },
            Some(yaor_config::Profile::Macos) | None => Self {
                card_w: CARD_W,
                radius: RADIUS,
                row_radius: ROW_RADIUS,
            },
        }
    }
}
const PAD: i32 = 16;
const SEARCH_H: i32 = 44;
const HINT_H: i32 = 22;
/// Résultats visibles maximum (fenêtre de défilement autour de la
/// sélection) — 6 : la 7ᵉ chevauchait l'indice clavier (bande à
/// card.y+362, rangée jusqu'à +376 — revue 16/12/2026 LOW-13).
const MAX_VISIBLE: usize = 6;
/// Ombre — planche : `0 24 60 #000000A6`.
const SHADOW_BLUR: i32 = 60;
const SHADOW_OFFSET: i32 = 24;
const SHADOW_COLOR: u32 = 0xA6_00_00_00;

/// Bornes de la recherche de fichiers : la carte est interactive, la
/// visite s'arrête vite (latence bornée, pas d'index persistant à ce
/// palier).
const SEARCH_MAX_DEPTH: usize = 6;
const SEARCH_MAX_VISITED: usize = 20_000;
const SEARCH_MAX_HITS: usize = 12;

/// Un résultat fichier (nom + chemin affiché, planche : rangées nom +
/// chemin). `dir` = chemin du dossier parent AFFICHÉ (relatif à la racine
/// de recherche, ou « ~ ») ; `path` = chemin réel pour l'action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileHit {
    pub name: String,
    pub path: PathBuf,
    pub dir: String,
    pub is_dir: bool,
}

/// Un résultat, applications puis fichiers (ordre d'affichage).
#[derive(Debug, Clone)]
pub enum Hit {
    App(AppEntry),
    File(FileHit),
}

impl Hit {
    /// Le résultat est un dossier (ouvre l'explorateur / le terminal ici).
    pub fn is_folder(&self) -> bool {
        match self {
            Hit::App(_) => false,
            Hit::File(f) => f.is_dir,
        }
    }

    /// Chemin du dossier à ouvrir (dossier lui-même, ou parent d'un
    /// fichier) — action « Ouvrir » / « Afficher dans le dossier ».
    pub fn folder(&self) -> Option<&Path> {
        match self {
            Hit::App(_) => None,
            Hit::File(f) => {
                if f.is_dir {
                    Some(f.path.as_path())
                } else {
                    f.path.parent()
                }
            }
        }
    }
}

/// Ce que le binaire doit faire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Close,
    /// Lancer cette application puis fermer.
    Launch(AppEntry),
    /// Ouvrir ce dossier dans l'explorateur (rôle `files`) puis fermer.
    OpenFolder(PathBuf),
    /// « Ouvrir un terminal ici » (planche) : terminal (rôle `terminal`)
    /// dans ce dossier, puis fermer.
    Terminal(PathBuf),
}

/// État du Spotlight : catalogue d'applications + requête + fichiers
/// trouvés + sélection.
#[derive(Debug, Clone)]
pub struct Spotlight {
    pub apps: Vec<AppEntry>,
    pub files: Vec<FileHit>,
    pub query: String,
    pub selected: usize,
}

impl Spotlight {
    pub fn new(apps: Vec<AppEntry>) -> Spotlight {
        Spotlight {
            apps,
            files: Vec::new(),
            query: String::new(),
            selected: 0,
        }
    }

    /// Applications filtrées (sous-chaîne du nom, insensible à la casse).
    pub fn filtered(&self) -> Vec<&AppEntry> {
        yaor_assets::apps::filter(&self.apps, &self.query)
    }

    /// Résultats fusionnés : applications d'abord, puis fichiers (la
    /// sélection et les rangées parcourent cette liste).
    pub fn results(&self) -> Vec<Hit> {
        let mut v: Vec<Hit> = self
            .filtered()
            .into_iter()
            .map(|a| Hit::App(a.clone()))
            .collect();
        v.extend(self.files.iter().cloned().map(Hit::File));
        v
    }

    /// Le résultat sélectionné (si la liste n'est pas vide).
    pub fn selected_hit(&self) -> Option<Hit> {
        self.results()
            .into_iter()
            .nth(self.selected.min(self.results().len().saturating_sub(1)))
    }

    pub fn type_char(&mut self, c: char) {
        self.query.push(c);
        self.selected = 0;
    }

    pub fn backspace(&mut self) {
        self.query.pop();
        self.selected = 0;
    }

    pub fn next(&mut self) {
        let n = self.results().len();
        if n > 0 {
            self.selected = (self.selected + 1) % n;
        }
    }

    pub fn prev(&mut self) {
        let n = self.results().len();
        if n > 0 {
            self.selected = (self.selected + n - 1) % n;
        }
    }

    /// Entrée : ouvrir/lancer la sélection (fermer si aucun résultat).
    pub fn commit(&self) -> Outcome {
        let r = self.results();
        match r.get(self.selected.min(r.len().saturating_sub(1))) {
            None => Outcome::Close,
            Some(Hit::App(app)) => Outcome::Launch(app.clone()),
            Some(Hit::File(f)) => match f.folder_display() {
                Some(dir) => Outcome::OpenFolder(dir.to_path_buf()),
                None => Outcome::Close,
            },
        }
    }

    /// Mod+T sur la sélection : « Ouvrir un terminal ici » (planche) —
    /// uniquement sur un dossier (Sinon rien : pas de simulation).
    pub fn terminal_here(&self) -> Option<PathBuf> {
        match self.selected_hit() {
            Some(h) if h.is_folder() => h.folder().map(|p| p.to_path_buf()),
            _ => None,
        }
    }

    // --- mise en page ------------------------------------------------------------------

    /// Fenêtre de résultats visibles (début, fin exclue) autour de la
    /// sélection — la carte est fixe, la liste défile.
    fn visible_window(&self, count: usize) -> (usize, usize) {
        if count <= MAX_VISIBLE {
            return (0, count);
        }
        let start = self
            .selected
            .saturating_sub(MAX_VISIBLE / 2)
            .min(count - MAX_VISIBLE);
        (start, start + MAX_VISIBLE)
    }

    /// (carte, champ de recherche, rangées, indice) — coordonnées écran.
    pub fn layout(&self, sw: i32, sh: i32) -> (Rect, Rect, Vec<(usize, Rect)>, Rect) {
        self.layout_with(SpotStyle::for_profile(None), sw, sh)
    }

    /// Idem, pour le style du profil courant.
    pub fn layout_with(
        &self,
        style: SpotStyle,
        sw: i32,
        sh: i32,
    ) -> (Rect, Rect, Vec<(usize, Rect)>, Rect) {
        let card = Rect {
            x: (sw - style.card_w) / 2,
            y: (sh - CARD_H) / 2,
            w: style.card_w,
            h: CARD_H,
        };
        let search = Rect {
            x: card.x + PAD,
            y: card.y + PAD,
            w: card.w - 2 * PAD,
            h: SEARCH_H,
        };
        let n = self.results().len();
        let (a, b) = self.visible_window(n);
        let rows_y = search.y + search.h + 8;
        let rows = (a..b)
            .map(|i| {
                (
                    i,
                    Rect {
                        x: card.x + PAD,
                        y: rows_y + (i - a) as i32 * ROW_H,
                        w: card.w - 2 * PAD,
                        h: ROW_H,
                    },
                )
            })
            .collect();
        let hint = Rect {
            x: card.x + PAD,
            y: card.y + card.h - PAD - HINT_H,
            w: card.w - 2 * PAD,
            h: HINT_H,
        };
        (card, search, rows, hint)
    }

    /// Résultat sous le pointeur (`Err(true)` : dehors de la carte).
    pub fn hit(&self, sw: i32, sh: i32, x: i32, y: i32) -> Result<usize, bool> {
        self.hit_with(SpotStyle::for_profile(None), sw, sh, x, y)
    }

    /// Idem, pour le style du profil courant.
    pub fn hit_with(
        &self,
        style: SpotStyle,
        sw: i32,
        sh: i32,
        x: i32,
        y: i32,
    ) -> Result<usize, bool> {
        let (card, _, rows, _) = self.layout_with(style, sw, sh);
        let inside = |r: &Rect| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
        if !inside(&card) {
            return Err(true);
        }
        rows.iter()
            .find(|(_, r)| inside(r))
            .map(|(i, _)| *i)
            .ok_or(false)
    }

    // --- rendu ----------------------------------------------------------------------------

    pub fn paint(&self, p: &mut dyn Painter, th: &Theme, sw: i32, sh: i32) {
        self.paint_with(p, th, SpotStyle::for_profile(None), sw, sh)
    }

    /// Idem, pour le style du profil courant.
    pub fn paint_with(&self, p: &mut dyn Painter, th: &Theme, style: SpotStyle, sw: i32, sh: i32) {
        let (card, search, rows, hint) = self.layout_with(style, sw, sh);
        // Ombre (planche `0 24 60`), carte verre, liseré `#FFFFFF8C`.
        p.shadow(card, style.radius, SHADOW_BLUR, SHADOW_OFFSET, SHADOW_COLOR);
        p.glass(card, style.radius, th.surface_elevated);
        p.stroke_rrect(card, style.radius, 1, 0x8C_FFFF_FF);

        // Champ de recherche (rangée 44 · rayon 8) : loupe + requête /
        // invite (planche : « Essayez « maquettes » ou ⌘K » ; la mention
        // « ⌘K » est omise — le raccourci YAOR est Mod+Espace, connu du
        // bureau ; pas de raccourci simulé).
        p.fill_rrect(search, style.row_radius, th.surface_content);
        p.stroke_rrect(search, style.row_radius, 1, hairline(0x14));
        p.icon(
            Icon::Search,
            search.x + 12,
            search.y + (SEARCH_H - 16) / 2,
            16,
            th.text_muted,
        );
        let tx = search.x + 36;
        if self.query.is_empty() {
            p.text(
                "Essayez « maquettes »…",
                tx,
                search.y + (SEARCH_H - 14) / 2,
                12,
                Weight::Regular,
                th.text_muted,
            );
        } else {
            let q = fit_text(p, &self.query, (search.w - 44).max(1), 13, Weight::Regular);
            p.text(
                &q,
                tx,
                search.y + (SEARCH_H - 14) / 2,
                13,
                Weight::Regular,
                th.text_fg,
            );
        }

        let results = self.results();
        if results.is_empty() {
            // « Aucun résultat » (planche) — centré dans la zone de liste.
            let msg = if self.query.is_empty() {
                "Aucune application"
            } else {
                "Aucun résultat"
            };
            let w = p.text_width(msg, 13, Weight::Regular);
            let top = search.y + search.h + 8;
            let bottom = card.y + card.h - PAD - HINT_H;
            p.text(
                msg,
                card.x + (card.w - w) / 2,
                top + (bottom - top) / 2,
                13,
                Weight::Regular,
                th.text_gray,
            );
        }
        for (i, r) in &rows {
            let Some(hit) = results.get(*i) else { continue };
            let sel = *i == self.selected;
            if sel {
                // Sélection clavier : ambre 20 % (0x33) + filet (planche).
                p.fill_rrect(*r, style.row_radius, tint(th.accent, 0x33));
                p.stroke_rrect(*r, style.row_radius, 1, th.accent);
            }
            let (name, sub, fg, sub_fg) = match hit {
                Hit::App(app) => (
                    app.name.clone(),
                    "Application".to_string(),
                    th.text_fg,
                    th.text_muted,
                ),
                Hit::File(f) => {
                    let sub = if f.dir.is_empty() {
                        "~".to_string()
                    } else {
                        f.dir.clone()
                    };
                    (f.name.clone(), sub, th.text_fg, th.text_muted)
                }
            };
            // Rangée 44 : icône 28 à gauche, nom 13 px au-dessus, chemin
            // 10 px dessous (planche : résultats nom + chemin).
            match hit {
                Hit::App(app) => paint_app_icon(p, &app.id, r.x + 10, r.y + (ROW_H - 28) / 2, 28),
                Hit::File(f) => {
                    let icon = if f.is_dir {
                        Icon::Folder
                    } else {
                        Icon::Document
                    };
                    p.icon(
                        icon,
                        r.x + 14,
                        r.y + (ROW_H - 20) / 2,
                        20,
                        if sel { th.accent } else { th.text_muted },
                    );
                }
            }
            let tw = (r.w - 56).max(1);
            let name = fit_text(p, &name, tw, 13, Weight::Regular);
            p.text(&name, r.x + 48, r.y + 7, 13, Weight::Regular, fg);
            let sub = fit_text(p, &sub, tw, 10, Weight::Regular);
            p.text(&sub, r.x + 48, r.y + 25, 10, Weight::Regular, sub_fg);
        }

        // Indice clavier (planche : « ↩ Ouvrir · … · Échap »). « Ouvrir un
        // terminal ici » n'apparaît QUE sur un dossier sélectionné (règle
        // YAOR : pas de fonction simulée).
        p.text(
            "↩ Ouvrir · Échap fermer",
            hint.x,
            hint.y + (HINT_H - 12) / 2,
            11,
            Weight::Regular,
            th.text_muted,
        );
        if self.terminal_here().is_some() {
            const T: &str = "Mod+T : terminal ici";
            let w = p.text_width(T, 11, Weight::Regular);
            p.text(
                T,
                hint.x + hint.w - w,
                hint.y + (HINT_H - 12) / 2,
                11,
                Weight::Regular,
                th.text_muted,
            );
        }
    }
}

impl FileHit {
    /// Dossier à ouvrir pour l'action « Ouvrir » / « Afficher dans le
    /// dossier » : le dossier lui-même, ou le parent d'un fichier.
    fn folder_display(&self) -> Option<&Path> {
        if self.is_dir {
            Some(self.path.as_path())
        } else {
            self.path.parent()
        }
    }
}

/// Recherche de fichiers (palier 2) : parcours `root` en profondeur d'abord
/// (ordre alphabétique, déterministe), sous-chaîne insensible à la casse
/// sur le NOM, dossiers et fichiers confondus. Bornes : profondeur,
/// visites, résultats — la saisie reste fluide sans index persistant.
/// Les dossiers cachés (point) sont sautés (config, caches).
pub fn search_files(root: &Path, query: &str) -> Vec<FileHit> {
    if query.is_empty() {
        return Vec::new();
    }
    let needle = query.to_lowercase();
    let mut hits = Vec::new();
    let mut visited = 0usize;
    // Pile (chemin, profondeur) — LIFO mais chacun trié : ordre lisible.
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        if hits.len() >= SEARCH_MAX_HITS || visited >= SEARCH_MAX_VISITED {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            if hits.len() >= SEARCH_MAX_HITS || visited >= SEARCH_MAX_VISITED {
                break;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            visited += 1;
            let path = entry.path();
            let is_dir = path.is_dir();
            if name.to_lowercase().contains(&needle) {
                let display = path
                    .parent()
                    .and_then(|p| p.strip_prefix(root).ok())
                    .filter(|rel| !rel.as_os_str().is_empty())
                    .map_or_else(String::new, |rel| rel.to_string_lossy().into_owned());
                hits.push(FileHit {
                    name,
                    path: path.clone(),
                    dir: display,
                    is_dir,
                });
            }
            // On descend dans les dossiers (jamais dans les fichiers).
            if is_dir && depth + 1 < SEARCH_MAX_DEPTH {
                stack.push((path, depth + 1));
            }
        }
    }
    hits
}

/// Tuile d'une application : icône RÉELLE (freedesktop, via yaor-assets),
/// repli sur la tuile-glyphe (même motif que yaor-switcher).
fn paint_app_icon(p: &mut dyn Painter, app_id: &str, x: i32, y: i32, size: i32) {
    if let Some(img) = yaor_assets::app_icon(app_id, size.max(1) as u32) {
        p.image(x, y, img.w as i32, img.h as i32, &img.to_argb8888());
        return;
    }
    let style = app_style(app_id);
    p.tile(x, y, size, style, 0xFFFFFFFF);
}

#[cfg(test)]
mod tests {
    use super::*;
    use yaor_ui::{CpuPainter, Recorder, Translated};

    fn app(id: &str, name: &str) -> AppEntry {
        AppEntry {
            id: id.into(),
            name: name.into(),
            exec: id.into(),
            icon: None,
        }
    }

    fn catalog() -> Vec<AppEntry> {
        vec![
            app("firefox", "Firefox"),
            app("yaor-terminal", "Terminal"),
            app("yaor-settings", "Réglages"),
            app("yaor-explorer", "Explorateur"),
            app("vlc", "VLC"),
            app("gimp", "GIMP"),
            app("nautilus", "Nautilus"),
            app("thunderbird", "Thunderbird"),
        ]
    }

    /// `YAOR_PREVIEW_DIR=/tmp/x cargo test -p yaor-spotlight apercu` :
    /// carte Spotlight rendue (requête vide puis requête filtrée) pour la
    /// revue visuelle hors QEMU — même pattern que les autres clients
    /// YAOR (spotlight/palette étaient les seuls sans aperçu).
    #[test]
    fn apercu_spotlight() {
        let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") else {
            return;
        };
        let (sw, sh) = (1280, 800);
        let th = Theme::CANONIQUE;
        for (query, name) in [("", "spotlight"), ("ma", "spotlight-requete")] {
            let mut s = Spotlight::new(catalog());
            s.query = query.to_string();
            let (card, _, _, _) = s.layout(sw, sh);
            let surf = yaor_overlay::surface_for(card, (sw, sh));
            let mut buf = vec![0u8; (surf.w * surf.h * 4) as usize];
            {
                let mut cpu = CpuPainter::new_premul(&mut buf, surf.w, surf.h);
                let mut p = Translated::new(&mut cpu, -surf.x, -surf.y);
                s.paint(&mut p, &th, sw, sh);
            }
            let mid = (((surf.h / 2) as usize) * surf.w as usize + surf.w as usize / 2) * 4;
            assert_eq!(buf[mid + 3], 255, "{name} : carte peinte");
            std::fs::create_dir_all(&dir).unwrap();
            let mut out = format!("P6\n{} {}\n255\n", surf.w, surf.h).into_bytes();
            for px in buf.chunks_exact(4) {
                out.extend_from_slice(&[px[2], px[1], px[0]]);
            }
            std::fs::write(format!("{dir}/yaor-{name}.ppm"), out).unwrap();
        }
    }

    /// Arbre temporaire de test (nettoyé à la fin) :
    ///   racine/maquettes/ui-ux/tokens.md
    ///   racine/maquettes/yaor-cupertino.png
    ///   racine/.cache/maquettes-cache.md (dossier caché : sauté)
    ///   racine/docs/notes.txt
    struct TmpRoot(PathBuf);

    impl TmpRoot {
        fn new(tag: &str) -> TmpRoot {
            let p = std::env::temp_dir().join(format!(
                "yaor-spotlight-test-{}-{}",
                tag,
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(p.join("maquettes/ui-ux")).unwrap();
            std::fs::create_dir_all(p.join("docs")).unwrap();
            std::fs::create_dir_all(p.join(".cache")).unwrap();
            std::fs::write(p.join("maquettes/ui-ux/tokens.md"), b"").unwrap();
            std::fs::write(p.join("maquettes/yaor-cupertino.png"), b"").unwrap();
            std::fs::write(p.join(".cache/maquettes-cache.md"), b"").unwrap();
            std::fs::write(p.join("docs/notes.txt"), b"").unwrap();
            TmpRoot(p)
        }
    }

    impl Drop for TmpRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn filtre_sous_chaine_insensible_casse() {
        let mut s = Spotlight::new(catalog());
        assert_eq!(s.filtered().len(), 8, "requête vide : tout");
        s.type_char('r');
        // « Terminal », « Réglages », « Explorateur », « Thunderbird »…
        // (sous-chaîne « r »).
        assert!(s.filtered().iter().any(|a| a.id == "yaor-terminal"));
        assert!(s
            .filtered()
            .iter()
            .all(|a| a.name.to_lowercase().contains('r')));
        s.query = "fire".into();
        assert_eq!(s.filtered().len(), 1);
        assert_eq!(s.filtered()[0].id, "firefox");
    }

    #[test]
    fn recherche_fichiers_bornes_et_hidden() {
        let t = TmpRoot::new("search");
        let hits = search_files(&t.0, "maquettes");
        // Sous-chaîne sur le NOM : « maquettes » (dossier) matche ;
        // « yaor-cupertino.png » non. Le dossier caché est SAUTÉ
        // (.cache/maquettes-cache.md).
        assert!(hits.iter().any(|h| h.name == "maquettes" && h.is_dir));
        assert!(
            hits.iter()
                .all(|h| h.name.to_lowercase().contains("maquettes")),
            "sous-chaîne du nom"
        );
        assert!(
            hits.iter()
                .all(|h| !h.path.to_string_lossy().contains("/.cache/")),
            "dossiers cachés sautés"
        );
        // Le chemin affiché est relatif à la racine.
        let dir = hits.iter().find(|h| h.name == "maquettes").unwrap();
        assert_eq!(dir.dir, "", "dossier à la racine : chemin vide");
        // Requête vide : pas de fichiers (les apps seules répondent).
        assert!(search_files(&t.0, "").is_empty());
    }

    #[test]
    fn resultat_fichier_nom_plus_chemin() {
        let t = TmpRoot::new("hit");
        let mut s = Spotlight::new(catalog());
        s.query = "tokens".into();
        s.files = search_files(&t.0, &s.query);
        assert_eq!(s.files.len(), 1);
        assert_eq!(s.files[0].name, "tokens.md");
        assert_eq!(s.files[0].dir, "maquettes/ui-ux", "chemin affiché relatif");
        assert!(!s.files[0].is_dir);
        // Rangées fusionnées : fichier seul (aucune app « tokens »).
        assert_eq!(s.results().len(), 1);
        // Entrée sur un fichier : ouvre le dossier PARENT (rôle files).
        match s.commit() {
            Outcome::OpenFolder(p) => assert_eq!(p, t.0.join("maquettes/ui-ux")),
            o => panic!("attendu OpenFolder, reçu {o:?}"),
        }
        // Mod+T sur un fichier : rien (pas un dossier).
        assert!(s.terminal_here().is_none());
    }

    #[test]
    fn terminal_ici_sur_dossier() {
        let t = TmpRoot::new("term");
        let mut s = Spotlight::new(catalog());
        s.query = "maquettes".into();
        s.files = search_files(&t.0, &s.query);
        s.selected = s.results().len() - 1; // le dossier « maquettes »
        let dir = s
            .terminal_here()
            .expect("dossier sélectionné : terminal ici");
        assert!(dir.ends_with("maquettes"));
        // Entrée sur le dossier : l'ouvre dans l'explorateur.
        assert_eq!(s.commit(), Outcome::OpenFolder(dir));
    }

    #[test]
    fn navigation_sur_resultats_fusionnes() {
        let t = TmpRoot::new("nav");
        let mut s = Spotlight::new(catalog());
        // « r » : Terminal, Réglages, Thunderbird… matchent ; aucun fichier
        // « r » dans l'arbre de test — la fusion reste testable via le
        // cercle complet apps + fichiers.
        s.query = "r".into();
        s.files = search_files(&t.0, &s.query);
        let apps = s.filtered().len();
        assert!(apps > 0);
        // La navigation circule sur apps + fichiers.
        s.next();
        assert_eq!(s.selected, 1);
        for _ in 0..(apps + s.files.len()) {
            s.next();
        }
        assert_eq!(s.selected, 1, "cercle complet");
        // Commit sur une app : lancement.
        s.selected = 0;
        assert!(matches!(s.commit(), Outcome::Launch(_)));
        // Changement de requête = refresh côté binaire (refresh_files) :
        // les fichiers suivent la nouvelle requête.
        s.query = "zzz".into();
        s.files = search_files(&t.0, &s.query);
        assert_eq!(s.commit(), Outcome::Close, "aucun résultat : fermer");
    }

    #[test]
    fn fenetre_de_defilement_autour_de_la_selection() {
        let mut s = Spotlight::new(catalog());
        s.selected = 6;
        let (a, b) = s.visible_window(8);
        assert_eq!(b - a, 6, "MAX_VISIBLE");
        assert!(a <= 6 && 6 < b, "la sélection est dans la fenêtre");
        s.selected = 0;
        let (a, _) = s.visible_window(8);
        assert_eq!(a, 0, "en haut : depuis le début");
    }

    #[test]
    fn geometrie_carte_planche() {
        let s = Spotlight::new(catalog());
        let (card, search, rows, hint) = s.layout(1280, 720);
        assert_eq!(card.w, 640);
        assert_eq!(card.h, 400);
        assert_eq!(card.x, (1280 - 640) / 2, "centrée");
        assert_eq!(card.y, (720 - 400) / 2);
        assert_eq!(search.h, 44, "rangée 44");
        assert!(!rows.is_empty());
        assert_eq!(rows[0].1.h, 44);
        assert!(hint.y + hint.h <= card.y + card.h);
    }

    #[test]
    fn hit_carte_et_ranges() {
        let s = Spotlight::new(catalog());
        // Hors carte : Err(true).
        assert_eq!(s.hit(1280, 720, 10, 10), Err(true));
        // Première rangée : index 0.
        let (_, _, rows, _) = s.layout(1280, 720);
        let r = rows[0].1;
        assert_eq!(s.hit(1280, 720, r.x + 5, r.y + 5), Ok(0));
    }

    #[test]
    fn peinture_invite_etat_vide() {
        let th = Theme::CANONIQUE;
        let s = Spotlight::new(catalog());
        let mut rec = Recorder::new(640, 400);
        s.paint(&mut rec, &th, 640, 400);
        assert!(
            rec.texts().contains(&"Essayez « maquettes »…"),
            "invite de recherche (planche)"
        );
        // Sans résultat : « Aucun résultat » (planche).
        let mut s2 = Spotlight::new(catalog());
        s2.query = "zzz".into();
        let mut rec2 = Recorder::new(640, 400);
        s2.paint(&mut rec2, &th, 640, 400);
        assert!(rec2.texts().contains(&"Aucun résultat"), "état vide");
        assert!(
            rec2.texts().contains(&"↩ Ouvrir · Échap fermer"),
            "indice clavier"
        );
    }

    #[test]
    fn peinture_rangue_fichier_et_action_terminal() {
        let t = TmpRoot::new("paint");
        let th = Theme::CANONIQUE;
        let mut s = Spotlight::new(catalog());
        s.query = "tokens".into();
        s.files = search_files(&t.0, &s.query);
        let mut rec = Recorder::new(640, 400);
        s.paint(&mut rec, &th, 640, 400);
        let texts = rec.texts();
        assert!(texts.contains(&"tokens.md"), "nom du fichier");
        assert!(texts.contains(&"maquettes/ui-ux"), "chemin du fichier");
        assert!(
            !texts.iter().any(|t| t.contains("terminal ici")),
            "Mod+T masqué sur un fichier"
        );
        // Sur un dossier : l'action apparaît.
        let mut s2 = Spotlight::new(catalog());
        s2.query = "maquettes".into();
        s2.files = search_files(&t.0, &s2.query);
        s2.selected = s2.results().len() - 1;
        let mut rec2 = Recorder::new(640, 400);
        s2.paint(&mut rec2, &th, 640, 400);
        assert!(
            rec2.texts().iter().any(|t| t.contains("terminal ici")),
            "Mod+T visible sur un dossier"
        );
    }
}
