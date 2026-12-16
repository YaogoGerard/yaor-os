# ADR-033 — Jetons du bureau 2026 : l'ambre `#E8862E` d'usine

**Statut :** Accepté
**Date :** 16/12/2026
**Décisionnaire(s) :** Porteur du projet
**Décisions liées :** ADR-027 (matériau verre), ADR-028 (identité v0.7)
**Remplace :** la décision 1 de l'ADR-028 (palette « Braise » `#FF7A1A`) pour le
bureau d'usine

## Contexte

La refonte 2026 (maquettes finalisées les 14–15/12/2026,
`maquettes/ui-ux/screens/`) redéfinit le bureau à partir de kits de référence
lus, non copiés : hiérarchie des surfaces, matériaux translucides, ombres à
deux couches, densités. Les exports PNG **font foi** ; leurs jetons sont
transcrits dans `maquettes/ui-ux/screens/yaor-desktop-tokens.md`.

Ces jetons diffèrent de la palette v0.7 « Braise » (ADR-028) : l'accent
d'usine est `#E8862E` (et non `#FF7A1A`), les surfaces sont structurées en
quatre niveaux (`#17171D`, `#0F0F13`, `#1B1B22`, `#1A1A21`), le texte en trois
tons, et la sémantique devient succès `#8BD17C` / danger `#E85C4A`.

Le porteur du projet a décidé le 16/12/2026 que **le code doit refléter le
design UI/UX** : les maquettes 2026 deviennent la source de vérité du bureau.

## Décisions

1. **Palette d'usine = jetons 2026.** Le préset `glass-braise` (qui EST le
   `default.toml` livré — test de garde conservé) porte : accent `#E8862E`,
   accent clair `#FFB259`, accent profond `#7A3E10`, panneau `#0B0B0F`,
   texte `#F2E8DC` / `#B8B2A8` / `#8C8C98`, succès `#8BD17C`, alerte
   `#FBBF24`, danger `#E85C4A`.
2. **Sept jetons structurels nouveaux** dans `[theme]` (lisibles, bornés,
   réglables à l'unité par `yaor-ctl theme tune` et l'app Réglages) :
   `accent_light`, `accent_deep`, `surface`, `surface_content`,
   `surface_elevated`, `surface_card`, `text_muted`. Un `[theme]` antérieur
   reste valable : tout champ absent prend la valeur d'usine (repli
   couleur par couleur, jamais sur du noir).
3. **Géométrie des profils d'après les maquettes** :
   - dock (macOS-like) : hauteur 74, tuiles 46, écart 12, rayon 22 ;
   - barre de menus macOS-like 26 px, barre supérieure Tiling 30 px — la
     bascule à chaud repositionne la zone exclusive (le pool de buffers est
     dimensionné au maximum) ;
   - Tiling : maître 58 %, gaps 8 ;
   - feux tricolores macOS : pastilles 12 px, écart 8 ;
   - barre de titre des fenêtres : **28 px conservés** — les 50 px de la
     maquette Cupertino incluent une barre d'outils (navigation, recherche,
     bascule latérale) que YAOR n'a pas ; écart consigné, la spec
     d'enrichissement (28 px) fait foi pour l'instant.
4. **Les variantes gardent les neutres YAOR** : glacier / améthyste /
   émeraude ne changent que l'accent (avec ses dériviés clair/profonde) ;
   surfaces, texte et sémantique restent ceux des maquettes (« la palette
   reste celle de YAOR »).
5. **L'emblème de marque n'est pas redessiné** : les exports de marque
   gardent le dégradé `#FF7A1A` (graphisme). Harmoniser l'emblème avec
   l'ambre du bureau est un point ouvert distinct (ré-export à charge du
   référent marque).

## Limites et suivi

- Les empreintes de rendu de `yaor-settings` ont été recapturées le
  16/12/2026 : le changement de pixels est **voulu** (jetons) ; la couture
  `Painter` reste neutre par-dessus.
- La matrice de contraste (`07-brand/03-color/02-contrast-matrix.md`) est
  recalculée pour la nouvelle palette (texte 16,2:1 sur `#0B0B0F`, accent
  7,4:1 — AA partout pour le texte courant ; accent profond décoratif
  seulement).
- Les documents de gouvernance sont resynchronisés : `08-ui-ux/02-system/04-color.md`
  (v0.4), `07-brand/03-color/01-palette.md` (v0.2),
  `08-ui-ux/02-system/06-design-tokens.json` (v0.8.0).
- La revalidation de bout en bout sous QEMU (trois profils, captures par
  profil) reste due — étape A de la feuille de route ; aucun « wow » ni
  release sans revue visuelle humaine du porteur.
## Note du 16/12/2026 — animations de fenêtre

Le défaut `[theme] anim_ms` passe de 150 à 250 ms : c'est la durée de
l'ouverture « fade-scale » de la spec d'enrichissement § 2 (fondu + échelle
0.95 → 1.0, sortie douce). Le volet du menu et la magnification du dock
gardent 150 ms (§ 4 et § 3) ; `anim_ms = 0` coupe les trois. La fermeture
animée reste ouverte : elle exige un instantané hors écran de la surface,
détruit par le client à la fermeture (écart E-12 du rapport de test).
Aucune décision de cet ADR n'est modifiée.

## Note du 16/12/2026 (bis) — arbitrage : les planches détaillées font foi

Le porteur du projet a tranché le 16/12/2026 : en cas de contradiction
entre le jeton de synthèse `yaor-desktop-tokens.md` et les planches
détaillées, **les planches détaillées font foi** — le fichier de jetons
rappelle lui-même que « les exports PNG font foi ». Aucune décision de cet
ADR n'est modifiée ; les géométries ci-dessous deviennent la cible du code
(écarts E-13/E-14 du rapport de test clos par ce même arbitrage) :

- dock (macOS-like) : hauteur 85, tuiles 48, écart 10, survol 64
  (planche `cupertino/03`) ;
- barre supérieure Tiling : 36 px, indicateurs d'espace 22 × 22
  (planche `tiling/02`) ;
- menu Démarrer : 620 px de large, 6 colonnes fixes, tuiles 72 × 64,
  icônes 40, ouverture en 160 ms ; JumpList 300 px au clic droit
  (planche `classique/03`) ;
- fenêtre Classique : coins 8, barre d'onglets 38, contrôles à droite
  46 × 38 (planche `classique/01`).

La conservation de la barre de titre à 28 px (décision 3) reste en vigueur :
les 50 px de la planche Cupertino 01 incluent une barre d'outils
(navigation, recherche, bascule latérale) que YAOR n'a pas ; c'est un écart
documenté, pas une contradiction entre planches.
