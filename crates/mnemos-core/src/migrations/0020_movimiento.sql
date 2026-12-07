-- Live Photos y fotos con movimiento (spec 025). Solo cambia la base de
-- datos: ningún archivo se mueve, se renombra ni se escribe.

-- En la fila de un vídeo: la foto con la que va. Las vistas lo esconden con
-- `live_photo_id IS NULL`.
ALTER TABLE photos ADD COLUMN live_photo_id INTEGER
    REFERENCES photos (id) ON DELETE SET NULL;
-- En la fila de una foto con el vídeo incrustado: dónde empieza (bytes desde
-- el principio del archivo) y cuánto ocupa.
ALTER TABLE photos ADD COLUMN motion_offset INTEGER;
ALTER TABLE photos ADD COLUMN motion_length INTEGER;
-- Instante del clip que coincide con la foto, en microsegundos. NULL: no se
-- sabe.
ALTER TABLE photos ADD COLUMN motion_frame_us INTEGER;
-- Identificador de contenido de Apple, en la foto y en el vídeo.
ALTER TABLE photos ADD COLUMN live_content_id TEXT;
-- Cuándo la miró la detección (segundos Unix). NULL: pendiente.
ALTER TABLE photos ADD COLUMN live_auto_at INTEGER;
-- 1 si el usuario separó la foto de su movimiento: no se vuelve a unir sola.
ALTER TABLE photos ADD COLUMN live_manual INTEGER NOT NULL DEFAULT 0
    CHECK (live_manual IN (0, 1));

CREATE INDEX photos_live ON photos (live_photo_id)
    WHERE live_photo_id IS NOT NULL;
CREATE INDEX photos_live_content ON photos (live_content_id)
    WHERE live_content_id IS NOT NULL;
