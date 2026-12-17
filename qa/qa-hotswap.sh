#!/bin/sh
# Mécanisme de pré-revalidation (16/12/2026) : boote l'ISO desktop avec une
# fenêtre GTK visible ET le média YAOR-HOTFIX (binaires de l'hôte), puis
# échange à chaud dans l'invité via la série (qa/hotswap-swap.py). La VM
# reste ouverte : la revue visuelle des trois profils se fait en direct.
# Prérequis : qa/mk-hotfix-iso.sh (build release hôte, glibc 2.44 = invité).
set -e
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DESKTOP="${DESKTOP:-$ROOT/out/yaor-desktop-x86_64-0.2.0.iso}"
HOTFIX="${HOTFIX:-$ROOT/build/hotfix.iso}"
SER=/tmp/opencode/hot-ser
MON=/tmp/opencode/hot-mon
rm -f "$SER" "$MON"
qemu-system-x86_64 -enable-kvm -cpu host -smp 4 -m 2048 \
  -device qemu-xhci -device usb-tablet \
  -drive file="$DESKTOP",media=cdrom -drive file="$HOTFIX",media=cdrom -boot d \
  -display gtk -vga virtio \
  -serial unix:"$SER",server,nowait -monitor unix:"$MON",server,nowait \
  -net none -pidfile /tmp/opencode/qemu-hot.pid &
sleep 2
python3 "$ROOT/qa/hotswap-swap.py" "$SER" "$MON" /tmp/opencode/hotswap.ppm