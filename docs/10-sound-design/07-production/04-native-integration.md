# Intégration native du son : YAOR OS

> **Version** 0.2 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Ce qui existe

| Élément | État |
|---|---|
| PipeWire + wireplumber | Présents dans l'image (ADR-024) |
| ALSA | Présent ; `amixer` n'est pas installé |
| `pw-cat` | Utilisé en QA pour vérifier la sortie audio |
| Centre de contrôle | Affiche le volume si un mixer est disponible ; sinon le contrôle est masqué |
| Sons système YAOR | 5 WAV livrés (non intégrés) |

## 2. Principe d'intégration

Un futur moteur de sons système serait un **client de la pile audio existante**, pas un
second serveur : il ne remplace ni PipeWire ni wireplumber (RG-001, RG-010). Il lit un
catalogue, joue un fichier sur l'événement demandé et respecte la coupure utilisateur.

```text
événement (notification, erreur…)
  -> moteur de sons (YAOR, à définir)
  -> PipeWire
  -> ALSA / matériel
```

## 3. Points à trancher

| Question | Statut | Responsable | Échéance |
|---|---|---|---|
| Le moteur est-il un démon unique ou une bibliothèque par composant ? | `À DÉFINIR` | Mainteneur | Avant v0.9 |
| Comment l'utilisateur coupe-t-il les sons système ? | `À DÉFINIR` | Mainteneur | Avant v0.9 |
| Le volume système est-il distinct du volume média ? | `À DÉFINIR` | Mainteneur | Avant v0.9 |
| Que faire si PipeWire est absent ? | Silence + signal visuel, jamais un échec bloquant | Mainteneur | Avant v0.9 |
| Faut-il installer `alsa-utils` pour le volume du centre ? | `À DÉFINIR` | Mainteneur | Avant v0.9 |

## 4. Règles

1. Aucun composant ne parle directement au matériel audio : tout passe par PipeWire/ALSA.
2. L'absence de sortie audio ne bloque jamais le démarrage ni une action.
3. Une erreur de lecture est journalisée, pas répétée en boucle.
4. Aucun son n'est joué sans action ou événement identifiable.

## 5. Vérification

Les fichiers sont vérifiés hors session (format, durée, crête, absence de clip). Cas à
ajouter dans `06-testing/02-test-cases.md` lors de l'intégration : lecture d'un son, coupure,
absence de périphérique, non-régression visuelle. Aucun cas de lecture n'est exécutable
aujourd'hui, faute de moteur.
