# Gabarit — planches YAOR OS (OpenPencil)

Spécification partagée pour produire les pages manquantes des 4 fichiers `.fig`.
À lire **entièrement** avant de dessiner. Toutes les planches doivent se ressembler :
même en-tête, même grille, même vocabulaire.

> **État au 15/12/2026.** La source de vérité du socle est le document OpenPencil
> [`interface.op`](../interface.op) (17 pages, corrigé et vérifié) ; le kit Classique
> a également sa source native [`kit-classique.op`](../kit-classique.op) (8 pages,
> page 06 terminée le 15/12/2026). Les exports `.fig` listés ci-dessous sont des
> instantanés Figma antérieurs. Les exports PNG de `screens/` font foi. Ce gabarit
> reste la référence de mise en page (en-tête, grille, palette, vocabulaire) pour
> toute planche nouvelle.

## 1. Documents et pages

| Fichier | document_id | Rôle |
|---|---|---|
| `maquettes/ui-ux/interface.fig` | `tab-2` | Socle commun (17 pages) |
| `maquettes/ui-ux/kit-classique.fig` | `tab-10` | Profil Classique (Windows 11) |
| `maquettes/ui-ux/kit-cupertino.fig` | `tab-14` | Profil Cupertino (macOS-like) |
| `maquettes/ui-ux/kit-tiling.fig` | `tab-12` | Profil Tiling |

Pages socle (`tab-2`) et leurs ids :

```
00 1146965620:1738   01 1146965620:1739   02 1146965620:1740
03 1146965620:1741   04 1146965620:1742   05 1146965620:1743
06 1146965620:1744   07 1146965620:1745   08 1146965620:1746
09 1146965620:1747   10 1146965620:1748   11 1146965620:1749
12 1146965620:1750   13 1146965620:1751   14 2056341161:1789
15 2056341161:1790   16 2056341161:9060
```

Pages Classique (`tab-10`) :
```
00 2056341161:6149  01 2056341161:6158  02 2056341161:6159  03 2056341161:6160
04 2056341161:6161  05 2056341161:6162  06 2056341161:6163  07 2056341161:6164
```

Pages Cupertino (`tab-14`) :
```
00 2056341161:6157  01 2056341161:6165  02 2056341161:6166  03 2056341161:6167
04 2056341161:6168  05 2056341161:6169  06 2056341161:6170  07 2056341161:6171
```

Pages Tiling (`tab-12`) :
```
00 2056341161:6153  01 2056341161:6172  02 2056341161:6173  03 2056341161:6174
04 2056341161:6175  05 2056341161:6176  06 2056341161:6177  07 2056341161:6178
```

**Ne jamais** créer, renommer ni supprimer de page. Ne toucher qu'aux pages assignées.
Ne jamais modifier un autre document que celui de sa mission.

## 2. Outils

```js
// 1. Lire la référence JSX une fois (obligatoire avant d'écrire du JSX)
const ref = await tools.openpencil.get_authoring_reference({});

// 2. Vider la page si une racine existe déjà (reliquat d'une tentative)
const t = await tools.openpencil.get_page_tree({ document_id, page_id });
if (t.children[0]) await tools.openpencil.delete_nodes({ ids: [t.children[0].id], document_id, page_id });

// 3. Rendre (ajoute à la fin de la page)
const r = await tools.openpencil.render({ jsx, document_id, page_id, x: 0, y: 0 });
// r = { id, warnings }

// 4. Exporter en PNG (chemin absolu, écrit par l'app)
await tools.openpencil.export_image({
  ids: [r.id], path: "/chemin/absolu.png",
  format: "PNG", scale: 1, maxEdge: 1600, document_id, page_id,
});

// 5. Lire le PNG et corriger. Boucle max 3 passes.
```

Autres outils utiles : `update_node({id, width|height|text})`, `delete_nodes`,
`query_nodes({selector: "//TEXT[@name='…']"})`, `get_ancestors({id})`, `get_node({id, depth})`,
`set_image_fill({id, image_path})`, `batch_update({operations})`.

Après un `export_image` avec `path`, **lire le PNG** (`read` sur le chemin) pour vérifier :
aucun texte coupé, aucune colonne à 1 caractère, aucune carte qui déborde, pas de chevauchement.

## 3. Langue, sources, interdits

- Tout en **français**, ton produit (pas de lorem ipsum). Typographie française : espace fine
  insécable avant `: ; ! ?` et à l'intérieur des guillemets « ». Virgule décimale.
- Icônes : **Lucide uniquement** (`<Icon name="lucide:…" />`), trait 1.5, jamais d'emoji,
  jamais d'icône pleine mélangée à des icônes filaires.
- Polices : **Inter** (défaut) et **JetBrains Mono** (chiffres, chemins, raccourcis, jetons).
- **Aucun** asset Apple ni Microsoft : pas de pomme, pas de drapeau Windows, pas de
  Segoe/SF. On imite des *anatomies*, on ne copie pas des marques.
- L'emblème YAOR (`maquettes/brand/exports/logo-mark.svg` et ses PNG dérivés) doit
  apparaître sur les
  pages qui parlent de marque ou d'écran d'exemple (voir §8).

## 4. Palette

Sombre (défaut) :
```
canvas      #08080A      surface 1   #101016      surface 2   #17171D
surface 3   #1A1A22      bordure     #FFFFFF0A     bordure 2   #FFFFFF14
texte       #F2E8DC      texte 2     #B8B2A8      texte 3     #8C8C98
texte 4     #6C6C78      accent      #E8862E      accent clair #FFB259
accent profond #7A3E10   succès      #8BD17C      danger      #E85C4A
```
Sur l'ambre, le texte est **#1A1208** (jamais blanc). Ambre en aplat réservé aux actions
primaires ; ailleurs ambre à 10–20 % d'opacité.

Clair (« Papier », uniquement sur les planches « écran clair » et la page 16 du socle) :
```
canvas #F6F2EC · surface #FFFFFF · surface 2 #FBF8F3 · bordure #E3DACD
bordure 2 #CDBFAC · texte #1B1712 · texte 2 #6B6357 · accent #C2651C
succès #3E7A3C · danger #B03A2E
```

## 5. Typographie et géométrie

```
Titre de page 34 / 700 / -0,8      Kicker 10 / 600 / +2 / #E8862E
Chapeau 13 / 400 / interligne 20 / #8C8C98 / largeur 900
Titre de carte 12 / 700 / #F2E8DC  Note de carte 9,5 / 400 / #6C6C78
Libellé 10,5 · Texte courant 9,5–10 · Méta 8,5–9 · Mono 8–9
```
```
Planche 1600 de large, marge 80 (contenu 1440, cartes 1404), pt 56, pb 64
Écart entre rangées 24, entre cartes 18
Carte : p 18, rayon 14, bg #101016, filet 1 #FFFFFF0A, écart interne 14
Rayons : 3 (puce) · 5 (contrôle) · 6 (panneau) · 8 (menu) · 12 (dialogue) · 14 (carte)
Hauteurs : 24 puce · 30 contrôle · 32 champ · 34 barre · 40 barre · 44 en-tête · 48 pied
```

## 6. Squelette d'une planche (à copier tel quel)

```js
const H = (kicker, title, desc, w = 900) => `<Frame flex="col" gap={8} w="fill">
  <Text size={10} weight={600} color="#E8862E" letterSpacing={2}>${kicker}</Text>
  <Text size={34} weight={700} color="#F2E8DC" letterSpacing={-0.8}>${title}</Text>
  <Text size={13} color="#8C8C98" w={${w}} lineHeight={20}>${desc}</Text>
</Frame>`;

const card = (title, note, body, w, h) => `<Frame flex="col" gap={14} p={18} rounded={14} bg="#101016" stroke="#FFFFFF0A" strokeWidth={1} strokeAlign="inside" w={${w}}${h ? ` h={${h}}` : ""}>
  <Frame flex="col" gap={3} w="fill"><Text size={12} weight={700} color="#F2E8DC">${title}</Text><Text size={9.5} color="#6C6C78">${note}</Text></Frame>
  <Frame flex="col" gap={10} w="fill" grow={1}>${body}</Frame>
</Frame>`;

const kick = (t) => `<Text size={9} weight={700} color="#6C6C78" letterSpacing={1.2}>${t}</Text>`;

const specRow = (n, v) => `<Frame flex="row" items="center" h={26} w="fill" stroke="#FFFFFF08" strokeWidth={1} strokeAlign="inside"><Text size={9.5} color="#B8B2A8" grow={1}>${n}</Text><Text size={9} weight={600} color="#FFB259" font="JetBrains Mono">${v}</Text></Frame>`;
```

Structure : en-tête `H(...)` → rangées `<Frame flex="row" gap={18} w="fill" items="start">` →
3 cartes de **456** ou 2 cartes (**760** + **626**) ou 1 carte **1404** → bandeau de règle final.

Bandeau de règle (dernière rangée, une seule fois par page) :
```js
<Frame flex="row" items="center" gap={10} w="fill" p={16} rounded={10} bg="#E8862E0F" stroke="#E8862E2E" strokeWidth={1} strokeAlign="inside">
  <Icon name="lucide:info" size={16} color="#FFB259" />
  <Text size={10.5} color="#E8D9C8" grow={1}>RÈGLE EN UNE PHRASE.</Text>
</Frame>
```
Chaque carte porte un titre + une note de spécification (dimensions). Chaque planche
contient au moins un tableau de spécifications (`specRow`).

## 7. Pièges OpenPencil (déjà rencontrés — ne pas les refaire)

1. `grow` n'accepte que `0` ou `1`. Pour deux colonnes 351/351 mettre `w={351}`.
2. Un `Frame flex="row"` dans une colonne **doit** avoir `w="fill"`, sinon il se réduit au contenu.
3. Un `Text` en `grow={1}` dans une rangée casse le retour à la ligne → donner `w={n}` explicite.
4. `w="fill"` sur un enfant `position="absolute"` donne 100 px → largeur numérique.
5. Toute valeur JS doit être interpolée : `w={${w}}`, `h={${h}}`, `weight={${w}}`.
   Un `w={240}` littéral dans une fonction doit devenir `w={${w}}`.
6. `mt`, `my` sont ignorés sur `<Frame>` : utiliser `pt`, ou un `<Frame h={8} />` d'espacement.
7. Une cellule sans `h` chevauche la suivante : toujours `h` sur les rangées de tableau.
8. Pas de pourcentage : calculer en px (`w={${pct}}`).
9. `batch_update` refuse `width` ; pour fixer une largeur, `update_node({width})` sur un nœud
   non-`grow`. Un parent en `grow` peut refuser : reparenter ou re-rendre la carte.
10. `clone_nodes` duplique à côté ; `render(parent_id=…)` ajoute à la fin ; `reparent_node`
    déplace réellement (permet de réordonner une carte).
11. Ne jamais mettre un cadre à `h="fill"` dans un parent `h="hug"`.
12. Après 2 échecs de mise en page sur une carte : la supprimer et la re-rendre proprement
    avec des largeurs fixes, plutôt que d'empiler des rustines.

## 8. Emblème

```js
// 1) rendre une tuile vide (feuille, sans enfant)
const tile = await tools.openpencil.render({
  jsx: `<Frame name="Emblème" w={96} h={96} rounded={22} bg="#E8862E" overflow="hidden" />`,
  parent_id: carteId, document_id, page_id,
});
// 2) poser l'image
await tools.openpencil.set_image_fill({
  id: tile.id, image_path: "/home/gerard/Documents/projects/system/yaor-os/maquettes/brand/exports/logo-mark-256.png",
  scale_mode: "FIT", document_id, page_id,
});
```
Variantes : sur ambre (image telle quelle), sur sombre (`bg="#1A1A22"` + filet),
monochrome (tuile `#F2E8DC` avec l'image en `FIT`).
Rayon de l'icône d'app : 22 % du côté (96 → 22, 128 → 28).

## 9. Profil Cupertino — « liquid glass » (obligatoire)

Le verre liquide n'est pas un fond gris translucide : c'est **quatre couches**. Ne jamais
l'appliquer à une surface de contenu (carte, table, liste) : seulement au chrome flottant
(barre de menus, Dock, Spotlight, Centre de contrôle, popovers, feuilles, HUD).

```js
// 1. fond (papier peint ou contenu derrière) — toujours présent sous du verre
<Frame w={W} h={H} overflow="hidden" position="relative" rounded={R}
  fills={[linearGradient([["#3A2413", 0], ["#6B3B12", 0.55], ["#0B0B0F", 1]], { transform: [[0, 1, 0], [-1, 0, 1]] })]}>

  // 2. la plaque de verre
  <Frame position="absolute" x={..} y={..} w={..} h={..} rounded={..} overflow="hidden"
    stroke="#FFFFFF2E" strokeWidth={1} strokeAlign="inside"
    shadow="0 24 60 #000000A6, inset 0 1 0 #FFFFFF33"
    fills={[linearGradient([["#FFFFFF26", 0], ["#FFFFFF0F", 0.42], ["#FFFFFF1F", 1]], { transform: [[0, 1, 0], [-1, 0, 1]] })]}>

    // 3. reflet spéculaire : 1 px en haut, dégradé horizontal
    <Frame position="absolute" x={0} y={0} w={WW} h={1}
      fills={[linearGradient([["#FFFFFF00", 0], ["#FFFFFF8C", 0.35], ["#FFFFFF8C", 0.65], ["#FFFFFF00", 1]])]} />
    // 4. assise : voile sombre en bas, 18 px, pour détacher le texte du fond
    <Frame position="absolute" x={0} y={HH - 18} w={WW} h={18}
      fills={[linearGradient([["#00000000", 0], ["#0000004D", 1]], { transform: [[0, 1, 0], [-1, 0, 1]] })]} />
  </Frame>
</Frame>
```

Règles du verre :
- Opacité du verre : **12–16 %** de blanc sur fond sombre, **60–70 %** de blanc laiteux
  (`#FFFFFFB3`) quand le verre est éclairé (barre de menus au soleil, Dock survolé).
- Filet extérieur `#FFFFFF2E`, filet intérieur haut `#FFFFFF33` (le « liseré »).
- Ombre large et basse : `0 24 60` pour le Dock, `0 18 44` pour un popover, `0 40 90` pour une feuille.
- Rayon : barre de menus 0 (collée en haut) mais ses angles bas 0 ; Dock 22 ; pastille 18 ;
  Spotlight 16 ; Centre de contrôle 18 ; popover 12.
- Les **contrôles posés sur du verre** ne sont jamais transparents : ils reprennent
  `#FFFFFF1A` + filet `#FFFFFF29`, ou l'ambre plein pour l'action primaire.
- Le verre ne porte jamais de texte sous 9 px ni de texte `#6C6C78` : sur verre, texte
  secondaire = `#E0D8CE`.
- Toujours vérifier au PNG que le texte reste lisible sur le point le plus clair du fond.

## 10. Contenu attendu, page par page

### Socle 10 · Popovers & notifications (`tab-2` `1146965620:1748`)
1. Anatomie d'un popover (flèche 12×6, carte 320, en-tête 40, corps p 14, pied 48) + les
   4 placements (bas, haut, gauche, droite) avec décalage 8 px et retournement en bord d'écran.
2. Trois popovers réels : actions rapides (3 boutons icône), formulaire (champ + Annuler/Valider),
   information (titre + 2 lignes + lien).
3. Infobulle : délai 400 ms, 24 px de haut, max 220 px, raccourci en JetBrains Mono.
4. Notifications : 4 tons (succès, info, attention, erreur), 340 px, icône + titre + texte +
   action + fermeture + barre de temps 2 px qui se vide.
5. Spécifications (largeur, flèche, décalage, ombre, durée, pile max 3).

### Socle 11 · Barres latérales & listes (`tab-2` `1146965620:1749`)
1. Barre latérale 240 : en-tête 44, titres de section 8/700/+1, item 30 (icône 14, libellé 10,5),
   état actif (fond ambre 10 %, texte #F2E8DC, barre 2 px à gauche), badge, repli 56 (icônes seules).
2. Rangées de liste 32 (dense), 44 (standard), 56 (riche : tuile + titre + sous-titre + méta).
3. Arborescence : chevron 10, retrait 16 par niveau, guide vertical 1 px.
4. Tableau : en-tête 28, tri, case 14, colonnes nom/modifié/type/taille, pas de zébrure.
5. États : vide (icône 32 + phrase + action), chargement (3 squelettes), pied de liste (compte).
6. Spécifications.

### Socle 12 · Iconographie & emblème (`tab-2` `1146965620:1750`)
1. Grille Lucide : 24 icônes dans des tuiles 40, trait 1.5, jeu d'icônes réellement utilisées
   (folder, file-text, search, settings-2, terminal, image, mail, calendar, clock, trash-2,
   plus, x, check, chevron-right, chevron-down, ellipsis, layout-grid, panel-left, sun, volume-2,
   wifi, battery-full, download, alert-triangle).
2. Échelles 12/14/16/20/24/32 avec alignement optique et pixel grid.
3. Conteneurs d'icône : 28/32/40, rayons 6/8/10, quatre teintes (neutre, ambre 12 %, succès 12 %,
   danger 12 %).
4. Emblème : tuile 96/128 sur ambre, sur sombre, monochrome ; espace de respiration = ¼ du côté ;
   taille minimale 16.
5. Usages interdits : étirement, rotation, ombre portée, teinte hors palette, emblème sur photo chargée.
6. Règles : une seule famille, jamais d'icône pleine, jamais d'emoji, taille paire.

### Socle 13 · États & interactions (`tab-2` `1146965620:1751`)
1. Matrice d'état sur bouton primaire, secondaire, fantôme : repos, survol, appui (translate 1 px,
   ombre retirée), focus (anneau 3 px #E8862E40 + filet #E8862E), sélectionné, désactivé, chargement.
2. Même matrice sur champ, case, interrupteur, ligne de liste.
3. Durées et courbes : 80 ms (survol) · 120 ms (appui) · 160 ms (ouverture) · 240 ms (feuille) ;
   `ease-out` à l'ouverture, `ease-in` à la fermeture ; jamais d'animation > 300 ms.
4. Curseurs : flèche, main, texte, colonne, interdit, attente.
5. Chargement : squelette, spirale 16, barre indéterminée, attente bloquante (voile 40 %).
6. Spécifications + règle « le survol ne change jamais la taille ».

### Socle 14 · Accessibilité (`tab-2` `2056341161:1789`)
1. Contrastes mesurés (sombre **et** clair) : 8 paires avec le ratio réel, seuil 4,5:1 texte,
   3:1 éléments non textuels.
2. Cibles : 24 px minimum, 44 px recommandé ; espacement 8 px entre cibles.
3. Focus visible : anneau 2 px + halo 3 px, jamais `outline: none`, ordre de tabulation.
4. Mouvement réduit : équivalents instantanés des 4 animations clés.
5. Ne jamais coder l'information par la couleur seule : icône + texte + forme.
6. Libellés et annonces lecteur d'écran (exemples de `aria-label` en mono), carte clavier complète.

### Socle 15 · Règles & jetons (`tab-2` `2056341161:1790`)
1. Tableau des jetons (nom, sombre, clair, usage) — 14 lignes.
2. Échelles : espacement 2/4/8/12/16/24/32/48/64, rayons 3/5/6/8/12/14/22, typo 8→34.
3. À faire / à ne pas faire (6 paires concrètes avec vignette).
4. Nommage des fichiers et des calques, ordre des pages, versionnage (`v0.3`).
5. Liste de contrôle finale (8 cases) avant de livrer une planche.

### Classique 06 · Explorateur (`tab-10` `2056341161:6163`)
Fenêtre Explorateur complète : barre d'onglets 40, fil d'Ariane 34, barre de commandes 44,
volet de navigation 240, volet de contenu (tableau détaillé), volet d'aperçu 280, barre d'état 28.
Puis : vue icônes (grille 96), vue compacte, menu contextuel de fichier, infobar de synchronisation.

### Classique 07 · Écran d'exemple (`tab-10` `2056341161:6164`)
Un bureau 1440×900 en situation : fond, 2 fenêtres (Explorateur + Paramètres), barre des tâches
48, menu Démarrer ouvert, 3 icônes de bureau, emblème. Puis la **même scène en thème clair**
(jetons Papier) en dessous ou à droite, et une légende des 6 points clés.

### Cupertino 02 · Barre de menus (`tab-14` `2056341161:6166`)
Barre de menus 28 px en verre (liquid glass) : emblème YAOR à gauche, menus Fichier/Édition/
Présentation/Fenêtre/Aide, zone droite (statut, wifi, batterie, horloge, recherche). Puis :
menu ouvert en verre 220 px avec raccourcis, menus déroulants imbriqués, état sombre et clair,
règles de verre.

### Cupertino 03 · Dock & menus (`tab-14` `2056341161:6167`)
Dock en verre 22 de rayon : 8 icônes 48, séparateur, corbeille ; états repos/survol/actif
(point 4 px), loupe de survol (icône 64), indicateur d'application ouverte ; menu contextuel
du Dock ; jumplist ; version claire.

### Cupertino 04 · Éléments macOS (`tab-14` `2056341161:6168`)
Briques propres au profil : feuille attachée (sheet) qui descend du titre, barre d'outils
unifiée 52 avec segmented control 28, pastilles de couleur, barre latérale source-list 220
avec divulgation, pied de fenêtre, séparateur 1 px, bouton d'aide « ? » ; chacun avec sa géométrie.

### Cupertino 05 · Spotlight & Centre de contrôle (`tab-14` `2056341161:6169`)
Spotlight : plaque de verre 640×400 flottante, champ 56 avec icône 20, résultats groupés
(section 9/700, ligne 44, sélection ambre 12 %), aperçu à droite, raccourcis ⌘↩.
Centre de contrôle : 2×2 tuiles de verre (wifi/bluetooth/airdrop, focus, écran, son),
curseurs verticaux, pied. Les deux en verre, sur un fond papier peint.

### Cupertino 06 · Finder & listes (`tab-14` `2056341161:6170`)
Fenêtre Finder complète en verre sur la barre latérale et la barre d'outils, opaque dans le
contenu : 3 modes (icônes, liste, colonnes), barre latérale 220, chemins, aperçu 300,
étiquettes de couleur, recherche 220, pied de fenêtre 22.

### Cupertino 07 · Écran d'exemple (`tab-14` `2056341161:6171`)
Bureau 1440×900 en situation : papier peint ambre, barre de menus en verre, fenêtre Finder,
Dock en verre avec 8 icônes, Spotlight ouvert en verre, emblème. Puis la même scène en clair.
Légende des 6 points de verre (opacité, liseré, ombre, rayon, contraste, lisibilité).

### Tiling 02 · Barre supérieure (`tab-12` `2056341161:6173`)
Barre 36 px : espaces numérotés 1–5, titre d'espace, indicateur de disposition (3 variantes),
zone de statut, horloge, palette. États : espace actif, survol, espace vide. Version compacte 28.

### Tiling 03 · Palette de commandes (`tab-12` `2056341161:6174`)
Palette flottante 560 : champ 44, catégories, commandes avec raccourcis en mono, sous-commandes,
historique, état vide, exécution en cours. Raccourci ⌘K visible.

### Tiling 04 · Éléments Tiling (`tab-12` `2056341161:6175`)
Briques du profil : bordure de panneau actif 2 px, poignée de redimensionnement 6 px,
indicateur de focus, onglets verticaux 32, barre de titre de panneau 28, menu de disposition,
badge d'espace, aperçu de déplacement (rectangle ambre 20 % + filet pointillé).

### Tiling 05 · Espaces & raccourcis (`tab-12` `2056341161:6176`)
Carte des espaces (5 vignettes de disposition), raccourcis clavier (tableau 10 lignes),
conflits, mode insertion, déplacement de fenêtre entre espaces, retour visuel (HUD 3 s).

### Tiling 06 · Arborescence & onglets (`tab-12` `2056341161:6177`)
Arborescence de projet 240 avec guides, onglets verticaux, fil d'Ariane compact, panneau
de détail 320, historique, recherche filtrante, état vide, menu contextuel d'onglet.

### Tiling 07 · Écran d'exemple (`tab-12` `2056341161:6178`)
Bureau 1440×900 : 3 panneaux tuilés (éditeur, terminal, aperçu), barre supérieure, palette
ouverte, onglets verticaux, emblème, indicateur d'espace. Puis la même scène en clair.

## 11. Export

```
maquettes/ui-ux/screens/socle/NN-nom.png
maquettes/ui-ux/screens/classique/NN-nom.png
maquettes/ui-ux/screens/cupertino/NN-nom.png    (profil Cupertino)
maquettes/ui-ux/screens/tiling/NN-nom.png
```
Nommage : deux chiffres, minuscules, tirets, sans accents — `10-popovers.png`,
`12-iconographie.png`, `07-ecran-clair.png` (variante claire = planche séparée seulement
si elle ne tient pas sur la même page).

Qualité : `scale: 1`, `maxEdge: 1600`, PNG. Une planche = un export = un fichier.

## 12. Rapport attendu

À la fin, renvoyer un tableau : page, id du nœud racine, chemin du PNG, défauts restants.
Pas de commentaire sur les autres pages. Si un blocage d'outil survient, le décrire en une
ligne et proposer le contournement appliqué.
