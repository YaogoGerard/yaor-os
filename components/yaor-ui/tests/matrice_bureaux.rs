//! Matrice de stabilité : chaque bureau (Classic, macOS, Tiling) × fond
//! d'écran (clair, sombre, absent) × Caméléon (auto/sombre/clair/éteint) ×
//! accessibilité (aucune, contraste, mouvement, transparence, tout).
//! Garanties : aucune panique, toutes les couleurs lisibles, texte lisible
//! (≥ 4.5:1, ≥ 7:1 en contraste renforcé), options d'accessibilité effectives.

use yaor_config::{chameleon::contrast, parse_color, DesktopConfig};
use yaor_ui::Theme;

fn assets() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../yaor-assets/assets")
}

#[test]
fn tous_les_bureaux_dans_toutes_les_configurations() {
    std::env::set_var("YAOR_CHAMELEON_CACHE", ""); // pas de cache disque
    let walls = [
        ("clair", assets().join("fond_ecran.png").to_string_lossy().into_owned()),
        ("sombre", assets().join("fond_ecran_sombre.png").to_string_lossy().into_owned()),
        ("absent", String::new()),
        ("inexistant", "/nulle/part.png".to_string()),
    ];
    let cham = [("on", "auto"), ("on", "dark"), ("on", "light"), ("off", "auto")];
    let access: [(&str, &str); 5] = [
        ("aucune", ""),
        ("contraste", "high_contrast = true"),
        ("mouvement", "reduce_motion = true"),
        ("transparence", "reduce_transparency = true"),
        ("tout", "high_contrast = true\nreduce_motion = true\nreduce_transparency = true\ncursor_scale = 2.0"),
    ];
    let mut n = 0;
    for profile in ["classic", "macos", "tiling"] {
        for (wname, wpath) in &walls {
            for (cen, cmode) in cham {
                for (aname, atoml) in access {
                    let toml = format!(
                        "[profile]\nname = \"{profile}\"\n[wallpaper]\npath = \"{wpath}\"\n[chameleon]\nenabled = {}\nmode = \"{cmode}\"\n[accessibility]\n{atoml}\n",
                        cen == "on"
                    );
                    let ctx = format!("{profile}/fond {wname}/caméléon {cen}-{cmode}/access {aname}");
                    let mut cfg = DesktopConfig::parse_str(&toml).unwrap_or_else(|e| panic!("{ctx}: {e}"));
                    cfg.resolve_chameleon();
                    cfg.resolve_accessibility();

                    // toutes les couleurs du thème sont valides
                    let t = &cfg.theme;
                    for (k, v) in [
                        ("panel_bg", &t.panel_bg), ("accent", &t.accent), ("text_fg", &t.text_fg),
                        ("text_gray", &t.text_gray), ("text_muted", &t.text_muted), ("surface", &t.surface),
                        ("separator", &t.separator), ("ok", &t.ok), ("warn", &t.warn), ("danger", &t.danger),
                    ] {
                        assert!(parse_color(v).is_some(), "{ctx}: {k} = {v:?} illisible");
                    }

                    // les profils produisent un thème sans panique, en chrome Win11 ou non
                    let prof = cfg.profile.name;
                    let th = Theme::theme_for(prof, &cfg.theme);
                    let _acr = Theme::acrylic_for(prof, &cfg.theme);

                    // lisibilité du texte principal sur le fond de panneau
                    let want: f64 = if atoml.contains("high_contrast") { 7.0 } else { 4.5 };
                    let r = contrast(th.text_fg, th.panel_bg);
                    // le thème Windows 11 d'usine (Caméléon éteint) est une palette figée
                    // hors périmètre des garanties ; il doit rester lisible (≥ 4.5).
                    assert!(r >= want.min(4.5) , "{ctx}: texte {r:.2}:1");
                    if cen == "on" || atoml.contains("high_contrast") {
                        assert!(r >= want, "{ctx}: texte {r:.2}:1 < {want}");
                    }

                    // options d'accessibilité effectives
                    if atoml.contains("reduce_motion") {
                        assert_eq!(cfg.theme.anim_ms, 0, "{ctx}");
                    }
                    if atoml.contains("reduce_transparency") || atoml.contains("high_contrast") {
                        assert_eq!(cfg.theme.style, "flat", "{ctx}");
                    }
                    n += 1;
                }
            }
        }
    }
    assert_eq!(n, 3 * 4 * 4 * 5);
}
