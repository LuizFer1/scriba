#!/bin/sh
# Testa install.sh e uninstall.sh num pacote falso, com PREFIX e XDG_* temporários.
set -eu

src=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
for script in "$src"/*.sh; do sh -n "$script"; done

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
pkg=$tmp/pkg
export PREFIX=$tmp/prefix XDG_CONFIG_HOME=$tmp/config XDG_DATA_HOME=$tmp/data XDG_CACHE_HOME=$tmp/cache
mkdir -p "$pkg/bin" "$pkg/share/icons/hicolor/48x48/apps" "$pkg/share/applications" "$PREFIX" "$XDG_CONFIG_HOME"
printf '#!/bin/sh\n' >"$pkg/bin/scriba"
printf 'png' >"$pkg/share/icons/hicolor/48x48/apps/scriba.png"
cp "$src/scriba.desktop" "$pkg/share/applications/"
printf 'license\n' >"$pkg/LICENSE"
cp "$src/install.sh" "$src/uninstall.sh" "$pkg/"

fail() { echo "FALHOU: $1" >&2; exit 1; }

sh "$pkg/install.sh" --set-default
desktop=$PREFIX/share/applications/scriba.desktop
grep -qF "Exec=\"$PREFIX/bin/scriba\" %u" "$desktop" || fail "Exec sem o caminho completo"
grep -qF 'MimeType=text/markdown;text/x-markdown;x-scheme-handler/scriba;' "$desktop" || fail "MimeType incompleto"
[ -x "$PREFIX/bin/scriba" ] || fail "bin/scriba não instalado"

sh "$PREFIX/share/scriba/uninstall.sh"
left=$(find "$PREFIX" -type f)
[ -z "$left" ] || fail "sobrou depois do uninstall: $left"
if [ -f "$XDG_CONFIG_HOME/mimeapps.list" ] && grep -q 'scriba\.desktop' "$XDG_CONFIG_HOME/mimeapps.list"; then
    fail "mimeapps.list ainda cita scriba.desktop"
fi
echo "test-install.sh: ok"
