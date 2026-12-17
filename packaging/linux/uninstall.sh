#!/bin/sh
# Remove o que install.sh pôs em ~/.local. As configurações e as notas ficam.
set -eu

prefix=${PREFIX:-"$HOME/.local"}
autostart=${XDG_CONFIG_HOME:-"$HOME/.config"}/autostart/Scriba.desktop

# "Iniciar com o sistema": só o que aponta para esta instalação.
if [ -f "$autostart" ] && grep -qF "$prefix/bin/scriba" "$autostart"; then
    rm -f "$autostart"
fi
# Se o padrão dos .md ainda é o Scriba, devolve o anterior guardado pelo install.sh.
previous=
if [ -f "$prefix/share/scriba/previous-default" ]; then
    previous=$(cat "$prefix/share/scriba/previous-default")
fi
current=
if command -v xdg-mime >/dev/null 2>&1; then
    current=$(xdg-mime query default text/markdown || true)
else
    echo "xdg-mime não encontrado: só o mimeapps.list será limpo." >&2
fi
# Some do mimeapps.list o que cita o Scriba (links scriba:// e .md).
mimeapps=${XDG_CONFIG_HOME:-"$HOME/.config"}/mimeapps.list
if [ -f "$mimeapps" ]; then
    sed -i -e 's/\([=;]\)scriba\.desktop;\{0,1\}/\1/g' -e '/^[^=]*=$/d' "$mimeapps"
fi
if [ "$current" = scriba.desktop ] && [ -n "$previous" ]; then
    xdg-mime default "$previous" text/markdown text/x-markdown || true
fi
rm -f "$prefix/bin/scriba" "$prefix/bin/scriba.new" "$prefix/bin/scriba.old" \
    "$prefix/bin/scriba.failed" "$prefix/share/applications/scriba.desktop"
rm -f "$prefix"/share/icons/hicolor/*/apps/scriba.png \
    "$prefix"/share/icons/hicolor/scalable/apps/scriba.svg
# Só o que se refaz mora no cache: a pasta inteira, para uma versão atualizada
# sozinha não deixar nela o que este script não conhece.
rm -rf "${XDG_CACHE_HOME:-"$HOME/.cache"}/scriba" "$prefix/share/scriba"
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$prefix/share/applications" || true
fi
echo "Scriba removido de $prefix."
