// yaor-ctl — commande de contrôle du bureau YAOR (v0.6 étape 3).
//
// Client wayland minimal : bind yaor_workspace_v1 (protocole privé du
// bureau, crate yaor-protocol) et requêtes d'espaces de travail du
// profil tiling. Aucun rendu, aucun toolkit — « un besoin = un
// fournisseur » : wayland-client direct, comme le panel parle sctk.
//
// Le compositor publie l'espace actif (event `current`) au bind puis à
// chaque bascule ; les requêtes hors bornes ou hors tiling sont des
// no-op côté compositor (mêmes gardes que les raccourcis clavier).
// Journal : préfixe « yaor-ctl: » (jetons QA courts, grep-ables).

use std::path::PathBuf;
use wayland_client::{
    protocol::wl_registry, Connection, Dispatch, Proxy, QueueHandle,
};

use yaor_protocol::workspace::client::yaor_workspace_v1::{
    Event as WorkspaceEvent, YaorWorkspaceV1,
};

const PROG: &str = "yaor-ctl";

/// État du client : le proxy espaces + le dernier espace actif reçu.
struct Ctl {
    ws: Option<YaorWorkspaceV1>,
    current: Option<u32>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Ctl {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        // Bind du global yaor_workspace_v1 à l'annonce (version 1).
        if let wl_registry::Event::Global { name, interface, version } = event {
            if interface == YaorWorkspaceV1::interface().name {
                let ws =
                    registry.bind::<YaorWorkspaceV1, (), Ctl>(name, version.min(1), qh, ());
                state.ws = Some(ws);
            }
        }
    }
}

impl Dispatch<YaorWorkspaceV1, ()> for Ctl {
    fn event(
        state: &mut Self,
        _proxy: &YaorWorkspaceV1,
        event: WorkspaceEvent,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // `current` : publié au bind puis à chaque bascule.
        if let WorkspaceEvent::Current { index } = event {
            state.current = Some(index);
        }
    }
}

fn usage() -> ! {
    eprintln!(
        "{PROG}: usage — yaor-ctl workspace | yaor-ctl workspace N | yaor-ctl send N | \
         yaor-ctl lock | \
         yaor-ctl profile set classic|macos|tiling | \
         yaor-ctl theme list | get [clé] | set <préset> | tune clé=valeur... | \
         yaor-ctl chameleon status | on | off | mode auto|dark|light | accent #RRGGBB|auto | \
         vibrance 0..1.5 | refresh | \
         yaor-ctl wallpaper set <image> | \
         yaor-ctl access status | contrast|motion|transparency|sticky on|off | cursor 1..3 | \
         yaor-ctl display list | set <écran> clé=valeur... | reset <écran>"
    );
    std::process::exit(2);
}

// ---------------------------------------------------------------------------
// Sous-commande `profile set` (v0.6 Caméléon) : le dialog « Profils de
// bureau » du panel écrit `[profile]` via cette commande. Écriture du
// desktop.toml SONDE par sonde (pas de writer toml : la réécriture
// complète écraserait les commentaires utilisateur) puis SIGHUP au
// compositor — qui recharge sa configuration et relaie le SIGHUP à ses
// enfants launcher (panel, dock, widget) ; les clients lancés hors
// launcher lisent le fichier à leur propre réveil.
// ---------------------------------------------------------------------------

/// Envoie SIGHUP au compositor (v0.7 : fonction partagée avec l'app
/// Réglages, `yaor_config::hup::notify_compositor`) et renvoie le nombre
/// de réveils réussis.
fn hup_compositor() -> usize {
    yaor_config::hup::notify_compositor()
}

/// Remplace (ou insère) `name = "<nouveau>"` dans la section
/// `[profile]` du desktop.toml, section créée en fin de fichier si
/// absente. Renvoie le texte écrit.
fn profile_section_name(text: &str, new: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut in_profile = false;
    let mut profile_seen = false;
    let mut pending = false; // [profile] ouvert, name pas encore posé
    let mut name_done = false;
    for line in text.lines() {
        if line.starts_with('[') {
            if pending && !name_done {
                // fin de la section sans name : insérer avant la suivante
                out.push(format!("name = \"{new}\""));
                name_done = true;
            }
            in_profile = line == "[profile]";
            if in_profile {
                profile_seen = true;
                pending = true;
            } else {
                pending = false;
            }
        } else if in_profile && line.starts_with("name") && !name_done {
            out.push(format!("name = \"{new}\""));
            name_done = true;
            continue;
        }
        out.push(line.to_string());
    }
    if !name_done {
        if !profile_seen {
            out.push("[profile]".to_string());
        }
        out.push(format!("name = \"{new}\""));
    }
    let mut content = out.join("\n");
    content.push('\n');
    content
}

/// `yaor-ctl profile set <nom>` : premier candidat de configuration
/// existant (sinon le premier candidat, créé), écriture, puis SIGHUP
/// aux compositors connus. Ne parle PAS au wayland : fonctionne même
/// si le compositor est hors service (le bureau rattrapera à son
/// prochain démarrage). Sortie 0 si la configuration est relue
/// correctement, sinon 1.
fn profile_set(new: &str) -> ! {
    if !matches!(new, "classic" | "macos" | "tiling") {
        eprintln!("{PROG}: profil inconnu : {new} (classic | macos | tiling)");
        std::process::exit(2);
    }
    let candidats = yaor_config::candidate_paths();
    let path = candidats
        .iter()
        .find(|p| p.exists())
        .or_else(|| candidats.first())
        .cloned()
        .unwrap_or_else(|| PathBuf::from("/root/.config/yaor/desktop.toml"));
    let ancien = std::fs::read_to_string(&path).unwrap_or_default();
    let content = profile_section_name(&ancien, new);
    if let Err(e) = std::fs::write(&path, &content) {
        eprintln!("{PROG}: écriture {} impossible : {e}", path.display());
        std::process::exit(1);
    }
    // Auto-contrôle : un desktop.toml casse-cul (indentation perdue,
    // guillemet manquant) ne doit jamais être publié — re-parse avant
    // de pousser le SIGHUP, sinon la relise viderait les défauts.
    match yaor_config::DesktopConfig::parse_str(&content) {
        Err(e) => {
            eprintln!("{PROG}: configuration invalide après écriture : {e}");
            std::fs::write(&path, &ancien).ok();
            std::process::exit(1);
        }
        Ok(cfg) => {
            // Le jeton QA attend le profil réel dans desktop.toml — pas
            // l'argument (garde contre une écriture partielle).
            let relu = cfg.profile.name.map(|p| p.as_str()).unwrap_or("aucun");
            if relu != new {
                eprintln!("{PROG}: profil relu « {relu} » ≠ demandé");
                std::fs::write(&path, &ancien).ok();
                std::process::exit(1);
            }
        }
    }
    let hups = hup_compositor();
    eprintln!(
        "{PROG}: profil : {new} pose ({}, hup {hups})",
        path.display()
    );
    std::process::exit(0);
}

// ---------------------------------------------------------------------------
// Sous-commande `theme` (v0.7 « Verre ») : présets et réglages du matériau.
// Même chemin d'écriture et même SIGHUP que `profile set` ; l'app Réglages
// appelle les mêmes fonctions de yaor-config (aucune logique propre).
//
//   yaor-ctl theme list                 présets (* = actif)
//   yaor-ctl theme get [clé]            valeurs du [theme] courant
//   yaor-ctl theme set glass-glacier    applique un préset complet
//   yaor-ctl theme tune glass_blur=30 accent=#5AB8FF
//
// Codes de sortie : 0 ok, 1 erreur d'écriture/relecture, 2 usage ou valeur
// refusée (jamais de repli silencieux : une couleur invalide est une erreur).
// ---------------------------------------------------------------------------

/// Écrit le nouveau desktop.toml (calculé par `f` depuis l'ancien), le
/// re-parse avant de réveiller le bureau, restaure l'ancien en cas d'échec.
fn theme_write(f: impl FnOnce(&str) -> Result<String, String>) -> ! {
    let path = yaor_config::edit::target_path();
    let ancien = std::fs::read_to_string(&path).unwrap_or_default();
    let nouveau = match f(&ancien) {
        Ok(n) => n,
        Err(e) => {
            eprintln!("{PROG}: thème refusé : {e}");
            std::process::exit(2);
        }
    };
    let cfg = match yaor_config::DesktopConfig::parse_str(&nouveau) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{PROG}: configuration invalide, rien écrit : {e}");
            std::process::exit(1);
        }
    };
    if let Err(e) = yaor_config::edit::write_atomic(&path, &nouveau) {
        eprintln!("{PROG}: écriture {} impossible : {e}", path.display());
        std::process::exit(1);
    }
    let hups = hup_compositor();
    eprintln!(
        "{PROG}: thème : {} pose ({}, style {}, hup {hups})",
        cfg.theme.name,
        path.display(),
        cfg.theme.style
    );
    std::process::exit(0);
}

/// `yaor-ctl chameleon …` : palette dérivée du fond d'écran.
fn chameleon_cmd(args: &[String]) -> ! {
    let one = |k: &'static str, v: &str| -> ! {
        let (k, v) = (k, v.to_string());
        theme_write(move |t| yaor_config::edit::chameleon_text(t, &[(k, v.as_str())]))
    };
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["status"] => {
            let (raw, _) = yaor_config::DesktopConfig::load_raw();
            let (cfg, src) = yaor_config::DesktopConfig::load();
            let c = &raw.chameleon;
            println!("enabled   = {}", c.enabled);
            println!("mode      = {}", c.mode);
            println!("accent    = {}", if c.accent.is_empty() { "auto (fond d'écran)" } else { &c.accent });
            println!("vibrance  = {:.2}", c.vibrance);
            println!("wallpaper = {}", cfg.wallpaper.path);
            if cfg.theme.is_chameleon() {
                let t = &cfg.theme;
                let light = yaor_config::parse_color(&t.panel_bg)
                    .map(|p| yaor_config::chameleon::luminance(p) > 0.4)
                    .unwrap_or(false);
                println!("résolu    = {}", if light { "clair" } else { "sombre" });
                for (n, v) in [("accent", &t.accent), ("panel_bg", &t.panel_bg), ("surface", &t.surface),
                               ("text_fg", &t.text_fg), ("text_gray", &t.text_gray), ("glass_tint", &t.glass_tint)] {
                    println!("  {n:<10} {v}");
                }
            } else {
                println!("résolu    = inactif (thème « {} » du fichier)", cfg.theme.name);
            }
            println!("source    = {}", src.map(|p| p.display().to_string()).unwrap_or_else(|| "défauts".into()));
            std::process::exit(0);
        }
        ["on"] => one("enabled", "on"),
        ["off"] => one("enabled", "off"),
        ["mode", m] => one("mode", m),
        ["accent", a] => one("accent", a),
        ["vibrance", v] => one("vibrance", v),
        ["refresh"] => {
            // Relit le fond d'écran : purge le cache d'analyse puis SIGHUP.
            if let Some(p) = std::env::var_os("XDG_CACHE_HOME")
                .map(std::path::PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))
            {
                let _ = std::fs::remove_file(p.join("yaor").join("chameleon.cache"));
            }
            eprintln!("{PROG}: caméléon rafraîchi (hup {})", hup_compositor());
            std::process::exit(0);
        }
        _ => usage(),
    }
}

/// `yaor-ctl access …` : accessibilité.
fn access_cmd(args: &[String]) -> ! {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let set = |k: &'static str, v: String| -> ! {
        theme_write(move |t| yaor_config::edit::accessibility_text(t, &[(k, v.as_str())]))
    };
    // « motion off » = réduire les animations (inversion pour le sens courant)
    let inv = |v: &str| match v {
        "on" => "off".to_string(),
        "off" => "on".to_string(),
        o => o.to_string(),
    };
    match a.as_slice() {
        ["status"] => {
            let (raw, _) = yaor_config::DesktopConfig::load_raw();
            let c = &raw.accessibility;
            let onoff = |b: bool| if b { "actif" } else { "inactif" };
            println!("contraste renforcé   : {}", onoff(c.high_contrast));
            println!("animations réduites  : {}", onoff(c.reduce_motion));
            println!("transparence réduite : {}", onoff(c.reduce_transparency));
            println!("touches rémanentes   : {}", onoff(c.sticky_keys));
            println!("pointeur             : x{:.2}", c.cursor_scale_clamped());
            std::process::exit(0);
        }
        ["contrast", v] => set("high_contrast", v.to_string()),
        ["motion", v] => set("reduce_motion", inv(v)),
        ["transparency", v] => set("reduce_transparency", inv(v)),
        ["sticky", v] => set("sticky_keys", v.to_string()),
        ["cursor", v] => set("cursor_scale", v.to_string()),
        _ => usage(),
    }
}

/// `yaor-ctl display …` : configuration des écrans (`[output.NOM]`).
fn display_cmd(args: &[String]) -> ! {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["list"] => {
            let (cfg, _) = yaor_config::DesktopConfig::load_raw();
            if cfg.output.is_empty() {
                println!("(aucun écran configuré : modes préférés, placement automatique)");
            }
            for (n, o) in &cfg.output {
                println!(
                    "{n}: {} scale={} mode={} position={} transform={}{}{}",
                    if o.enabled { "actif" } else { "éteint" },
                    o.scale_clamped(),
                    if o.mode.is_empty() { "préféré" } else { &o.mode },
                    if o.position.is_empty() { "auto" } else { &o.position },
                    o.transform,
                    if o.primary { " principal" } else { "" },
                    if o.vrr { " vrr" } else { "" },
                );
                for p in o.problems() {
                    println!("  ⚠ {p}");
                }
            }
            std::process::exit(0);
        }
        ["set", name, rest @ ..] if !rest.is_empty() => {
            let pairs: Vec<(String, String)> = rest
                .iter()
                .map(|kv| match kv.split_once('=') {
                    Some((k, v)) => (k.to_string(), v.to_string()),
                    None => {
                        eprintln!("{PROG}: « {kv} » : clé=valeur attendu");
                        std::process::exit(2);
                    }
                })
                .collect();
            let name = name.to_string();
            theme_write(move |t| {
                let p: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
                yaor_config::edit::output_text(t, &name, &p)
            })
        }
        ["reset", name] => {
            let name = name.to_string();
            theme_write(move |t| {
                if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                    return Err(format!("nom d'écran invalide « {name} »"));
                }
                Ok(yaor_config::edit::remove_section(t, &format!("output.{name}")))
            })
        }
        _ => usage(),
    }
}

/// `yaor-ctl wallpaper set <image>` : vérifie que l'image se décode, écrit
/// `[wallpaper] path` et réveille le bureau (le Caméléon suit l'image).
fn wallpaper_cmd(args: &[String]) -> ! {
    let [verb, path] = args else { usage() };
    if verb != "set" {
        usage();
    }
    let abs = std::fs::canonicalize(path).unwrap_or_else(|e| {
        eprintln!("{PROG}: fond d'écran introuvable ({path}) : {e}");
        std::process::exit(2);
    });
    if yaor_assets::load_image(&abs).is_none() {
        eprintln!("{PROG}: image illisible (PNG/JPEG attendu) : {}", abs.display());
        std::process::exit(2);
    }
    let abs = abs.display().to_string();
    theme_write(move |t| Ok(yaor_config::edit::set_keys(t, "wallpaper", &[("path", yaor_config::edit::q(&abs))])))
}

fn theme_cmd(args: &[String]) -> ! {
    use yaor_config::presets;
    let theme = yaor_config::DesktopConfig::load().0.theme;
    match args.first().map(String::as_str) {
        Some("list") if args.len() == 1 => {
            for n in presets::NAMES {
                let mark = if *n == theme.name { "*" } else { " " };
                println!("{mark} {n}\t{}", presets::label(n));
            }
            std::process::exit(0);
        }
        Some("get") if args.len() <= 2 => {
            match args.get(1) {
                None => {
                    println!("name = {}", theme.name);
                    for k in presets::TUNABLE {
                        println!("{k} = {}", presets::get_key(&theme, k).unwrap_or_default());
                    }
                }
                Some(k) => match presets::get_key(&theme, k) {
                    Some(v) => println!("{v}"),
                    None => {
                        eprintln!("{PROG}: clé inconnue : {k}");
                        std::process::exit(2);
                    }
                },
            }
            std::process::exit(0);
        }
        Some("set") if args.len() == 2 => {
            let nom = args[1].clone();
            theme_write(move |t| {
                presets::apply_to_text(t, &nom).ok_or_else(|| {
                    format!("préset inconnu : {nom} ({})", presets::NAMES.join(" | "))
                })
            })
        }
        Some("tune") if args.len() >= 2 => {
            let mut pairs: Vec<(String, String)> = Vec::new();
            for a in &args[1..] {
                match a.split_once('=') {
                    Some((k, v)) => pairs.push((k.trim().to_string(), v.trim().to_string())),
                    None => {
                        eprintln!("{PROG}: attendu clé=valeur, reçu : {a}");
                        std::process::exit(2);
                    }
                }
            }
            theme_write(move |t| {
                let refs: Vec<(&str, &str)> =
                    pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
                presets::tune_text(t, &refs)
            })
        }
        _ => usage(),
    }
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        usage();
    }
    // Sous-commande `profile set` (v0.6 Caméléon) : écriture du
    // desktop.toml + SIGHUP au compositor (sans wayland — utilise
    // yaor-config pour la même résolution de chemin que le bureau).
    if args[0] == "profile" {
        if args.len() == 3 && args[1] == "set" {
            profile_set(&args[2]);
        }
        usage();
    }
    if args[0] == "theme" {
        theme_cmd(&args[1..]);
    }
    if args[0] == "chameleon" {
        chameleon_cmd(&args[1..]);
    }
    if args[0] == "access" {
        access_cmd(&args[1..]);
    }
    if args[0] == "display" {
        display_cmd(&args[1..]);
    }
    if args[0] == "wallpaper" {
        wallpaper_cmd(&args[1..]);
    }
    // Verrouillage de session (lot J3) : fichier trigger
    // ($XDG_RUNTIME_DIR/yaor-lock-trigger) + SIGHUP au compositor. Le
    // fichier EST le canal — le compositor le consomme à son réveil
    // (pas besoin de connaître la socket de session ni le bus D-Bus).
    if args[0] == "lock" {
        if args.len() != 1 {
            usage();
        }
        let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
        let trigger = std::path::Path::new(&dir).join("yaor-lock-trigger");
        if let Err(e) = std::fs::write(&trigger, b"lock\n") {
            eprintln!("{PROG}: demande de verrouillage impossible ({}): {e}", trigger.display());
            return std::process::ExitCode::FAILURE;
        }
        let hups = hup_compositor();
        if hups == 0 {
            eprintln!("{PROG}: aucun compositor réveillé — demande laissée en attente");
        }
        eprintln!("{PROG}: verrouillage demandé (hup {hups})");
        return std::process::ExitCode::SUCCESS;
    }
    // Index d'espace demandé (base 0) : None = simple consultation.
    let (request, index): (Option<&str>, Option<u32>) = match args[0].as_str() {
        "workspace" if args.len() == 1 => (None, None),
        "workspace" if args.len() == 2 => (Some("switch"), parse_index(&args[1])),
        "send" if args.len() == 2 => (Some("send_focused"), parse_index(&args[1])),
        _ => usage(),
    };

    let conn = match Connection::connect_to_env() {
        Ok(conn) => conn,
        Err(e) => {
            eprintln!("{PROG}: connexion au compositor impossible : {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let mut queue = conn.new_event_queue::<Ctl>();
    let qh = queue.handle();
    let mut state = Ctl {
        ws: None,
        current: None,
    };
    // Registre : les Global arrivent au roundtrip (bind inclus).
    conn.display().get_registry(&qh, ());
    if let Err(e) = queue.roundtrip(&mut state) {
        eprintln!("{PROG}: registre inaccessible : {e}");
        return std::process::ExitCode::FAILURE;
    }
    let Some(ws) = state.ws.clone() else {
        eprintln!("{PROG}: yaor_workspace_v1 absent (compositor ancien ou hors session)");
        return std::process::ExitCode::FAILURE;
    };

    match (request, index) {
        (None, _) => {
            // Consultation : le bind est parti au premier roundtrip,
            // l'état publié au bind revient au SECOND (aller-retour de
            // plus — sinon « aucun état reçu » à coup sûr).
            let _ = queue.roundtrip(&mut state);
            match state.current {
                Some(idx) => {
                    println!("{PROG}: espace actif : {}", idx + 1);
                    std::process::ExitCode::SUCCESS
                }
                None => {
                    eprintln!("{PROG}: aucun état reçu");
                    std::process::ExitCode::FAILURE
                }
            }
        }
        (Some(req), Some(idx)) => {
            if req == "switch" {
                ws.switch(idx);
            } else {
                ws.send_focused(idx);
            }
            // Roundtrip : la requête part, l'éventuel `current` de
            // bascule revient (no-op côté compositor : rien ne revient,
            // l'état affiché reste celui du bind).
            let _ = queue.roundtrip(&mut state);
            match state.current {
                Some(cur) => {
                    println!("{PROG}: espace actif : {}", cur + 1);
                    std::process::ExitCode::SUCCESS
                }
                None => std::process::ExitCode::SUCCESS,
            }
        }
        (Some(_), None) => usage(),
    }
}

/// Parse « N » (1-5, base utilisateur) → indice base 0. Rejet silencieux
/// (None) : la requête partira avec un hors-borne et le compositor
/// l'ignorera — mais autant ne rien envoyer.
fn parse_index(s: &str) -> Option<u32> {
    s.parse::<u32>().ok().filter(|n| (1..=5).contains(n)).map(|n| n - 1)
}
