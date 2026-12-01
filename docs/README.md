# Documentation : YAOR OS

Documentation industrielle du projet YAOR OS. Elle suit le guide `RECIPE.md` (v4.0) :
documents courts, statuts explicites, exigences identifiées et traçables.

## Structure

```text
docs/
├── product/          prd, business-rules, glossary, design-principles,
│                     roadmap, milestones
├── requirements/     srs, hrs, traceability
├── architecture/     c4-model, sad, deployment, component-selection
├── security/         security-privacy
├── design/           components, data-model, api, config-schema,
│                     compositor, desktop-core, config-engine, installer,
│                     system-services, accessibility-engine, plugin-system
├── testing/          test-strategy, test-cases, test-report,
│                     evidence-graphics, handovers, gl-preparation, spike
├── brand/            strategy, color, geometry, guidelines, assets
├── ui-ux/            implementation, system, research, components, qa, sensory-signature
├── sound-design/     direction, catalog (JSON + Markdown), production
├── contributing/     commits, build-notes
├── adr/              décisions d'architecture (ADR-000 à ADR-030)
└── recipe-review.md  bilan de conformité et actions restantes
```

Les documents du **socle** sont : `product/prd.md`, `product/business-rules.md`,
`product/glossary.md`, `requirements/srs.md`, `architecture/c4-model.md`,
`architecture/sad.md`, `architecture/deployment.md`, `security/security-privacy.md`,
`design/data-model.md`, `testing/test-strategy.md`, `testing/test-cases.md`,
`testing/test-report.md`.

## Conventions

### En-tête

Chaque document commence par :

```markdown
> **Version** 0.1 · **Statut** Brouillon · **Date** JJ/MM/AAAA
> **Responsable** <rôle> · **Relecteurs** <rôles>
```

Statuts : **Brouillon** → **En relecture** → **Validé** → **Obsolète**. Un document
validé ne se modifie pas sans nouvelle version ; une décision se remplace, elle ne se
réécrit pas.

### Identifiants

| Préfixe | Objet | Document |
|---|---|---|
| `REQ-SW-` | Exigence fonctionnelle | `requirements/srs.md` |
| `REQ-NF-` | Exigence de qualité | `requirements/srs.md` |
| `RG-` | Règle métier | `product/business-rules.md` |
| `TEST-` | Cas de test | `testing/test-cases.md` |
| `SND-` | Son système | `sound-design/catalog/system-sounds.md` |
| `ADR-` | Décision d'architecture | `docs/adr/` |

Mots-clés : **DOIT**, **NE DOIT PAS**, **DEVRAIT**, **NE DEVRAIT PAS**, **PEUT**
(RFC 2119 / RFC 8174). Méthodes de vérification : **T** test, **D** démonstration,
**I** inspection, **A** analyse.

### Noms de fichiers

kebab-case, sans préfixe numérique, en anglais. Corps des documents en français ;
identifiants et titres techniques en anglais lorsque c'est l'usage.

## Règles de rédaction

1. **Une information, un endroit.** Une valeur n'est pas recopiée dans trois documents :
   elle est définie une fois, les autres la référencent.
2. **Aucune valeur inventée.** Une information manquante s'écrit `À DÉFINIR` avec un
   responsable et une échéance.
3. **Le code et la configuration font foi.** Une couleur, une borne ou un protocole se
   vérifie dans `components/` ou `default.toml`, pas dans un souvenir.
4. **Pas de binaire dans `docs/`.** Les captures, maquettes, SVG et sons vont dans
   `maquettes/` à la racine du projet.
5. **Un document = un lecteur.** Le PRD s'adresse au produit, le SAD à l'architecture, le
   rapport de test à la décision de livraison.

## Où trouver quoi

| Question | Document |
|---|---|
| Pourquoi le projet existe-t-il ? | `product/prd.md` |
| Quelles règles le produit respecte-t-il ? | `product/business-rules.md` |
| Que doit faire le système ? | `requirements/srs.md` |
| Comment est-il construit ? | `architecture/c4-model.md`, `architecture/sad.md` |
| Comment est-il déployé et mis à jour ? | `architecture/deployment.md` |
| Quelles données et quels risques ? | `security/security-privacy.md` |
| Comment un composant fonctionne-t-il ? | `design/components.md` et ses liens |
| Quelles interfaces expose-t-il ? | `design/api.md` |
| Quelle est l'identité visuelle ? | `brand/guidelines/brand-guidelines.md` |
| Comment l'interface est-elle composée ? | `ui-ux/system/design-system.md` |
| Comment est-ce vérifié ? | `testing/test-strategy.md`, `testing/test-report.md` |
| Pourquoi cette décision ? | `docs/adr/` |
| Où en est la conformité au guide ? | `recipe-review.md` |

## Livrables binaires

```text
maquettes/
├── brand/exports/        emblème et déclinaisons raster
├── ui-ux/screens/        rendus des profils, maquettes QA
├── ui-ux/prototypes/     exports interactifs
├── ui-ux/assets/         icônes et illustrations
└── sound-design/audio/   sons livrés (aucun à ce jour)
```

## Principe

> **Reuse what exists. Prefer Rust when suitable. Build what is missing.**

YAOR utilise le noyau Linux comme fondation, réutilise les composants open source
appropriés et privilégie les implémentations Rust lorsqu'elles sont suffisamment adaptées
et matures.
