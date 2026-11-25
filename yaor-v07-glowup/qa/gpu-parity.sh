#!/bin/sh
# QA GPU : banc de parité CPU <-> GPU (yaor-gpu). A lancer sur l'hote de dev.
# Sortie : 0 = PASS ou SKIP explicite (pas d'EGL), 1 = ECHEC de parité.
# Jamais de faux vert : SKIP est imprime tel quel et signale a l'appelant.
cd "$(dirname "$0")/../components" || exit 2
out=$(LIBGL_ALWAYS_SOFTWARE=${LIBGL_ALWAYS_SOFTWARE:-1} cargo test --offline -p yaor-gpu --test parity -- --nocapture 2>&1)
echo "$out" | grep "GPU-PARITY"
if echo "$out" | grep -q "GPU-PARITY: PASS"; then echo "QA-GPU: PASS"; exit 0; fi
if echo "$out" | grep -q "GPU-PARITY: SKIP"; then echo "QA-GPU: SKIP (aucun EGL utilisable : GL NON verifie)"; exit 0; fi
echo "$out" | tail -25
echo "QA-GPU: ECHEC"; exit 1
