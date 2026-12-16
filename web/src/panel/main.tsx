import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import { fuenteTauri, type Fuente } from './fuente';
import './panel.css';

async function arrancar() {
  let fuente: Fuente;
  if ('__TAURI_INTERNALS__' in window) {
    fuente = fuenteTauri;
  } else {
    // In a plain browser (panel:dev, screenshots): synthetic data, chosen
    // with ?escenario=primera-vez|sin-acceso|limpiando|vacio|critico|sin-bateria, and
    // ?idioma=en for the English texts.
    const { crearFuenteFalsa, escenario } = await import('./fuenteFalsa');
    const params = new URLSearchParams(location.search);
    const e = escenario(params.get('escenario'));
    if (params.get('idioma') === 'en') e.idioma = 'en';
    fuente = crearFuenteFalsa(e, true);
    document.documentElement.dataset.previa = '';
  }
  const raiz = document.getElementById('raiz');
  if (!raiz) return;
  createRoot(raiz).render(
    <StrictMode>
      <App fuente={fuente} />
    </StrictMode>,
  );
}

void arrancar();
