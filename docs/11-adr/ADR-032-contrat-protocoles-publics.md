# ADR-032 — Le compositor comme contrat : protocoles publics d'abord

- **Statut** : Accepté
- **Date** : 02/12/2026
- **Décideurs** : porteur du projet, mainteneur
- **Complète** : ADR-030 (réutilisation), ADR-031 (remplacement en Rust)

## Contexte

ADR-030 et ADR-031 ont posé la réutilisation de clients open source, mais la
question restait : *pourquoi les composants YAOR ne sont-ils pas tous
remplaçables ?* La réponse n'est pas dans les clients, elle est dans le
**contrat** que le compositor expose.

Un composant n'est remplaçable que si un client tiers peut obtenir la même
capacité en parlant **uniquement des protocoles publics**. Tant qu'une
fonction passe par un canal privé (`yaor_workspace_v1`, API D-Bus non
documentée, fichier partagé), elle lie le composant au dépôt YAOR : le
remplacer casse la fonction, donc on ne le remplace pas.

C'est pourquoi les ajouts récents sont des protocoles (`ext-idle-notify-v1`,
`ext-session-lock-v1`, `ext-data-control-v1`) et non des clients : un
protocole coûte **zéro processus**, donc zéro RAM, et ouvre la porte à
n'importe quelle implémentation, y compris en Rust.

## Décision

1. **Le compositor est le point de contrat.** Il expose des capacités, il ne
   connaît pas les clients qui les consomment.
2. **Un composant remplaçable ne parle que des protocoles publics.** Aucune
   fonction assurée par un composant YAOR ne doit dépendre d'un protocole
   privé si un client tiers peut la rendre.
3. **Les protocoles privés deviennent des alias de compatibilité.** Ils
   restent servis pour ne pas casser l'existant, mais plus aucun composant
   YAOR ne doit en dépendre pour une capacité standard.
4. **Toute nouvelle capacité inter-composants commence par un protocole
   public.** Si aucun protocole standard n'existe, l'écart est documenté dans
   `component-selection.md` ; on n'invente pas un canal privé par confort.
5. **L'état applicatif reste dans les applications.** L'historique des
   notifications, la politique de profil ou le calcul du lanceur ne sont pas
   des protocoles de compositeur : ils s'exposent, si besoin, par un service
   D-Bus documenté et versionné.

## Matrice du contrat (état au 2026-12-07)

| Capacité | Protocole public | État |
|---|---|---|
| Barre, dock, panneaux, superpositions | `zwlr_layer_shell_v1` | Exposé |
| Liste des fenêtres, activation, minimisation | `zwlr_foreign_toplevel_management_v1` | Exposé |
| Espaces de travail (lecture + activation) | `ext-workspace-v1` | Exposé — **panel migré** (2026-12-02) |
| Espaces — canal historique | `yaor_workspace_v1` (privé) | **Alias de compat** : n'est plus consommé que par `yaor-ctl` |
| Focus motivé (lanceur, notification, lien) | `xdg-activation-v1` | Exposé |
| Verrouillage de session | `ext-session-lock-v1` | Exposé (ADR-031) |
| Inactivité / veille | `ext-idle-notify-v1` | Exposé (ADR-031) |
| Inhibition veille / raccourcis | `idle-inhibit-v1`, `keyboard-shortcuts-inhibit-v1` | Exposé |
| Capture pointeur (jeux, VM) | `pointer-constraints-v1`, `relative-pointer-v1` | Exposé |
| Presse-papiers | `wl_data_device`, `primary-selection-v1` | Exposé |
| Gestionnaires de presse-papiers | `ext-data-control-v1` | Exposé (ce jour) |
| Notifications — démon standard | D-Bus `org.freedesktop.Notifications` | **Exposé par `yaor-notifyd`** (sd-bus) ; `mako` reste l'alternative standards-only |
| Notifications — canal historique | YN1 (socket) | **Alias de compat** : `yaor-notify` ne s'en sert qu'en repli sans bus ; plus aucun client tiers ne le voit |
| Notifications — historique | `history.log` lu par `yaor-panel`/`yaor-center` | État applicatif assumé (décision 5), hors contrat de composant |
| Capture d'écran / partage | `ext-image-copy-capture-v1` | **Manquant** |
| Saisie complexe (IME) | `text-input-v3` + `input-method-v2` | **Manquant** |
| Configuration des sorties | `wlr-output-management-v1` / `ext-output-management-v1` | **Manquant** |
| Décorations négociées | `xdg-decoration-v1` | **Manquant** (absent de Smithay 0.7) |
| Applications sandboxées | `xdg-desktop-portal` + backend | **Manquant** |

> **Précision (07/12/2026).** `yaor-notifyd` tient désormais lui-même
> `org.freedesktop.Notifications` sur le bus de session (implémentation
> `sd-bus`, sans dépendance cargo nouvelle) : `Notify` (avec `replaces_id`),
> `CloseNotification`, `GetCapabilities`, `GetServerInformation`,
> `Introspect`, et les signaux `NotificationClosed`/`ActionInvoked`. Il ne
> répond que si le nom est libre — si `mako` (ou un autre démon) le tient, le
> démon se rabat sur YN1 sans échouer, et `yaor-notify` suit le propriétaire
> réel. Le canal YN1 est conservé comme alias de compatibilité (décision 3) ;
> l'historique et le compteur lus par `yaor-panel`/`yaor-center` restent un
> état applicatif (décision 5), pas un protocole de composant.

## Ordre de migration

1. ~~**`yaor-panel` → `ext-workspace-v1`**~~ **Fait** : le panel lit les
   handles du standard, déduit l'actif de l'état `active` et active par
   `activate` + `commit`. Il ne dépend plus d'aucun canal privé pour une
   capacité standard ; n'importe quelle barre `ext-workspace` peut le
   remplacer, et `yaor_workspace_v1` reste réservé à `yaor-ctl` comme
   compatibilité tant que son interface `send_focused` n'a pas un équivalent
   public approprié.
2. **Capture d'écran** : `ext-image-copy-capture-v1` débloque grim, les
   portails, l'enregistrement et la visio — c'est le plus gros manque
   fonctionnel du bureau.
3. **IME** : `text-input-v3` + `input-method-v2` ; l'IME des clients du rôle
   `terminal` (dont `yaor-terminal`) est aujourd'hui coupé faute de protocole.
4. **Configuration des sorties** : résolution, orientation, échelle sans
   redémarrer la session.
5. **Portails** : une fois la capture exposée, `xdg-desktop-portal` + backend
   donnent sélecteurs de fichiers, capture et partage aux applications.

## Conséquences

- Un client tiers peut être évalué sans toucher au compositor : il se branche
  sur le protocole, on mesure, on garde ou on retire.
- Les composants YAOR deviennent des **implémentations de référence**, pas des
  passages obligés.
- Coût mémoire des ajouts de protocoles : nul en processus ; seule la
  bibliothèque de génération Wayland est déjà présente.
- Le jour où un client Rust dépasse `yaor-panel`, le remplacer ne demandera
  aucune modification du compositor — c'est précisément le but.
