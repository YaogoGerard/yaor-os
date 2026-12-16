# Bibliothèque de composants : YAOR OS

> **Version** 0.4 · **Statut** Brouillon · **Dernière mise à jour** 16/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Cette bibliothèque décrit le comportement attendu des composants d'interface. Le détail
d'implémentation est dans `05-design/02-components.md` ; les primitives visuelles dans
`08-ui-ux/02-system/01-design-system.md`.

## 1. Fenêtre

| Élément | Comportement |
|---|---|
| Barre de titre | Titre de l'application, glisser pour déplacer |
| Réduire | Masque la fenêtre, la restaure depuis la taskbar ou `Mod+m` |
| Agrandir | Bascule plein écran / taille précédente |
| Fermer | Ferme la fenêtre ; confirmation si l'application le demande |
| Focus | Clic ou `Mod+flèche` ; bordure accent |
| Variante macOS-like | Boutons « feux tricolores » à gauche |

## 2. Barre supérieure et taskbar

- Barre supérieure : emblème, menus de l'application active, zone d'état (réseau,
  batterie si présente, horloge, date).
- Taskbar (profils classique et tiling) : un bouton par fenêtre, état actif, restauration
  au clic, zone d'état.
- Une barre masquée ne réserve aucune zone et ne capte aucun clic.

## 3. Dock

Tuile par application lancée, point d'état sous la tuile, survol avec liseré accent.
Hauteur 72 px, tuile 56 px, sans zone exclusive. Le dock est lancé par le compositor lors
du passage en profil macOS-like et terminé en sortant.

## 4. Volet menu

Recherche, grille « Épinglées », ligne utilisateur, alimentation. Il s'ouvre depuis
l'emblème ou le bouton menu et se ferme au clic extérieur ou sur Échap.

## 5. Cartes d'outils

| Outil | Contenu | Fermeture |
|---|---|---|
| Notification | Application, titre, corps, urgence | Clic, délai, ou action de fermeture |
| Centre de contrôle | Réseau, volume, luminosité, batterie, silence, verre, historique, alimentation | Échap ou clic hors carte |
| Lanceur (`fuzzel`) | Applications, mode dmenu ; calcul et `> commande` hors périmètre (REQ-SW-030 révisée, ADR-031) | Échap, lancement, clic hors carte |
| Sélecteur | Fenêtres, titre, application | Relâchement d'Alt, Échap |

Le centre et le sélecteur refusent une seconde instance (`yaor_sys::single_instance`) ;
`fuzzel` applique sa propre unicité. Les autres outils n'ont pas de garde locale.

## 6. États

Chaque composant interactif définit : repos, survol, focus, actif, désactivé, erreur.
Un état n'est jamais porté par la seule couleur (voir `08-ui-ux/02-system/04-color.md` § 4).

## 7. Microcopie

Les libellés et messages sont définis dans `08-ui-ux/03-components/03-states-microcopy.md`.

## 8. Primitives du socle (`yaor-ui::widgets`)

Le socle des maquettes 2026 (17 pages) est implémenté en fonctions de rendu
pures sur `Painter`, aux jetons de `yaor-desktop-tokens.md` :

| Primitive | Planches socle | États / variantes |
|---|---|---|
| `button` | 05 · 13 | Primary / Secondary / Ghost / Danger ; repos, survol, focus, pressé (décalage 1 px, zone de clic stable), désactivé (opacité 40 %) ; ombre au repos `0 2 6` (hors Ghost) |
| `field` | 07 · 13 | focus (anneau 3 px + bordure accent), placeholder, icône 14 |
| `gauge` / `slider` | 06 | rail 4 px deux tons, poignée 14, fraction bornée 0..1 |
| `status_label` | 06 | point 5 px + ton (Ok / Warn / Danger / Neutral) |
| `menu` / `list_row` | 08 · 11 | sélection teintée accent, coches, séparateurs |
| `dialog` | 09 | rounded 18, padding 24, ombre portée, rect de contenu |
| `alert` | 09 | icône 32 dans carré `rounded 9` teinté (ton), titre, corps 10 (2 lignes max) |
| `table_header` / `table_row` | 11 · 13 | colonnes triables (chevron ambre 10), en-tête 10/700, rangée dense 32, sélection ambre 10 % + barre 2 px, filet 1 px (jamais de zébrure), chiffres tabulaires pour les tailles |
| `popover` | 10 | carte + flèche 12 × 6 (4 placements), en-tête 40 / corps (padding 14) / pied 48, ombre `0 18 44` |
| `focus_ring` | 13 | halo accent 3 px `#E8862E33` + bordure accent — public, pour les éléments sur mesure |

Aucune couleur locale : tout dérive du thème (`[theme]`) ou de teintes alpha
de l'accent. Les clients adoptent ces primitives au lieu de dessiner leurs
propres widgets (`08-ui-ux/05-implementation.md` § 3) ; un état n'est jamais
porté par la seule couleur (§ 6).
