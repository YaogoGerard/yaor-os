# Palette de marque : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Dernière mise à jour** 30/11/2026
> **Responsable** porteur du projet · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

La palette de marque fixe les couleurs **canoniques**. L'interface les consomme via le
thème ; ce document ne remplace pas `08-ui-ux/02-system/04-color.md`.

## 1. Couleurs principales

| Rôle | Valeur | Nom | Usage |
|---|---|---|---|
| Graphite nuit | `#0B0D12` | Fond | Fonds, barres, supports sombres |
| Braise | `#FF7A1A` | Accent | Emblème, accent, action |
| Braise profonde | `#C85A0B` | Accent sombre | Bordure, pression |
| Ivoire | `#F4F1EC` | Texte | Texte sur fond sombre |
| Ardoise | `#181C25` | Surface | Cartes, boutons |

## 2. Couleurs sémantiques

| Rôle | Valeur | Sens |
|---|---|---|
| Succès | `#34D399` | État sain, confirmation |
| Alerte | `#FBBF24` | Avertissement |
| Danger | `#F87171` | Erreur, action destructive |

Ces couleurs ne changent pas de sens avec un préset.

## 3. Palette héritée (v0.6)

Le préset `flat` conserve la palette « ambre sur noir » :

| Rôle | Valeur |
|---|---|
| Fond | `#101014` |
| Accent | `#E8862E` |
| Bordure | `#B96A1F` |
| Texte | `#F2E8DC` |

Elle n'est plus la référence d'identité ; elle reste disponible pour le retour arrière et
la comparaison QA.

## 4. Proportions

- Fond graphite : ~80 % d'une surface.
- Surface : ~15 %.
- Accent : ~5 %, réservé au focus, à l'action et aux jauges.
- Une couleur sémantique n'apparaît que pour son état.

## 5. Règles

1. L'accent ne sert pas de fond de texte courant.
2. Le texte ivoire ne se pose pas directement sur l'accent sans vérification de contraste.
3. Une déclinaison imprimée utilise le graphite et l'accent ; le verre n'est pas imprimé.
4. Les valeurs exactes sont dans `08-ui-ux/02-system/06-design-tokens.json`.
