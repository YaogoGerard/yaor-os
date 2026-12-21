// launcher — lancement des surfaces du bureau par le profil (jalon v0.6).
//
// Le compositor lance lui-même les clients du shell selon le profil
// élu (desktop.toml [profile] name) : le panel (barre supérieure —
// menu + taskbar/indicateurs selon le profil), le dock et le widget
// système (profil macOS-like seul). Le changement de profil (SIGHUP)
// réconcilie : dock et widget lancés en entrant dans macOS-like,
// terminés en sortant ; le panel reste voulu des trois profils.
//
// Porte QA : `YAOR_SHELL_AUTOSTART=0` désactive tout — les harnais
// gardent la main sur leurs propres instances (une barre en double
// ferait deux surfaces layer-shell, deux zones exclusives et des
// mesures de pixels fausses). Sans la variable (image réelle), les
// surfaces du profil sont lancées à l'ouverture de session.
//
// Les enfants héritent du stdio du compositor (leurs jetons
// « yaor-panel: » / « yaor-dock: » tombent donc dans le même journal)
// et reçoivent WAYLAND_DISPLAY/XDG_RUNTIME_DIR posés depuis la socket
// du compositor — le même export explicite que les harnais.
// Terminaison : SIGTERM au démontage, avant le retrait de la socket
// (les clients voient leur siège s'éteindre, pas une socket morte).

use std::ffi::OsString;
use std::process::Child;
use std::process::Command;

use yaor_config::Profile;

/// État du lanceur : les clients du shell en cours, avec le programme
/// qui les tient (une surcharge de profil peut changer le programme —
/// le lanceur arrête alors l'ancien et démarre le nouveau, sans doublon).
#[derive(Default)]
pub struct Launcher {
    bar: Option<(String, Child)>,
    notifications: Option<(String, Child)>,
    dock: Option<(String, Child)>,
    widget: Option<(String, Child)>,
    desktop: Option<(String, Child)>,
    /// Agent d'authentification polkit (lot J1, ADR-035) : démon de
    /// session **infrastructure** — programme fixe (pas un rôle
    /// `[clients]` surchargeable : rien à substituer, l'agent est le
    /// seul contrat d'authentification graphique du bureau).
    agent: Option<(String, Child)>,
    /// Client de verrouillage (lot J3) : `yaor-lock` (ext-session-lock-
    /// v1), lancé par les déclencheurs (raccourci, `yaor-ctl lock`,
    /// inactivité). Slot dédié — les déclencheurs peuvent se succéder
    /// sans doublonner le client (le vivant n'est pas relancé).
    lock: Option<(String, Child)>,
    /// Écran de connexion (lot J3) : `yaor-greeter`, seul client du
    /// mode greeter (`YAOR_GREETER=1` — drapeau `/etc/yaor/greeter`
    /// posé par le script `yaor-session`). Tant que le fichier done
    /// (`$XDG_RUNTIME_DIR/yaor-greeter-done`) n'existe pas, c'est lui
    /// la porte d'entrée de la session ; il est relancé s'il meurt sans
    /// l'avoir posé.
    greeter: Option<(String, Child)>,
    /// Outils lancés par raccourci (lanceur, centre, sélecteur) : suivis
    /// seulement pour être récoltés (pas de zombies).
    tools: Vec<Child>,
}

/// Mode greeter en attente (lot J3) ? `YAOR_GREETER=1` (exporté par le
/// script `yaor-session` quand `/etc/yaor/greeter` existe) ET le
/// fichier done du greeter absent : `yaor-greeter` est le seul client
/// à lancer. Le succès du greeter pose le fichier done puis réveille le
/// compositor (SIGHUP) — la réconciliation suivante sort du mode et
/// lance les slots normaux.
fn greeter_pending() -> bool {
    if !std::env::var("YAOR_GREETER").map(|v| v == "1").unwrap_or(false) {
        return false;
    }
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    !std::path::Path::new(&dir).join("yaor-greeter-done").exists()
}

/// Autostart actif ? Défaut ON (l'image réelle lance le shell du
/// profil) ; `YAOR_SHELL_AUTOSTART=0` le coupe — autre chose que « 0 »
/// ou l'absence de la variable laissent le lancement actif.
fn enabled() -> bool {
    match std::env::var("YAOR_SHELL_AUTOSTART") {
        Ok(v) => v != "0",
        Err(_) => true,
    }
}

impl Launcher {
    /// Premier lancement (à l'ouverture de session — sortie primaire
    /// déjà configurée : les surfaces layer-shell trouvent une cible).
    pub fn start(&mut self, socket_name: &Option<OsString>) {
        if !enabled() {
            tracing::info!("launcher : autostart désactivé (YAOR_SHELL_AUTOSTART=0)");
            return;
        }
        self.spawn_step(socket_name, None);
    }

    /// Réconciliation au changement de profil (SIGHUP) — l'ancien
    /// profil sert à décider l'arrêt du dock (exit macOS-like).
    pub fn reconcile(&mut self, socket_name: &Option<OsString>, avant: Option<Profile>) {
        if !enabled() {
            return;
        }
        self.spawn_step(socket_name, avant);
    }

    /// Transmission du SIGHUP aux enfants (v0.6, leçon QA t-yaor-
    /// launcher : le compositor recharge sa configuration au SIGHUP,
    /// mais le panel et le dock ne le sauraient pas tous seuls — ils
    /// gardaient leur config d'origine : taskbar figée dans le profil
    /// macos, indicateurs d'espaces absents en tiling). Cascade :
    /// d'abord le panel (les deux profils), puis le dock — chacun
    /// relit desktop.toml et se remasque/remasque selon le profil
    /// élu ; les surfaces layer-shell masquées reviennnent de la
    /// même façon qu'au SIGHUP direct des harnais.
    pub fn sighup_children(&mut self) {
        for (name, slot) in [
            ("bar", &mut self.bar),
            ("notifications", &mut self.notifications),
            ("dock", &mut self.dock),
            ("widget", &mut self.widget),
            ("desktop", &mut self.desktop),
        ] {
            if let Some((_, child)) = slot.as_mut() {
                // SIGHUP = rechargement, pas terminaison.
                let r = unsafe { libc::kill(child.id() as libc::c_int, libc::SIGHUP) };
                if r == 0 {
                    tracing::info!("launcher : SIGHUP transmis au {name}");
                } else {
                    tracing::warn!("launcher : SIGHUP au {name} : errno {r}");
                }
            }
        }
    }

    /// Lance le client de verrouillage (lot J3) : slot dédié `yaor-lock`
    /// — un verrou déjà en cours (processus vivant) n'est pas doublonné,
    /// quels que soient le déclencheur (raccourci, `yaor-ctl lock`,
    /// inactivité). Indépendant de `enabled()` : verrouiller est une
    /// demande de l'utilisateur, pas de l'autostart.
    pub fn spawn_lock(&mut self, socket_name: &Option<OsString>) {
        let config = crate::config::get();
        let label = config.profile.name.map_or("aucun", Profile::as_str);
        reconcile_slot(&mut self.lock, "yaor-lock", socket_name, "verrou", label);
    }

    /// Arrête le client de verrouillage (lot J3 — déverrouillage
    /// d'urgence) : ses surfaces de verrou mourront avec lui. Le slot
    /// est libéré (le prochain verrou lancera un client neuf).
    pub fn kill_lock(&mut self) {
        if let Some((program, child)) = self.lock.as_mut() {
            terminate_child(child);
            tracing::info!("launcher : verrou ({program}) arrêté (déverrouillage d'urgence)");
        }
        self.lock = None;
    }

    /// Le client de verrou est-il mort ? (lot J3 — garde anti-session
    /// bloquée, appelé seulement quand la session est verrouillée.)
    /// Smithay ne déverrouille pas un client mort verrouillé : sans
    /// cette garde, un client de verrou qui crasherait laisserait la
    /// session verrouillée sans issue (le raccourci d'urgence en est
    /// la porte manuelle). Slot vide OU processus terminé : mort.
    /// (Verrouillé ⇒ un verrou a été demandé ⇒ le slot a été posé ;
    /// s'il est vide, le processus a été récolté — mort.)
    pub fn lock_child_gone(&mut self) -> bool {
        match self.lock.as_mut() {
            None => true,
            Some((_, child)) => matches!(child.try_wait(), Ok(Some(_))),
        }
    }

    fn spawn_step(&mut self, socket_name: &Option<OsString>, _avant: Option<Profile>) {
        // Le profil reste l'autorité (quels rôles existent) ; la section
        // [clients] choisit le programme qui tient chaque rôle et peut le
        // surcharger par profil.
        let config = crate::config::get();
        let profile = config.profile.name;
        let label = profile.map_or("aucun", Profile::as_str);
        let clients = config.clients.for_profile(profile);

        // Mode greeter (lot J3) : `yaor-greeter` est le SEUL client tant
        // que l'authentification n'a pas réussi (fichier done absent).
        // Les slots du bureau ne sont pas lancés — l'écran de connexion
        // porte la session entière.
        if greeter_pending() {
            reconcile_slot(&mut self.greeter, "yaor-greeter", socket_name, "greeter", label);
            return;
        }
        // Sortie du mode greeter (fichier done posé par le succès) : le
        // greeter est normalement déjà mort — garde : s'il vit encore
        // (délai entre le fichier done et sa sortie), il est arrêté.
        if let Some((program, child)) = self.greeter.as_mut() {
            if matches!(child.try_wait(), Ok(None)) {
                terminate_child(child);
                tracing::info!("launcher : greeter ({program}) arrêté (session ouverte)");
            }
            self.greeter = None;
        }

        // Barre supérieure : voulue des trois profils.
        reconcile_slot(&mut self.bar, &clients.bar, socket_name, "bar", label);

        // Démon de notifications : voulu des trois profils.
        reconcile_slot(
            &mut self.notifications,
            &clients.notifications,
            socket_name,
            "notifications",
            label,
        );

        // Dock : profil macOS-like seul (les profils flottants classiques
        // et le tiling n'en veulent pas — le rôle reste piloté par le
        // profil, seul le programme vient de la configuration).
        let dock = match profile {
            Some(Profile::Macos) => clients.dock.as_str(),
            _ => "",
        };
        reconcile_slot(&mut self.dock, dock, socket_name, "dock", label);

        // Widget système : même profil (jetons « Widget Système » du
        // macOS-like) et `[widget] visible` — faux : le rôle est éteint,
        // aucune instance cachée ne tourne.
        let widget = match profile {
            Some(Profile::Macos) if config.widget.visible => clients.widget.as_str(),
            _ => "",
        };
        reconcile_slot(&mut self.widget, widget, socket_name, "widget", label);

        // Icônes du bureau : profil Classique seul (maquette `classique/07`
        // — trois raccourcis ; les planches macOS-like et Tiling n'en ont
        // pas). Le rôle reste piloté par le profil, seul le programme vient
        // de la configuration.
        let desktop = match profile {
            Some(Profile::Classic) => clients.desktop.as_str(),
            _ => "",
        };
        reconcile_slot(&mut self.desktop, desktop, socket_name, "desktop", label);

        // Agent polkit : voulu des trois profils (programme fixe —
        // infrastructure, pas un rôle surchargeable). L'agent hérite de
        // l'environnement de session (XDG_SESSION_ID pour son sujet
        // D-Bus, WAYLAND_DISPLAY/XDG_RUNTIME_DIR pour son dialogue
        // d'invite) et s'enregistre auprès de polkitd (bus système).
        reconcile_slot(&mut self.agent, "yaor-polkit-agent", socket_name, "agent", label);
    }

    /// Récolte périodique des enfants du shell (leçon QA ashell 07/12) :
    /// un client qui meurt laissait un zombie — `try_wait` n'était appelé
    /// qu'à la réconciliation, et la barre restait « présente » dans le
    /// slot sans exister. Ici : constat de mort, journalisation, libération
    /// du slot (le prochain SIGHUP/reconcile relancera le rôle proprement).
    /// Pas de relance automatique : une barre qui crasherait en boucle
    /// resterait maîtresse de son rythme, pas un respawn silencieux.
    pub fn reap(&mut self, socket_name: &Option<OsString>) {
        for (role, slot) in [
            ("bar", &mut self.bar),
            ("notifications", &mut self.notifications),
            ("dock", &mut self.dock),
            ("widget", &mut self.widget),
            ("desktop", &mut self.desktop),
            ("agent", &mut self.agent),
        ] {
            let Some((program, child)) = slot.as_mut() else {
                continue;
            };
            match child.try_wait() {
                Ok(Some(status)) => {
                    tracing::warn!(
                        "launcher : {role} ({program}) terminé ({status}) — slot libéré"
                    );
                    *slot = None;
                }
                Ok(None) => {}
                Err(err) => tracing::warn!("launcher : try_wait {role} : {err}"),
            }
        }
        // Verrou (lot J3) : mort normal (déverrouillage réussi — sortie
        // propre) comme anormal, le slot est libéré ; le prochain
        // déclencheur lancera un client neuf. Journalisé en info : la
        // fin d'un verrou est un succès, pas une anomalie.
        if let Some((program, child)) = self.lock.as_mut() {
            match child.try_wait() {
                Ok(Some(status)) => {
                    tracing::info!("launcher : verrou ({program}) terminé ({status}) — slot libéré");
                    self.lock = None;
                }
                Ok(None) => {}
                Err(err) => tracing::warn!("launcher : try_wait verrou : {err}"),
            }
        }
        // Greeter (lot J3) : mort sans fichier done (échec, annulation,
        // crash) → relancé tant que le mode greeter est en attente —
        // l'authentification reste la porte d'entrée de la session.
        // Mort APRÈS le succès → slot libéré, la réconciliation du
        // SIGHUP du greeter lance le bureau normal.
        if let Some((program, child)) = self.greeter.as_mut() {
            match child.try_wait() {
                Ok(Some(status)) => {
                    tracing::info!("launcher : greeter ({program}) terminé ({status})");
                    self.greeter = None;
                }
                Ok(None) => {}
                Err(err) => tracing::warn!("launcher : try_wait greeter : {err}"),
            }
        }
        if greeter_pending() {
            let config = crate::config::get();
            let label = config.profile.name.map_or("aucun", Profile::as_str);
            reconcile_slot(&mut self.greeter, "yaor-greeter", socket_name, "greeter", label);
        }
    }

    /// Terminaison des enfants (démontage — avant le retrait de la
    /// socket : les clients voient leur siège s'éteindre, pas une socket
    /// morte).
    pub fn shutdown(&mut self) {
        for (role, slot) in [
            ("bar", &mut self.bar),
            ("notifications", &mut self.notifications),
            ("dock", &mut self.dock),
            ("widget", &mut self.widget),
            ("desktop", &mut self.desktop),
            ("agent", &mut self.agent),
            ("verrou", &mut self.lock),
            ("greeter", &mut self.greeter),
        ] {
            if let Some((_, child)) = slot.as_mut() {
                terminate_child(child);
                tracing::info!("launcher : {role} arrêté (démontage)");
            }
            *slot = None;
        }
        for child in self.tools.iter_mut() {
            terminate_child(child);
        }
        self.tools.clear();
    }

    /// Lance un outil de bureau (v0.7) à la demande d'un raccourci. Les
    /// outils se protègent seuls contre le double lancement (instance
    /// unique) ; ici on récolte seulement les processus terminés.
    pub fn spawn_tool(&mut self, socket_name: &Option<OsString>, program: &str, args: &[&str]) {
        self.tools.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
        let Some(socket_name) = socket_name else {
            return;
        };
        let runtime_dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
        match Command::new(format!("/usr/bin/{program}"))
            .args(args)
            .env("WAYLAND_DISPLAY", socket_name)
            .env("XDG_RUNTIME_DIR", runtime_dir)
            .spawn()
        {
            Ok(child) => {
                tracing::info!("launcher : outil lancé : {program} {}", args.join(" "));
                self.tools.push(child);
            }
            Err(err) => tracing::warn!("launcher : lancement de {program} impossible : {err}"),
        }
    }
}

fn terminate_child(child: &mut Child) {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }
    // Arrêt gracieux par SIGTERM (permet le retrait des surfaces et le flush).
    unsafe {
        libc::kill(child.id() as libc::c_int, libc::SIGTERM);
    }
    let _ = child.wait();
}

/// Réconcilie un rôle avec le programme voulu : même programme vivant → rien ;
/// programme différent, terminé ou désactivé → l'ancien est arrêté avant que le
/// nouveau démarre (jamais deux barres, deux docks ou deux démons de
/// notifications — la règle du changement de profil à chaud).
fn reconcile_slot(
    slot: &mut Option<(String, Child)>,
    program: &str,
    socket_name: &Option<OsString>,
    role: &str,
    label: &str,
) {
    let desired = program.trim();
    if let Some((current, child)) = slot.as_mut() {
        let alive = matches!(child.try_wait(), Ok(None));
        if current == desired && alive {
            return;
        }
        if alive {
            terminate_child(child);
            tracing::info!("launcher : {role} arrêté (profil {label})");
        }
    }
    *slot = None;
    if desired.is_empty() {
        tracing::info!("launcher : {role} désactivé (profil {label})");
        return;
    }
    match spawn_client(desired, socket_name) {
        Some(child) => {
            tracing::info!("launcher : {role} lancé : {desired} (profil {label})");
            *slot = Some((desired.to_string(), child));
        }
        None => tracing::warn!("launcher : lancement de {role} ({desired}) impossible"),
    }
}

fn spawn_client(program: &str, socket_name: &Option<OsString>) -> Option<Child> {
    let Some(socket_name) = socket_name else {
        // Session sans socket (mode headless) : rien à lancer.
        return None;
    };
    // Répertoire runtime : celui du compositor s'il est posé, sinon le
    // repli smithay de ListeningSocket::new_auto (XDG_RUNTIME_DIR
    // absent) — /tmp.
    let runtime_dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    // Un nom nu est cherché dans /usr/bin (convention de l'image) ; un
    // chemin absolu (client tiers installé ailleurs) est pris tel quel.
    let exe = if program.contains('/') {
        program.to_string()
    } else {
        format!("/usr/bin/{program}")
    };
    Command::new(exe)
        .env("WAYLAND_DISPLAY", socket_name)
        .env("XDG_RUNTIME_DIR", runtime_dir)
        .spawn()
        .map_err(|err| tracing::warn!("lancement {program} : {err}"))
        .ok()
}
