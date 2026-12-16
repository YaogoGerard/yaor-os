# Modèle de données : YAOR OS

> **Version** 0.3 · **Statut** Brouillon · **Dernière mise à jour** 16/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

YAOR n'embarque pas de base de données. Le « modèle de données » couvre trois
ensembles : la **configuration** (`desktop.toml`), l'**état d'exécution** (fichiers sous
`$XDG_RUNTIME_DIR/yaor`) et les **données locales du système** (comptes, journaux,
identifiants Wi-Fi).

## 1. Configuration : `desktop.toml`

Fichier unique, lu par le compositor et par les clients du bureau. Un fichier partiel est
valable : tout champ absent prend sa valeur compilée. Priorité : `~/.config/yaor/desktop.toml`
puis `/etc/yaor/desktop.toml`.

```text
desktop.toml
├── [profile]      name: "classic" | "macos" | "tiling"
├── [layout]       mode: "cascade" | "master-stack" | "floating"
│                  ratio: 0.0..1.0 (raccourcis bornés 0.2..0.8) ; gaps: entier ≥ 0
├── [keys]         focus_next, focus_prev, swap_next, swap_prev, master_swap,
│                  close, minimize, ratio_grow, ratio_shrink, quit,
│                  workspace[1..5], workspace_send[1..5],
│                  launcher, center, overview, alt_tab, alt_tab_prev
├── [wallpaper]    path (PNG/JPEG, vide = dégradé) ; fit: "cover" | "fit"
├── [logo]         path (PNG, vide = bitmap incorporé)
├── [theme]        name, style, couleurs, verre, animation (voir § 1.2)
├── [clients]      bar, notifications, dock, launcher, terminal, files (+ surcharge
│                  par profil `[clients.<profil>]`) — rôle désactivé si chaîne vide
└── [dock]         height: 40..200 ; icon: 24..height-16
```

### 1.1 Contraintes d'intégrité

| Contrainte | Règle |
|---|---|
| Un seul fichier fait foi par paramètre | `yaor_config::edit` écrit le premier candidat existant, jamais un fichier partiel qui masquerait `/etc/yaor/desktop.toml` |
| Bornes | Les valeurs hors bornes sont refusées par la CLI et par Réglages ; une couleur invalide retombe sur la couleur canonique, pas sur du noir |
| Profil prioritaire | `[profile] name` prime sur `[layout] mode` |
| Relecture | SIGHUP : compositor et clients relisent le fichier et appliquent leur part |
| Rétrocompatibilité | Un `[theme]` v0.6 partiel reste valable ; les champs verre prennent leurs défauts |

### 1.2 Champs `[theme]`

| Champ | Type / bornes | Défaut |
|---|---|---|
| `name` | chaîne (`custom` après un réglage) | `glass-braise` |
| `style` | `flat` \| `glass` | `glass` |
| `accent`, `accent_dark`, `accent_light`, `accent_deep`, `panel_bg`, `button_bg`, `text_fg`, `text_gray`, `text_muted`, `separator`, `ok`, `warn`, `danger` | `#RRGGBB` | palette des maquettes 2026 (ADR-033) |
| `surface`, `surface_content`, `surface_elevated`, `surface_card` | `#RRGGBB` | surfaces des maquettes 2026 |
| `corner_radius` | 2..24 | 14 |
| `shadow` | 0.0..1.0 | 0.7 |
| `glass_blur` | 0..48 | 24 |
| `glass_opacity` | 0.10..0.95 | 0.52 |
| `glass_saturation` | 0.5..2.5 | 1.4 |
| `glass_tint` | `#RRGGBB` (vide = `panel_bg`) | `#0E0E12` |
| `glass_border` | `#RRGGBBAA` | `#FFFFFF1A` |
| `glass_highlight` | 0..1 | 0.55 |
| `glass_grain` | 0..1 | 0.03 |
| `anim_ms` | 0..600 (0 = aucune) | 150 |

## 2. État d'exécution

Répertoire : `$XDG_RUNTIME_DIR/yaor` (créé par la session ; volatile).

| Fichier | Producteur | Consommateur | Contenu |
|---|---|---|---|
| `notify.sock` | `yaor-notifyd` | `yaor-notify` | Socket Unix, protocole YN1 |
| `history.log` | `yaor-notifyd` | centre de contrôle | Une notification par ligne (application, urgence, horodatage, titre, corps) |
| `dnd` | centre de contrôle | `yaor-notifyd` | Présence = mode « ne pas déranger » |
| `<outil>.pid` | chaque outil | lui-même | Instance unique (`yaor_sys::single_instance`) |

## 3. Données locales du système

| Donnée | Emplacement | Cycle de vie |
|---|---|---|
| Comptes POSIX | `/etc/passwd`, `/etc/shadow`, `/home/<nom>` | Création/suppression par l'administrateur |
| Configuration utilisateur | `~/.config/yaor/desktop.toml` | Persistante |
| Identifiants Wi-Fi | `/var/lib/iwd/*.psk` | Jusqu'à oubli du réseau |
| Journaux | journald | Politique locale |
| Slots A/B | ESP (`yaor/`) + partitions racine | Mis à jour à chaque image |

Aucune donnée n'est envoyée hors de la machine (RG-014).

## 4. Migration

| Changement | Règle |
|---|---|
| v0.6 → v0.7 | Un `[theme]` partiel prend le verre Braise ; `style = "flat"` restaure le rendu v0.6 |
| Ajout de clé `[keys]` | Une clé absente garde le raccourci compilé |
| Suppression de clé | La valeur compilée reprend ; aucun fichier n'est réécrit sans action explicite |
| Mise à jour d'image | `/var` et les répertoires personnels sont préservés (RG-009) |
