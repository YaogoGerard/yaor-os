# YAOR OS — jetons de bureau « macOS-like »

Source de structure : *Apple macOS 27 UI Kit* (Sketch) — **lecture seule**,
utilisé pour les proportions, la hiérarchie des matériaux et les ombres.
Aucun asset Apple n'est repris : icônes **Lucide** (ISC), polices
**Inter** (SIL OFL 1.1) et **JetBrains Mono** (SIL OFL 1.1).
La palette reste celle de YAOR (« ambre sur noir »).

Maquette : [`cupertino/07-ecran.png`](cupertino/07-ecran.png) — écran
complet du profil (planche 07).
Fichier de travail : document **« YAOR OS — profil macOS-like »** dans
OpenPencil (non versionné : l'export PNG fait foi).

## Couleurs

| Rôle | Valeur | Usage |
|---|---|---|
| Fond bureau | `#0B0B0F` | plan de travail |
| Halo ambre haut | `#E8862E` → `#0B0B0F` (radial, α 0.34) | lumière de fond |
| Halo canyon | `#7A3E10` → `#0B0B0F` (radial, α 0.42) | profondeur gauche |
| Surface fenêtre | `#17171D` | corps de fenêtre |
| Surface contenu | `#0F0F13` | zone de contenu |
| Surface élevée | `#1B1B22` | dialogues, notifications |
| Surface carte | `#1A1A21` | tuiles, éléments de liste |
| Trait | `#FFFFFF12` / `#FFFFFF0A` | bordures 1 px, intérieur |
| Texte primaire | `#F2E8DC` | titres, valeurs |
| Texte secondaire | `#B8B2A8` · `#CFC7BC` | libellés, menus |
| Texte tertiaire | `#8C8C98` · `#6C6C78` | métadonnées, sections |
| Accent | `#E8862E` | focus, action primaire, dock actif |
| Accent clair | `#FFB259` | icône active, sélection |
| Accent profond | `#7A3E10` | dégradé de l'emblème |
| Succès | `#8BD17C` | confirmations CLI, jauges saines |
| Danger feux | `#E85C4A` | bouton fermer |

Contraste : texte primaire sur `#17171D` ≈ 12:1, accent sur noir ≈ 6.5:1 —
AA respecté pour le texte courant.

## Typographie

| Style | Police | Taille / interligne | Poids |
|---|---|---|---|
| Titre de fenêtre | Inter | 21 / 26 | 700 |
| Titre de dialogue | Inter | 17 / 22 | 700 |
| Titre de barre | Inter | 13 / 16 | 600 |
| Corps | Inter | 12 / 16 | 400–600 |
| Métadonnée | Inter | 10.5 / 14 | 400 |
| Étiquette de section | Inter | 10 / 13, `letterSpacing 0.7` | 600 |
| Barre de menus | Inter | 12 / 16 | 400–700 |
| Terminal | JetBrains Mono | 12 / 16 | 400 |

## Géométrie

| Élément | Valeur |
|---|---|
| Barre de menus | hauteur 26, padding horizontal 16, écart 18 |
| Barre de titre fenêtre | hauteur 50 (38 en terminal), padding 16 |
| Feux tricolores | 12 px, écart 8 |
| Barre latérale | 196 px, items 28 px (`rounded 6`), padding 12 |
| Fenêtre | `rounded 14`, bordure 1 px intérieure |
| Dialogue | `rounded 18`, padding 24 |
| Carte | 149 × 96, `rounded 10`, padding 12 |
| Dock | hauteur 74, `rounded 22`, icônes 46 (`rounded 12`), écart 12 |
| Notification | 284 × 78, `rounded 16`, padding 14 |
| Widget | 340 de large, `rounded 16`, padding 16 |

## Matériaux et ombres

| Surface | Fond | Ombre |
|---|---|---|
| Menu barre / dock | `#0E0E12B8` / `#0C0C10A8` + flou d'arrière-plan 26–32 | `0 22 55 #000000C4`, liseré `inset 0 1 0 #FFFFFF1A` |
| Fenêtre active | `#17171D` | `0 34 80 #000000CC` + `0 0 1 #00000099` |
| Notification | `#1B1B22E6` + flou 24 | `0 18 44 #000000B3` |
| Dialogue | `#1B1B22` | `0 44 100 #000000D9` |
| Widget | `#16161BC4` + flou 28 | `0 22 50 #00000099` |

Le flou d'arrière-plan est un vrai matériau (translucidité + blur), pas une
image : il laisse transparaître les halos du fond, comme le « Liquid Glass »
du kit, transposé sur le noir de YAOR.

## Composants du profil

1. **Barre de menus globale** — emblème, menus de l'application active,
   zone d'état (réseau, volume, batterie, date, heure).
2. **Fenêtre** — feux tricolores, navigation arrière/avant, titre, recherche,
   bascule de barre latérale, action `+`.
3. **Barre latérale** — deux sections : *Espace de travail* (dossiers) et
   *Profils de bureau* (Classique / macOS-like / Tiling, profil actif marqué
   d'un point ambre), puis le compte en pied.
4. **Dock** — applications (dégradé ambre pour l'actif, teinte pour le profil),
   points d'exécution, séparateur, corbeille.
5. **Dialogue « Profils de bureau »** — trois cartes avec vignette de
   disposition, badge `ACTIF`, note d'application à chaud, `Annuler` /
   `Appliquer`.
6. **Notification** — retour d'action système (profil appliqué).
7. **Widget « Système »** — jauges CPU / mémoire / disque en temps réel.

## Socle — 17 pages

Les jetons ci-dessus sont déclinés en composants dans
[`socle/`](socle/) (planche : [`_planches/00-socle.png`](_planches/00-socle.png)),
document OpenPencil `maquettes/ui-ux/interface.op` (17 pages). Les exports
PNG font foi : les valeurs ci-dessous sont celles du rendu, pas des
intentions.

| Rôle | Valeur |
|---|---|
| Champ de saisie | hauteur 36, `rounded 8`, bordure 1 px `#FFFFFF14`, icône 14 |
| Anneau de focus | `0 0 0 3 #E8862E33` + bordure `#E8862E` |
| Bouton | hauteur 32–36, padding horizontal 14–15, `rounded 8`, texte 12/700 |
| Menu / popover | padding 5–7, item 28–32, `rounded 6`, sélection `#E8862E26` |
| Alerte | icône 32 dans un carré `rounded 9` teinté, corps 10.5 |
| Ligne de liste | hauteur 38–40, sélection `#E8862E1F`, en-tête 34–38 |
| Barre latérale | 252 px, item 28, étiquette de section 9/700 `letterSpacing 0.9` |
| Tableau | colonnes triables, en-tête 9.5/700, monospace pour les tailles |
| Dock | icône 42 (`rounded 11`), point d'état 4 px, `p 9`, `rounded 19` |
| Jauge | rail 4–5 px, deux tons (accent + `#FFFFFF12`), poignée 14 |
| Étiquette d'état | `rounded 5`, point 5 px + texte 9.5/600 |

### Profil Classique

| Élément | Valeur |
|---|---|
| Barre des tâches | hauteur 48, fond `#0F0F14E6` + flou 24, bordure haute 1 px |
| Bouton Démarrer | 36 × 36, `rounded 9`, fond ambre plein |
| Applications épinglées | icône 17, indicateur 14 × 2 ambre sous la fenêtre ouverte |
| Menu Démarrer | 600 de large, `rounded 16`, grille de tuiles 133 × 96 |
| Fenêtre | contrôles à droite (`–`, `□`, `×`), barre 38, `rounded 12` |
| Grille de fichiers | cartes 228 × 92, icône 30, `rounded 10` |

### Profil Tiling

| Élément | Valeur |
|---|---|
| Barre supérieure | hauteur 30, espaces 20 × 18 (`rounded 5`), actif ambre plein |
| Barre inférieure | hauteur 34, raccourcis en JetBrains Mono 8.5 |
| Disposition | maître 58 % + pile de 2, écart 8, padding 8 |
| Panneau | `rounded 10`, barre 26, bordure focus `#E8862E55` + halo |
| Éditeur | gouttière 16, code 10 mono, interligne 20 |
| Terminal | fond `#0C0C10`, invite `❯` ambre, sortie 9.5–10 mono |

## À ne pas faire

- Ne pas réutiliser les icônes Apple, les glyphes SF Symbols, ni les
  captures du kit : uniquement Lucide (ou toute autre fonte d'icônes
  sous licence libre).
- Ne pas importer les couleurs système macOS telles quelles : la palette
  ambre de YAOR remplace le bleu système.
