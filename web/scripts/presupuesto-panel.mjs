// Fails the panel build when its JavaScript, gzipped, passes the budget, or
// when Plotly sneaks in. The panel must open instantly: charts are hand-made
// SVG. Run by `npm run build:panel` after `vite build`.

import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';

export const LIMITE = 150 * 1024;

/** Every `.js` under `dir`, with its gzipped size. */
export function medir(dir) {
  const out = [];
  const recorrer = (d) => {
    for (const nombre of readdirSync(d)) {
      const ruta = join(d, nombre);
      if (statSync(ruta).isDirectory()) recorrer(ruta);
      else if (nombre.endsWith('.js')) {
        const contenido = readFileSync(ruta);
        out.push({ nombre: ruta.slice(dir.length + 1), gzip: gzipSync(contenido, { level: 9 }).length, texto: contenido.toString('utf8') });
      }
    }
  };
  recorrer(dir);
  return out;
}

/** Problems with a build's files; empty when it is within budget. Pure. */
export function revisar(archivos, limite = LIMITE) {
  const problemas = [];
  if (archivos.length === 0) problemas.push('no hay ningún .js: ¿falló el build?');
  const total = archivos.reduce((s, a) => s + a.gzip, 0);
  if (total > limite) {
    problemas.push(`el JS del panel ocupa ${(total / 1024).toFixed(1)} KB comprimido; el límite es ${(limite / 1024).toFixed(0)} KB`);
  }
  for (const a of archivos) {
    if (/plotly/i.test(a.texto)) problemas.push(`${a.nombre} incluye Plotly`);
  }
  return { total, problemas };
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const dir = fileURLToPath(new URL('../dist-panel', import.meta.url));
  const archivos = medir(dir);
  const { total, problemas } = revisar(archivos);
  for (const a of archivos) console.log(`  ${a.nombre}  ${(a.gzip / 1024).toFixed(1)} KB gzip`);
  console.log(`Panel: ${(total / 1024).toFixed(1)} KB de JS comprimido (límite ${LIMITE / 1024} KB)`);
  if (problemas.length) {
    for (const p of problemas) console.error(`✗ ${p}`);
    process.exit(1);
  }
}
