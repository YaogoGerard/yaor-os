#!/bin/sh
# QA v0.7 « Verre » — à lancer DANS l'invité (session desktop démarrée).
# Chaque contrôle imprime PASS/FAIL ; sortie 0 si tout passe.
# Les jetons attendus sont CALCULÉS à l'exécution (règle QA du brief : jamais
# un motif littéral dans l'écho tty).
fail=0
ok()  { echo "PASS $1"; }
ko()  { echo "FAIL $1"; fail=1; }
chk() { if [ "$2" = "$3" ]; then ok "$1"; else ko "$1 (attendu '$3', lu '$2')"; fi; }

for p in glass-braise glass-glacier glass-amethyste glass-emeraude flat; do
  yaor-ctl theme set "$p" 2>/tmp/ctl.err; rc=$?
  chk "set $p : code de sortie" "$rc" "0"
  chk "set $p : nom relu" "$(yaor-ctl theme get name)" "$p"
  want=glass; [ "$p" = flat ] && want=flat
  chk "set $p : style relu" "$(yaor-ctl theme get style)" "$want"
  sleep 2   # laisser le compositor relayer SIGHUP et les clients reconstruire
  j=$(journalctl --no-pager 2>/dev/null | tail -n 400)
  tok="verre : $( [ $want = glass ] && echo actif || echo plat )"
  n=$(echo "$j" | grep -c "yaor-panel.*$tok")
  [ "$n" -ge 1 ] && ok "$p : panel '$tok'" || ko "$p : panel '$tok' absent du journal"
  n=$(echo "$j" | grep -c "yaor-dock.*$tok")
  [ "$n" -ge 1 ] && ok "$p : dock '$tok'" || ko "$p : dock '$tok' absent du journal"
done

# réglage unitaire + bornes + refus
yaor-ctl theme set glass-braise 2>/dev/null
yaor-ctl theme tune glass_blur=999 2>/dev/null
chk "tune borne le flou à 48" "$(yaor-ctl theme get glass_blur)" "48"
chk "tune passe le nom à custom" "$(yaor-ctl theme get name)" "custom"
yaor-ctl theme tune accent=rouge 2>/dev/null; chk "couleur invalide refusée (code 2)" "$?" "2"
yaor-ctl theme set inconnu 2>/dev/null;       chk "préset inconnu refusé (code 2)" "$?" "2"

# retour au plat : doit redonner le rendu v0.6 (sondes pixel historiques valides)
yaor-ctl theme set flat 2>/dev/null
chk "retour au plat" "$(yaor-ctl theme get style)" "flat"

# compositor : le fond flouté est construit une fois par thème
n=$(journalctl --no-pager 2>/dev/null | grep -c "verre : fond flouté")
[ "$n" -ge 1 ] && ok "compositor : fond flouté construit" || ko "compositor : aucun 'verre : fond flouté'"

[ $fail -eq 0 ] && echo "QA-GLASS: TOUT PASSE" || echo "QA-GLASS: ECHECS"
exit $fail
