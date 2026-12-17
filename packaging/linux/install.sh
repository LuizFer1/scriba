#!/bin/sh
# Instala o Scriba para o usuário atual, em ~/.local (D25). Rode de dentro da
# pasta extraída do pacote. PREFIX troca o destino.
set -eu

set_default=0
case "${1:-}" in
    '') ;;
    --set-default) set_default=1 ;;
    *) echo "uso: install.sh [--set-default]" >&2; exit 2 ;;
esac

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
prefix=${PREFIX:-"$HOME/.local"}

install -d "$prefix/bin" "$prefix/share/applications" "$prefix/share/scriba"
# Copia ao lado e renomeia: funciona com o Scriba aberto.
install -m 755 "$here/bin/scriba" "$prefix/bin/scriba.new"
mv -f "$prefix/bin/scriba.new" "$prefix/bin/scriba"

for icon in "$here"/share/icons/hicolor/*/apps/scriba.*; do
    relative=${icon#"$here"/}
    install -D -m 644 "$icon" "$prefix/$relative"
done

# O caminho completo: ~/.local/bin nem sempre está no PATH da sessão gráfica.
sed "s|^Exec=scriba |Exec=\"$prefix/bin/scriba\" |" \
    "$here/share/applications/scriba.desktop" >"$prefix/share/applications/scriba.desktop"

install -m 644 "$here/LICENSE" "$prefix/share/scriba/LICENSE"
install -m 755 "$here/uninstall.sh" "$prefix/share/scriba/uninstall.sh"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$prefix/share/applications" || true
fi
# Os links scriba:// abrem o Scriba (D9).
if command -v xdg-mime >/dev/null 2>&1; then
    xdg-mime default scriba.desktop x-scheme-handler/scriba || true
fi
# Padrão para .md: só com --set-default; antes, guarda o atual para o uninstall.sh.
if [ "$set_default" = 1 ]; then
    if command -v xdg-mime >/dev/null 2>&1; then
        previous=$(xdg-mime query default text/markdown || true)
        [ "$previous" = scriba.desktop ] || printf '%s\n' "$previous" >"$prefix/share/scriba/previous-default"
        xdg-mime default scriba.desktop text/markdown || true
        xdg-mime default scriba.desktop text/x-markdown || true
    else
        echo "xdg-mime não encontrado: o padrão dos .md não foi trocado." >&2
    fi
else
    echo "Para abrir os .md no Scriba, rode: sh install.sh --set-default"
fi
echo "Scriba instalado em $prefix. Para remover: $prefix/share/scriba/uninstall.sh"
