//! Processus d'invite (`yaor-keyring --prompt`) : dialogue de saisie du
//! mot de passe du trousseau (lot J2, ADR-035 décision C — pattern J1).
//!
//! Le démon détient les pipes de ce processus et parle le protocole de
//! lignes ci-dessous sur stdin/stdout ; la fenêtre est un dialogue yaor-app
//! (thème du bureau, Caméléon compris). **Le secret ne transite que par ces
//! pipes** — jamais en argv, environnement ni journaux.
//!
//! # Protocole (lignes)
//!
//! - démon → invite : `MESSAGE <texte>` (contexte, pour quoi),
//!   `PROMPT <libellé>` (active le champ), `ERROR <texte>` (échec PAM —
//!   nouvel essai possible), `DONE` (fermeture) ;
//! - invite → démon : `RESPONSE <valeur échappée>` (soumission),
//!   `CANCEL` (Échap / bouton Annuler).
//!
//! Échappement : `\` → `\\`, saut de ligne → `\n` (la saisie est une ligne ;
//! l'échappement protège le protocole). La mort du stdin (démon arrêté)
//! ferme aussi le dialogue.

use std::io::{BufRead, Write};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use yaor_app::{App, Key, KeyInput, Pointer, Reply, Sizes, BTN_LEFT};
use yaor_ui::text::Weight;
use yaor_ui::widgets::{self, ButtonKind, ButtonState};
use yaor_ui::{Painter, Rect, Theme};

/// Évènement reçu du démon (fil de lecture stdin → tick).
enum PromptEvent {
    /// Ligne protocole du démon (MESSAGE/PROMPT/ERROR/DONE).
    Line(String),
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
    let ctx_h = 3 * line_ctx; // contexte : trois lignes au maximum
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
    /// Contexte (pour quoi le trousseau demande le mot de passe).
    context: String,
    /// Libellé de l'invite courante.
    label: String,
    /// Saisie masquée (le trousseau ne demande que des secrets).
    input: String,
    /// Champ actif (PROMPT reçu, pas encore DONE).
    active: bool,
    /// Dernière erreur (PAM — nouvel essai possible).
    error: Option<String>,
    /// Terminal reçu (DONE) — le dialogue se ferme au tick suivant.
    done: bool,
}

impl PromptDialog {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        // Fil de lecture stdin : lignes → évènements ; EOF → Eof.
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
                        if tx.send(PromptEvent::Line(line.trim_end().to_string())).is_err() {
                            break;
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
            input: String::new(),
            active: false,
            error: None,
            done: false,
        }
    }

    /// Envoie une réponse au démon (stdout — pipe détenu par le démon).
    fn send(&self, reply: &str) {
        let mut out = std::io::stdout();
        let _ = out.write_all(reply.as_bytes());
        let _ = out.write_all(b"\n");
        let _ = out.flush();
    }

    fn field_active(&self) -> bool {
        self.active && !self.done
    }

    fn submit(&mut self) -> Reply {
        if !self.field_active() {
            return Reply::none();
        }
        self.send(&format!("RESPONSE {}", escape(&self.input)));
        // Le champ reste affiché jusqu'à DONE (succès) ou ERROR (retry).
        Reply::redraw()
    }

    fn cancel(&mut self) -> Reply {
        if self.done {
            return Reply::none();
        }
        self.send("CANCEL");
        Reply::redraw()
    }
}

impl App for PromptDialog {
    fn app_id(&self) -> &'static str {
        "yaor-keyring"
    }

    fn title(&self) -> String {
        "Trousseau de clés".to_string()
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
                PromptEvent::Line(line) => {
                    if let Some(rest) = line.strip_prefix("MESSAGE ") {
                        self.context = unescape(rest);
                        self.error = None;
                        redraw = true;
                    } else if let Some(rest) = line.strip_prefix("PROMPT ") {
                        self.label = unescape(rest);
                        self.input.clear();
                        self.error = None;
                        self.active = true;
                        redraw = true;
                    } else if let Some(rest) = line.strip_prefix("ERROR ") {
                        self.error = Some(unescape(rest));
                        self.input.clear();
                        redraw = true;
                    } else if line == "DONE" {
                        self.done = true;
                        quit = true;
                        redraw = true;
                    }
                }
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

        // Contexte (pour quoi) — trois lignes maximum.
        if self.context.is_empty() {
            p.text(
                "Ouverture du trousseau de clés…",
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

        // Invite + champ de saisie (masqué).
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
            } else {
                "•".repeat(self.input.chars().count())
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

        // Dernière erreur (nouvel essai possible).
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

/// Échappe une valeur pour le protocole (une ligne).
fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            other => out.push(other),
        }
    }
    out
}

/// Déchappe une valeur protocole.
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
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
        assert!(l.ok.x + l.ok.w <= 520);
        assert!(l.ok.y + l.ok.h <= 280);
        assert!(l.cancel.x >= l.cancel.w);
        assert!(l.cancel.x + l.cancel.w <= l.ok.x);
        assert!(l.context.y < l.label.y);
        assert!(l.label.y < l.field.y);
        assert!(l.field.y < l.note.y);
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
    fn une_fenetre_minimal_ne_chevaute_pas() {
        let l = layout(440, 240);
        assert!(l.ok.x >= l.cancel.x);
        assert!(l.cancel.x >= 24);
        assert!(l.field.w > 100);
    }

    #[test]
    fn echappement_protocole() {
        assert_eq!(escape("simple"), "simple");
        assert_eq!(escape("a\\b"), "a\\\\b");
        assert_eq!(escape("a\nb"), "a\\nb");
        assert_eq!(unescape("a\\\\b"), "a\\b");
        assert_eq!(unescape("a\\nb"), "a\nb");
        assert_eq!(unescape(&escape("mot de passe § ü")), "mot de passe § ü");
    }
}