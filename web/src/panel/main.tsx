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
    // with ?escenario=primera-vez|sin-acceso|limpiando|vacio|critico.
    const { crearFuenteFalsa, escenario } = await import('./fuenteFalsa');
    const nombre = new URLSearchParams(location.search).get('escenario');
    fuente = crearFuenteFalsa(escenario(nombre), true);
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
