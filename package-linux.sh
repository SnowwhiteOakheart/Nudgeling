#!/usr/bin/env bash
# Builds the program for Linux users into dist/nudgeling-<version>-linux-<machine>.tar.gz, as package.ps1 does for Windows.
# Needs cargo and what building the workspace needs (a C compiler, ALSA headers).
# Usage: ./package-linux.sh [--out FOLDER] [-j N]
# The build goes to daemon/target/package, or to CARGO_TARGET_DIR if that is set.
set -euo pipefail

root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
out=$root/dist
jobs=()
while [ $# -gt 0 ]; do
    case $1 in
        --out) out=$2; shift 2 ;;
        -j) jobs=(-j "$2"); shift 2 ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
done
# Figures to put in, if their licence allows it.
avatars=(snowwhite_oakheart finn_flinkfuss nia_quill lyra_sternenhain leo_winter)
programs=(nudgeling nudgeling-stage nudgeling-setup)

# Compilers write the paths of the sources into the program, and with them the name of the user account. They become
# neutral here, in a folder of its own, so that this build and the others do not throw away each other's results.
target=${CARGO_TARGET_DIR:-$root/daemon/target/package}
cargo_home=${CARGO_HOME:-$HOME/.cargo}
sysroot=$(rustc --print sysroot)
machine=$(rustc -vV | sed -n 's/^host: //p')
# The later of two matching prefixes counts, so the home folder comes first.
flags=(-Cstrip=symbols)
maps=()
for pair in "$HOME=home" "$cargo_home=cargo" "$sysroot=rust" "$root=nudgeling" "$target=target"; do
    flags+=("--remap-path-prefix=$pair")
    maps+=("-ffile-prefix-map=$pair")
done
(
    CARGO_ENCODED_RUSTFLAGS=$(IFS=$'\x1f'; echo "${flags[*]}")
    export CARGO_ENCODED_RUSTFLAGS
    export CFLAGS="${CFLAGS:-} ${maps[*]}" CXXFLAGS="${CXXFLAGS:-} ${maps[*]}"
    cargo build --release --locked "${jobs[@]}" --target "$machine" --target-dir "$target" \
        --manifest-path "$root/daemon/Cargo.toml" -p nudgeling-daemon -p nudgeling-stage -p nudgeling-setup \
        --bin nudgeling --bin nudgeling-stage --bin nudgeling-setup --features nudgeling-stage/shipped
)
built=$target/$machine/release
# Whoever gets the program does not learn who built it.
for name in "${programs[@]}"; do
    if grep -qaF -- "$HOME/" "$built/$name"; then echo "$name names the user account" >&2; exit 1; fi
done

version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' "$root/daemon/Cargo.toml")
full=nudgeling-$version-linux-${machine%%-*}
staging=$(mktemp -d)
trap 'rm -rf -- "$staging"' EXIT
folder=$staging/$full
mkdir -p "$folder/avatars"
for name in "${programs[@]}"; do install -m 755 "$built/$name" "$folder/$name"; done
install -m 755 "$root/packaging/linux/add-to-menu.sh" "$folder/"
install -m 644 "$root/LICENSE" "$root/packaging/linux/nudgeling.desktop" "$root/daemon/assets/nudgeling.png" "$folder/"
install -m 644 "$root/avatars/README.md" "$folder/avatars/"
for figure in "${avatars[@]}"; do
    [ -f "$root/avatars/$figure.vrm" ] || { echo "no figure at avatars/$figure.vrm" >&2; exit 1; }
    install -m 644 "$root/avatars/$figure.vrm" "$folder/avatars/"
done
# From daemon/, where cargo finds the workspace.
(cd "$root/daemon" && cargo run -q --release --locked "${jobs[@]}" --target-dir "$target" \
    -p nudgeling-setup --example licences -- "$folder/THIRD-PARTY.txt" "$machine")

mkdir -p "$out"
# Without the names of the account that packed it.
tar -C "$staging" --owner=0 --group=0 --numeric-owner -czf "$out/$full.tar.gz" "$full"
echo "Done: $out/$full.tar.gz"
