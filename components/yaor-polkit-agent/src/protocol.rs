//! Protocole de lignes entre le démon (`yaor-polkit-agent`) et le processus
//! d'invite (`yaor-polkit-agent --prompt`) — lot J1, ADR-035.
//!
//! Le démon détient les pipes du helper setuid ; le processus d'invite
//! possède la fenêtre de saisie (squelette yaor-app). Les deux se parlent
//! par lignes :
//!
//! - démon → invite (stdin) :
//!   - `MESSAGE <texte>`   — message de contexte polkit (pour quoi) ;
//!   - `PROMPT <texte>`    — invite PAM masquée (mot de passe) ;
//!   - `VISIBLE <texte>`   — invite PAM visible ;
//!   - `INFO <texte>`      — information à afficher ;
//!   - `ERROR <texte>`     — erreur à afficher (retry PAM) ;
//!   - `DONE success|failure` — terminal : l'invite se ferme.
//! - invite → démon (stdout) :
//!   - `RESPONSE <texte>`  — saisie de l'utilisateur ;
//!   - `CANCEL`            — annulation.
//!
//! Échappement minimal (protocole maison, pas g_strescape) : `\` → `\\`,
//! newline → `\n`, carriage return → `\r`. Le texte est toujours le
//! remainder de la ligne (les espaces sont préservés). Le secret ne voyage
//! que par ces pipes — jamais en argv, environnement ou journaux.

/// Échappe un texte pour une ligne du protocole (les trois séquences
/// ambiguës : backslash, newline, carriage return).
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

/// Déchappe un texte de ligne du protocole (inverse de [escape]). Une
/// séquence inconnue est conservée telle quelle (backslash + caractère).
pub fn unescape(escaped: &str) -> String {
    let mut out = String::with_capacity(escaped.len());
    let mut chars = escaped.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Message du démon vers l'invite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DaemonMessage {
    /// Message de contexte polkit.
    Message(String),
    /// Invite PAM masquée (mot de passe).
    Prompt(String),
    /// Invite PAM visible.
    Visible(String),
    /// Information à afficher.
    Info(String),
    /// Erreur à afficher (la saisie reste ouverte pour un nouvel essai).
    Error(String),
    /// Terminal : `true` = authentification réussie.
    Done(bool),
}

/// Réponse de l'invite au démon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptReply {
    /// Saisie de l'utilisateur (mot de passe ou texte visible).
    Response(String),
    /// Annulation explicite (Échap / bouton Annuler).
    Cancel,
}

/// Traduit une ligne du démon (stdin de l'invite). `None` = ligne vide ou
/// non reconnue (ignorée — un flux corrompu ne doit pas tuer l'invite).
pub fn parse_daemon_line(raw: &str) -> Option<DaemonMessage> {
    let line = raw.trim_end_matches(['\r', '\n']);
    if line.is_empty() {
        return None;
    }
    if let Some(rest) = line.strip_prefix("MESSAGE ") {
        return Some(DaemonMessage::Message(unescape(rest)));
    }
    if let Some(rest) = line.strip_prefix("PROMPT ") {
        return Some(DaemonMessage::Prompt(unescape(rest)));
    }
    if let Some(rest) = line.strip_prefix("VISIBLE ") {
        return Some(DaemonMessage::Visible(unescape(rest)));
    }
    if let Some(rest) = line.strip_prefix("INFO ") {
        return Some(DaemonMessage::Info(unescape(rest)));
    }
    if let Some(rest) = line.strip_prefix("ERROR ") {
        return Some(DaemonMessage::Error(unescape(rest)));
    }
    if let Some(rest) = line.strip_prefix("DONE ") {
        return Some(DaemonMessage::Done(rest == "success"));
    }
    None
}

/// Traduit une ligne de l'invite (stdout du démon). `None` = ligne vide ou
/// non reconnue.
pub fn parse_prompt_line(raw: &str) -> Option<PromptReply> {
    let line = raw.trim_end_matches(['\r', '\n']);
    if line == "CANCEL" {
        return Some(PromptReply::Cancel);
    }
    if let Some(rest) = line.strip_prefix("RESPONSE ") {
        return Some(PromptReply::Response(unescape(rest)));
    }
    None
}

/// Sérialise une ligne `TYPE <texte>` (échappement inclus).
pub fn line(kind: &str, text: &str) -> String {
    format!("{kind} {}\n", escape(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_dechappe_aller_retour() {
        for texte in [
            "mot de passe",
            "avec des\\backslashes",
            "avec\ndes\nlignes",
            "retour\rchariot",
            "mixte\\\n\rtexte",
            " accents éàçù ",
            "",
        ] {
            assert_eq!(unescape(&escape(texte)), texte, "roundtrip pour {texte:?}");
        }
    }

    #[test]
    fn unescape_conserve_les_sequences_inconnues() {
        assert_eq!(unescape(r"\x"), r"\x");
        assert_eq!(unescape("fin\\"), "fin\\");
        assert_eq!(unescape(r"\n"), "\n");
    }

    #[test]
    fn parse_lignes_du_demon() {
        assert_eq!(
            parse_daemon_line("MESSAGE Authentication is required\\nfor mount"),
            Some(DaemonMessage::Message(
                "Authentication is required\nfor mount".to_string()
            ))
        );
        assert_eq!(
            parse_daemon_line("PROMPT Mot de passe : "),
            Some(DaemonMessage::Prompt("Mot de passe : ".to_string()))
        );
        assert_eq!(
            parse_daemon_line("VISIBLE Identifiant : "),
            Some(DaemonMessage::Visible("Identifiant : ".to_string()))
        );
        assert_eq!(
            parse_daemon_line("INFO Bienvenue"),
            Some(DaemonMessage::Info("Bienvenue".to_string()))
        );
        assert_eq!(
            parse_daemon_line("ERROR Mot de passe incorrect"),
            Some(DaemonMessage::Error("Mot de passe incorrect".to_string()))
        );
        assert_eq!(parse_daemon_line("DONE success"), Some(DaemonMessage::Done(true)));
        assert_eq!(parse_daemon_line("DONE failure"), Some(DaemonMessage::Done(false)));
        assert_eq!(parse_daemon_line(""), None);
        assert_eq!(parse_daemon_line("BRUIT inconnu"), None);
    }

    #[test]
    fn parse_lignes_de_l_invite() {
        assert_eq!(
            parse_prompt_line("RESPONSE secret\\123"),
            Some(PromptReply::Response("secret\\123".to_string()))
        );
        assert_eq!(parse_prompt_line("CANCEL"), Some(PromptReply::Cancel));
        assert_eq!(parse_prompt_line(""), None);
        assert_eq!(parse_prompt_line("BRUIT"), None);
    }

    #[test]
    fn line_serialise_avec_saut_de_ligne_final() {
        assert_eq!(line("PROMPT", "Mot de passe : "), "PROMPT Mot de passe : \n");
        assert_eq!(line("MESSAGE", "a\nb"), "MESSAGE a\\nb\n");
    }
}
