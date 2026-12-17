#!/bin/sh
# QA v0.8 « Maquettes 2026 » — à lancer DANS l'invité (session desktop
# démarrée). Vérifie les jetons d'usine, la bascule des trois profils et
# les durées d'animation sur le journal. Les captures d'écran se prennent
# côté hôte au moniteur QEMU (`screendump`) : la liste est imprimée à la
# fin pour la revue visuelle humaine.
# Jetons CALCULÉS à l'exécution (règle QA du brief) ; sortie 0 = tout passe.
fail=0
ok()  { echo "PASS $1"; }
ko()  { echo "FAIL $1"; fail=1; }
chk() { if [ "$2" = "$3" ]; then ok "$1"; else ko "$1 (attendu '$3', lu '$2')"; fi; }
tok() { journalctl --no-pager 2>/dev/null | tail -n 600 | grep -c "$1"; }
has() { n=$(tok "$2"); [ "$n" -ge 1 ] && ok "$1" || ko "$1 (« $2 » absent du journal)"; }

# --- 1. Jetons d'usine sur les maquettes 2026 (ADR-033)
yaor-ctl theme set glass-braise 2>/tmp/qa-visual.err
chk "préset glass-braise relu" "$(yaor-ctl theme get name)" "glass-braise"
chk "accent d'usine #E8862E" "$(yaor-ctl theme get accent)" "#E8862E"
chk "surface panneau #0B0B0F" "$(yaor-ctl theme get panel_bg)" "#0B0B0F"
chk "rayon des coins 14" "$(yaor-ctl theme get corner_radius)" "14"
chk "anim_ms d'usine 250 (spec § 2)" "$(yaor-ctl theme get anim_ms)" "250"
chk "accent clair #FFB259" "$(yaor-ctl theme get accent_light)" "#FFB259"
chk "accent profond #7A3E10" "$(yaor-ctl theme get accent_deep)" "#7A3E10"
sleep 2   # laisser le compositor relayer SIGHUP et les clients redessiner

# --- 2. Trois profils : la barre, le dock et le widget suivent à chaud
# Jetons ré-alignés le 17/12/2026 sur les chaînes réellement émises
# (panel « profil <nom> », launcher « <rôle> arrêté/désactivé/lancé ») et
# sur le design (`07-desktop-modes.md` : Tiling n'a pas de taskbar basse,
# donc pas de jeton « taskbar : affichée (profil tiling) »).
yaor-ctl profile set classic 2>/dev/null; sleep 1

# classic → macos : barre et taskbar basculent, dock + widget démarrent.
yaor-ctl profile set macos 2>/dev/null; sleep 2
has "macos : barre affichée" "barre : affichée (profil macos)"
has "macos : taskbar masquée" "taskbar : masquée (profil macos)"
has "macos : dock lancé" "dock lancé : yaor-dock (profil macos)"
has "macos : dock affiché" "dock affiché"
has "macos : widget lancé" "widget lancé : yaor-widget"
has "macos : widget affiché" "widget affiché"

# macos → tiling : la barre reste affichée, les espaces apparaissent,
# dock et widget s'arrêtent.
yaor-ctl profile set tiling 2>/dev/null; sleep 2
has "tiling : espaces affichés" "espaces : indicateurs affichés (profil tiling)"
has "tiling : dock arrêté" "dock arrêté (profil tiling)"
has "tiling : widget désactivé" "widget désactivé (profil tiling)"

# tiling → classic : la barre se masque, la taskbar revient.
yaor-ctl profile set classic 2>/dev/null; sleep 2
has "classic : barre masquée" "barre : masquée (profil classic)"
has "classic : taskbar affichée" "taskbar : affichée (profil classic)"
has "classic : dock désactivé" "dock désactivé (profil classic)"
has "classic : widget désactivé" "widget désactivé (profil classic)"

# --- 3. Géométrie du dock (planche `cupertino/03`) : 85 / 48 / 10
has "dock : tuile 48, pas 10 (géométrie 85)" "tuile 48 pas 10"
# Widget système (jeton « Widget | 340 de large ») : carte 340 px.
has "widget : carte 340 (jeton Widget)" "rendu carte 340"

# --- 4. Mouvement : anim_ms = 0 coupe les animations
yaor-ctl theme tune anim_ms=0 2>/dev/null; sleep 1
chk "anim_ms = 0 accepté" "$(yaor-ctl theme get anim_ms)" "0"
yaor-ctl theme tune anim_ms=250 2>/dev/null; sleep 1
chk "anim_ms restauré à 250" "$(yaor-ctl theme get anim_ms)" "250"

# --- 5. Captures à prendre côté hôte (revue visuelle humaine)
cat <<'CAP'
CAPTURES (moniteur QEMU, `screendump`) : une par profil —
  classic : barre supérieure pleine, taskbar basse, fenêtres flottantes ;
  tiling  : maître 58 %, gaps 8, barre 36 px (espaces 22 × 22), pas de dock ;
  macos   : barre 26 px translucide, dock centré (hauteur 85, tuiles 48,
            écart 10, survol 64), widget système en haut à droite
            (carte 340 px, jauges CPU / mémoire / disque),
            volet du menu ouvert (glissement + fondu, 160 ms).
Comparer aux PNG de maquettes/ui-ux/screens/ (les exports font foi) et
consigner les écarts dans docs/06-testing/03-test-report.md.
CAP

[ $fail -eq 0 ] && echo "QA-VISUAL: TOUT PASSE" || echo "QA-VISUAL: ECHECS"
exit $fail
