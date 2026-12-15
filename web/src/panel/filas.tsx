// How the menu's rows look in the panel: plain text, a separator, or an
// action. An action with a consequence (a cleanup) gets a button styled by
// what the user loses; any other action is a clickable row.

import { useId, useState, type ReactNode } from 'react';
import type { AccionPanel, FilaPanel, Nivel } from './tipos';
import { useFuente } from './fuente';
import { BotonAccion, ESTILO_CONSECUENCIA } from './ui/Boton';
import { Candado, Chevron, Punto } from './ui/iconos';

export const NIVEL: Record<Nivel, { texto: string; tono: 'ok' | 'aviso' | 'critico' }> = {
  ok: { texto: 'Bien', tono: 'ok' },
  aviso: { texto: 'Poco espacio', tono: 'aviso' },
  critico: { texto: 'Casi lleno', tono: 'critico' },
};

/** "Título\t12 GB" → ["Título", "12 GB"]: the menu's tab-aligned figure. */
export function partir(texto: string): [string, string | null] {
  const i = texto.indexOf('\t');
  return i < 0 ? [texto, null] : [texto.slice(0, i), texto.slice(i + 1)];
}

/** The menu writes "…" on items that ask first; the button already says so. */
const sinPuntos = (t: string) => t.replace(/…$/, '');

export function FilaAccion({ accion, bloqueado }: { accion: AccionPanel; bloqueado?: boolean }) {
  const fuente = useFuente();
  const [titulo, cifraTitulo] = partir(accion.titulo);
  const detalle = accion.detalle ?? cifraTitulo;
  if (accion.consecuencia) {
    const estilo = ESTILO_CONSECUENCIA[accion.consecuencia];
    return (
      <div className="fila-accion" data-consecuencia={accion.consecuencia}>
        <div className="fila-accion-texto">
          <span className="fila-accion-titulo">{sinPuntos(titulo)}</span>
          <span className={`consecuencia consecuencia-${accion.consecuencia}`}>{estilo.texto}</span>
        </div>
        {detalle && <span className="fila-accion-detalle">{detalle}</span>}
        <BotonAccion accion={accion} etiqueta="Liberar…" bloqueado={bloqueado} pequeno />
      </div>
    );
  }
  return (
    <button
      type="button"
      className="fila-enlace"
      disabled={!accion.habilitada}
      onClick={() => void fuente.accion(accion.id)}
    >
      <span className="fila-enlace-titulo">{titulo}</span>
      {accion.admin && <Candado />}
      {detalle && <span className="fila-enlace-detalle">{detalle}</span>}
      <Chevron abierto={false} />
    </button>
  );
}

export function FilaTexto({ texto }: { texto: string }) {
  const [nombre, valor] = partir(texto);
  return (
    <div className="fila-texto">
      <span>{nombre}</span>
      {valor && <span className="fila-texto-valor">{valor}</span>}
    </div>
  );
}

export function Filas({ filas, bloqueado }: { filas: FilaPanel[]; bloqueado?: boolean }) {
  return (
    <div className="filas">
      {filas.map((f, i) =>
        f.tipo === 'texto' ? (
          <FilaTexto key={i} texto={f.texto} />
        ) : f.tipo === 'separador' ? (
          <hr key={i} className="separador" />
        ) : (
          <FilaAccion key={f.accion.id} accion={f.accion} bloqueado={bloqueado} />
        ),
      )}
    </div>
  );
}

/** A row that opens to show more below it. */
export function Desplegable({
  cabeza,
  children,
  inicial = false,
  etiqueta,
}: {
  cabeza: ReactNode;
  children: ReactNode;
  inicial?: boolean;
  etiqueta?: string;
}) {
  const [abierto, setAbierto] = useState(inicial);
  const id = useId();
  return (
    <div className={`desplegable${abierto ? ' abierto' : ''}`}>
      <button
        type="button"
        className="desplegable-cabeza"
        aria-expanded={abierto}
        aria-controls={id}
        aria-label={etiqueta}
        onClick={() => setAbierto(!abierto)}
      >
        {cabeza}
        <Chevron abierto={abierto} />
      </button>
      {abierto && (
        <div className="desplegable-cuerpo" id={id}>
          {children}
        </div>
      )}
    </div>
  );
}

export { Punto };
