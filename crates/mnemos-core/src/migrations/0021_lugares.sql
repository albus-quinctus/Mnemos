-- Lugares sin conexión y cola de trabajos pendientes por foto (spec 026).
-- Solo añade tablas, columnas e índices: ningún archivo se toca y una versión
-- antigua de MNEMOS puede seguir abriendo la biblioteca.

-- Ciudades que tienen alguna foto. Se copian de la lista que lleva la app para
-- que los nombres no cambien si una versión nueva trae otra lista.
CREATE TABLE places (
    id           INTEGER PRIMARY KEY,
    name         TEXT NOT NULL,
    -- División administrativa (p. ej. «Asturias»); vacía si no hay.
    region       TEXT NOT NULL DEFAULT '',
    country_code TEXT NOT NULL,
    -- Nombre del país en español.
    country      TEXT NOT NULL,
    latitude     REAL NOT NULL,
    longitude    REAL NOT NULL,
    UNIQUE (name, region, country_code)
);

ALTER TABLE photos ADD COLUMN place_id INTEGER
    REFERENCES places (id) ON DELETE SET NULL;

CREATE INDEX photos_place ON photos (place_id) WHERE place_id IS NOT NULL;

-- Trabajos pendientes: una fila por foto y paso ('lugar'). Se borra al
-- terminar bien. Con 3 intentos fallidos queda con failed = 1 y no se
-- reintenta sola. Las claves ajenas están siempre activas (db::open), así
-- que borrar una foto borra sus trabajos en cascada.
CREATE TABLE photo_jobs (
    photo_id   INTEGER NOT NULL REFERENCES photos (id) ON DELETE CASCADE,
    step       TEXT    NOT NULL,
    attempts   INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    -- Segundos Unix en que entró en la cola.
    queued_at  INTEGER NOT NULL,
    failed     INTEGER NOT NULL DEFAULT 0 CHECK (failed IN (0, 1)),
    PRIMARY KEY (photo_id, step)
);

-- Para tomar tandas de un paso, por foto, sin recorrer los fallidos.
CREATE INDEX photo_jobs_pending ON photo_jobs (step, photo_id) WHERE failed = 0;

-- Toda foto nueva (importada o indexada) entra en la cola sin que el
-- importador lo sepa.
CREATE TRIGGER photos_queue_place AFTER INSERT ON photos
BEGIN
    INSERT INTO photo_jobs (photo_id, step, queued_at)
    VALUES (new.id, 'lugar', unixepoch());
END;

-- Las fotos que ya hay también tienen que pasar por la cola.
INSERT INTO photo_jobs (photo_id, step, queued_at)
SELECT id, 'lugar', unixepoch() FROM photos;

-- Índice de búsqueda con una tercera columna `place` («Oviedo Asturias
-- España»). Un FTS5 no admite ALTER TABLE ADD COLUMN, así que se rehace y se
-- copia lo que había. `place` queda vacía hasta que se calcule el lugar.
CREATE VIRTUAL TABLE photo_search_nueva USING fts5 (
    rel_path,
    tags,
    place,
    tokenize = 'unicode61 remove_diacritics 2'
);
INSERT INTO photo_search_nueva (rowid, rel_path, tags)
SELECT rowid, rel_path, tags FROM photo_search;
DROP TABLE photo_search;
ALTER TABLE photo_search_nueva RENAME TO photo_search;
