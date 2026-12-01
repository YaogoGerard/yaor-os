# Bibliothèque de composants : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Date** 30/11/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner

Cette bibliothèque décrit le comportement attendu des composants d'interface. Le détail
d'implémentation est dans `design/components.md` ; les primitives visuelles dans
`ui-ux/system/design-system.md`.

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
| Lanceur | Applications, calcul, `> commande` | Échap, lancement, clic hors carte |
| Sélecteur | Fenêtres, titre, application | Relâchement d'Alt, Échap |

Une seule instance par outil (`yaor_sys::single_instance`).

## 6. États

Chaque composant interactif définit : repos, survol, focus, actif, désactivé, erreur.
Un état n'est jamais porté par la seule couleur (voir `ui-ux/system/color.md` § 4).

## 7. Microcopie

Les libellés et messages sont définis dans `ui-ux/components/states-microcopy.md`.
