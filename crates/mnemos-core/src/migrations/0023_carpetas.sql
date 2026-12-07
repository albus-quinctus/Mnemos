-- Carpetas, importaciones y archivos grandes (spec 028).

-- Carpetas de Originales/ con fotos: una fila por carpeta, con la ruta
-- relativa sin '/' final ('' si la foto está en la raíz de la biblioteca).
-- Se mantiene sola con los disparadores de abajo.
CREATE TABLE folders (
    id    INTEGER PRIMARY KEY,
    path  TEXT NOT NULL UNIQUE
);

ALTER TABLE photos ADD COLUMN folder_id INTEGER REFERENCES folders (id);

-- Importaciones hechas desde esta versión. `source_name` es el último
-- componente de la carpeta elegida, nunca su ruta completa (regla 2).
CREATE TABLE imports (
    id           INTEGER PRIMARY KEY,
    source_name  TEXT    NOT NULL,
    started_at   INTEGER NOT NULL,
    copied       INTEGER NOT NULL DEFAULT 0
);

-- Carpetas dentro de cada origen, relativas a la carpeta elegida y con '/'
-- ('' = la carpeta elegida).
CREATE TABLE source_folders (
    id         INTEGER PRIMARY KEY,
    import_id  INTEGER NOT NULL REFERENCES imports (id) ON DELETE CASCADE,
    path       TEXT    NOT NULL,
    UNIQUE (import_id, path)
);

ALTER TABLE photos ADD COLUMN source_folder_id INTEGER REFERENCES source_folders (id);

-- Índices completos, sin condición: uno parcial sobre `trashed_at` lo
-- elegiría SQLite para recorrer la Papelera o Favoritos en vez de sus índices
-- de la línea de tiempo.
CREATE INDEX photos_folder ON photos (folder_id);
CREATE INDEX photos_source_folder ON photos (source_folder_id);

-- «Archivos grandes» (spec 028): del más grande al más pequeño.
CREATE INDEX photos_size ON photos (size_bytes DESC, id DESC);

-- Carpeta de una ruta: todo hasta la última '/', sin ella.
-- rtrim(rel_path, <todos los caracteres que no son '/'>) corta el nombre.

-- Relleno de las fotos que ya hay.
INSERT OR IGNORE INTO folders (path)
SELECT DISTINCT rtrim(rtrim(rel_path, replace(rel_path, '/', '')), '/') FROM photos;

UPDATE photos SET folder_id = (
    SELECT f.id FROM folders f
     WHERE f.path = rtrim(rtrim(photos.rel_path, replace(photos.rel_path, '/', '')), '/')
);

CREATE TRIGGER photos_carpeta_alta AFTER INSERT ON photos
BEGIN
    INSERT OR IGNORE INTO folders (path)
    VALUES (rtrim(rtrim(NEW.rel_path, replace(NEW.rel_path, '/', '')), '/'));
    UPDATE photos SET folder_id = (
        SELECT id FROM folders
         WHERE path = rtrim(rtrim(NEW.rel_path, replace(NEW.rel_path, '/', '')), '/')
    ) WHERE id = NEW.id;
END;

CREATE TRIGGER photos_carpeta_cambio AFTER UPDATE OF rel_path ON photos
WHEN NEW.rel_path IS NOT OLD.rel_path
BEGIN
    INSERT OR IGNORE INTO folders (path)
    VALUES (rtrim(rtrim(NEW.rel_path, replace(NEW.rel_path, '/', '')), '/'));
    UPDATE photos SET folder_id = (
        SELECT id FROM folders
         WHERE path = rtrim(rtrim(NEW.rel_path, replace(NEW.rel_path, '/', '')), '/')
    ) WHERE id = NEW.id;
END;
