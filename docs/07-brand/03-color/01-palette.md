# Palette de marque : YAOR OS

> **Version** 0.2 · **Statut** Brouillon · **Dernière mise à jour** 16/12/2026
> **Responsable** porteur du projet · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

La palette de marque fixe les couleurs **canoniques**. L'interface les consomme via le
thème ; ce document ne remplace pas `08-ui-ux/02-system/04-color.md`.

> **Mise à jour (16/12/2026).** L'ADR-033 fait des jetons des maquettes 2026
> (`maquettes/ui-ux/screens/yaor-desktop-tokens.md`) la palette du bureau d'usine :
> ambre `#E8862E`, surfaces et texte étagés. La palette « Braise » v0.7 (`#FF7A1A`)
> passe en héritée (§ 4) ; l'emblème de marque garde son graphisme exporté (§ 3).

## 1. Palette du bureau (2026 — canonique pour l'interface)

| Rôle | Valeur | Nom | Usage |
|---|---|---|---|
| Nuit | `#0B0B0F` | Fond | Fonds, barres, supports sombres |
| Fenêtre | `#17171D` | Surface | Corps de fenêtre |
| Contenu | `#0F0F13` | Surface sombre | Zone de contenu |
| Élevée | `#1B1B22` | Surface élevée | Dialogues, notifications |
| Carte | `#1A1A21` | Surface | Boutons, tuiles, éléments de liste |
| Ambre | `#E8862E` | Accent | Focus, action primaire, jauges, dock actif |
| Ambre clair | `#FFB259` | Accent clair | Icône active, sélection |
| Ambre profond | `#7A3E10` | Accent profond | Dégradé de l'emblème, profondeur |
| Ambre sombre | `#B96A1F` | Accent sombre | Bordure, pression |
| Ivoire | `#F2E8DC` | Texte | Titres et corps |
| Cendre | `#B8B2A8` | Texte secondaire | Libellés, menus |
| Brume | `#8C8C98` | Texte tertiaire | Métadonnées, sections |

## 2. Couleurs sémantiques

| Rôle | Valeur | Sens |
|---|---|---|
| Succès | `#8BD17C` | État sain, confirmation, jauges saines |
| Alerte | `#FBBF24` | Avertissement |
| Danger | `#E85C4A` | Erreur, action destructive, bouton fermer (feux) |

Ces couleurs ne changent pas de sens avec un préset.

## 3. Emblème de marque

L'emblème exporté (`05-assets`, `maquettes/brand/exports/`) conserve son dégradé
historique : `#FF7A1A` (avec `#FFD08A` et `#C85A0B`). C'est un **graphisme**, pas un
jeton d'interface : il ne suit pas la bascule d'ambre du bureau. Harmoniser l'emblème
avec `#E8862E` est un point ouvert à charge du référent marque (ré-export des SVG/PNG).

Une **proposition** de déclinaison est disponible dans
`maquettes/brand/exports/ambre-2026/` (SVG + six tailles 24 à 512) : mêmes tracés,
dégradé recalé sur les jetons d'interface (`#FFB259` → `#E8862E` → `#7A3E10`). Elle
n'est **pas** la marque en vigueur tant que le référent marque ne l'a pas arbitrée ;
les exports racine restent la référence pour l'image et la documentation.

## 4. Palettes héritées

- **v0.7 « Braise »** (ADR-028, remplacé par l'ADR-033 pour le bureau) : graphite nuit
  `#0B0D12`, accent `#FF7A1A`, accent sombre `#C85A0B`, texte `#F4F1EC`, gris
  `#98A0B3`, ardoise `#181C25`, succès `#34D399`, danger `#F87171`. Le préset
  `glass-braise` d'aujourd'hui ne contient plus ces valeurs.
- **v0.6 « ambre sur noir »** : le préset `flat` conserve cette palette (fond `#101014`,
  accent `#E8862E`, bordure `#B96A1F`, texte `#F2E8DC`) pour le retour arrière et la
  comparaison QA.

## 5. Proportions

- Fond nuit : ~80 % d'une surface.
- Surfaces (fenêtre, carte, élevée) : ~15 %.
- Accent : ~5 %, réservé au focus, à l'action et aux jauges.
- Une couleur sémantique n'apparaît que pour son état.

## 6. Règles

1. L'accent ne sert pas de fond de texte courant.
2. Le texte ivoire ne se pose pas directement sur l'accent sans vérification de contraste.
3. Une déclinaison imprimée utilise la nuit et l'ambre ; le verre n'est pas imprimé.
4. Les valeurs exactes sont dans `08-ui-ux/02-system/06-design-tokens.json`.