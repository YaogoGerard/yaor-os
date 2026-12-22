#!/usr/bin/env bash
# 04_chroot_build.sh — entre dans le chroot et bâtit le système de base.
#
# C'est la seule étape du pipeline qui exige root : elle crée l'arborescence
# FHS de la cible, y monte /dev, /proc, /sys et /run, puis exécute toutes les
# compilations DANS le chroot, en compilation native (les sources sont
# accessibles via des montages --bind, voir ci-dessous).
#
# Le script reste piloté depuis l'hôte : la logique des phases, les marqueurs
# d'idempotence et les journaux restent sur l'hôte ; seules les commandes de
# build (configure/make/meson) sont déléguées au chroot via chroot_run().
#
# Périmètre (jalon 0.1, « minimal bootable ») :
#   - bison + zlib + python3 construits AVANT glibc : glibc 2.44 exige bison
#     (intl/plural.c) et python (locale/C-translit.h) au configure comme au
#     build, tous deux absents de la toolchain temporaire de l'étape 03 ;
#     zlib précède python3 pour que celui-ci construise son module _zlib,
#     exigé par meson (import gzip) ;
#   - toolchain finale autoporteuse : glibc (final) puis gcc (final) ;
#   - outils de build exigés par systemd : perl, python3, ninja, meson, pkgconf ;
#   - bibliothèques requises : zlib, libcap, libxcrypt, util-linux, kmod, pcre2 ;
#   - libelf (Elfutils) pour objtool, flex pour le kconfig du noyau et zstd
#     pour la compression de l'image du noyau (CONFIG_KERNEL_ZSTD) ;
#   - systemd (PID 1) puis le noyau Linux ;
#   - composants Rust (uutils coreutils et findutils) compilés EN DERNIER, dans
#     le chroot, avec la toolchain Rust de l'hôte montée en lecture seule
#     (ADR-019) : elle n'est jamais embarquée dans l'image.
#
# Périmètre v0.2 (« userland fonctionnel », phase 1 — ADR-013/014/015) :
#   - sessions : expat et linux-pam, D-Bus (expat + libsystemd), shadow (comptes)
#     et sudo-rs (élévation) ; util-linux fournit login/agetty et systemd est
#     bâti avec PAM et logind (plus de session root « nue ») ;
#   - mode installé : openssl et curl (bâtis avant systemd) puis systemd avec
#     « importd », « sysupdate » et « repart » activés, ce qui fournit
#     systemd-repart et systemd-sysupdate pour le schéma A/B (ADR-015) ;
#   - la phase « configure-system » (en fin de liste) copie l'arborescence
#     config/rootfs et active les services, une fois tous les paquets installés.
#
# Usage :
#   sudo ./scripts/04_chroot_build.sh                 # enchaîne toutes les phases
#   sudo ./scripts/04_chroot_build.sh setup systemd   # relance des phases choisies
#   sudo ./scripts/04_chroot_build.sh teardown        # démonte la cible
#   JOBS=6 sudo ./scripts/04_chroot_build.sh
#
# Les montages restent en place entre deux exécutions (et après un reboot, il
# suffit de relancer « setup » pour les rétablir). Chaque phase réussie est
# marquée dans build/stamps/ch7.* : relancer le script ne refait que ce qui
# manque.

set -euo pipefail
STEP=04_chroot_build
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib/common.sh"

# --- Env --------------------------------------------------------------------
LFS="$BUILD_DIR/rootfs"          # racine cible (vue comme « / » dans le chroot)
WORK="${WORK:-$BUILD_DIR/work}"  # sources extraites (hôte) → /build/work (chroot)
JOBS="${JOBS:-4}"
LFS_TGT="${LFS_TGT:-$(uname -m)-lfs-linux-gnu}"
BUILD_LOG="$LOG_DIR/${STEP}.build.log"

export LFS WORK JOBS LFS_TGT LC_ALL=POSIX

[[ "$(id -u)" -eq 0 ]] || die "cette étape exige root (montages + chroot) ; relance avec sudo"
need_cmd chroot mountpoint mount umount

# Ordre d'exécution. Les noms contenant un tiret deviennent des fonctions
# phase_* à tirets convertis en soulignés (util-linux → phase_util_linux).
ALL_PHASES=(
    setup
    # glibc 2.44 exige bison et python3 (voir l'en-tête). zlib précède python3 :
    # meson (import gzip) exige le module _zlib du python d'amorçage.
    bison zlib python
    glibc locale
    gcc
    perl
    ninja meson pkgconf cmake
    libcap libxcrypt
    # Mode installé (ADR-015) : openssl puis curl sont bâtis AVANT systemd, qui
    # les exige pour ses fonctions « sysupdate » et « repart ». systemd-importd
    # (dont dépend systemd-sysupdate) réclame libcurl, openssl, zlib et liblzma ;
    # systemd-sysupdate réclame en outre libfdisk. openssl n'exige que perl (déjà
    # bâti) et zlib ; curl n'exige qu'openssl et zlib.
    openssl
    curl
    # Sessions (ADR-014) : expat (analyse XML de D-Bus) et linux-pam doivent
    # précéder util-linux (dont « login » s'appuie sur PAM) et systemd, bâti
    # -Dpam=enabled (la fonctionnalité « pam » est coupée par
    # -Dauto_features=disabled).
    expat linux-pam
    util-linux
    kmod pcre2
    bc gperf
    # systemd 262 exige jinja2 (rendu des .pc et de divers en-têtes, dont
    # libudev.pc) ; markupsafe est sa dépendance d'import.
    markupsafe jinja2
    systemd
    # Suite des sessions (ADR-014) : D-Bus (sur expat, lié à libsystemd),
    # shadow (comptes et /etc/shadow) et sudo-rs (élévation, lié à libpam).
    dbus shadow sudo-rs
    # Réseau (ADR-013 → J4, ADR-036) : libnl (netlink — requis par
    # NetworkManager et wpa_supplicant), autoconf/automake/libtool (outils de
    # build — libndp, archive GitHub sans `configure` généré, exige autoreconf),
    # libndp (Neighbor Discovery — dépendance dure de NM), wpa_supplicant
    # (backend Wi-Fi de NM, D2), wireguard-tools (wg/wg-quick, D5) — après
    # openssl/readline/dbus/perl. iwd est RETIRÉ : NetworkManager devient le
    # gestionnaire réseau unique (remplace networkd + iwd ; un seul démon,
    # REQ-SW-024 — ADR-036 D1). linux-firmware fournit les microprogrammes des
    # pilotes du noyau.
    readline libnl autoconf automake libtool libndp wpa_supplicant wireguard-tools linux-firmware
    # Lot stockage (1/3) : socle GLib et moteurs requis par polkit, libblockdev
    # et udisks. gettext fournit les outils (msgfmt) qu'ils exigent.
    gettext libffi glib libgudev duktape
    # GTK4's pinned librsvg fallback requires libxml2; build it from source
    # so the graphical stack remains reproducible and offline.
    libxml2
    libelf
    # Le kconfig du noyau régénère lexer.lex.c (et parser.tab.c) depuis
    # lexer.l/parser.y : flex est donc requis. L'archive flex fournit ses
    # sources déjà analysées (src/scan.c, src/parse.c), il s'amorce seul.
    flex
    # CONFIG_KERNEL_ZSTD fait compresser l'image du noyau par l'outil « zstd » :
    # il doit être présent dans le chroot au moment de la phase kernel.
    zstd
    # Lot stockage (2/3) : outils de systèmes de fichiers (btrfs-progs exige
    # libzstd, donc après zstd).
    e2fsprogs btrfs-progs dosfstools exfatprogs
    # Lot stockage (3/3) : autorisation des actions privilégiées (polkit), puis
    # les bibliothèques de bloc et le démon de montage.
    polkit
    # Lot stockage (3/3, suite) : bibliothèques de bloc et dépendances (openssl
    # et curl ont été bâtis plus tôt, avant systemd).
    json-c popt keyutils
    lvm2
    libcryptsetup
    libnvme
    libatasmart
    # Libbytesize exigera gmp.h/mpfr.h (fournisseurs groupés « toolchain »
    # déjà dans le lot, ici bâtis en natif pour le chroot).
    gmp mpfr
    # Lot stockage (3/3, fin) : socle de stockage d'udisks2, puis le démon de
    # montage automatique lui-même (ADR-015).
    libbytesize
    libblockdev
    udisks
    # Réseau J4 (ADR-036) : NetworkManager (gestionnaire réseau unique, D1) et
    # bluez (Bluetooth, D6) — après glib/polkit/json-c/libudev (leurs dépendances,
    # bâties plus haut), avant la pile graphique. iwd/networkd sont retirés
    # (configure-system désactive leurs unités ; ADR-036 D1).
    NetworkManager bluez
    # Pile graphique v0.3 (ADR-024) : génération Python (mako) et lua (scripts
    # WirePlumber), audio (alsa-lib avant pipewire), entrée (mtdev + libevdev
    # avant libinput), puis DRM/Wayland avant mesa ; wireplumber clôt l'audio.
    # Tout est C : avant kernel/configure-system et les composants Rust.
    mako packaging pyyaml lua
    alsa-lib mtdev libevdev
    libdrm wayland wayland-protocols
    mesa
    libinput
    libsndfile pipewire wireplumber
    # Session graphique de validation (Smithay/anvil) : hwdata (pnp.ids, la
    # table EDID requise au build), libdisplay-info (requis par
    # smithay-drm-extras), pixman et libxkbcommon (liens du renderer / clavier),
    # xkeyboard-config (données règles evdev), seatd (libseat), puis anvil
    # bâti après tout le graphique (drm/gbm/egl/libinput).
    hwdata displayinfo pixman libxkbcommon xkeyboard-config seatd smithay
    # Pile GTK4 (ADR-030) : requise par les clients de bureau open source
    # (barres, notifications, lanceurs) et les applications tierces. Après
    # wayland/libxkbcommon/pixman ; le backend X11 de GTK reste coupé.
    freetype libpng libjpeg libtiff fontconfig harfbuzz fribidi cairo pango gdk_pixbuf \
    libcroco \
    graphene libepoxy gtk gtk4-layer-shell \
    fonts mako-notify scdoc fuzzel pulseaudio ashell
    # Chaîne X pour XWayland (v0.4 étape 4) : le serveur autonome exige
    # pkg-config('x11') — tout l'arbre Xlib/XCB — plus libxcvt, libxkbfile
    # et libxfont2 ; xkbcomp est l'outil runtime XKB. Après xkeyboard-config
    # (données) et avant smithay (dont le compositor hébergera Xwayland :
    # smithay/xwayland via x11rb — vendu).
    xorgproto xtrans libpthread-stubs xcb-proto libxau libxcb libx11 \
    libxkbfile libfontenc libxfont2 libxcvt libxshmfence xkbcomp xwayland
    # Clients de validation graphique (après leur socle : waytest exige
    # wayland-scanner, xwtest la libX11 de la chaîne X — phases ci-dessus).
    waytest xwtest
    kernel
    # Phase de configuration système : copie config/rootfs et active les
    # services. Elle précède les composants Rust pour s'appuyer sur les outils
    # de base encore en place.
    configure-system
    # Composants Rust, en dernier : ils écrasent leurs homologues GNU dans
    # /usr/bin, une fois que plus aucune phase C n'en dépend (ADR-017). La
    # toolchain de l'hôte sert seule à les compiler (ADR-019).
    rust-findutils
    rust-coreutils
    # Icônes SVG → PNG : le bureau ne décode que du PNG (ADR-018). Après
    # l'installation de tous les paquets qui posent des icônes, avant les
    # composants qui les affichent.
    icon-cache
    # Composants internes YAOR (yaor-install, yaor-slot), en tout dernier :
    # sources du dépôt (components/), bâties par la toolchain de l'hôte
    # (ADR-002, ADR-019), sans dépendance externe (ADR-018).
    yaor-components
)

# --- Outillage --------------------------------------------------------------
run() {
    set -o pipefail
    "$@" 2>&1 | tee -a "$BUILD_LOG"
    local rc=$?
    ((rc == 0)) || die "commande en échec (rc=$rc) : $*"
}

# Environnement minimal et reproductible à l'intérieur du chroot.
chroot_env=(
    HOME=/root
    TERM=xterm-256color
    PATH=/usr/bin:/usr/sbin
    MAKEFLAGS="-j$JOBS"
    LC_ALL=POSIX
)

# chroot_run <snippet shell> : exécute un bout de shell dans le chroot, en
# environnement propre, et abandonne à la première erreur.
chroot_run() {
    chroot "$LFS" /usr/bin/env -i "${chroot_env[@]}" /usr/bin/bash -e -c "$1"
}

# --- Toolchain Rust de l'hôte (ADR-019) -------------------------------------
# Point de montage, dans le chroot, du « sysroot » de rustc.
RUST_BIND="$LFS/opt/host-rust/toolchain"

# host_rust_dir : dossier de la toolchain Rust de l'hôte, c'est-à-dire le
# « sysroot » de rustc. La toolchain est un OUTIL DE BUILD (ADR-019) : on
# cherche celle de l'utilisateur qui a lancé sudo (rustup ou path hérité). Une
# installation de distribution (sysroot = /usr) est refusée : son bin/ contient
# des outils de l'hôte (cc…) qui masqueraient ceux du chroot.
host_rust_dir() {
    local user home cand root rr=""
    user="${SUDO_USER:-$(id -un)}"
    home="$(getent passwd "$user" 2>/dev/null | cut -d: -f6)"
    [[ -n "$home" ]] || home="${HOME:-/root}"

    # 1. Le rustup-proxy du compte qui a lancé la compilation. Sous sudo, HOME
    #    est redirigé vers /root : sans RUSTUP_HOME explicite, rustup cherche
    #    /root/.rustup (sans défaut configuré) et échoue. On pointe donc sur
    #    le dossier rustup du compte d'origine ; si le proxy échoue malgré tout,
    #    « rr » reste vide et la recherche continue.
    if [[ -x "$home/.cargo/bin/rustc" ]]; then
        rr="$(RUSTUP_HOME="${RUSTUP_HOME:-$home/.rustup}" CARGO_HOME="${CARGO_HOME:-$home/.cargo}" \
            "$home/.cargo/bin/rustc" --print sysroot 2>/dev/null || true)"
        [[ -n "$rr" && -x "$rr/bin/rustc" ]] || rr=""
    fi
    # 2. Recherche directe dans les rustup HOME plausibles : on retient la
    #    version la plus récente (pas la première par ordre alphabétique,
    #    sinon une ancienne toolchain installée masque « stable »).
    if [[ -z "$rr" ]]; then
        local best_ver="" ver
        for root in "${RUSTUP_HOME:-$home/.rustup}" "$home/.rustup" /root/.rustup; do
            if [[ -d "$root/toolchains" ]]; then
                for cand in "$root"/toolchains/*; do
                    [[ -x "$cand/bin/rustc" ]] || continue
                    ver="$("$cand/bin/rustc" --version 2>/dev/null | awk '{print $2}' || true)"
                    [[ -n "$ver" ]] || continue
                    if [[ -z "$best_ver" ]] || printf '%s\n%s\n' "$best_ver" "$ver" | sort -V -C; then
                        best_ver="$ver"
                        rr="$cand"
                    fi
                done
                [[ -n "$rr" ]] && break
            fi
        done
    fi

    [[ -n "$rr" && -x "$rr/bin/rustc" ]] || return 1
    rr="$(readlink -f "$rr")"
    case "$rr" in
        /|/usr|/usr/local) return 1 ;;   # installation de distribution
    esac
    printf '%s\n' "$rr"
}

# ensure_host_rust : monte (une seule fois) la toolchain de l'hôte, en lecture
# seule, dans le chroot. Idempotent : peut être rappelé par une phase Rust même
# si « setup » a déjà été exécuté.
ensure_host_rust() {
    local src
    src="$(host_rust_dir)" \
        || die "toolchain Rust introuvable : installe rustc/cargo via rustup (ADR-019)"
    mkdir -pv "$RUST_BIND"
    if mountpoint -q "$RUST_BIND"; then
        local mounted_ver src_ver
        mounted_ver="$("$RUST_BIND/bin/rustc" --version 2>/dev/null | awk '{print $2}' || true)"
        src_ver="$("$src/bin/rustc" --version 2>/dev/null | awk '{print $2}' || true)"
        if [[ -n "$src_ver" && "$mounted_ver" != "$src_ver" ]]; then
            log "toolchain Rust montée ($mounted_ver) != attendue ($src_ver) : remontage"
            umount "$RUST_BIND"
        fi
    fi
    if ! mountpoint -q "$RUST_BIND"; then
        mount -v --bind "$src" "$RUST_BIND"
        mount -o remount,ro,bind "$RUST_BIND" 2>/dev/null \
            || log "remontage lecture seule impossible : $RUST_BIND"
    fi
}

# chroot_rust <snippet shell> : exécute du Rust dans le chroot avec la toolchain
# de l'hôte et un CARGO_HOME dédié, en mode hors-ligne (ADR-018/019). Le
# CARGO_HOME et les « target/ » vivent sous /build/work : jamais dans le dépôt.
chroot_rust() {
    local cargo_home="${2:-/build/work/.cargo-home}"
    chroot "$LFS" /usr/bin/env -i \
        HOME=/root \
        TERM=xterm-256color \
        PATH="/opt/host-rust/toolchain/bin:/usr/bin:/usr/sbin" \
        LC_ALL=POSIX \
        CARGO_HOME="$cargo_home" \
        CARGO_NET_OFFLINE=true \
        CARGO_BUILD_JOBS="$JOBS" \
        /usr/bin/bash -e -c "$1"
}

require_archive() {
    local a
    a="$(source_archive "$1")"
    [[ -f "$a" ]] || die "archive manquante : $a (lancer scripts/01_download.sh)"
}

# ci_work <nom> : chemin du dossier source tel que vu DANS le chroot.
ci_work() {
    local d
    d="$(src_dir "$1")"
    printf '/build/work/%s\n' "$(basename "$d")"
}

# install_pure_python <nom> <sous-dossier> : installe un paquet Python « pur »
# (sans partie compilée) en copiant son paquet depuis l'arbre extrait vers le
# site-packages de la cible. On évite ainsi d'introduire pip et un backend
# PEP 517 dans le système minimal : ces paquets ne servent que d'outils de build.
install_pure_python() {
    local name="$1" pkgdir="$2" d sp
    require_archive "$name"
    d="$(ci_work "$name")"
    sp="$(chroot_run "python3 -c 'import sysconfig; print(sysconfig.get_paths()[\"purelib\"])'")"
    run chroot_run "install -d '$sp' && cp -a '$d/$pkgdir' '$sp/'"
}

mount_if() {
    local mp="$1"; shift
    if mountpoint -q "$mp"; then
        log "déjà monté : $mp"
    else
        mount -v "$@" "$mp"
    fi
}

# ensure_chroot_mounts : (re)monte l'environnement d'exécution du chroot.
# Idempotent (mount_if vérifie le point de montage). Extrait de phase_setup
# pour être rappelé au début de chaque exécution : lors d'une construction
# incrémentale où setup est déjà marquée, les montages de la session
# précédente sont absents et toutes les phases chroot échoueraient sinon.
ensure_chroot_mounts() {
    # Points de montage recréés s'ils manquent : lors d'une reconstruction
    # complète (arbre élagué, setup pas encore rejouée), le mkdir de
    # phase_setup n'est pas passé — monter sur un chemin absent échoue.
    mkdir -p "$LFS/dev" "$LFS/dev/pts" "$LFS/proc" "$LFS/sys" "$LFS/run" \
             "$LFS/sources" "$LFS/build/work" "$LFS/build/config" "$LFS/build/components"
    mount_if "$LFS/dev"           --bind /dev
    mount_if "$LFS/dev/pts"       --bind /dev/pts
    mount_if "$LFS/proc"          -t proc  proc
    mount_if "$LFS/sys"           -t sysfs sysfs
    mount_if "$LFS/run"           -t tmpfs tmpfs
    mount_if "$LFS/sources"       --bind "$SOURCES_DIR"
    mount_if "$LFS/build/work"    --bind "$WORK"
    mount_if "$LFS/build/config"  --bind "$CONFIG_DIR"
    # Composants internes (Rust) : sources du dépôt, montées pour compilation.
    mount_if "$LFS/build/components" --bind "$COMPONENTS_DIR"
    # Toolchain Rust de l'hôte, montée en lecture seule (ADR-019).
    ensure_host_rust
    # libclang de l'hôte pour bindgen (libspa-sys tiré par ashell/pipewire-rs) :
    # c'est un OUTIL DE BUILD, jamais livré dans l'image — même politique que la
    # toolchain Rust (ADR-019). clang-sys en mode « runtime » (défaut de bindgen)
    # charge libclang dynamiquement via LIBCLANG_PATH. On calcule la fermeture
    # TRANSITIVE des DT_NEEDED de libclang côté hôte (libLLVM, libedit, libxml2
    # — le chroot n'a que le soname libxml2.so.2 —, ICU, …) et on ne monte que
    # ce qui est ABSENT du chroot, chaque fichier sous son nom de SONAME,
    # requis par le chargeur ; /opt/host-clang est aussi passé via
    # LD_LIBRARY_PATH pour la résolution au chargement.
    mkdir -pv "$LFS/opt/host-clang"
    declare -A clang_seen=()
    clang_mount=()
    clang_queue=(/usr/lib/libclang.so)
    while ((${#clang_queue[@]} > 0)); do
        src="${clang_queue[0]}"
        clang_queue=("${clang_queue[@]:1}")
        real="$(readlink -f "$src")"
        [[ -n "$real" && -e "$real" ]] || die "outil hôte introuvable : $src (fermeture libclang)"
        name="$(basename "$src")"
        [[ -n "${clang_seen[$name]:-}" ]] && continue
        clang_seen[$name]=1
        if [[ ! -e "$LFS/usr/lib/$name" ]]; then
            clang_mount+=("$name|$real")
        fi
        while read -r dep; do
            [[ -e "/usr/lib/$dep" ]] || continue
            if [[ ! -e "$LFS/usr/lib/$dep" ]]; then
                clang_queue+=("/usr/lib/$dep")
            fi
        done < <(readelf -d "$real" 2>/dev/null | grep NEEDED | grep -oE '\[[^]]+\]' | tr -d '[]')
    done
    for entry in "${clang_mount[@]}"; do
        name="${entry%%|*}"
        real="${entry#*|}"
        [[ -e "$LFS/opt/host-clang/$name" ]] || : > "$LFS/opt/host-clang/$name"
        mount_if "$LFS/opt/host-clang/$name" --bind "$real"
    done
    # En-têtes builtin de clang (stdbool.h, stdarg.h, intrinsics…) : ils vivent
    # dans le dossier resource du compilateur hôte, pas à côté du .so monté ;
    # bindgen les reçoit via BINDGEN_EXTRA_CLANG_ARGS (phase_ashell).
    clang_resource="$(dirname "$(find /usr/lib/clang -maxdepth 3 -name stdbool.h 2>/dev/null | head -1)")"
    [[ -d "$clang_resource" ]] || die "en-têtes builtin clang introuvables sous /usr/lib/clang"
    [[ -e "$LFS/opt/host-clang/clang-include" ]] || mkdir -pv "$LFS/opt/host-clang/clang-include"
    mount_if "$LFS/opt/host-clang/clang-include" --bind "$clang_resource"
    log "fermeture hôte de libclang : $((${#clang_seen[@]})) bibliothèques vues, ${#clang_mount[@]} montées + en-têtes builtin"
}

# --- Phase : préparation du chroot -----------------------------------------
phase_setup() {
    section "Arborescence FHS de la cible"
    mkdir -pv "$LFS"/{etc,usr/{bin,lib,sbin,include},var/{log,tmp,lib,spool},run/lock,srv,opt,root,home,mnt,proc,sys,dev/{pts,shm},tmp,boot,sources,build/{work,config,components}}

    local l name tgt
    for l in bin:usr/bin sbin:usr/sbin lib:usr/lib lib64:usr/lib; do
        name="${l%%:*}"; tgt="${l#*:}"
        if [[ ! -e "$LFS/$name" && ! -L "$LFS/$name" ]]; then
            ln -sv "$tgt" "$LFS/$name"
        fi
    done
    # /var/run -> /run et /var/lock -> /run/lock (chemins transitoires).
    [[ -L "$LFS/var/run"  ]] || { rm -rf "$LFS/var/run";  ln -sv /run       "$LFS/var/run";  }
    [[ -L "$LFS/var/lock" ]] || { rm -rf "$LFS/var/lock"; ln -sv /run/lock  "$LFS/var/lock"; }
    # /etc/mtab -> /proc/self/mounts (mtab n'est plus un fichier réel).
    [[ -e "$LFS/etc/mtab" || -L "$LFS/etc/mtab" ]] || ln -sv /proc/self/mounts "$LFS/etc/mtab"
    # Compilateur C/C++ générique exigé par de nombreux configure/meson.
    ln -sf gcc "$LFS/usr/bin/cc"
    [[ -e "$LFS/usr/bin/g++" ]] && ln -sf g++ "$LFS/usr/bin/c++" || true

    section "Fichiers /etc minimaux"
    cat > "$LFS/etc/passwd" <<'EOF'
root:x:0:0:root:/root:/bin/bash
bin:x:1:1:bin:/dev/null:/usr/bin/false
daemon:x:6:6:daemon:/dev/null:/usr/bin/false
messagebus:x:18:18:D-Bus Message Daemon User:/run/dbus:/usr/bin/false
systemd-journal-gateway:x:73:73:systemd Journal Gateway:/:/usr/bin/false
systemd-journal-remote:x:74:74:systemd Journal Remote:/:/usr/bin/false
systemd-journal-upload:x:75:75:systemd Journal Upload:/:/usr/bin/false
systemd-timesync:x:76:76:systemd Time Synchronization:/:/usr/bin/false
systemd-network:x:77:77:systemd Network Management:/:/usr/bin/false
systemd-resolve:x:78:78:systemd Resolver:/:/usr/bin/false
systemd-coredump:x:79:79:systemd Core Dumper:/:/usr/bin/false
systemd-oom:x:80:80:systemd Userspace OOM Killer:/:/usr/bin/false
nobody:x:65534:65534:Unprivileged User:/dev/null:/usr/bin/false
EOF
    cat > "$LFS/etc/group" <<'EOF'
root:x:0:
bin:x:1:
sys:x:2:
kmem:x:3:
tape:x:4:
tty:x:5:
daemon:x:6:
floppy:x:7:
disk:x:8:
lp:x:9:
dialout:x:10:
audio:x:11:
video:x:12:
utmp:x:13:
usb:x:14:
cdrom:x:15:
adm:x:16:
messagebus:x:18:
systemd-journal:x:23:
input:x:24:
mail:x:34:
kvm:x:61:
systemd-journal-gateway:x:73:
systemd-journal-remote:x:74:
systemd-journal-upload:x:75:
systemd-timesync:x:76:
systemd-network:x:77:
systemd-resolve:x:78:
systemd-coredump:x:79:
systemd-oom:x:80:
render:x:105:
users:x:999:
nobody:x:65534:
EOF
    cat > "$LFS/etc/hosts" <<'EOF'
127.0.0.1  localhost
::1        localhost
EOF
    cat > "$LFS/etc/ld.so.conf" <<'EOF'
/usr/local/lib
/opt/lib
/usr/lib
EOF
    cat > "$LFS/etc/nsswitch.conf" <<'EOF'
passwd: files
group: files
shadow: files
hosts: files dns
networks: files
protocols: files
services: files
ethers: files
rpc: files
EOF
    cat > "$LFS/etc/inputrc" <<'EOF'
set bell-style none
set meta-flag on
set input-meta on
set convert-meta off
set output-meta on
"\e[1~": beginning-of-line
"\e[4~": end-of-line
"\e[5~": beginning-of-history
"\e[6~": end-of-history
"\e[3~": delete-char
"\e[2~": quoted-insert
EOF
    # Identité du produit (systemd, /etc/os-release). Volontairement minimale :
    # les distributions et outils tiers s'appuient sur ID/ID_LIKE/VERSION_ID.
    # IMAGE_ID/IMAGE_VERSION (ADR-022) identifient l'image pour systemd :
    # « %A » dans les transferts sysupdate se développe en IMAGE_VERSION, ce qui
    # protège la version en cours (ProtectVersion=) et apparie les slots A/B.
    local prodver; prodver="$(yaor_version)"
    cat > "$LFS/etc/os-release" <<EOF
NAME="YAOR-OS"
PRETTY_NAME="YAOR-OS $prodver"
ID=yaor
ID_LIKE="linux"
VERSION_ID="$prodver"
VERSION="$prodver"
IMAGE_ID=$YAOR_IMAGE_ID
IMAGE_VERSION="$prodver"
HOME_URL="https://example.invalid/yaor-os"
ANSI_COLOR="0;36"
EOF
    [[ -f "$LFS/etc/resolv.conf" ]] || cp -v /etc/resolv.conf "$LFS/etc/resolv.conf"

    section "Montages du chroot"
    mkdir -pv "$LFS/dev/pts" "$LFS/dev/shm"
    ensure_chroot_mounts
    mkdir -pv "$LFS/run/lock"

    section "Vérification du chroot"
    run chroot_run "echo 'chroot opérationnel' && uname -m && gcc --version | head -1"
}

phase_teardown() {
    section "Démontage de la cible"
    local mp
    for mp in "$LFS/run" "$LFS/dev/pts" "$LFS/dev" "$LFS/proc" "$LFS/sys" \
              "$LFS/sources" "$LFS/build/work" "$LFS/build/config" \
              "$LFS/build/components" \
              "$RUST_BIND"; do
        if mountpoint -q "$mp"; then
            umount -v "$mp" || log "échec du démontage de $mp"
        fi
    done
}

# --- Phase : bison (exigé par glibc 2.44) ----------------------------------
# glibc ne livre plus intl/plural.c : bison le régénère depuis intl/plural.y.
# La construction est native (elle s'appuie sur la glibc temporaire de l'étape
# 02) et n'a pas besoin d'un bison préexistant : l'archive fournit les sources
# déjà analysées (src/parse-gram.c, src/scan-gram.c). m4, requis à l'exécution
# par bison, provient de la toolchain temporaire.
phase_bison() {
    require_archive bison
    local d; d="$(ci_work bison)"
    log "configure bison (exigé par glibc 2.44)"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --disable-nls"
    run chroot_run "cd '$d' && make"
    run chroot_run "cd '$d' && make install"
}

# --- Phase : toolchain finale ----------------------------------------------
phase_glibc() {
    require_archive glibc
    local d; d="$(ci_work glibc)"
    local b="$d/build7"
    log "configure glibc (final, natif)"
    run chroot_run "rm -rf '$b' && mkdir -p '$b' && cd '$b' && ../configure --prefix=/usr --disable-werror --disable-nscd --enable-stack-protector=strong --enable-kernel=6.1 libc_cv_slibdir=/usr/lib"
    log "compilation glibc (final)"
    run chroot_run "cd '$b' && make"
    log "installation glibc (final)"
    # NB : install_root=/ pour sauter test-installation qui échoue sans libnsl, libnss_dns, libunwind
    # Patch build7/Makefile: add install_root=/ to recursive make call
    # This ensures install_root=/ in config.make prevents test-installation from running
    run chroot_run "sed -i '/^install:/,/^[a-z]/{/objdir=.*\$@/s/\$@/\"\$@\" install_root=\//}' '$b/Makefile'"
    run chroot_run "cd '$b' && install_root=/ make install"
}

# --- Phase : locale UTF-8 minimale ------------------------------------------
# L'image est volontairement dépourvue des sources i18n de glibc (17 Mio),
# mais plusieurs clients GTK et le runtime Wayland exigent qu'une locale UTF-8
# soit réellement compilée. On génère uniquement C.UTF-8 : l'archive résultante
# (~400 Kio) est livrée sous /usr/lib/locale, les sources restent exclues.
phase_locale() {
    log "génération de la locale runtime C.UTF-8"
    run chroot_run "mkdir -p /usr/lib/locale"
    run chroot_run "localedef --prefix=/ -i C -f UTF-8 C.UTF-8"
    run chroot_run "test -s /usr/lib/locale/locale-archive && test \"\$(LC_ALL=C.UTF-8 locale charmap)\" = UTF-8 && echo 'locale C.UTF-8 opérationnelle'"
}

phase_zlib() {
    require_archive zlib
    local d; d="$(ci_work zlib)"
    log "configure zlib"
    run chroot_run "cd '$d' && ./configure --prefix=/usr"
    run chroot_run "cd '$d' && make"
    run chroot_run "cd '$d' && make install"
    run chroot_run "rm -fv /usr/lib/libz.a"
}

phase_gcc() {
    require_archive gcc
    local d; d="$(ci_work gcc)"
    local b="$d/build7"
    log "configure gcc (final, C/C++, --with-system-zlib)"
    # Reprise : configure n'est rejoué que s'il n'a jamais abouti. autoconf
    # clôt un configure réussi par « configure: exit 0 » dans config.log —
    # une interruption laisse donc un build7 jeté, tandis qu'un arbre
    # configuré est conservé et les « make » reprennent où ils s'étaient
    # arrêtés (le bâti complet de gcc reste long).
    run chroot_run "cd '$d' && if [ -f '$b/Makefile' ] && grep -q '^configure: exit 0$' '$b/config.log' 2>/dev/null; then echo 'configure gcc déjà fait — reprise'; else rm -rf '$b' && mkdir -p '$b' && cd '$b' && ../configure --prefix=/usr LD=ld --enable-languages=c,c++ --enable-default-pie --enable-default-ssp --enable-host-pie --disable-multilib --disable-bootstrap --disable-fixincludes --with-system-zlib; fi"
    log "compilation gcc (final)"
    run chroot_run "cd '$b' && make"
    log "installation gcc (final)"
    run chroot_run "cd '$b' && make install"
    run chroot_run "ln -sf gcc /usr/bin/cc && ln -sf g++ /usr/bin/c++"
}

# --- Phase : outils de build -----------------------------------------------
phase_perl() {
    require_archive perl
    local d; d="$(ci_work perl)"
    log "configure perl (exigé par libxcrypt)"
    run chroot_run "cd '$d' && ./configure.gnu -des -Dprefix=/usr -Dvendorprefix=/usr -Duseshrplib"
    log "compilation perl (sérielle)"
    run chroot_run "cd '$d' && make -j1"
    log "installation perl"
    run chroot_run "cd '$d' && make install"
}

phase_python() {
    require_archive python
    local d; d="$(ci_work python)"
    log "configure python3"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --without-ensurepip"
    run chroot_run "cd '$d' && make"
    run chroot_run "cd '$d' && make install"
}

phase_ninja() {
    require_archive ninja
    local d; d="$(ci_work ninja)"
    log "amorçage de ninja (configure.py --bootstrap)"
    run chroot_run "cd '$d' && python3 configure.py --bootstrap"
    run chroot_run "install -vDm755 '$d/ninja' /usr/bin/ninja"
}

phase_meson() {
    require_archive meson
    local d; d="$(ci_work meson)"
    log "installation de meson (depuis l'arbre source, sans pip)"
    run chroot_run "rm -rf /usr/lib/meson && mkdir -p /usr/lib/meson && cp -a '$d'/. /usr/lib/meson/"
    # Un petit lanceur garantit que Python trouve le paquet mesonbuild voisin.
    cat > "$LFS/usr/bin/meson" <<'EOF'
#!/bin/sh
exec python3 /usr/lib/meson/meson.py "$@"
EOF
    chmod 755 "$LFS/usr/bin/meson"
}

# cmake : exigé par libjpeg-turbo (et par plusieurs projets à venir). Le
# chroot n'en avait pas : on l'amorce depuis sa source avec son script
# « bootstrap » (make + g++, pas de binaire précompilé — ADR-016).
phase_cmake() {
    require_archive cmake
    local d; d="$(ci_work cmake)"
    log "amorçage de cmake (bootstrap)"
    run chroot_run "cd '$d' && rm -rf build7 && mkdir build7 && cd build7 && ../bootstrap --prefix=/usr --parallel=\$(nproc) -- -DCMAKE_USE_OPENSSL=OFF -DBUILD_TESTING=OFF -DBUILD_CursesDialog=OFF -DCMAKE_BUILD_TYPE=Release"
    log "compilation cmake"
    run chroot_run "cd '$d'/build7 && make -j\$(nproc)"
    log "installation cmake"
    run chroot_run "cd '$d'/build7 && make install"
}

phase_pkgconf() {
    require_archive pkgconf
    local d h; d="$(ci_work pkgconf)"; h="$(src_dir pkgconf)"
    local b="$d/build7"
    # Le tarball 3.0.8 omet tests/api/test-util.c, pourtant référencé par son
    # meson.build ; on recrée le fichier amont (voir patches/).
    if [[ ! -f "$h/tests/api/test-util.c" ]]; then
        patch -p1 -d "$h" -i "$ROOT/patches/pkgconf-3.0.8-missing-test-util.patch"
    fi
    log "configure pkgconf (meson)"
    run chroot_run "rm -rf '$b' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
    run chroot_run "ln -sf pkgconf /usr/bin/pkg-config"
}

# --- Phase : bibliothèques --------------------------------------------------
phase_libcap() {
    require_archive libcap
    local d h; d="$(ci_work libcap)"; h="$(src_dir libcap)"
    # uutils xargs (ADR-017) consomme « $(LD) » comme valeur de « -e » : le
    # Makefile amont de pam_cap utilisait le raccourci GNU « xargs -e cmd ».
    # Sans « -e », la sémantique est identique (fin de fichier « _ » par
    # défaut, absente de pam_cap_linkopts).
    run sed -i '/pam_cap_linkopts/ s/xargs -e /xargs /' "$h/pam_cap/Makefile"
    log "compilation libcap"
    run chroot_run "cd '$d' && make prefix=/usr lib=lib"
    run chroot_run "cd '$d' && make prefix=/usr lib=lib install"
    run chroot_run "rm -fv /usr/lib/libcap.a"
}

phase_libxcrypt() {
    require_archive libxcrypt
    local d h; d="$(ci_work libxcrypt)"; h="$(src_dir libxcrypt)"
    # GCC 16 (C23) + glibc 2.44 : strchr renvoie const char * pour un argument
    # const ; le cast d'origine déclenche -Wdiscarded-qualifiers (-Werror).
    if grep -q 'strchr ((const char \*) intbuf->retval' "$h/lib/crypt-gost-yescrypt.c" 2>/dev/null; then
        patch -p1 -d "$h" -i "$ROOT/patches/libxcrypt-4.5.2-c23-strchr-const.patch"
    fi
    log "configure libxcrypt"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --enable-hashes=strong,glibc --enable-obsolete-api=no --disable-static --disable-failure-tokens"
    run chroot_run "cd '$d' && make"
    run chroot_run "cd '$d' && make install"
}

# --- Phase : expat (analyse XML, requise par D-Bus) -------------------------
phase_expat() {
    require_archive expat
    local d; d="$(ci_work expat)"
    log "configure expat"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --disable-static --without-xmlwf --without-examples --without-tests --without-docbook"
    run chroot_run "cd '$d' && make"
    run chroot_run "cd '$d' && make install"
}

# --- Phase : linux-pam (authentification, ADR-014) --------------------------
# À précéder util-linux (dont « login » s'appuie sur PAM) et systemd, bâti
# -Dpam=enabled. Les fonctionnalités optionnelles sont coupées ; les modules
# s'installent dans /usr/lib/security, comme pam_systemd.so (fourni par
# systemd) : un seul répertoire de modules pour PAM.
phase_linux_pam() {
    require_archive linux-pam
    local d; d="$(ci_work linux-pam)"
    local b="$d/build7"
    log "configure linux-pam (meson)"
    run chroot_run "rm -rf '$b' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release -Ddocs=disabled -Di18n=disabled -Daudit=disabled -Dselinux=disabled -Deconf=auto -Delogind=disabled -Dlogind=disabled -Dopenssl=disabled -Dpwaccess=disabled -Dpam_userdb=disabled -Dexamples=false"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
    # J2 (21/12/2026) : Linux-PAM 1.7 (meson) installe unix_chkpwd SANS le
    # bit setuid (mode par défaut rwxr-xr-x), alors que pam_unix l'exige pour
    # l'authentification non-root (il lit /etc/shadow via
    # _unix_run_verify_binary) — le démon yaor-keyring (bus de session, sous
    # `yaor`) et le futur yaor-lock (J4) en dépendent. On rétablit le mode
    # traditionnel 4755. Seul setuid ajouté ici : unix_update n'est pas
    # rétabli (les changements de mot de passe de l'image se font root —
    # sudo), surface d'attaque minimale.
    run chroot_run "chmod 4755 /usr/sbin/unix_chkpwd"
    run chroot_run "test -u /usr/sbin/unix_chkpwd"
}

phase_util_linux() {
    require_archive util-linux
    local d; d="$(ci_work util-linux)"
    # NB : --disable-wall — « wall » s'installe sgid tty, et dans un build
    # sans privilèges réels (espace d'utilisateurs restreint, ADR-001) chgrp
    # vers un gid non mappé échoue (EINVAL) ; wall n'est pas requis (logind /
    # agetty suffisent). su/nologin/runuser/setpriv restent désactivés,
    # l'élévation passant par sudo-rs (un besoin, un fournisseur — ADR-014).
    log "configure util-linux"
    run chroot_run "cd '$d' && ./configure --bindir=/usr/bin --sbindir=/usr/sbin --libdir=/usr/lib --runstatedir=/run --disable-chfn-chsh --disable-nologin --disable-su --disable-setpriv --disable-runuser --disable-pylibmount --disable-liblastlog2 --disable-wall --disable-static --without-python ADJTIME_PATH=/var/run/adjtime"
    run chroot_run "cd '$d' && make"
    run chroot_run "cd '$d' && make install"
}

phase_kmod() {
    require_archive kmod
    local d; d="$(ci_work kmod)"
    local b="$d/build7"
    # Options « feature » de kmod 34.x : le lot minimal n'a ni libzstd ni
    # liblzma ni OpenSSL, et scdoc (manpages) est absent.
    log "configure kmod (meson)"
    run chroot_run "rm -rf '$b' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release -Dzstd=disabled -Dxz=disabled -Dzlib=enabled -Dopenssl=disabled -Dmanpages=false"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

phase_pcre2() {
    require_archive pcre2
    local d; d="$(ci_work pcre2)"
    log "configure pcre2"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --libdir=/usr/lib --disable-static --enable-unicode"
    run chroot_run "cd '$d' && make"
    run chroot_run "cd '$d' && make install"
}

# --- Phase : bc (requis par la compilation du noyau) ------------------------
phase_bc() {
    require_archive bc
    local d; d="$(ci_work bc)"
    log "configure bc"
    run chroot_run "cd '$d' && ./configure --prefix=/usr"
    # texinfo (makeinfo) n'est pas dans le lot minimal : MAKEINFO=true neutralise
    # la génération des pages info, sans effet sur les binaires bc/dc.
    run chroot_run "cd '$d' && make MAKEINFO=true"
    run chroot_run "cd '$d' && make install MAKEINFO=true"
}

# --- Phase : systemd --------------------------------------------------------
# MarkupSafe puis Jinja2 : requis sans condition par systemd 262, qui rend ses
# gabarits (.pc, dont libudev.pc, et divers en-têtes) via
# find_installation('python3', modules : ['jinja2']). Paquets Python purs :
# installés par copie, sans pip ni backend PEP 517 ; l'extension C optionnelle
# de MarkupSafe (_speedups) n'est pas compilée, son repli _native suffit.
phase_markupsafe() {
    log "installation de MarkupSafe (paquet Python pur)"
    install_pure_python markupsafe src/markupsafe
}

phase_jinja2() {
    log "installation de Jinja2 (paquet Python pur)"
    install_pure_python jinja2 src/jinja2
}

phase_gperf() {
    require_archive gperf
    local d; d="$(ci_work gperf)"
    # Outil de génération requis par systemd 262 (GPERF_LEN_TYPE et tables
    # .gperf de udev/networkd/…) ; sa documentation est livrée pré-générée.
    log "configure gperf"
    run chroot_run "cd '$d' && ./configure --prefix=/usr"
    run chroot_run "cd '$d' && make"
    run chroot_run "cd '$d' && make install"
}

phase_systemd() {
    require_archive systemd
    local d; d="$(ci_work systemd)"
    local b="$d/build7"
    log "configure systemd (meson, fonctionnalités optionnelles désactivées)"
    # meson n'est pas idempotent sur un dossier déjà configuré : on le recrée.
    # translations=false : le rendu des traductions réclame msgfmt (gettext),
    # absent du lot minimal ; le garde-fou est le même que pour gperf/jinja2.
    # -Dauto_features=disabled coupe toutes les *fonctionnalités* optionnelles
    # (les options booléennes, elles, gardent leur défaut : activé). libmount en
    # fait partie et doit être réactivé explicitement : sans lui, le montage des
    # systèmes de fichiers d'API (/dev, /run, cgroup2…) échoue au démarrage et
    # systemd s'arrête sur « Failed to mount API filesystems ». « pam » est une
    # fonctionnalité : on l'active pour logind et les sessions (ADR-014).
    # networkd/resolve/logind sont des booléens : on les fixe explicitement.
    # Mode installé (ADR-015) : « importd », « sysupdate » et « repart » sont des
    # fonctionnalités, donc coupées par auto_features=disabled. systemd-importd
    # (dont dépend systemd-sysupdate, y compris pour la source « url-file ») exige
    # libcurl, openssl, zlib et liblzma ; systemd-sysupdate et systemd-repart
    # exigent en outre libfdisk. openssl et curl sont bâtis plus tôt (voir
    # ALL_PHASES) ; zlib est bâti en tête de cette étape 04, liblzma est fourni
    # par l'étape 03 (xz du chapitre 6), libfdisk par util-linux (fdisk.pc).
    # « libcryptsetup » reste coupé : le chiffrement LUKS est hors v0.2 et repart
    # n'en a pas besoin pour le partitionnement de base.
    run chroot_run "rm -rf '$b' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release -Dmode=release -Dauto_features=disabled -Dlibmount=enabled -Dblkid=enabled -Dkmod=enabled -Dpcre2=enabled -Dpam=enabled -Dzlib=enabled -Dxz=enabled -Dfdisk=enabled -Dlibcurl=enabled -Dopenssl=enabled -Dimportd=enabled -Dsysupdate=enabled -Drepart=enabled -Dnetworkd=true -Dresolve=true -Dlogind=true -Dman=false -Dtranslations=false -Dtests=false -Dhwdb=false"
    log "compilation systemd"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation systemd"
    run chroot_run "cd '$d' && ninja -C build7 install"

    log "réglages de démarrage systemd"
    # Consoles locale (tty1) et série (ttyS0, utile en QEMU -nographic) :
    # agetty + login (util-linux), avec connexion automatique de root pour le
    # média live. « login -f » traverse PAM : la session est enregistrée auprès
    # de systemd-logind via pam_systemd, même sans mot de passe (REQ-SW-021).
    mkdir -pv "$LFS/etc/systemd/system/getty.target.wants" \
              "$LFS/etc/systemd/system/getty@tty1.service.d" \
              "$LFS/etc/systemd/system/serial-getty@ttyS0.service.d"
    ln -sf /usr/lib/systemd/system/multi-user.target   "$LFS/etc/systemd/system/default.target"
    ln -sf /usr/lib/systemd/system/getty@.service        "$LFS/etc/systemd/system/getty.target.wants/getty@tty1.service"
    ln -sf /usr/lib/systemd/system/serial-getty@.service "$LFS/etc/systemd/system/getty.target.wants/serial-getty@ttyS0.service"
    cat > "$LFS/etc/systemd/system/getty@tty1.service.d/autologin.conf" <<'EOF'
[Service]
ExecStart=
ExecStart=-/usr/sbin/agetty --autologin root --noclear %I $TERM
Environment=TERM=linux
EOF
    cat > "$LFS/etc/systemd/system/serial-getty@ttyS0.service.d/autologin.conf" <<'EOF'
[Service]
ExecStart=
ExecStart=-/usr/sbin/agetty --autologin root --noclear %I $TERM
Environment=TERM=linux
EOF
    ln -sf /usr/lib/systemd/systemd "$LFS/usr/sbin/init"
    run chroot_run "systemd-machine-id-setup"
}

# --- Phase : D-Bus (bus système et utilisateur) -----------------------------
# D-Bus 1.16.2 est bâti par meson et lié à libsystemd (sd-daemon) : il suit donc
# systemd et expat (analyse XML des politiques). GLib n'étant pas encore
# présent, l'option « modular_tests » (qui l'exige) est coupée.
phase_dbus() {
    require_archive dbus
    local d; d="$(ci_work dbus)"
    # NB : meson_post_install.py chowne le « launch-helper » en
    # root:messagebus (sgid) — chown vers un gid non mappé dans l'espace
    # d'utilisateurs du build (ADR-001) échoue (EINVAL) ; l'installation
    # meson s'arrête. On accepte l'échec du chown : la règle tmpfiles
    # « yaor.conf » (config/rootfs) rétablit root:messagebus 4750 au
    # démarrage, quand un vrai root chowne effectivement.
    log "patch dbus (chown sgid non mappé dans le userns)"
    run sed -i "s|^            os\.chown(exe_path, 0, dbus_user_data\.pw_gid)\$|            try:\\n                os.chown(exe_path, 0, dbus_user_data.pw_gid)\\n            except OSError as e:\\n                print('chown sgid saute (%s)' % e)|" "$(src_dir dbus)/meson_post_install.py"
    local b="$d/build7"
    log "configure D-Bus (meson, bus système sur libsystemd)"
    run chroot_run "rm -rf '$b' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release -Dsystemd=enabled -Dselinux=disabled -Dapparmor=disabled -Dmodular_tests=disabled -Dinstalled_tests=false -Dintrusive_tests=false -Ddoxygen_docs=disabled -Dducktype_docs=disabled -Dxml_docs=disabled"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

# --- Phase : shadow (comptes et /etc/shadow) --------------------------------
# shadow 4.20.3 fournit useradd/usermod/passwd ; /etc/shadow et /etc/gshadow en
# sont dérivés (pwconv/grpconv, phase de configuration). Il est lié à libpam
# (--with-libpam) et n'embarque PAS « su » : l'élévation passe par sudo-rs (un
# besoin, un fournisseur — ADR-014). yescrypt est retenu pour les mots de passe.
phase_shadow() {
    require_archive shadow
    local d; d="$(ci_work shadow)"
    # NB : --without-libbsd — libbsd est hors lot ; shadow embarque sa propre
    # implémentation OpenBSD de readpassphrase (lib/readpassphrase.c) que
    # configure exige sinon (readpassphrase() manquante, ni libc ni libbsd).
    log "configure shadow"
    run chroot_run "cd '$d' && ./configure --sysconfdir=/etc --disable-static --without-su --without-libbsd --with-libpam --with-yescrypt --disable-lastlog --with-group-name-max-length=32"
    run chroot_run "cd '$d' && make"
    run chroot_run "cd '$d' && make install"
}

# --- Phase : sudo-rs (élévation de privilèges) ------------------------------
# sudo-rs 0.2.15 (Rust, ADR-012) se compile hors-ligne (ADR-018/019) ; il se lie
# nativement à libpam (#[link(name = "pam")]). Le service PAM est « sudo »
# (sudoers-rs puis sudoers, voir config/rootfs). « sudo » est setuid root ;
# « sudoedit » n'est qu'une invocation de sudo (détectée sur argv[0]), d'où le
# lien symbolique. « su » n'est pas installé (ADR-014).
phase_sudo_rs() {
    require_archive sudo-rs
    ensure_host_rust
    local d; d="$(ci_work sudo-rs)"
    log "compilation de sudo-rs (Rust, hors-ligne)"
    run chroot_rust "cd '$d' && cargo build --release --locked"
    log "installation de sudo/visudo (sudo setuid, sudoedit en lien)"
    run chroot_run "install -Dm755 '$d/target/release/sudo' /usr/bin/sudo && install -Dm755 '$d/target/release/visudo' /usr/bin/visudo && ln -sf sudo /usr/bin/sudoedit && chmod 4755 /usr/bin/sudo"
}

# --- Phases : réseau (ADR-013, ADR-020) -------------------------------------

# readline : bibliothèque de saisie de « iwctl ». ncurses (bâti en « wide » à
# l'étape 03) est référencé sous son nom ncursesw ; on lie la bibliothèque
# partagée à libncursesw (SHLIB_LIBS), que configure ne détecte pas seul.
phase_readline() {
    require_archive readline
    local d; d="$(ci_work readline)"
    log "configure readline"
    run chroot_run "cd '$d' && sed -i '/MV.*old/d' Makefile.in && sed -i '/{OLDSUFF}/c:' support/shlib-install && ./configure --prefix=/usr --with-curses"
    log "compilation readline"
    run chroot_run "cd '$d' && make SHLIB_LIBS='-lncursesw'"
    log "installation readline"
    run chroot_run "cd '$d' && make install"
}

# iwd : démon Wi-Fi en couche 2 seule (ADR-013). Il embarque « ell » (aucun
# paquet externe, ADR-017) et « iwctl » exige readline. Les emplacements D-Bus
# et systemd sont lus via pkg-config (dbus-1, systemd).
phase_iwd() {
    require_archive iwd
    local d; d="$(ci_work iwd)"
    log "configure iwd"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --localstatedir=/var --disable-manual-pages"
    log "compilation iwd"
    run chroot_run "cd '$d' && make -j$JOBS"
    log "installation iwd"
    run chroot_run "cd '$d' && make install"
}

# linux-firmware : microprogrammes des pilotes activés au noyau (Wi-Fi et
# quelques cartes filaires). Le tarball est monolithique ; on l'installe en
# entier, l'image EROFS (étape 06, zstd) assurant seule la compression.
phase_linux_firmware() {
    require_archive linux-firmware
    local d; d="$(ci_work linux-firmware)"
    log "installation des microprogrammes (linux-firmware, liste restreinte)"
    # « Un besoin = un fournisseur » et budget live ~150 Mio : le dépôt
    # complet pèse ~2 Gio une fois installé. v0.2 cible QEMU (virtio :
    # aucun microprogramme requis) ; on n'installe que les microprogrammes
    # Ethernet Realtek « rtl_nic », les plus répandus sur les cartes grand
    # public. Le répertoire est reconstruit de zéro (phase ré-entrantible).
    run chroot_run "cd '$d' && rm -rf /lib/firmware && mkdir -p /lib/firmware && cp -a --no-preserve=ownership rtl_nic /lib/firmware/"
}

# --- Réseau J4 (ADR-036) : libnl, wpa_supplicant, wireguard-tools -----------
# NetworkManager et bluez sont bâtis plus bas (après glib/polkit/json-c, dont
# ils dépendent) ; ces trois-ci n'exigent que openssl/readline/dbus (déjà en
# place) et précèdent donc la pile graphique.

# libnl : netlink côté utilisateur (routage, genl, nf-accel) — requis par
# NetworkManager et wpa_supplicant (pilote nl80211). Autotools, bibliothèques
# partagées seules (pas destatique).
phase_libnl() {
    require_archive libnl
    local d; d="$(ci_work libnl)"
    log "configure libnl"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --libdir=/usr/lib --disable-static"
    log "compilation libnl"
    run chroot_run "cd '$d' && make -j$JOBS"
    log "installation libnl"
    run chroot_run "cd '$d' && make install"
}

# --- Autotools (outils de build, J4) : autoconf, automake, libtool ----------
# libndp (archive GitHub d'un tag) ne fournit PAS de `configure` pré-généré
# (contrairement aux tarballs de release : bluez, NM…) — son `autogen.sh`
# exige `autoreconf`, donc autoconf + automake + libtool. Packages PURS
# (perl/m4/shell, aucune compilation C) ; ils rejoignent les outils de build
# déjà présents dans l'image (gcc/make/meson/ninja/cmake — image dev-friendly).
# Bâtis AVANT libndp (voir ALL_PHASES). Trio stable et compatible entre lui.

phase_autoconf() {
    require_archive autoconf
    local d; d="$(ci_work autoconf)"
    log "installation autoconf"
    run chroot_run "cd '$d' && ./configure --prefix=/usr"
    run chroot_run "cd '$d' && make install"
}

phase_automake() {
    require_archive automake
    local d; d="$(ci_work automake)"
    log "installation automake"
    run chroot_run "cd '$d' && ./configure --prefix=/usr"
    run chroot_run "cd '$d' && make install"
}

phase_libtool() {
    require_archive libtool
    local d; d="$(ci_work libtool)"
    log "installation libtool"
    run chroot_run "cd '$d' && ./configure --prefix=/usr"
    run chroot_run "cd '$d' && make install"
}

# libndp : Neighbor Discovery Protocol (IPv6) — dépendance DURE de
# NetworkManager (meson.build l.291, sans option pour la désactiver).
# Bibliothèque C autonome (netlink brut, pas de libnl) ; autotools — son
# `configure` n'est pas fourni (archive GitHub de tag) : `autoreconf` (les
# trois phases ci-dessus) est lancé ici avant la compilation.
phase_libndp() {
    require_archive libndp
    local d; d="$(ci_work libndp)"
    # L'archive GitHub d'un tag ne contient pas `configure` : on le génère
    # (autoreconf = autoconf + automake + libtool + m4, tous en place). C'est
    # exactement ce que fait autogen.sh en amont.
    log "generate libndp configure (autoreconf)"
    run chroot_run "cd '$d' && autoreconf --force --install -I m4"
    log "configure libndp"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --libdir=/usr/lib --disable-static"
    log "compilation libndp"
    run chroot_run "cd '$d' && make -j$JOBS"
    log "installation libndp"
    run chroot_run "cd '$d' && make install"
}

# wpa_supplicant : backend Wi-Fi de NetworkManager (ADR-036 D2). Build par
# fichier .config (pas d'autotools/meson) : on active nl80211 + libnl3, TLS
# OpenSSL (vendored), et l'interface de contrôle D-Bus (NEW + introspection)
# que NetworkManager utilise. wpa_cli (readline) en bonus.
phase_wpa_supplicant() {
    require_archive wpa_supplicant
    local d; d="$(ci_work wpa_supplicant)"
    log "configure wpa_supplicant (.config)"
    # .config minimal pour NM : pilote nl80211, libnl 3, TLS OpenSSL, contrôle
    # D-Bus. Les options non listées prennent leur valeur par défaut.
    run chroot_run "cd '$d/wpa_supplicant' && cat > .config <<'WEOF'
CONFIG_DRIVER_NL80211=y
CONFIG_LIBNL32=y
CONFIG_TLS=openssl
CONFIG_CTRL_IFACE_DBUS_NEW=y
CONFIG_CTRL_IFACE_DBUS_INTROSPECTION=y
CONFIG_IEEE80211W=y
CONFIG_PEERKEY=y
CONFIG_BGWS_SCAN=y
CONFIG_SMART_CARD=n
CONFIG_AP=n
CONFIG_WPS2=y
CONFIG_P2P=n
CONFIG_FST_TEST=n
WEOF"
    log "compilation wpa_supplicant"
    # Cible par défaut : wpa_supplicant + wpa_cli (+ wpa_passphrase). Les
    # outils de test (eapol_test, serveur radius) ne sont pas construits par
    # défaut sans les CONFIG correspondantes.
    run chroot_run "cd '$d/wpa_supplicant' && make -j$JOBS"
    log "installation wpa_supplicant"
    run chroot_run "cd '$d/wpa_supplicant' && make install BINDIR=/usr/bin LIBDIR=/usr/lib INCDIR=/usr/include MANDIR=/usr/share/man"
}

# wireguard-tools : wg(8) + wg-quick(8) (ADR-036 D5). Makefile simple ;
# l'unité systemd wg-quick@.service est fournie par le tarball.
phase_wireguard_tools() {
    require_archive wireguard-tools
    local d; d="$(ci_work wireguard-tools)"
    # PAS de Makefile racine dans ce snapshot cgit : le Makefile est dans
    # src/. Il construit wg (outil C, UAPI WireGuard en ligne — pas
    # d'en-têtes noyau externes) et installe wg + wg-quick (script bash) +
    # les unités systemd (wg-quick@.service, wg-quick.target) + man +
    # complétions bash. PREFIX vaut /usr par défaut.
    log "compilation wireguard-tools"
    run chroot_run "cd '$d/src' && make -j$JOBS"
    log "installation wireguard-tools"
    run chroot_run "cd '$d/src' && make install PREFIX=/usr WITH_WGQUICK=yes WITH_SYSTEMDUNITS=yes"
}

# --- Réseau J4 (ADR-036) : NetworkManager, bluez ----------------------------
# Bâtis APRÈS glib/polkit/json-c (dépendances) — voir ALL_PHASES. Meson en
# « auto-features » : chaque fonctionnalité se active si sa dépendance est
# présente, se coupe sinon — on ne force que tests/docs/introspection (hors
# image). Les dépendances en place : glib, dbus, libnl, libudev/gudev, polkit,
# libuuid, readline, curl, openssl. Si meson réclame une dépendance dure
# manquante (jansson/libndp/libpsl/dbus-glib/nss…), elle sera vendorée (même
# flux épinglé) ou la fonctionnalité coupée — itération de build.

# NetworkManager : gestionnaire réseau unique (ADR-036 D1). Backend Wi-Fi
# wpa_supplicant (D2) ; DNS via systemd-resolved (conservé) ; secrets Wi-Fi en
# system-connections (D3) ; plugin VPN WireGuard (D5, via wg + module noyau).
# Nom de fonction en cas exacte : run_phase dérive `phase_<entrée>` en
# remplaçant seulement les tirets (pas la casse) — l'entrée d'ALL_PHASES est
# « NetworkManager » (nom canonique du paquet, majuscules), d'où
# `phase_NetworkManager` (et non `phase_networkmanager`).
phase_NetworkManager() {
    require_archive NetworkManager
    local d; d="$(ci_work NetworkManager)"
    log "configure NetworkManager (meson)"
    # Options J4 (ADR-036) — dépendances DURES de NM 1.58 : uuid, libudev,
    # dbus-1, libndp (vendoré), gio-unix/gmodule (glib), polkit-gobject — toutes
    # en place. Les optionnelles hors image sont coupées :
    #   -Dcrypto=null : pas de nss/gnutls (seul EAP-TLS/certificats en aurait
    #     besoin — hors périmètre J4 ; le WPA-PSK est haché par wpa_supplicant/
    #     OpenSSL, Ethernet et WireGuard n'exigent pas de crypto NM) ;
    #   -Dlibpsl=false, -Dteamdctl=false : dépendances hors image, fonctions
    #     non utilisées (teamdctl exigerait jansson + libteamdctl) ;
    #   -Dtests=no (COMBO yes/no/root — pas « false »), -Dintrospection=false
    #     (BOOLEAN — pas « disabled »), -Dvapi=false (COMBO auto/true/false),
    #     -Ddocs=false (BOOLEAN) : outils de build/tests/docs hors image ;
    #   -Dselinux=false, -Dovs=false, -Dnmtui=false : fonctions hors image
    #     (nmtui exigerait libnewt, absent) ;
    #   -Dclat=false : CLAT (transition IPv6) exige libbpf >= 1.3 (absent) ;
    #   -Dlibaudit=no : le support audit (combo, défaut « yes ») exige libaudit
    #     (absent) ;
    #   -Dppp=false : le support PPP/PPPoE (défaut true) exige pppd.h (absent) ;
    #   -Dmodem_manager=false : l'interface ModemManager1 (défaut true) exige
    #     mm-glib (dépendance DURE, absent — le WWAN cellulaire est hors J4) ;
    #   -Dnm_cloud_setup=false : nm-cloud-setup (défaut true) exige jansson
    #     (absent — la config cloud automatique est hors J4).
    # Le reste est satisfait ou désactivé : ovs=false (jansson), nmtui=false
    # (libnewt/slang), introspection/vapi=false, crypto=null (nss/gnutls),
    # selinux=false ; concheck (libcurl présent), nbft (libnvme présent), nmcli
    # (readline présent), rc-manager=défaut « auto », dhcp=défaut « internal »
    # (client intégré), bluez5_dun=false, wifi backend=wpa_supplicant.
    run chroot_run "rm -rf '$d/build' && cd '$d' && meson setup build --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dtests=no -Ddocs=false -Dintrospection=false -Dvapi=false -Dcrypto=null -Dlibpsl=false -Dteamdctl=false -Dselinux=false -Dovs=false -Dnmtui=false -Dclat=false -Dlibaudit=no -Dppp=false -Dmodem_manager=false -Dnm_cloud_setup=false"
    log "compilation NetworkManager"
    run chroot_run "cd '$d' && ninja -C build"
    log "installation NetworkManager"
    run chroot_run "cd '$d' && ninja -C build install"
    # Repertoire des connexions système (PSK Wi-Fi, D3) + configuration NM.
    run chroot_run "install -d -m 0755 /etc/NetworkManager/system-connections /var/lib/NetworkManager"
}

# bluez : bluetoothd + outils (bluetoothctl, hciconfig) — API D-Bus org.bluez
# (ADR-036 D6). Les profils audio (A2DP/HSP/HFP) relèvent de J5. meson auto-
# features ; dépendances en place : glib, dbus, libudev, libcap, readline,
# json-c. L'adaptateur virtuel noyau (CONFIG_BT_HCIVHCI) permet la QA sans
# matériel.
phase_bluez() {
    require_archive bluez
    local d; d="$(ci_work bluez)"
    log "configure bluez (autotools)"
    # AUTOTOOLS (configure.ac), pas meson. ell est EMBARQUE dans le tarball
    # (ell/) — --enable-external-ell reste off ; il n'est même pas exigé tant
    # que btpclient/mesh sont désactivés (défaut). readline (client
    # bluetoothctl/hciconfig) est en place. --disable-obex : le profil OBEX
    # (échange d'objets — transfert de fichiers OPP, carnet d'adresses PBAP)
    # exige libical (absent de l'image) ; le transfert OBEX n'est pas essentiel
    # en J4 (incrément ultérieur si voulu — vendorer libical). L'audio
    # Bluetooth (A2DP/HSP/HFP — profils intégrés, sans dépendance externe)
    # reste compilé ; le routage par flux/périphérique = lot J5 (ADR-036 D6).
    # --disable-manpages : les man pages bluez sont générées depuis du
    # reStructuredText via rst2man (docutils, absent du chroot) — on les écarte.
    # Les man pages wg/wg-quick (pré-générées dans le tarball wireguard-tools)
    # sont installées ; un incrément docutils ultérieur les rendrait si voulu.
    run chroot_run "cd '$d' && ./configure --prefix=/usr --libdir=/usr/lib --localstatedir=/var --with-udevdir=/usr/lib/udev --with-systemdsystemunitdir=/usr/lib/systemd/system --with-dbusconfdir=/etc/dbus-1/system.d --disable-obex --disable-manpages"
    log "compilation bluez"
    run chroot_run "cd '$d' && make -j$JOBS"
    log "installation bluez"
    run chroot_run "cd '$d' && make install"
}

# === Lot stockage (1/3) : socle GLib et moteurs ============================
# Ces composants n'ont rien de « stockage » en soi : ils forment la pile dont
# polkit, libbytesize, libblockdev et udisks dépendent. Ils viennent après
# systemd (libudev) et pcre2, avant le noyau.

# gettext n'est pas un confort : polkit (i18n.merge_file), udisks (msgfmt) et
# libbytesize le réclament en dur à la configuration. Seuls les outils
# (msgfmt/msgmerge/xgettext) servent ; les traductions restent désactivées
# partout ailleurs (--disable-nls).
phase_gettext() {
    require_archive gettext
    local d; d="$(ci_work gettext)"
    log "configure gettext (outils msgfmt/msgmerge/xgettext)"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --disable-static --disable-nls --disable-rpath --disable-libasprintf --disable-c++ --disable-java --disable-d --disable-modula2 --disable-openmp"
    log "compilation gettext"
    run chroot_run "cd '$d' && make"
    log "installation gettext"
    run chroot_run "cd '$d' && make install"
}

# libffi : requis par GObject. Les structures (ffi_type, défaut) restent
# activées, GObject en dépend à l'exécution.
phase_libffi() {
    require_archive libffi
    local d; d="$(ci_work libffi)"
    log "configure libffi"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --libdir=/usr/lib --disable-static --disable-docs"
    log "compilation libffi"
    run chroot_run "cd '$d' && make"
    log "installation libffi"
    run chroot_run "cd '$d' && make install"
}

# glib : socle GObject/GIO dont dépendent libgudev, libbytesize, polkit et
# udisks. « intl » est résolu par le libc (glibc fournit libintl.h et les
# symboles gettext) : aucun proxy-libintl n'est téléchargé. --wrap-mode=
# nodownload autorise le sous-projet gvdb, vendorisé dans le tarball, tout en
# interdisant tout accès réseau.
phase_glib() {
    require_archive glib
    local d; d="$(ci_work glib)"
    local b="$d/build7"
    log "configure glib (meson)"
    run chroot_run "rm -rf '$b' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dtests=false -Dnls=disabled -Dman-pages=disabled -Ddocumentation=false -Dintrospection=disabled -Dlibmount=disabled -Dselinux=disabled -Dlibelf=disabled -Ddtrace=disabled -Dsystemtap=disabled -Dsysprof=disabled"
    log "compilation glib"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation glib"
    run chroot_run "cd '$d' && ninja -C build7 install"
}

# libxml2 : analyseur XML utilisé par librsvg. Seule la bibliothèque C
# est requise ; bindings Python, modules dynamiques, shell de debug, ICU et
# readline sont exclus pour garder une dépendance de build compacte.
phase_libxml2() {
    require_archive libxml2
    local d; d="$(ci_work libxml2)"
    log "configure libxml2 (autotools)"
    run chroot_run "cd '$d' && rm -rf build7 && mkdir build7 && cd build7 && ../configure --prefix=/usr --libdir=/usr/lib --without-python --without-modules --without-debug --with-zlib"
    log "compilation libxml2"
    run chroot_run "cd '$d'/build7 && make -j\$(nproc)"
    log "installation libxml2"
    run chroot_run "cd '$d'/build7 && make install"
}

# libgudev : passerelle GObject au-dessus de libudev (gudev-1.0), requise par
# udisks pour observer les périphériques de bloc.
phase_libgudev() {
    require_archive libgudev
    local d; d="$(ci_work libgudev)"
    log "configure libgudev (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dtests=disabled -Dintrospection=disabled -Dvapi=disabled"
    log "compilation libgudev"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation libgudev"
    run chroot_run "cd '$d' && ninja -C build7 install"
}

# duktape : moteur JavaScript embarqué (greffon « duktape » de polkit). Le
# Makefile.sharedlibrary installe bibliothèque, en-tête et .pc ; le binaire de
# débogage (libduktaped) est écarté.
phase_duktape() {
    require_archive duktape
    local d; d="$(ci_work duktape)"
    log "compilation duktape (bibliothèque partagée)"
    run chroot_run "cd '$d' && make -f Makefile.sharedlibrary INSTALL_PREFIX=/usr LIBDIR=/lib"
    log "installation duktape"
    run chroot_run "cd '$d' && make -f Makefile.sharedlibrary INSTALL_PREFIX=/usr LIBDIR=/lib install"
    run chroot_run "rm -f /usr/lib/libduktaped.so*"
}

# --- Phase : libelf (Elfutils, requis par objtool du noyau) -----------------
phase_libelf() {
    require_archive libelf
    local d; d="$(ci_work libelf)"
    log "configure libelf (Elfutils, requis par objtool)"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --disable-nls --disable-debuginfod --enable-libdebuginfod=dummy"
    # On ne bâtit que « config », « lib » et « libelf » : les autres
    # sous-répertoires (libcpu, backends, libdw, src) ne sont pas installés.
    # Sous C23, glibc 2.44 rend bsearch « const-générique »
    # (__glibc_const_generic) : son retour est const void* quand la base est
    # const, ce qui déclenche -Wdiscarded-qualifiers puis échoue sous -Werror
    # (libcpu/riscv_disasm.c). « lib » fournit libeu.a, requis par libelf.
    log "compilation de libelf (sous-ensemble requis par objtool)"
    run chroot_run "cd '$d' && make -C config && make -C lib && make -C libelf"
    log "installation de libelf seul"
    run chroot_run "cd '$d' && make -C libelf install && install -vDm644 config/libelf.pc /usr/lib/pkgconfig/libelf.pc && rm -fv /usr/lib/libelf.a"
}

# --- Phase : flex (requis par le kconfig du noyau) --------------------------
# Le noyau ne livre pas scripts/kconfig/{lexer.lex.c,parser.tab.c} : il les
# régénère depuis lexer.l/parser.y via « LEX = flex » et « YACC = bison ». Flex
# est donc un outil de build du noyau. L'archive de release fournit ses sources
# déjà analysées (src/scan.c, src/parse.c), si bien que flex s'amorce sans flex
# ni bison préalables (comme bison, cf. ci-dessus).
phase_flex() {
    require_archive flex
    local d; d="$(ci_work flex)"
    log "configure flex (requis par le kconfig du noyau)"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --disable-nls"
    run chroot_run "cd '$d' && make"
    run chroot_run "cd '$d' && make install"
}

# --- Phase : zstd (compression de l'image du noyau) -------------------------
# CONFIG_KERNEL_ZSTD fait compresser arch/x86/boot/compressed/vmlinux.bin par
# l'outil « zstd », qui doit donc exister dans le chroot. zstd n'a aucune
# dépendance externe ; son Makefile installe binaire et bibliothèque.
phase_zstd() {
    require_archive zstd
    local d; d="$(ci_work zstd)"
    log "compilation zstd (requis par le noyau, CONFIG_KERNEL_ZSTD)"
    run chroot_run "cd '$d' && make -j$JOBS prefix=/usr"
    log "installation zstd"
    run chroot_run "cd '$d' && make prefix=/usr install"
}

# === Lot stockage (2/3) : outils de systèmes de fichiers ===================
# Placés après zstd (btrfs-progs exige libzstd) et avant le noyau. Un besoin,
# un fournisseur : e2fsprogs pour ext2/3/4 (fournit aussi libext2fs et e2p,
# requises par le greffon « fs » de libblockdev), btrfs-progs, dosfstools et
# exfatprogs. NTFS reste assuré par le noyau (ntfs3).

# e2fsprogs : ext2/3/4. Les bibliothèques privées blkid/uuid ne sont PAS
# bâties (défaut) : ce sont celles d'util-linux. --enable-elf-shlibs fournit
# libext2fs/e2p partagées et leurs fichiers pkg-config. --disable-uuidd laisse
# de côté le démon d'UUID.
phase_e2fsprogs() {
    require_archive e2fsprogs
    local d; d="$(ci_work e2fsprogs)"
    log "configure e2fsprogs"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --bindir=/usr/bin --sbindir=/usr/sbin --libdir=/usr/lib --sysconfdir=/etc --enable-elf-shlibs --disable-uuidd --disable-nls"
    log "compilation e2fsprogs"
    run chroot_run "cd '$d' && make"
    log "installation e2fsprogs"
    run chroot_run "cd '$d' && make install"
    run chroot_run "rm -f /usr/lib/libcom_err.a /usr/lib/libe2p.a /usr/lib/libext2fs.a /usr/lib/libss.a"
}

# btrfs-progs : btrfs. --disable-convert évite ext2fs/reiserfs ; --disable-lzo
# évite liblzo2 (non embarquée) ; la compression zstd reste disponible.
phase_btrfs_progs() {
    require_archive btrfs-progs
    local d; d="$(ci_work btrfs-progs)"
    log "configure btrfs-progs"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --libdir=/usr/lib --disable-documentation --disable-python --disable-convert --disable-lzo"
    log "compilation btrfs-progs"
    run chroot_run "cd '$d' && make"
    log "installation btrfs-progs"
    run chroot_run "cd '$d' && make install"
}

# dosfstools : FAT12/16/32. --enable-compat-symlinks fournit mkfs.vfat/fsck.vfat,
# réclamés par le greffon « fs » de libblockdev.
phase_dosfstools() {
    require_archive dosfstools
    local d; d="$(ci_work dosfstools)"
    log "configure dosfstools"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --enable-compat-symlinks"
    log "compilation dosfstools"
    run chroot_run "cd '$d' && make"
    log "installation dosfstools"
    run chroot_run "cd '$d' && make install"
}

# exfatprogs : exFAT (mkfs.exfat/fsck.exfat).
phase_exfatprogs() {
    require_archive exfatprogs
    local d; d="$(ci_work exfatprogs)"
    log "configure exfatprogs"
    run chroot_run "cd '$d' && ./configure --prefix=/usr"
    log "compilation exfatprogs"
    run chroot_run "cd '$d' && make"
    log "installation exfatprogs"
    run chroot_run "cd '$d' && make install"
}

# === Lot stockage (3/3) : autorisation, bibliothèques de bloc et démon =====

# polkit : autorisation des actions privilégiées, socle d'udisks2. Moteur de
# règles duktape (pas de mozjs), session suivie via logind
# (session_tracking=libsystemd-login) et authentification PAM. os_type=lfs fait
# générer /usr/lib/pam.d/polkit-1, qui inclut les chaînes PAM de YAOR
# (system-auth/system-account/system-password/system-session) — Linux-PAM
# cherche /etc/pam.d puis /usr/lib/pam.d. L'introspection GObject, les manuels,
# la documentation et les exemples sont écartés. Le correctif remplace le
# i18n.merge_file() (type XML) par une simple copie : ni itstool ni libxml2
# (voir patches/). polkit.service est activé par D-Bus (aucune section
# [Install]) ; l'utilisateur polkitd est créé par sysusers.d au démarrage.
# « pkexec », binaire setuid-root installé par polkit, ouvre une seconde voie
# d'élévation de privilèges : on le retire, l'élévation étant le seul fait de
# sudo-rs (ADR-012/014). L'agent PAM de polkit (polkit-agent-helper-1, setuid)
# reste, lui, strictement borné à l'authentification polkit.
phase_polkit() {
    require_archive polkit
    local d h; d="$(ci_work polkit)"; h="$(src_dir polkit)"
    if grep -q 'i18n.merge_file' "$h/actions/meson.build" 2>/dev/null; then
        patch -p1 -d "$h" -i "$ROOT/patches/polkit-124-merge-file-sans-itstool.patch"
    fi
    log "configure polkit (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dos_type=lfs -Dsession_tracking=libsystemd-login -Djs_engine=duktape -Dintrospection=false -Dman=false -Dgtk_doc=false -Dtests=false -Dexamples=false"
    log "compilation polkit"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation polkit"
    run chroot_run "cd '$d' && ninja -C build7 install"
    run chroot_run "rm -f /usr/bin/pkexec"
}

# === Mode installé : cryptographie (openssl) et HTTP (curl) =================
# Ces deux composants servent aussi bien le lot stockage (openssl pour
# libcryptsetup) que le mode installé (curl/openssl pour systemd-sysupdate).
# Ils sont BÂTIS TÔT (voir ALL_PHASES) car systemd les exige ; l'ordre du
# fichier suit l'historique, pas l'ordre d'exécution.

# openssl : bibliothèque cryptographique, backend de libcryptsetup et de
# systemd-sysupdate. Bâtie TÔT (avant systemd, qui l'exige pour sysupdate et
# DNSSEC) ; partagée, sans tests, pages de man écartées.
phase_openssl() {
    require_archive openssl
    local d; d="$(ci_work openssl)"
    log "configure openssl"
    run chroot_run "cd '$d' && ./config --prefix=/usr --openssldir=/etc/ssl --libdir=/usr/lib shared zlib-dynamic no-tests"
    log "compilation openssl"
    run chroot_run "cd '$d' && make -j$JOBS"
    log "installation openssl"
    run chroot_run "cd '$d' && make install_sw"
    run chroot_run "mkdir -p /etc/ssl/certs /etc/ssl/private"
    run chroot_run "rm -f /usr/lib/libcrypto.a /usr/lib/libssl.a 2>/dev/null; true"
}

# curl : client HTTP(S) exigé par systemd-importd et systemd-sysupdate (source
# « url-file », ADR-015). Bâti sur OpenSSL (TLS) et zlib ; les protocoles et
# backends inutiles sont écartés pour garder l'empreinte minimale.
phase_curl() {
    require_archive curl
    local d; d="$(ci_work curl)"
    log "configure curl"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --libdir=/usr/lib --disable-static --disable-docs --disable-manual --disable-ldap --disable-ldaps --with-openssl --with-zlib --without-libpsl --without-brotli --without-zstd --without-nghttp2 --without-libidn2 --without-librtmp --without-libssh2"
    log "compilation curl"
    run chroot_run "cd '$d' && make -j$JOBS"
    log "installation curl"
    run chroot_run "cd '$d' && make install"
}

# json-c 0.19 : requis par cryptsetup et libnvme. Correctif pour headers/pkg-config.
phase_json_c() {
    require_archive json-c
    local d h; h="$(src_dir json-c)"
    # Ré-extraction propre : la phase peut être rejetée (stamp retiré) et le
    # correctif ci-dessous n'est pas ré-appliquable (patch non idempotent).
    rm -rf "$h"
    d="$(ci_work json-c)"; h="$(src_dir json-c)"
    if [ -f "$ROOT/patches/json-c-0.19-meson-pc.patch" ]; then
        patch -p1 -d "$h" -i "$ROOT/patches/json-c-0.19-meson-pc.patch"
    fi
    log "configure json-c (meson)"
    run chroot_run "rm -rf '$d/build' && cd '$d' && meson setup build --prefix=/usr --libdir=/usr/lib --buildtype=release -Dbuild_apps=false"
    log "compilation json-c"
    run chroot_run "cd '$d' && ninja -C build"
    log "installation json-c"
    run chroot_run "cd '$d' && ninja -C build install"
}

# popt : requis par cryptsetup.
phase_popt() {
    require_archive popt
    local d; d="$(ci_work popt)"
    log "configure popt"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --libdir=/usr/lib --disable-static --disable-nls"
    log "compilation popt"
    run chroot_run "cd '$d' && make -j$JOBS"
    log "installation popt"
    run chroot_run "cd '$d' && make install"
}

# keyutils : requis par libblockdev crypto.
phase_keyutils() {
    require_archive keyutils
    local d; d="$(ci_work keyutils)"
    log "compilation keyutils"
    run chroot_run "cd '$d' && make -j$JOBS NO_ARLIB=1 LIBDIR=/usr/lib USRLIBDIR=/usr/lib"
    log "installation keyutils"
    run chroot_run "cd '$d' && make NO_ARLIB=1 LIBDIR=/usr/lib USRLIBDIR=/usr/lib BINDIR=/usr/bin SBINDIR=/usr/sbin ETCDIR=/etc INCLUDEDIR=/usr/include MANDIR=/usr/share/man SHAREDIR=/usr/share/keyutils install"
    run chroot_run "rm -f /usr/sbin/request-key /usr/sbin/key.dns_resolver /etc/request-key.conf && rm -rf /etc/request-key.d /usr/share/keyutils"
}

# LVM2 libdevmapper : requis par libcryptsetup.
phase_lvm2() {
    require_archive LVM2
    local d; d="$(ci_work LVM2)"
    log "configure libdevmapper"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --libdir=/usr/lib --sbindir=/usr/sbin --sysconfdir=/etc --disable-nls --enable-pkgconfig"
    log "compilation libdevmapper"
    run chroot_run "cd '$d' && make -C libdm -j$JOBS"
    log "installation libdevmapper"
    run chroot_run "cd '$d' && make -C libdm install"
}

# libcryptsetup : requis par libblockdev crypto plugin (bibliothèque uniquement).
phase_libcryptsetup() {
    require_archive libcryptsetup
    local d; d="$(ci_work libcryptsetup)"
    log "configure libcryptsetup"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --libdir=/usr/lib --sbindir=/usr/sbin --sysconfdir=/etc --disable-static --with-crypto_backend=openssl --disable-cryptsetup --disable-veritysetup --disable-integritysetup --disable-ssh-token --disable-asciidoc --disable-nls --disable-selinux"
    log "compilation libcryptsetup"
    run chroot_run "cd '$d' && make -j$JOBS"
    log "installation libcryptsetup"
    run chroot_run "cd '$d' && make install"
}

# libnvme : requis par libblockdev nvme plugin.
phase_libnvme() {
    require_archive libnvme
    local d; d="$(ci_work libnvme)"
    log "configure libnvme (meson)"
    run chroot_run "rm -rf '$d/build' && cd '$d' && meson setup build --prefix=/usr --libdir=/usr/lib -Djson-c=enabled -Dopenssl=disabled -Dkeyutils=disabled -Dlibdbus=disabled -Dliburing=disabled -Dpython=disabled -Ddocs=false -Dexamples=false -Dtests=false"
    log "compilation libnvme"
    run chroot_run "cd '$d' && ninja -C build"
    log "installation libnvme"
    run chroot_run "cd '$d' && ninja -C build install"
}

# libatasmart : requis par libblockdev smart plugin.
phase_libatasmart() {
    require_archive libatasmart
    local d; d="$(ci_work libatasmart)"
    log "configure libatasmart"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --libdir=/usr/lib --disable-static"
    log "compilation libatasmart"
    run chroot_run "cd '$d' && make -j$JOBS"
    log "installation libatasmart"
    run chroot_run "cd '$d' && make install"
}

# gmp et mpfr : arithmétique arbitraire exigée par libbytesize (gmp.h/mpfr.h
# sont à la configuration). Les sources sont déjà dans le lot (groupe
# « toolchain » : elles servent à construire GCC) ; elles sont ici installées
# en bibliothèques natives du chroot.
phase_gmp() {
    require_archive gmp
    local d; d="$(ci_work gmp)"
    log "configure gmp"
    # NB : CFLAGS=-std=gnu17 — le test « long long reliability » de GMP 6.3.0
    # appelle une fonction sans prototype étendu, ce que le C23 (défaut de
    # GCC 16) rend fatal (trop d'arguments) ; on repasse en gnu17.
    run chroot_run "cd '$d' && CFLAGS='-O2 -std=gnu17' ./configure --prefix=/usr --libdir=/usr/lib --disable-static"
    log "compilation gmp"
    run chroot_run "cd '$d' && make -j$JOBS"
    log "installation gmp"
    run chroot_run "cd '$d' && make install"
}

phase_mpfr() {
    require_archive mpfr
    local d; d="$(ci_work mpfr)"
    log "configure mpfr"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --libdir=/usr/lib --disable-static"
    log "compilation mpfr"
    run chroot_run "cd '$d' && make -j$JOBS"
    log "installation mpfr"
    run chroot_run "cd '$d' && make install"
}

# libbytesize : conversions de tailles en octets, exigée par les greffons
# « btrfs » et « mdraid » de libblockdev (sur gmp/mpfr).
phase_libbytesize() {
    require_archive libbytesize
    local d; d="$(ci_work libbytesize)"
    log "configure libbytesize"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --libdir=/usr/lib --disable-static --disable-nls"
    log "compilation libbytesize"
    run chroot_run "cd '$d' && make -j$JOBS"
    log "installation libbytesize"
    run chroot_run "cd '$d' && make install"
}

# libblockdev : socle de manipulation des périphériques de bloc d'udisks2. Le
# jeu de greffons est imposé par udisks (voir les notes de l'en-tête du lot),
# et l'introspection GObject est écartée (g-i est absent du chroot, et un
# g-ir-scanner présent sans g-ir-compiler casse la génération du typelib).
phase_libblockdev() {
    require_archive libblockdev
    local d; d="$(ci_work libblockdev)"
    log "configure libblockdev"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --libdir=/usr/lib --sysconfdir=/etc --without-s390 --without-python3 --without-gtk-doc --disable-introspection --disable-tests --without-escrow --without-tools --without-smartmontools --without-dm --without-lvm --without-lvm_dbus --without-mpath --without-nvdimm"
    log "compilation libblockdev"
    run chroot_run "cd '$d' && make -j$JOBS"
    log "installation libblockdev"
    run chroot_run "cd '$d' && make install"
}

# udisks2 : démon de montage automatique des volumes amovibles (ADR-015). Le
# drapeau « btrfs » est activé pour rester cohérent avec le greffon homonyme de
# libblockdev ; l'ACL, les manuels, gtk-doc et l'introspection sont écartés.
phase_udisks() {
    require_archive udisks
    local d; d="$(ci_work udisks)"
    log "configure udisks"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --libdir=/usr/lib --sysconfdir=/etc --localstatedir=/var --disable-man --disable-gtk-doc --disable-introspection --disable-acl --enable-btrfs --disable-nls"
    log "compilation udisks"
    run chroot_run "cd '$d' && make -j$JOBS"
    log "installation udisks"
    run chroot_run "cd '$d' && make install"
}

# === Pile graphique v0.3 (ADR-024) ==========================================
# Rendu GPU (mesa + libdrm), protocoles Wayland, entrée (libinput) et audio
# (pipewire + wireplumber). Aucun X11 : les client et compositor passent par
# EGL/GBM sur Wayland (ADR-005). Le rendu logiciel est softpipe : llvmpipe exigerait
# LLVM à l'exécution (~130 Mio de libLLVM dans l'image), ce qui heurterait le
# budget live (~150 Mio) ; softpipe suffit à la validation QEMU (TEST-GFX-002).
# Construction hors-ligne : --wrap-mode=nodownload sur tout projet meson.
# XWayland n'est pas dans le périmètre v0.3 (livré au compositor, v0.4, ADR-005).

# mako : moteur de gabarits Python pur exigé par la génération de code de mesa.
phase_mako() {
    install_pure_python mako mako
}

# packaging : version/releases pure Python ; mesa l'utilise (via
# packaging.version.Version) pour contrôler la version de mako — python 3.13
# n'a plus distutils en secours, donc packaging est requis pour la build.
phase_packaging() {
    install_pure_python packaging src/packaging
}

# pyyaml : lecture des registres YAML par les générateurs de mesa (sondée dans
# la même boucle que mako) — pure Python, sous lib/yaml dans le sdist.
phase_pyyaml() {
    install_pure_python pyyaml lib/yaml
}

# lua : machine à scripts de WirePlumber (sa dépendance « politique audio »).
# Bibliothèque partagée ajoutée à la main : le Makefile de lua ne livre qu'un
# archive statique ; le .pc journalier (lua5.4.pc) nourrit la recherche meson.
phase_lua() {
    require_archive lua
    local d; d="$(ci_work lua)"
    log "compilation lua (MYCFLAGS -fPIC pour la lib partageable)"
    run chroot_run "cd '$d' && make -j$JOBS linux MYCFLAGS='-fPIC -DLUA_USE_LINUX'"
    run chroot_run "cd '$d' && make INSTALL_TOP=/usr install"
    # Bibliothèque partagée : les objets de liblua.a privés des points d'entrée
    # (lua.o et luac.o contiennent chacun un main()).
    # Bibliothèque partagée : les objets de liblua.a privés des points d'entrée
    # (lua.o et luac.o contiennent chacun un main()). -lm requis : les
    # fonctions mathématiques (sinh…) sont sinon manquantes à la charge, et le
    # module lua-scripting de wireplumber échoue en boucle (constat QA).
    run chroot_run "cd '$d/src' && ls *.o | grep -vx -e lua.o -e luac.o > /tmp/lua-objs && gcc -shared -Wl,-soname,liblua.so.5.4 -o /usr/lib/liblua.so.5.4.9 \$(sed 's|^|./|' /tmp/lua-objs) -lm && rm /tmp/lua-objs"
    run chroot_run "ln -sf liblua.so.5.4.9 /usr/lib/liblua.so.5.4 && ln -sf liblua.so.5.4 /usr/lib/liblua.so"
    cat > "$LFS/usr/lib/pkgconfig/lua5.4.pc" <<'EOF'
prefix=/usr
exec_prefix=${prefix}
libdir=${exec_prefix}/lib
includedir=${prefix}/include

Name: Lua
Description: An Extensible Extension Language
Version: 5.4.9
Requires:
Libs: -L${libdir} -llua
Cflags: -I${includedir}
EOF
    run chroot_run "ln -sf lua5.4.pc /usr/lib/pkgconfig/lua54.pc && ln -sf lua5.4.pc /usr/lib/pkgconfig/lua-5.4.pc"
}

# alsa-lib : interface ALSA userland ; pipewire s'y appuie pour capturer et
# rendre le son (serveur spa-alsa) ; pw-cat sort vers le HDA de QEMU.
phase_alsa_lib() {
    require_archive alsa-lib
    local d; d="$(ci_work alsa-lib)"
    log "configure alsa-lib"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --sysconfdir=/etc --disable-static --disable-python"
    run chroot_run "cd '$d' && make"
    run chroot_run "cd '$d' && make install"
}

# mtdev : décapsulation multipoint brute exigée par libinput.
phase_mtdev() {
    require_archive mtdev
    local d; d="$(ci_work mtdev)"
    log "configure mtdev"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --disable-static"
    run chroot_run "cd '$d' && make"
    run chroot_run "cd '$d' && make install"
}

# libevdev : abstraction des pilotes evdev consommée par libinput.
phase_libevdev() {
    require_archive libevdev
    local d; d="$(ci_work libevdev)"
    log "configure libevdev (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Ddocumentation=disabled -Dtests=disabled"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

# libdrm : enveloppes DRM/KMS userland (mémoire GBM) pour mesa et le
# compositor ; les seuls pilotes utiles ici sont génériques et virtio (QEMU).
phase_libdrm() {
    require_archive libdrm
    local d; d="$(ci_work libdrm)"
    log "configure libdrm (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dtests=false -Dintel=disabled -Dradeon=disabled -Damdgpu=disabled -Dnouveau=disabled -Dvmwgfx=disabled -Dfreedreno=disabled -Detnaviv=disabled"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

# wayland : bibliothèques client et serveur du protocole (wayland-scanner inclus,
# sur expat) ; documentation et tests coupés (doxygen/pytest absents).
phase_wayland() {
    require_archive wayland
    local d; d="$(ci_work wayland)"
    log "configure wayland (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Ddocumentation=false -Ddtd_validation=false -Dtests=false"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

# wayland-protocols : définitions des extensions Wayland consommées par mesa,
# libinput et le compositor (paquet de données, sans compilation).
phase_wayland_protocols() {
    require_archive wayland-protocols
    local d; d="$(ci_work wayland-protocols)"
    log "installation wayland-protocols (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dtests=false"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

# mesa : rendu pour le compositor (proxy EGL/GLES2/GBM). Sans X11 (glx coupé),
# sans Vulkan, sans LLVM : le seul pilote Gallium est softpipe. Outillage :
# python-mako (génération), flex/bison (analyses), wayland+wayland-protocols,
# libdrm et zstd (cache des shaders).
phase_mesa() {
    require_archive mesa
    local d; d="$(ci_work mesa)"
    log "configure mesa (meson, softpipe sans LLVM)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dplatforms=wayland -Dglx=disabled -Degl=enabled -Dgbm=enabled -Dgles1=disabled -Dgles2=enabled -Dglvnd=disabled -Dllvm=disabled -Dgallium-drivers=softpipe -Dvulkan-drivers= -Dbuild-tests=false -Dxmlconfig=disabled -Dtools= -Dvalgrind=disabled"
    log "compilation mesa"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation mesa"
    run chroot_run "cd '$d' && ninja -C build7 install"
}

# libinput : normalisation des événements d'entrée (clavier, pointeur) pour le
# compositor, sur libevdev + mtdev + libgudev (udev logind, ADR-014). La GUI de
# débogage, les tests et libwacom (tablettes, hors cible) sont écartés.
phase_libinput() {
    require_archive libinput
    local d; d="$(ci_work libinput)"
    log "configure libinput (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Ddebug-gui=false -Dtests=false -Dlibwacom=false"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

# libsndfile : lecture/écriture WAV/RAW/PCM — pw-cat l'exige même pour le
# rendu brut ; sans elle, meson écarte pw-cat (« pw-cat: command not found »,
# constat QA TEST-AUD-001). Les encodages compressés (vorbis/flac/opus) sont
# auto-désactivés faute de leurs bibliothèques : le pcm suffit au test.
phase_libsndfile() {
    require_archive libsndfile
    local d; d="$(ci_work libsndfile)"
    log "configure libsndfile (gnu17 : le code ALAC redéfinit false/true, mots-clés depuis C23)"
    run chroot_run "cd '$d' && CFLAGS='-std=gnu17' ./configure --prefix=/usr --sysconfdir=/etc --disable-static --disable-octave --disable-alsa"
    run chroot_run "cd '$d' && make"
    run chroot_run "cd '$d' && make install"
}

# seatd : gestion de siège (libseat) — anvil, le compositor de validation
# Smithay (v0.4), y prend la session KMS. Le démon marche sous root : anvil
# (autologin root, ADR-014) n'a pas besoin de la règle de groupe.
phase_seatd() {
    require_archive seatd
    local d; d="$(ci_work seatd)"
    log "configure seatd (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dman-pages=disabled"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

# hwdata : table pnp.ids seule — libdisplay-info l'EMBUTE (lookup vendeur
# EDID) au build via /usr/share/hwdata/pnp.ids du chroot.
phase_hwdata() {
    require_archive hwdata
    local d; d="$(ci_work hwdata)"
    run chroot_run "install -Dm644 '$d/pnp.ids' /usr/share/hwdata/pnp.ids"
}

# libdisplay-info : parseur EDID/CTA — la caisse libdisplay-info-sys (via
# smithay-drm-extras) lie pkg-config libdisplay-info < 0.3.0 ; sans elle,
# cargo exigeait le .pc à l'édition et la phase smithay échouait.
phase_displayinfo() {
    require_archive libdisplay-info
    local d; d="$(ci_work libdisplay-info)"
    log "configure libdisplay-info (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

# pixman : composition logicielle sous Smithay (renderer_pixman — pixman-sys
# lie -lpixman-1). Meson ; les dépendances hôte (png/gl) restent auto-off.
phase_pixman() {
    require_archive pixman
    local d; d="$(ci_work pixman)"
    log "configure pixman (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

# libxkbcommon : mise en page clavier — la caisse xkbcommon 0.7.0 du verrou
# de Smithay lie -lxkbcommon (FFI) ; la caisse 0.8.0 d'anvil reste pur Rust.
phase_libxkbcommon() {
    require_archive libxkbcommon
    local d; d="$(ci_work libxkbcommon)"
    log "configure libxkbcommon (meson ; x11 écartée — xcb-xkb hors périmètre live)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Denable-x11=false -Denable-xkbregistry=false -Denable-tools=false -Denable-docs=false"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

# xkeyboard-config : données xkb sous /usr/share/X11/xkb (règles evdev…) —
# requises pour l'init clavier d'anvil ; compat-rules false (X11 legacy hors
# périmètre), síntes nls false pour rester minimal.
phase_xkeyboard_config() {
    require_archive xkeyboard-config
    local d; d="$(ci_work xkeyboard-config)"
    log "configure xkeyboard-config (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dcompat-rules=false -Dnls=false"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

# ============================================================================
# Chaîne X pour XWayland (v0.4 étape 4, ADR-005, TEST-GFX-003) : le serveur
# standalone Xwayland exige pkg-config('x11') — donc libxcb (dep. xcb-proto +
# libpthread-stubs + xtrans + xorgproto) et libX11 — plus libxcvt,
# libxkbfile, libxfont2 (dep. libfontenc). xkbcomp est un outil runtime de
# démarrage XKB (les données, c'est xkeyboard-config, déjà épinglées).

# --- xorgproto : en-têtes du protocole X11 (pc xproto, randrproto ...) et
# le pc « xwaylandproto » requis par le serveur autonome.
phase_xorgproto() {
    require_archive xorgproto
    local d; d="$(ci_work xorgproto)"
    log "configure xorgproto (autoconf ; specs doc écartées)"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --sysconfdir=/etc --disable-specs"
    run chroot_run "cd '$d' && make && make install"
}

# --- xtrans : en-têtes seuls (transports de socket), pas de bibliothèque.
phase_xtrans() {
    require_archive xtrans
    local d; d="$(ci_work xtrans)"
    log "configure xtrans (en-têtes)"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --sysconfdir=/etc"
    run chroot_run "cd '$d' && make && make install"
}

# --- libpthread-stubs : pc vide consommée par libxcb.
phase_libpthread_stubs() {
    require_archive libpthread-stubs
    local d; d="$(ci_work libpthread-stubs)"
    log "configure libpthread-stubs"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --sysconfdir=/etc"
    run chroot_run "cd '$d' && make && make install"
}

# --- xcb-proto : descriptions XML du protocole XCB (fichiers .xml + .pc)
# + générateur python consommé par libxcb.
phase_xcb_proto() {
    require_archive xcb-proto
    local d; d="$(ci_work xcb-proto)"
    log "configure xcb-proto (données python)"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --sysconfdir=/etc"
    run chroot_run "cd '$d' && make && make install"
}

# --- libxcb : liaison XCB « C-Binding » ; la génération du protocole
# exige xcb-proto. Extensions optionnelles découpées une à une par
# configure : seuls le noyau + SHM sont consommés par la QA (client X11 et
# Xwayland) ; chaque module tire son .pc supplémentaire.
phase_libxcb() {
    require_archive libxcb
    local d; d="$(ci_work libxcb)"
    log "configure libxcb (xcb-proto ; extensions optionnelles découpées)"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --sysconfdir=/etc --disable-static --with-doxygen=no"
    run chroot_run "cd '$d' && make && make install"
}

# --- libXau : gestion d'autorisations X (XauReadAuth).
phase_libxau() {
    require_archive libxau
    local d; d="$(ci_work libxau)"
    log "configure libxau (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dxthreads=true"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

# --- libX11 : la bibliothèque Xlib (fond du client xwtest de la QA et
# exigence build du serveur autonome : pkg-config('x11') est requise).
phase_libx11() {
    require_archive libx11
    local d; d="$(ci_work libx11)"
    log "configure libX11 (libxcb ; specs écartées)"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --sysconfdir=/etc --disable-static --disable-specs"
    run chroot_run "cd '$d' && make && make install"
}

# --- libxkbfile : manipulation keycodes/symdef pour xkbcomp.
phase_libxkbfile() {
    require_archive libxkbfile
    local d; d="$(ci_work libxkbfile)"
    log "configure libxkbfile (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

# --- libfontenc : décodage des polices compressées (zlib du chroot) ; le
# socle qu'exige libXfont2 au rapport d'éditeur de liens.
phase_libfontenc() {
    require_archive libfontenc
    local d; d="$(ci_work libfontenc)"
    log "configure libfontenc (meson ; zlib du chroot)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

# --- libXfont2 : la rasterisation des polices du serveur X ; seuls les
# formats bitmap (PCF/BDF) — pas de freetype au live (v0.4), le client QA
# xwtest ne dessine pas de texte via les polices cœur.
# --disable-fc : couche fontserver écartée (par défaut dès 2.0.9).
phase_libxfont2() {
    require_archive libxfont2
    local d; d="$(ci_work libxfont2)"
    log "configure libXfont2 (autoconf ; sans freetype ni fontserver)"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --sysconfdir=/etc --disable-static --disable-freetype --disable-fc"
    run chroot_run "cd '$d' && make && make install"
}

# --- libxcvt : calcule les modes (modelines CVT) pour le RandR consacré ;
# exigence stricte du serveur autonome : dependency('libxcvt') requise.
phase_libxcvt() {
    require_archive libxcvt
    local d; d="$(ci_work libxcvt)"
    log "configure libxcvt (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

# --- libxshmfence : barrière de synchronisation partagée — dans l'arbre
# commun du serveur (miext/sync), requis même sans glamor/dri3.
phase_libxshmfence() {
    require_archive libxshmfence
    local d; d="$(ci_work libxshmfence)"
    log "configure libxshmfence (autoconf)"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --sysconfdir=/etc --disable-static"
    run chroot_run "cd '$d' && make && make install"
}

# --- xkbcomp : compile les descriptions XKB ; consommé par Xwayland au
# démarrage (les données, c'est xkeyboard-config, plus haut).
phase_xkbcomp() {
    require_archive xkbcomp
    local d; d="$(ci_work xkbcomp)"
    log "configure xkbcomp (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
}

# --- xwayland : le serveur X sur Wayland (branche 24.1, publication
# autonome — pas l'intégralité de xorg-server). Sous la QA :
#   -Dglamor=false -Dglx=false : pas d'accélération native (softpipe).
#   -Dxvfb=false -Dlibunwind=false -Ddocs=false : cibles hôte hors QA.
#   -Ddri3=false, -Dxv=false : extensions non consommées par la QA.
#   -Dxdmcp=false, -Dsecure-rpc=false : authentification réseau hors QA.
#   -Dlisten_tcp=false : sockets UNIX locales seules (pas d'écoute TCP).
#   -Dsha1=libcrypto : SHA1 via openssl (déjà bâti avant systemd).
#   -Dxselinux=false -Dxcsecurity=false : SELinux/X-Resource hors QA.
#   -Dxinerama=false : multimoniteur hors QA ; screensaver/mitshm auto.
#   -Dlibdecor=false : décoration faite par le compositor.
#   -Dsha1=libcrypto : SHA1 via openssl (déjà bâti avant systemd).
#   -Dxselinux=false -Dxcsecurity=false : SELinux/scr (AUDIT) hors QA.
#   -Dxinerama=false, -Dscreensaver=true -Dmitshm=auto : cas kdump.
#   -Dlibdecor=false : décoration par l'extérieur (compositor).
#   -Dxwayland_ei=false : injection d'émulation d'entrée hors QA.
#   -Dsystemd_notify=auto : sd_notify (libsystemd) est au chroot.
phase_xwayland() {
    require_archive xwayland
    local d; d="$(ci_work xwayland)"
    log "configure xwayland (meson ; somme des dépendances de la chaîne X)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload \
        -Dglamor=false -Dglx=false -Dxvfb=false -Dlibunwind=false -Ddocs=false -Ddocs-pdf=false \
        -Ddri3=false -Dxv=false -Dxdmcp=false -Dxdm-auth-1=false -Dsecure-rpc=false \
        -Dlisten_tcp=false -Dsha1=libcrypto -Dxselinux=false -Dxcsecurity=false \
        -Dxinerama=false -Dlibdecor=false -Dxwayland_ei=false -Dipv6=false"
    run chroot_run "cd '$d' && ninja -C build7 && ninja -C build7 install"
    run chroot_run "test -x /usr/bin/Xwayland && echo 'Xwayland installé'"
}

# smithay : compositor de validation v0.4 (ADR-024) — l'exemple « anvil » est
# un membre du workspace de la source. Build hors-ligne (dépendances vendues
# par 01_download, ADR-018/019) ; xkbcommon est une caisse Rust PUR (pas de
# libxkbcommon C, économie d'un paquet). Seule la cible KMS est exigée :
# udev (drm + gbm + egl + libinput + libseat + renderer GLES2) — pas de
# winit/x11 ; pas de liaison C X11 ni client Wayland côté hôte.
phase_smithay() {
    require_archive smithay
    ensure_host_rust
    local d; d="$(ci_work smithay)"
    local d_host; d_host="$(src_dir smithay)"   # même arbre, vue hôte (le
    # patch et le grep tournent hors chroot, cf. conventions phases meson).
    # Acceptation du rendu logiciel pour la QA KMS (QEMU sans GPU hôte) :
    # patch minimal et DÉTERMINISTE — le fichier amont restauré du tarball
    # avant application (un tree déjà patché v1 ne respectait pas la marque
    # finale et passait au travers du garde).
    local udev_rs="$d_host/anvil/src/udev.rs"
    if ! grep -q 'or_else(|| node.node_with_type(NodeType::Render).and_then(|x| x.ok()))' "$udev_rs"; then
        log "patch anvil (rendu logiciel pour la QA, YAOR_SOFTWARE_OK)"
        local tmp; tmp="$(mktemp -d)"
        tar -xzf "$(source_archive smithay)" \
            -C "$tmp" smithay-0.7.0/anvil/src/udev.rs
        run cp "$tmp/smithay-0.7.0/anvil/src/udev.rs" "$udev_rs"
        rm -rf "$tmp"
        run patch -p1 -d "$d_host" -i "$ROOT/patches/anvil-0.7.0-rendu-logiciel.patch"
    fi
    log "compilation d'anvil (Smithay v0.7.0, hors-ligne)"
    run chroot_rust "cd '$d' && cargo build --release --locked -p anvil --no-default-features --features udev"
    run chroot_run "install -Dm755 '$d/target/release/anvil' /usr/bin/anvil"
}

# waytest : client Wayland de validation (TEST-GFX-001/002, ADR-024). Sources
# internes du dépôt (components/waytest, montées sur /build/components) : la
# fenêtre xdg-shell rend le rectangle + horloge via wl_shm et journale chaque
# événement pointeur/clavier reçu — la preuve que libinput livre bien les
# entrées de la session au client. Le code de protocole xdg-shell est
# généré par wayland-scanner depuis wayland-protocols (déjà épinglé, un seul
# fournisseur : le XML amont de l'archive déjà vendored).
phase_waytest() {
    # src_dir renvoie un chemin hôte ; la génération tourne dans le chroot
    # : même arbre, vue chroot absolue (cf. ci_work).
    local d; d="/build/work/$(basename "$(src_dir wayland-protocols)")"
    local gen="/build/work/waytest-gen"
    log "génération des liaisons xdg-shell (wayland-scanner)"
    run chroot_run "rm -rf '$gen' && mkdir -p '$gen' && \
        wayland-scanner client-header '$d/stable/xdg-shell/xdg-shell.xml' '$gen/xdg-shell-client-protocol.h' && \
        wayland-scanner private-code '$d/stable/xdg-shell/xdg-shell.xml' '$gen/xdg-shell-protocol.c'"
    log "compilation de waytest (client de validation, libwayland-client seule)"
    run chroot_run "cc -O2 -Wall -Wextra -I'$gen' -o /usr/bin/waytest /build/components/waytest/waytest.c '$gen/xdg-shell-protocol.c' -lwayland-client"
    run chroot_run "test -x /usr/bin/waytest && echo 'waytest installé'"
}

# xwtest : client X11 de validation (TEST-GFX-004, v0.4 étape 4). Sources
# internes du dépôt (components/xwtest) : fenêtre Xlib bleue, journal des
# entrées ; servie par Xwayland via le bus XWM du compositor (x11.rs).
# libX11 seule (par la chaîne X des phases ci-dessus).
phase_xwtest() {
    log "compilation de xwtest (client de validation X11, libX11 seule)"
    run chroot_run "cc -O2 -Wall -Wextra -o /usr/bin/xwtest /build/components/xwtest/xwtest.c -lX11"
    run chroot_run "test -x /usr/bin/xwtest && echo 'xwtest installé'"
}

# pipewire : serveur de session audio ADR-024 (sortie spa-alsa vers le HDA de
# QEMU, TEST-AUD-001). Les gestionnaires de session (sous-projets meson) sont
# écartés : WirePlumber est bâti séparément ci-dessous.
phase_pipewire() {
    require_archive pipewire
    local d; d="$(ci_work pipewire)"
    log "configure pipewire (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dsession-managers='[]' -Ddocs=disabled -Dman=disabled"
    log "compilation pipewire"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation pipewire"
    run chroot_run "cd '$d' && ninja -C build7 install"
}

# wireplumber : gestionnaire de session et de politique audio (routage ALSA),
# sur la liblua système (dosée 5.4) ; introspection g-ir et docs absents du
# socle. Son unité utilisateur est activée globalement en configure-system.
phase_wireplumber() {
    require_archive wireplumber
    local d; d="$(ci_work wireplumber)"
    log "configure wireplumber (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dsystem-lua=true -Ddoc=disabled -Dtests=false"
    log "compilation wireplumber"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation wireplumber"
    run chroot_run "cd '$d' && ninja -C build7 install"
}

# --- Pile GTK4 (ADR-030) -----------------------------------------------------
# Les clients de bureau open source (barres, notifications, lanceurs) et les
# applications tierces ont besoin de GTK4 ; l'image n'avait que glib et pixman.
# Ordre : texte (freetype, fontconfig, harfbuzz, fribidi), dessin (libpng,
# cairo), texte riche (pango), images (gdk-pixbuf), 3D/GL (graphene, epoxy),
# puis GTK4 et son greffon layer-shell.
phase_freetype() {
    require_archive freetype
    local d; d="$(ci_work freetype)"
    log "configure freetype (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dzlib=enabled -Dbzip2=disabled -Dpng=disabled -Dharfbuzz=disabled -Dbrotli=disabled -Dtests=disabled"
    log "compilation freetype"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation freetype"
    run chroot_run "cd '$d' && ninja -C build7 install"
}

phase_libpng() {
    require_archive libpng
    local d; d="$(ci_work libpng)"
    log "configure libpng (autotools)"
    run chroot_run "cd '$d' && ./configure --prefix=/usr --disable-static"
    log "compilation libpng"
    run chroot_run "cd '$d' && make -j\$(nproc)"
    log "installation libpng"
    run chroot_run "cd '$d' && make install"
}

phase_fontconfig() {
    require_archive fontconfig
    local d; d="$(ci_work fontconfig)"
    log "configure fontconfig (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Ddoc=disabled -Dtests=disabled -Dnls=disabled -Dxml-backend=expat -Dcache-build=disabled"
    log "compilation fontconfig"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation fontconfig"
    run chroot_run "cd '$d' && ninja -C build7 install"
}

phase_harfbuzz() {
    require_archive harfbuzz
    local d; d="$(ci_work harfbuzz)"
    log "configure harfbuzz (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dglib=enabled -Dgobject=enabled -Dfreetype=enabled -Dcairo=disabled -Dicu=disabled -Dtests=disabled -Ddocs=disabled -Dintrospection=disabled -Dutilities=disabled"
    log "compilation harfbuzz"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation harfbuzz"
    run chroot_run "cd '$d' && ninja -C build7 install"
}

phase_fribidi() {
    require_archive fribidi
    local d; d="$(ci_work fribidi)"
    log "configure fribidi (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dtests=false -Ddocs=false -Dbin=false"
    log "compilation fribidi"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation fribidi"
    run chroot_run "cd '$d' && ninja -C build7 install"
}

phase_cairo() {
    require_archive cairo
    local d; d="$(ci_work cairo)"
    log "configure cairo (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dpng=enabled -Dzlib=enabled -Dfreetype=enabled -Dfontconfig=enabled -Dglib=enabled -Dxlib=disabled -Dxcb=disabled -Dgtk_doc=false -Dtests=disabled -Dspectre=disabled -Dlzo=disabled"
    log "compilation cairo"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation cairo"
    run chroot_run "cd '$d' && ninja -C build7 install"
}

phase_pango() {
    require_archive pango
    local d; d="$(ci_work pango)"
    log "configure pango (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dintrospection=disabled -Dgtk_doc=false -Dbuild-testsuite=false -Dbuild-examples=false -Dcairo=enabled -Dfontconfig=enabled -Dfreetype=enabled -Dlibthai=disabled -Dsysprof=disabled"
    log "compilation pango"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation pango"
    run chroot_run "cd '$d' && ninja -C build7 install"
}

# libjpeg-turbo : décodeur JPEG exigé par GTK4 (dépendance dure, pas une
# option) et chargeur JPEG de gdk-pixbuf. Autotools : le chroot n'a pas de
# cmake (et n'en a pas besoin ailleurs).
phase_libjpeg() {
    require_archive libjpeg-turbo
    local d; d="$(ci_work libjpeg-turbo)"
    log "configure libjpeg-turbo (cmake)"
    run chroot_run "cd '$d' && rm -rf build7 && cmake -S . -B build7 -DCMAKE_INSTALL_PREFIX=/usr -DCMAKE_INSTALL_LIBDIR=/usr/lib -DENABLE_SHARED=ON -DENABLE_STATIC=OFF -DWITH_JPEG8=ON -DWITH_TURBOJPEG=ON -DCMAKE_BUILD_TYPE=Release"
    log "compilation libjpeg-turbo"
    run chroot_run "cd '$d' && cmake --build build7 -j\$(nproc)"
    log "installation libjpeg-turbo"
    run chroot_run "cd '$d' && cmake --install build7"
}

# libtiff : décodeur TIFF exigé par GTK4 (dépendance dure). Lié à zlib et,
# si présent, à libjpeg (compression JPEG dans TIFF) — donc après libjpeg.
# C++ et outils coupés : la session n'en sert pas, la bibliothèque suffit.
phase_libtiff() {
    require_archive libtiff
    local d; d="$(ci_work libtiff)"
    log "configure libtiff (autotools)"
    run chroot_run "cd '$d' && rm -rf build7 && mkdir build7 && cd build7 && ../configure --prefix=/usr --libdir=/usr/lib --disable-static --disable-cxx --disable-tools"
    log "compilation libtiff"
    run chroot_run "cd '$d'/build7 && make -j\$(nproc)"
    log "installation libtiff"
    run chroot_run "cd '$d'/build7 && make install"
}

phase_gdk_pixbuf() {
    require_archive gdk-pixbuf
    local d; d="$(ci_work gdk-pixbuf)"
    log "configure gdk-pixbuf (meson)"
    # gio_sniffing=false : évite la dépendance shared-mime-info (base MIME
    # complète + libxml2) pour un bureau minimal ; la détection se fait par
    # magic bytes, suffisante pour les chargeurs d'images de la session.
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dintrospection=disabled -Dman=false -Dtests=false -Dpng=enabled -Dtiff=enabled -Djpeg=enabled -Dothers=disabled -Dglycin=disabled -Drelocatable=false -Dgio_sniffing=false"
    log "compilation gdk-pixbuf"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation gdk-pixbuf"
    run chroot_run "cd '$d' && ninja -C build7 install"
    log "mise à jour du cache des chargeurs gdk-pixbuf"
    run chroot_run "gdk-pixbuf-query-loaders --update-cache || true"
}

# libcroco : dépendance CSS de librsvg, que GTK4 utilise pour ses icônes SVG.
# Archive amont autotools ; documentation désactivée et build partagé afin
# que GTK puisse utiliser le .pc installé.
phase_libcroco() {
    require_archive libcroco
    local d; d="$(ci_work libcroco)"
    log "configure libcroco (autotools)"
    run chroot_run "cd '$d' && rm -rf build7 && mkdir build7 && cd build7 && ../configure --prefix=/usr --libdir=/usr/lib --disable-static --disable-gtk-doc"
    log "compilation libcroco"
    run chroot_run "cd '$d'/build7 && make -j\$(nproc)"
    log "installation libcroco"
    run chroot_run "cd '$d'/build7 && make install"
}

phase_graphene() {
    require_archive graphene
    local d; d="$(ci_work graphene)"
    log "configure graphene (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dgobject_types=true -Dintrospection=disabled -Dtests=false -Dinstalled_tests=false"
    log "compilation graphene"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation graphene"
    run chroot_run "cd '$d' && ninja -C build7 install"
}

phase_libepoxy() {
    require_archive libepoxy
    local d; d="$(ci_work libepoxy)"
    log "configure libepoxy (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dtests=false -Ddocs=false -Dx11=false -Dglx=no -Degl=yes"
    log "compilation libepoxy"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation libepoxy"
    run chroot_run "cd '$d' && ninja -C build7 install"
}

phase_gtk() {
    require_archive gtk
    local d; d="$(ci_work gtk)"
    require_archive librsvg
    local rsvg; rsvg="$(ci_work librsvg)"
    # GTK 4.20 hard-requires librsvg but its supported 2.40.23 fallback is
    # a Meson subproject (it intentionally has no standalone .pc/install
    # target). Vendor its pinned source into GTK so Meson can wire the
    # dependency and headers directly, with --wrap-mode=nodownload intact.
    run chroot_run "rm -rf '$d/subprojects/librsvg' && cp -a '$rsvg' '$d/subprojects/librsvg'"
    log "configure gtk4 (meson, backend Wayland seul)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dintrospection=disabled -Ddocumentation=false -Dman-pages=false -Dbuild-tests=false -Dbuild-testsuite=false -Dbuild-examples=false -Dbuild-demos=false -Dmedia-gstreamer=disabled -Dprint-cups=disabled -Dvulkan=disabled -Dcloudproviders=disabled -Dtracker=disabled -Dcolord=disabled -Daccesskit=disabled -Dx11-backend=false -Dwayland-backend=true -Dsysprof=disabled"
    log "compilation gtk4"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation gtk4"
    run chroot_run "cd '$d' && ninja -C build7 install"
}

phase_gtk4_layer_shell() {
    require_archive gtk4-layer-shell
    local d; d="$(ci_work gtk4-layer-shell)"
    log "configure gtk4-layer-shell (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dintrospection=false -Dvapi=false -Ddocs=false -Dtests=false -Dsmoke-tests=false -Dexamples=false"
    log "compilation gtk4-layer-shell"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation gtk4-layer-shell"
    run chroot_run "cd '$d' && ninja -C build7 install"
}

# --- Phase : polices (v0.8) --------------------------------------------------
# Inter (identité YAOR, licence OFL — variantes variables droites et
# italiques de Google Fonts, projet amont rsms/inter). Sans police, GTK et
# fontconfig n'ont rien à rendre : toute barre ou notification tierce
# s'afficherait avec des carrés. Les « archives » manifeste sont ici les
# fichiers TTF eux-mêmes — posés tels quels, sans extraction.
phase_fonts() {
    require_archive inter
    require_archive inter-italic
    require_archive jetbrains-mono
    require_archive jetbrains-mono-italic
    log "installation des polices Inter (interface) et JetBrains Mono (terminal)"
    run chroot_run "install -d /usr/share/fonts/inter /usr/share/fonts/jetbrains-mono"
    run install -Dm0644 "$(source_archive inter)" "$LFS/usr/share/fonts/inter/InterVariable.ttf"
    run install -Dm0644 "$(source_archive inter-italic)" "$LFS/usr/share/fonts/inter/InterVariable-Italic.ttf"
    # Monospace du terminal : la grille de caractères exige une police à
    # chasse fixe ; Inter (proportionnelle) produirait des colonnes désalignées.
    run install -Dm0644 "$(source_archive jetbrains-mono)" "$LFS/usr/share/fonts/jetbrains-mono/JetBrainsMonoVariable.ttf"
    run install -Dm0644 "$(source_archive jetbrains-mono-italic)" "$LFS/usr/share/fonts/jetbrains-mono/JetBrainsMonoVariable-Italic.ttf"
    log "reconstruction du cache fontconfig"
    run chroot_run "fc-cache -f >/dev/null 2>&1 || true"
}

# --- Phase : clients open source — mako (ADR-030) ----------------------------
# Premier client tiers réel dans l'image : démon de notifications Wayland
# (emersion), rendu cairo/pango, bus de session via libsystemd. Il démontre
# que la pile (wayland, pango, cairo, gdk-pixbuf, D-Bus) suffit à un
# composant du bureau pris tel quel sur le marché. Il restera en concurrence
# loyale avec yaor-notifyd : [clients] décide qui tient le rôle.
#
# NB : la phase s'appelle « mako-notify » — « mako » est déjà le moteur de
# gabarits Python exigé par mesa (phase_mako, plus haut) ; deux phases de même
# nom s'écraseraient.
phase_mako_notify() {
    # Le nom « mako » est déjà pris par le paquet Python de gabarits (1.4.3,
    # exigé par mesa) ; le manifeste doit donc nommer le démon « mako-notify »
    # pour que src_dir choisisse la bonne archive (1.11.0).
    require_archive mako-notify
    local d; d="$(ci_work mako-notify)"
    log "configure mako (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release --wrap-mode=nodownload -Dsd-bus-provider=libsystemd -Dicons=enabled -Dman-pages=disabled -Dzsh-completions=false -Dbash-completions=false -Dfish-completions=false"
    log "compilation mako"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation mako"
    run chroot_run "cd '$d' && ninja -C build7 install"
    # mako n'a pas d'option --version : --help vérifie que le binaire
    # s'exécute et que la configuration se charge.
    run chroot_run "test -x /usr/bin/mako && /usr/bin/mako --help >/dev/null && test -f /usr/share/dbus-1/services/fr.emersion.mako.service && echo 'mako opérationnel'"
}

# --- Phase : scdoc (générateur de pages de manuel, outil de build) -----------
# fuzzel 1.15.0 construit doc/ sans option pour le désactiver et exige scdoc
# au configure. scdoc est un petit programme C sans dépendance (MIT), lié
# statiquement ; il n'entre ni dans la pile graphique ni dans les rôles de
# [clients], il sert uniquement à produire fuzzel.1 et fuzzel.ini.5.
phase_scdoc() {
    require_archive scdoc
    local d; d="$(ci_work scdoc)"
    log "compilation scdoc"
    run chroot_run "cd '$d' && make PREFIX=/usr"
    log "installation scdoc"
    run chroot_run "cd '$d' && make PREFIX=/usr install"
    run chroot_run "test -x /usr/bin/scdoc && test -f /usr/share/pkgconfig/scdoc.pc && echo 'scdoc opérationnel'"
}

# --- Phase : client open source — fuzzel (ADR-030) ---------------------------
# Lanceur du bureau : rôle `launcher` de [clients], défaut depuis le retrait de
# yaor-launcher. fuzzel 1.15.0 (codeberg/dnkl, MIT) est un client Wayland natif
# qui lit les .desktop et rend son texte avec fcft.
# Le wrap amont de fuzzel pointe sur codeberg « master » : pour un build
# hors-ligne et reproductible (ADR-016), fcft 3.3.1 et tllist 1.1.0 sont
# épinglés et posés dans subprojects/ avant la configuration. Les archives
# « .orig » de Debian sont les tarballs amont non modifiés.
phase_fuzzel() {
    require_archive fuzzel
    require_archive fcft
    require_archive tllist
    local d; d="$(ci_work fuzzel)"
    local w="$WORK/$(basename "$d")"
    log "sous-projets épinglés : fcft 3.3.1, tllist 1.1.0"
    run rm -rf "$w/subprojects/fcft" "$w/subprojects/tllist"
    run cp -a "$(src_dir fcft)" "$w/subprojects/fcft"
    run cp -a "$(src_dir tllist)" "$w/subprojects/tllist"
    log "configure fuzzel (meson)"
    run chroot_run "rm -rf '$d/build7' && cd '$d' && meson setup build7 --prefix=/usr --buildtype=release --wrap-mode=nodownload -Denable-cairo=disabled -Dpng-backend=libpng -Dsvg-backend=nanosvg -Dfcft:docs=disabled -Dfcft:grapheme-shaping=disabled -Dfcft:run-shaping=disabled -Dfcft:examples=false -Dfcft:test-text-shaping=false"
    log "compilation fuzzel"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation fuzzel"
    run chroot_run "cd '$d' && ninja -C build7 install"
    run chroot_run "test -x /usr/bin/fuzzel && /usr/bin/fuzzel --version && echo 'fuzzel opérationnel'"
}

# --- Phase : pré-rendu des icônes SVG (thème hicolor) -----------------------
# yaor-assets::app_icon ne décode que du PNG (ADR-018 : pas de ligature SVG
# dans le bureau). Les applications livrent souvent leur icône en SVG : on
# pré-rend chaque `scalable/apps/*.svg` aux tailles hicolor demandées par la
# résolution, une fois tous les paquets installés.
phase_icon_cache() {
    # Applications internes YAOR : icône amont inexistante (pas de paquet
    # freedesktop), on installe la nôtre — « Réglages » est épinglée et
    # apparaît dans la taskbar, le dock et l'Alt+Tab.
    run chroot_run "install -Dm0644 /build/components/yaor-assets/assets/yaor-settings.svg /usr/share/icons/hicolor/scalable/apps/yaor-settings.svg"
    # Un rootfs incrémental peut encore lister foot (client remplacé).
    run chroot_run "rm -f /usr/share/applications/foot*.desktop /usr/share/icons/hicolor/*/apps/foot*.png /usr/share/icons/hicolor/*/apps/foot*.svg"

    # Le convertisseur de l'hôte évite les dépendances dynamiques absentes
    # d'un rootfs partiellement reconstruit (notamment libcairo).
    need_cmd rsvg-convert
    run bash -c '
        set -e
        shopt -s nullglob
        root="$1"
        made=0
        for svg in "$root"/usr/share/icons/hicolor/scalable/apps/*.svg; do
            name=$(basename "$svg" .svg)
            for s in 16 22 24 32 48 64 128 256; do
                dir="$root/usr/share/icons/hicolor/${s}x${s}/apps"
                install -d "$dir"
                rsvg-convert -w "$s" -h "$s" "$svg" -o "$dir/$name.png"
                made=$((made + 1))
            done
        done
        echo "icônes SVG pré-rendues : $made PNG"
    ' _ "$LFS"

}

# --- Phase : bibliothèque cliente PulseAudio (dépendance d'ashell) -----------
# ashell lie `libpulse-binding` (dépendance inconditionnelle de son module
# volume) : le client parle le protocole natif PA, servi côté YAOR par
# pipewire-pulse. Seule la BIBLIOTHÈQUE cliente est nécessaire : le daemon est
# désactivé (PipeWire assure déjà le serveur), ainsi que toutes les
# fonctionnalités optionnelles (alsa, bluez, jack, x11, glib…). Coût image
# ≈ 1 Mio, consigné dans l'évaluation ashell (ADR-031).
phase_pulseaudio() {
    require_archive pulseaudio
    local d; d="$(ci_work pulseaudio)"
    local b="$d/build7"
    log "configure pulseaudio (client seul, daemon désactivé)"
    run chroot_run "rm -rf '$b' && cd '$d' && meson setup build7 --prefix=/usr --libdir=/usr/lib --buildtype=release -Ddaemon=false -Dclient=true -Ddoxygen=false -Dman=false -Dtests=false -Dgcov=false -Dadrian-aec=false -Dalsa=disabled -Dasyncns=disabled -Davahi=disabled -Dbluez5=disabled -Dfftw=disabled -Dglib=disabled -Dgsettings=disabled -Dgstreamer=disabled -Dgtk=disabled -Djack=disabled -Dlirc=disabled -Dopenssl=disabled -Dorc=disabled -Doss-output=disabled -Dsamplerate=disabled -Dsoxr=disabled -Dspeex=disabled -Dsystemd=disabled -Dudev=disabled -Dvalgrind=disabled -Dx11=disabled -Dwebrtc-aec=disabled -Dtcpwrap=disabled -Dconsolekit=disabled -Delogind=disabled -Ddbus=disabled"
    log "compilation pulseaudio (client)"
    run chroot_run "cd '$d' && ninja -C build7"
    log "installation pulseaudio (libpulse cliente)"
    run chroot_run "cd '$d' && ninja -C build7 install"
    run chroot_run "test -f /usr/lib/libpulse.so.0 && test -f /usr/lib/pkgconfig/libpulse.pc && echo 'libpulse cliente installée'"
}

# --- Phase : barre ashell (ADR-031, candidat n° 1) ---------------------------
# ashell 0.12.1 (GPL-3.0, Rust/iced) est le SEUL candidat barre avec un backend
# `ext-workspace-v1` générique (ADR-031, décision 3). Il est compilé et installé
# derrière `[clients] bar` SANS retirer yaor-panel : l'évaluation ADR-031 exige
# compilation hors-ligne → mesure PSS dans les profils → validation visuelle,
# le défaut restant yaor-panel tant que la mesure ne prouve pas un gain.
#
# Dépendances git épinglées (iced_layershell v0.6.2, hyprland-rs-next rev fixe,
# softbuffer branche wayland-argb) vendues par 01_download.sh ; rendu wgpu avec
# repli tiny-skia logiciel (softbuffer patché : wl_shm ARGB8888 honore l'alpha,
# utile sur llvmpipe en QEMU). Dépendances système : libpulse (phase
# pulseaudio, client seul) et libclang de l'hôte au build, montée par
# ensure_chroot_mounts pour bindgen (libspa-sys via pipewire-rs, mode
# « runtime » de clang-sys) — outil de build jamais livré (ADR-019).
phase_ashell() {
    require_archive ashell
    ensure_host_rust
    local d; d="$(ci_work ashell)"
    log "compilation ashell (Rust/iced, évaluation ADR-031)"
    run chroot_rust "cd '$d' && LIBCLANG_PATH=/opt/host-clang LD_LIBRARY_PATH=/opt/host-clang BINDGEN_EXTRA_CLANG_ARGS='-isystem /opt/host-clang/clang-include' cargo build --release --locked -p ashell"
    log "installation ashell dans /usr/bin"
    run chroot_run "install -m 0755 '$d/target/release/ashell' /usr/bin/ashell"
    run chroot_run "test -x /usr/bin/ashell && /usr/bin/ashell --version && echo 'ashell opérationnel'"
}

# --- Phase : noyau ----------------------------------------------------------
phase_kernel() {
    require_archive linux
    local d ver
    d="$(ci_work linux)"
    ver="$(manifest_field linux 3)"
    log "configuration du noyau (defconfig + config/kernel-live.fragment)"
    run chroot_run "cd '$d' && make mrproper"
    run chroot_run "cd '$d' && make defconfig"
    run chroot_run "cd '$d' && ./scripts/kconfig/merge_config.sh -m .config /build/config/kernel-live.fragment && make olddefconfig"
    log "compilation du noyau"
    run chroot_run "cd '$d' && make"
    log "installation des modules"
    run chroot_run "cd '$d' && make modules_install"
    run chroot_run "cd '$d' && cp -v arch/x86/boot/bzImage /boot/vmlinuz-$ver && cp -v System.map /boot/System.map-$ver && cp -v .config /boot/config-$ver"
}

# --- Phase : configuration système (ADR-013/014/015) ------------------------
# Copie l'arborescence de configuration fournie par YAOR (config/rootfs, miroir
# de la racine) APRÈS les paquets, pour primer sur leurs fichiers par défaut.
# Puis traite ce qui n'est pas un simple fichier : groupe « wheel », dérivés de
# /etc/passwd et /etc/group, /etc/resolv.conf et activation des services.
phase_configure_system() {
    section "Configuration système (config/rootfs → /)"
    # --no-preserve=ownership : le dépôt est consulté par l'utilisateur de
    # compilation (uid 1000) ; sans cela « cp -a » recopierait cet uid dans le
    # système construit. Or sudo refuse un /etc/sudoers qui n'appartient pas à
    # root, et polkit n'inspecte que les règles déposées par root. Les fichiers
    # ainsi posés appartiennent donc au compte qui exécute la construction
    # (root, la phase 04 étant privilégiée).
    run cp -a --no-preserve=ownership "$CONFIG_DIR/rootfs/." "$LFS/"
    # J2 (21/12/2026) : le fichier /etc/pam.d/systemd-user de J0 (sans
    # pam_systemd — qui pose $XDG_RUNTIME_DIR pour systemd --user) ÉCLIPSAIT
    # la pile vendor /usr/lib/pam.d/systemd-user (correcte, livrée par
    # systemd) et cassait user@<uid> à chaque boot (« Trying to run as user
    # instance, but $XDG_RUNTIME_DIR is not set »). Le fichier ne vit plus
    # dans config/rootfs ; le rootfs étant incrémental, l'ancienne copie est
    # retirée ici — après la copie, donc même si quelqu'un le réajoutait un
    # jour à config/rootfs, la pile vendor primerait.
    chroot_run "rm -f /etc/pam.d/systemd-user"
    # sudoers et son complément ne doivent pas être lisibles par tous.
    chroot_run "chmod 440 /etc/sudoers /etc/sudoers.d/00-wheel"

    section "Comptes : groupe wheel et ombres"
    # « wheel » porte l'administration (sudoers, règle polkit — ADR-014), GID 998.
    chroot_run "grep -q '^wheel:' /etc/group || echo 'wheel:x:998:' >> /etc/group"
    # pam_unix exige une entrée shadow (même verrouillée) ; on dérive /etc/shadow
    # et /etc/gshadow de /etc/passwd et /etc/group.
    chroot_run "[ -f /etc/shadow ]  || pwconv"
    chroot_run "[ -f /etc/gshadow ] || grpconv"

    section "Compte desktop yaor (ADR-035 décision A)"
    # Compte non-root du bureau : UID 1000 FIGÉ (reproductibilité de
    # l'image et des chemins /run/user/1000 et /home/yaor — ADR-035),
    # groupe primaire homonyme (USERGROUPS_ENAB), membre de wheel (sudo —
    # ADR-012/014), des groupes matériels (siège DRM/KMS, son,
    # périphériques d'entrée) et du groupe `seat` (socket seatd — la
    # session desktop yaor passe par le backend seatd, ADR-035). Mot de
    # passe VERROUILLÉ : la session graphique s'ouvre par PAMName=
    # yaor-login (pile de session, aucune authentification interactive) ;
    # une identité sans jeton échoue (DISALLOW_NULL_AUTHTOK — yaor-auth).
    # Le mot de passe sera défini par l'utilisateur (flux J1/J4), jamais
    # livré en clair. Idempotent : le rootfs incrémental est conservé d'une
    # reconstruction à l'autre.
    chroot_run "grep -q '^seat:' /etc/group || echo 'seat:x:995:' >> /etc/group"
    chroot_run "id -u yaor >/dev/null 2>&1 || useradd --uid 1000 --user-group --create-home --home-dir /home/yaor --shell /bin/bash --comment 'Compte desktop YAOR' yaor"
    chroot_run "usermod -aG wheel,audio,video,render,input,seat yaor"
    chroot_run "passwd -l yaor"
    # Linger : le gestionnaire utilisateur `systemd --user` de yaor
    # (user@1000.service) démarre au boot, sans session de connexion —
    # /run/user/1000, bus D-Bus de session et audio --global (pipewire /
    # wireplumber) sont donc disponibles pour la session desktop
    # (ADR-035 décision A). Le marqueur est le fichier que pose
    # `loginctl enable-linger` ; logind le honore au démarrage.
    chroot_run "install -d /var/lib/systemd/linger && install -m 0644 /dev/null /var/lib/systemd/linger/yaor"

    # Sessions : dbus.socket (paquet dbus) et systemd-logind.service (systemd)
    # sont activés par les liens symboliques posés à l'installation de leurs
    # paquets (sockets.target.wants, multi-user.target.wants) ; ces unités n'ont
    # pas de section [Install], donc aucun « systemctl enable » n'est nécessaire.

    # Stockage : udisks2.service est de type « dbus » et accompagne un fichier
    # d'activation D-Bus (org.freedesktop.UDisks2.service dans
    # /usr/share/dbus-1/system-services). Le démon est donc lancé à la demande,
    # dès qu'un client réclame le nom org.freedesktop.UDisks2 — utile sur une
    # racine live qui n'atteint pas graphical.target (cible de son [Install]).
    # Aucune activation au démarrage n'est requise.

    section "Activation des services (réseau — J4, ADR-036)"
    # NetworkManager devient le gestionnaire réseau UNIQUE (ADR-036 D1) : il
    # remplace systemd-networkd (filaire) et iwd (Wi-Fi) — un seul démon réseau
    # (REQ-SW-024). systemd-resolved est CONSERVÉ pour la résolution de noms
    # (NM s'y intègre — voir plus bas). On désactive networkd + iwd, on active
    # NetworkManager et bluetooth (D6). Les unités portent [Install]
    # (multi-user.target) ; « systemctl enable » pose les liens dans le chroot.
    chroot_run "systemctl disable systemd-networkd.service iwd.service 2>/dev/null || true"
    # NetworkManager porte [Install] (multi-user.target) : activation stricte.
    # bluetooth.service n'a pas toujours de section [Install] (bluetoothd est
    # aussi activationnable à la demande par D-Bus — org.freedesktop.BlueZ) :
    # on l'active sans échec bloquant (l'activation D-Bus couvre le cas).
    chroot_run "systemctl enable NetworkManager.service"
    chroot_run "systemctl enable bluetooth.service 2>/dev/null || true"
    # Retrait d'iwd et de ses configurations du rootfs INCRÉMENTAL : les
    # fichiers d'une build antérieure persistent (binaire, unité, profils,
    # /etc/iwd, configurations networkd /etc/systemd/network, service D-Bus
    # net.connman.iwd) — on les retire pour une image propre (ADR-036 D1 :
    # NM est le gestionnaire unique, iwd/networkd sont retirés). networkd
    # reste (paquet systemd) mais son unité est désactivée ; NM gère le
    # filaire comme le Wi-Fi (plus de /etc/systemd/network).
    chroot_run "rm -f /usr/bin/iwd /usr/lib/systemd/system/iwd.service /usr/share/dbus-1/system-services/net.connman.iwd.service; rm -rf /var/lib/iwd /etc/iwd /etc/systemd/network"

    section "Activation des services (mode installé)"
    # yaor-slot.service (essai/retour arrière, avant sysinit) et
    # yaor-slot-confirm.service (confirmation, après multi-user) portent
    # [Install] ; ils restent inactifs sur le média live grâce à leurs
    # conditions (ADR-015). yaor-install est une commande, pas un service.
    chroot_run "systemctl enable yaor-slot.service yaor-slot-confirm.service"
    # seatd : siège KMS pour le compositor de validation (anvil v0.4, ADR-024).
    chroot_run "systemctl enable seatd.service"

    section "Résolution de noms (J4 — NetworkManager + systemd-resolved)"
    # systemd-resolved expose son résolveur local : /etc/resolv.conf doit y
    # pointer (le fichier n'est fourni par aucun paquet). NetworkManager (ADR-036
    # D1) utilisera resolved comme backend DNS (dns=systemd-resolved, posé plus
    # bas dans /etc/NetworkManager/NetworkManager.conf).
    chroot_run "ln -sf /run/systemd/resolve/stub-resolv.conf /etc/resolv.conf"
    # Configuration NetworkManager : backend DNS resolved + secrets Wi-Fi en
    # system-connections (D3 — pratique GNOME/KDE ; le rootfs live est éphémère,
    # les PSK ne persistent que dans l'overlay de l'image installée).
    run chroot_run "install -d /etc/NetworkManager && cat > /etc/NetworkManager/NetworkManager.conf <<'NMEOF'
[main]
dns=systemd-resolved
# Les PSK Wi-Fi vivent dans system-connections (D3) ; pas de trousseau Secret
# Service en J4 (incrément dédié — ADR-036 D3).
[device]
wifi.scan-rand-mac-address=no
NMEOF"
    # Les profils Wi-Fi d'iwd ne sont plus créés (iwd retiré, D1) ; les
    # connexions NM (PSK Wi-Fi) vivent dans /etc/NetworkManager/system-connections
    # (répertoire créé par phase_networkmanager).

    section "Activation des services (audio de session — ADR-024)"
    # Unités REPLACÉES : les unités en amont (socket-activation + sandbox
    # SystemCallFilter/MemoryDenyWriteExecute + BindsTo sur pipewire.service)
    # provoque une sortie immédiate des deux processus dans l'invité
    # (constat QA 2026-10-22 : exit 0 en ~1 s, aucun journal, alors que le
    # même binaire lancé manuellement ou sous systemd-run --user tourne sans
    # fin, et que toute la pile — wpctl, Sinks ALSA, pw-cat — fonctionne dans
    # cette manœuvre). Les unités minimales ci-dessous reproduisent la topologie
    # qui marche : pipewire.service Activé dans default.target crée lui-même
    # ses sockets ; wireplumber est tiré après lui.
    cat > /usr/lib/systemd/user/pipewire.service <<'YEOF'
[Unit]
Description=PipeWire Multimedia Service

[Service]
Type=simple
ExecStart=/usr/bin/pipewire
Restart=on-failure
Slice=session.slice

[Install]
WantedBy=default.target
YEOF
    cat > /usr/lib/systemd/user/wireplumber.service <<'YEOF'
[Unit]
Description=Multimedia Service Session Manager
After=pipewire.service

[Service]
Type=simple
ExecStart=/usr/bin/wireplumber
Restart=on-failure
Slice=session.slice
Environment=GIO_USE_VFS=local

[Install]
WantedBy=pipewire.service
YEOF
    # Pipewire et WirePlumber sont des unités de SESSION utilisateur : la prise
    # du son (pw-cat → spa-alsa → HDA) marche pour tout compte qui ouvre une
    # session (ptest TEST-AUD-001, compositor v0.4). --global pose les liens
    # dans /etc/systemd/user/...wants : vaut pour root comme pour l'utilisateur.
    # Le service est activé directement (création de ses sockets par le serveur)
    # ; la socket systemd n'est plus activée — elle se lierait au pied
    # pipewire-0 avant le serveur et créerait un conflit de liaison.
    chroot_run "systemctl --global disable pipewire.socket 2>/dev/null; systemctl --global enable pipewire.service wireplumber.service"
}

# --- Phases : composants Rust (uutils) --------------------------------------
# Les binaires Rust remplacent leurs homologues GNU (ADR-017) ; ils sont
# compilés avec la toolchain Rust de l'hôte (ADR-019) et hors-ligne (ADR-018).
# SKIP_UTILS écarte les programmes que util-linux fournit déjà (more, kill) :
# un besoin n'a qu'un seul fournisseur (ADR-017).

phase_rust_findutils() {
    require_archive uutils-findutils
    ensure_host_rust
    local d; d="$(ci_work uutils-findutils)"
    log "compilation uutils/findutils (Rust, remplace GNU findutils)"
    run chroot_rust "cd '$d' && cargo build --release --locked"
    # findutils n'a pas de cible « install » : on pose les quatre binaires
    # (GNU find, xargs, locate, updatedb sont écrasés).
    log "installation findutils (find, xargs, locate, updatedb)"
    run chroot_run "cd '$d/target/release' && cp -v find xargs locate updatedb /usr/bin/ && chmod 755 /usr/bin/find /usr/bin/xargs /usr/bin/locate /usr/bin/updatedb"
}

phase_rust_coreutils() {
    require_archive uutils-coreutils
    ensure_host_rust
    local d; d="$(ci_work uutils-coreutils)"
    # GNU « install » est sur le point d'être remplacé : on en garde une copie
    # hors de /usr/bin pour que « make install » l'utilise jusqu'au bout.
    run chroot_run "cp -v /usr/bin/install /build/work/.gnu-install && chmod 755 /build/work/.gnu-install"
    log "compilation et installation uutils/coreutils (Rust, remplace GNU coreutils)"
    # PROFILE=release est implicite pour « install ». SKIP_UTILS écarte more/kill
    # (fournis par util-linux). Ne PAS surcharger CARGOFLAGS : le GNUmakefile y
    # ajoute feat_external_libstdbuf (exigé par le binaire stdbuf). Le hors-ligne
    # passe par l'environnement (CARGO_NET_OFFLINE), pas par une variable de make.
    # MULTICALL=y : un seul binaire « coreutils » + liens symboliques. Les
    # ~100 binaires séparés pèsent ~200 Mio, hors budget (~150 Mio) ; le
    # multicall tient en ~20 Mio. Le GNUmakefile crée les liens avec
    # « ln -f » : un précédent passage (binaires séparés) est écrasé sans
    # étape de nettoyage — un « make uninstall » effacerait « env » et
    # rendrait le chroot inutilisable avant la réinstallation.
    run chroot_rust "cd '$d' && make install PREFIX=/usr MULTICALL=y SKIP_UTILS='more kill' MANPAGES=n COMPLETIONS=n LOCALES=n INSTALL=/build/work/.gnu-install"
    # GNU coreutils installe « chroot » dans /usr/sbin ; uutils l'installe
    # dans /usr/bin. La variante GNU sbin (résiduelle de l'amorce du chroot,
    # ch6) est supprimée — le contrôle suivant ne la tolère pas.
    run chroot_run "rm -f /usr/sbin/chroot"
    # « make install » couvre aussi « [ » (copie de « test »), comme GNU.
    # Contrôle de non-duplication : aucun binaire GNU ne doit subsister dans le
    # PATH (la chaîne « GNU coreutils »/« GNU findutils » figure dans leur
    # --version, et jamais dans les binaires Rust).
    log "vérification : plus aucun binaire GNU coreutils/findutils dans /usr/bin"
    # Contrôle de non-duplication. Un simple grep de la chaîne « GNU coreutils »
    # dans les binaires est faux : les *aides* uutils citent « GNU coreutils »
    # comme référence de compatibilité. Marqueurs discriminants (vérifiés) :
    #  - les binaires uutils coreutils embarquent « uutils » (ex. « (uutils
    #    coreutils) 0.12.0 ») ; les GNU coreutils jamais ;
    #  - les binaires uutils findutils embarquent un chemin de crate
    #    « findutils-<version> » (vendored) ; les GNU findutils jamais.
    run chroot_run "for b in arch b2sum base32 base64 basename basenc cat chgrp chmod chown chroot cksum comm cp csplit cut date dd df dir dircolors dirname du echo env expand expr factor false fmt fold groups head hostid hostname id install join link ln logname ls md5sum mkdir mkfifo mknod mktemp mv nice nl nohup nproc numfmt od paste pathchk pinky pr printenv printf ptx pwd readlink realpath rm rmdir seq sha1sum sha224sum sha256sum sha384sum sha512sum shred shuf sleep sort split stat stdbuf stty sum sync tac tail tee test timeout touch tr true truncate tsort tty uname unexpand uniq unlink uptime users vdir wc who whoami yes; do for p in /usr/bin/\$b /usr/sbin/\$b; do if [ -f \"\$p\" ] && ! grep -qa uutils \"\$p\"; then echo \"ERREUR : binaire coreutils non remplacé : \$p\" >&2; exit 1; fi; done; done"
    run chroot_run "for b in find xargs locate updatedb; do for p in /usr/bin/\$b /usr/sbin/\$b; do if [ -f \"\$p\" ] && ! grep -qaE 'uutils|findutils-[0-9]' \"\$p\"; then echo \"ERREUR : binaire findutils non remplacé : \$p\" >&2; exit 1; fi; done; done"
    run chroot_run "ls --version | head -1; find --version | head -1"
}

# --- Phase : composants internes YAOR (Rust) --------------------------------
# `yaor-install` et `yaor-slot` (ADR-002) : leurs sources vivent dans le dépôt
# (components/), montées dans le chroot sur /build/components. Ils sont bâtis
# par la toolchain Rust de l'hôte (ADR-019), hors-ligne (ADR-018) : Smithay et
# les dépendances du workspace components/ (dont ab_glyph, hayro/hayro-syntax)
# sont vendues au téléchargement dans build/work/smithay-0.7.0/vendor. Les
# « target/ » et le CARGO_HOME restent sous /build/work, jamais dans le dépôt.
phase_yaor_components() {
    ensure_host_rust
    # Cohérence de version (ADR-022) : le fichier VERSION (version produit,
    # reportée en IMAGE_VERSION) et le workspace cargo des composants doivent
    # concorder — sans quoi l'image et ses binaires s'annonceraient différemment.
    local prodver cargover
    prodver="$(yaor_version)"
    cargover="$(awk -F'"' '/^version[[:space:]]*=/{print $2; exit}' "$COMPONENTS_DIR/Cargo.toml")"
    [[ "$cargover" == "$prodver" ]] \
        || die "version des composants ($cargover) ≠ VERSION ($prodver) — ADR-022"
    # yaor-terminal : le rasteriseur TTF (ab_glyph) est vendu dans
    # l'arbre Smithay (hors-ligne, ADR-018) mais ABSENT du « cargo
    # vendor » amont — il y est déposé à la main (note ADR-034). Garde
    # explicite : sans lui, le build échouerait sur une résolution vide.
    [[ -d "$WORK/smithay-0.7.0/vendor/ab_glyph-0.2.32" ]] \
        || die "ab_glyph absent de $WORK/smithay-0.7.0/vendor — dépendance yaor-terminal (ADR-034)"
    # yaor-apps (visionneuse PDF) : hayro/hayro-syntax ne figurent pas dans le
    # Cargo.lock de Smithay ; leurs crates doivent être vendues dans le même
    # dossier (cargo vendor depuis components/Cargo.lock, ADR-018).
    [[ -d "$WORK/smithay-0.7.0/vendor/hayro-0.10.0" && -d "$WORK/smithay-0.7.0/vendor/hayro-syntax-0.10.0" ]] \
        || die "hayro absent de $WORK/smithay-0.7.0/vendor — dépendance yaor-view (relancer 01_download.sh pour vendre components/Cargo.lock)"
    log "compilation des composants internes YAOR (yaor-install, yaor-slot, yaor-compositor, yaor-panel, yaor-dock, yaor-widget, yaor-desktop, yaor-explorer, yaor-spotlight, yaor-palette, yaor-terminal, yaor-ctl, yaor-config, yaor-settings, yaor-notifyd, yaor-center, yaor-switcher, yaor-calc, yaor-edit, yaor-monitor, yaor-view, yaor-auth, yaor-polkit-agent, yaor-keyring, yaor-lock, yaor-greeter) version $prodver"
    run chroot_rust "cd /build/components && CARGO_TARGET_DIR=/build/work/yaor-target cargo build --release --locked"
    log "installation de yaor-install, yaor-slot, yaor-compositor, yaor-panel, yaor-dock, yaor-widget, yaor-desktop, yaor-explorer, yaor-spotlight, yaor-palette, yaor-terminal, yaor-ctl, yaor-settings, yaor-notifyd, yaor-notify, yaor-center, yaor-switcher, yaor-calc, yaor-edit, yaor-monitor, yaor-view, yaor-auth, yaor-polkit-agent, yaor-keyring, yaor-lock, yaor-greeter dans /usr/bin"
    run chroot_run "install -m 0755 /build/work/yaor-target/release/yaor-install /build/work/yaor-target/release/yaor-slot /build/work/yaor-target/release/yaor-compositor /build/work/yaor-target/release/yaor-panel /build/work/yaor-target/release/yaor-dock /build/work/yaor-target/release/yaor-widget /build/work/yaor-target/release/yaor-desktop /build/work/yaor-target/release/yaor-explorer /build/work/yaor-target/release/yaor-spotlight /build/work/yaor-target/release/yaor-palette /build/work/yaor-target/release/yaor-terminal /build/work/yaor-target/release/yaor-ctl /build/work/yaor-target/release/yaor-settings /build/work/yaor-target/release/yaor-notifyd /build/work/yaor-target/release/yaor-notify /build/work/yaor-target/release/yaor-center /build/work/yaor-target/release/yaor-switcher /build/work/yaor-target/release/yaor-calc /build/work/yaor-target/release/yaor-edit /build/work/yaor-target/release/yaor-monitor /build/work/yaor-target/release/yaor-view /build/work/yaor-target/release/yaor-auth /build/work/yaor-target/release/yaor-polkit-agent /build/work/yaor-target/release/yaor-keyring /build/work/yaor-target/release/yaor-lock /build/work/yaor-target/release/yaor-greeter /build/work/yaor-target/release/yaor-sessiond /usr/bin/"
    # Entrées .desktop des applications natives (calculatrice, éditeur,
    # moniteur, visionneuse) — visibles dans le menu Démarrer et le launcher.
    log "pose des entrées .desktop des applications natives"
    run chroot_run "install -d /usr/share/applications && install -m 0644 /build/components/data/applications/yaor-calc.desktop /build/components/data/applications/yaor-edit.desktop /build/components/data/applications/yaor-monitor.desktop /build/components/data/applications/yaor-view.desktop /usr/share/applications/ && echo 'entrées .desktop natives posées'"
    # Portails (configuration seule) : xdg-desktop-portal utilise le backend
    # wlr pour Screenshot/ScreenCast (screencopy du compositor) et gtk ailleurs.
    log "pose de la configuration des portails (xdg-desktop-portal)"
    run chroot_run "install -d /usr/share/xdg-desktop-portal/portals && install -m 0644 /build/components/data/portals/yaor.portal /usr/share/xdg-desktop-portal/portals/yaor.portal && install -m 0644 /build/components/data/portals/yaor-portals.conf /usr/share/xdg-desktop-portal/yaor-portals.conf && echo 'portails configurés'"
    # Les rôles « launcher », « terminal » et « files » de [clients] sont
    # tenus par les clients YAOR natifs (yaor-spotlight, yaor-terminal,
    # yaor-explorer — ADR-034) ; les clients tiers restants (fuzzel)
    # restent en surcharge : on vérifie les uns et les autres, sinon le
    # bureau aurait des raccourcis/tuiles inertes ou des surcharges cassées.
    run chroot_run "test -x /usr/bin/yaor-slot && test -x /usr/bin/yaor-install && test -x /usr/bin/yaor-compositor && test -x /usr/bin/yaor-panel && test -x /usr/bin/yaor-dock && test -x /usr/bin/yaor-widget && test -x /usr/bin/yaor-desktop && test -x /usr/bin/yaor-explorer && test -x /usr/bin/yaor-spotlight && test -x /usr/bin/yaor-palette && test -x /usr/bin/yaor-terminal && test -x /usr/bin/yaor-settings && test -x /usr/bin/yaor-ctl && test -x /usr/bin/yaor-calc && test -x /usr/bin/yaor-edit && test -x /usr/bin/yaor-monitor && test -x /usr/bin/yaor-view && test -x /usr/bin/yaor-auth && test -x /usr/bin/yaor-polkit-agent && test -x /usr/bin/yaor-keyring && test -x /usr/bin/yaor-lock && test -x /usr/bin/yaor-greeter && test -x /usr/bin/yaor-sessiond && test -f /usr/share/dbus-1/services/org.yaor.keyring.service && test -f /usr/share/terminfo/x/xterm-256color && test -f /usr/share/applications/yaor-files.desktop && test -f /usr/share/applications/yaor-terminal.desktop && test -f /usr/share/applications/yaor-settings.desktop && test -f /usr/share/applications/yaor-calc.desktop && test -f /usr/share/applications/yaor-edit.desktop && test -f /usr/share/applications/yaor-monitor.desktop && test -f /usr/share/applications/yaor-view.desktop && test -f /usr/share/xdg-desktop-portal/portals/yaor.portal && test -f /usr/share/xdg-desktop-portal/yaor-portals.conf && test -x /usr/bin/fuzzel && echo 'composants YAOR installés'"
    # Garde-fou J2 : la section du fichier d'activation D-Bus est sensible
    # à la casse — le parseur (desktop-file partagé avec GLib) attend
    # « [D-BUS Service] » ; « [D-Bus Service] » est silencieusement ignoré
    # (activation impossible : « not provided by any .service files »).
    run chroot_run "grep -q '^.D-BUS Service.' /usr/share/dbus-1/services/org.yaor.keyring.service"
    # Garde-fou de non-régression : Rio (terminal) et Luciole (fichiers)
    # sont retirés du dépôt et de l'image (amendement 20/12/2026 des
    # ADR-031/034) ; leurs rôles `terminal`/`files` sont tenus par les
    # clients natifs yaor-terminal / yaor-explorer. Un résidu dans un
    # rootfs incrémental trahirait une purge incomplète — l'outil de
    # build glslang (prérequis de Rio) ne doit jamais plus revenir.
    run chroot_run "! test -e /usr/bin/rio && ! test -e /usr/bin/luciole && ! test -e /usr/bin/glslangValidator && ! test -e /usr/share/rio && ! test -e /usr/share/luciole && echo 'Rio/Luciole : absents'"
    # Configuration du bureau par défaut (v0.5, REQ-SW-006/015) : la
    # valeur d'usine vit dans l'image (/etc/yaor/desktop.toml) — l'écran
    # profil Classique est la valeur d'usine ; l'utilisateur la surcharge
    # dans ~/.config/yaor/desktop.toml.
    log "pose de la configuration du bureau par défaut (/etc/yaor/desktop.toml)"
    run chroot_run "install -d /etc/yaor && install -m 0644 /build/components/yaor-config/default.toml /etc/yaor/desktop.toml && grep -q 'name = \"classic\"' /etc/yaor/desktop.toml && echo 'config du bureau posée'"
    # Assets réels du bureau (1e) : emblème + fond d'écran décodés au
    # démarrage par yaor-assets (chemins par défaut de desktop.toml).
    # Ils vivent dans la crate yaor-assets (assets/) — /build/components
    # est déjà monté dans le chroot, aucune source doc requise.
    log "pose des assets du bureau (/usr/share/yaor)"
    run chroot_run "install -d /usr/share/yaor && \
        install -m 0644 /build/components/yaor-assets/assets/logo.png /usr/share/yaor/logo.png && \
        install -m 0644 /build/components/yaor-assets/assets/fond_ecran.png /usr/share/yaor/fond_ecran.png && \
        install -m 0644 /build/components/yaor-assets/assets/fond_ecran_sombre.png /usr/share/yaor/fond_ecran_sombre.png && \
        test -s /usr/share/yaor/logo.png && echo 'assets du bureau posés'"
    # Session graphique au démarrage (post-v0.6 « Caméléon ») : une unité
    # systemd lance le compositor après l'autologin (multi-user, logind
    # a créé /run/user/0) — gate par fichier : /etc/yaor/desktop-autostart
    # présent → boot direct sur le bureau (ISO desktop) ; absent → le
    # comportement historique conserve la console (ISO standard : une
    # instance fantôme casserait les bancs QA, deux compositors ne
    # peuvent pas prendre le maître DRM).
    log "pose de la session graphique (unité yaor-session + passe-partout)"
    run chroot_run "cat > /usr/bin/yaor-session <<'EOS'
#!/usr/bin/env bash
# yaor-session — lanceur de la session graphique (unité yaor-session).
# Session du compte desktop yaor (ADR-035 décision A) : le runtime dir
# /run/user/1000 est créé par user-runtime-dir@1000 (tiré par le
# gestionnaire utilisateur user@1000 — linger — et réclamé en Wants=
# par l'unité) ; il peut ne pas être encore créé au moment où l'unité
# démarre — attente courte. La session logind (PAMName=yaor-login →
# pam_systemd, REQ-SW-021) enregistre la session auprès de logind. Le
# compositor tourne tel quel ; en QEMU (pas de GPU hôte) le rendu
# logiciel est requis — détecté par la présence du module virtio_gpu,
# sans toucher à un ordinateur réel (la variable est absente).
if [ -d /sys/module/virtio_gpu ]; then
    export YAOR_SOFTWARE_OK=1
fi
runtime_dir="\${XDG_RUNTIME_DIR:-/run/user/1000}"
i=0
while [ ! -d "\$runtime_dir" ] && [ "\$i" -lt 40 ]; do
    i=\$((\$i+1))
    sleep 0.5
done
export XDG_RUNTIME_DIR="\$runtime_dir"
# Bureau identifiable par les applications (portails, GTK, Flatpak).
export XDG_CURRENT_DESKTOP=YAOR
export XDG_SESSION_DESKTOP=yaor
export XDG_SESSION_TYPE=wayland
# Bus D-Bus de session : les démons de notifications, les portails et les
# contrôles de barre en dépendent. Le gestionnaire utilisateur
# (user@<uid>) le fournit normalement (dbus.service) ; repli : un
# dbus-daemon de session si la socket est absente.
export DBUS_SESSION_BUS_ADDRESS="unix:path=\$runtime_dir/bus"
if [ ! -S "\$runtime_dir/bus" ]; then
    dbus-daemon --session --fork --address="\$DBUS_SESSION_BUS_ADDRESS" >/dev/null 2>&1 || true
fi
# Lot J3 (ADR-035 décision D2) : écran de connexion — le drapeau
# /etc/yaor/greeter pose le mode greeter (YAOR_GREETER=1) : le
# compositor ne lance alors que yaor-greeter (la porte d'entrée de la
# session) au lieu des surfaces du profil. Autologin reste le défaut
# jusqu'à J4 : pas de drapeau = session directe (comportement
# historique). Le succès du greeter pose yaor-greeter-done et réveille
# le compositor (SIGHUP), qui sort du mode et lance le bureau.
if [ -f /etc/yaor/greeter ]; then
    export YAOR_GREETER=1
fi
# Lot J3 : fichiers de session périmés — le done du greeter et le
# trigger de verrouillage d'une session précédente ne doivent pas
# fuiter dans la session naissante.
rm -f "\$runtime_dir/yaor-greeter-done" "\$runtime_dir/yaor-lock-trigger"
# Lot J4 (ADR-036 D4) : cycle de vie du trousseau. Le greeter l'ouvre à la
# connexion (UnlockWithSecret) ; yaor-sessiond le verrouille à la suspension
# et à la fin de session. Démarré ici (et non en unité séparée) : il reprend
# l'environnement de session déjà posé (bus de session) et meurt avec le
# groupe de l'unité — c'est le SIGTERM de systemd qui déclenche le
# verrouillage à la déconnexion.
if [ -x /usr/bin/yaor-sessiond ]; then
    /usr/bin/yaor-sessiond &
fi
exec /usr/bin/yaor-compositor --tty-udev
EOS
chmod 0755 /usr/bin/yaor-session"
    run chroot_run "cat > /etc/systemd/system/yaor-session.service <<'EOS'
[Unit]
Description=YAOR session graphique (compositor + surfaces du profil)
# Session du compte desktop yaor (ADR-035 décision A) : la pile de
# session PAM (PAMName=yaor-login → pam_systemd) enregistre la session
# auprès de logind (REQ-SW-021) et donne au compte son /run/user/1000 ;
# user-runtime-dir@1000 et le gestionnaire utilisateur user@1000
# (systemd --user, décision A : /run/user/1000, bus D-Bus de session,
# audio --global) sont réclamés en garantie, avec ordre — le linger de
# yaor les démarre déjà au boot ; Wants/After rend le résultat
# déterministe même si logind ne les tire pas.
# Le bureau remplace fbcon à l'arrivée du maître DRM ; la console tty1
# (autologin root, ADR-014) reste dessous comme repli en sortie de
# session — root demeure le secours console (ADR-035 décision A).
After=systemd-logind.service user-runtime-dir@1000.service user@1000.service multi-user.target
Wants=user-runtime-dir@1000.service user@1000.service
ConditionPathExists=/etc/yaor/desktop-autostart

[Service]
Type=simple
User=yaor
PAMName=yaor-login
# Siège via seatd (ADR-035 décision A) : la session PAM de l'unité
# (PAMName=yaor-login) n'a pas de VT — donc pas de siège logind ; le
# backend seatd (socket root:seat 0770, yaor dans le groupe seat) est le chemin
# déterministe, déjà éprouvé en v0.3. Le backend logind reste le défaut
# du compositor pour les sessions de connexion (console root, J4).
Environment=YAOR_LIBSEAT_BACKEND=seatd
# HOME : les services système n'en héritent pas ; les clients Wayland lancés
# par le panel exigent un HOME absolu pour résoudre ~/.config et ~/.local.
Environment=HOME=/home/yaor
Environment=XDG_CONFIG_HOME=/home/yaor/.config
Environment=XDG_CACHE_HOME=/home/yaor/.cache
Environment=XDG_DATA_HOME=/home/yaor/.local/share
Environment=XDG_RUNTIME_DIR=/run/user/1000
ExecStart=/usr/bin/yaor-session
Restart=no
StandardOutput=journal
StandardError=journal

[Install]
WantedBy=multi-user.target
EOS
systemctl enable yaor-session.service && echo 'session graphique posée'"
}

# --- Exécution --------------------------------------------------------------
# Invalidation auto (v0.6, étape 1d) : si des sources des composants internes
# (components/) sont plus récentes que le marqueur ch7.yaor-components,
# retirer ce marqueur ainsi que la cascade aval (ch8.initramfs, ch9.iso) pour
# que « build.sh --from 04 » reprenne au bon endroit — sans « sudo rm
# build/stamps/... » à faire à la main avant chaque itération.
invalidate_stale_components() {
    local stamp="$STAMP_DIR/ch7.yaor-components"
    [[ -f "$stamp" ]] || return 0
    # On ne regarde que les sources (rust/toml/lock/config) ; les cibles de
    # compilation (components/target, */target) sont exclues : elles changent
    # à chaque build dev et ne disent rien des sources.
    local newer
    newer="$(find "$COMPONENTS_DIR" -type d -name target -prune -o \
        -type f \( -name '*.rs' -o -name '*.toml' -o -name '*.lock' \) \
        -newer "$stamp" -print -quit 2>/dev/null || true)"
    [[ -n "$newer" ]] || return 0
    log "sources des composants modifiées depuis le dernier build ($newer)"
    rm -f "$stamp" "$STAMP_DIR/ch8.initramfs" "$STAMP_DIR/ch9.iso"
    log "marqueurs invalidés : ch7.yaor-components, ch8.initramfs, ch9.iso (cascade)"
}

run_phase() {
    local p="$1"
    if [[ "$p" == "teardown" ]]; then
        phase_teardown
        return
    fi
    local fn="phase_${p//-/_}"
    declare -F "$fn" >/dev/null || die "phase inconnue : $p"
    [[ "$p" == "yaor-components" ]] && invalidate_stale_components
    if stamp_exists "ch7.$p"; then
        log "phase déjà faite : $p (marqueur ch7.$p)"
        return
    fi
    section "Phase $p"
    "$fn"
    stamp_done "ch7.$p"
    log "phase terminée : $p"
    # Cascade de configuration (incident du 11/12/2026) : une phase système
    # reconstruite (linux-pam, util-linux, systemd…) réinstalle ses fichiers
    # de /etc (pam.d/login d'Arch par ex.) PAR-DESSUS la configuration YAOR
    # copiée par configure-system. Sans invalidation, celle-ci reste marquée
    # « déjà faite » et la config YAOR n'est jamais re-copiée : pam_securetty
    # + securetty vide bloque alors l'autologin (« Permission denied »).
    # On invalide donc configure-system (et l'aval initramfs/ISO) dès qu'une
    # autre phase est réellement reconstruite : la config sera re-copiée à
    # son tour, après les paquets (elle est en fin de liste ALL_PHASES).
    if [[ "$p" != "configure-system" ]]; then
        rm -f "$STAMP_DIR/ch7.configure-system" \
              "$STAMP_DIR/ch8.initramfs" "$STAMP_DIR/ch9.iso"
    fi
}

# Garde-fou : les étapes 02 et 03 doivent être terminées.
for s in binutils1 gcc1 headers glibc libstdcxx; do
    stamp_exists "$s" || die "étape 02 incomplète (marqueur manquant : $s)"
done
stamp_exists "ch6.gcc2" || die "étape 03 incomplète (marqueur manquant : ch6.gcc2)"

# Les montages du chroot doivent être en place avant TOUTE phase (c'est un
# prérequis d'exécution, pas un produit de build : on les (re)pose à chaque
# exécution, même si setup est déjà marquée).
ensure_chroot_mounts

# Invalidation de la configuration : toute modification de config/rootfs
# (terminfo, .desktop natifs, sudoers…) doit re-copier la configuration. Sans
# cette passe, configure-system reste marquée « déjà faite » sur build
# incrémental et les fichiers livrés avec le dépôt n'arrivent jamais dans
# l'image — le garde-fou de yaor-components échouerait alors sur ces mêmes
# fichiers (terminfo xterm-256color, .desktop des apps natives, ADR-034).
if [[ -f "$STAMP_DIR/ch7.configure-system" ]]; then
    newer_cfg="$(find "$CONFIG_DIR/rootfs" -type f \
        -newer "$STAMP_DIR/ch7.configure-system" -print -quit 2>/dev/null || true)"
    if [[ -n "$newer_cfg" ]]; then
        log "config/rootfs modifiée depuis le dernier build ($newer_cfg)"
        rm -f "$STAMP_DIR/ch7.configure-system" \
              "$STAMP_DIR/ch8.initramfs" "$STAMP_DIR/ch9.iso"
        log "marqueurs invalidés : ch7.configure-system, ch8.initramfs, ch9.iso (cascade)"
    fi
fi

# Invalidation du noyau : la modification de config/kernel-live.fragment
# (options noyau — ex. J4/ADR-036 : WireGuard + Bluetooth) doit reconstruire le
# noyau (phase kernel : mrproper + defconfig + fragment + olddefconfig + make).
# Sans cette passe, ch7.kernel reste « déjà fait » et le nouveau fragment ne
# serait jamais pris en compte. Le noyau (bzImage + modules) entre dans
# l'initramfs et l'ISO : on lève aussi ch8/ch9.
if [[ -f "$STAMP_DIR/ch7.kernel" && -f "$CONFIG_DIR/kernel-live.fragment" ]]; then
    newer_frag="$(find "$CONFIG_DIR/kernel-live.fragment" -newer "$STAMP_DIR/ch7.kernel" -print -quit 2>/dev/null || true)"
    if [[ -n "$newer_frag" ]]; then
        log "config/kernel-live.fragment modifiée depuis le dernier build — noyau à reconstruire"
        rm -f "$STAMP_DIR/ch7.kernel" \
              "$STAMP_DIR/ch8.initramfs" "$STAMP_DIR/ch9.iso"
        log "marqueurs invalidés : ch7.kernel, ch8.initramfs, ch9.iso (cascade)"
    fi
fi

# Garde-fou J2 : Linux-PAM 1.7 (meson) installe unix_chkpwd sans le bit
# setuid (voir phase_linux_pam). Si la phase est marquée faite mais que le
# bit manque (image antérieure au correctif), on refait la phase — la
# cascade lève configure-system/initramfs/ISO comme partout ici.
if stamp_exists "ch7.linux-pam" && ! chroot_run "test -u /usr/sbin/unix_chkpwd"; then
    log "unix_chkpwd non setuid — phase linux-pam à refaire"
    rm -f "$STAMP_DIR/ch7.linux-pam"
fi

# Scan-out logiciel (QEMU sans GPU hôte) : le renderer llvmpipe peut ne
# remonter aucune damage bien qu'il ait rendu des éléments ; smithay saute
# alors le commit atomique et l'écran reste figé sur le buffer initial
# (constat 16/12/2026 : bruit de canaux sur virtio-gpu et simpledrm).
# Patch idempotent dans le même moule que celui d'anvil (restauration du
# fichier amont du tarball, puis application) ; s'il vient d'être appliqué,
# les marqueurs aval sont levés pour que la reconstruction le compile (le
# compositor lie smithay par chemin).
sm_d="$(src_dir smithay)"
sm_mod="$sm_d/src/backend/drm/compositor/mod.rs"
if [[ -f "$ROOT/patches/smithay-0.7.0-damage-complete-scanout.patch" && -f "$sm_mod" ]] \
    && ! grep -q "YAOR: aucune damage" "$sm_mod"; then
    log "patch smithay : damage complète du plan primaire (scan-out logiciel)"
    sm_tmp="$(mktemp -d)"
    tar -xzf "$(source_archive smithay)" -C "$sm_tmp" \
        smithay-0.7.0/src/backend/drm/compositor/mod.rs
    cp "$sm_tmp/smithay-0.7.0/src/backend/drm/compositor/mod.rs" "$sm_mod"
    rm -rf "$sm_tmp"
    patch -p1 -d "$sm_d" -i "$ROOT/patches/smithay-0.7.0-damage-complete-scanout.patch"
    rm -f "$STAMP_DIR/ch7.yaor-components" \
          "$STAMP_DIR/ch8.initramfs" "$STAMP_DIR/ch9.iso"
    log "marqueurs invalidés : ch7.yaor-components, ch8.initramfs, ch9.iso (cascade)"
fi

# Déverrouillage forcé du verrou de session (lot J3) : le protocole
# ext-session-lock n'a pas de déverrouillage côté serveur — seule la
# requête `unlock_and_destroy` du client nettoie `locked_outputs`. Le
# compositor déverrouille de force (raccourci d'urgence, client de
# verrou mort) : sans l'oubli smithay, le verrou suivant échouerait sur
# « Output is already locked » pour chaque sortie. Patch idempotent
# dans le même moule (restauration du fichier amont du tarball, puis
# application) ; marqueurs aval levés pour que la reconstruction
# compile le patch.
sm_sl_mod="$sm_d/src/wayland/session_lock/mod.rs"
if [[ -f "$ROOT/patches/smithay-0.7.0-session-lock-force-unlock.patch" && -f "$sm_sl_mod" ]] \
    && ! grep -q "forget_locked_outputs" "$sm_sl_mod"; then
    log "patch smithay : déverrouillage forcé du verrou de session (lot J3)"
    sm_tmp="$(mktemp -d)"
    tar -xzf "$(source_archive smithay)" -C "$sm_tmp" \
        smithay-0.7.0/src/wayland/session_lock/mod.rs
    cp "$sm_tmp/smithay-0.7.0/src/wayland/session_lock/mod.rs" "$sm_sl_mod"
    rm -rf "$sm_tmp"
    patch -p1 -d "$sm_d" -i "$ROOT/patches/smithay-0.7.0-session-lock-force-unlock.patch"
    rm -f "$STAMP_DIR/ch7.yaor-components" \
          "$STAMP_DIR/ch8.initramfs" "$STAMP_DIR/ch9.iso"
    log "marqueurs invalidés : ch7.yaor-components, ch8.initramfs, ch9.iso (cascade)"
fi

if (($# == 0)); then
    for p in "${ALL_PHASES[@]}"; do run_phase "$p"; done
else
    for p in "$@"; do run_phase "$p"; done
fi

log "Terminé. Les montages de $LFS restent en place : 'sudo $0 teardown' pour les retirer."
