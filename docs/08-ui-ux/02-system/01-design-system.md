# Design system : YAOR OS

> **Version** 0.7 · **Statut** Brouillon · **Dernière mise à jour** 16/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Le design system définit les primitives visuelles communes à tous les profils : couleurs,
typographie, espacements, élévation, icônes, composants et états. Les profils modifient la
**composition** de ces primitives, jamais leur définition. Un thème ne touche pas à la
logique du Desktop Core (REQ-SW-015).

La référence d'identité est `07-brand/04-guidelines/01-brand-guidelines.md` ; les valeurs exécutables sont
dans `08-ui-ux/02-system/06-design-tokens.json` et dans le bloc `[theme]` de
`components/yaor-config/default.toml`.

## 1. Principes

1. **Une seule source de couleur** : les composants lisent `[theme]` ; aucune valeur
   d'accent propre à un outil.
2. **La matière sert la lisibilité** : le verre ne doit jamais réduire le contraste du
   texte (REQ-NF-003).
3. **Le CPU est l'étalon** : le rendu de référence est `CpuPainter` ; un `GlPainter`
   s'y branche sans changer les widgets.
4. **Pas de repli silencieux** : une valeur invalide retombe sur la couleur canonique,
   une fonction indisponible est masquée ou signalée.

## 2. Couleurs

Palette des maquettes 2026 (ADR-033), valeurs par défaut du préset `glass-braise`.

| Rôle | Jeton | Valeur | Usage |
|---|---|---|---|
| Fond principal | `color.panel_bg` | `#0B0B0F` | Barres, panneaux, fonds opaques |
| Surface fenêtre | `color.surface` | `#17171D` | Corps de fenêtre |
| Surface contenu | `color.surface_content` | `#0F0F13` | Zone de contenu |
| Surface élevée | `color.surface_elevated` | `#1B1B22` | Dialogues, notifications |
| Surface carte | `color.surface_card` | `#1A1A21` | Boutons, champs, tuiles, listes |
| Accent | `color.accent` | `#E8862E` | Focus, action primaire, jauges |
| Accent clair | `color.accent_light` | `#FFB259` | Icône active, sélection |
| Accent profond | `color.accent_deep` | `#7A3E10` | Dégradé de l'emblème, profondeur |
| Accent sombre | `color.accent_dark` | `#B96A1F` | Bordures, survol |
| Texte principal | `color.text_fg` | `#F2E8DC` | Titres, libellés |
| Texte secondaire | `color.text_gray` | `#B8B2A8` | Libellés, menus |
| Texte tertiaire | `color.text_muted` | `#8C8C98` | Métadonnées, aides |
| Séparateur | `color.separator` | `#26262C` | Traits, bordures neutres |
| Succès | `color.ok` | `#8BD17C` | État sain |
| Alerte | `color.warn` | `#FBBF24` | Avertissement |
| Danger | `color.danger` | `#E85C4A` | Erreur, action destructive |
| Teinte du verre | `color.glass_tint` | `#0E0E12` | Voile sur le fond flouté |
| Liseré du verre | `color.glass_border` | `#FFFFFF1A` | Bord spéculaire (blanc 10 %) |

Contraste : le couple texte/fond par défaut doit atteindre 4,5:1 pour le texte courant et
3:1 pour les éléments graphiques nécessaires (REQ-NF-003). Toute variante de préset est
vérifiée avec la même règle.

## 3. Typographie

| Rôle | Famille | Graisse | Usage |
|---|---|---|---|
| Interface | Inter | Regular 400 | Libellés, corps, menus |
| Interface forte | Inter | SemiBold 600 | Titres, boutons, focus |
| Chiffres | Inter (chiffres tabulaires) | 400/600 | Horloge, jauges, pourcentages |
| Terminal | JetBrains Mono | 400 | texte du terminal (`yaor-terminal`) |

Inter est incorporée (OFL, `components/yaor-ui/assets/Inter-LICENSE.txt`), sans
dépendance externe. Le terminal utilise **JetBrains Mono** (OFL), téléchargée selon
`sources/manifest.tsv` (entrées `jetbrains-mono`, `jetbrains-mono-italic`) et installée
dans `/usr/share/fonts/jetbrains-mono/` par `scripts/04_chroot_build.sh` : Inter est
proportionnelle et produirait des colonnes désalignées dans une grille de caractères.
Les tailles et interlignes sont dans `design-tokens.json`.

## 4. Espacements et géométrie

| Élément | Valeur | Source |
|---|---|---|
| Barre / panel (zone exclusive) | 24 px (36 px pour la taskbar v0.7) | `desktop.toml`, QA |
| Dock macOS-like | hauteur 72 px, tuile 56 px, marge 10 px, 10 px du bas | `[dock]` |
| Cascade / naissance flottante | 24 px par fenêtre | `desktop-core` |
| Rayon des coins | 14 px (borné 2..24) | `[theme] corner_radius` |
| Boutons de fenêtre | ~28 px | `compositor` |
| Grille de base | 4 px | `design-tokens.json` |

## 5. Élévation et matière

| Niveau | Rendu |
|---|---|
| 0 — fond | Fond d'écran, dégradé procédural si `wallpaper.path` est vide |
| 1 — surface | Carte opaque `button_bg`, ombre `shadow` |
| 2 — barre / dock | Verre : fond flouté, teinte, liseré, reflet haut |
| 3 — outil superposé | Carte au-dessus d'un bouchon 1×1 étiré (ADR-029) |

Le verre est défini par `style = "glass"` et les champs `glass_*` ; `style = "flat"`
restaure le rendu opaque v0.6.

## 6. Composants

| Composant | Description | Référence |
|---|---|---|
| Fenêtre | Décorations serveur : titre, réduire, agrandir, fermer ; bordure accent au focus | `05-design/07-compositor.md` |
| Barre supérieure | Emblème, menus, zone d'état | `08-ui-ux/02-system/07-desktop-modes.md` |
| Taskbar | Boutons de fenêtres, état, horloge | idem |
| Dock | Tuiles d'applications, point d'état, sans zone exclusive | idem |
| Volet menu | Recherche, épinglées, utilisateur, alimentation | idem |
| Carte de notification | Titre, corps, application, action de fermeture | `05-design/02-components.md` |
| Centre de contrôle | Réseau, volume, luminosité, batterie, silence, verre, historique | idem |
| Lanceur | Applications et mode dmenu (`fuzzel`) ; calcul et `> commande` hors périmètre (REQ-SW-030 révisée, ADR-031) | idem |
| Sélecteur | Alt+Tab et vue d'ensemble | idem |
| Réglages | Thème, bureau | idem |

## 7. Icônes

31 icônes vectorielles dessinées en code (`yaor-ui::icons`), couverture anti-aliasée par
distance, nettes de 14 à 64 px, aux couleurs du thème. Tuiles d'application « squircle »
à dégradé et reflet. Le logo réel sert d'emblème partout ; le bitmap 24×24 incorporé ne
sert plus que de repli.

## 8. États interactifs

| État | Présentation |
|---|---|
| Focus fenêtre | Bordure accent + titre actif |
| Fenêtre lancée | Point accent sous la tuile / bouton enfoncé |
| Survol | Surface éclaircie (~10 %) ; tuile de dock : liseré accent |
| Actif (profil) | Badge « Actif » accent |
| Désactivé | Texte secondaire, aucune action |
| Erreur | Couleur danger, message explicite (jamais un silence) |

## 9. Mouvement

`anim_ms` (0..600, défaut 250) règle l'animation d'ouverture des fenêtres (« fade-scale »
0.95 → 1.0, spec d'enrichissement § 2). Le volet du menu et la magnification du dock
gardent 150 ms (spec § 4 et § 3) ; `0` désactive toute animation (QA et accessibilité).
Aucune animation ne doit bloquer une action ni retarder une fermeture.
Détail : `08-ui-ux/03-components/02-motion.md`.

## 10. Vérification

- `TEST-UI-001` à `TEST-UI-007`, `TEST-A11Y-003` (contraste).
- `qa/qa-glass.sh` vérifie les présets, les bornes et le retour `flat`.
- `08-ui-ux/04-qa/01-audit-checklist.md` pour la revue manuelle d'un écran.
