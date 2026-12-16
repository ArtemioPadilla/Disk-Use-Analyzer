// The Disco tab: what the menu's Disk and Memory sections show today, plus the
// sections later stories fill (volumes, health, last 24 h).

import { accionDe } from './accion';
import { Desplegable, Filas, FilaTexto } from './filas';
import { useTextos } from './textos';
import type {
  ActividadPanel,
  CategoriaPanel,
  EstadoPanel,
  HistorialPanel,
  SaludPanel,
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

function Hero({ estado }: { estado: EstadoPanel }) {
  const t = useTextos();
  const d = estado.disco;
  const nivel = t.nivel[d.estado];
  const libre = t.tamano(d.libre);
  return (
    <div className="hero">
      <Anillo
        segmentos={d.categorias.map((c) => ({
          nombre: c.nombre,
          valor: c.bytes,
          color: c.color,
          texto: c.bytes === null ? t.sinMedir : t.tamano(c.bytes),
        }))}
        total={d.total}
        pista="var(--libre-pista)"
        resto={t.libreDos(libre)}
        etiqueta={t.etiquetaDisco(libre, t.tamano(d.total), t.pct(Math.round(d.porcentaje)))}
      >
        <span className="anillo-cifra">{libre}</span>
        <span className="anillo-sub">{t.libres}</span>
      </Anillo>
      <div className="hero-cifras">
        <div className="hero-fila">
          <Punto color="var(--libre)" />
          <span className="hero-nombre">{t.libre}</span>
          <span className="hero-valor">{libre}</span>
        </div>
        <div className="hero-fila">
          <Punto color="var(--purgable)" />
          <span className="hero-nombre">{t.purgable}</span>
          <span className="hero-valor">{t.tamano(d.purgable)}</span>
          <span className="hero-pista">{t.purgablePista}</span>
        </div>
        <div className="hero-fila">
          <Punto color="var(--usado)" />
          <span className="hero-nombre">{t.usado}</span>
          <span className="hero-valor">
            {t.tamano(d.usado)} <span className="hero-extra">· {t.pct(Math.round(d.porcentaje))}</span>
          </span>
        </div>
        <div className="hero-fila">
          <Punto color={`var(--${nivel.tono})`} />
          <span className="hero-nombre">{t.estado}</span>
          <span className={`hero-valor tono-${nivel.tono}`}>{nivel.texto}</span>
        </div>
        {d.dias_hasta_lleno !== null && (
          <div className="hero-fila" data-testid="dias-hasta-lleno">
            <Punto color={d.dias_hasta_lleno <= 7 ? 'var(--aviso)' : 'var(--texto-3)'} />
            <span className="hero-nombre">{t.seLlenaEn}</span>
            <span className={`hero-valor${d.dias_hasta_lleno <= 7 ? ' tono-aviso' : ''}`}>{t.dias(d.dias_hasta_lleno)}</span>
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
  const t = useTextos();
  const capas: Capa[] = [
    { nombre: t.libre, puntos: historial.libre, color: 'var(--libre)', area: true },
    { nombre: t.purgable, puntos: historial.purgable, base: historial.libre, color: 'var(--purgable)', area: true },
  ];
  if (historial.proyeccion) {
    capas.push({ nombre: t.proyeccion, puntos: historial.proyeccion, color: 'var(--libre)', discontinua: true });
  }
  const extremos = primeroYUltimo(historial.libre);
  const huecos = historial.libre.some((p) => p.v === null);
  const etiqueta = t.historialEtiqueta(
    extremos ? t.tamano(extremos[0]) : null,
    extremos ? t.tamano(extremos[1]) : null,
    historial.limpiezas.length,
    huecos,
  );
  return (
    <Seccion titulo={t.ultimas24h}>
      <Serie
        capas={capas}
        etiqueta={etiqueta}
        alto={64}
        marcas={historial.limpiezas.map((l) => ({ t: l.t, titulo: t.limpiezaDe(t.tamano(l.bytes)) }))}
      />
      <div className="leyenda">
        <span>
          <Punto color="var(--libre)" /> {t.libre}
        </span>
        <span>
          <Punto color="var(--purgable)" /> {t.purgable}
        </span>
        {historial.limpiezas.length > 0 && (
          <span>
            <span className="leyenda-marca" aria-hidden="true" /> {t.limpieza}
          </span>
        )}
        {historial.proyeccion && (
          <span>
            <span className="leyenda-discontinua" aria-hidden="true" /> {t.proyeccion}
          </span>
        )}
      </div>
      {historial.ver && (
        <div className="acciones-centro">
          <BotonAccion accion={accionDe(historial.ver, t.verHistorial)} pequeno />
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
  const t = useTextos();
  const grupo = estado.grupos.find((g) => g.id === categoria.id);
  const desglose = categoria.id === 'resto' ? estado.desglose : [];
  const medida = categoria.bytes !== null;
  const cabeza = (
    <span className="categoria-cabeza">
      <span className="categoria-linea">
        <Punto color={categoria.color} />
        <span className="categoria-nombre">{categoria.nombre}</span>
        <span className={`categoria-valor${medida ? '' : ' sin-medir'}`}>
          {medida ? t.tamano(categoria.bytes as number) : t.sinMedir}
        </span>
      </span>
      {medida ? (
        <Barra fraccion={(categoria.bytes as number) / total} color={categoria.color} />
      ) : (
        <span className="categoria-pista">{t.sinAcceso}</span>
      )}
    </span>
  );
  const contenido = (grupo && grupo.filas.length > 0) || desglose.length > 0;
  if (!contenido) return <div className="categoria categoria-fija">{cabeza}</div>;
  return (
    <div className="categoria" data-categoria={categoria.id}>
      <Desplegable cabeza={cabeza}>
        {desglose.length > 0 && (
          <div className="filas desglose" aria-label={t.desglose}>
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

function colorUso(f: number): string {
  if (f >= 0.9) return 'var(--critico)';
  if (f >= 0.8) return 'var(--aviso)';
  return 'var(--acento)';
}

function Volumenes({ volumenes, actividad }: { volumenes: VolumenPanel[]; actividad: ActividadPanel | null }) {
  const t = useTextos();
  return (
    <Seccion titulo={t.volumenes}>
      <div className="tarjetas">
        {volumenes.map((v) => {
          const usado = v.total > 0 ? (v.total - v.libre) / v.total : 0;
          const fisico = v.disco && actividad ? actividad.discos.find((d) => d.id === v.disco) : undefined;
          const detalles = [
            <FilaDetalle key="fs" nombre={t.sistemaDeArchivos} valor={v.fs} />,
            v.protocolo && <FilaDetalle key="pr" nombre={t.conexion} valor={v.protocolo} />,
            v.modelo && <FilaDetalle key="mo" nombre={t.modelo} valor={v.modelo} />,
            v.cifrado !== null && <FilaDetalle key="ci" nombre={t.cifrado} valor={v.cifrado ? t.si : t.no} />,
          ];
          return (
            <Tarjeta
              key={v.id}
              titulo={v.nombre}
              subtitulo={t.tipoVolumen[v.tipo]}
              fraccion={usado}
              color={colorUso(usado)}
              linea={t.libresDe(t.tamano(v.libre), t.tamano(v.total))}
              aviso={v.sin_respuesta ? t.noResponde : undefined}
              detalles={detalles}
              acciones={
                v.acciones.length > 0 &&
                v.acciones.map((a) => <BotonAccion key={a.id} accion={a} pequeno />)
              }
            >
              {fisico && fisico.serie.length > 0 && (
                <Espejo serie={fisico.serie} alto={26} etiqueta={t.actividadDe(fisico.nombre)} />
              )}
            </Tarjeta>
          );
        })}
      </div>
    </Seccion>
  );
}

function Salud({ salud }: { salud: SaludPanel }) {
  const t = useTextos();
  if (!salud.disponible) {
    return (
      <Seccion titulo={t.salud}>
        <p className="nota centrada">{t.sinSalud}</p>
      </Seccion>
    );
  }
  const v = salud.veredicto ? t.veredicto[salud.veredicto] : null;
  const filas: Array<[string, string, ('critico' | undefined)?]> = [];
  if (salud.escrito !== null) filas.push([t.datosEscritos, t.total(salud.escrito)]);
  if (salud.leido !== null) filas.push([t.datosLeidos, t.total(salud.leido)]);
  if (salud.temperatura_c !== null) filas.push([t.temperatura, `${salud.temperatura_c} °C`]);
  if (salud.horas !== null) filas.push([t.horasDeUso, `${t.entero(salud.horas)} h`]);
  if (salud.ciclos !== null) filas.push([t.encendidos, t.entero(salud.ciclos)]);
  if (salud.apagados_inesperados !== null) filas.push([t.apagadosInesperados, t.entero(salud.apagados_inesperados)]);
  if (salud.errores_de_medio !== null)
    filas.push([t.erroresDeMedio, t.entero(salud.errores_de_medio), salud.errores_de_medio > 0 ? 'critico' : undefined]);
  if (salud.repuesto !== null)
    filas.push([
      t.repuesto,
      salud.umbral_repuesto !== null
        ? t.repuestoMinimo(t.pct(salud.repuesto), t.pct(salud.umbral_repuesto))
        : t.pct(salud.repuesto),
    ]);
  return (
    <Seccion titulo={t.salud}>
      <div className="salud-hero">
        <div className="salud-vida">
          <span className={`salud-cifra${v ? ` tono-${v.tono}` : ''}`}>
            {salud.vida_restante !== null ? t.pct(salud.vida_restante) : '—'}
          </span>
          <span className="salud-sub">{t.deVida}{salud.nombre ? ` · ${salud.nombre}` : ''}</span>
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
  const t = useTextos();
  const s = estado.swap;
  return (
    <div className="swap">
      <FilaDetalle
        nombre={t.enUso}
        valor={s.bytes === null ? <span className="sin-medir">{t.sinMedir}</span> : t.tamano(s.bytes)}
      />
      <Filas filas={s.filas} bloqueado={bloqueado} />
    </div>
  );
}

export function Disco({ estado }: { estado: EstadoPanel }) {
  const t = useTextos();
  const d = estado.disco;
  const a = estado.analisis;
  const limpiando = a.modo === 'limpiando';
  const idsCategorias = new Set<string>(d.categorias.map((c) => c.id));
  const desarrollo = estado.grupos.filter((g) => !idsCategorias.has(g.id));
  return (
    <div className="pestana-contenido">
      <Hero estado={estado} />
      {estado.historial && <Historial24h historial={estado.historial} />}

      <Seccion titulo={t.queOcupa}>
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
            <p className="nota centrada">{t.soloLoSeguro}</p>
          </div>
        )}
      </Seccion>

      {desarrollo.length > 0 && (
        <Seccion titulo={t.desarrollo}>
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

      <Seccion titulo={t.swap}>
        <SwapFilas estado={estado} bloqueado={limpiando} />
      </Seccion>

      <Seccion titulo={limpiando ? t.limpieza : t.analisis}>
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
