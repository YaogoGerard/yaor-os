#!/usr/bin/env bash
# build-stop.sh — arrête proprement une construction en cours.
#
# Une construction (build.sh → 04_chroot_build.sh) tourne dans son propre
# groupe de processus : on signale le groupe entier (sudo, chroot, gcc…)
# plutôt que le seul script, sinon les enfants continuent en orphelins.
# Les marqueurs déjà posés restent valides : relancer « ./scripts/build.sh »
# reprend à la première phase non marquée.
set -u

pattern='[s]cripts/build\.sh'
pid="$(pgrep -f "$pattern" | head -1 || true)"
if [ -z "$pid" ]; then
    echo "aucune construction en cours"
    exit 0
fi

pgid="$(ps -o pgid= -p "$pid" | tr -d ' ')"
echo "arrêt du groupe de processus $pgid (build.sh pid $pid)"
kill -TERM -- "-$pgid" 2>/dev/null || true

for _ in $(seq 1 20); do
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.5
done
if kill -0 "$pid" 2>/dev/null; then
    echo "TERM insuffisant, envoi de KILL"
    kill -KILL -- "-$pgid" 2>/dev/null || true
fi
echo "construction arrêtée"
