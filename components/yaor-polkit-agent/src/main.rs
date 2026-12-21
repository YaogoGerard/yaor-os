//! yaor-polkit-agent — agent d'authentification polkit du bureau YAOR
//! (lot J1, ADR-035).
//!
//! Deux modes :
//!
//! - **défaut — démon** : enregistrement auprès de polkitd (bus système,
//!   sujet `unix-session` de la session de bureau), puis conduites des
//!   authentifications (helper setuid `polkit-agent-helper-1` + dialogue
//!   d'invite) ;
//! - **`--prompt`** : dialogue de saisie (squelette yaor-app) — spawned par
//!   le démon une fois par authentification ; le secret ne transite que
//!   par les pipes stdin/stdout (jamais argv/env/journaux, ADR-035).

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--prompt") {
        return yaor_polkit_agent::prompt::run();
    }
    yaor_polkit_agent::agent::run_daemon()
}
