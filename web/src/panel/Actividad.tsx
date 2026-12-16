// The Actividad tab (D3, D4): disk reads and writes, per physical disk and
// per app.

import { accionDe } from './accion';
import { Midiendo } from './Midiendo';
import { useTextos, type Textos } from './textos';
import type { ActividadPanel, AppUso, Tasa } from './tipos';
import { BotonAccion } from './ui/Boton';
import { Cifra } from './ui/Cifra';
import { Flecha } from './ui/iconos';
import { ListaApps } from './ui/ListaApps';
import { Seccion } from './ui/Seccion';
import { Espejo } from './ui/Serie';
import { Tarjeta } from './ui/Tarjeta';

function resumenEspejo(t: Textos, serie: Array<Tasa | null>, que: string): string {
  const validos = serie.filter((s): s is Tasa => s !== null);
  if (!validos.length) return `${que}: ${t.sinDatos}`;
  const maxL = Math.max(...validos.map((s) => s.lectura));
  const maxE = Math.max(...validos.map((s) => s.escritura));
  return t.resumenEspejo(que, t.tasa(maxL), t.tasa(maxE));
}

function TasaApp({ app }: { app: AppUso }) {
  const t = useTextos();
  return (
    <span className="tasa-app">
      <span className="tono-lectura">↓ {t.tasa(app.lectura)}</span>
      <span className="tono-escritura">↑ {t.tasa(app.escritura)}</span>
    </span>
  );
}

export function Actividad({ actividad }: { actividad: ActividadPanel | null }) {
  const t = useTextos();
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
          etiqueta={t.lectura}
          valor={a.actual ? t.tasa(a.actual.lectura) : '—'}
          tono="lectura"
        />
        <Cifra
          grande
          icono={<Flecha sentido="arriba" />}
          etiqueta={t.escritura}
          valor={a.actual ? t.tasa(a.actual.escritura) : '—'}
          tono="escritura"
        />
      </div>

      <Seccion titulo={t.ultimos2min}>
        <Espejo serie={a.serie} alto={72} etiqueta={resumenEspejo(t, a.serie, t.actividadDelDisco)} />
        <div className="leyenda">
          <span className="tono-escritura">↑ {t.escritura}</span>
          <span className="tono-lectura">↓ {t.lectura}</span>
        </div>
      </Seccion>

      {a.discos.length > 0 && (
        <Seccion titulo={t.discos}>
          <div className="tarjetas">
            {a.discos.map((d) => (
              <Tarjeta
                key={d.id}
                titulo={d.nombre}
                subtitulo={d.volumenes.join(', ')}
                linea={
                  d.actual ? (
                    <span className="tasa-app">
                      <span className="tono-lectura">↓ {t.tasa(d.actual.lectura)}</span>
                      <span className="tono-escritura">↑ {t.tasa(d.actual.escritura)}</span>
                    </span>
                  ) : (
                    t.sinMuestra
                  )
                }
              >
                {d.serie.length > 0 && (
                  <Espejo serie={d.serie} alto={30} etiqueta={resumenEspejo(t, d.serie, d.nombre)} />
                )}
                <div className="tarjeta-nota">
                  {t.desdeElArranque(t.total(d.leidos_total), t.total(d.escritos_total))}
                </div>
              </Tarjeta>
            ))}
          </div>
        </Seccion>
      )}

      <Seccion titulo={t.quienUsaElDisco}>
        {top === null ? (
          <Midiendo />
        ) : top.length === 0 ? (
          <p className="nota centrada">{t.ningunaApp}</p>
        ) : (
          <ListaApps
            etiqueta={t.appsQueLeen}
            apilado
            apps={top.map((app) => ({
              id: app.id,
              nombre: app.nombre,
              valor: <TasaApp app={app} />,
              accion: app.ver ? { id: app.ver, titulo: t.mostrarEnFinder } : null,
            }))}
          />
        )}
        {a.apps_incompletas && <p className="nota">{t.procesosSinPermisos}</p>}
      </Seccion>

      {a.monitor && (
        <div className="acciones-centro">
          <BotonAccion accion={accionDe(a.monitor, t.abrirMonitor)} />
        </div>
      )}
    </div>
  );
}
