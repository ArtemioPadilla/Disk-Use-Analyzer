// The Actividad tab (D3, D4): disk reads and writes, per physical disk and
// per app.

import { formatoTasa, formatoTotal } from '../lib/format';
import { accionDe, MONITOR } from './accion';
import { Midiendo } from './Midiendo';
import type { ActividadPanel, AppUso, Tasa } from './tipos';
import { BotonAccion } from './ui/Boton';
import { Cifra } from './ui/Cifra';
import { Flecha } from './ui/iconos';
import { ListaApps } from './ui/ListaApps';
import { Seccion } from './ui/Seccion';
import { Espejo } from './ui/Serie';
import { Tarjeta } from './ui/Tarjeta';

function resumenEspejo(serie: Array<Tasa | null>, que: string): string {
  const validos = serie.filter((s): s is Tasa => s !== null);
  if (!validos.length) return `${que}: sin datos`;
  const maxL = Math.max(...validos.map((s) => s.lectura));
  const maxE = Math.max(...validos.map((s) => s.escritura));
  return `${que}: lectura hasta ${formatoTasa(maxL)}, escritura hasta ${formatoTasa(maxE)}`;
}

function TasaApp({ app }: { app: AppUso }) {
  return (
    <span className="tasa-app">
      <span className="tono-lectura">↓ {formatoTasa(app.lectura)}</span>
      <span className="tono-escritura">↑ {formatoTasa(app.escritura)}</span>
    </span>
  );
}

export function Actividad({ actividad }: { actividad: ActividadPanel | null }) {
  if (!actividad) return <Midiendo />;
  const a = actividad;
  const top = a.apps
    ? [...a.apps].sort((x, y) => Math.max(y.lectura, y.escritura) - Math.max(x.lectura, x.escritura)).slice(0, 5)
    : null;
  return (
    <div className="pestana-contenido">
      <div className="hero hero-tasas">
        <Cifra
          grande
          icono={<Flecha sentido="abajo" />}
          etiqueta="Lectura"
          valor={a.actual ? formatoTasa(a.actual.lectura) : '—'}
          tono="lectura"
        />
        <Cifra
          grande
          icono={<Flecha sentido="arriba" />}
          etiqueta="Escritura"
          valor={a.actual ? formatoTasa(a.actual.escritura) : '—'}
          tono="escritura"
        />
      </div>

      <Seccion titulo="Últimos 2 min">
        <Espejo serie={a.serie} alto={72} etiqueta={resumenEspejo(a.serie, 'Actividad del disco en los últimos 2 min')} />
        <div className="leyenda">
          <span className="tono-escritura">↑ Escritura</span>
          <span className="tono-lectura">↓ Lectura</span>
        </div>
      </Seccion>

      {a.discos.length > 0 && (
        <Seccion titulo="Discos">
          <div className="tarjetas">
            {a.discos.map((d) => (
              <Tarjeta
                key={d.id}
                titulo={d.nombre}
                subtitulo={d.volumenes.join(', ')}
                linea={
                  d.actual ? (
                    <span className="tasa-app">
                      <span className="tono-lectura">↓ {formatoTasa(d.actual.lectura)}</span>
                      <span className="tono-escritura">↑ {formatoTasa(d.actual.escritura)}</span>
                    </span>
                  ) : (
                    'Sin muestra'
                  )
                }
              >
                {d.serie.length > 0 && (
                  <Espejo serie={d.serie} alto={30} etiqueta={resumenEspejo(d.serie, d.nombre)} />
                )}
                <div className="tarjeta-nota">
                  Desde el arranque: {formatoTotal(d.leidos_total)} leídos · {formatoTotal(d.escritos_total)} escritos
                </div>
              </Tarjeta>
            ))}
          </div>
        </Seccion>
      )}

      <Seccion titulo="Quién usa el disco">
        {top === null ? (
          <Midiendo />
        ) : top.length === 0 ? (
          <p className="nota centrada">Ninguna app lee ni escribe ahora</p>
        ) : (
          <ListaApps
            etiqueta="Apps que más leen o escriben"
            apilado
            apps={top.map((app) => ({
              id: app.id,
              nombre: app.nombre,
              valor: <TasaApp app={app} />,
              accion: app.ver ? { id: app.ver, titulo: 'Mostrar en Finder' } : null,
            }))}
          />
        )}
        {a.apps_incompletas && <p className="nota">Los procesos del sistema no se pueden medir sin permisos</p>}
      </Seccion>

      {a.monitor && (
        <div className="acciones-centro">
          <BotonAccion accion={accionDe(a.monitor, MONITOR)} />
        </div>
      )}
    </div>
  );
}
