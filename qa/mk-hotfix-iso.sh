#!/bin/sh
# Mécanisme de vérification AVANT reconstruction ISO (demandé le 16/12/2026) :
# construit un second média QEMU contenant les binaires yaor-* buildés sur
# l'hôte (glibc hôte = glibc invité = 2.44). qa-hotswap.sh le monte dans
# l'invité et remplace /usr/bin pour revalider le rendu sans rebuild.
set -e
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$ROOT/build/hotfix.iso}"
DIR="$(mktemp -d)"
found=0
for b in "$ROOT"/components/target/release/yaor-*; do
    case "$b" in *.d) continue ;; esac   # fichiers de dépendances cargo
    [ -f "$b" ] && cp "$b" "$DIR/" && found=1
done
[ "$found" = 1 ] || { echo "aucun binaire yaor-* en release — cargo build --release d'abord" >&2; exit 1; }
echo "contenu :"
ls "$DIR"
xorriso -as mkisofs -o "$OUT" -V YAOR-HOTFIX "$DIR" >/dev/null
rm -rf "$DIR"
echo "hotfix ISO : $OUT"