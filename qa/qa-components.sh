#!/bin/sh
# QA v0.7 — composants du glow-up (notifications, centre de contrôle, lanceur,
# sélecteur) + clients YAOR natifs des rôles [clients] (spotlight, palette,
# terminal, explorateur — ADR-034). A lancer DANS l'invité, session desktop
# démarrée.
# NON VALIDE par l'auteur (aucune ISO/QEMU dans son environnement) : la
# logique, le rendu et les protocoles sont testés en CI hôte (349 tests) ;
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
# (spotlight + palette : clients YAOR natifs des rôles launcher/palette —
# ADR-034 ; même jeton « configuré » que le centre et le sélecteur.)
for tool in "yaor-center" "yaor-switcher --overview" "yaor-spotlight" "yaor-palette"; do
  name=$(echo "$tool" | cut -d' ' -f1)
  $tool 2>/tmp/qa-$name.err &
  pid=$!
  sleep 2
  if kill -0 "$pid" 2>/dev/null; then ok "$name vivant"; else ko "$name s'est arrêté"; fi
  grep -q "configuré" /tmp/qa-$name.err && ok "$name configuré (jeton 'configuré')" || ko "$name jamais configuré : $(tail -2 /tmp/qa-$name.err | tr '\n' ' ')"
  kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null
done

# --- clients xdg-shell natifs (ADR-034) : terminal + explorateur
# démarrent, se configurent ; le terminal attache en plus son shell (pty).
for tool in "yaor-terminal" "yaor-explorer /tmp"; do
  name=$(echo "$tool" | cut -d' ' -f1)
  $tool 2>/tmp/qa-$name.err &
  pid=$!
  sleep 2
  if kill -0 "$pid" 2>/dev/null; then ok "$name vivant"; else ko "$name s'est arrêté"; fi
  grep -q "configure" /tmp/qa-$name.err && ok "$name configuré (jeton 'configure')" || ko "$name jamais configuré : $(tail -2 /tmp/qa-$name.err | tr '\n' ' ')"
  if [ "$name" = "yaor-terminal" ]; then
    grep -q "shell : pid" /tmp/qa-$name.err && ok "terminal : shell attaché (pty)" || ko "terminal : pas de shell : $(tail -2 /tmp/qa-$name.err | tr '\n' ' ')"
  fi
  if [ "$name" = "yaor-explorer" ]; then
    grep -q "app_id=yaor-files" /tmp/qa-$name.err && ok "explorateur : app_id yaor-files" || ko "explorateur : app_id absent"
  fi
  kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null
done

# --- catalogue freedesktop : les apps natives YAOR sont listées
# (ids = app_id mappés par le panel ; ADR-034, note du 16/12/2026).
for entry in yaor-files yaor-terminal yaor-settings; do
  if [ -f "/usr/share/applications/$entry.desktop" ]; then
    ok "catalogue : $entry.desktop présent"
  else
    ko "catalogue : $entry.desktop absent"
  fi
done
# L'Exec de chaque entrée doit résoudre vers un binaire installé.
for bin in yaor-explorer yaor-terminal yaor-settings; do
  command -v "$bin" >/dev/null 2>&1 && ok "binaire : $bin installé" || ko "binaire : $bin absent"
done

# --- instance unique : un second lancement rend la main tout de suite
# (centre + spotlight : les deux gardent une instance via yaor_sys ;
# le lanceur fuzzel tiers n'avait pas de garde testable hors session —
# yaor-spotlight, natif, l'a — ADR-034.)
yaor-center 2>/dev/null & p1=$!
sleep 1
yaor-center 2>/tmp/qa-single.err; r=$?
grep -q "déjà lancé" /tmp/qa-single.err && [ "$r" = 0 ] && ok "instance unique (centre)" || ko "instance unique : rc=$r"
kill "$p1" 2>/dev/null; wait "$p1" 2>/dev/null

yaor-spotlight 2>/dev/null & p2=$!
sleep 1
yaor-spotlight 2>/tmp/qa-single2.err; r=$?
grep -q "déjà lanc" /tmp/qa-single2.err && [ "$r" = 0 ] && ok "instance unique (spotlight)" || ko "instance unique spotlight : rc=$r"
kill "$p2" 2>/dev/null; wait "$p2" 2>/dev/null

# --- contrat D-Bus standard (ADR-032) : le démon parle la spécification
# Freedesktop, pas seulement YN1. busctl est présent dans l'image.
# Le bus de session vit dans le runtime dir de la session graphique
# (compte desktop `yaor`, UID 1000 — ADR-035 décision A) ; XDG_RUNTIME_DIR
# s'il est posé prime, sinon le bus de la session yaor.
if [ -S "${XDG_RUNTIME_DIR:-/run/user/1000}/bus" ] || [ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ]; then
    export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR:-/run/user/1000}/bus}"
    busctl --user call org.freedesktop.Notifications /org/freedesktop/Notifications \
        org.freedesktop.Notifications GetServerInformation >/tmp/qa-dbus-info 2>/dev/null
    if grep -q YAOR /tmp/qa-dbus-info; then
        ok "D-Bus GetServerInformation (YAOR)"
    else
        ko "D-Bus GetServerInformation : $(cat /tmp/qa-dbus-info 2>/dev/null | head -1)"
    fi
    busctl --user call org.freedesktop.Notifications /org/freedesktop/Notifications \
        org.freedesktop.Notifications GetCapabilities >/tmp/qa-dbus-caps 2>/dev/null
    if grep -q '"body"' /tmp/qa-dbus-caps && grep -q '"actions"' /tmp/qa-dbus-caps; then
        ok "D-Bus capabilities body+actions"
    else
        ko "D-Bus capabilities : $(cat /tmp/qa-dbus-caps 2>/dev/null | head -1)"
    fi
    t3="QA$((2468 * 2))b"
    id=$(busctl --user call org.freedesktop.Notifications /org/freedesktop/Notifications \
        org.freedesktop.Notifications Notify 'susssasa{sv}i' \
        "qa-dbus" 0 "" "$t3" "corps D-Bus" 0 0 3000 2>/dev/null | awk '{print $2}')
    if [ -n "$id" ]; then
        ok "D-Bus Notify rend un identifiant ($id)"
        sleep 1
        grep -q "$t3" "$rt/history.log" 2>/dev/null \
            && ok "D-Bus : historique contient le jeton" \
            || ko "D-Bus : historique sans le jeton"
        busctl --user call org.freedesktop.Notifications /org/freedesktop/Notifications \
            org.freedesktop.Notifications CloseNotification u "$id" >/dev/null 2>&1 \
            && ok "D-Bus CloseNotification" || ko "D-Bus CloseNotification"
    else
        ko "D-Bus Notify n'a pas rendu d'identifiant"
    fi
else
    ko "D-Bus : aucun bus de session (GetServerInformation impossible)"
fi

[ $fail -eq 0 ] && echo "QA-COMPONENTS: TOUT PASSE" || echo "QA-COMPONENTS: ECHECS"
exit $fail
