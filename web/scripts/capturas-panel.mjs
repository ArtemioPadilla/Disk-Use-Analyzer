// Screenshots of the menu-bar panel on synthetic data (`fuenteFalsa`), every
// scenario and tab, light and dark, and in English: `npm run panel:capturas`. They land in
// `capturas-panel/` (git-ignored) for a person to look at; nothing measured on
// a real machine is in them.
//
// Uses the Playwright that the environment provides; set CHROMIUM_PATH to
// point at another Chromium.

import { createRequire } from 'node:module';
import { mkdir } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { createServer } from 'vite';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');

const raiz = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const salida = path.join(raiz, 'capturas-panel');

const ESCENARIOS = ['', 'primera-vez', 'sin-acceso', 'limpiando', 'vacio', 'critico', 'sin-bateria', 'intel'];
// Spanish everywhere; English once, light, for each scenario and tab.
const PASADAS = [
  { tema: 'light', idioma: 'es' },
  { tema: 'dark', idioma: 'es' },
  { tema: 'light', idioma: 'en' },
];
const ANCHO = 380;

const servidor = await createServer({
  configFile: path.join(raiz, 'vite.panel.config.ts'),
  root: raiz,
  server: { port: 0 },
  logLevel: 'error',
});
await servidor.listen();
const url = servidor.resolvedUrls.local[0];
await mkdir(salida, { recursive: true });

const navegador = await chromium.launch(
  process.env.CHROMIUM_PATH ? { executablePath: process.env.CHROMIUM_PATH } : {},
);
const hechas = [];
try {
  for (const { tema, idioma } of PASADAS) {
    const contexto = await navegador.newContext({
      viewport: { width: ANCHO, height: 900 },
      deviceScaleFactor: 2,
      colorScheme: tema,
    });
    const pagina = await contexto.newPage();
    const errores = [];
    pagina.on('pageerror', (e) => errores.push(String(e)));
    for (const esc of ESCENARIOS) {
      await pagina.goto(`${url}?escenario=${esc}&idioma=${idioma}`);
      await pagina.waitForSelector('#raiz > *');
      const pestanas = await pagina.locator('[role="tab"]').all();
      const nombres = pestanas.length ? await Promise.all(pestanas.map((p) => p.textContent())) : [''];
      // Tabs are named by position, so both languages give the same files.
      for (const i of nombres.keys()) {
        if (pestanas[i]) await pestanas[i].click();
        await pagina.waitForTimeout(150);
        const pestana = pestanas[i] ? `-${['disco', 'actividad', 'memoria', 'cpu', 'red', 'sistema'][i] ?? i}` : '';
        const fichero = `${esc || 'normal'}${pestana}-${tema}${idioma === 'es' ? '' : `-${idioma}`}.png`;
        await pagina.locator('#raiz').screenshot({ path: path.join(salida, fichero) });
        hechas.push(fichero);
      }
    }
    if (errores.length) throw new Error(`errores en la página (${tema}, ${idioma}):\n${errores.join('\n')}`);
    await contexto.close();
  }
} finally {
  await navegador.close();
  await servidor.close();
}
console.log(`${hechas.length} capturas en ${path.relative(process.cwd(), salida)}/`);
