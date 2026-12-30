#!/bin/sh
# Pacotes de sistema (Debian/Ubuntu) para compilar e testar o Scriba. Usado pelo
# CI e pelo release; o README aponta para cá.
#
# fontconfig, freetype, wayland, xcb e xkbcommon são do GPUI; Vulkan com o
# lavapipe (mesa-vulkan-drivers) dá um adaptador por software onde não há GPU.
# A ALSA (libasound2-dev) é do áudio; o CMake compila o motor de transcrição.
set -eu

sudo=""
[ "$(id -u)" -eq 0 ] || sudo=sudo
$sudo apt-get update
$sudo apt-get install -y --no-install-recommends \
    build-essential clang cmake pkg-config \
    libfontconfig-dev libfreetype-dev \
    libwayland-dev libx11-xcb-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev \
    libzstd-dev libasound2-dev \
    libvulkan1 mesa-vulkan-drivers
