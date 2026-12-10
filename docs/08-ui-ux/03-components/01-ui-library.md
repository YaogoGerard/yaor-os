# Bibliothèque de composants : YAOR OS

> **Version** 0.3 · **Statut** Brouillon · **Dernière mise à jour** 10/12/2026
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
