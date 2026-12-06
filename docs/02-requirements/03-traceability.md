# Matrice de traçabilité des exigences

> **Version** 0.6 · **Statut** Brouillon · **Dernière mise à jour** 05/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Chaque exigence remonte à une source et descend vers au moins une vérification.
Les identifiants d'exigence sont définis dans `02-requirements/01-srs.md` ; les tests dans
`06-testing/02-test-cases.md`.

| Requirement | Architecture | Test |
|---|---|---|
| REQ-SW-001 | Linux kernel | TEST-SYS-001 |
| REQ-SW-002 | Component selection | TEST-ARCH-001 |
| REQ-SW-003 | Component selection | TEST-ARCH-002 |
| REQ-SW-004 | Component selection | TEST-ARCH-003 |
| REQ-SW-005 | Graphics architecture | TEST-GFX-001 |
| REQ-SW-005 | Graphics architecture (ADR-024) | TEST-GFX-002 |
| REQ-SW-005 | Graphics architecture (compositor, ADR-005) | TEST-GFX-003 |
| REQ-SW-005 | Graphics architecture (compatibilité X11, ADR-005) | TEST-GFX-004 |
| REQ-SW-006 | Desktop architecture | TEST-DESK-001 |
| REQ-SW-006 | Desktop Core LLD (tiling maître+pile, raccourcis, ADR-005) | TEST-DESK-001 |
| REQ-SW-006 | Desktop Core LLD (multi-écrans : 2 sorties, swap trans-sortie) | TEST-DESK-001 |
| REQ-SW-007 | Desktop architecture | TEST-DESK-002 |
| REQ-SW-008 | UI/UX | TEST-UI-001 |
| REQ-SW-009 | UI/UX | TEST-UI-002 |
| REQ-SW-009 | UI/UX — bascule de profil à chaud | TEST-UI-004 |
| REQ-SW-010 | UI/UX | TEST-UI-003 |
| REQ-SW-010 | UI/UX — bascule de profil à chaud | TEST-UI-004 |
| REQ-SW-011 | Système de plugins (conception uniquement, cible v1.0) | TEST-PLUGIN-001 |
| REQ-SW-012 | Accessibility architecture | TEST-A11Y-001 |
| REQ-SW-013 | Accessibility architecture | TEST-A11Y-002 |
| REQ-SW-014 | Component selection | TEST-ARCH-004 |
| REQ-SW-015 | Config engine | TEST-CONFIG-001 |
| REQ-SW-015 | Config Engine LLD (desktop.toml, SIGHUP, rebind) | TEST-CONFIG-001 |
| REQ-SW-016 | Deployment/build | TEST-BUILD-001 |
| REQ-SW-017 | Deployment/build | TEST-BOOT-001 |
| REQ-SW-018 | Testing strategy | TEST-TRACE-001 |
| REQ-SW-024 | Component selection (ADR-013) | TEST-NET-001 |
| REQ-SW-024 | Component selection (ADR-013) | TEST-NET-002 |
| REQ-SW-024 | Component selection (ADR-013) | TEST-NET-003 |
| REQ-SW-021 | System services (ADR-014) | TEST-SESS-001 |
| REQ-SW-023 | System services (ADR-014) | TEST-SESS-002 |
| REQ-SW-023 | System services (ADR-014) | TEST-SESS-003 |
| REQ-SW-025 | Component selection (ADR-015) | TEST-STOR-001 |
| REQ-SW-025 | Component selection (ADR-015) | TEST-STOR-002 |
| REQ-SW-019 | Installer & updates (ADR-015) | TEST-INST-001 |
| REQ-SW-020 | Installer & updates (ADR-015) | TEST-UPD-001 |
| REQ-SW-022 | Security (ADR-007) | TEST-SEC-001 |
| REQ-SW-026 | Installer & updates (ADR-015) | TEST-INST-002 |
| REQ-SW-027 | UI/UX — verre (ADR-027) | TEST-UI-005 |
| REQ-SW-028 | Brand — Braise (ADR-028) | TEST-UI-005 |
| REQ-SW-029 | Design — notifications (ADR-028) | TEST-UI-006 |
| REQ-SW-030 | Design — outils superposés (ADR-029) | TEST-UI-007 |
| REQ-SW-031 | Design — compositor, raccourcis | TEST-KEYS-001 |
| REQ-SW-032 | SAD — rendu CPU/GPU (ADR-024) | TEST-COMPAT-002 |
| REQ-NF-001 | SAD § 1 — performances | TEST-PERF-001 |
| REQ-NF-002 | SAD § 1 — mémoire | TEST-PERF-001 |
| REQ-NF-003 | UI/UX — contraste | TEST-A11Y-003 |
| REQ-NF-004 | Accessibility engine | TEST-A11Y-001 |
| REQ-NF-005 | Security — aucune collecte | TEST-SEC-002 |
| REQ-NF-006 | Security — données locales | TEST-SEC-002 |
| REQ-NF-007 | Deployment — console de secours | TEST-REL-001 |
| REQ-NF-008 | C4 — compatibilité x86_64 | TEST-COMPAT-001 |
| REQ-NF-009 | Config engine — relecture à chaud | TEST-CONFIG-002 |
| REQ-NF-010 | Test strategy — couverture | TEST-TRACE-001 |
| REQ-NF-011 | Build notes — hors ligne | TEST-BUILD-002 |
| REQ-NF-012 | Design — parité CPU↔GPU | TEST-GFX-005 |
| REQ-NF-013 | Deployment — QEMU BIOS/UEFI | TEST-BOOT-001 |
| HRS-HW-001 | Cible x86_64 | TEST-BUILD-001 |
| HRS-HW-002 | GPU compatible Mesa | TEST-HW-002 |
| HRS-HW-003 | Pile d'entrée libinput | TEST-GFX-003 |
| HRS-HW-004 | Environnement QEMU | TEST-BOOT-001 |
| HRS-HW-005 | Boot x86_64 BIOS/UEFI | TEST-BOOT-001 |
| HRS-HW-006 | Rendu CPU sans accélération | TEST-COMPAT-002 |
| HRS-HW-007 | Environnement de performance 2 Go/4 vCPU | TEST-PERF-001 |
| REQ-SW-033 | Pile audio PipeWire/WirePlumber | TEST-AUD-001 |
| REQ-SW-034 | Contrat public ext-workspace-v1 + profils chauds | TEST-WS-002, TEST-CONFIG-002 |
