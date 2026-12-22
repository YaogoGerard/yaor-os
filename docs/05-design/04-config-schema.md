# Schéma de configuration : YAOR OS

> **Version** 0.3 · **Statut** En relecture · **Dernière mise à jour** 05/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Schéma effectif (serde `DesktopConfig`, crate `components/yaor-config`,
Rust 0.2.0) — toute clé absente prend la valeur compilée par défaut ;
les valeurs d'usine du live (`/etc/yaor/desktop.toml`) sont identiques.

> **Portée (05/12/2026).** Les sections détaillées ci-dessous couvrent le sous-ensemble
> v0.5 (`[layout]`, `[keys]`). Les sections effectives v0.6/v0.7 — `[profile]`, `[dock]`,
> `[wallpaper]`, `[logo]`, `[theme]` — et v0.8 (`[clients]`) font foi dans
> `components/yaor-config/default.toml` et sont résumées dans `05-design/01-data-model.md`.

```toml
[layout]
mode   = "cascade"          # "cascade" | "master-stack" (défaut : cascade)
ratio  = 0.5                # largeur relative du maître, 0.0..1.0
                            # (limité à 0.2..0.8 par les raccourcis Mod+g)
gaps   = 0                  # espacement en pixels entre tuiles

[keys]
focus_next    = "Mod+Right"        # focus suivant (tuile)
focus_prev    = "Mod+Left"         # focus précédent (tuile)
swap_next     = "Mod+Shift+Right"  # échange deux fenêtres du tiling
swap_prev     = "Mod+Shift+Left"   # (l'ordre de la pile)
master_swap   = "Mod+Tab"          # fenêtre focusée ↔ maître
close         = "Mod+Q"            # xdg_toplevel.close fenêtre focusée
ratio_grow    = "Mod+g"            # maître +5 % (borne 0.8)
ratio_shrink  = "Mod+Shift+g"      # maître −5 % (borne 0.2)
quit          = "Mod+Shift+E"      # arrêt propre (équivalent SIGTERM)
```

## Conventions

- `Mod` = touche Super (logo) — convention sway/Hyprland ;
  combinateurs admis : `Mod`, `Ctrl`, `Alt`, `Shift`.
- Touche désignée par son **caractère** (Q, X, g, chiffre) — casse
  indifférente (parsé minuscule) — ou par son **nom** (`Right`, `Left`,
  `Up`, `Down`, `Tab`, `Return`, `Escape`).
- Les 9 raccourcis du sous-ensemble v0.5 sont rebinables (REQ-SW-015) ; les clés
  v0.6/v0.7 (`minimize`, `workspace*`, `launcher`, `center`, `overview`, `alt_tab*`)
  le sont aussi — liste effective dans `components/yaor-config/default.toml`.
  Rebind vérifié à l'usage (t-yaor-config : close=Mod+X).
- Verrouillage (lot J3) : `lock` (Mod+L) pose l'écran de verrou
  (`yaor-lock`, ext-session-lock-v1) ; `unlock` (Mod+Shift+L) est le
  déverrouillage D'URGENCE — intercepté par le compositor même session
  verrouillée, sans authentification (client de verrou mort, mot de
  passe oublié ; ADR-035, révisable J4). `yaor-ctl lock` verrouille
  aussi (fichier trigger + SIGHUP).

## Sections livrées après v0.5

`[profile]` (REQ-SW-007), `[dock]`, `[wallpaper]`, `[logo]`, `[theme]` (ADR-027/028,
palette et jetons structurels : ADR-033), `[clients]` (v0.8, ADR-030/031) et
`[session]` (lot J3 : `idle_lock` — verrouillage automatique par inactivité,
désactivé par défaut — et `idle_lock_after` en secondes) sont désormais
effectives. Le fichier unique
`desktop.toml` reste la règle : les fichiers séparés de la vue préliminaire
(`theme.toml`, `windows.toml`, `launcher.toml`…) ne sont pas admis, et les sections
inconnues sont ignorées. Les clés, bornes et valeurs d'usine font foi dans
`components/yaor-config/default.toml`.
