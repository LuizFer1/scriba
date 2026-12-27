#!/bin/sh
# Compila o Scriba e monta o tarball do Linux em target/dist (ou no diretório
# dado):
#
#   packaging/linux/package.sh [destino]
#
# SCRIBA_BIN aponta um executável já compilado.
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
out=${1:-"$root/target/dist"}
mkdir -p "$out"
out=$(CDPATH= cd -- "$out" && pwd)

binary=${SCRIBA_BIN:-}
if [ -z "$binary" ]; then
    (cd "$root" && cargo build --release --locked -p scriba-app)
    binary=${CARGO_TARGET_DIR:-"$root/target"}/release/scriba
fi
version=$("$binary" --version | tr -d '\r' | sed -n 's/^scriba //p')
[ -n "$version" ] || {
    echo "não foi possível ler a versão de $binary" >&2
    exit 1
}

name=scriba-$version-linux-x64
stage=$out/stage/$name
rm -rf "$stage"
mkdir -p "$stage/bin" "$stage/share/applications" \
    "$stage/share/icons/hicolor/scalable/apps"
cp "$binary" "$stage/bin/scriba"
chmod 755 "$stage/bin/scriba"
cp "$root/packaging/linux/scriba.desktop" "$stage/share/applications/"
cp "$root/packaging/icon/scriba.svg" "$stage/share/icons/hicolor/scalable/apps/"
for size in 48 128 256; do
    mkdir -p "$stage/share/icons/hicolor/${size}x$size/apps"
    cp "$root/packaging/icon/scriba-$size.png" \
        "$stage/share/icons/hicolor/${size}x$size/apps/scriba.png"
done
cp "$root/packaging/linux/install.sh" "$root/packaging/linux/uninstall.sh" \
    "$root/LICENSE" "$root/THIRD-PARTY-NOTICES.txt" "$stage/"
chmod 755 "$stage/install.sh" "$stage/uninstall.sh"
printf '%s\n' "$version" >"$stage/VERSION"

tar -C "$out/stage" -czf "$out/$name.tar.gz" "$name"
echo "$out/$name.tar.gz"
