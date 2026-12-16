// Temperatures and fans (S5): a section of the Sistema tab, self-contained so
// the tab only has to place it. Rust groups the raw sensors (CPU, its
// performance and efficiency cores, GPU, chip, SSD, battery, other); each
// group shows its average, and its hottest sensor when they differ.

import { Midiendo } from './Midiendo';
import { useTextos, type Textos } from './textos';
import type { GrupoTemperatura, SensoresPanel, TemperaturaPanel, VentiladorPanel } from './tipos';
import { Barra } from './ui/Barra';
import { FilaDetalle } from './ui/FilaDetalle';
import { Seccion } from './ui/Seccion';

type Tono = 'ok' | 'aviso' | 'critico';

/** Above these averages (°C) a group turns amber, then red. Chips run hot by
 *  design; a battery or an SSD does not. */
const UMBRALES: Record<GrupoTemperatura, [number, number]> = {
  cpu: [90, 100],
  cpu_rendimiento: [90, 100],
  cpu_eficiencia: [90, 100],
  gpu: [90, 100],
  chip: [90, 100],
  otros: [90, 100],
  ssd: [70, 80],
  bateria: [40, 50],
};

/** The colour of a temperature, or none while it is ordinary. Pure, for tests. */
export function tonoTemperatura(grupo: GrupoTemperatura, celsius: number): Tono | undefined {
  const [aviso, critico] = UMBRALES[grupo];
  if (celsius >= critico) return 'critico';
  if (celsius >= aviso) return 'aviso';
  return undefined;
}

/** The cores' rows hang under the CPU row. */
const SUBGRUPO: GrupoTemperatura[] = ['cpu_rendimiento', 'cpu_eficiencia'];

function FilaTemperatura({ x, t }: { x: TemperaturaPanel; t: Textos }) {
  const grados = (c: number) => t.grados(t.numero(c));
  const nombre = t.grupoTemperatura[x.grupo];
  const conMaxima = x.sensores > 1 && Math.round(x.maxima) > Math.round(x.celsius);
  return (
    <div
      role="listitem"
      aria-label={t.temperaturaDe(nombre, grados(x.celsius), grados(x.maxima))}
      className={SUBGRUPO.includes(x.grupo) ? 'sensor-sub' : undefined}
    >
      <FilaDetalle
        nombre={nombre}
        tono={tonoTemperatura(x.grupo, x.celsius)}
        valor={
          <>
            {conMaxima && <span className="sensor-maxima">{t.maximaDe(grados(x.maxima))}</span>}
            {grados(x.celsius)}
          </>
        }
      />
    </div>
  );
}

function FilaVentilador({ v, solo, t }: { v: VentiladorPanel; solo: boolean; t: Textos }) {
  const nombre = solo ? t.ventilador : t.ventiladorN(v.numero);
  const rpm = (n: number) => t.rpm(t.entero(Math.round(n)));
  const rango = v.minimo !== null && v.maximo !== null && v.maximo > v.minimo ? [v.minimo, v.maximo] : null;
  return (
    <div role="listitem" className="sensor-ventilador">
      <FilaDetalle nombre={nombre} valor={v.rpm === null ? '—' : rpm(v.rpm)} />
      {rango && v.rpm !== null && (
        <>
          <Barra fraccion={(v.rpm - rango[0]) / (rango[1] - rango[0])} color="var(--cpu)" />
          <span className="sensor-rango">{t.rangoRpm(t.entero(rango[0]), t.entero(rango[1]))}</span>
        </>
      )}
    </div>
  );
}

export function Sensores({ sensores }: { sensores: SensoresPanel | null }) {
  const t = useTextos();
  if (!sensores) {
    return (
      <Seccion titulo={t.temperaturas}>
        <Midiendo />
      </Seccion>
    );
  }
  const { temperaturas, ventiladores } = sensores;
  if (!temperaturas.length && !ventiladores.length) {
    return (
      <Seccion titulo={t.temperaturas}>
        <p className="nota centrada">{t.sinSensores}</p>
      </Seccion>
    );
  }
  return (
    <>
      {temperaturas.length > 0 && (
        <Seccion titulo={t.temperaturas}>
          <div className="detalles" role="list">
            {temperaturas.map((x) => (
              <FilaTemperatura key={x.grupo} x={x} t={t} />
            ))}
          </div>
        </Seccion>
      )}
      {ventiladores.length > 0 && (
        <Seccion titulo={t.ventiladores}>
          <div className="detalles" role="list">
            {ventiladores.map((v) => (
              <FilaVentilador key={v.numero} v={v} solo={ventiladores.length === 1} t={t} />
            ))}
          </div>
        </Seccion>
      )}
    </>
  );
}
