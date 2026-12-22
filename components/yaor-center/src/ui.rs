//! Modèle, mise en page, hit-test et rendu du centre de contrôle (v0.7).
//!
//! Pur : le modèle reçoit un instantané système (`yaor_sys::Snapshot`) et
//! l'historique des notifications, répond aux clics par une `Action` que le
//! binaire exécute, et dessine via `Painter` (CPU aujourd'hui, GL demain).

use yaor_notify::Notification;
use yaor_sys::{BtRequest, BtState, NetKind, PowerAction, Snapshot, WifiNetwork, WifiState};
use yaor_ui::icons::Icon;
use yaor_ui::text::Weight;
use yaor_ui::{fit_text, Painter, Rect, Theme};

pub const CARD_W: i32 = 392;
const PAD: i32 = 18;
const RADIUS: i32 = 22;

/// Curseurs du centre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slider {
    Volume,
    Brightness,
}

/// Ce que l'utilisateur vient de demander (exécuté par le binaire).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    None,
    Close,
    ToggleDnd,
    ToggleGlass,
    OpenSettings,
    ToggleMute,
    SetVolume(u8),
    SetBrightness(u8),
    ClearHistory,
    Power(PowerAction),
    /// Ouvre/ferme la liste Wi-Fi réelle (seulement si un adaptateur existe).
    ToggleWifi,
    /// Clic sur un réseau listé : connexion (ou déconnexion si déjà connecté).
    WifiRow(usize),
    /// Ouvre/ferme la section Bluetooth (seulement si un adaptateur existe).
    ToggleBluetooth,
    /// Bouton marche/arrêt de l'adaptateur Bluetooth.
    BtPower,
    /// Lance la recherche d'appareils Bluetooth.
    BtDiscover,
    /// Clic sur un appareil : connecter, déconnecter ou appairer.
    BtRow(usize),
    /// Confirmation d'un appairage demandée par l'agent (`org.bluez.Agent1`).
    BtConfirm,
    /// Refus d'un appairage (ou expiration : l'agent refuse de lui-même).
    BtRefuse,
}

/// Zone cliquable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Outside,
    Card,
    Gear,
    Network,
    Dnd,
    Glass,
    Settings,
    MuteIcon,
    Slider(Slider),
    Clear,
    Power(PowerAction),
    WifiRow(usize),
    Bluetooth,
    BtPower,
    BtDiscover,
    BtRow(usize),
    BtConfirm,
    BtRefuse,
}

/// État du centre : instantané système + historique + glisser en cours.
#[derive(Debug, Clone)]
pub struct Model {
    pub snap: Snapshot,
    pub history: Vec<Notification>,
    /// Style de verre actif (bascule rapide).
    pub glass_on: bool,
    pub host: String,
    pub now_ms: u64,
    pub drag: Option<Slider>,
    /// État Wi-Fi réel (`None` = pas de matériel/iwctl : tuile information).
    pub wifi: Option<WifiState>,
    /// Liste Wi-Fi dépliée dans la carte.
    pub wifi_open: bool,
    /// Saisie de la phrase secrète : (SSID cible, texte saisi).
    pub wifi_pass: Option<(String, String)>,
    pub wifi_error: Option<String>,
    /// État Bluetooth réel (`None` = pas d'adaptateur ou bluetoothd absent).
    pub bluetooth: Option<BtState>,
    /// Section Bluetooth dépliée dans la carte.
    pub bt_open: bool,
    pub bt_error: Option<String>,
    /// Appairage en cours : demande de l'agent à confirmer ou refuser.
    pub bt_pair: Option<BtRequest>,
    /// Profil Classique : carte 360 px, rayon 8, ancrée en bas à droite.
    pub classic: bool,
    /// Hauteur d'écran (pour l'ancrage bas du profil Classique).
    pub screen_h: i32,
}

/// Rectangles calculés (repère de la surface plein écran).
#[derive(Debug, Clone)]
pub struct Layout {
    pub card: Rect,
    pub gear: Rect,
    pub tiles: [Rect; 5],
    pub vol_icon: Rect,
    pub vol_track: (i32, i32, i32), // x0, x1, y du milieu
    pub bri_track: Option<(i32, i32, i32)>,
    pub battery_y: Option<i32>,
    pub notif_header_y: i32,
    pub clear: Rect,
    pub notif_rows: Vec<Rect>,
    pub power: [Rect; 3],
    pub wifi_rows: Vec<Rect>,
    pub wifi_field: Option<Rect>,
    /// Boutons et lignes de la section Bluetooth (zeros = section fermée).
    pub bt_power: Rect,
    pub bt_scan: Rect,
    pub bt_confirm: Rect,
    pub bt_refuse: Rect,
    pub bt_rows: Vec<Rect>,
}

impl Model {
    pub fn new(
        snap: Snapshot,
        history: Vec<Notification>,
        glass_on: bool,
        host: String,
        now_ms: u64,
    ) -> Model {
        Model {
            snap,
            history,
            glass_on,
            host,
            now_ms,
            drag: None,
            wifi: None,
            wifi_open: false,
            wifi_pass: None,
            wifi_error: None,
            bluetooth: None,
            bt_open: false,
            bt_error: None,
            bt_pair: None,
            classic: false,
            screen_h: 720,
        }
    }

    /// Largeur de la carte : 360 px en Classique (maquette `classique/05`,
    /// panneaux ancrés 360 px), 392 px pour les autres profils.
    pub fn card_w(&self) -> i32 {
        if self.classic {
            360
        } else {
            CARD_W
        }
    }

    /// Calcule la mise en page ; `sw` = largeur d'écran. Carte en bas à
    /// droite au-dessus de la taskbar en Classique, en haut à droite sinon.
    pub fn layout(&self, sw: i32) -> Layout {
        let probe = self.layout_at(sw, 0);
        let top = if self.classic {
            (self.screen_h - 48 - 12 - probe.card.h).max(28)
        } else {
            40
        };
        self.layout_at(sw, top)
    }

    fn layout_at(&self, sw: i32, top: i32) -> Layout {
        let card_w = self.card_w();
        let inner = card_w - 2 * PAD;
        let x0 = sw - card_w - 12;
        let mut y = top + PAD;
        let tw = (inner - 4 * 10) / 5;
        let tiles = std::array::from_fn(|i| Rect {
            x: x0 + PAD + i as i32 * (tw + 10),
            y,
            w: tw,
            h: 56,
        });
        y += 56 + 18;
        let mut wifi_rows = Vec::new();
        let mut wifi_field = None;
        if self.wifi_open {
            if let Some(w) = &self.wifi {
                if let Some(_) = self.wifi_pass {
                    wifi_field = Some(Rect {
                        x: x0 + PAD,
                        y,
                        w: inner,
                        h: 34,
                    });
                    y += 34 + 8;
                    if self.wifi_error.is_some() {
                        y += 18;
                    }
                    y += 8;
                } else if w.networks.is_empty() {
                    y += 28;
                } else {
                    let n = w.networks.len().min(5);
                    let y0 = y;
                    for i in 0..n {
                        wifi_rows.push(Rect {
                            x: x0 + PAD,
                            y: y0 + i as i32 * 34,
                            w: inner,
                            h: 32,
                        });
                    }
                    y = y0 + n as i32 * 34 + 8;
                }
            }
        }
        // Bluetooth : marche/arrêt, appairage en cours, appareils, recherche.
        let none = Rect { x: 0, y: 0, w: 0, h: 0 };
        let mut bt_power = none;
        let mut bt_scan = none;
        let mut bt_confirm = none;
        let mut bt_refuse = none;
        let mut bt_rows = Vec::new();
        if self.bt_open {
            if let Some(b) = &self.bluetooth {
                bt_power = Rect {
                    x: x0 + card_w - PAD - 40,
                    y,
                    w: 40,
                    h: 24,
                };
                y += 24 + 10;
                if let Some(_req) = &self.bt_pair {
                    let half = (inner - 10) / 2;
                    bt_confirm = Rect {
                        x: x0 + PAD,
                        y,
                        w: half,
                        h: 30,
                    };
                    bt_refuse = Rect {
                        x: x0 + PAD + half + 10,
                        y,
                        w: half,
                        h: 30,
                    };
                    y += 30 + 10;
                } else if b.devices.is_empty() {
                    y += 24;
                } else {
                    let n = b.devices.len().min(5);
                    let y0 = y;
                    for i in 0..n {
                        bt_rows.push(Rect {
                            x: x0 + PAD,
                            y: y0 + i as i32 * 34,
                            w: inner,
                            h: 32,
                        });
                    }
                    y = y0 + n as i32 * 34 + 8;
                }
                if self.bt_pair.is_none() {
                    bt_scan = Rect {
                        x: x0 + PAD,
                        y,
                        w: inner,
                        h: 28,
                    };
                    y += 28 + 10;
                }
            }
        }
        // Luminosité puis volume (curseurs fins, icône + piste) — Win11.
        let bri_track = self
            .snap
            .backlight
            .as_ref()
            .map(|_| (x0 + PAD + 38, x0 + card_w - PAD - 44, y + 20));
        if bri_track.is_some() {
            y += 40;
        }
        let vol_icon = Rect {
            x: x0 + PAD,
            y: y + 8,
            w: 24,
            h: 24,
        };
        let vol_track = (x0 + PAD + 38, x0 + card_w - PAD - 44, y + 20);
        y += 40;
        // Rangée du bas : batterie à gauche, engrenage à droite (Win11).
        let battery_y = self.snap.battery.map(|_| y);
        let gear = Rect {
            x: x0 + card_w - PAD - 34,
            y,
            w: 34,
            h: 30,
        };
        y += 34 + PAD;
        // Le quick settings Win11 n'embarque ni liste de notifications ni
        // rangée d'alimentation (elles vivent dans le centre de
        // notifications et le menu Démarrer) : champs vides.
        let zero = Rect { x: 0, y: 0, w: 0, h: 0 };
        let notif_header_y = y;
        let clear = zero;
        let notif_rows: Vec<Rect> = Vec::new();
        let power = [zero; 3];
        Layout {
            card: Rect {
                x: x0,
                y: top,
                w: card_w,
                h: y - top,
            },
            gear,
            tiles,
            vol_icon,
            vol_track,
            bri_track,
            battery_y,
            notif_header_y,
            clear,
            notif_rows,
            power,
            wifi_rows,
            wifi_field,
            bt_power,
            bt_scan,
            bt_confirm,
            bt_refuse,
            bt_rows,
        }
    }

    fn inside(r: &Rect, x: i32, y: i32) -> bool {
        x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
    }

    fn near_track(t: (i32, i32, i32), x: i32, y: i32) -> bool {
        y >= t.2 - 16 && y <= t.2 + 16 && x >= t.0 - 14 && x <= t.1 + 14
    }

    pub fn hit(&self, sw: i32, x: i32, y: i32) -> Hit {
        let l = self.layout(sw);
        if !Self::inside(&l.card, x, y) {
            return Hit::Outside;
        }
        if Self::inside(&l.gear, x, y) {
            return Hit::Gear;
        }
        for (i, t) in l.tiles.iter().enumerate() {
            if Self::inside(t, x, y) {
                return [
                    Hit::Network,
                    Hit::Bluetooth,
                    Hit::Dnd,
                    Hit::Glass,
                    Hit::Settings,
                ][i];
            }
        }
        if self.wifi_pass.is_none() {
            for (i, r) in l.wifi_rows.iter().enumerate() {
                if Self::inside(r, x, y) {
                    return Hit::WifiRow(i);
                }
            }
        }
        // Section Bluetooth : l'appairage en cours passe devant tout.
        if self.bt_open && self.bluetooth.is_some() {
            if self.bt_pair.is_some() {
                if Self::inside(&l.bt_confirm, x, y) {
                    return Hit::BtConfirm;
                }
                if Self::inside(&l.bt_refuse, x, y) {
                    return Hit::BtRefuse;
                }
            } else {
                if Self::inside(&l.bt_power, x, y) {
                    return Hit::BtPower;
                }
                for (i, r) in l.bt_rows.iter().enumerate() {
                    if Self::inside(r, x, y) {
                        return Hit::BtRow(i);
                    }
                }
                if Self::inside(&l.bt_scan, x, y) {
                    return Hit::BtDiscover;
                }
            }
        }
        if Self::inside(&l.vol_icon, x, y) {
            return Hit::MuteIcon;
        }
        if Self::near_track(l.vol_track, x, y) {
            return Hit::Slider(Slider::Volume);
        }
        if let Some(t) = l.bri_track {
            if Self::near_track(t, x, y) {
                return Hit::Slider(Slider::Brightness);
            }
        }
        Hit::Card
    }

    fn fraction(&self, sw: i32, s: Slider, x: i32) -> f64 {
        let l = self.layout(sw);
        let (x0, x1, _) = match s {
            Slider::Volume => l.vol_track,
            Slider::Brightness => l.bri_track.unwrap_or(l.vol_track),
        };
        ((x - x0) as f64 / (x1 - x0).max(1) as f64).clamp(0.0, 1.0)
    }

    fn slider_action(&mut self, sw: i32, s: Slider, x: i32) -> Action {
        let pct = (self.fraction(sw, s, x) * 100.0).round() as u8;
        match s {
            Slider::Volume => {
                if let Some(v) = self.snap.volume.as_mut() {
                    v.percent = pct;
                    v.muted = false;
                }
                Action::SetVolume(pct)
            }
            Slider::Brightness => {
                if let Some(b) = self.snap.backlight.as_mut() {
                    // l'aperçu suit tout de suite ; l'écriture réelle passe par l'action
                    b.value = b.raw_for_percent(pct);
                }
                Action::SetBrightness(pct)
            }
        }
    }

    /// Appui du pointeur.
    pub fn press(&mut self, sw: i32, x: i32, y: i32) -> Action {
        match self.hit(sw, x, y) {
            Hit::Outside => Action::Close,
            Hit::Gear | Hit::Settings => Action::OpenSettings,
            Hit::Dnd => Action::ToggleDnd,
            Hit::Glass => Action::ToggleGlass,
            Hit::MuteIcon => Action::ToggleMute,
            Hit::Clear => Action::ClearHistory,
            Hit::Power(p) => Action::Power(p),
            Hit::Slider(s) => {
                self.drag = Some(s);
                self.slider_action(sw, s, x)
            }
            Hit::Network => {
                if self.wifi.is_some() {
                    Action::ToggleWifi
                } else {
                    Action::None
                }
            }
            Hit::WifiRow(i) => Action::WifiRow(i),
            Hit::Bluetooth => {
                if self.bluetooth.is_some() {
                    Action::ToggleBluetooth
                } else {
                    Action::None
                }
            }
            Hit::BtPower => Action::BtPower,
            Hit::BtDiscover => Action::BtDiscover,
            Hit::BtRow(i) => Action::BtRow(i),
            Hit::BtConfirm => Action::BtConfirm,
            Hit::BtRefuse => Action::BtRefuse,
            Hit::Card => Action::None,
        }
    }

    /// Mouvement pendant un glisser de curseur.
    pub fn motion(&mut self, sw: i32, x: i32) -> Action {
        match self.drag {
            Some(s) => self.slider_action(sw, s, x),
            None => Action::None,
        }
    }

    /// Relâchement : fin du glisser.
    pub fn release(&mut self) {
        self.drag = None;
    }

    // --- libellés -----------------------------------------------------------------

    pub fn network_labels(&self) -> (Icon, String, String, bool) {
        match &self.snap.network {
            Some(n) if n.up => (
                if n.kind == NetKind::Wifi {
                    Icon::Wifi
                } else {
                    Icon::Globe
                },
                if n.kind == NetKind::Wifi {
                    "Wi-Fi"
                } else {
                    "Ethernet"
                }
                .to_string(),
                "Connecté".to_string(),
                true,
            ),
            Some(_) => (
                Icon::WifiOff,
                "Réseau".to_string(),
                "Hors ligne".to_string(),
                false,
            ),
            None => (
                Icon::WifiOff,
                "Réseau".to_string(),
                "Absent".to_string(),
                false,
            ),
        }
    }

    // --- rendu ------------------------------------------------------------------

    pub fn paint(&self, p: &mut dyn Painter, th: &Theme, sw: i32) {
        let l = self.layout(sw);
        let c = l.card;
        let radius = if self.classic { 8 } else { RADIUS };
        p.shadow(c, radius, 32, 10, 0x80000000);
        p.glass(c, radius, th.panel_bg);
        p.stroke_rrect(c, radius, 1, 0x26FFFFFF);

        // En-tête : avatar + nom + engrenage
        let (ax, ay) = (c.x + PAD, c.y + PAD);
        p.fill_circle(ax + 17, ay + 17, 17, th.button_bg);
        p.icon(Icon::User, ax + 6, ay + 6, 22, th.accent);
        p.text("Utilisateur", ax + 46, ay + 2, 14, Weight::Bold, th.text_fg);
        p.text(
            &self.host,
            ax + 46,
            ay + 20,
            11,
            Weight::Regular,
            th.text_gray,
        );
        // Engrenage (bas-droite) : bouton carré arrondi Win11.
        p.fill_rrect(l.gear, 8, th.button_bg);
        p.icon(Icon::Gear, l.gear.x + (l.gear.w - 18) / 2, l.gear.y + 6, 18, th.text_fg);

        // Tuiles
        let (net_icon, net_label, net_sub, net_on) = self.network_labels();
        let bt_on = self
            .bluetooth
            .as_ref()
            .is_some_and(|b| b.adapter.powered);
        let bt_sub = match &self.bluetooth {
            Some(b) if b.adapter.powered => "Actif".to_string(),
            Some(_) => "Éteint".to_string(),
            None => "Absent".to_string(),
        };
        let tiles: [(Icon, String, String, bool); 5] = [
            (net_icon, net_label, net_sub, net_on),
            (Icon::Bluetooth, "Bluetooth".to_string(), bt_sub, bt_on),
            (
                Icon::Moon,
                "Silence".to_string(),
                if self.snap.dnd {
                    "Activé"
                } else {
                    "Désactivé"
                }
                .to_string(),
                self.snap.dnd,
            ),
            (
                Icon::Layers,
                "Verre".to_string(),
                if self.glass_on { "Activé" } else { "Plat" }.to_string(),
                self.glass_on,
            ),
            (
                Icon::Gear,
                "Réglages".to_string(),
                "Ouvrir".to_string(),
                false,
            ),
        ];
        for (r, (icon, label, _sub, on)) in l.tiles.iter().zip(tiles) {
            // Tuile Windows 11 compacte : carré arrondi 8 px, icône +
            // libellé centrés ; active = accent plein, glyphe blanc.
            p.fill_rrect(*r, 8, if on { th.accent } else { th.button_bg });
            let fg = if on { th.panel_bg } else { th.text_fg };
            let iw = 20;
            p.icon(icon, r.x + (r.w - iw) / 2, r.y + 8, iw, fg);
            let shown = fit_text(p, &label, r.w - 10, 11, Weight::Bold);
            let lw = p.text_width(&shown, 11, Weight::Bold);
            p.text(&shown, r.x + (r.w - lw) / 2, r.y + 34, 11, Weight::Bold, fg);
        }

        // Wi-Fi réel : liste des réseaux (ou saisie de la phrase secrète).
        if self.wifi_open {
            if let Some(w) = &self.wifi {
                if let Some((ssid, typed)) = &self.wifi_pass {
                    if let Some(r) = l.wifi_field {
                        p.text(
                            &fit_text(p, &format!("Wi-Fi — {ssid}"), r.w, 11, Weight::Bold),
                            r.x,
                            r.y - 18,
                            11,
                            Weight::Bold,
                            th.text_fg,
                        );
                        p.fill_rrect(r, 8, th.button_bg);
                        p.stroke_rrect(r, 8, 1, th.accent);
                        let shown: String = "*".repeat(typed.chars().count());
                        if shown.is_empty() {
                            p.text(
                                "Phrase secrète",
                                r.x + 10,
                                r.y + 10,
                                12,
                                Weight::Regular,
                                th.text_gray,
                            );
                        } else {
                            p.text(&shown, r.x + 10, r.y + 10, 12, Weight::Regular, th.text_fg);
                            let cw = p.text_width(&shown, 12, Weight::Regular);
                            p.fill_rect(
                                Rect {
                                    x: r.x + 10 + cw + 2,
                                    y: r.y + 8,
                                    w: 1,
                                    h: 18,
                                },
                                th.accent,
                            );
                        }
                    }
                    if let Some(err) = &self.wifi_error {
                        let y = l.wifi_field.map(|r| r.y + r.h + 4).unwrap_or(c.y);
                        p.text(
                            &fit_text(p, err, c.w - 2 * PAD, 10, Weight::Regular),
                            c.x + PAD,
                            y,
                            10,
                            Weight::Regular,
                            th.danger,
                        );
                    }
                } else if w.networks.is_empty() {
                    p.text(
                        "Aucun réseau Wi-Fi",
                        c.x + PAD,
                        l.tiles[0].y + 56 + 22,
                        11,
                        Weight::Regular,
                        th.text_gray,
                    );
                } else {
                    for (r, net) in l.wifi_rows.iter().zip(&w.networks) {
                        let bg = if net.connected {
                            yaor_ui::widgets::tint(th.accent, 0x33)
                        } else {
                            th.button_bg
                        };
                        p.fill_rrect(*r, 8, bg);
                        let col = if net.connected { th.accent } else { th.text_fg };
                        p.icon(Icon::Wifi, r.x + 8, r.y + 7, 18, col);
                        let tx = r.x + 34;
                        let room = r.w - 34 - 58;
                        p.text(
                            &fit_text(p, &net.ssid, room, 12, Weight::Regular),
                            tx,
                            r.y + 8,
                            12,
                            Weight::Regular,
                            col,
                        );
                        if net.secured {
                            p.icon(Icon::Lock, r.x + r.w - 52, r.y + 8, 16, th.text_gray);
                        }
                        let pct = format!("{} %", net.signal);
                        let pw = p.text_width(&pct, 10, Weight::Regular);
                        p.text(
                            &pct,
                            r.x + r.w - 8 - pw,
                            r.y + 10,
                            10,
                            Weight::Regular,
                            th.text_gray,
                        );
                    }
                }
            }
        }

        // Bluetooth : adaptateur, appairage en cours, appareils, recherche.
        if self.bt_open {
            if let Some(b) = &self.bluetooth {
                let inner_w = c.w - 2 * PAD;
                p.text(
                    "Bluetooth",
                    c.x + PAD,
                    l.bt_power.y + 4,
                    12,
                    Weight::Bold,
                    th.text_fg,
                );
                let on = b.adapter.powered;
                p.fill_rrect(l.bt_power, 6, if on { th.accent } else { th.button_bg });
                p.icon(
                    Icon::Power,
                    l.bt_power.x + (l.bt_power.w - 16) / 2,
                    l.bt_power.y + 4,
                    16,
                    if on { th.panel_bg } else { th.text_fg },
                );
                match &self.bt_pair {
                    Some(req) => {
                        let (label, code) = match req {
                            BtRequest::Display { device, passkey } => (
                                format!("Appareil {device}"),
                                format!("Code : {passkey:06}"),
                            ),
                            BtRequest::Confirm { device, passkey } => (
                                format!("Confirmer {device}"),
                                format!("Code : {passkey:06}"),
                            ),
                            BtRequest::Pin { device, pin } => (
                                format!("Saisir sur {device}"),
                                format!("Code : {pin}"),
                            ),
                            BtRequest::Cancel { device } => {
                                (format!("{device} a annulé"), String::new())
                            }
                        };
                        p.text(
                            &fit_text(p, &label, inner_w, 11, Weight::Bold),
                            c.x + PAD,
                            l.bt_confirm.y - 18,
                            11,
                            Weight::Bold,
                            th.text_fg,
                        );
                        if !code.is_empty() {
                            p.text(
                                &code,
                                c.x + PAD,
                                l.bt_confirm.y - 4,
                                12,
                                Weight::Regular,
                                th.accent,
                            );
                        }
                        p.fill_rrect(l.bt_confirm, 8, th.accent);
                        let t = "Confirmer";
                        let tw = p.text_width(t, 11, Weight::Bold);
                        p.text(
                            t,
                            l.bt_confirm.x + (l.bt_confirm.w - tw) / 2,
                            l.bt_confirm.y + 8,
                            11,
                            Weight::Bold,
                            th.panel_bg,
                        );
                        p.fill_rrect(l.bt_refuse, 8, th.button_bg);
                        let t = "Refuser";
                        let tw = p.text_width(t, 11, Weight::Bold);
                        p.text(
                            t,
                            l.bt_refuse.x + (l.bt_refuse.w - tw) / 2,
                            l.bt_refuse.y + 8,
                            11,
                            Weight::Bold,
                            th.text_fg,
                        );
                    }
                    None => {
                        if b.devices.is_empty() {
                            p.text(
                                if b.adapter.powered {
                                    "Aucun appareil — recherchez"
                                } else {
                                    "Bluetooth éteint"
                                },
                                c.x + PAD,
                                l.bt_scan.y + 6,
                                11,
                                Weight::Regular,
                                th.text_gray,
                            );
                        } else {
                            for (r, dev) in l.bt_rows.iter().zip(&b.devices) {
                                let bg = if dev.connected {
                                    yaor_ui::widgets::tint(th.accent, 0x33)
                                } else {
                                    th.button_bg
                                };
                                p.fill_rrect(*r, 8, bg);
                                let col = if dev.connected { th.accent } else { th.text_fg };
                                p.icon(Icon::Bluetooth, r.x + 8, r.y + 7, 18, col);
                                p.text(
                                    &fit_text(p, &dev.name, r.w - 34 - 74, 12, Weight::Regular),
                                    r.x + 34,
                                    r.y + 8,
                                    12,
                                    Weight::Regular,
                                    col,
                                );
                                let state = if dev.connected {
                                    "Connecté"
                                } else if dev.paired {
                                    "Appairé"
                                } else {
                                    "Disponible"
                                };
                                let sw = p.text_width(state, 10, Weight::Regular);
                                p.text(
                                    state,
                                    r.x + r.w - 8 - sw,
                                    r.y + 10,
                                    10,
                                    Weight::Regular,
                                    th.text_gray,
                                );
                            }
                        }
                        p.fill_rrect(l.bt_scan, 8, th.button_bg);
                        let t = if b.adapter.discovering {
                            "Recherche en cours…"
                        } else {
                            "Rechercher des appareils"
                        };
                        let tw = p.text_width(t, 11, Weight::Regular);
                        p.text(
                            t,
                            l.bt_scan.x + (l.bt_scan.w - tw) / 2,
                            l.bt_scan.y + 7,
                            11,
                            Weight::Regular,
                            th.text_fg,
                        );
                    }
                }
                if let Some(err) = &self.bt_error {
                    let y = l.bt_scan.y + l.bt_scan.h + 4;
                    p.text(
                        &fit_text(p, err, inner_w, 10, Weight::Regular),
                        c.x + PAD,
                        y,
                        10,
                        Weight::Regular,
                        th.danger,
                    );
                }
            }
        }

        // Curseurs
        let (vol_icon, vol_pct) = match self.snap.volume {
            Some(v) if v.muted || v.percent == 0 => (Icon::VolumeMute, v.percent),
            Some(v) => (Icon::Volume, v.percent),
            None => (Icon::VolumeMute, 0),
        };
        let vol_ok = self.snap.volume.is_some();
        if vol_ok {
            self.paint_slider(
                p,
                th,
                l.vol_icon,
                l.vol_track,
                vol_icon,
                vol_pct as f64 / 100.0,
                &format!("{vol_pct} %"),
            );
        } else {
            // Pas de carte son : icône grisée + message, SANS curseur (le
            // message était dessiné par-dessus la piste).
            p.icon(
                Icon::VolumeMute,
                l.vol_icon.x,
                l.vol_icon.y,
                l.vol_icon.w,
                th.text_gray,
            );
        }
        if let (Some(t), Some(b)) = (l.bri_track, self.snap.backlight.as_ref()) {
            let r = Rect {
                x: l.vol_icon.x,
                y: t.2 - 12,
                w: 24,
                h: 24,
            };
            self.paint_slider(
                p,
                th,
                r,
                t,
                Icon::Sun,
                b.percent() as f64 / 100.0,
                &format!("{} %", b.percent()),
            );
        }
        if !vol_ok {
            p.text(
                "Pas de carte son",
                l.vol_track.0,
                l.vol_track.2 - 8,
                12,
                Weight::Regular,
                th.text_gray,
            );
        }

        // Batterie
        if let (Some(by), Some(b)) = (l.battery_y, self.snap.battery) {
            let col = if b.charging {
                th.ok
            } else if b.percent <= 15 {
                th.danger
            } else {
                th.text_fg
            };
            p.icon(Icon::Battery(b.percent), c.x + PAD, by + 4, 24, col);
            p.text(
                &format!("{} %", b.percent),
                c.x + PAD + 36,
                by + 4,
                13,
                Weight::Bold,
                th.text_fg,
            );
            let sub = if b.charging {
                "En charge"
            } else if b.percent <= 15 {
                "Batterie faible"
            } else {
                "Sur batterie"
            };
            p.text(
                sub,
                c.x + PAD + 36 + 50,
                by + 6,
                12,
                Weight::Regular,
                th.text_gray,
            );
        }

    }

    #[allow(clippy::too_many_arguments)]
    fn paint_slider(
        &self,
        p: &mut dyn Painter,
        th: &Theme,
        icon_box: Rect,
        t: (i32, i32, i32),
        icon: Icon,
        frac: f64,
        value: &str,
    ) {
        p.icon(icon, icon_box.x, icon_box.y, icon_box.w, th.text_fg);
        let (x0, x1, cy) = t;
        // Socle (planche 06) : rail 4 px deux tons + poignée 14 — la
        // primitive `yaor-ui::widgets` plutôt qu'un dessin propre.
        yaor_ui::widgets::slider(
            p,
            th,
            x0,
            cy - yaor_ui::widgets::GAUGE_RAIL / 2,
            x1 - x0,
            frac,
            false,
        );
        let w = p.text_width(value, 11, Weight::Regular);
        p.text(
            value,
            x1 + 44 - w,
            cy - 7,
            11,
            Weight::Regular,
            th.text_gray,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yaor_sys::{Backlight, Battery, Network, Volume};
    use yaor_ui::Recorder;

    const SW: i32 = 1280;

    fn snap_complet() -> Snapshot {
        Snapshot {
            battery: Some(Battery {
                percent: 82,
                charging: false,
            }),
            backlight: Some(Backlight {
                dir: "/x".into(),
                value: 600,
                max: 1000,
            }),
            network: Some(Network {
                iface: "wlan0".into(),
                kind: NetKind::Wifi,
                up: true,
            }),
            volume: Some(Volume {
                percent: 45,
                muted: false,
            }),
            dnd: false,
        }
    }

    fn hist(n: usize) -> Vec<Notification> {
        (0..n)
            .map(|i| {
                let mut x = Notification::new(
                    "yaor-files",
                    &format!("Titre {i}"),
                    "un corps de notification\nsur deux lignes",
                );
                x.created_ms = 1_000_000 - i as u64 * 60_000;
                x
            })
            .collect()
    }

    fn model(n: usize) -> Model {
        Model::new(snap_complet(), hist(n), true, "yaor@bop".into(), 1_000_000)
    }

    #[test]
    fn la_carte_reste_dans_l_ecran_et_grandit_avec_le_contenu() {
        let vide = model(0).layout(SW).card;
        let plein = model(4).layout(SW).card;
        // Le quick settings Win11 ne contient plus de liste de
        // notifications : la carte ne grandit plus avec l'historique.
        assert_eq!(plein.h, vide.h);
        assert!(plein.x + plein.w <= SW && plein.y >= 0);
        let mut m = model(0);
        m.snap.battery = None;
        m.snap.backlight = None;
        assert!(
            m.layout(SW).card.h < vide.h,
            "sans batterie ni luminosité : plus court"
        );
    }

    #[test]
    fn clics_donnent_les_bonnes_actions() {
        let mut m = model(2);
        let l = m.layout(SW);
        let centre = |r: Rect| (r.x + r.w / 2, r.y + r.h / 2);
        let (x, y) = centre(l.tiles[1]);
        assert_eq!(
            m.press(SW, x, y),
            Action::None,
            "Bluetooth : information seulement sans adaptateur"
        );
        let (x, y) = centre(l.tiles[2]);
        assert_eq!(m.press(SW, x, y), Action::ToggleDnd);
        let (x, y) = centre(l.tiles[3]);
        assert_eq!(m.press(SW, x, y), Action::ToggleGlass);
        let (x, y) = centre(l.tiles[4]);
        assert_eq!(m.press(SW, x, y), Action::OpenSettings);
        let (x, y) = centre(l.gear);
        assert_eq!(m.press(SW, x, y), Action::OpenSettings);
        let (x, y) = centre(l.tiles[0]);
        assert_eq!(
            m.press(SW, x, y),
            Action::None,
            "réseau : information seulement"
        );
        let (x, y) = centre(l.vol_icon);
        assert_eq!(m.press(SW, x, y), Action::ToggleMute);
        assert_eq!(
            m.press(SW, 5, 5),
            Action::Close,
            "clic hors de la carte : ferme"
        );
    }

    #[test]
    fn effacer_n_existe_que_s_il_y_a_un_historique() {
        let m = model(0);
        let l = m.layout(SW);
        assert_ne!(m.hit(SW, l.clear.x + 5, l.clear.y + 5), Hit::Clear);
    }

    #[test]
    fn curseur_de_volume_suit_le_pointeur_et_borne() {
        let mut m = model(0);
        let (x0, x1, y) = m.layout(SW).vol_track;
        assert_eq!(m.press(SW, x0 + (x1 - x0) / 2, y), Action::SetVolume(50));
        assert_eq!(m.drag, Some(Slider::Volume));
        assert_eq!(m.snap.volume.unwrap().percent, 50, "l'aperçu suit");
        assert_eq!(m.motion(SW, x1 + 500), Action::SetVolume(100), "borné");
        assert_eq!(m.motion(SW, x0 - 500), Action::SetVolume(0));
        m.release();
        assert_eq!(m.motion(SW, x0), Action::None, "plus de glisser");
    }

    #[test]
    fn curseur_de_luminosite_et_absence_de_materiel() {
        let mut m = model(0);
        let (x0, x1, y) = m.layout(SW).bri_track.unwrap();
        assert_eq!(m.press(SW, x1, y), Action::SetBrightness(100));
        assert_eq!(m.snap.backlight.as_ref().unwrap().percent(), 100);
        let mut sans = model(0);
        sans.snap.backlight = None;
        assert!(sans.layout(SW).bri_track.is_none());
        let _ = x0;
    }

    #[test]
    fn libelles_reseau() {
        let m = model(0);
        assert_eq!(m.network_labels().1, "Wi-Fi");
        let mut m2 = model(0);
        m2.snap.network = Some(Network {
            iface: "eth0".into(),
            kind: NetKind::Ethernet,
            up: true,
        });
        assert_eq!(m2.network_labels().1, "Ethernet");
        m2.snap.network = Some(Network {
            iface: "eth0".into(),
            kind: NetKind::Ethernet,
            up: false,
        });
        assert_eq!(m2.network_labels().2, "Hors ligne");
        m2.snap.network = None;
        assert_eq!(m2.network_labels().2, "Absent");
    }

    #[test]
    fn classique_ancre_en_bas_a_droite_et_autres_en_haut() {
        let mut m = model(0);
        let haut = m.layout(SW).card;
        assert_eq!(haut.y, 40);
        assert_eq!(haut.w, CARD_W);
        m.classic = true;
        let bas = m.layout(SW).card;
        assert_eq!(
            bas.w, 360,
            "panneau Classique 360 px (maquette classique/05)"
        );
        assert_eq!(
            bas.y + bas.h,
            720 - 48 - 12,
            "posé au-dessus de la taskbar 48 px, marge 12"
        );
        assert_eq!(bas.x + bas.w, SW - 12, "marge droite 12");
    }

    #[test]
    fn wifi_reel_et_saisie_de_phrase() {
        use yaor_sys::{WifiNetwork, WifiState};
        let mut m = model(0);
        // Sans adaptateur : la tuile Réseau reste une information.
        let (x, y) = (m.layout(SW).tiles[0].x + 10, m.layout(SW).tiles[0].y + 10);
        assert_eq!(m.press(SW, x, y), Action::None);
        m.wifi = Some(WifiState {
            device: "wlan0".into(),
            powered: true,
            state: "connected".into(),
            connected: Some("Maison".into()),
            networks: vec![
                WifiNetwork {
                    ssid: "Maison".into(),
                    signal: 100,
                    secured: true,
                    connected: true,
                },
                WifiNetwork {
                    ssid: "Cafe".into(),
                    signal: 50,
                    secured: false,
                    connected: false,
                },
            ],
        });
        assert_eq!(
            m.press(SW, x, y),
            Action::ToggleWifi,
            "ouvre la liste Wi-Fi"
        );
        m.wifi_open = true;
        let l = m.layout(SW);
        assert_eq!(l.wifi_rows.len(), 2);
        let r = l.wifi_rows[1];
        assert_eq!(m.press(SW, r.x + 5, r.y + 5), Action::WifiRow(1));
        // Saisie de phrase secrète : les rangées ne prennent plus le clic.
        m.wifi_pass = Some(("Maison".into(), String::new()));
        let l = m.layout(SW);
        assert!(l.wifi_field.is_some());
        assert_eq!(m.hit(SW, r.x + 5, r.y + 5), Hit::Card);
    }

    #[test]
    fn bluetooth_reel_appareils_et_appairage() {
        use yaor_sys::{BtAdapter, BtDevice, BtRequest, BtState};
        let mut m = model(0);
        // Sans adaptateur : la tuile Bluetooth reste une information.
        let (x, y) = (m.layout(SW).tiles[1].x + 5, m.layout(SW).tiles[1].y + 5);
        assert_eq!(m.press(SW, x, y), Action::None);
        m.bluetooth = Some(BtState {
            adapter: BtAdapter {
                path: "/org/bluez/hci0".into(),
                address: "AA:BB:CC:DD:EE:FF".into(),
                alias: "yaor".into(),
                powered: true,
                discoverable: false,
                discovering: false,
            },
            devices: vec![
                BtDevice {
                    address: "11:22:33:44:55:66".into(),
                    path: "/org/bluez/hci0/dev_11_22_33_44_55_66".into(),
                    name: "Casque".into(),
                    paired: true,
                    connected: false,
                },
                BtDevice {
                    address: "77:88:99:AA:BB:CC".into(),
                    path: "/org/bluez/hci0/dev_77_88_99_AA_BB_CC".into(),
                    name: "Souris".into(),
                    paired: false,
                    connected: false,
                },
            ],
        });
        assert_eq!(
            m.press(SW, x, y),
            Action::ToggleBluetooth,
            "ouvre la section Bluetooth"
        );
        m.bt_open = true;
        let l = m.layout(SW);
        assert_eq!(l.bt_rows.len(), 2);
        assert_eq!(m.press(SW, l.bt_rows[0].x + 5, l.bt_rows[0].y + 5), Action::BtRow(0));
        assert_eq!(m.press(SW, l.bt_scan.x + 5, l.bt_scan.y + 5), Action::BtDiscover);
        assert_eq!(m.press(SW, l.bt_power.x + 5, l.bt_power.y + 5), Action::BtPower);
        // Appairage en cours : le panneau passe devant les appareils.
        m.bt_pair = Some(BtRequest::Confirm {
            device: "77:88:99:AA:BB:CC".into(),
            passkey: 123456,
        });
        let l = m.layout(SW);
        assert!(l.bt_rows.is_empty());
        assert_eq!(m.press(SW, l.bt_confirm.x + 5, l.bt_confirm.y + 5), Action::BtConfirm);
        assert_eq!(m.press(SW, l.bt_refuse.x + 5, l.bt_refuse.y + 5), Action::BtRefuse);
    }

    #[test]
    fn le_rendu_wifi_affiche_reseaux_et_champ() {
        use yaor_sys::{WifiNetwork, WifiState};
        let th = Theme::CANONIQUE;
        let mut m = model(0);
        m.wifi = Some(WifiState {
            device: "wlan0".into(),
            powered: true,
            state: "disconnected".into(),
            connected: None,
            networks: vec![WifiNetwork {
                ssid: "Maison".into(),
                signal: 75,
                secured: true,
                connected: false,
            }],
        });
        m.wifi_open = true;
        let mut rec = Recorder::new(SW, 720);
        m.paint(&mut rec, &th, SW);
        let t = rec.texts();
        assert!(t.contains(&"Maison") && t.contains(&"75 %"), "{t:?}");
        m.wifi_pass = Some(("Maison".into(), "x".into()));
        m.wifi_error = Some("phrase incorrecte".into());
        let mut rec2 = Recorder::new(SW, 720);
        m.paint(&mut rec2, &th, SW);
        let t2 = rec2.texts();
        assert!(t2.iter().any(|s| s.contains("Wi-Fi — Maison")), "{t2:?}");
        assert!(t2.contains(&"phrase incorrecte"));
    }

    #[test]
    fn le_rendu_emet_les_textes_attendus() {
        let th = Theme::CANONIQUE;
        let mut rec = Recorder::new(SW, 720);
        model(2).paint(&mut rec, &th, SW);
        let t = rec.texts();
        for attendu in [
            "Utilisateur",
            "yaor@bop",
            "Wi-Fi",
            "Silence",
            "Verre",
            "Réglages",
            "45 %",
            "60 %",
            "82 %",
            "Sur batterie",
        ] {
            assert!(t.contains(&attendu), "manque « {attendu} » dans {t:?}");
        }
        // Le quick settings Win11 n'affiche ni notifications ni
        // alimentation : ces libellés ne doivent plus apparaître.
        assert!(!t.contains(&"NOTIFICATIONS"));
        assert!(!t.contains(&"Éteindre"));
    }

    #[test]
    fn rendu_sans_materiel_ne_panique_pas() {
        let th = Theme::CANONIQUE;
        let mut m = model(0);
        m.snap = Snapshot::default();
        let mut rec = Recorder::new(SW, 720);
        m.paint(&mut rec, &th, SW);
        assert!(rec.texts().contains(&"Pas de carte son"));
        // aucun curseur de volume dessiné : pas de piste sous le message
        // (rail du socle : 4 px, rayon 2, centré sur la piste).
        let (x0, x1, y) = m.layout(SW).vol_track;
        assert!(!rec.cmds.iter().any(|c| matches!(c, yaor_ui::Cmd::FillRRect(r, 2, _) if r.x == x0 && r.y == y - 2 && r.w == x1 - x0)), "pas de piste de volume");
    }

    /// `YAOR_PREVIEW_DIR=/tmp/x cargo test -p yaor-center apercu`
    #[test]
    fn apercu_centre_de_controle() {
        use yaor_ui::CpuPainter;
        let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/../yaor-assets/assets");
        let (sw, sh) = (1280i32, 720i32);
        let cfg = yaor_config::presets::glass_braise();
        // Aperçu en chrome Windows 11 neutre (profil Classique).
        let th = Theme::theme_for(Some(yaor_config::Profile::Classic), &cfg);
        let gcfg = Theme::acrylic_for(Some(yaor_config::Profile::Classic), &cfg);
        let wall = yaor_assets::wallpaper_argb(
            &format!("{assets}/fond_ecran.png"),
            true,
            sw as u32,
            sh as u32,
        );
        let kit = yaor_ui::GlassKit::build(&gcfg, (sw, sh), wall.clone()).expect("verre");
        let mut m = model(3);
        m.classic = true; // aperçu en profil Classique (carte bas-droite)
        m.history[1].app = "foot".into();
        m.history[2].app = String::new();
        let mut buf = vec![0u8; (sw * sh * 4) as usize];
        m.paint(
            &mut CpuPainter::new_premul(&mut buf, sw, sh).with_glass(Some(&kit), (0, 0)),
            &th,
            sw,
        );
        let l = m.layout(sw);
        assert!(l.card.y + l.card.h < sh, "la carte tient à l'écran");
        if let Ok(dir) = std::env::var("YAOR_PREVIEW_DIR") {
            let mut desk = wall.unwrap_or_else(|| vec![24u8; (sw * sh * 4) as usize]);
            yaor_ui::blit(&mut desk, sw, sh, 0, 0, &buf, sw, sh);
            let mut out = format!("P6\n{sw} {sh}\n255\n").into_bytes();
            for px in desk.chunks_exact(4) {
                out.extend_from_slice(&[px[2], px[1], px[0]]);
            }
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(format!("{dir}/control-center.ppm"), out).unwrap();
            // Volet WiFi OUVERT : liste des réseaux (comme le flyout Win11).
            let mut w = model(3);
            w.classic = true; // aperçu en profil Classique (bas-droite)
            w.wifi_open = true;
            w.wifi = Some(WifiState {
                device: "wlan0".into(),
                powered: true,
                state: "connected".into(),
                connected: Some("Maison".into()),
                networks: vec![
                    WifiNetwork { ssid: "Maison".into(), signal: 86, secured: true, connected: true },
                    WifiNetwork { ssid: "YoStar 5G".into(), signal: 64, secured: true, connected: false },
                    WifiNetwork { ssid: "Freebox-7A21".into(), signal: 47, secured: false, connected: false },
                ],
            });
            let wall2 = yaor_assets::wallpaper_argb(
                &format!("{assets}/fond_ecran.png"),
                true,
                sw as u32,
                sh as u32,
            );
            let kit2 = yaor_ui::GlassKit::build(&gcfg, (sw, sh), wall2.clone()).expect("verre");
            let mut buf2 = vec![0u8; (sw * sh * 4) as usize];
            w.paint(
                &mut CpuPainter::new_premul(&mut buf2, sw, sh).with_glass(Some(&kit2), (0, 0)),
                &th,
                sw,
            );
            let mut desk2 = wall2.unwrap_or_else(|| vec![24u8; (sw * sh * 4) as usize]);
            yaor_ui::blit(&mut desk2, sw, sh, 0, 0, &buf2, sw, sh);
            let mut out2 = format!("P6\n{sw} {sh}\n255\n").into_bytes();
            for px in desk2.chunks_exact(4) {
                out2.extend_from_slice(&[px[2], px[1], px[0]]);
            }
            std::fs::write(format!("{dir}/control-center-wifi.ppm"), out2).unwrap();
        }
    }
}
