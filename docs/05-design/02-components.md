# Composants logiciels : YAOR OS

> **Version** 0.6 · **Statut** Brouillon · **Dernière mise à jour** 10/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Ce document est l'**index** des composants internes (crates et binaires de
`components/`) et de leur conception détaillée. L'architecture d'ensemble est dans
`03-architecture/02-sad.md`.

| Sujet | Document détaillé |
|---|---|
| Compositor (modules, fenêtrage, XWayland, couches) | `05-design/07-compositor.md` |
| Desktop Core (tiling, raccourcis, politique) | `05-design/06-desktop-core.md` |
| Moteur de configuration | `05-design/05-config-engine.md` |
| Schéma de `desktop.toml` | `05-design/04-config-schema.md` |
| Installateur, slots A/B, mises à jour | `05-design/09-installer.md` |
| Services système | `05-design/08-system-services.md` |
| Moteur d'accessibilité | `05-design/11-accessibility-engine.md` |
| Système de plugins | `05-design/10-plugin-system.md` |

## 1. Compositor et socle

| Composant | Binaire / crate | Responsabilité |
|---|---|---|
| Compositor | `yaor-compositor` | Smithay 0.7 : DRM/KMS, composition, fenêtrage (master-stack, cascade, flottant), couches layer-shell, raccourcis, lancement des outils, décorations serveur, XWayland, verre des barres de titre, journal du renderer |
| Configuration | `yaor-config` | Lecture/écriture de `desktop.toml`, présets `[theme]`, bornes, édition ligne à ligne (commentaires conservés) |
| Interface | `yaor-ui` | `Painter` (couture CPU/GL), matériau verre, icônes vectorielles, typographie Inter, flou, widgets |
| Protocoles | `wayland-protocols` + `yaor-protocol` | `ext-workspace-v1` public pour les clients de session ; `ext-idle-notify-v1`, `ext-session-lock-v1` et `ext-data-control-v1` exposés par le compositor ; `yaor_workspace_v1` privé conservé pour compatibilité CLI (`yaor-ctl`) |
| Système | `yaor-sys` | Instance unique (`NOM.pid`), utilitaires |
| Commun | `yaor-common` | Types partagés |

Les protocoles `ext-idle-notify-v1`, `ext-session-lock-v1` et `ext-data-control-v1` sont
exposés depuis le 02/12/2026. Aucun client de verrouillage ou de veille n'est encore
livré : la capacité existe côté compositor, sans parcours utilisateur encore validé.

## 2. Bureau

| Composant | Binaire | Responsabilité |
|---|---|---|
| Panel | `yaor-panel` | Barre supérieure, menu, taskbar, tray ; point d'entrée des applications internes |
| Dock | `yaor-dock` | Dock flottant centré du profil macOS-like, sans zone exclusive |
| Widget système | `yaor-widget` | Carte du bureau (haut à droite, profil macOS-like) : jauges CPU / mémoire / disque en temps réel (jetons « Widget ») |
| Notifications | `yaor-notifyd`, `yaor-notify` ; `mako` (rôle `notifications`) | Démon YN1 (socket, historique, DND) et CLI d'envoi ; `mako` est sélectionnable par `[clients]` mais n'alimente pas l'historique |
| Centre de contrôle | `yaor-center` | Réseau, volume, luminosité, batterie, silence, bascule verre, historique, alimentation |
| Lanceur | `yaor-spotlight` (natif YAOR) | Carte verre 640 × 400 (maquette `cupertino/05`) : recherche d'applications du catalogue `.desktop` (yaor-assets) + fichiers bornés sous `$HOME` (nom + chemin), navigation clavier, Entrée lance/ouvre (dossier → explorateur, rôle `files`), Mod+T « ouvrir un terminal ici » (rôle `terminal`) ; rôle `launcher` de `[clients]` (défaut depuis le 16/12/2026, ADR-030/034). `fuzzel`/`anyrun` restent en surcharge. `yaor-launcher` retiré — calcul et `> commande` hors périmètre (REQ-SW-030 révisée, ADR-031) |
| Explorateur | `yaor-explorer` | Explorateur de fichiers natif YAOR (ADR-034, maquette `classique/06`) : navigation, tri, recherche, aperçu (palier 1) ; menu contextuel + nouveau/renommer/supprimer/propriétés avec confirmation destructive (palier 2) ; trois modes de vue — liste détaillée, icônes (grille 96), compacte (lignes 24) — presse-papiers couper/copier/coller et barre d'onglets 40 (palier 3) ; vue arborescence — rangée 28, retrait 14, guides 1 px, filtre à ancêtres (palier 4, planche `tiling/06` ; opérations masquées dans cette vue) ; couvre la planche (la sélection multiple, absente des planches — « 1 sélection » — reste hors périmètre) ; **tient le rôle `files`** (bascule depuis `luciole` actée le 16/12/2026, note ADR-034) ; accepte un dossier en argument |
| Sélecteur | `yaor-switcher` | Alt+Tab (validation au relâchement) et vue d'ensemble |
| Palette de commandes | `yaor-palette` | Ruban verre 560 en haut (maquette `tiling/03`, « ⌘K » → Mod+K, `keys.palette`) : espaces de travail (yaor-ctl) et applications (catalogue), ←→ catégories, ↩ exécuter puis fermeture. Dispositions, sous-commandes et historique masqués faute de mécanique YAOR (règle YAOR) |
| Réglages | `yaor-settings` | Application de réglage du thème et du bureau (mêmes fonctions que `yaor-ctl`) |
| Surfaces superposées | `yaor-overlay` | Bouchon 1×1 + carte (ADR-029), sans tampon plein écran |
| Contrôle | `yaor-ctl` | CLI : espaces, profil, thème |

## 3. Système et installation

| Composant | Binaire | Responsabilité |
|---|---|---|
| Installateur | `yaor-install` | GPT (systemd-repart), écriture de l'image, noyau sur l'ESP, Limine |
| Slots | `yaor-slot` | État A/B, sélection, retour arrière ; piloté par `yaor-slot.service` et `yaor-slot-confirm.service` |
| Terminal | `yaor-terminal` (natif YAOR) | Rôle `terminal` de `[clients]` (défaut depuis le 16/12/2026, ADR-030/034) : VT/UTF-8, JetBrains Mono rasterisée (ab_glyph), scrollback 2 000 lignes + molette, sélection + copie Wayland (Ctrl+Maj+C), écran alternatif (`less`/`man`/`vim`). `kgx` en surcharge possible. `foot`, `yaor-term` et `rio` (retiré le 20/12/2026, ADR-031 décision 12) hors image |
| Fichiers | `yaor-explorer` (natif YAOR) | Explorateur de fichiers graphique : navigation, tri, recherche, aperçu, menu contextuel (ADR-034, maquette `classique/06`) ; rôle `files` de `[clients]`, lancé directement par le panel. `yazi`, `yaor-files` et `luciole` (retiré le 20/12/2026, ADR-031 décision 12) hors image |

## 4. Préparation GPU

| Composant | Crate | Statut |
|---|---|---|
| `yaor-gpu` | bibliothèque | Shaders et passes prêtes, banc de parité ; **non branché** dans le bureau (décision v0.8, [`préparation GL`](../06-testing/05-gl-preparation-v07.md)) |

## 5. Interactions principales

**Changement de thème.** `yaor-ctl theme set` ou Réglages → `yaor-config::edit` écrit
`desktop.toml` → SIGHUP → compositor, panel et dock relisent → le fond flouté est
recalculé une fois → les surfaces se redessinent.

**Notification.** `yaor-notify` encode en YN1 → socket → `yaor-notifyd` → carte
layer-shell + ligne dans `history.log` (sauf si `dnd` et urgence non critique).

**Outil superposé.** Raccourci `[keys]` → le compositor lance le binaire → l'outil crée
bouchon et carte, demande le clavier exclusif si nécessaire → fermeture sur Échap ou clic
hors carte.

**Mise à jour.** `yaor-slot` écrit le slot inactif → vérification → bascule de l'entrée
Limine (noyau et racine ensemble) → confirmation au démarrage suivant, sinon retour
arrière.
