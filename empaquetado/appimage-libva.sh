#!/usr/bin/env bash
# Aparta la libva de la AppImage para que MNEMOS use la del sistema y pueda
# decodificar vídeo por hardware (ver apps/desktop/src-tauri/src/entorno_linux.rs).
#
# La libva que va dentro es la de la distribución donde se monta la AppImage
# (Ubuntu 24.04) y puede ser más vieja que los drivers VA del sistema; con la
# de Ubuntu 22.04 fallaba («iHD_drv_video.so has no function
# __vaDriverInit_1_0»). Por eso sale de usr/lib. No se borra: la libavcodec
# que decodifica por software la necesita para cargar, y en equipos sin libva
# la app la busca en usr/lib/libva-respaldo.
#
# De paso, ya que se rehace, puede meter las traducciones de WebKitGTK (el
# menú contextual de los campos de texto). El WebKit de la AppImage busca las
# suyas en la ruta relativa «././/share/locale» y AppRun arranca desde
# $APPDIR/usr, así que solo mira usr/share/locale de dentro de la AppImage,
# nunca las del sistema: sin el archivo, el menú sale en inglés.
#
# Uso: empaquetado/appimage-libva.sh MNEMOS.AppImage [WebKitGTK-es.mo]
# Necesita squashfs-tools y patchelf. Rehace la AppImage en su sitio con el
# mismo arranque (runtime), compresión y tamaño de bloque que la original.
set -euo pipefail

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
  echo "Uso: $0 MNEMOS.AppImage [WebKitGTK-es.mo]" >&2
  exit 2
fi
appimage=$(realpath "$1")
traduccion=${2:-}
if [ -n "$traduccion" ] && [ ! -s "$traduccion" ]; then
  echo "No existe la traducción de WebKitGTK: $traduccion" >&2
  exit 1
fi
trabajo=$(mktemp -d)
trap 'rm -rf "$trabajo"' EXIT

offset=$("$appimage" --appimage-offset)
datos=$(unsquashfs -s -o "$offset" "$appimage")
compresion=$(awk '/^Compression /{print $2}' <<<"$datos")
bloque=$(awk '/^Block size /{print $3}' <<<"$datos")
if [ -z "$compresion" ] || [ -z "$bloque" ]; then
  echo "No se pudo leer la compresión o el tamaño de bloque de la AppImage" >&2
  exit 1
fi
echo "AppImage: arranque de $offset bytes, $compresion, bloques de $bloque"

unsquashfs -q -n -o "$offset" -d "$trabajo/raiz" "$appimage"

lib="$trabajo/raiz/usr/lib"
respaldo="$lib/libva-respaldo"
mkdir "$respaldo"
mapfile -t librerias < <(find "$lib" -maxdepth 1 \( -name 'libva.so*' -o -name 'libva-*.so*' \))
if [ "${#librerias[@]}" -eq 0 ] || [ ! -e "$lib/libva.so.2" ]; then
  echo "La AppImage no lleva libva.so.2 en usr/lib: revisa el empaquetado"
  exit 1
fi
for libreria in "${librerias[@]}"; do
  mv "$libreria" "$respaldo/"
  echo "apartada: usr/lib/libva-respaldo/$(basename "$libreria")"
done
# Que se encuentren entre sí y sigan viendo el resto de usr/lib.
for libreria in "$respaldo"/*; do
  [ -L "$libreria" ] || patchelf --set-rpath '$ORIGIN:$ORIGIN/..' "$libreria"
done

if [ -n "$traduccion" ]; then
  # El nombre es el que pide webkit2gtk 4.1, venga de donde venga el archivo.
  destino=usr/share/locale/es/LC_MESSAGES/WebKitGTK-4.1.mo
  install -D -m 644 "$traduccion" "$trabajo/raiz/$destino"
  echo "añadida: $destino"
fi

mksquashfs "$trabajo/raiz" "$trabajo/raiz.squashfs" -root-owned -noappend \
  -comp "$compresion" -b "$bloque" -quiet
head -c "$offset" "$appimage" > "$trabajo/nueva.AppImage"
cat "$trabajo/raiz.squashfs" >> "$trabajo/nueva.AppImage"
chmod +x "$trabajo/nueva.AppImage"
mv "$trabajo/nueva.AppImage" "$appimage"
