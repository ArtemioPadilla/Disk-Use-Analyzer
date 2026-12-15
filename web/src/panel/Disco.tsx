// The Disco tab: what the menu's Disk and Memory sections show today, plus the
// sections later stories fill (volumes, health, last 24 h).

import { formatoEntero, formatoTamano, formatoTotal } from '../lib/format';
import { accionDe } from './accion';
import { Desplegable, Filas, FilaTexto, NIVEL } from './filas';
import type {
  ActividadPanel,
  CategoriaPanel,
  EstadoPanel,
  HistorialPanel,
  SaludPanel,
  Veredicto,
  VolumenPanel,
} from './tipos';
import { Anillo } from './ui/Anillo';
import { Barra } from './ui/Barra';
import { BotonAccion } from './ui/Boton';
import { FilaDetalle } from './ui/FilaDetalle';
import { Punto } from './ui/iconos';
import { Seccion } from './ui/Seccion';
import { Espejo, Serie, type Capa } from './ui/Serie';
import { Tarjeta } from './ui/Tarjeta';

const SIN_MEDIR = 'sin medir';
const SIN_ACCESO = 'hace falta Acceso total al disco';

function dias(n: number): string {
  if (n < 1) return 'menos de 1 día';
  const d = Math.round(n);
  return `~${d} ${d === 1 ? 'día' : 'días'}`;
}

function Hero({ estado }: { estado: EstadoPanel }) {
  const d = estado.disco;
  const nivel = NIVEL[d.estado];
  const libre = formatoTamano(d.libre);
  return (
    <div className="hero">
      <Anillo
        segmentos={d.categorias.map((c) => ({
          nombre: c.nombre,
          valor: c.bytes,
          color: c.color,
          texto: c.bytes === null ? SIN_MEDIR : formatoTamano(c.bytes),
        }))}
        total={d.total}
        pista="var(--libre-pista)"
        resto={`Libre: ${libre}`}
        etiqueta={`Disco: ${libre} libres de ${formatoTamano(d.total)}, ${Math.round(d.porcentaje)} % usado`}
      >
        <span className="anillo-cifra">{libre}</span>
        <span className="anillo-sub">libres</span>
      </Anillo>
      <div className="hero-cifras">
        <div className="hero-fila">
          <Punto color="var(--libre)" />
          <span className="hero-nombre">Libre</span>
          <span className="hero-valor">{libre}</span>
        </div>
        <div className="hero-fila">
          <Punto color="var(--purgable)" />
          <span className="hero-nombre">Purgable</span>
          <span className="hero-valor">{formatoTamano(d.purgable)}</span>
          <span className="hero-pista">macOS lo libera cuando quiere</span>
        </div>
        <div className="hero-fila">
          <Punto color="var(--usado)" />
          <span className="hero-nombre">Usado</span>
          <span className="hero-valor">
            {formatoTamano(d.usado)} <span className="hero-extra">· {Math.round(d.porcentaje)} %</span>
          </span>
        </div>
        <div className="hero-fila">
          <Punto color={`var(--${nivel.tono})`} />
          <span className="hero-nombre">Estado</span>
          <span className={`hero-valor tono-${nivel.tono}`}>{nivel.texto}</span>
        </div>
        {d.dias_hasta_lleno !== null && (
          <div className="hero-fila" data-testid="dias-hasta-lleno">
            <Punto color={d.dias_hasta_lleno <= 7 ? 'var(--aviso)' : 'var(--texto-3)'} />
            <span className="hero-nombre">Se llena en</span>
            <span className={`hero-valor${d.dias_hasta_lleno <= 7 ? ' tono-aviso' : ''}`}>{dias(d.dias_hasta_lleno)}</span>
          </div>
        )}
      </div>
    </div>
  );
}

function primeroYUltimo(puntos: { v: number | null }[]): [number, number] | null {
  const v = puntos.map((p) => p.v).filter((x): x is number => x !== null);
  return v.length ? [v[0], v[v.length - 1]] : null;
}

export function Historial24h({ historial }: { historial: HistorialPanel }) {
  const capas: Capa[] = [
    { nombre: 'Libre', puntos: historial.libre, color: 'var(--libre)', area: true },
    { nombre: 'Purgable', puntos: historial.purgable, base: historial.libre, color: 'var(--purgable)', area: true },
  ];
  if (historial.proyeccion) {
    capas.push({ nombre: 'Proyección', puntos: historial.proyeccion, color: 'var(--libre)', discontinua: true });
  }
  const extremos = primeroYUltimo(historial.libre);
  const huecos = historial.libre.some((p) => p.v === null);
  const etiqueta =
    (extremos
      ? `Espacio libre en las últimas 24 h: de ${formatoTamano(extremos[0])} a ${formatoTamano(extremos[1])}`
      : 'Espacio libre en las últimas 24 h: sin datos') +
    (historial.limpiezas.length ? `, ${historial.limpiezas.length} ${historial.limpiezas.length === 1 ? 'limpieza' : 'limpiezas'}` : '') +
    (huecos ? ', con huecos sin medir' : '');
  return (
    <Seccion titulo="Últimas 24 h">
      <Serie
        capas={capas}
        etiqueta={etiqueta}
        alto={64}
        marcas={historial.limpiezas.map((l) => ({ t: l.t, titulo: `Limpieza: ${formatoTamano(l.bytes)}` }))}
      />
      <div className="leyenda">
        <span>
          <Punto color="var(--libre)" /> Libre
        </span>
        <span>
          <Punto color="var(--purgable)" /> Purgable
        </span>
        {historial.limpiezas.length > 0 && (
          <span>
            <span className="leyenda-marca" aria-hidden="true" /> Limpieza
          </span>
        )}
        {historial.proyeccion && (
          <span>
            <span className="leyenda-discontinua" aria-hidden="true" /> Proyección
          </span>
        )}
      </div>
      {historial.ver && (
        <div className="acciones-centro">
          <BotonAccion accion={accionDe(historial.ver, 'Ver historial…')} pequeno />
        </div>
      )}
    </Seccion>
  );
}

function Categoria({
  categoria,
  total,
  estado,
  limpiando,
}: {
  categoria: CategoriaPanel;
  total: number;
  estado: EstadoPanel;
  limpiando: boolean;
}) {
  const grupo = estado.grupos.find((g) => g.id === categoria.id);
  const desglose = categoria.id === 'resto' ? estado.desglose : [];
  const medida = categoria.bytes !== null;
  const cabeza = (
    <span className="categoria-cabeza">
      <span className="categoria-linea">
        <Punto color={categoria.color} />
        <span className="categoria-nombre">{categoria.nombre}</span>
        <span className={`categoria-valor${medida ? '' : ' sin-medir'}`}>
          {medida ? formatoTamano(categoria.bytes as number) : SIN_MEDIR}
        </span>
      </span>
      {medida ? (
        <Barra fraccion={(categoria.bytes as number) / total} color={categoria.color} />
      ) : (
        <span className="categoria-pista">{SIN_ACCESO}</span>
      )}
    </span>
  );
  const contenido = (grupo && grupo.filas.length > 0) || desglose.length > 0;
  if (!contenido) return <div className="categoria categoria-fija">{cabeza}</div>;
  return (
    <div className="categoria" data-categoria={categoria.id}>
      <Desplegable cabeza={cabeza}>
        {desglose.length > 0 && (
          <div className="filas desglose" aria-label="Desglose">
            {desglose.map((l) => (
              <FilaTexto key={l} texto={l} />
            ))}
          </div>
        )}
        {grupo && <Filas filas={grupo.filas} bloqueado={limpiando} />}
      </Desplegable>
    </div>
  );
}

const TIPO_VOLUMEN: Record<VolumenPanel['tipo'], string> = {
  arranque: 'Arranque',
  interno: 'Interno',
  externo: 'Externo',
  red: 'Red',
  imagen: 'Imagen de disco',
};

function colorUso(f: number): string {
  if (f >= 0.9) return 'var(--critico)';
  if (f >= 0.8) return 'var(--aviso)';
  return 'var(--acento)';
}

function Volumenes({ volumenes, actividad }: { volumenes: VolumenPanel[]; actividad: ActividadPanel | null }) {
  return (
    <Seccion titulo="Volúmenes">
      <div className="tarjetas">
        {volumenes.map((v) => {
          const usado = v.total > 0 ? (v.total - v.libre) / v.total : 0;
          const fisico = v.disco && actividad ? actividad.discos.find((d) => d.id === v.disco) : undefined;
          const detalles = [
            <FilaDetalle key="fs" nombre="Sistema de archivos" valor={v.fs} />,
            v.protocolo && <FilaDetalle key="pr" nombre="Conexión" valor={v.protocolo} />,
            v.modelo && <FilaDetalle key="mo" nombre="Modelo" valor={v.modelo} />,
            v.cifrado !== null && <FilaDetalle key="ci" nombre="Cifrado" valor={v.cifrado ? 'Sí' : 'No'} />,
          ];
          return (
            <Tarjeta
              key={v.id}
              titulo={v.nombre}
              subtitulo={TIPO_VOLUMEN[v.tipo]}
              fraccion={usado}
              color={colorUso(usado)}
              linea={`${formatoTamano(v.libre)} de ${formatoTamano(v.total)} libres`}
              aviso={v.sin_respuesta ? 'No responde: las cifras pueden ser antiguas' : undefined}
              detalles={detalles}
              acciones={
                v.acciones.length > 0 &&
                v.acciones.map((a) => <BotonAccion key={a.id} accion={a} pequeno />)
              }
            >
              {fisico && fisico.serie.length > 0 && (
                <Espejo serie={fisico.serie} alto={26} etiqueta={`Actividad de ${fisico.nombre} en los últimos 2 min`} />
              )}
            </Tarjeta>
          );
        })}
      </div>
    </Seccion>
  );
}

const VEREDICTO: Record<Veredicto, { texto: string; tono: 'ok' | 'aviso' | 'critico' }> = {
  buena: { texto: 'Buena', tono: 'ok' },
  desgastada: { texto: 'Desgastada', tono: 'aviso' },
  revisar: { texto: 'Revisar', tono: 'critico' },
};

function Salud({ salud }: { salud: SaludPanel }) {
  if (!salud.disponible) {
    return (
      <Seccion titulo="Salud">
        <p className="nota centrada">Este disco no informa de su salud</p>
      </Seccion>
    );
  }
  const v = salud.veredicto ? VEREDICTO[salud.veredicto] : null;
  const filas: Array<[string, string, ('critico' | undefined)?]> = [];
  if (salud.escrito !== null) filas.push(['Datos escritos', formatoTotal(salud.escrito)]);
  if (salud.leido !== null) filas.push(['Datos leídos', formatoTotal(salud.leido)]);
  if (salud.temperatura_c !== null) filas.push(['Temperatura', `${salud.temperatura_c} °C`]);
  if (salud.horas !== null) filas.push(['Horas de uso', `${formatoEntero(salud.horas)} h`]);
  if (salud.ciclos !== null) filas.push(['Encendidos', formatoEntero(salud.ciclos)]);
  if (salud.apagados_inesperados !== null) filas.push(['Apagados inesperados', formatoEntero(salud.apagados_inesperados)]);
  if (salud.errores_de_medio !== null)
    filas.push(['Errores de medio', formatoEntero(salud.errores_de_medio), salud.errores_de_medio > 0 ? 'critico' : undefined]);
  if (salud.repuesto !== null)
    filas.push([
      'Repuesto',
      salud.umbral_repuesto !== null ? `${salud.repuesto} % (mínimo ${salud.umbral_repuesto} %)` : `${salud.repuesto} %`,
    ]);
  return (
    <Seccion titulo="Salud">
      <div className="salud-hero">
        <div className="salud-vida">
          <span className={`salud-cifra${v ? ` tono-${v.tono}` : ''}`}>
            {salud.vida_restante !== null ? `${salud.vida_restante} %` : '—'}
          </span>
          <span className="salud-sub">de vida{salud.nombre ? ` · ${salud.nombre}` : ''}</span>
        </div>
        {v && <span className={`chip chip-${v.tono}`}>{v.texto}</span>}
      </div>
      {salud.avisos.length > 0 && (
        <ul className="avisos">
          {salud.avisos.map((a) => (
            <li key={a} className="tono-critico">
              {a}
            </li>
          ))}
        </ul>
      )}
      <div className="detalles">
        {filas.map(([n, val, tono]) => (
          <FilaDetalle key={n} nombre={n} valor={val} tono={tono} />
        ))}
      </div>
    </Seccion>
  );
}

export function SwapFilas({ estado, bloqueado }: { estado: EstadoPanel; bloqueado: boolean }) {
  const s = estado.swap;
  return (
    <div className="swap">
      <FilaDetalle
        nombre="En uso"
        valor={s.bytes === null ? <span className="sin-medir">{SIN_MEDIR}</span> : formatoTamano(s.bytes)}
      />
      <Filas filas={s.filas} bloqueado={bloqueado} />
    </div>
  );
}

export function Disco({ estado }: { estado: EstadoPanel }) {
  const d = estado.disco;
  const a = estado.analisis;
  const limpiando = a.modo === 'limpiando';
  const idsCategorias = new Set<string>(d.categorias.map((c) => c.id));
  const desarrollo = estado.grupos.filter((g) => !idsCategorias.has(g.id));
  return (
    <div className="pestana-contenido">
      <Hero estado={estado} />
      {estado.historial && <Historial24h historial={estado.historial} />}

      <Seccion titulo="Qué ocupa">
        <div className="categorias">
          {d.categorias.map((c) => (
            <Categoria key={c.id} categoria={c} total={d.total} estado={estado} limpiando={limpiando} />
          ))}
        </div>
        {estado.liberar_seguro && (
          <div className="liberar-seguro">
            <BotonAccion
              accion={estado.liberar_seguro}
              variante="primario"
              ancho
              bloqueado={limpiando}
              etiqueta={
                <>
                  {estado.liberar_seguro.titulo.replace(/…$/, '')}
                  {estado.liberar_seguro.detalle && <span className="boton-cifra"> · {estado.liberar_seguro.detalle}</span>}
                </>
              }
            />
            <p className="nota centrada">Solo lo que vuelve solo; nada de tus archivos</p>
          </div>
        )}
      </Seccion>

      {desarrollo.length > 0 && (
        <Seccion titulo="Desarrollo">
          <div className="grupos">
            {desarrollo.map((g) => (
              <Desplegable
                key={g.id}
                cabeza={
                  <span className="grupo-cabeza">
                    {g.color && <Punto color={g.color} />}
                    <span className="grupo-titulo">{g.titulo}</span>
                    {g.resumen && <span className="grupo-resumen">{g.resumen}</span>}
                  </span>
                }
              >
                <Filas filas={g.filas} bloqueado={limpiando} />
              </Desplegable>
            ))}
          </div>
        </Seccion>
      )}

      <Seccion titulo="Swap">
        <SwapFilas estado={estado} bloqueado={limpiando} />
      </Seccion>

      <Seccion titulo={limpiando ? 'Limpieza' : 'Análisis'}>
        <div className="analisis" data-modo={a.modo}>
          <div className="analisis-titulo">{a.titulo}</div>
          {a.detalle && <div className="analisis-detalle">{a.detalle}</div>}
          {a.fraccion !== null && <Barra fraccion={a.fraccion} progreso etiqueta={a.titulo} color="var(--acento)" />}
          {a.acciones.length > 0 && (
            <div className="acciones-fila">
              {a.acciones.map((x) => (
                <BotonAccion key={x.id} accion={x} pequeno />
              ))}
            </div>
          )}
        </div>
      </Seccion>

      {estado.volumenes && estado.volumenes.length > 0 && (
        <Volumenes volumenes={estado.volumenes} actividad={estado.actividad} />
      )}
      {estado.salud && <Salud salud={estado.salud} />}
    </div>
  );
}
