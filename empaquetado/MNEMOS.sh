#!/bin/sh
# Abre la AppImage de MNEMOS que está en la misma carpeta que este archivo,
# esté donde esté montado el disco. Uso: sh MNEMOS.sh
dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd) || exit 1

# La AppImage se compila en Ubuntu 24.04 y necesita glibc 2.39 o posterior.
# Con una más antigua no arranca y el error del sistema no se entiende: se
# avisa en español. Si no se puede saber la versión, se intenta abrir igual.
glibc=$(getconf GNU_LIBC_VERSION 2>/dev/null | sed -n 's/^glibc \([0-9][0-9]*\.[0-9][0-9]*\).*/\1/p')
if [ -n "$glibc" ]; then
  mayor=${glibc%%.*}
  menor=${glibc#*.}
  if [ "$mayor" -lt 2 ] || { [ "$mayor" -eq 2 ] && [ "$menor" -lt 39 ]; }; then
    aviso="MNEMOS necesita un Linux de 2024 o posterior (glibc 2.39 o más nueva), como Ubuntu 24.04, Debian 13, Fedora 40 o Linux Mint 22. Este equipo tiene glibc $glibc y MNEMOS no puede abrirse en él."
    echo "$aviso" >&2
    # Si se abrió con doble clic no hay terminal donde leerlo.
    if ! [ -t 2 ] && command -v notify-send >/dev/null 2>&1; then
      notify-send "MNEMOS no puede abrirse" "$aviso" 2>/dev/null
    fi
    exit 1
  fi
fi

exec "$dir/MNEMOS-linux.AppImage" "$@"
