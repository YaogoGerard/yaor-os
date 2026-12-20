#!/usr/bin/env bash
# 01_download.sh — télécharge les sources du manifeste et vérifie leur SHA-256.
#
# Le manifeste (sources/manifest.tsv) liste, séparés par tabulation :
#     groupe, nom, version, url, sha256, fichier
# La colonne « fichier » (optionnelle) impose le nom local de l'archive ; laissée
# vide, c'est le nom de base de l'URL qui est retenu. Un champ sha256 « - »
# demande à épingler l'empreinte : le script affiche la valeur calculée au lieu
# d'échouer (utile lors de l'ajout d'un paquet).
#
# Les archives manquantes sont téléchargées EN PARALLÈLE (JOBS connexions, 8 par
# défaut) : les miroirs limitent souvent le débit d'une connexion unique, et le
# parallélisme augmente fortement le débit agrégé. La vérification des empreintes
# reste séquentielle (rapide).
#
# Les composants Rust (groupe « rust ») voient leurs dépendances cargo figées ici
# (section 3) : « cargo vendor » remplit le cache de build pour un build
# hors-ligne dans le chroot (ADR-018 et ADR-019).

set -euo pipefail
STEP=01_download
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib/common.sh"

MANIFEST="$SOURCES_DIR/manifest.tsv"
[[ -f "$MANIFEST" ]] || die "manifeste introuvable : $MANIFEST"

need_cmd sha256sum
mkdir -p "$SOURCES_DIR"

JOBS="${JOBS:-8}"

# Miroir GNU optionnel. Le manifeste référence les URL canoniques (ftp.gnu.org) ;
# définir GNU_MIRROR accélère le téléchargement sans changer les empreintes :
#   GNU_MIRROR=https://mirrors.kernel.org/gnu ./scripts/01_download.sh
GNU_MIRROR="${GNU_MIRROR:-}"

if command -v curl >/dev/null 2>&1; then
    fetch() { curl -fL -sS --retry 3 --retry-delay 2 -C - -o "$2" "$1"; }
elif command -v wget >/dev/null 2>&1; then
    fetch() { wget -q --show-progress -c -O "$2" "$1"; }
else
    die "ni curl ni wget disponibles"
fi

resolve_url() {
    local url="$1"
    if [[ -n "$GNU_MIRROR" && "$url" == https://ftp.gnu.org/gnu/* ]]; then
        printf '%s%s\n' "${GNU_MIRROR%/}" "${url#https://ftp.gnu.org/gnu}"
    else
        printf '%s\n' "$url"
    fi
}

# --- 1) Téléchargement parallèle des archives manquantes --------------------
#
# Les champs (url, fichier, nom) ne contiennent pas d'espace ; le tabulateur et
# l'espace servent donc tous deux de séparateur pour xargs.

dl_list="$(mktemp)"
dl_worker=""
trap 'rm -f "$dl_list" "$dl_worker"' EXIT

while IFS=$'\t' read -r group name version url expected fname; do
    [[ -z "$name" || "$group" == "groupe" || "$group" == \#* ]] && continue
    file="$SOURCES_DIR/${fname:-$(basename "$url")}"
    [[ -f "$file" ]] && continue
    printf '%s\t%s\t%s\n' "$(resolve_url "$url")" "$file" "$name" >> "$dl_list"
done < "$MANIFEST"

if [[ -s "$dl_list" ]]; then
    # curl/wget de secours selon l'outil disponible.
    if command -v curl >/dev/null 2>&1; then
        worker_fetch='curl -fL -sS --retry 8 --retry-all-errors --retry-delay 3 -C - -o "$part" "$url"'
    else
        worker_fetch='wget -q -c -O "$part" "$url"'
    fi

    dl_worker="$(mktemp)"
    cat > "$dl_worker" <<HELPER
#!/usr/bin/env bash
set -u
url="\$1"; file="\$2"; name="\$3"; part="\$file.part"
if $worker_fetch; then
    mv -f "\$part" "\$file" && { echo "OK   \$name"; exit 0; }
fi
echo "ÉCHEC \$name (\$url)" >&2
exit 1
HELPER
    chmod +x "$dl_worker"

    section "Téléchargement parallèle ($(wc -l < "$dl_list") archive(s), $JOBS connexions)"
    # shellcheck disable=SC2016
    xargs -P "$JOBS" -n3 "$dl_worker" < "$dl_list" || die "un ou plusieurs téléchargements ont échoué"
fi

# --- 2) Vérification séquentielle des empreintes ----------------------------

section "Vérification des sources"

fail=0
count=0
while IFS=$'\t' read -r group name version url expected fname; do
    [[ -z "$name" || "$group" == "groupe" || "$group" == \#* ]] && continue
    count=$((count + 1))

    file="$SOURCES_DIR/${fname:-$(basename "$url")}"
    log "--- $name $version ($group) ---"

    if [[ ! -f "$file" ]]; then
        src="$(resolve_url "$url")"
        log "téléchargement : $src"
        fetch "$src" "$file.part" || die "échec du téléchargement de $name"
        mv "$file.part" "$file"
    fi

    actual="$(sha256sum "$file" | cut -d' ' -f1)"
    if [[ "$expected" == "-" ]]; then
        log "À ÉPINGLER dans manifest.tsv : $actual  ($name)"
    elif [[ "$actual" != "$expected" ]]; then
        log "SOMME INVALIDE pour $name"
        log "  attendu : $expected"
        log "  obtenu  : $actual"
        fail=1
    else
        log "OK : $name"
    fi
done < "$MANIFEST"

((count > 0)) || die "aucune entrée lue dans $MANIFEST"
((fail == 0)) || die "une ou plusieurs archives sont invalides"
log "Terminé : $count archive(s) vérifiée(s)."

# --- 3) Vendoring des dépendances cargo -------------------------------------
#
# Le build Rust du chroot est hors-ligne (ADR-018) : les dépendances sont figées
# ici. « cargo vendor » remplit build/work/<source>/vendor/ à partir des
# Cargo.lock épinglés, et la configuration de remplacement est ajoutée à
# <source>/.cargo/config.toml. L'arbre vendu vit dans le cache de build
# (build/work/), jamais dans le dépôt ; sources/ ne contient que les archives.

if awk -F'\t' '$1 == "rust" { found = 1 } END { exit !found }' "$MANIFEST"; then
    need_cmd cargo
fi

while IFS=$'\t' read -r group name version url expected fname; do
    [[ -z "$name" || "$group" == "groupe" || "$group" == \#* ]] && continue
    [[ "$group" == "rust" ]] || continue

    srcdir="$(src_dir "$name")"
    cfg="$srcdir/.cargo/config.toml"

    if [[ -f "$cfg" ]] && grep -q 'vendored-sources' "$cfg"; then
        log "dépendances déjà vendues : $name"
        continue
    fi

    section "Vendoring $name ($version)"
    # « cargo vendor » imprime sur sa sortie standard la configuration de
    # remplacement complète : crates.io ET les dépendances git épinglées
    # (ashell dépend d'iced_layershell épinglé). Recopier cette sortie est la seule
    # façon de rendre un arbre à dépendance git compilable hors-ligne ;
    # l'ancien bloc écrit à la main ne couvrait que crates.io.
    vendor_cfg="$( cd "$srcdir" && cargo vendor --versioned-dirs vendor )" \
        || die "cargo vendor : échec pour $name"
    # Toutes les sources n'ont pas de dossier .cargo/ (findutils, par exemple).
    mkdir -p "$(dirname "$cfg")"
    # Une config amont peut ne pas finir par un saut de ligne : sans ce
    # garde-fou, la section générée se collerait au dernier « ] » et le TOML
    # deviendrait invalide.
    if [[ -s "$cfg" && -n "$(tail -c 1 "$cfg")" ]]; then
        printf '\n' >> "$cfg"
    fi
    printf '%s\n' "$vendor_cfg" >> "$cfg"
    log "dépendances vendues : $name"
done < "$MANIFEST"

# --- 4) Dépendances des composants internes (workspace components/) ---------
#
# Le Cargo.lock de components/ (compositor + clients + apps natives) tire des
# crates absentes du Cargo.lock de Smithay : ab_glyph (yaor-terminal),
# hayro/hayro-syntax (yaor-apps), etc. components/.cargo/config.toml redirige
# crates.io vers le dossier vendor de l'arbre Smithay : elles doivent donc y
# être vendues aussi, avec --no-delete pour conserver les crates de Smithay.
# La commande est lancée depuis $BUILD_DIR (hors du dépôt) pour ne pas relire
# components/.cargo/config.toml, qui pointe précisément sur ce dossier vendor.
if [[ -f "$COMPONENTS_DIR/Cargo.toml" && -f "$COMPONENTS_DIR/Cargo.lock" ]]; then
    section "Vendoring des composants internes YAOR (components/Cargo.lock)"
    vendor_dir="$BUILD_DIR/work/smithay-0.7.0/vendor"
    mkdir -p "$vendor_dir"
    if ( cd "$BUILD_DIR" && cargo vendor --locked --no-delete --versioned-dirs \
        --manifest-path "$COMPONENTS_DIR/Cargo.toml" "$vendor_dir" ) >/dev/null; then
        log "dépendances des composants vendues dans $vendor_dir"
    else
        # Le Cargo.lock ne couvre pas encore le manifeste du workspace
        # (nouvelles dépendances ajoutées — ex. zbus/zvariant pour yaor-auth,
        # lot J0). Résolution réseau ici UNIQUEMENT : cargo met le lock à jour
        # au minimum (les versions déjà épinglées sont conservées, seules les
        # crates manquantes sont résolues), puis l'arbre est vendu. Les
        # exécutions suivantes repartent sur --locked (build hors-ligne,
        # ADR-016/018). Lancé depuis $BUILD_DIR pour ne pas relire
        # components/.cargo/config.toml (remplacement vendored circulaire).
        log "Cargo.lock en retard sur le manifeste : résolution des dépendances manquantes (réseau, unique fois par ajout)"
        ( cd "$BUILD_DIR" && cargo vendor --no-delete --versioned-dirs \
            --manifest-path "$COMPONENTS_DIR/Cargo.toml" "$vendor_dir" ) >/dev/null \
            || die "cargo vendor : échec pour components/ (Cargo.lock ou accès crates.io)"
        log "Cargo.lock mis à jour ; dépendances des composants vendues dans $vendor_dir"
    fi
fi
