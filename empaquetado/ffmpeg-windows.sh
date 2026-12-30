#!/usr/bin/env bash
# Compila el ffmpeg.exe reducido de la versión de Windows (spec 031,
# decisión 014) desde Linux con mingw-w64. Deja `ffmpeg.exe` y
# `ffmpeg-compilacion.txt` (versión, commits y opciones, para AVISOS.txt) en la
# carpeta que se le pasa.
#
#   empaquetado/ffmpeg-windows.sh <carpeta de salida>
#
# Necesita: gcc-mingw-w64-x86-64, g++-mingw-w64-x86-64, nasm, make, git y pkg-config.
# Las fuentes se fijan por commit: git comprueba el contenido al traerlo.
set -euo pipefail

salida=$(realpath -m "${1:?uso: ffmpeg-windows.sh <carpeta de salida>}")

# Para subir de versión: cambiar la etiqueta y su commit (git ls-remote).
FFMPEG_REPO=${FFMPEG_REPO:-https://github.com/FFmpeg/FFmpeg.git}
FFMPEG_ETIQUETA=n9.1
FFMPEG_COMMIT=74e4393595cf2b5857f0da925c4e0dd74ea306e5
X264_REPO=${X264_REPO:-https://code.videolan.org/videolan/x264.git}
X264_COMMIT=c24e06c2e184345ceb33eb20a15d1024d9fd3497

objetivo=x86_64-w64-mingw32
trabajo=$(mktemp -d)
trap 'rm -rf "$trabajo"' EXIT
prefijo="$trabajo/prefijo"
nucleos=$(nproc)

traer() { # <repo> <commit> <carpeta>
  git init -q "$3"
  git -C "$3" fetch -q --depth 1 "$1" "$2"
  git -C "$3" -c advice.detachedHead=false checkout -q FETCH_HEAD
  [ "$(git -C "$3" rev-parse HEAD)" = "$2" ] || { echo "commit inesperado en $1" >&2; exit 1; }
}

# x264, estático: el codificador H.264 de respaldo cuando no hay h264_mf.
traer "$X264_REPO" "$X264_COMMIT" "$trabajo/x264"
(
  cd "$trabajo/x264"
  ./configure --host="$objetivo" --cross-prefix="$objetivo-" --prefix="$prefijo" \
    --enable-static --disable-cli --disable-opencl --enable-strip --enable-pic
  make -j"$nucleos"
  make install
)

traer "$FFMPEG_REPO" "$FFMPEG_COMMIT" "$trabajo/ffmpeg"

# Solo lo que necesitan las copias de visionado y las miniaturas: los
# contenedores y códecs de la spec 019, escalar y girar, MP4 H.264 + AAC y
# JPEG para las miniaturas. Sin red, sin dispositivos y sin ffplay/ffprobe.
opciones=(
  --target-os=mingw32 --arch=x86_64 --cross-prefix="$objetivo-"
  --pkg-config=pkg-config --pkg-config-flags=--static
  --extra-cflags="-I$prefijo/include" --extra-ldflags="-L$prefijo/lib -static"
  --enable-gpl --enable-libx264
  --disable-everything --disable-autodetect --disable-network --disable-doc
  --disable-debug --disable-ffplay --disable-ffprobe --disable-devices
  --enable-small
  --enable-d3d11va --enable-dxva2 --enable-mediafoundation
  --enable-protocol=file,pipe
  --enable-demuxer=mov,matroska,avi,mpegts,asf,mpegps,mpegvideo,h264,hevc,aac,mp3,amr,ogg,wav
  --enable-decoder=hevc,h264,mpeg4,msmpeg4v1,msmpeg4v2,msmpeg4v3,mpeg1video,mpeg2video,mjpeg,vp8,vp9,av1,wmv1,wmv2,wmv3,vc1,h263,theora,aac,aac_latm,mp3,mp2,ac3,eac3,amrnb,amrwb,opus,vorbis,wmav1,wmav2,pcm_s16le,pcm_s16be,pcm_s24le,pcm_u8,pcm_f32le,adpcm_ima_qt
  --enable-hwaccel=hevc_d3d11va,hevc_d3d11va2,hevc_dxva2,h264_d3d11va,h264_d3d11va2,h264_dxva2,vp9_d3d11va,vp9_d3d11va2,av1_d3d11va,av1_d3d11va2
  --enable-parser=hevc,h264,mpeg4video,mpegvideo,vp8,vp9,av1,vc1,aac,mpegaudio,ac3,opus,vorbis,h263
  --enable-bsf=h264_mp4toannexb,hevc_mp4toannexb,aac_adtstoasc,extract_extradata
  --enable-encoder=libx264,h264_mf,aac,mjpeg,wrapped_avframe
  --enable-muxer=mp4,mov,image2,image2pipe,null
  --enable-filter=scale,transpose,hflip,vflip,rotate,format,fps,aformat,aresample,anull,null,setsar,setpts,select,thumbnail,hwdownload,pad,crop
)

(
  cd "$trabajo/ffmpeg"
  PKG_CONFIG_LIBDIR="$prefijo/lib/pkgconfig" ./configure "${opciones[@]}"
  make -j"$nucleos"
  "$objetivo-strip" ffmpeg.exe
)

mkdir -p "$salida"
cp "$trabajo/ffmpeg/ffmpeg.exe" "$salida/"
{
  echo "FFmpeg $FFMPEG_ETIQUETA ($FFMPEG_COMMIT), $FFMPEG_REPO"
  echo "x264 $X264_COMMIT, $X264_REPO"
  echo "Licencia: GNU GPL 2 o posterior (por libx264)."
  echo "Opciones de configure:"
  printf '  %s\n' "${opciones[@]}"
} > "$salida/ffmpeg-compilacion.txt"
ls -l "$salida/ffmpeg.exe"
