//! yaor-polkit-agent — agent d'authentification polkit du bureau YAOR
//! (lot J1, ADR-035 décision C).
//!
//! # Mécanique polkit (cartographiée sur les sources 124)
//!
//! - **Enregistrement** : l'agent exporte
//!   `org.freedesktop.PolicyKit1.AuthenticationAgent` sur le **bus système**
//!   (chemin par défaut `/org/freedesktop/PolicyKit1/AuthenticationAgent`)
//!   et appelle `Authority.RegisterAuthenticationAgent(sujet, locale,
//!   chemin)` avec le sujet `unix-session` de la session de bureau
//!   (`session-id` — seule clé du variant ; polkitd n'accepte que les
//!   sujets `UnixProcess`/`UnixSession` à l'enregistrement, et résout le
//!   sujet de chaque vérification vers sa session).
//! - **Authentification** : `BeginAuthentication` conduit la conversation —
//!   le helper setuid [helper] (PAM `polkit-1`, chaînes YAOR `system-*`)
//!   dialogue avec le processus d'invite [prompt] (fenêtre yaor-app) via le
//!   protocole [protocol]. C'est le **helper** qui appelle
//!   `AuthenticationAgentResponse2` auprès de polkitd en cas de succès ;
//!   l'agent répond par le vide ou par une erreur D-Bus (annulation/échec).
//! - **Secret** : que des pipes stdin/stdout (cookie du helper inclus,
//!   CVE-2015-4625) — jamais argv, environnement ni journaux (ADR-035).
//!
//! # Séparation ADR-035 décision C
//!
//! L'authentification polkit passe par le helper setuid dédié (PAM
//! `polkit-1`) ; la crate [yaor-auth](../yaor-auth) porte l'UI/politique de
//! saisie partagée et les services `yaor-auth`/`yaor-lock`/`yaor-login`
//! (verrouillage et connexion — J4).
//!
//! # Fils d'exécution (démon)
//!
//! - principal : park (la connexion blocking zbus tient son fil interne) ;
//! - dispatch zbus : `begin_authentication` (bloquant jusqu'au résultat —
//!   dispatch sériel, limite documentée) / `cancel_authentication` ( tue
//!   le helper via [agent::AuthState]) ;
//! - par authentification : fil travail (relais fusionné helper ↔ invite)
//!   + fils de lecture des pipes + processus d'invite.

pub mod agent;
pub mod helper;
pub mod protocol;
pub mod prompt;
pub mod session;
