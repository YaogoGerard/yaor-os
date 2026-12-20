#!/bin/sh
# E2E YAOR — boot l'ISO desktop AVEC console série + moniteur QEMU (pour
# piloter automatiquement l'invité), lance la suite de tests des workflows
# utilisateur (qa/e2e-suite.py), puis LAISSE LA VM OUVERTE (fenêtre gtk) pour
# la revue visuelle.
#
#   qa/qa-e2e.sh [outdir]     # outdir par défaut : build/e2e
#
# Prérequis : out/yaor-desktop-x86_64-0.2.0.iso reconstruite après les
# changements (la suite teste le rendu TEL QUE BOOTÉ — pas de hot-swap).
# La VM détachée (setsid) survit à la fin du script : la fenêtre gtk reste
# pour la revue ; on la ferme avec « kill $(cat /tmp/opencode/qemu-e2e.pid) ».
set -u
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ISO="${ISO:-$ROOT/out/yaor-desktop-x86_64-0.2.0.iso}"
SER=/tmp/opencode/e2e-ser
MON=/tmp/opencode/e2e-mon
PIDF=/tmp/opencode/qemu-e2e.pid
QLOG=/tmp/opencode/qemu-e2e.log
OUTDIR="${1:-$ROOT/build/e2e}"

rm -f "$SER" "$MON" "$PIDF" "$QLOG"
mkdir -p "$OUTDIR"

[ -f "$ISO" ] || { echo "qa-e2e : ISO absente : $ISO" >&2; exit 2; }

echo "qa-e2e : boot $ISO (série $SER, moniteur $MON, sortie $OUTDIR)"
# setsid : la VM détachée survit à la fin du script (revue visuelle).
setsid qemu-system-x86_64 -enable-kvm -cpu host -smp 4 -m 2048 \
  -device qemu-xhci -device usb-tablet \
  -drive file="$ISO",media=cdrom -boot d \
  -display gtk -vga virtio \
  -serial unix:"$SER",server,nowait -monitor unix:"$MON",server,nowait \
  -net none -pidfile "$PIDF" </dev/null >"$QLOG" 2>&1 &

# Attente que la série soit exposée (QEMU crée les sockets au démarrage).
i=0
while [ ! -S "$SER" ] && [ "$i" -lt 40 ]; do sleep 0.5; i=$((i + 1)); done
if [ ! -S "$SER" ]; then echo "qa-e2e : socket série jamais apparu" >&2; exit 3; fi

echo "qa-e2e : suite E2E (le boot de l'invité prend ~15-20 s)…"
python3 "$ROOT/qa/e2e-suite.py" "$SER" "$MON" "$OUTDIR" >"$OUTDIR/suite.log" 2>&1
RC=$?
cat "$OUTDIR/suite.log"
echo ""
echo "qa-e2e : suite terminée (code $RC). Captures + suite.log dans $OUTDIR."
VPID="$(cat "$PIDF" 2>/dev/null || echo '?')"
echo "qa-e2e : VM OUVERTE (pid $VPID) pour la revue visuelle — fermer : kill $VPID"
exit "$RC"
