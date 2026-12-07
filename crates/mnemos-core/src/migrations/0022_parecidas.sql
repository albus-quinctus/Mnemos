-- Duplicados parecidos (spec 027). Solo tablas nuevas: no cambia `photos` ni
-- toca los originales.

-- Huella perceptual (dHash de 64 bits) de cada huella de contenido, calculada
-- desde la miniatura. Las copias exactas comparten fila. Una huella de
-- contenido sin fila está pendiente.
CREATE TABLE perceptual_hashes (
    content_hash  TEXT    PRIMARY KEY,
    -- Los 64 bits como entero con signo, o NULL si no se pudo calcular.
    dhash         INTEGER,
    -- 1 si la imagen casi no tiene contraste: no se compara.
    flat          INTEGER NOT NULL DEFAULT 0 CHECK (flat IN (0, 1)),
    -- Por qué no se pudo calcular, si `dhash` es NULL.
    failed        TEXT,
    computed_at   INTEGER NOT NULL,
    CHECK ((dhash IS NULL) = (failed IS NOT NULL))
) WITHOUT ROWID;

-- Parejas que el usuario marcó como «No son parecidas». Las dos huellas de
-- contenido van ordenadas para que cada pareja tenga una sola fila.
CREATE TABLE similar_dismissed (
    hash_a        TEXT    NOT NULL,
    hash_b        TEXT    NOT NULL,
    dismissed_at  INTEGER NOT NULL,
    PRIMARY KEY (hash_a, hash_b),
    CHECK (hash_a < hash_b)
) WITHOUT ROWID;
