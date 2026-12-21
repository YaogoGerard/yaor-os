# Documentation : YAOR OS

> **Version** 0.2 · **Statut** Brouillon · **Dernière mise à jour** 15/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Documentation industrielle du projet YAOR OS. Elle suit le guide `RECIPE.md` (v4.0) :
documents courts, statuts explicites, exigences identifiées et traçables.

## Structure

```text
docs/
├── 01-product/          01-prd, 02-business-rules, 03-glossary,
│                        04-design-principles, 05-roadmap, 06-milestones,
│                        07-roadmap-completion
├── 02-requirements/     01-srs, 02-hrs, 03-traceability
├── 03-architecture/     01-c4-model, 02-sad, 03-deployment, 04-component-selection
├── 04-security/         01-security-privacy
├── 05-design/           01-data-model, 02-components, 03-api, 04-config-schema,
│                        05-config-engine, 06-desktop-core, 07-compositor,
│                        08-system-services, 09-installer, 10-plugin-system,
│                        11-accessibility-engine
├── 06-testing/          01-test-strategy, 02-test-cases, 03-test-report,
│                        04-evidence-graphics, 05-gl-preparation-v07,
│                        06/07-handovers, 08-spike-v08-virgl
├── 07-brand/            01-strategy (01-brief, 02-competitive-analysis, 03-concepts,
│                        04-legal-clearance), 02-geometry (01-construction-grid,
│                        02-typography, 03-legibility), 03-color (01-palette,
│                        02-contrast-matrix), 04-guidelines (01-brand-guidelines,
│                        02-clear-space, 03-misuse), 05-assets (00-index)
├── 08-ui-ux/            01-research (01-user-research, 02-platform-guidelines,
│                        03-information-architecture, 04-user-flows, 05-usability-tests),
│                        02-system (01-design-system, 02-spatial-grid, 03-typography,
│                        04-color, 05-elevation, 06-design-tokens.json, 07-desktop-modes,
│                        08-accessibility, 09-themes, 10-desktop-enhancement-spec),
│                        03-components (01-ui-library, 02-motion, 03-states-microcopy),
│                        04-qa (01-audit-checklist), 05-implementation,
│                        06-sensory-signature
├── 10-sound-design/     01-direction (01-manifesto, 02-psychoacoustics,
│                        03-harmonic-architecture), 05-catalog (01-system-sounds,
│                        02-sound-catalog.json), 07-production (01-mastering-standards,
│                        04-native-integration, 05-listening-tests, 06-licenses)
├── 11-adr/              décisions d'architecture (ADR-000 à ADR-033)
├── 12-contributing/     01-build-notes, 02-commits
└── 99-review.md         bilan de conformité et actions restantes
```

> **Renommages.** `deployment-ops.md`, cité par plusieurs ADR historiques, a été scindé
> en `03-architecture/03-deployment.md` (déploiement et exploitation) et
> `12-contributing/01-build-notes.md` (construction). Les citations dans les ADR gardent leur
> valeur historique ; les documents courants renvoient aux deux fichiers actuels.

Les documents du **socle** sont : `01-product/01-prd.md`, `01-product/02-business-rules.md`,
`01-product/03-glossary.md`, `02-requirements/01-srs.md`, `03-architecture/01-c4-model.md`,
`03-architecture/02-sad.md`, `03-architecture/03-deployment.md`, `04-security/01-security-privacy.md`,
`05-design/01-data-model.md`, `06-testing/01-test-strategy.md`, `06-testing/02-test-cases.md`,
`06-testing/03-test-report.md`.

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
| `REQ-SW-` | Exigence fonctionnelle | `02-requirements/01-srs.md` |
| `REQ-NF-` | Exigence de qualité | `02-requirements/01-srs.md` |
| `RG-` | Règle métier | `01-product/02-business-rules.md` |
| `TEST-` | Cas de test | `06-testing/02-test-cases.md` |
| `SND-` | Son système | `10-sound-design/05-catalog/01-system-sounds.md` |
| `ADR-` | Décision d'architecture | `docs/11-adr/` |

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
| Pourquoi le projet existe-t-il ? | `01-product/01-prd.md` |
| Quelles règles le produit respecte-t-il ? | `01-product/02-business-rules.md` |
| Que doit faire le système ? | `02-requirements/01-srs.md` |
| Comment est-il construit ? | `03-architecture/01-c4-model.md`, `03-architecture/02-sad.md` |
| Comment est-il déployé et mis à jour ? | `03-architecture/03-deployment.md` |
| Quelles données et quels risques ? | `04-security/01-security-privacy.md` |
| Comment un composant fonctionne-t-il ? | `05-design/02-components.md` et ses liens |
| Quelles interfaces expose-t-il ? | `05-design/03-api.md` |
| Quelle est l'identité visuelle ? | `07-brand/04-guidelines/01-brand-guidelines.md` |
| Comment l'interface est-elle composée ? | `08-ui-ux/02-system/01-design-system.md` |
| Comment est-ce vérifié ? | `06-testing/01-test-strategy.md`, `06-testing/03-test-report.md` |
| Pourquoi cette décision ? | `docs/11-adr/` |
| Où en est la conformité au guide ? | `99-review.md` |

## Livrables binaires

```text
maquettes/
├── brand/exports/           emblème (SVG maîtres) et déclinaisons raster
├── sound-design/audio/      5 sons livrés (non intégrés au système)
└── ui-ux/
    ├── interface.op         socle commun OpenPencil (17 pages) — source de vérité
    ├── interface.fig        instantané Figma du socle (périmé au 15/12/2026)
    ├── kit-classique.op     kit Classique OpenPencil (8 pages) — source de vérité
    ├── kit-cupertino.op     kit Cupertino OpenPencil (8 pages) — source de vérité
    ├── kit-tiling.op        kit Tiling OpenPencil (8 pages) — source de vérité
    ├── kit-classique.fig    instantanés Figma des kits de profils (périmés au 15/12/2026)
    ├── kit-cupertino.fig
    └── kit-tiling.fig
    └── screens/
        ├── README.md                 index des rendus
        ├── _gabarit.md               spécification de mise en page des planches
        ├── socle/                    17 planches du socle commun (PNG)
        ├── classique/                8 planches du profil Classique (PNG)
        ├── cupertino/                8 planches du profil Cupertino (PNG)
        ├── tiling/                   8 planches du profil Tiling (PNG)
        └── yaor-desktop-tokens.md    jetons de bureau
```

## Principe

> **Reuse what exists. Prefer Rust when suitable. Build what is missing.**

YAOR utilise le noyau Linux comme fondation, réutilise les composants open source
appropriés et privilégie les implémentations Rust lorsqu'elles sont suffisamment adaptées
et matures.
