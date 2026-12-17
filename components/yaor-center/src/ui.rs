//! Modèle, mise en page, hit-test et rendu du centre de contrôle (v0.7).
//!
//! Pur : le modèle reçoit un instantané système (`yaor_sys::Snapshot`) et
//! l'historique des notifications, répond aux clics par une `Action` que le
//! binaire exécute, et dessine via `Painter` (CPU aujourd'hui, GL demain).

use yaor_notify::{ago, Notification};
use yaor_sys::{NetKind, PowerAction, Snapshot, WifiState};
use yaor_ui::icons::Icon;
use yaor_ui::text::Weight;
use yaor_ui::{fit_text, Painter, Rect, Theme};

pub const CARD_W: i32 = 392;
const PAD: i32 = 18;
const RADIUS: i32 = 22;
const MAX_NOTIFS: usize = 4;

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
    pub tiles: [Rect; 4],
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
}

const POWERS: [PowerAction; 3] = [
    PowerAction::Suspend,
    PowerAction::Reboot,
    PowerAction::PowerOff,
];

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
        let gear = Rect {
            x: x0 + card_w - PAD - 34,
            y,
            w: 34,
            h: 34,
        };
        y += 34 + 16;
        let tw = (inner - 3 * 10) / 4;
        let tiles = std::array::from_fn(|i| Rect {
            x: x0 + PAD + i as i32 * (tw + 10),
            y,
            w: tw,
            h: 76,
        });
        y += 76 + 18;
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
        let vol_icon = Rect {
            x: x0 + PAD,
            y: y + 8,
            w: 24,
            h: 24,
        };
        let vol_track = (x0 + PAD + 38, x0 + card_w - PAD - 44, y + 20);
        y += 40;
        let bri_track = self
            .snap
            .backlight
            .as_ref()
            .map(|_| (x0 + PAD + 38, x0 + card_w - PAD - 44, y + 20));
        if bri_track.is_some() {
            y += 40;
        }
        let battery_y = self.snap.battery.map(|_| y);
        if battery_y.is_some() {
            y += 38;
        }
        y += 8;
        let notif_header_y = y;
        let clear = Rect {
            x: x0 + card_w - PAD - 92,
            y: y - 4,
            w: 92,
            h: 24,
        };
        y += 28;
        let n = self.history.len().min(MAX_NOTIFS);
        let notif_rows = (0..n as i32)
            .map(|i| Rect {
                x: x0 + PAD,
                y: y + i * 54,
                w: inner,
                h: 50,
            })
            .collect();
        y += if n == 0 { 72 } else { n as i32 * 54 };
        y += 6;
        let pw = (inner - 2 * 10) / 3;
        let power = std::array::from_fn(|i| Rect {
            x: x0 + PAD + i as i32 * (pw + 10),
            y,
            w: pw,
            h: 40,
        });
        y += 40 + PAD;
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
                return [Hit::Network, Hit::Dnd, Hit::Glass, Hit::Settings][i];
            }
        }
        if self.wifi_pass.is_none() {
            for (i, r) in l.wifi_rows.iter().enumerate() {
                if Self::inside(r, x, y) {
                    return Hit::WifiRow(i);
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
        if !self.history.is_empty() && Self::inside(&l.clear, x, y) {
            return Hit::Clear;
        }
        for (i, p) in l.power.iter().enumerate() {
            if Self::inside(p, x, y) {
                return Hit::Power(POWERS[i]);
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
        p.fill_circle(l.gear.x + 17, l.gear.y + 17, 17, th.button_bg);
        p.icon(Icon::Gear, l.gear.x + 7, l.gear.y + 7, 20, th.text_fg);

        // Tuiles
        let (net_icon, net_label, net_sub, net_on) = self.network_labels();
        let tiles: [(Icon, String, String, bool); 4] = [
            (net_icon, net_label, net_sub, net_on),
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
        for (r, (icon, label, sub, on)) in l.tiles.iter().zip(tiles) {
            p.fill_rrect(*r, 16, if on { th.accent } else { th.button_bg });
            let fg = if on { th.panel_bg } else { th.text_fg };
            let sub_c = if on {
                yaor_ui::icons::mix(th.panel_bg, 0xFFFFFFFF, 0.15)
            } else {
                th.text_gray
            };
            p.icon(icon, r.x + 12, r.y + 12, 24, fg);
            p.text(
                &fit_text(p, &label, r.w - 20, 12, Weight::Bold),
                r.x + 12,
                r.y + 44,
                12,
                Weight::Bold,
                fg,
            );
            p.text(
                &fit_text(p, &sub, r.w - 20, 10, Weight::Regular),
                r.x + 12,
                r.y + 60,
                10,
                Weight::Regular,
                sub_c,
            );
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
                        l.tiles[0].y + 76 + 22,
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

        // Notifications
        let hy = l.notif_header_y;
        p.text(
            "NOTIFICATIONS",
            c.x + PAD,
            hy,
            10,
            Weight::Bold,
            th.text_gray,
        );
        if !self.history.is_empty() {
            let lab = "Tout effacer";
            let w = p.text_width(lab, 11, Weight::Bold);
            p.text(
                lab,
                l.clear.x + l.clear.w - w,
                hy - 1,
                11,
                Weight::Bold,
                th.accent,
            );
        }
        if self.history.is_empty() {
            let cy = l.power[0].y - 64;
            p.icon(Icon::Bell, c.x + c.w / 2 - 14, cy, 28, th.text_gray);
            let t = "Aucune notification";
            let w = p.text_width(t, 12, Weight::Regular);
            p.text(
                t,
                c.x + (c.w - w) / 2,
                cy + 36,
                12,
                Weight::Regular,
                th.text_gray,
            );
        }
        for (r, n) in l.notif_rows.iter().zip(&self.history) {
            p.fill_rrect(*r, 14, th.button_bg);
            p.tile(
                r.x + 9,
                r.y + 9,
                32,
                yaor_notify::ui::style_for(&n.app),
                0xFFFFFFFF,
            );
            let tx = r.x + 52;
            let tw = r.w - 52 - 70;
            p.text(
                &fit_text(p, &n.title, tw, 12, Weight::Bold),
                tx,
                r.y + 9,
                12,
                Weight::Bold,
                th.text_fg,
            );
            p.text(
                &fit_text(p, &n.body.replace('\n', " "), r.w - 62, 11, Weight::Regular),
                tx,
                r.y + 27,
                11,
                Weight::Regular,
                th.text_gray,
            );
            let a = ago(self.now_ms, n.created_ms);
            let w = p.text_width(&a, 10, Weight::Regular);
            p.text(
                &a,
                r.x + r.w - 10 - w,
                r.y + 10,
                10,
                Weight::Regular,
                th.text_gray,
            );
        }

        // Alimentation
        let icons = [Icon::Moon, Icon::Refresh, Icon::Power];
        for ((r, a), ic) in l.power.iter().zip(POWERS).zip(icons) {
            p.fill_rrect(*r, 14, th.button_bg);
            let col = if a == PowerAction::PowerOff {
                th.danger
            } else {
                th.text_fg
            };
            let lab = a.label();
            let w = p.text_width(lab, 11, Weight::Bold);
            let total = 18 + 6 + w;
            let x = r.x + (r.w - total) / 2;
            p.icon(ic, x, r.y + 11, 18, col);
            p.text(lab, x + 24, r.y + 13, 11, Weight::Bold, col);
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
        assert!(plein.h > vide.h);
        assert!(plein.x + plein.w <= SW && plein.y >= 0);
        let mut m = model(0);
        m.snap.battery = None;
        m.snap.backlight = None;
        assert!(
            m.layout(SW).card.h < vide.h,
            "sans batterie ni luminosité : plus court"
        );
        assert_eq!(model(9).layout(SW).notif_rows.len(), 4, "limité à 4 lignes");
    }

    #[test]
    fn clics_donnent_les_bonnes_actions() {
        let mut m = model(2);
        let l = m.layout(SW);
        let centre = |r: Rect| (r.x + r.w / 2, r.y + r.h / 2);
        let (x, y) = centre(l.tiles[1]);
        assert_eq!(m.press(SW, x, y), Action::ToggleDnd);
        let (x, y) = centre(l.tiles[2]);
        assert_eq!(m.press(SW, x, y), Action::ToggleGlass);
        let (x, y) = centre(l.tiles[3]);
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
        let (x, y) = centre(l.clear);
        assert_eq!(m.press(SW, x, y), Action::ClearHistory);
        let (x, y) = centre(l.power[2]);
        assert_eq!(m.press(SW, x, y), Action::Power(PowerAction::PowerOff));
        let (x, y) = centre(l.power[0]);
        assert_eq!(m.press(SW, x, y), Action::Power(PowerAction::Suspend));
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
            "NOTIFICATIONS",
            "Tout effacer",
            "Titre 0",
            "il y a 1 min",
            "Veille",
            "Redémarrer",
            "Éteindre",
        ] {
            assert!(t.contains(&attendu), "manque « {attendu} » dans {t:?}");
        }
        let mut vide = Recorder::new(SW, 720);
        model(0).paint(&mut vide, &th, SW);
        assert!(vide.texts().contains(&"Aucune notification"));
        assert!(!vide.texts().contains(&"Tout effacer"));
    }

    #[test]
    fn rendu_sans_materiel_ne_panique_pas() {
        let th = Theme::CANONIQUE;
        let mut m = model(0);
        m.snap = Snapshot::default();
        let mut rec = Recorder::new(SW, 720);
        m.paint(&mut rec, &th, SW);
        assert!(rec.texts().contains(&"Pas de carte son"));
        assert!(rec.texts().contains(&"Absent"));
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
        let th = Theme::from_config(&cfg);
        let wall = yaor_assets::wallpaper_argb(
            &format!("{assets}/fond_ecran.png"),
            true,
            sw as u32,
            sh as u32,
        );
        let kit = yaor_ui::GlassKit::build(&cfg, (sw, sh), wall.clone()).expect("verre");
        let mut m = model(3);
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
        }
    }
}
