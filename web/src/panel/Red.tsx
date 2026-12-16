// The Red tab (S3): download and upload, the connection, per interface and
// per app. The public IP and the Wi-Fi name only appear when the user turned
// them on in Ajustes › Red; Rust sends `null` otherwise.

import { accionDe } from './accion';
import { Midiendo } from './Midiendo';
import { useTextos, type Textos } from './textos';
import type { AppRed, RedPanel, Tasa, TasaRed } from './tipos';
import { BotonAccion } from './ui/Boton';
import { Cifra } from './ui/Cifra';
import { FilaDetalle } from './ui/FilaDetalle';
import { Flecha } from './ui/iconos';
import { ListaApps } from './ui/ListaApps';
import { Seccion } from './ui/Seccion';
import { Espejo } from './ui/Serie';
import { Tarjeta } from './ui/Tarjeta';

/** The mirrored chart draws reads below and writes above: download below, upload above. */
function comoEspejo(serie: Array<TasaRed | null>): Array<Tasa | null> {
  return serie.map((s) => (s ? { lectura: s.bajada, escritura: s.subida } : null));
}

function resumen(t: Textos, serie: Array<TasaRed | null>, que: string): string {
  const validos = serie.filter((s): s is TasaRed => s !== null);
  if (!validos.length) return `${que}: ${t.sinDatos}`;
  return t.resumenRed(
    que,
    t.tasa(Math.max(...validos.map((s) => s.bajada))),
    t.tasa(Math.max(...validos.map((s) => s.subida))),
  );
}

function Tasas({ tasa }: { tasa: TasaRed }) {
  const t = useTextos();
  return (
    <span className="tasa-app">
      <span className="tono-lectura">↓ {t.tasa(tasa.bajada)}</span>
      <span className="tono-escritura">↑ {t.tasa(tasa.subida)}</span>
    </span>
  );
}

function SinMedir({ texto }: { texto: string }) {
  return <span className="sin-medir">{texto}</span>;
}

function Conexion({ red }: { red: RedPanel }) {
  const t = useTextos();
  const c = red.conexion;
  if (!c) return <p className="nota centrada">{t.sinConexion}</p>;
  const ms = red.latencia_ms;
  return (
    <div className="detalles">
      <FilaDetalle
        nombre={t.interfaz}
        valor={c.nombre === c.interfaz ? c.interfaz : `${c.nombre} (${c.interfaz})`}
      />
      {red.ssid && (
        <FilaDetalle
          nombre={t.redWifi}
          valor={
            red.ssid.nombre ?? <SinMedir texto={red.ssid.sin_permiso ? t.sinPermisoUbicacion : t.sinWifi} />
          }
          tono={red.ssid.sin_permiso ? 'aviso' : undefined}
        />
      )}
      <FilaDetalle nombre="IPv4" valor={c.ipv4 ?? <SinMedir texto="—" />} />
      {c.ipv6 && <FilaDetalle nombre="IPv6" valor={<span className="texto-ip">{c.ipv6}</span>} />}
      <FilaDetalle nombre={t.router} valor={c.router ?? <SinMedir texto="—" />} />
      {c.router && (
        <FilaDetalle
          nombre={t.latencia}
          valor={ms === null ? <SinMedir texto={t.sinRespuesta} /> : t.milisegundos(t.numero(ms, ms < 10 ? 1 : 0))}
        />
      )}
      {red.ip_publica_activa && (
        <FilaDetalle nombre={t.ipPublica} valor={red.ip_publica ?? <SinMedir texto={t.consultando} />} />
      )}
    </div>
  );
}

export function Red({ red }: { red: RedPanel | null }) {
  const t = useTextos();
  if (!red) return <Midiendo />;
  const r = red;
  const top: AppRed[] | null = r.apps
    ? [...r.apps].sort((a, b) => b.bajada + b.subida - (a.bajada + a.subida)).slice(0, 5)
    : null;
  return (
    <div className="pestana-contenido">
      <div className="hero hero-tasas">
        <Cifra
          grande
          icono={<Flecha sentido="abajo" />}
          etiqueta={t.bajada}
          valor={r.actual ? t.tasa(r.actual.bajada) : '—'}
          tono="lectura"
        />
        <Cifra
          grande
          icono={<Flecha sentido="arriba" />}
          etiqueta={t.subida}
          valor={r.actual ? t.tasa(r.actual.subida) : '—'}
          tono="escritura"
        />
      </div>

      <Seccion titulo={t.ultimos2min}>
        <Espejo serie={comoEspejo(r.serie)} alto={72} etiqueta={resumen(t, r.serie, t.traficoDeRed)} />
        <div className="leyenda">
          <span className="tono-escritura">↑ {t.subida}</span>
          <span className="tono-lectura">↓ {t.bajada}</span>
        </div>
      </Seccion>

      <Seccion titulo={t.conexion}>
        <Conexion red={r} />
      </Seccion>

      {r.interfaces.length > 0 && (
        <Seccion titulo={t.interfaces}>
          <div className="tarjetas">
            {r.interfaces.map((i) => (
              <Tarjeta
                key={i.id}
                titulo={i.nombre}
                subtitulo={i.principal ? `${i.id} · ${t.principal}` : i.id}
                linea={i.actual ? <Tasas tasa={i.actual} /> : t.sinMuestra}
              >
                <div className="tarjeta-nota">{t.enTotal(t.total(i.bajados_total), t.total(i.subidos_total))}</div>
              </Tarjeta>
            ))}
          </div>
        </Seccion>
      )}

      <Seccion titulo={t.quienUsaLaRed}>
        {top === null ? (
          <Midiendo />
        ) : top.length === 0 ? (
          <p className="nota centrada">{t.ningunaAppRed}</p>
        ) : (
          <ListaApps
            etiqueta={t.appsQueMasRed}
            apilado
            apps={top.map((a) => ({ id: a.id, nombre: a.nombre, valor: <Tasas tasa={a} /> }))}
          />
        )}
      </Seccion>

      {r.monitor && (
        <div className="acciones-centro">
          <BotonAccion accion={accionDe(r.monitor, t.abrirMonitor)} />
        </div>
      )}
    </div>
  );
}
