#!/bin/sh
# QA v0.7 — composants du glow-up (notifications, centre de contrôle, lanceur,
# sélecteur). A lancer DANS l'invité, session desktop démarrée.
# NON VALIDE par l'auteur (aucune ISO/QEMU dans son environnement) : la
# logique, le rendu et les protocoles sont testés en CI hôte (221 tests) ;
# ce script vérifie l'INTÉGRATION dans une vraie session.
# Jetons calculés à l'exécution (règle QA du brief) ; sortie 0 = tout passe.
fail=0
ok() { echo "PASS $1"; }
ko() { echo "FAIL $1"; fail=1; }
rt="${XDG_RUNTIME_DIR:-/tmp}/yaor"
running() { for p in /proc/[0-9]*; do [ "$(cat "$p/comm" 2>/dev/null)" = "$1" ] && return 0; done; return 1; }

# --- démon de notifications lancé avec le bureau
running yaor-notifyd && ok "yaor-notifyd tourne" || ko "yaor-notifyd absent"
[ -S "$rt/notify.sock" ] && ok "socket notify.sock" || ko "socket notify.sock absent"

# --- aller-retour : le jeton CALCULÉ doit arriver dans l'historique
t="QA$((1234 * 7))x"
yaor-notify -a yaor-files -t 1500 "$t" "corps de test" ; rc=$?
[ "$rc" = 0 ] && ok "yaor-notify code 0" || ko "yaor-notify code $rc"
sleep 1
grep -q "$t" "$rt/history.log" 2>/dev/null && ok "historique contient le jeton" || ko "historique sans le jeton"

# --- ne pas déranger : la carte est filtrée, l'historique la garde
mkdir -p "$rt"; : > "$rt/dnd"
t2="QA$((4321 * 3))d"
yaor-notify "$t2" "silencieuse"; sleep 1
grep -q "$t2" "$rt/history.log" 2>/dev/null && ok "DND : historique garde la notification" || ko "DND : historique sans le jeton"
rm -f "$rt/dnd"

# --- codes de sortie du CLI
yaor-notify >/dev/null 2>&1; [ "$?" = 2 ] && ok "CLI sans titre : code 2" || ko "CLI sans titre"

# --- outils superposés : se configurent, restent vivants, se ferment
for tool in "yaor-center" "yaor-switcher --overview"; do
  name=$(echo "$tool" | cut -d' ' -f1)
  $tool 2>/tmp/qa-$name.err &
  pid=$!
  sleep 2
  if kill -0 "$pid" 2>/dev/null; then ok "$name vivant"; else ko "$name s'est arrêté"; fi
  grep -q "configuré" /tmp/qa-$name.err && ok "$name configuré (jeton 'configuré')" || ko "$name jamais configuré : $(tail -2 /tmp/qa-$name.err | tr '\n' ' ')"
  kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null
done

# --- instance unique : un second lancement rend la main tout de suite
# (le lanceur est désormais un client tiers — fuzzel — qui exige une
# session Wayland ; le banc hors session ne peut pas l'exercer.)
yaor-center 2>/dev/null & p1=$!
sleep 1
yaor-center 2>/tmp/qa-single.err; r=$?
grep -q "déjà lancé" /tmp/qa-single.err && [ "$r" = 0 ] && ok "instance unique (centre)" || ko "instance unique : rc=$r"
kill "$p1" 2>/dev/null; wait "$p1" 2>/dev/null

[ $fail -eq 0 ] && echo "QA-COMPONENTS: TOUT PASSE" || echo "QA-COMPONENTS: ECHECS"
exit $fail
