-- Schema of historial.sqlite (user_version = 1).
-- Rust writes it (historial.rs); the Python web server only reads it
-- (analyzer/historial.py). Both load this same file.
-- Only aggregated figures: no path, file name or app name ever goes here.
-- `metrica` is free text checked against a closed list on both sides
-- (`Metrica::clave` in Rust, `METRICAS` in Python), so a new metric needs no
-- schema change and no migration: older rows stay as they are.
CREATE TABLE IF NOT EXISTS serie (
  metrica  TEXT    NOT NULL,            -- 'libre', 'purgable', 'swap', 'lectura', 'escritura', 'memoria', 'presion', 'cpu',
                                        -- 'bateria', 'temperatura', 'bajada', 'subida'
  volumen  TEXT    NOT NULL DEFAULT '', -- '' = boot volume; otherwise the volume id
  cubo     INTEGER NOT NULL,            -- unix seconds, start of the bucket
  ancho    INTEGER NOT NULL,            -- 60 or 600 seconds
  minimo   REAL, maximo REAL, suma REAL, n INTEGER,
  PRIMARY KEY (metrica, volumen, ancho, cubo)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS evento (
  ts INTEGER NOT NULL, tipo TEXT NOT NULL, bytes INTEGER, detalle TEXT  -- 'limpieza', 'aviso'
);
CREATE INDEX IF NOT EXISTS evento_ts ON evento (ts);
