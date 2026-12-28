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
printf 'notices\n' >"$pkg/THIRD-PARTY-NOTICES.txt"
cp "$src/install.sh" "$src/uninstall.sh" "$pkg/"

# Stubs: xdg-mime guarda os padrões em mimeapps.list; update-desktop-database não faz nada.
mkdir "$tmp/stubs"
cat >"$tmp/stubs/xdg-mime" <<'STUB'
#!/bin/sh
list=$XDG_CONFIG_HOME/mimeapps.list
touch "$list"
case "$1" in
    query) grep "^$3=" "$list" | head -n 1 | cut -d= -f2- ;;
    default) app=$2; shift 2
        for type in "$@"; do
            grep -v "^$type=" "$list" >"$list.new" || true
            printf '%s=%s\n' "$type" "$app" >>"$list.new"
            mv "$list.new" "$list"
        done ;;
esac
STUB
printf '#!/bin/sh\n' >"$tmp/stubs/update-desktop-database"
# O ldconfig lista o que o teste disser que o sistema tem.
cat >"$tmp/stubs/ldconfig" <<'STUB'
#!/bin/sh
printf '\t%s (libc6,x86-64) => /usr/lib/%s\n' "$FAKE_LIB" "$FAKE_LIB"
STUB
export FAKE_LIB=libasound.so.2
chmod +x "$tmp/stubs/"*
export PATH=$tmp/stubs:$PATH
printf 'text/markdown=other.desktop\n' >"$XDG_CONFIG_HOME/mimeapps.list"

fail() { echo "FALHOU: $1" >&2; exit 1; }

FAKE_LIB=libc.so.6 sh "$pkg/install.sh" >/dev/null 2>"$tmp/warning" || fail "sem a libasound o install falhou"
grep -qF 'libasound.so.2' "$tmp/warning" && grep -qF 'libasound2' "$tmp/warning" || fail "libasound ausente sem aviso"
sh "$pkg/install.sh" >/dev/null 2>"$tmp/warning"
if grep -qF 'libasound' "$tmp/warning"; then fail "aviso com a libasound presente"; fi

sh "$pkg/install.sh" --set-default
[ -f "$PREFIX/share/scriba/THIRD-PARTY-NOTICES.txt" ] || fail "avisos de licença não instalados"
desktop=$PREFIX/share/applications/scriba.desktop
grep -qF "Exec=\"$PREFIX/bin/scriba\" %u" "$desktop" || fail "Exec sem o caminho completo"
grep -qF 'MimeType=text/markdown;text/x-markdown;x-scheme-handler/scriba;' "$desktop" || fail "MimeType incompleto"
[ "$(cat "$PREFIX/share/scriba/previous-default")" = other.desktop ] || fail "previous-default não guardado"
[ "$(xdg-mime query default text/x-markdown)" = scriba.desktop ] || fail "padrão não trocado"
[ -x "$PREFIX/bin/scriba" ] || fail "bin/scriba não instalado"

sh "$PREFIX/share/scriba/uninstall.sh"
for type in text/markdown text/x-markdown; do
    [ "$(xdg-mime query default $type)" = other.desktop ] || fail "padrão de $type não devolvido"
done
left=$(find "$PREFIX" -type f)
[ -z "$left" ] || fail "sobrou depois do uninstall: $left"
if [ -f "$XDG_CONFIG_HOME/mimeapps.list" ] && grep -q 'scriba\.desktop' "$XDG_CONFIG_HOME/mimeapps.list"; then
    fail "mimeapps.list ainda cita scriba.desktop"
fi
echo "test-install.sh: ok"
