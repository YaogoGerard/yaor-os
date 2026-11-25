#!/bin/sh
# Lance l'ISO desktop dans QEMU avec ou sans acceleration 3D VirGL.
#   qa/qemu-virgl.sh cpu     rendu logiciel (comme la QA actuelle : -vga virtio)
#   qa/qemu-virgl.sh virgl   GL virtualise (virtio-vga-gl + gtk gl=on)
# NON VALIDE par l'auteur (pas de KVM/ecran dans son environnement) : a
# essayer, puis comparer les screendumps CPU vs VirGL avec probe-visuals.py.
# Le chemin CPU reste la reference (cf. docs/GL-PREPARATION.md).
mode=${1:-cpu}
iso=${ISO:-out/yaor-desktop-x86_64-0.2.0.iso}
common="-enable-kvm -cpu host -smp 4 -m 2048 -device qemu-xhci -device usb-tablet -cdrom $iso -boot d"
case "$mode" in
  cpu)   exec qemu-system-x86_64 $common -vga virtio -display gtk ;;
  virgl) exec qemu-system-x86_64 $common -device virtio-vga-gl -display gtk,gl=on ;;
  *) echo "usage: $0 cpu|virgl" >&2; exit 2 ;;
esac
