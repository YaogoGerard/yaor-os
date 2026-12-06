# Liste de contrôle d'audit UI : YAOR OS

> **Version** 0.2 · **Statut** Brouillon · **Dernière mise à jour** 05/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

À utiliser avant de déclarer un écran ou un composant terminé. Chaque case est vérifiée
sur une capture ou en session ; une case non vérifiée n'est pas cochée.

## 1. Identité

- [ ] Les couleurs viennent du thème actif, aucune valeur en dur.
- [ ] La typographie est Inter (ou monospace pour le terminal), sans police système.
- [ ] Le logo réel est utilisé, pas une approximation ni une lettre.
- [ ] Le rendu correspond au préset annoncé (`glass-braise` par défaut, `flat` en retour).

## 2. Lisibilité et contraste

- [ ] Texte courant ≥ 4,5:1 ; éléments graphiques nécessaires ≥ 3:1.
- [ ] Le texte reste lisible sur le verre et sur le fond d'écran.
- [ ] Aucun état n'est porté par la seule couleur.
- [ ] Une troncature est signalée et le texte complet est accessible.

## 3. États

- [ ] Repos, survol, focus, actif, désactivé et erreur sont définis.
- [ ] Le focus clavier est visible.
- [ ] Un état désactivé ne réagit pas au clic.
- [ ] Une erreur nomme la cause connue et l'action possible.

## 4. Interaction

- [ ] Échap ferme l'outil superposé.
- [ ] Un clic hors carte ferme l'outil, sans fermer la fenêtre en dessous.
- [ ] Le centre et le sélecteur refusent une seconde instance ; `fuzzel` gère la sienne.
- [ ] Aucune surface plein écran n'est allouée pour une carte (bouchon 1×1).
- [ ] Le dock ne réserve aucune zone ; la barre et la taskbar réservent la leur.

## 5. Mouvement

- [ ] `anim_ms = 0` désactive les animations.
- [ ] Aucune animation ne bloque une entrée ni ne retarde une fermeture.
- [ ] Aucune animation n'est le seul signal d'un changement.

## 6. Profils

- [ ] L'écran est vérifié en `classic`, `macos` et `tiling`.
- [ ] Une surface masquée ne capte ni clic ni pixel.
- [ ] Le changement de profil ne relance pas la session.

## 7. Preuves

- [ ] Capture dans `maquettes/ui-ux/screens/` (hors `docs/`).
- [ ] Cas de test associé exécuté ou `À DÉFINIR` avec responsable.
- [ ] Écart consigné dans `06-testing/03-test-report.md` s'il y en a un.
