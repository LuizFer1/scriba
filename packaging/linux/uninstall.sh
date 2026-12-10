#!/bin/sh
# Remove o que install.sh pôs em ~/.local. As configurações e as notas ficam.
set -eu

prefix=${PREFIX:-"$HOME/.local"}
autostart=${XDG_CONFIG_HOME:-"$HOME/.config"}/autostart/Scriba.desktop

# "Iniciar com o sistema": só o que aponta para esta instalação.
if [ -f "$autostart" ] && grep -qF "$prefix/bin/scriba" "$autostart"; then
    rm -f "$autostart"
fi
rm -f "$prefix/bin/scriba" "$prefix/bin/scriba.new" "$prefix/bin/scriba.old" \
    "$prefix/bin/scriba.failed" "$prefix/share/applications/scriba.desktop"
rm -f "$prefix"/share/icons/hicolor/*/apps/scriba.png \
    "$prefix"/share/icons/hicolor/scalable/apps/scriba.svg
cache=${XDG_CACHE_HOME:-"$HOME/.cache"}/scriba
rm -rf "$cache/update" "$cache/index" "$prefix/share/scriba"
echo "Scriba removido de $prefix."
