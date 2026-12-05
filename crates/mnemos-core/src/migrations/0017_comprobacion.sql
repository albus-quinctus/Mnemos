-- Comprobar biblioteca (spec 022). La comprobación lee cada original y apunta
-- el resultado foto a foto, para poder cancelarla y retomarla sin perder lo
-- hecho. Nunca toca los originales: solo estas dos columnas.

-- Última vez (segundos Unix) que el original coincidió con su huella.
ALTER TABLE photos ADD COLUMN verified_at INTEGER;

-- Problema encontrado en la última comprobación: la huella no coincide
-- ('danada'), el archivo no está en su ruta ('falta') o ninguno (NULL).
ALTER TABLE photos ADD COLUMN verify_problem TEXT
    CHECK (verify_problem IN ('danada', 'falta'));

CREATE INDEX photos_verify_problem ON photos (verify_problem)
    WHERE verify_problem IS NOT NULL;
