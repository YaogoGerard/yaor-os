# API et interfaces : YAOR OS

> **Version** 0.3 · **Statut** Brouillon · **Dernière mise à jour** 05/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

YAOR n'expose pas d'API HTTP. Ses interfaces sont des **lignes de commande**, un
**protocole local sur socket Unix** et les **protocoles Wayland**. Le format de
configuration est décrit dans `05-design/01-data-model.md`.

## 1. Ligne de commande `yaor-ctl`

Client Wayland minimal (espaces de travail, profil, thème). Aucun rendu.

```text
yaor-ctl workspace              affiche l'espace actif
yaor-ctl workspace N            bascule vers l'espace N (profil tiling)
yaor-ctl send N                 envoie la fenêtre focusée vers l'espace N
yaor-ctl profile set classic|macos|tiling
yaor-ctl theme list             présets (* = actif)
yaor-ctl theme get [clé]        valeurs du [theme] courant
yaor-ctl theme set <préset>     applique un préset complet
yaor-ctl theme tune clé=valeur  règle un champ (bornes appliquées)
```

| Code | Signification |
|---|---|
| 0 | Succès |
| 1 | Erreur d'écriture ou de relecture de la configuration |
| 2 | Usage invalide ou valeur refusée (jamais de repli silencieux) |

L'écriture passe par `yaor_config::edit` (écriture atomique, commentaires conservés),
puis la configuration est reparsée avant d'envoyer SIGHUP au compositor. En cas
d'échec, l'ancien fichier est restauré.

## 2. Ligne de commande `yaor-notify`

```text
yaor-notify [-a application] [-u basse|normale|critique] [-t durée_ms] titre [corps]
```

Le CLI encode une notification et l'écrit sur `$XDG_RUNTIME_DIR/yaor/notify.sock`. Il
échoue proprement si le démon n'est pas présent.

## 3. Protocole YN1 (notifications)

- **Transport** : socket Unix de type flux, `$XDG_RUNTIME_DIR/yaor/notify.sock`.
- **Encodage** : une notification par ligne, 7 champs séparés par `U+001F` (US).

```text
YN1 <US> app <US> title <US> body <US> urgency <US> timeout_ms <US> created_ms
```

| Champ | Type | Règle |
|---|---|---|
| `YN1` | constante | Magie ; une ligne sans elle est rejetée |
| `app` | texte | Échappé (`\\`, `\n`) ; US remplacé par une espace |
| `title` | texte | Idem |
| `body` | texte | Idem |
| `urgency` | `0` \| `1` \| `2` | basse, normale, critique |
| `timeout_ms` | entier | Durée d'affichage |
| `created_ms` | entier | Horodatage de création |

Une urgence critique traverse le mode « ne pas déranger » et reste jusqu'au clic. Un
décodage invalide renvoie une erreur explicite, jamais une panique.

## 4. Protocoles Wayland

| Protocole | Usage |
|---|---|
| `xdg-shell` | Fenêtres applicatives |
| `zwlr_layer_shell_v1` | Panel, dock, notifications, outils superposés |
| `zwlr_foreign_toplevel_management_v1` | Liste des fenêtres (taskbar, dock, sélecteur) |
| `wp_viewporter` | Bouchon 1×1 étiré et cartes (ADR-029) |
| `ext-workspace-v1` | Protocole Wayland public staging : énumération et activation des espaces (compositor ↔ `yaor-panel` et clients génériques) |
| `ext-idle-notify-v1` | Notifications d'inactivité par siège (compositor ↔ clients de veille) |
| `ext-session-lock-v1` | Verrouillage de session ; surfaces plein écran sur fond noir pendant la session verrouillée (compositor ↔ client de verrou) |
| `ext-data-control-v1` | Accès clipboard aux gestionnaires de presse-papiers ; couvre aussi la sélection primaire |
| `yaor_workspace_v1` | Protocole privé de compatibilité : commandes d'espace et `send_focused` (compositor ↔ `yaor-ctl`) |
| X11 via XWayland | Compatibilité des clients X11 |

Les globals `ext-idle-notify-v1`, `ext-session-lock-v1` et `ext-data-control-v1` sont
implémentés côté compositor. Le dépôt ne fournit encore ni client de verrouillage ni
client de veille ; le support compilé ne constitue pas une validation d'interopérabilité
en session QEMU.

## 5. Interfaces internes

| Interface | Fournisseur | Consommateur |
|---|---|---|
| `yaor_config::DesktopConfig::load/parse_str` | `yaor-config` | Compositor, clients, CLI |
| `yaor_config::edit::{target_path, write_atomic}` | `yaor-config` | `yaor-ctl`, Réglages |
| `yaor_ui::paint::Painter` | `yaor-ui` | Tous les composants (CPU aujourd'hui, GL demain) |
| `yaor_sys::single_instance` | `yaor-sys` | Centre et sélecteur (les autres outils n'ont pas de garde locale) |
| `yaor_gpu` (non branché) | `yaor-gpu` | Aucun en v0.7 (décision v0.8) |

## 6. Compatibilité

- Les champs de configuration absents gardent leur valeur compilée : un fichier v0.6
  reste lisible.
- Un préset est un jeu complet de champs `[theme]` ; `tune` passe le nom à `custom`.
- Aucune interface n'est stable avant v1.0 ; tout changement cassant est consigné dans un
  ADR et dans l'historique du présent document.

## 7. Historique

- v0.2 (02/12/2026) : état des protocoles publics aligné sur ADR-032 et sur la migration de
  `yaor-panel` vers `ext-workspace-v1` ; ajout de `ext-idle-notify-v1`,
  `ext-session-lock-v1` et `ext-data-control-v1` ; compatibilité privée `yaor-ctl` explicitée.
- v0.1 (29/11/2026) : première description des interfaces du système.
