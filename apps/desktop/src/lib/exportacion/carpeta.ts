// Carpeta que proponen «Guardar como» y exportar.

/**
 * La última usada en la sesión o, la primera vez, la que dé `porDefecto`.
 * Sin carpeta, el diálogo se abre en el directorio actual, que en la AppImage
 * es su montaje temporal (`/tmp/.mount_…`).
 */
export async function carpetaPropuesta(
  ultima: string | undefined,
  porDefecto: () => Promise<string | null>,
): Promise<string | undefined> {
  if (ultima) return ultima;
  try {
    return (await porDefecto()) || undefined;
  } catch {
    return undefined;
  }
}
