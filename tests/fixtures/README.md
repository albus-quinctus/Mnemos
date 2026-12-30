# Imágenes de prueba

Solo imágenes propias o de dominio público, sin datos personales (EXIF con GPS eliminado).
Casos a cubrir: JPEG, PNG, HEIC, un RAW pequeño, EXIF roto, orientación rotada, nombres con caracteres especiales.

## Archivos
- `cmyk.jpg`: JPEG en CMYK de 16 × 16, generado, sin EXIF. Comprueba que las miniaturas de JPEG que no se pueden reducir al decodificar se generan igual.
- `fecha-exif.jpg`: JPEG de 16 × 16, generado, con solo `DateTimeOriginal = 2015:06:01 10:20:30` en el EXIF. Comprueba la fecha de captura (spec 004).
- `video-girado.mp4`: vídeo H.264 + AAC de 32 × 18, 1 s a 10 fps, generado con `ffmpeg` (`testsrc` y un tono), con giro de 90° y `creation_time = 2019-05-12T14:30:00Z`. Comprueba el lector de vídeos (spec 019).
- `video-camara.mov`: el mismo vídeo en MOV sin giro, con `creation_time = 2021-08-03T09:15:00Z`, `©mak = Pentax`, `©mod = K-70` y `©xyz = +43.1953-004.8547/` (coordenadas inventadas). Comprueba cámara y ubicación (spec 019).
- `video-hevc.mp4`: vídeo HEVC (`hvc1`) + AAC de 160 × 90, 1 s a 10 fps, generado con `ffmpeg` y `libx265` (`testsrc2` y un tono), con giro de 90° y `creation_time = 2023-04-02T18:45:00Z`. Es el caso que WebView2 no reproduce sin la extensión HEVC: comprueba las copias de visionado y las miniaturas con `ffmpeg.exe` (spec 031).
- `degradado.png`: PNG RGB de 16 × 16 (86 bytes), un degradado generado, solo con los trozos `IHDR`, `IDAT` e `IEND`. Comprueba tamaño, miniatura e indexado de un PNG.
- `orientacion-6.jpg`: JPEG de 32 × 16 (680 bytes), mitad izquierda roja y derecha azul, con solo `Orientation = 6` (girar 90° a la derecha) en el EXIF. Comprueba que la orientación se lee, que se guarda el tamaño sin girar y que miniatura y visor salen en vertical con el rojo arriba.
- `foto de año 🌅.jpg`: JPEG verde liso de 16 × 16 (633 bytes), sin EXIF. Comprueba que un nombre con espacios, tildes y emoji se lee, se indexa y se importa sin perderse y con la ruta relativa guardada tal cual en UTF-8.
- `exif-roto.jpg`: JPEG gris de 16 × 16 (666 bytes) con un segmento APP1 `Exif` cuyo TIFF está cortado: el IFD0 anuncia tres entradas y solo trae una (`Orientation = 6`) y media. Comprueba que de un EXIF dañado se conserva lo que llegó entero, sin pánico (decisión 010): la orientación 6, pero no la fecha ni la cámara, porque el puntero al ExifIFD está en la entrada cortada. Tamaño y miniatura salen igual, ya girada. Al exportar, la copia sale sin EXIF.

Los cuatro últimos se generaron con Python y Pillow (sin metadatos aparte del JFIF que escribe Pillow y el EXIF indicado; comprobado con `exiftool -a -G1`):

```python
import io, struct
from PIL import Image

img = Image.new("RGB", (16, 16))
img.putdata([(x * 16, y * 16, 128) for y in range(16) for x in range(16)])
img.save("degradado.png", optimize=True)

img = Image.new("RGB", (32, 16), (0, 0, 255))
img.paste((255, 0, 0), (0, 0, 16, 16))
exif = Image.Exif()
exif[0x0112] = 6
img.save("orientacion-6.jpg", quality=90, exif=exif.tobytes())

Image.new("RGB", (16, 16), (40, 160, 90)).save("foto de año 🌅.jpg", quality=90)

buf = io.BytesIO()
Image.new("RGB", (16, 16), (120, 120, 120)).save(buf, "JPEG", quality=90)
jpeg = buf.getvalue()
tiff = b"MM\x00\x2a" + struct.pack(">I", 8) + struct.pack(">H", 3)
tiff += struct.pack(">HHIHH", 0x0112, 3, 1, 6, 0)  # Orientation = 6
tiff += struct.pack(">HH", 0x8769, 4)  # puntero al ExifIFD, cortado
payload = b"Exif\x00\x00" + tiff
app1 = b"\xff\xe1" + struct.pack(">H", len(payload) + 2) + payload
fin_app0 = 4 + int.from_bytes(jpeg[4:6], "big")
open("exif-roto.jpg", "wb").write(jpeg[:fin_app0] + app1 + jpeg[fin_app0:])
```

Las pruebas que los usan: `crates/mnemos-imaging/tests/fixtures_basicos.rs` y `crates/mnemos-core/tests/fixtures_basicos.rs`. Las de `originales_intactos.rs` copian además todos los `.jpg` de esta carpeta.

## Pendientes
- **HEIC**: falta hasta que se retome la decisión 004 (aplazada); hoy un HEIC se indexa pero queda sin miniatura.
- **RAW pequeño**: falta uno sin datos de nadie (ni foto real ni número de serie de una cámara ajena) y lo bastante pequeño para el repositorio.
