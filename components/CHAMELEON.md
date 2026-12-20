# Caméléon — bureau entièrement adaptatif

La palette complète du bureau (accent, surfaces, texte, verre, clair/sombre) est
dérivée du **fond d'écran** et appliquée au compositeur et à tous les outils.

## Fonctionnement
1. `DesktopConfig::load()` lit `desktop.toml`, puis (`[chameleon] enabled`) analyse
   l'image `[wallpaper] path` (grille 64×64, Oklab, histogramme de teintes pondéré
   chroma²), avec cache disque (`~/.cache/yaor/chameleon.cache`, clé chemin+taille+mtime).
2. `chameleon::derive` produit les 17 jetons du thème (rampes tonales OKLCH) et
   garantit le contraste WCAG (texte ≥ 7:1, secondaire/atténué ≥ 4.5:1, accent ≥ 4.5:1
   sur le panneau, ≥ 3:1 sur la surface).
3. Les couleurs de `[theme]` sont remplacées **en mémoire** (`theme.name = "chameleon"`).
   Le fichier n'est jamais réécrit. `load_raw()` donne la config brute (outils d'édition).
4. Tous les clients lisent via `load()` → ils suivent sans modification, au SIGHUP.

## Ce qui change dans les outils
- **yaor-ui** : `Theme.light`, `Theme::hairline()` / `lift()` (filets et survols inversés en clair).
- **Profil Classique** : la disposition Windows 11 reste, mais plus de gris fixes quand le
  Caméléon est actif (`DesktopConfig::win11_chrome()`). Barre/menu/taskbar (`wc()`),
  barres de titre du compositeur (`chrome_neutral()`), explorateur, icônes, Réglages,
  centre de contrôle, notifications.
- **Terminal** : fond/texte/sélection + 16 couleurs ANSI recalculées pour le fond ; le
  contenu déjà affiché est re-coloré à chaud (`Grid::retheme`).
- **yaor-ctl** : `chameleon status|on|off|mode|accent|vibrance|refresh`, `wallpaper set`.
- **Réglages › Personnalisation** : carte Caméléon (interrupteur, Auto/Sombre/Clair), pastilles
  d'accent = accent imposé (re-clic : retour au fond d'écran), changer de fond = changer de palette.

## Retour arrière
`yaor-ctl chameleon off` (ou `[chameleon] enabled = false`) : thème du fichier, Windows 11
neutre en Classique, terminal d'usine — rendu identique à avant.
