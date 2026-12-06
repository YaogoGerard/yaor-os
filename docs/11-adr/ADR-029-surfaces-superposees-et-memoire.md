# ADR-029 — Surfaces superposées légères et mémoire

**Statut :** Proposé
**Date :** 2026-11-25
**Décisionnaire(s) :** Équipe YAOR
**Décisions liées :** ADR-025, ADR-027, ADR-028

## Contexte

L'objectif de consommation de RAM est « extrêmement faible ». La mesure en session
réelle v0.7 montre que le centre de contrôle et le lanceur pesaient 21 Mo chacun :
une surface plein écran de 8 Mo à 1080p, elle-même téléversée comme texture côté
compositor. Ce coût est incompatible avec la cible mémoire du bureau.

## Décision

1. **Bouchon + carte** (`yaor-overlay`) : une surface plein écran transparente dont le
   tampon fait **1×1 pixel**, étirée par `wp_viewporter` (la teinte de ce pixel donne le
   voile de la vue d'ensemble), plus une surface « carte » de la taille de la carte + 48 px
   d'ombre, placée au pixel (ancrage haut-gauche + marges). La région d'entrée ne couvre
   que la carte : un clic dans la marge d'ombre atteint le bouchon, qui ferme l'outil.
   Sans `wp_viewporter`, repli : tampon plein écran jamais écrit, donc jamais résident.
2. **`Translated`** (`yaor_ui::paint`) : les widgets restent écrits en coordonnées écran ;
   un peintre décalé les ramène dans la petite surface (test : identique au pixel à un
   dessin dans la grande surface découpée).
3. **Fond réduit** : le fond d'écran n'est jamais décodé ni redimensionné à pleine taille ;
   le chargeur fournit la taille ÷8 (flou ≥ 20 px), le flou est calculé à cette taille, et
   le fond flouté (≈130 Ko à 1080p) est échantillonné en bilinéaire. Fidélité testée contre
   l'ancien chemin (< 6 niveaux sur 255).
4. **`malloc_trim(0)`** après chaque construction du kit (glibc seulement).
5. **Logo maître de 128 px** dans le panel (les 1254×1254 décodés restaient en mémoire
   toute la vie du processus).
6. Le compositor annonce `wp_viewporter` (`ViewporterState`, Smithay).

## Conséquences

- **Positives :** le coût mémoire d'un outil superposé devient proportionnel à la carte,
  pas à l'écran ; le comportement de fermeture (Échap, clic hors carte) reste intact.
- **Négatives / risques :** le clavier exclusif est porté par la carte ; la carte du
  lanceur est dimensionnée sur son nombre maximal de lignes (la surface ne se redimensionne
  pas à chaque frappe).
- **Suivi :** vérifier sur le compositor du projet l'empilement carte au-dessus du bouchon
  (créés dans cet ordre) et le support de `wp_viewporter` ; mesurer la mémoire d'un outil
  ouvert dans `06-testing/02-test-cases.md` (TEST-PERF-001).
