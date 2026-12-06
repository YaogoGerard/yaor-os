# ADR-006 — Accessibilité par réutilisation d'AT-SPI

**Statut :** Accepté
**Date :** 13/10/2026
**Décisionnaire(s) :** Équipe YAOR
**Décisions liées :** ADR-005, ADR-000

> **Précision (05/12/2026).** L'architecture AT-SPI reste une décision acceptée, mais
> aucun moteur d'accessibilité n'est implémenté dans les crates v0.7. La réalisation
> est reportée à v0.8 ; voir `05-design/11-accessibility-engine.md` et `06-testing/03-test-report.md`.

## Contexte

`accessibility-architecture.md` suppose de « recevoir les événements et demander les
informations accessibles de l'élément ciblé », mais aucun standard d'extraction n'était
cité. L'accessibilité est une composante d'identité du projet (voir PRD).

## Options envisagées

- **Option A — Réutiliser AT-SPI (D-Bus).**
- **Option B — Protocole d'accessibilité propre à YAOR.**
- **Option C — Exigence posée, standard tranché plus tard.**

## Décision

**Option A : réutilisation d'AT-SPI (over D-Bus).** L'extraction des informations
accessibles s'appuie sur le standard AT-SPI, plutôt que d'inventer un protocole
(`RG-001`, ADR-002). L'`Accessibility Engine` YAOR se branche dessus.

## Conséquences

- **Positives :** compatibilité avec l'écosystème d'applications accessibles ; effort
  réduit.
- **Négatives / risques :** AT-SPI sous Wayland nécessite une attention particulière
  (bus d'accessibilité, pont). À valider en phase graphique.
- **Suivi :** le LLD courant est `05-design/11-accessibility-engine.md` ;
  préciser les moteurs de traduction et de TTS (dont le Mooré) par ADR distincts.
