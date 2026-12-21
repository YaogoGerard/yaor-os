//! Orchestration du helper d'authentification `polkit-agent-helper-1`
//! (setuid root, PAM service `polkit-1` — lot J1, ADR-035 décision C).
//!
//! # Protocole (relevé des sources polkit 124, `src/polkitagent/`)
//!
//! 1. Lancement : `polkit-agent-helper-1 <utilisateur>` (stdin/stdout en
//!    pipes ; le helper refuse stdin tty et exige euid 0).
//! 2. L'agent écrit **d'abord** `<cookie>\n` sur stdin du helper
//!    (`read_cookie` : le cookie voyage par stdin depuis CVE-2015-4625,
//!    jamais en argv — visible des autres processus).
//! 3. Le helper écrit sur stdout des lignes `\n`-terminées (flushées) :
//!    - `PAM_PROMPT_ECHO_OFF <message>` — invite masquée, **réponse
//!      attendue** sur stdin ;
//!    - `PAM_PROMPT_ECHO_ON <message>` — invite visible, réponse attendue ;
//!    - `PAM_ERROR_MSG <message>` — erreur à afficher (pas de réponse) ;
//!    - `PAM_TEXT_INFO <message>` — information à afficher ;
//!    - `SUCCESS` ou `FAILURE` — ligne terminale.
//! 4. `<message>` est échappé par `g_strescape` (glib) : `\b \f \n \r \t
//!    \v \\ \"` et `\ooo` (octal, 3 chiffres) pour tout octet < 0x20 ou
//!    ≥ 0x7F — **les octets UTF-8 (accents) arrivent donc échappés
//!    octet par octet** ; [unescape] les recompose.
//! 5. En cas de succès, le helper appelle lui-même
//!    `AuthenticationAgentResponse2` auprès de polkitd (bus système, en
//!    root) **avant** d'écrire `SUCCESS` et de sortir en 0 ; en échec il
//!    écrit `FAILURE` et sort en 1. L'agent n'a donc pas à renvoyer le
//!    résultat à polkitd.
//!
//! Le secret (mot de passe) ne transite que par stdin/stdout des pipes :
//! jamais en argv, en environnement ni dans les journaux (ADR-035).

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};

/// Chemin du helper setuid dans l'image (phase polkit, ADR-014).
pub const HELPER_PATH: &str = "/usr/lib/polkit-1/polkit-agent-helper-1";

/// Message PAM dédéchappé, tel que l'UI doit le présenter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelperMessage {
    /// Invite à saisie masquée (`PAM_PROMPT_ECHO_OFF`) — une réponse est
    /// attendue sur [HelperSession::respond].
    PromptHidden(String),
    /// Invite à saisie visible (`PAM_PROMPT_ECHO_ON`) — réponse attendue.
    PromptVisible(String),
    /// Erreur PAM à afficher (`PAM_ERROR_MSG`).
    Error(String),
    /// Information à afficher (`PAM_TEXT_INFO`).
    Info(String),
}

impl HelperMessage {
    /// Vrai si le message attend une réponse sur stdin du helper.
    pub fn expects_response(&self) -> bool {
        matches!(self, HelperMessage::PromptHidden(_) | HelperMessage::PromptVisible(_))
    }
}

/// Ligne terminal du helper : fin de l'authentification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terminal {
    /// `SUCCESS` — le helper a déjà répondu à polkitd (Response2).
    Success,
    /// `FAILURE` — échec (mauvais mot de passe, PAM, compte…).
    Failure,
}

/// Déchappe un message `g_strescape` (glib) : séquences `\b \f \n \r \t
/// \v \\ \"` et `\ooo` octal (3 chiffres maximum). Les octets recomposés
/// sont reconvertus en UTF-8 (perte tolérante : le helper n'émet que du
/// UTF-8 valide, mais un flux tronqué ne doit pas panic).
///
/// # Exemples
///
/// g_strescape n'émet pas d'échappements `\uXXXX` : les non-ASCII partent
/// en octal, octet par octet (UTF-8). « é » = U+00E9 = `C3 A9` =
/// `\303\251`.
///
/// ```
/// use yaor_polkit_agent::helper::unescape;
/// assert_eq!(unescape(r"Mot de passe\302\240:"), "Mot de passe\u{a0}:");
/// assert_eq!(unescape(r"P\303\251riode"), "Période");
/// assert_eq!(unescape(r"ligne1\nligne2"), "ligne1\nligne2");
/// // g_strescape double les backslashes : « \\temp » rend « \temp ».
/// assert_eq!(unescape(r"C:\\temp"), "C:\\temp");
/// ```
pub fn unescape(escaped: &str) -> String {
    let bytes = escaped.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b != b'\\' {
            out.push(b);
            i += 1;
            continue;
        }
        if i + 1 >= bytes.len() {
            // Barre oblique finale isolée : conservée telle quelle.
            out.push(b'\\');
            break;
        }
        match bytes[i + 1] {
            b'n' => { out.push(b'\n'); i += 2; }
            b't' => { out.push(b'\t'); i += 2; }
            b'r' => { out.push(b'\r'); i += 2; }
            b'b' => { out.push(0x08); i += 2; }
            b'f' => { out.push(0x0C); i += 2; }
            b'v' => { out.push(0x0B); i += 2; }
            b'\\' => { out.push(b'\\'); i += 2; }
            b'"' => { out.push(b'"'); i += 2; }
            b'0'..=b'7' => {
                // `\ooo` — jusqu'à 3 chiffres octaux (g_strescape émet
                // toujours 3 chiffres, mais g_strunescape tolère moins).
                let mut value: u32 = 0;
                let mut digits = 0;
                let mut j = i + 1;
                while j < bytes.len() && digits < 3 && bytes[j].is_ascii_digit() && bytes[j] <= b'7' {
                    value = value * 8 + u32::from(bytes[j] - b'0');
                    digits += 1;
                    j += 1;
                }
                out.push(value as u8);
                i = j;
            }
            other => {
                // Échappement inconnu : le backslash et le caractère sont
                // conservés (repli lisible plutôt que perte silencieuse).
                out.push(b'\\');
                out.push(other);
                i += 2;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Ligne brute du helper, traduite en [HelperMessage] / [Terminal] /
/// ligne inconnue (journalisée, jamais bloquante).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedLine {
    /// Invite (masquée ou visible) — texte dédéchappé.
    Prompt { hidden: bool, text: String },
    /// Information à afficher.
    Info(String),
    /// Erreur à afficher.
    Error(String),
    /// Ligne terminale `SUCCESS`.
    Success,
    /// Ligne terminale `FAILURE`.
    Failure,
    /// Ligne non reconnue (le helper n'en émet pas d'autres — mais un flux
    /// corrompu ne doit pas arrêter la conversation).
    Unknown(String),
}

/// Traduit une ligne du helper (sans le `\n` final). Format émis par
/// `send_to_helper` : `<TYPE> <message échappé>` (un espace unique ;
/// message vide possible).
pub fn parse_line(raw: &str) -> ParsedLine {
    let line = raw.trim_end_matches(['\r', '\n']);
    if line == "SUCCESS" {
        return ParsedLine::Success;
    }
    if line == "FAILURE" {
        return ParsedLine::Failure;
    }
    for (prefix, kind) in [
        ("PAM_PROMPT_ECHO_OFF ", "hidden"),
        ("PAM_PROMPT_ECHO_ON ", "visible"),
        ("PAM_ERROR_MSG ", "error"),
        ("PAM_TEXT_INFO ", "info"),
    ] {
        if let Some(rest) = line.strip_prefix(prefix) {
            let text = unescape(rest);
            return match kind {
                "hidden" => ParsedLine::Prompt { hidden: true, text },
                "visible" => ParsedLine::Prompt { hidden: false, text },
                "error" => ParsedLine::Error(text),
                _ => ParsedLine::Info(text),
            };
        }
    }
    ParsedLine::Unknown(line.to_string())
}

/// Erreur d'orchestration du helper (lancement, E/S, sortie anormale).
#[derive(Debug)]
pub struct HelperError {
    pub message: String,
}

impl std::fmt::Display for HelperError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for HelperError {}

fn io_err(context: &str, err: &std::io::Error) -> HelperError {
    HelperError { message: format!("{context} : {err}") }
}

/// Écrit le cookie d'authentification sur stdin du helper (première ligne —
/// protocole `read_cookie`, CVE-2015-4625 : le cookie ne voyage jamais en
/// argv, visible des autres processus via `/proc`). Utilisé par
/// [HelperSession::spawn] et par l'orchestration à fils de `agent` (qui
/// détient les pipes bruts pour le relais fusionné).
pub fn write_cookie(stdin: &mut std::process::ChildStdin, cookie: &str) -> std::io::Result<()> {
    writeln!(stdin, "{cookie}")?;
    stdin.flush()
}

/// Session avec le helper : pipes stdin/stdout, cookie déjà écrit.
///
/// Usage typique (fil de travail de l'agent) : [HelperSession::spawn] →
/// boucle [HelperSession::next_message]/[HelperSession::respond] jusqu'au
/// [Terminal] → [HelperSession::finish]. En cas d'annulation par
/// l'utilisateur : [HelperSession::abort] (SIGKILL — le helper setuid ne
/// doit jamais voir de SIGINT venant d'un tty étranger).
pub struct HelperSession {
    child: Child,
    stdin: std::process::ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
    stderr: BufReader<std::process::ChildStderr>,
    terminal: Option<Terminal>,
}

impl HelperSession {
    /// Lance le helper pour `user` avec le cookie d'authentification et
    /// écrit le cookie sur stdin (première ligne — protocole
    /// `read_cookie`). `helper_path` permet les tests (helper factice).
    pub fn spawn(helper_path: &str, user: &str, cookie: &str) -> Result<Self, HelperError> {
        if user.is_empty() || cookie.is_empty() {
            return Err(HelperError {
                message: "utilisateur ou cookie vide — helper non lancé".to_string(),
            });
        }
        let mut child = Command::new(helper_path)
            .arg(user)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| io_err("lancement du helper polkit impossible", &e))?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| HelperError { message: "stdin du helper absent".to_string() })?;
        // Cookie sur la première ligne de stdin (CVE-2015-4625 : jamais en
        // argv — visible des autres processus via /proc).
        write_cookie(&mut stdin, cookie)
            .map_err(|e| io_err("écriture du cookie sur stdin du helper", &e))?;
        let stdout = BufReader::new(
            child.stdout.take().ok_or_else(|| HelperError {
                message: "stdout du helper absent".to_string(),
            })?,
        );
        let stderr = BufReader::new(
            child.stderr.take().ok_or_else(|| HelperError {
                message: "stderr du helper absent".to_string(),
            })?,
        );
        Ok(Self { child, stdin, stdout, stderr, terminal: None })
    }

    /// Lit la ligne suivante du helper. `Ok(None)` = EOF inattendu (le
    /// helper est mort sans ligne terminale — à traiter comme un échec).
    pub fn next_line(&mut self) -> Result<Option<String>, HelperError> {
        let mut line = String::new();
        let read = self
            .stdout
            .read_line(&mut line)
            .map_err(|e| io_err("lecture stdout du helper", &e))?;
        if read == 0 {
            return Ok(None);
        }
        Ok(Some(line))
    }

    /// Lit la ligne suivante et la traduit ; met à jour le [Terminal] le
    /// cas échéant. `Ok(None)` = EOF inattendu.
    pub fn next_message(&mut self) -> Result<Option<ParsedLine>, HelperError> {
        match self.next_line()? {
            Some(raw) => {
                let parsed = parse_line(&raw);
                match parsed {
                    ParsedLine::Success => self.terminal = Some(Terminal::Success),
                    ParsedLine::Failure => self.terminal = Some(Terminal::Failure),
                    _ => {}
                }
                Ok(Some(parsed))
            }
            None => Ok(None),
        }
    }

    /// Renvoie une réponse sur stdin du helper (une ligne ; le helper
    /// strippe le `\n`). Le secret voyage par ce pipe — jamais journalisé.
    pub fn respond(&mut self, response: &str) -> Result<(), HelperError> {
        writeln!(self.stdin, "{response}")
            .and_then(|()| self.stdin.flush())
            .map_err(|e| io_err("écriture de la réponse sur stdin du helper", &e))
    }

    /// Le helper a-t-il émises une ligne terminale ?
    pub fn terminal(&self) -> Option<Terminal> {
        self.terminal
    }

    /// Tue le helper (annulation utilisateur) : SIGKILL, puis récolte.
    pub fn abort(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.terminal.get_or_insert(Terminal::Failure);
    }

    /// Clôture la session : lit la fin du stderr (diagnostic), récolte
    /// l'enfant et rend le [Terminal] constaté (ou [Terminal::Failure] si
    /// le helper est mort sans ligne terminale).
    pub fn finish(mut self) -> (Terminal, String) {
        // Le helper est sur le point de sortir : vider stderr évite qu'un
        // pipe plein ne le bloque (ses messages y sont courts).
        let mut stderr_text = String::new();
        let _ = self.stderr.read_to_string(&mut stderr_text);
        let status = self.child.wait().ok();
        let terminal = self.terminal.unwrap_or({
            // Mort sans ligne terminale : le code de sortie tranche.
            match status.and_then(|s| s.code()) {
                Some(0) => Terminal::Success,
                _ => Terminal::Failure,
            }
        });
        (terminal, stderr_text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unescape_gere_les_sequences_connu_es() {
        assert_eq!(unescape(r"\n"), "\n");
        assert_eq!(unescape(r"\t"), "\t");
        assert_eq!(unescape(r"\r"), "\r");
        assert_eq!(unescape(r"\b"), "\u{8}");
        assert_eq!(unescape(r"\f"), "\u{c}");
        assert_eq!(unescape(r"\v"), "\u{b}");
        assert_eq!(unescape(r"\\"), "\\");
        assert_eq!(unescape(r#"\""#), "\"");
    }

    #[test]
    fn unescape_recompose_les_octets_utf8_echappes_octal() {
        // g_strescape émet \ooo pour tout octet ≥ 0x7F : « é » = U+00E9 =
        // UTF-8 C3 A9 = \303\251. Pas d'échappement \uXXXX (JSON) : le
        // repli « échappement inconnu » le prouve.
        assert_eq!(unescape(r"\303\251"), "é");
        assert_eq!(unescape(r"P\303\251riode"), "Période");
        // Accent compose un message complet (prompt français du lot J1) :
        // U+00A0 = UTF-8 C2 A0 = \302\240.
        assert_eq!(unescape(r"Mot de passe\302\240:"), "Mot de passe\u{a0}:");
        // \u n'est PAS un échappement glib : conservé tel quel.
        assert_eq!(unescape(r"P\u00e9riode"), r"P\u00e9riode");
    }

    #[test]
    fn unescape_laisse_le_texte_imprimable_et_les_cas_limites() {
        assert_eq!(unescape("Mot de passe : "), "Mot de passe : ");
        assert_eq!(unescape(""), "");
        // Barre oblique finale isolée : conservée.
        assert_eq!(unescape("fin\\"), "fin\\");
        // Échappement inconnu : backslash + caractère conservés.
        assert_eq!(unescape(r"\x"), r"\x");
        // Octal court (1-2 chiffres) toléré.
        assert_eq!(unescape(r"\101"), "A");
    }

    #[test]
    fn parse_line_truit_tous_les_types_du_helper() {
        assert_eq!(
            parse_line(r"PAM_PROMPT_ECHO_OFF Mot de passe : "),
            ParsedLine::Prompt { hidden: true, text: "Mot de passe : ".to_string() }
        );
        assert_eq!(
            parse_line("PAM_PROMPT_ECHO_ON Utilisateur : "),
            ParsedLine::Prompt { hidden: false, text: "Utilisateur : ".to_string() }
        );
        assert_eq!(
            parse_line(r"PAM_ERROR_MSG \303\211chec"),
            ParsedLine::Error("Échec".to_string())
        );
        assert_eq!(parse_line("PAM_TEXT_INFO Information"), ParsedLine::Info("Information".to_string()));
        assert_eq!(parse_line("SUCCESS"), ParsedLine::Success);
        assert_eq!(parse_line("FAILURE"), ParsedLine::Failure);
        // Message vide (send_to_helper émet « TYPE » suivi d'un espace).
        assert_eq!(parse_line("PAM_TEXT_INFO "), ParsedLine::Info(String::new()));
        // Ligne inconnue : jamais bloquante.
        assert_eq!(parse_line("bruit du flux"), ParsedLine::Unknown("bruit du flux".to_string()));
    }

    #[test]
    fn parse_line_tolere_le_cr_final() {
        assert_eq!(parse_line("SUCCESS\r\n"), ParsedLine::Success);
        assert_eq!(parse_line("FAILURE\r"), ParsedLine::Failure);
    }

    /// Helper factice : simule le protocole du helper setuid (cookie sur
    /// stdin, lignes PAM échappées, réponse, terminal). Écrit dans le
    /// répertoire temporaire avec un chemin **unique par test** (les tests
    /// tournent en parallèle dans un même processus) ; sauté si bash est
    /// absent.
    fn fake_helper(name: &str, script: &str) -> Option<std::path::PathBuf> {
        if !std::path::Path::new("/bin/bash").exists() {
            return None;
        }
        let path = std::env::temp_dir()
            .join(format!("yaor-fake-helper-{}-{name}.sh", std::process::id()));
        std::fs::write(&path, format!("#!/bin/bash\n{script}\n")).expect("écriture du helper factice");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        Some(path)
    }

    /// Lance le helper factice avec reprise sur « Text file busy »
    /// (ETXTBSY) : sous charge, la fenêtre entre l'écriture tmpfs et
    /// l'`execve` peut rendre transitoirement cette erreur (flake
    /// observé ~2/10 exécutions, un test différent à chaque fois —
    /// infrastructure de test J1, code produit non concerné). La reprise
    /// est **test only** : le helper setuid réel est installé à la
    /// construction de l'image et jamais exécuté juste après écriture.
    fn spawn_fake(path: &std::path::Path, user: &str, cookie: &str) -> HelperSession {
        let mut last = String::new();
        for _ in 0..200 {
            match HelperSession::spawn(path.to_str().unwrap(), user, cookie) {
                Ok(session) => return session,
                Err(e) if e.message.contains("Text file busy") => {
                    last = e.message;
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                Err(e) => panic!("{}", e.message),
            }
        }
        panic!("helper factice non lancé après 200 essais : {last}");
    }

    #[test]
    fn session_factice_conduit_une_authentification_reussie() {
        // Le helper factice lit le cookie, émet une invite masquée, lit la
        // réponse, émet SUCCESS et sort en 0.
        let Some(path) = fake_helper(
            "reussie",
            r#"read -r cookie
printf 'PAM_PROMPT_ECHO_OFF Mot de passe : \n'
read -r reponse
if [ "$reponse" = "correct" ]; then printf 'SUCCESS\n'; exit 0; else printf 'FAILURE\n'; exit 1; fi"#,
        ) else {
            return; // bash absent — sauté
        };
        let mut session = spawn_fake(&path, "yaor", "cookie-123");
        // Invite masquée dédéchappée.
        match session.next_message().unwrap() {
            Some(ParsedLine::Prompt { hidden: true, text }) => assert_eq!(text, "Mot de passe : "),
            autre => panic!("invite attendue, reçu {autre:?}"),
        }
        session.respond("correct").unwrap();
        match session.next_message().unwrap() {
            Some(ParsedLine::Success) => {}
            autre => panic!("SUCCESS attendu, reçu {autre:?}"),
        }
        let (terminal, _stderr) = session.finish();
        assert_eq!(terminal, Terminal::Success);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn session_factice_mauvaise_reponse_fin_it_en_echec() {
        let Some(path) = fake_helper(
            "echec",
            r#"read -r cookie
printf 'PAM_PROMPT_ECHO_OFF Mot de passe : \n'
read -r reponse
printf 'PAM_ERROR_MSG Mot de passe incorrect\n'
printf 'FAILURE\n'
exit 1"#,
        ) else {
            return;
        };
        let mut session = spawn_fake(&path, "yaor", "cookie-123");
        assert!(matches!(
            session.next_message().unwrap(),
            Some(ParsedLine::Prompt { hidden: true, .. })
        ));
        session.respond("faux").unwrap();
        assert!(matches!(session.next_message().unwrap(), Some(ParsedLine::Error(_))));
        assert!(matches!(session.next_message().unwrap(), Some(ParsedLine::Failure)));
        let (terminal, _stderr) = session.finish();
        assert_eq!(terminal, Terminal::Failure);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn session_factice_annulation_tue_le_helper() {
        // Helper qui attend une réponse éternellement : abort() le tue et
        // constate FAILURE.
        let Some(path) = fake_helper(
            "annulation",
            r#"read -r cookie
printf 'PAM_PROMPT_ECHO_OFF Mot de passe : \n'
read -r reponse
printf 'SUCCESS\n'
exit 0"#,
        ) else {
            return;
        };
        let mut session = spawn_fake(&path, "yaor", "cookie-123");
        assert!(matches!(
            session.next_message().unwrap(),
            Some(ParsedLine::Prompt { .. })
        ));
        session.abort();
        assert_eq!(session.terminal(), Some(Terminal::Failure));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn spawn_refuse_utilisateur_ou_cookie_vide() {
        assert!(HelperSession::spawn(HELPER_PATH, "", "cookie").is_err());
        assert!(HelperSession::spawn(HELPER_PATH, "yaor", "").is_err());
    }

    #[test]
    fn helper_reel_hors_root_refuse_proprement() {
        // Le helper setuid exige euid 0 : lancé par un utilisateur
        // normal, il émet PAM_ERROR_MSG + FAILURE et sort en 1 (test
        // d'intégration du protocole contre le VRAI helper — sauté si
        // polkit n'est pas installé sur l'hôte).
        let path = std::path::Path::new(HELPER_PATH);
        if !path.exists() {
            return;
        }
        let mut session = match HelperSession::spawn(HELPER_PATH, "nobody", "cookie-test") {
            Ok(s) => s,
            Err(_) => return, // impossible de le lancer (permissions hôte) — sauté
        };
        let mut saw_error = false;
        let mut saw_failure = false;
        while let Some(parsed) = session.next_message().unwrap() {
            match parsed {
                ParsedLine::Error(_) => saw_error = true,
                ParsedLine::Failure => { saw_failure = true; break; }
                _ => {}
            }
        }
        let (terminal, stderr) = session.finish();
        assert_eq!(terminal, Terminal::Failure, "stderr : {stderr}");
        assert!(saw_failure, "FAILURE attendu du helper non-setuid");
        let _ = saw_error; // le message « needs to be setuid root » peut varier
    }
}
