use yaor_config::{chameleon, DesktopConfig};

static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn asset(n: &str) -> String {
    format!("{}/../yaor-assets/assets/{n}", env!("CARGO_MANIFEST_DIR"))
}

fn resolved(wall: &str, mode: &str) -> DesktopConfig {
    std::env::set_var("YAOR_CHAMELEON_CACHE", "");
    let mut cfg = DesktopConfig::parse_str(&format!(
        "[wallpaper]\npath = \"{wall}\"\n[chameleon]\nmode = \"{mode}\"\n"
    ))
    .unwrap();
    cfg.resolve_chameleon();
    cfg
}

#[test]
fn fonds_reels_donnent_une_palette_lisible() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    for w in ["fond_ecran.png", "fond_ecran_sombre.png"] {
        for mode in ["auto", "dark", "light"] {
            let cfg = resolved(&asset(w), mode);
            assert!(cfg.theme.is_chameleon());
            let c = |s: &str| yaor_config::parse_color(s).unwrap();
            assert!(chameleon::contrast(c(&cfg.theme.text_fg), c(&cfg.theme.panel_bg)) >= 7.0, "{w} {mode}");
            assert!(chameleon::contrast(c(&cfg.theme.accent), c(&cfg.theme.panel_bg)) >= 4.5);
            println!("{w:22} {mode:5} accent {} panel {} fg {}", cfg.theme.accent, cfg.theme.panel_bg, cfg.theme.text_fg);
        }
    }
}

#[test]
fn desactive_ne_touche_pas_le_theme() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut cfg = DesktopConfig::parse_str("[chameleon]\nenabled = false\n").unwrap();
    let avant = cfg.theme.clone();
    cfg.resolve_chameleon();
    assert_eq!(cfg.theme, avant);
    assert!(!cfg.theme.is_chameleon());
}

#[test]
fn fond_absent_replie_sans_planter() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let cfg = resolved("/inexistant/x.png", "auto");
    assert!(cfg.theme.is_chameleon());
}

#[test]
fn win11_chrome_cede_au_chameleon() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut cfg = DesktopConfig::parse_str("[profile]\nname = \"classic\"\n[chameleon]\nenabled = false\n").unwrap();
    assert!(cfg.win11_chrome());
    cfg.chameleon.enabled = true;
    cfg.resolve_chameleon();
    assert!(!cfg.win11_chrome());
}

#[test]
fn cache_disque_relu_identique() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("yaor-cham-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let cache = dir.join("c.cache");
    std::env::set_var("YAOR_CHAMELEON_CACHE", &cache);
    let p = asset("fond_ecran.png");
    let a = yaor_config::wallpaper_analysis(&p);
    assert!(cache.exists());
    let b = yaor_config::wallpaper_analysis(&p);
    assert!((a.hue - b.hue).abs() < 0.01 && a.colorful == b.colorful);
    std::env::set_var("YAOR_CHAMELEON_CACHE", "");
    let _ = std::fs::remove_dir_all(dir);
}
