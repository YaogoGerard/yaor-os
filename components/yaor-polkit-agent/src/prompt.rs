//! Processus d'invite (`yaor-polkit-agent --prompt`) : dialogue de saisie
//! du secret polkit (lot J1, ADR-035).
//!
//! Le démon détient les pipes du helper setuid et parle le protocole
//! [crate::protocol] sur stdin/stdout de ce processus ; la fenêtre est un
//! dialogue yaor-app (thème du bureau, Caméléon compris). Le secret ne
//! transite que par ces pipes — jamais en argv, environnement ni journaux.
//!
//! Cycle : `MESSAGE` (contexte polkit) → `PROMPT`/`VISIBLE` (champ de
//! saisie) → l'utilisateur soumet (`RESPONSE`) ou annule (`CANCEL`) → le
//! démon relaye vers le helper → erreurs PAM (`ERROR`, nouvel essai) →
//! `DONE` (fermeture). La mort du stdin (démon arrêté) ferme aussi le
//! dialogue.

use std::io::{BufRead, Write};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use yaor_app::{App, Key, KeyInput, Pointer, Reply, Sizes, BTN_LEFT};
use yaor_ui::text::Weight;
use yaor_ui::widgets::{self, ButtonKind, ButtonState};
use yaor_ui::{Painter, Rect, Theme};

use crate::protocol::{self, DaemonMessage, PromptReply};

/// Évènement reçu du démon (fil de lecture stdin → tick).
enum PromptEvent {
    Msg(DaemonMessage),
    /// stdin fermé : le démon est mort — l'invite se ferme.
    Eof,
}

/// Géométrie du dialogue (pure — partagée par paint et pointer).
struct Layout {
    context: Rect,
    label: Rect,
    field: Rect,
    note: Rect,
    ok: Rect,
    cancel: Rect,
}

fn layout(w: i32, h: i32) -> Layout {
    const PAD: i32 = 24;
    const GAP: i32 = 12;
    let inner_w = (w - 2 * PAD).max(1);
    let line_ctx = yaor_ui::text::text_height(11);
    let ctx_h = 3 * line_ctx; // message polkit : trois lignes au maximum
    let label_h = yaor_ui::text::text_height(12);
    let note_h = yaor_ui::text::text_height(11);
    let btn_h = widgets::BUTTON_H;
    let ok_w = widgets::button_width("OK");
    let cancel_w = widgets::button_width("Annuler");
    let ok = Rect { x: w - PAD - ok_w, y: h - PAD - btn_h, w: ok_w, h: btn_h };
    let cancel = Rect {
        x: (ok.x - GAP - cancel_w).max(PAD),
        y: ok.y,
        w: cancel_w,
        h: btn_h,
    };
    let mut y = PAD;
    let context = Rect { x: PAD, y, w: inner_w, h: ctx_h };
    y += ctx_h + 14;
    let label = Rect { x: PAD, y, w: inner_w, h: label_h };
    y += label_h + 8;
    let field = Rect { x: PAD, y, w: inner_w, h: widgets::FIELD_H };
    y += widgets::FIELD_H + 10;
    let note = Rect { x: PAD, y, w: inner_w, h: note_h };
    Layout { context, label, field, note, ok, cancel }
}

fn inside(r: Rect, x: i32, y: i32) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}

pub struct PromptDialog {
    rx: Receiver<PromptEvent>,
    /// Message de contexte polkit (pour quoi).
    context: String,
    /// Libellé de l'invite PAM courante.
    label: String,
    /// Saisie masquée (mot de passe) ou visible.
    hidden: bool,
    /// Saisie en cours (le secret ne quitte pas ce buffer + le pipe).
    input: String,
    /// Dernière erreur PAM (retry).
    error: Option<String>,
    /// Terminal reçu (DONE) — le dialogue se ferme au tick suivant.
    done: bool,
}

impl PromptDialog {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        // Fil de lecture stdin : lignes → messages du protocole ; EOF → Eof.
        thread::spawn(move || {
            let mut reader = std::io::stdin().lock();
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => {
                        let _ = tx.send(PromptEvent::Eof);
                        break;
                    }
                    Ok(_) => {
                        if let Some(msg) = protocol::parse_daemon_line(&line) {
                            if tx.send(PromptEvent::Msg(msg)).is_err() {
                                break;
                            }
                        }
                    }
                    Err(_) => {
                        let _ = tx.send(PromptEvent::Eof);
                        break;
                    }
                }
            }
        });
        Self {
            rx,
            context: String::new(),
            label: String::new(),
            hidden: true,
            input: String::new(),
            error: None,
            done: false,
        }
    }

    /// Envoie une réponse au démon (stdout — pipe détenu par le démon).
    fn send(&self, reply: PromptReply) {
        let line = match reply {
            PromptReply::Response(value) => format!("RESPONSE {}\n", protocol::escape(&value)),
            PromptReply::Cancel => "CANCEL\n".to_string(),
        };
        let mut out = std::io::stdout();
        let _ = out.write_all(line.as_bytes());
        let _ = out.flush();
    }

    fn field_active(&self) -> bool {
        !self.label.is_empty() && !self.done
    }

    fn submit(&mut self) -> Reply {
        if !self.field_active() {
            return Reply::none();
        }
        self.send(PromptReply::Response(self.input.clone()));
        // Le champ reste affiché jusqu'à DONE (succès) ou ERROR (retry PAM).
        Reply::redraw()
    }

    fn cancel(&mut self) -> Reply {
        if self.done {
            return Reply::none();
        }
        self.send(PromptReply::Cancel);
        Reply::redraw()
    }
}

impl App for PromptDialog {
    fn app_id(&self) -> &'static str {
        "yaor-polkit-agent"
    }

    fn title(&self) -> String {
        "Authentification requise".to_string()
    }

    fn sizes(&self) -> Sizes {
        Sizes { min: (440, 240), pref: (520, 280) }
    }

    fn tick_interval(&self) -> Option<Duration> {
        Some(Duration::from_millis(100))
    }

    fn tick(&mut self) -> Reply {
        let mut redraw = false;
        let mut quit = false;
        while let Ok(event) = self.rx.try_recv() {
            match event {
                PromptEvent::Eof => quit = true,
                PromptEvent::Msg(msg) => match msg {
                    DaemonMessage::Message(text) => {
                        self.context = text;
                        redraw = true;
                    }
                    DaemonMessage::Prompt(text) => {
                        self.label = text;
                        self.hidden = true;
                        self.input.clear();
                        self.error = None;
                        redraw = true;
                    }
                    DaemonMessage::Visible(text) => {
                        self.label = text;
                        self.hidden = false;
                        self.input.clear();
                        self.error = None;
                        redraw = true;
                    }
                    DaemonMessage::Info(_) => {
                        // Les informations PAM ne sont pas affichées en v1
                        // (le champ et les erreurs portent l'essentiel).
                    }
                    DaemonMessage::Error(text) => {
                        self.error = Some(text);
                        self.input.clear();
                        redraw = true;
                    }
                    DaemonMessage::Done(_) => quit = true,
                },
            }
        }
        if quit {
            return Reply { redraw: true, quit: true, ..Default::default() };
        }
        if redraw {
            Reply::redraw()
        } else {
            Reply::none()
        }
    }

    fn key(&mut self, k: KeyInput) -> Reply {
        if self.done {
            return Reply::none();
        }
        match k.key {
            Key::Enter => self.submit(),
            Key::Escape => self.cancel(),
            Key::Backspace => {
                if self.field_active() {
                    self.input.pop();
                    Reply::redraw()
                } else {
                    Reply::none()
                }
            }
            _ => {
                if let Some(c) = k.text() {
                    if self.field_active() {
                        self.input.push(c);
                        Reply::redraw()
                    } else {
                        Reply::none()
                    }
                } else {
                    Reply::none()
                }
            }
        }
    }

    fn pointer(&mut self, e: Pointer, w: i32, h: i32) -> Reply {
        let Pointer::Press { x, y, button } = e else {
            return Reply::none();
        };
        if button != BTN_LEFT {
            return Reply::none();
        }
        let l = layout(w, h);
        if inside(l.ok, x, y) {
            self.submit()
        } else if inside(l.cancel, x, y) {
            self.cancel()
        } else {
            Reply::none()
        }
    }

    fn paint(&mut self, p: &mut dyn Painter, th: &Theme, w: i32, h: i32) {
        let l = layout(w, h);
        let line_ctx = yaor_ui::text::text_height(11);

        // Message de contexte polkit (trois lignes maximum).
        if self.context.is_empty() {
            p.text(
                "Authentification en cours…",
                l.context.x,
                l.context.y,
                11,
                Weight::Regular,
                th.text_muted,
            );
        } else {
            let lines = yaor_ui::wrap_text(p, &self.context, l.context.w, 11, Weight::Regular, 3);
            for (i, line) in lines.iter().enumerate() {
                p.text(
                    line,
                    l.context.x,
                    l.context.y + i as i32 * line_ctx,
                    11,
                    Weight::Regular,
                    th.text_gray,
                );
            }
        }

        // Invite PAM + champ de saisie.
        if self.field_active() {
            if !self.label.is_empty() {
                p.text(
                    &self.label,
                    l.label.x,
                    l.label.y,
                    12,
                    Weight::Regular,
                    th.text_fg,
                );
            }
            let display = if self.input.is_empty() {
                "Mot de passe".to_string()
            } else if self.hidden {
                "•".repeat(self.input.chars().count())
            } else {
                self.input.clone()
            };
            widgets::field(
                p,
                th,
                l.field.x,
                l.field.y,
                l.field.w,
                &display,
                self.input.is_empty(),
                true,
                None,
            );
        }

        // Dernière erreur PAM (nouvel essai possible).
        if let Some(err) = &self.error {
            p.text(err, l.note.x, l.note.y, 11, Weight::Regular, th.danger);
        }

        // Boutons (Annuler fantôme, OK primaire) — ancrés en bas à droite.
        widgets::button(
            p,
            th,
            ButtonKind::Ghost,
            ButtonState::Rest,
            "Annuler",
            l.cancel.x,
            l.cancel.y,
        );
        widgets::button(
            p,
            th,
            ButtonKind::Primary,
            ButtonState::Rest,
            "OK",
            l.ok.x,
            l.ok.y,
        );
    }
}

/// Point d'entrée du mode invite : boucle yaor-app jusqu'à DONE/EOF.
pub fn run() -> std::process::ExitCode {
    yaor_app::run(PromptDialog::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_geometrie_tient_dans_la_fenetre() {
        let l = layout(520, 280);
        // Boutons en bas à droite, sans chevauchement.
        assert!(l.ok.x + l.ok.w <= 520);
        assert!(l.ok.y + l.ok.h <= 280);
        assert!(l.cancel.x >= l.cancel.w); // pas de bord négatif
        assert!(l.cancel.x + l.cancel.w <= l.ok.x); // Annuler à gauche de OK
        // Empilement vertical : contexte → label → champ → note.
        assert!(l.context.y < l.label.y);
        assert!(l.label.y < l.field.y);
        assert!(l.field.y < l.note.y);
        // Le champ et la note restent au-dessus des boutons.
        assert!(l.note.y + l.note.h < l.ok.y + 40);
    }

    #[test]
    fn les_clics_tombent_bons() {
        let l = layout(520, 280);
        assert!(inside(l.ok, l.ok.x + 2, l.ok.y + 2));
        assert!(inside(l.cancel, l.cancel.x + 2, l.cancel.y + 2));
        assert!(!inside(l.ok, l.cancel.x, l.cancel.y));
        assert!(!inside(l.cancel, l.ok.x, l.ok.y));
        assert!(!inside(l.ok, 0, 0));
    }

    #[test]
    fn une_fenetre_minimal_ne_chevaut_e_pas() {
        let l = layout(440, 240);
        assert!(l.ok.x >= l.cancel.x);
        assert!(l.cancel.x >= 24);
        assert!(l.field.w > 100);
    }
}
