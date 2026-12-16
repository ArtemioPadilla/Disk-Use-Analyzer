# E8 · Paridad con Stats e iStat Menus: plan de implementación

Mapa comparativo y razones: [2026-12-10-paridad-stats-istat.md](2026-12-10-paridad-stats-istat.md).
Este documento es el detalle: historias, tareas, archivos, interfaces, pruebas y
criterios de aceptación. Los identificadores (D1, B4…) son los del mapa; las
historias del panel (PN.x) son nuevas.

**Objetivo:** que nadie necesite otro monitor de barra para vigilar el disco, sin
convertir la app en un monitor general, y con un panel a la altura de Stats.

## Decisión de partida: E4.3a, panel anclado al icono

Decidido el 10 de diciembre de 2026, a la vista de los paneles de Stats:

- **Clic izquierdo** en el icono abre un **panel** anclado debajo, como los de Stats.
- **Clic derecho** (o ⌃clic) abre el **menú nativo** de hoy, con todas sus acciones y
  ajustes.

El panel es una ventana de Tauri sin bordes, con el efecto `Popover` de macOS. Dentro
corre un frontend React propio, ligero y sin Plotly, que reutiliza los formatos, los
colores y los tipos de la web. Los datos llegan de Rust por comandos y eventos de
Tauri, **sin arrancar el servidor Python**. Así se cierra la rebanada C (E4.3) sin
duplicar la visualización, que es lo que temían las dos revisiones de E4.3a.

Esto cambia el plan anterior en tres cosas:

1. **Las gráficas van en el panel, no en el menú.** La antigua P0.4 («gráficas
   pequeñas en el menú») desaparece. El menú se queda con texto y acciones.
2. **Lo que muestra cada historia de disco y memoria** (volúmenes, actividad, salud,
   historial, memoria, CPU) es una sección del panel. El menú solo gana las filas
   que lleven a una acción.
3. **El panel llega antes que las métricas nuevas.** Con los datos de hoy (anillo por
   categorías, libre, purgable, limpiezas, swap con culpable, análisis) ya se puede
   construir un panel útil. Cada historia posterior le añade una sección.

## Patrón visual (tomado de Stats, adaptado)

Todos los paneles de Stats repiten la misma estructura, y el nuestro la sigue. Las
diferencias con Stats van en negrita.

1. **Cabecera.** Título al centro, ajustes a la izquierda y la pista del atajo a la
   derecha. **Debajo van las pestañas: Disco · Actividad · Memoria · CPU.** Stats usa
   un panel por icono; nosotros tenemos un solo icono.
2. **Bloque principal.** Un anillo grande y, a su derecha, 3 o 4 cifras con icono.
   **Nuestro anillo es el reparto por categorías del icono, no un porcentaje.**
3. **Historial.** Una gráfica con título centrado («Últimas 24 h»). Lectura y
   escritura van en espejo: escritura arriba en rojo, lectura abajo en azul.
4. **Detalles.** Pares de nombre y valor con un punto del color del anillo, más una
   barra apilada cuando hay partes (memoria).
5. **Tarjetas.** Una por volumen o por disco físico, con barra de uso, «N GB de N GB
   libres» y una mini-gráfica.
6. **Listas de procesos.** Con el icono de la app. **Agrupadas por app**, sin
   helpers sueltos ni nombres repetidos.
7. **Acciones.** **Cada fila que tenga algo que hacer lleva su botón** (Liberar…,
   Cerrar…, Expulsar…, Ver en el analizador). Stats no tiene ninguno.

Mismos colores para lo mismo en todo el panel, y separadores de sección con el
título centrado.

**Nada de las capturas usadas como referencia entra en el repo**: salían datos de una
máquina real (regla del repo público). Se describen patrones, no se incluyen
imágenes.

## Alcance

Este plan está escrito para el alcance recomendado en **E8.a**: el panel, las Fases
de disco, plataforma y distribución, más S1 (memoria completa) y S2 (CPU mínima).
Para S3–S7 y B12, solo deja el diseño ([§10](#10-diseño-sin-tareas-s3s7-y-b12)). La
Fase 5 queda fuera.

**Actualización del 16 de diciembre de 2026:** E8.a se decidió por el monitor completo
(«implementa absolutamente todo») y S3–S7 están implementadas; la §10 dice cómo y qué
falta comprobar en un Mac. B12 sigue bloqueada por R5.

**Cómo usar este plan.** Épica: #107. Cada historia es un issue y un PR. Al abrir el PR, escribe
su número en la línea **PR**; al mergearlo, marca la historia y sus tareas. El PR
lleva `Closes #N`. Las tareas van en orden: la primera de cada historia es una
prueba que falla.

---

## 1. Reglas para todo el plan

- **Nada nuevo borra.** El panel no tiene acciones propias: cada botón dispara un
  **id de menú que existe en ese momento** (`liberar:caches`, `cerrar:<app>`…). Rust
  lo despacha por la misma función que el menú, con la misma confirmación nativa. Lo
  que el menú no puede hacer, el panel tampoco (PN.3 lo fija con un test).
- **El panel no conoce rutas ni comandos.** Recibe cifras, textos e ids opacos. Un
  test de Rust falla si `EstadoPanel` serializa una ruta o un comando.
- **La verja sigue siendo la única puerta.** P0.1 cierra el único camino que hoy no
  pasa por ella.
- **Ningún aviso de permisos nuevo.** Lo que necesite Ubicación, Bluetooth o Acceso
  total al disco se queda apagado o se degrada en silencio, como `categorias.rs`.
- **El icono nunca muere.** Ningún fallo de un lector nuevo, de la ventana del panel
  ni del webview puede tumbar el poller ni el menú. Si el panel no puede abrirse, el
  clic izquierdo abre el menú.
- **Coste declarado.** Cada lector nuevo declara en un comentario cuánto cuesta una
  lectura y por qué su intervalo es el que es. Lo caro solo se mide con el panel
  abierto en la pestaña que lo enseña.
- **Separar FFI de interpretación.** Cada lector tiene una parte fina que llama a
  macOS y una función pura que interpreta. Las pruebas cubren la parte pura con
  fixtures sintéticos y corren en cualquier runner. La parte FFI se prueba en el job
  de Rust de `macos-latest` con aserciones de forma, nunca de valor.
- **El panel se diseña sin Mac.** El frontend del panel tiene una fuente de datos
  falsa y se previsualiza en un navegador (`npm run panel:dev`). Las capturas de
  diseño se hacen con Playwright sobre datos sintéticos.
- **Comprobado en pantalla.** Toda historia que cambie el panel o el menú termina con
  una tarea «revisar en un Mac real». El PR dice qué se vio y qué no.
- **Repo público.** Ningún dato medido en un Mac concreto en issues, PR, commits,
  documentos, fixtures ni capturas.
- **Idioma.** Los mensajes de cara al usuario, en español. Los comentarios de código
  siguen la convención vigente (E6.5 sigue abierta).
- **Antes de mergear,** CI en verde: `clippy -D warnings`, `cargo test`, `pytest` y
  `npm test`.

## 2. Dependencias nuevas

Comprobadas el 10 de diciembre de 2026.

| Dependencia | Versión | Para qué | Historias |
|---|---|---|---|
| Tauri, feature `macos-private-api` + `app.macOSPrivateApi: true` | 2.11 | Ventana del panel transparente con efecto `Popover`. No afecta: la app no va a la App Store | PN.1 |
| `vite` + `@vitejs/plugin-react` (devDeps de `web/`) | las compatibles con la Vite de Astro 4 | Build separado del panel | PN.2 |
| `objc2-io-kit` (sin features por defecto) | 0.3.2 | `IOBSDNameMatching`, `IOServiceGetMatchingService`, `IORegistryEntryGetParentIterator`, `IORegistryEntryCreateCFProperty`, `IOObjectConformsTo`, `IORegistryEntryGetRegistryEntryID`, `IOCreatePlugInInterfaceForService`, `IODestroyPlugInInterface` | D3, D5 |
| `objc2-disk-arbitration` | 0.3.2 | `DASessionCreate`, `DADiskCreateFromBSDName`, `DADiskCopyDescription`, claves `kDADiskDescription*` | D1 |
| `rusqlite` (feature `bundled`) | 0.44 | Historial | P0.3, D7–D9 |
| `tauri-plugin-global-shortcut` | 2.4 | Atajo global | B5 |
| `tauri-plugin-updater` | 2.14 | Autoactualización | R2 |

Ya disponibles:

- **`libc` 0.2.189:** `getmntinfo`, `proc_listallpids`, `proc_pidpath`,
  `proc_pid_rusage`, `rusage_info_v4` (`ri_diskio_bytesread/written`,
  `ri_phys_footprint`), `host_statistics64`, `vm_statistics64` y `HOST_VM_INFO64`.
- **Tauri 2.11:**
  - `TrayIconEvent::Click` trae `rect` (la posición y el tamaño del icono, para
    anclar el panel) y `button`.
  - `show_menu_on_left_click(false)` deja el menú solo en clic derecho.
  - `WebviewWindowBuilder` tiene `transparent`, `effects` (`Popover`, `HudWindow`) y
    `visible_on_all_workspaces`.
- **`tray-icon` 0.24:** `ns_status_item()` mediante `TrayIcon::with_inner_tray_icon`,
  para B2 y B10.

La interfaz SMART de NVMe no está en los bindings: se declara a mano (D5).

## 3. Orden y dependencias

```
P0.1 ─────────────────────────────────────────────────────► B4
P0.2 ─┬─► PN.3 ─► PN.4 ─┬─► D1 ─┬─► D2
      │                  │       ├─► D3 ─┬─► D4 ─┬─► D9
      │                  │       │       │       └─► S1 ─► S2
      │                  │       │       └─► B2, B3
      │                  │       └─► D5 ─► D6
      │                  └─► P0.3 ─► D7 ─► D8
      └─► B1
PN.1 ─► PN.3            PN.2 ─► PN.4            PN.5 tras PN.4
P0.5 ─► B2, B10
R1 ─► R2 ;  R3 ─► R4 ;  R5 (decisión) ─► B12
```

| # | Historia | Talla | PR |
|---|---|---|---|
| 1 | [P0.1](#p01-los-agentes-de-fondo-pasan-por-el-motor) Los agentes de fondo pasan por el motor | M | |
| 2 | [P0.2](#p02-capa-de-lectores-con-muestreo) Capa de lectores con muestreo | M | |
| 3 | [PN.1](#pn1-la-ventana-del-panel) La ventana del panel | M | |
| 4 | [PN.2](#pn2-el-frontend-del-panel) El frontend del panel | M | |
| 5 | [PN.3](#pn3-el-puente-entre-rust-y-el-panel) El puente entre Rust y el panel | M | |
| 6 | [PN.4](#pn4-pestaña-disco-con-los-datos-de-hoy) Pestaña Disco con los datos de hoy | M | |
| 7 | [PN.5](#pn5-teclado-voiceover-y-movimiento) Teclado, VoiceOver y movimiento | S | |
| 8 | [D1](#d1-todos-los-volúmenes) Todos los volúmenes | M | |
| 9 | [D2](#d2-analizar-un-volumen) Analizar un volumen | S | |
| 10 | [D3](#d3-actividad-de-lectura-y-escritura) Actividad de lectura y escritura | M | |
| 11 | [D4](#d4-quién-usa-el-disco) Quién usa el disco | M | |
| 12 | [D5](#d5-salud-smart-nvme) Salud SMART (NVMe) | M | |
| 13 | [D6](#d6-aviso-de-salud-del-disco) Aviso de salud del disco | S | |
| 14 | [P0.3](#p03-historial-persistente) Historial persistente | M | |
| 15 | [D7](#d7-historial-en-el-panel-y-en-la-web) Historial en el panel y en la web | M | |
| 16 | [D8](#d8-al-ritmo-actual-se-llena-en) «Al ritmo actual, se llena en…» | S | |
| 17 | [D9](#d9--e42-crecimiento-brusco-con-culpable) = E4.2 Crecimiento brusco con culpable | M | |
| 18 | [S1](#s1-pestaña-memoria) Pestaña Memoria | M | |
| 19 | [S2](#s2-pestaña-cpu) Pestaña CPU | S | |
| 20 | [B4](#b4-reglas-de-aviso) Reglas de aviso | M | |
| 21 | [B5](#b5-atajo-global) Atajo global | S | |
| 22 | [B6](#b6-monitor-de-actividad-en-su-pestaña) Monitor de Actividad en su pestaña | S | |
| 23 | [B7](#b7-exportar-importar-y-restablecer-ajustes) Exportar, importar y restablecer ajustes | S | |
| 24 | [P0.5](#p05-acceso-al-botón-de-la-barra) Acceso al botón de la barra | S | |
| 25 | [B10](#b10-voiceover-en-el-icono) VoiceOver en el icono | S | |
| 26 | [R1](#r1--e51-certificado-autofirmado) = E5.1 Certificado autofirmado | S | |
| 27 | [R2](#r2-autoactualización) Autoactualización | M | |
| 28 | [R3](#r3--e53-intel) = E5.3 Intel | M | |
| 29 | [R4](#r4-homebrew) Homebrew | S | |
| 30 | [B1](#b1-intervalo-y-pausa) Intervalo y pausa | S | |
| 31 | [B2](#b2-etiqueta-con-plantilla) Etiqueta con plantilla | M | |
| 32 | [B3](#b3-segundo-ítem-de-actividad) Segundo ítem de actividad | S | |
| 33 | [B8](#b8-colores) Colores | S | |
| 34 | [B9](#b9-primera-ejecución) Primera ejecución | M | |
| 35 | [B11](#b11-inglés) Inglés | L | |

P0.1 va primero porque es seguridad y porque B4 automatiza. **El panel (PN.1–PN.4)
va antes que las métricas nuevas**: con lo que ya medimos da un panel útil, y cada
historia posterior llega con su sección ya diseñada. PN.1 y PN.2 son independientes
y pueden ir en paralelo.

## 4. Decisiones que este plan da por tomadas

| | Decisión | Lo que asume el plan | Si eliges otra cosa |
|---|---|---|---|
| E4.3a | Ventana de la rebanada C | **Decidida:** panel con webview anclado al icono; clic izquierdo para el panel, derecho para el menú | — |
| E8.a | Alcance | Panel + disco + plataforma + distribución + S1 + S2. **Decidida el 16 de diciembre de 2026: monitor completo**, S3–S7 incluidas | B12 espera a R5 |
| E8.b | Dónde viven los ajustes nuevos | Valores sueltos: menú nativo (clic derecho) y `NSAlert` con campo de texto. Reglas: la página `/settings` de la web, que escribe `reglas.json` en el directorio de config de la app | Un editor de reglas dentro del panel, que es posible pero agranda PN.x |
| E8.c | Llamadas externas | Ninguna, salvo comprobar actualizaciones en `github.com` (desactivable; B9 pregunta) | Sin R2, o solo manual |
| E8.d | Almacén del historial | SQLite: Rust escribe, Python lee con `sqlite3` de la biblioteca estándar | P0.3 y D7 |
| E8.e | Inglés | Sí, con el español como referencia | Sin B11 |

---

## 5. Fase 0 · Precondiciones

### P0.1: Los agentes de fondo pasan por el motor

- [x] **Issue:** #72
- **PR:**

`agents_manager.py` lleva comandos propios: `rm -rf ~/Library/Caches/*`,
`rm -rf /tmp/*`, `docker system prune -f` y `find ~/Library/Logs … -delete`. Los
ejecuta con `subprocess.run(cmd, shell=True)` cuando llega
`POST /api/agents/{id}/run?confirm=true`, y ninguno pasa por `puede_borrarse`. Hay
dos problemas más:

- `rm -rf ~/Library/Caches/*` es justo el comando que E2.1 tuvo que sustituir.
- `docker system prune -f` borra contenedores parados, que la regla de Docker del
  menú nunca toca.

**Archivos:** `agents_manager.py`, `disk_analyzer_web.py`, `tests/test_agents.py`,
`tests/test_agents_api.py`, `web/src/components/AgentsPanel.tsx`, `CLAUDE.md`

**Diseño**

Cada agente nombra **ids de regla** en lugar de comandos. Los comandos salen de
`DiskAnalyzerCore(...).limpieza_rapida()`, pasado por `limpiezas_rapidas()`.

```python
AGENT_DEFINITIONS = {
    "cache_cleaner": {"name": "Limpiador de cachés", "interval_hours": 168,
                      "reglas": "regenera:caches"},   # every 'regenera' rule in the Cachés category
    "docker_pruner": {"name": "Caché de build de Docker", "interval_hours": 24,
                      "reglas": ["docker_build"]},    # never images, containers or volumes
    "log_rotator":   {"name": "Logs", "interval_hours": 168, "reglas": ["logs"]},
    "downloads_watcher": {..., "reglas": []},          # report only
    "node_scout":        {..., "reglas": []},          # report only
}
```

- `run_agent(dry_run=True)` devuelve `would_run` con los comandos que daría el motor
  en ese momento.
- `run_agent(dry_run=False)` ejecuta esos mismos comandos y mide lo liberado como
  hasta ahora.
- Si una regla no sale en `limpieza_rapida()`, el agente no ejecuta nada y lo dice.

**Tareas**

- [x] Prueba que falla: ninguna definición contiene `rm `, `-delete`, `prune` ni la
  clave `commands`
- [x] Prueba que falla: con `limpieza_rapida` sustituido por una lista falsa,
  `would_run` es exactamente su `command` filtrado por ids, y un id ausente no
  ejecuta nada
- [x] Prueba que falla: `docker_pruner` nunca produce una regla con consecuencia
  distinta de `regenera`
- [x] Sustituir `commands` por `reglas` y resolverlas contra el motor
- [x] El panel de agentes de la web muestra reglas (título y consecuencia), no
  comandos
- [x] Añadir el camino a la lista de `CLAUDE.md` («Safety invariant: the deletion
  gate»)

**Hecho cuando**

- [x] Ningún agente puede ejecutar un comando que no haya pasado por la verja.
- [x] La simulación y la ejecución muestran los mismos comandos.
- [x] `CLAUDE.md` nombra los cuatro caminos que borran.

**Seguridad**

- Un test de mutación: si `run_agent` vuelve a aceptar una cadena de comando, falla.
- El planificador sigue siendo siempre simulación.

### P0.2: Capa de lectores con muestreo

- [x] **Issue:** #73
- **PR:**

Hoy, en `lib.rs`, un solo bucle lee el disco cada 5 s y el swap con su culpable cada
12 vueltas. Las historias siguientes añaden lectores con intervalos muy distintos, y
el panel necesita leer el último valor de cada uno en cualquier momento.

**Archivos:** `desktop/src-tauri/src/muestreo.rs (nuevo)`, `desktop/src-tauri/src/lib.rs`

**Interfaces**

```rust
/// What a reader produced. Consumers match on what they care about.
pub enum Muestra {
    Disco(DiskUsage),
    Swap(u64),
    Volumenes(Vec<Volumen>),          // D1
    Actividad(Vec<ActividadDisco>),   // D3
    Salud(Option<Salud>),             // D5
    Memoria(Memoria),                 // S1
    Cpu(f32),                         // S2
}

pub trait Lector: Send {
    fn nombre(&self) -> &'static str;
    /// May change at runtime: D3 samples every second only while the panel shows it.
    fn intervalo(&self, demanda: &Demanda) -> Duration;
    /// `None` means "could not read this time", never zero.
    fn leer(&mut self) -> Option<Muestra>;
}

/// What is on screen right now; readers use it to slow down when nobody looks.
pub struct Demanda { pub panel_abierto: bool, pub pestana: Option<Pestana>, pub etiqueta_actividad: bool }

pub struct Planificador { /* readers with their next due Instant */ }
impl Planificador {
    pub fn nuevo(lectores: Vec<Box<dyn Lector>>, pausado: Arc<AtomicBool>, demanda: Arc<Mutex<Demanda>>) -> Self;
    /// Pure scheduling: which readers are due at `ahora`, and when to wake next.
    pub fn vencidos(&mut self, ahora: Instant) -> (Vec<usize>, Instant);
    pub fn arrancar(self, salida: mpsc::Sender<Muestra>);
    /// Wakes the scheduler now (e.g. the panel just opened and wants fresh values).
    pub fn despertar(&self);
}
```

Un consumidor único (el hilo que hoy es el poller) recibe las `Muestra` y guarda la
última de cada tipo en `Arc<Mutex<Ultimas>>`. El menú, el panel (PN.3) y las reglas
(B4) leen de ahí.

**Tareas**

- [x] Pruebas puras de `vencidos` con un reloj falso: cada lector respeta su
  intervalo; el intervalo cambia con la `Demanda`; el siguiente despertar es el
  mínimo; con `pausado` no vence nada; un lector que devuelve `None` no retrasa a los
  demás; `despertar` adelanta lo vencido
- [x] `muestreo.rs` con el planificador
- [x] Mover la lectura de disco y la de swap a dos lectores; el poller pasa a
  consumir `Muestra`
- [ ] Revisar en un Mac real que el menú, el anillo y los avisos se comportan igual

**Hecho cuando**

- [ ] Sin cambios visibles: mismas cifras, mismos avisos, mismo ritmo.
- [x] Añadir un lector es implementar `Lector` y registrarlo en una línea.

**Seguridad**

- Un lector que entra en pánico no tumba el planificador: `leer()` va dentro de
  `catch_unwind`, y el lector se desactiva tras tres pánicos seguidos, con un
  registro.

### P0.3: Historial persistente

- [x] **Issue:** #85
- **PR:**
- **Depende de:** P0.2

**Archivos:** `desktop/src-tauri/src/historial.rs (nuevo)`,
`desktop/src-tauri/src/historial.sql (nuevo)`, `desktop/src-tauri/Cargo.toml`,
`desktop/src-tauri/src/lib.rs`

**Diseño**

Un fichero SQLite en el directorio de config de la app (`historial.sqlite`), en modo
WAL para que el servidor Python lo lea mientras la app escribe. El esquema vive en
`historial.sql`: Rust lo carga con `include_str!` y los tests de Python leen el mismo
fichero.

```sql
-- historial.sql (user_version = 1)
CREATE TABLE IF NOT EXISTS serie (
  metrica  TEXT    NOT NULL,            -- 'libre', 'purgable', 'swap', 'lectura', 'escritura', 'memoria', 'presion', 'cpu'
  volumen  TEXT    NOT NULL DEFAULT '', -- '' = boot volume; otherwise the volume id
  cubo     INTEGER NOT NULL,            -- unix seconds, start of the bucket
  ancho    INTEGER NOT NULL,            -- 60 or 600 seconds
  minimo   REAL, maximo REAL, suma REAL, n INTEGER,
  PRIMARY KEY (metrica, volumen, ancho, cubo)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS evento (
  ts INTEGER NOT NULL, tipo TEXT NOT NULL, bytes INTEGER, detalle TEXT  -- 'limpieza', 'aviso'
);
```

- **Escritura.** Un *upsert* acumula mínimo, máximo, suma y n en el cubo de 60 s, con
  una transacción por minuto. Escribe un hilo propio que recibe por canal.
- **Compactación.** Una vez por hora, los cubos de 60 s con más de 48 h pasan a cubos
  de 600 s.
- **Poda.** La retención es de 30 días por defecto (7, 30 o 90 elegibles).
- **Lectura.** `serie(metrica, volumen, desde, hasta) -> Vec<Punto>`. Donde no hay
  cubos no hay puntos, así que un reposo es un hueco, no un cero.
- **Eventos.** `liberar.rs` registra cada limpieza medida. D7 las marca en la gráfica
  y D8 no las confunde con una tendencia.
- **Tamaño esperado.** Unos 3 MB con ocho métricas. Se comprueba en la tarea de medir.
- **Fallos.** Si el fichero no se abre, el historial se desactiva en esa sesión y
  Ajustes lo dice. Nunca bloquea al poller.

**Tareas**

- [x] Pruebas con `Connection::open_in_memory()`: agregación; cambio de cubo;
  compactación conserva mínimo, máximo y media; poda; lectura con huecos sin ceros;
  migración por `user_version`
- [x] Prueba con un fichero temporal: un lector en WAL abierto mientras se escribe
  no bloquea
- [x] `historial.rs` y su hilo escritor; libre, purgable y swap desde el consumidor
  de P0.2
- [x] Menú › Ajustes › Historial: «Guardar historial», «Conservar: 7 / 30 / 90 días»
  y «Borrar historial…» con confirmación nativa
- [ ] Medir en un Mac real el tamaño tras 24 h y la CPU del hilo escritor

**Hecho cuando**

- [ ] Un reposo queda como hueco.
- [ ] El fichero no pasa de lo estimado tras la compactación.
- [ ] Borrar el historial lo vacía y la app sigue grabando.

**Seguridad**

- Solo cifras agregadas: ninguna ruta, nombre de archivo ni nombre de app.

### P0.5: Acceso al botón de la barra

- [x] **Issue:** #95
- **PR:**

B2 (etiqueta en doble línea) y B10 (etiqueta de VoiceOver) necesitan el
`NSStatusBarButton`.

**Archivos:** `desktop/src-tauri/src/barra.rs (nuevo)`

**Tareas**

- [x] `barra::con_boton(&TrayIcon, |&NSStatusBarButton| ...)` mediante
  `with_inner_tray_icon(|t| t.ns_status_item())`, en el hilo principal
- [ ] Revisar en un Mac real que el botón obtenido es el del icono (cambiarle el
  título de prueba)

**Hecho cuando**

- [x] B2 y B10 pueden llamar a `barra.rs` sin tocar Tauri.

---

## 6. El panel

### PN.1: La ventana del panel

- [x] **Issue:** #74
- **PR:**

**Archivos:** `desktop/src-tauri/src/panel.rs (nuevo)`, `desktop/src-tauri/src/lib.rs`,
`desktop/src-tauri/tauri.conf.json`, `desktop/src-tauri/Cargo.toml`,
`desktop/src-tauri/capabilities/panel.json (nuevo)`,
`desktop/src-tauri/capabilities/default.json`, `desktop/src/` (se borra la plantilla
de Tauri)

**Diseño**

- **Clics.** El `TrayIconBuilder` pasa a `show_menu_on_left_click(false)`, y el menú
  sigue en clic derecho. `on_tray_icon_event` recibe `Click { button: Left, rect, .. }`
  y alterna el panel.
- **Ventana.** Una `WebviewWindow` con etiqueta `panel` y estas propiedades:
  `decorations(false)`, `transparent(true)`, `effects(Popover)`, `resizable(false)`,
  `skip_taskbar(true)`, `always_on_top(true)`, `visible_on_all_workspaces(true)`,
  `shadow(true)` y `visible(false)`. La URL es la de `web/dist-panel/index.html`
  (PN.2). Ancho fijo de 340 pt; el alto lo pide el frontend con un comando (PN.3),
  hasta el 80 % del alto útil de la pantalla, y si no cabe, desplaza.
- **Posición.** Pura y testeable:

  ```rust
  /// Top-left of the panel: centred under the icon, clamped to the monitor's work area,
  /// 6 pt below the menu bar.
  pub fn posicion(icono: Rect, panel: Size, pantalla: Rect) -> Position;
  ```

  La pantalla es la del monitor que contiene el icono (`app.monitor_from_point`).
- **Pantalla completa y Spaces.** El `NSWindow` (`ns_window()`) recibe
  `collectionBehavior = canJoinAllSpaces | fullScreenAuxiliary` y un nivel de
  `NSPopUpMenuWindowLevel`. Así aparece sobre apps a pantalla completa, como Stats.
- **Cerrar.** Al perder el foco (`WindowEvent::Focused(false)`), con Esc o con otro
  clic en el icono. La trampa típica: perder el foco al pulsar el icono cierra el
  panel y el mismo clic lo vuelve a abrir. Para evitarlo, se ignora un clic que llegue
  menos de 250 ms después de un cierre por foco. Esa lógica es pura y tiene su test.
- **Vida.** La ventana se crea en el primer clic y al cerrarse se **oculta**, no se
  destruye, para que reabrir sea instantáneo. Tras 10 min oculta se destruye para
  liberar el proceso del webview. Se mide la memoria con el panel oculto y destruido.
- **Plan B.** Si la ventana no se puede crear (webview roto), el clic izquierdo abre
  el menú nativo y se registra una vez.
- **Seguridad del webview:**
  - Capacidad `panel.json` solo para la ventana `panel`: los comandos de PN.3 y
    `core:event:default`. Nada de `opener`, `fs` ni `shell`.
  - CSP estricta en `tauri.conf.json`: `default-src 'self'`, `script-src 'self'`,
    `style-src 'self' 'unsafe-inline'`, `img-src 'self' data:`,
    `connect-src ipc: http://ipc.localhost`.
  - `withGlobalTauri` pasa a `false`; el panel usa `@tauri-apps/api`.
- **Build.** `frontendDist` pasa de la plantilla `../src` a `../../web/dist-panel`, y
  `beforeBuildCommand` ejecuta `npm --prefix ../../web run build:panel`. Se borra
  `desktop/src/` (plantilla de Tauri sin uso).

**Tareas**

- [x] Pruebas puras de `posicion`: icono en el centro, pegado al borde derecho
  (con *notch*), en un segundo monitor a la izquierda (coordenadas negativas) y
  pantalla más baja que el panel
- [x] Prueba pura del filtro de clic tras cierre por foco
- [x] `panel.rs`: creación, mostrar, ocultar, destruir tras 10 min y plan B
- [x] Clic izquierdo y clic derecho, capacidades y CSP
- [x] `frontendDist`, `beforeBuildCommand` y borrar la plantilla
- [ ] Revisar en un Mac real: abrir y cerrar con clic, Esc y clic fuera; sobre una
  app a pantalla completa; en un segundo monitor; con el icono junto al *notch*
- [ ] Medir la memoria de la app con el panel nunca abierto, oculto y destruido

**Hecho cuando**

- [ ] Clic izquierdo abre el panel bajo el icono y clic derecho abre el menú de
  siempre.
- [ ] Reabrir el panel no tarda nada perceptible.
- [ ] Con el panel destruido, la memoria vuelve a la de antes de abrirlo (± ruido).

### PN.2: El frontend del panel

- [x] **Issue:** #75
- **PR:**

Puede ir en paralelo con PN.1: no necesita Mac.

**Archivos:** `web/vite.panel.config.ts (nuevo)`, `web/panel.html (nuevo)`,
`web/src/panel/ (nuevo)`, `web/package.json`, `web/src/lib/format.ts`,
`web/src/lib/categories.ts`

**Diseño**

- **Un build aparte** dentro de `web/`, para compartir React, `vitest` y
  `lib/format.ts` con la web sin duplicar dependencias. `npm run build:panel` genera
  `web/dist-panel/`, y `npm run panel:dev` sirve el panel en un navegador con datos
  falsos.
- **Sin Plotly.** El panel tiene que abrir al instante: los gráficos son SVG propios.
  Presupuesto: ≤ 150 KB de JS comprimido, que comprueba un test del build.
- **Fuente de datos intercambiable:**

  ```ts
  export interface Fuente {
    estado(): Promise<EstadoPanel>;
    suscribir(cb: (e: EstadoPanel) => void): () => void;
    accion(id: string): Promise<void>;            // a menu id, validated in Rust (PN.3)
    iconoApp(id: string): Promise<string | null>; // data: URL
    pedirAlto(px: number): void;
    pestana(p: Pestana): void;                    // tells Rust which tab is visible (Demanda)
  }
  export const fuenteTauri: Fuente;   // @tauri-apps/api invoke/listen
  export const fuenteFalsa: Fuente;   // synthetic fixtures, for panel:dev and tests
  ```

- **Componentes base** (`web/src/panel/ui/`):
  - `Cabecera` y `Pestanas`.
  - `Anillo`: segmentos SVG con hueco central, y una variante de porcentaje.
  - `Cifra`: icono, valor y etiqueta.
  - `Seccion`: título centrado con líneas a los lados.
  - `Serie`: línea o área SVG con huecos para los `null`, y una variante `Espejo`.
  - `BarraApilada`, `FilaDetalle` (punto, nombre, valor).
  - `Tarjeta`: título, barra, «N de N libres» y mini-serie.
  - `ListaApps`: icono, nombre, valor y botón opcional.
  - `Boton`: primario o secundario, y destructivo con texto de consecuencia.
- **Estilo:**
  - Tokens CSS (`--texto`, `--texto-2`, `--separador`, `--lectura` azul,
    `--escritura` rojo, colores de categoría).
  - Claro y oscuro con `prefers-color-scheme`, sobre fondo transparente para que se
    vea el efecto `Popover`.
  - Cifras con `font-variant-numeric: tabular-nums`; tipografía del sistema
    (`-apple-system`).
- **Colores de categoría:** los mismos de la paleta elegida en el menú; llegan en
  `EstadoPanel`, no se duplican en el frontend.

**Tareas**

- [x] Tests de componentes: `Serie` corta la línea en los `null`; `Anillo` con un
  segmento de 0 y con todos a `null`; `BarraApilada` suma 100 % aunque las partes
  redondeen; `ListaApps` sin icono usa un genérico
- [x] Test de presupuesto: el build del panel pasa de 150 KB comprimidos → falla
- [x] `vite.panel.config.ts`, `panel.html`, scripts y fuentes
- [x] Componentes base y una página de muestra con `fuenteFalsa`
- [x] Capturas con Playwright de la página de muestra en claro y oscuro (datos
  sintéticos), generadas con `npm run panel:capturas` (no se suben al repo)

**Hecho cuando**

- [x] `npm run panel:dev` muestra los componentes con datos falsos en claro y
  oscuro.
- [x] El build cabe en el presupuesto y no incluye Plotly.

### PN.3: El puente entre Rust y el panel

- [x] **Issue:** #76
- **PR:**
- **Depende de:** P0.2, PN.1

**Archivos:** `desktop/src-tauri/src/estado_panel.rs (nuevo)`, `desktop/src-tauri/src/panel.rs`,
`desktop/src-tauri/src/lib.rs`, `desktop/src-tauri/src/liberar.rs`,
`web/src/panel/tipos.ts (nuevo)`

**Diseño**

- **`EstadoPanel`** es un `struct` de serde que se construye con una función pura a
  partir de `Ultimas` (P0.2), `Ajustes`, el `Reparto` y las filas del liberador. Los
  campos de historias futuras son `Option` y aparecen cuando llegan.

  ```rust
  #[derive(Serialize)]
  pub struct EstadoPanel {
      pub version: u32,                        // 1
      pub disco: DiscoPanel,                   // total, libre, purgable, porcentaje, estado, categorias[{id, bytes: Option<u64>, color}]
      pub analisis: AnalisisPanel,             // inactivo | analizando | limpiando, lineas, fraccion
      pub swap: SwapPanel,                     // bytes, culpable: Option<{app, accion_cerrar}>
      pub acciones: Vec<AccionPanel>,          // {id, titulo, grupo, bytes, consecuencia}: the menu's own rows
      pub volumenes: Option<Vec<VolumenPanel>>, pub actividad: Option<ActividadPanel>,
      pub salud: Option<SaludPanel>, pub historial: Option<HistorialPanel>,
      pub memoria: Option<MemoriaPanel>, pub cpu: Option<CpuPanel>,
  }
  pub fn construir(u: &Ultimas, a: &Ajustes, r: &Reparto, filas: &[FilaMenu]) -> EstadoPanel;
  ```

  `web/src/panel/tipos.ts` es su reflejo en TypeScript. Un test de Rust serializa un
  `EstadoPanel` de ejemplo a un JSON de fixture, y un test del frontend comprueba que
  ese JSON cumple `tipos.ts`. Si uno cambia sin el otro, falla.
- **Comandos:**
  - `estado_panel() -> EstadoPanel`.
  - `accion(id: String)`: solo acepta un id que esté **ahora mismo** en el menú
    (`ids_vigentes()`). Lo despacha por la misma función que `on_menu_event`, que se
    extrae a `despachar(app, id)`. Si el id no es vigente, se rechaza y se registra.
  - `icono_app(id)`: el icono de una app que aparece en el estado (por id opaco, nunca
    por ruta), sacado con `NSWorkspace.iconForFile` a PNG de 32 px y guardado en
    caché.
  - `pedir_alto(px)`: ajusta el alto de la ventana, con un tope.
  - `pestana(p)`: actualiza la `Demanda` de P0.2.
- **Evento.** `panel:estado` se emite con el `EstadoPanel` en cada vuelta del
  consumidor, **solo mientras el panel está visible**. Al abrir se llama a
  `Planificador::despertar` para que las cifras estén frescas.

**Tareas**

- [x] Pruebas puras de `construir`: sin Acceso total al disco (Docker y «tus
  archivos» a `None`, nunca 0); durante un análisis; durante una limpieza;
  sin acciones
- [x] Prueba: `EstadoPanel` serializado no contiene `/`, `~`, `rm `, `find ` ni
  `docker ` en ningún valor (recorre el JSON)
- [x] Prueba: `accion` con un id vigente llega a `despachar`; con uno no vigente, con
  `liberar:` + algo inventado o con una ruta, no
- [x] Prueba de paridad: el fixture JSON de Rust cumple `tipos.ts`
- [x] Extraer `despachar` de `on_menu_event` sin cambiar el comportamiento del menú
- [x] Comandos, evento y `fuenteTauri`
- [ ] Revisar en un Mac real que el panel recibe cifras y que un botón abre la misma
  confirmación nativa que el menú

**Hecho cuando**

- [ ] El panel muestra lo mismo que el menú y se actualiza solo mientras está
  abierto.
- [x] Un botón del panel solo puede hacer lo que haría el menú en ese momento.

**Seguridad**

- Los ids de `accion` se validan contra el conjunto vigente, no contra prefijos.
- El panel nunca recibe ni envía rutas ni comandos.

### PN.4: Pestaña Disco con los datos de hoy

- [x] **Issue:** #77
- **PR:**
- **Depende de:** PN.2, PN.3

El primer panel útil, sin ninguna métrica nueva.

**Archivos:** `web/src/panel/Disco.tsx (nuevo)`, `web/src/panel/Disco.test.tsx (nuevo)`,
`web/src/panel/App.tsx`

**Contenido, de arriba abajo**

1. **Bloque principal.** El anillo por categorías (los colores del icono) con
   «N GB libres» en el centro. A la derecha: libre, purgable («macOS lo libera cuando
   quiere»), usado y estado (ok, aviso o crítico, con su color).
2. **Categorías.** Una fila por categoría con su punto, nombre, tamaño y una barra
   proporcional al disco. Si no se pudo medir, la fila dice «sin medir (hace falta
   Acceso total al disco)» en vez de un 0. Al pulsarla se despliegan sus acciones,
   que son las del submenú de esa categoría, con su consecuencia:
   - «vuelve sola»: botón normal;
   - «hay que descargarla»: botón con aviso;
   - «la papelera»: destructivo.
   «Sistema y otros» enseña su desglose (solo lectura).
3. **«Liberar lo seguro · N GB».** Botón primario a lo ancho, que dispara el mismo id
   que el menú.
4. **Swap.** Una fila con el tamaño y la app que lo retiene, con «Cerrar…».
5. **Análisis.** El estado o el progreso del análisis o la limpieza (las mismas
   líneas que el menú y una barra), con «Disco completo», «Carpeta personal»,
   «Elegir carpeta…» y «Cancelar» cuando proceda.
6. **Pie.** «Abrir analizador completo», un botón «⋯» para el menú nativo y la
   versión. Abrir el menú desde código no está garantizado; si no se puede, el botón
   se sustituye por la pista «clic derecho en el icono para más opciones».

**Tareas**

- [x] Tests con `fuenteFalsa`: sin Acceso total al disco; con una limpieza en curso
  (botones deshabilitados y barra visible); sin nada que liberar (el botón no
  aparece); cada consecuencia con su estilo de botón; pulsar un botón llama a
  `accion` con el id de la fila
- [x] `Disco.tsx` y su lugar en `App.tsx`
- [x] Capturas con Playwright sobre datos sintéticos, en claro y oscuro (`npm run panel:capturas`)
- [ ] Revisar en un Mac real: una limpieza lanzada desde el panel pide la
  confirmación nativa, enseña el progreso y acaba con lo medido

**Hecho cuando**

- [ ] Todo lo que hoy se ve y se hace en las secciones Disco y Memoria del menú se
  puede ver y hacer desde el panel.
- [x] Ninguna cifra que no se pudo medir aparece como 0.

### PN.5: Teclado, VoiceOver y movimiento

- [x] **Issue:** #78
- **PR:**
- **Depende de:** PN.4

**Diseño**

- Esc cierra el panel. Tab recorre pestañas y botones en orden visual. ⌘1 a ⌘4 cambian
  de pestaña.
- Cada gráfica tiene `role="img"` y un `aria-label` con su resumen («Espacio libre en
  las últimas 24 h: de N a N GB»).
- El anillo tiene una lista oculta para lectores de pantalla con cada categoría y su
  tamaño.
- `prefers-reduced-motion` quita las transiciones, y `prefers-contrast: more` sube el
  contraste de líneas y separadores.

**Tareas**

- [x] Tests: orden de foco; Esc llama a cerrar; etiquetas presentes en cada gráfica
  y anillo
- [x] Implementación
- [ ] Revisar en un Mac real con VoiceOver y con «Reducir movimiento» y «Aumentar
  contraste»

**Hecho cuando**

- [ ] El panel se usa entero con teclado y VoiceOver.

---

## 7. El disco

Cada historia dice qué añade al **panel** y qué al **menú**. Las mediciones caras
solo corren con el panel abierto en la pestaña que las enseña (`Demanda`, P0.2).

### D1: Todos los volúmenes

- [x] **Issue:** #79
- **PR:**
- **Depende de:** P0.2, PN.4

**Archivos:** `desktop/src-tauri/src/volumenes.rs (nuevo)`, `desktop/src-tauri/src/estado_panel.rs`,
`desktop/src-tauri/src/lib.rs`, `desktop/src-tauri/src/ajustes.rs`,
`web/src/panel/Disco.tsx`, `disk_analyzer_core.py` (`get_all_drives`),
`tests/test_core_engine.py`, `docs/runbooks/app-bandeja.md`

**Diseño**

```rust
pub enum TipoVolumen { Arranque, Interno, Externo, Red, Imagen }
pub struct Volumen {
    pub id: String,              // media UUID when DiskArbitration gives one, else the mount path
    pub montaje: PathBuf,        // never sent to the panel
    pub nombre: String,
    pub bsd: Option<String>,
    pub fs: String,
    pub total: u64, pub libre: u64,
    pub tipo: TipoVolumen,
    pub expulsable: bool,
    pub cifrado: Option<bool>, pub protocolo: Option<String>, pub modelo: Option<String>,
}
pub fn listar() -> Vec<Volumen>;                                                  // FFI
pub fn clasificar(fs: &str, flags: u32, montaje: &Path, desc: &Descripcion) -> TipoVolumen; // pure
pub fn visibles(todos: &[Volumen], ocultos: &[String], externos: bool) -> Vec<&Volumen>;   // pure
```

- **Qué se lista.** `getmntinfo(MNT_NOWAIT)`. Se omite lo que lleva `MNT_DONTBROWSE`
  (volúmenes de sistema de APFS) y `devfs`, `autofs` y `nullfs`: sale lo mismo que en
  la barra lateral del Finder. El de arranque sigue con `disk::read()` (libre
  estricto y purgable aparte).
- **Red.** `MNT_NOWAIT` devuelve las cifras en caché. Los volúmenes `smbfs`, `nfs`,
  `afpfs` y `webdav` se refrescan en un hilo aparte con un tope de 2 s; si no
  responden, «sin respuesta».
- **Panel, pestaña Disco, sección «Volúmenes».** Una tarjeta por volumen visible con
  nombre, tipo, barra y «N GB de N GB libres». Botones: «Abrir en Finder»,
  «Analizar» (D2) y «Expulsar…» si se puede. Un desplegable con sistema de archivos,
  conexión, modelo y cifrado. La actividad de cada tarjeta llega en D3.
- **Menú.** Solo lo que lleva a una acción: un submenú «Volúmenes» con «Abrir en
  Finder», «Analizar» y «Expulsar…» por volumen. En Ajustes › Volúmenes: «Mostrar
  discos externos», una casilla por volumen visto y «Volumen de la barra».
- **Expulsar.** Pide confirmación nativa y llama a
  `NSWorkspace.unmountAndEjectDeviceAtURL:error:`. Si falla, se muestra el mensaje de
  macOS.
- **Web.** En Unix, `get_all_drives` devuelve `/` más cada `/Volumes/*` que sea punto
  de montaje.

**Tareas**

- [x] Pruebas puras de `clasificar` y `visibles` con descripciones sintéticas; orden
  con el arranque primero
- [ ] Prueba de forma en macOS: `listar()` incluye `/`
- [ ] Lector cada 5 s (medir el coste de `getmntinfo` y anotarlo)
- [x] `VolumenPanel` en `EstadoPanel` (sin `montaje`) y las tarjetas
- [x] Submenú, ajustes y expulsar
- [x] `get_all_drives` en Unix con su test
- [ ] Revisar en un Mac real con un USB, una `.dmg` y, si se puede, un SMB que se
  desconecta

**Hecho cuando**

- [ ] Conectar un disco lo muestra en ≤ 5 s y expulsarlo lo quita.
- [ ] Un volumen de red caído no congela ni el menú ni el panel.

**Seguridad**

- Un test fija que `limpiezas_rapidas` no devuelve reglas bajo `/Volumes/`.

### D2: Analizar un volumen

- [x] **Issue:** #80
- **PR:**
- **Depende de:** D1

**Archivos:** `desktop/src-tauri/src/lib.rs`, `desktop/src-tauri/src/analisis.rs`

**Tareas**

- [x] Prueba: `analizar:<id>` resuelve a la ruta de montaje; un id desconocido no
  lanza nada
- [x] El submenú Analizar y la tarjeta del panel lo ofrecen; reutiliza el camino de
  «Elegir carpeta»
- [x] «Ver último resultado» dice de qué volumen es
- [ ] Revisar en un Mac real con un USB

**Hecho cuando**

- [ ] Se analiza un disco externo desde su tarjeta sin pasar por el selector.

### D3: Actividad de lectura y escritura

- [x] **Issue:** #81
- **PR:**
- **Depende de:** D1

**Archivos:** `desktop/src-tauri/src/actividad.rs (nuevo)`, `desktop/src-tauri/Cargo.toml`,
`desktop/src-tauri/src/estado_panel.rs`, `web/src/panel/Actividad.tsx (nuevo)`,
`web/src/panel/Actividad.test.tsx (nuevo)`, `web/src/panel/Disco.tsx`

**Diseño**

- **De volumen a disco físico.** `IOBSDNameMatching(kIOMainPortDefault, 0, bsd)` →
  `IOServiceGetMatchingService` da el `IOMedia`. Se recorren los padres en el plano de
  servicios, a lo ancho, con un tope de 256 nodos y un conjunto de visitados por id de
  registro, hasta el primero que cumpla `IOObjectConformsTo(…, "IOBlockStorageDriver")`.
  Así lo hace Stats, y es lo que arregla los APFS externos que daban 0.
- **Contadores.** `IORegistryEntryCreateCFProperty(driver, "Statistics")` →
  `"Bytes (Read)"` y `"Bytes (Write)"`, acumulados desde el arranque.
- **Un disco físico, una fila.** Se agrupan los volúmenes por el id de registro del
  driver. Varios volúmenes del mismo contenedor APFS no repiten la misma actividad
  (Stats sí la repite).
- **Tasa (pura):**

  ```rust
  pub struct Contadores { pub leidos: u64, pub escritos: u64, pub en: Instant }
  pub fn tasa(antes: &Contadores, ahora: &Contadores) -> Option<(f64, f64)>; // None if counters went back or dt = 0
  ```

  `formatoTasa` vive en `web/src/lib/format.ts` («0 KB/s», «850 KB/s», «12,4 MB/s»),
  porque el panel formatea; el menú usa su gemelo en Rust, y los dos comparten casos de
  prueba en un fixture JSON.
- **Intervalo.** 1 s con el panel abierto en Actividad o con la etiqueta o el segundo
  ítem enseñando actividad (B2, B3). Si no, 60 s, que basta para el historial: la media
  del minuto sale de la diferencia de acumulados.
- **Memoria corta.** Las últimas 120 muestras de 1 s por disco, en memoria, para la
  gráfica del panel. No van al historial.
- **Panel, pestaña Actividad:**
  - Bloque principal con lectura (↓, azul) y escritura (↑, rojo) actuales, en grande.
  - Una gráfica `Espejo` de los últimos 2 min.
  - Una tarjeta por disco físico con sus volúmenes, su mini-gráfica, y lo leído y
    escrito desde el arranque.
  - En la pestaña Disco, cada tarjeta de volumen gana su mini-gráfica.
- **Menú.** Nada nuevo, salvo lo que añada B6.

**Tareas**

- [x] Pruebas puras de `tasa` (normal, contadores que retroceden, tiempo cero) y de la
  búsqueda del driver sobre un grafo sintético (directo, varios niveles, ciclo, dos
  drivers → ninguno)
- [x] Fixture compartido de `formatoTasa`, probado en Rust y en TypeScript
- [ ] Prueba de forma en macOS: el disco de arranque da contadores y la escritura no
  baja entre dos lecturas
- [x] Lector con intervalo según la `Demanda`; `ActividadPanel`
- [x] `Actividad.tsx` y la mini-gráfica en las tarjetas de Disco
- [ ] Revisar en un Mac real: copiar un archivo grande; un USB APFS no sale a 0; con
  el panel cerrado no se muestrea cada segundo

**Hecho cuando**

- [ ] La pestaña Actividad se mueve al copiar un archivo y vuelve a cero al terminar.
- [ ] Dos volúmenes del mismo disco no enseñan dos veces la misma actividad.

### D4: Quién usa el disco

- [x] **Issue:** #82
- **PR:**
- **Depende de:** D3

**Archivos:** `desktop/src-tauri/src/procesos.rs (nuevo)`, `desktop/src-tauri/src/memoria.rs`,
`desktop/src-tauri/src/estado_panel.rs`, `desktop/src-tauri/src/panel.rs` (`icono_app`),
`web/src/panel/Actividad.tsx`

**Diseño**

- **Agrupar por app una sola vez.** La subida por el árbol de procesos hasta el
  `.app` (`parsear_ps` y `app_de` de `memoria.rs`) pasa a `procesos.rs`, con la tabla
  construida desde `proc_listallpids`, `proc_pidpath` y
  `proc_pidinfo(PROC_PIDTBSDINFO)`, sin lanzar `ps`. `memoria.rs` la usa sin cambiar
  sus pruebas.
- **Instantánea:**

  ```rust
  pub struct Instantanea { pub en: Instant, pub por_pid: HashMap<i32, (u64 /*start*/, u64, u64)> }
  /// Per-app (read, written); a PID whose start time changed is a new process.
  pub fn diferencia(a: &Instantanea, b: &Instantanea, app_de: impl Fn(i32) -> Option<String>)
      -> Vec<(String, u64, u64)>;
  ```

- **Procesos ajenos.** `EPERM` se omite. **Por verificar** si salen los procesos del
  sistema que más escriben. Si no salen, la lista lo dice al final: «Los procesos del
  sistema no se pueden medir sin permisos».
- **Cuándo.** Cada 2 s con el panel abierto en Actividad, o cada 60 s si la regla de
  crecimiento de D9 está activa. No se persiste ningún nombre.
- **Panel.** Sección «Quién usa el disco» en Actividad: una `ListaApps` con las 5 apps
  que más leen o escriben (icono, nombre, ↓ y ↑), «Mostrar en Finder» para las que son
  `.app` (id `ver_app:` existente) y «Abrir Monitor de Actividad» (B6).

**Tareas**

- [x] Pruebas puras de `diferencia`: reutilización de PID; proceso desaparecido;
  contador que baja; helpers que suman en su app; orden por el mayor de lectura y
  escritura; corte a N
- [x] Extraer `procesos.rs` sin cambiar las pruebas de `memoria.rs`
- [x] FFI con prueba de forma (el propio PID aparece)
- [x] `icono_app` con caché y la sección del panel
- [ ] Revisar en un Mac real con una copia grande: el Finder sale arriba; anotar si se
  ven los procesos del sistema

**Hecho cuando**

- [ ] Una app que escribe mucho aparece arriba en ≤ 4 s, con su nombre e icono de app.

### D5: Salud SMART (NVMe)

- [x] **Issue:** #83
- **PR:**
- **Depende de:** D1

**Archivos:** `desktop/src-tauri/src/smart.rs (nuevo)`, `desktop/src-tauri/src/estado_panel.rs`,
`web/src/panel/Disco.tsx`

**Diseño**

- **Encontrar el dispositivo.** Desde el `IOMedia` del arranque se suben padres hasta
  el primero con `"NVMe SMART Capable" == true`.
- **Interfaz, declarada a mano:**

  ```rust
  #[repr(C)] pub struct NvmeSmartLog { /* 512 bytes, NVMe "SMART / Health Information" */ }
  const _: () = assert!(std::mem::size_of::<NvmeSmartLog>() == 512);
  #[repr(C)] struct IONVMeSMARTInterface {
      _reserved: *mut c_void,
      query_interface: extern "C" fn(*mut c_void, CFUUIDBytes, *mut *mut c_void) -> i32,
      add_ref: extern "C" fn(*mut c_void) -> u32,
      release: extern "C" fn(*mut c_void) -> u32,
      version: u16, revision: u16,
      smart_read_data: extern "C" fn(*mut c_void, *mut NvmeSmartLog) -> i32,
  }
  // kIONVMeSMARTUserClientTypeID  AA0FA6F9-C2D6-457F-B10B-59A13253292F
  // kIONVMeSMARTInterfaceID       CCD1DB19-FD9A-4DAF-BF95-12454B230AB6
  // kIOCFPlugInInterfaceID        C244E858-109C-11D4-91D4-0050E4C6426F
  ```

  `IOCreatePlugInInterfaceForService` → `QueryInterface` → `SMARTReadData` →
  `Release` e `IODestroyPlugInInterface` siempre, también en el camino de error (con
  un `Drop`).
- **Interpretación (pura):**

  ```rust
  pub struct Salud {
      pub vida_restante: u8,                 // 100 - percent_used, saturating
      pub escrito: u64, pub leido: u64,      // data units x 512_000, from 128-bit LE, saturating
      pub temperatura_c: Option<i16>,        // u16 LE Kelvin - 273; None when 0
      pub horas: u64, pub ciclos: u64, pub apagados_inesperados: u64, pub errores_de_medio: u64,
      pub repuesto: u8, pub umbral_repuesto: u8,
      pub avisos: AvisosNvme,                // critical_warning bits 0..4
  }
  pub enum Veredicto { Buena, Desgastada, Revisar }
  pub fn interpretar(log: &[u8; 512]) -> Salud;
  pub fn veredicto(s: &Salud) -> Veredicto;  // Revisar: any warning bit or media errors > 0; Desgastada: life < 20 %
  ```

- **Cuándo.** Al arrancar y cada 30 min, en su hilo.
- **Panel, pestaña Disco, sección «Salud».** Una cifra grande con la vida restante y
  el veredicto en su color. En los detalles: datos escritos, temperatura, horas,
  ciclos, apagados inesperados, errores de medio y repuesto con su umbral. Sin SMART:
  «Este disco no informa de su salud».
- **Sin privilegios.** La app no está en sandbox y Stats lo lee sin helper. **Por
  verificar** con la app sin firmar.

**Tareas**

- [x] Pruebas puras: temperatura little-endian (`[0x3A, 0x01]` → 314 K → 41 °C);
  `percent_used` 120 → vida 0; unidades de 128 bits que desbordan → saturan; cada bit
  de aviso a su texto; los tres veredictos
- [x] FFI con liberación garantizada
- [ ] Prueba de forma en macOS: vida entre 0 y 100. Si el runner no expone NVMe, la
  prueba se salta **y lo dice**
- [x] `SaludPanel` y la sección
- [ ] Revisar en un Mac real con el disco interno y con un USB

**Hecho cuando**

- [ ] El disco interno de un Mac con Apple Silicon muestra su salud, y un disco sin
  SMART lo dice.

### D6: Aviso de salud del disco

- [x] **Issue:** #84
- **PR:**
- **Depende de:** D5

**Archivos:** `desktop/src-tauri/src/avisos.rs`, `desktop/src-tauri/src/ajustes.rs`

**Diseño.** Una notificación cuando aparece un aviso nuevo o cuando la vida baja de
un escalón: 10 %, 5 % y 1 %. Lo ya avisado se guarda en los ajustes, para no
repetirlo en cada arranque. Un bit que desaparece y vuelve avisa de nuevo. Texto de
ejemplo: «El disco informa de un problema: queda poco espacio de reserva. Haz una
copia de seguridad.» Nunca dice «tu disco va a fallar».

**Tareas**

- [x] Pruebas puras de `VigiaSalud`: primer aviso; tras reiniciar no repite; bit nuevo
  avisa; escalones; bit que vuelve
- [x] Persistencia con valor por defecto para ajustes antiguos
- [ ] Revisar el texto en un Mac real con un `Salud` falso inyectado (solo en builds
  de debug)

**Hecho cuando**

- [ ] Cada condición nueva avisa una vez y no vuelve a avisar al día siguiente.

### D7: Historial en el panel y en la web

- [x] **Issue:** #86
- **PR:**
- **Depende de:** P0.3

**Archivos:** `desktop/src-tauri/src/estado_panel.rs`, `desktop/src-tauri/src/servidor.rs`,
`analyzer/historial.py (nuevo)`, `disk_analyzer_web.py`, `tests/test_historial.py (nuevo)`,
`web/src/panel/Disco.tsx`, `web/src/pages/monitor.astro (nuevo)`,
`web/src/components/MonitorCharts.tsx (nuevo)`, `web/src/components/MonitorCharts.test.tsx (nuevo)`,
`web/src/components/Sidebar.astro`, `web/src/lib/api.ts`

**Diseño**

- **Panel.** En la pestaña Disco, bajo el bloque principal, la sección «Últimas
  24 h»: el área del espacio libre con el purgable encima, en cubos de 10 min, y una
  marca por cada limpieza medida. «Ver historial…» abre el analizador en `/monitor`.
  `HistorialPanel` lleva unos 144 puntos, así que pesa poco y se envía al abrir, no en
  cada evento.
- **Servidor.** `servidor.rs` pasa `--historial <ruta>` a `disk_analyzer_web.py`. Sin
  ese argumento (`make web`), el endpoint responde 404 con «El historial lo graba la
  app de la barra».
- **`analyzer/historial.py`.** Abre el fichero en solo lectura
  (`sqlite3.connect('file:…?mode=ro', uri=True)`) y elige cubos de 60 s o 600 s según
  el rango.
- **Endpoint.** `GET /api/monitor/series?metrica=libre&rango=24h|7d|30d&volumen=`,
  detrás del token. `metrica` se valida contra una lista cerrada.
- **Página `/monitor`.** Plotly (la web ya lo carga), con libre más purgable, swap y
  E/S a 7 y 30 días. Los huecos van como huecos (`connectgaps: false`).

**Tareas**

- [x] `tests/test_historial.py` sobre un SQLite creado con `historial.sql`: selección
  de ancho, rango, huecos sin rellenar
- [x] Tests del endpoint: sin `--historial` → 404; métrica fuera de lista → 422; sin
  token → 401
- [x] Test de `MonitorCharts`: los `null` llegan como `null`
- [x] `HistorialPanel` y la sección del panel (test: el hueco de un reposo se ve)
- [x] Endpoint, página y entrada «Monitor»
- [ ] Revisar en un Mac real con unas horas de historial y un reposo en medio

**Hecho cuando**

- [ ] El panel enseña las últimas 24 h, y desde ahí se llega a 7 y 30 días.
- [ ] Un reposo se ve como hueco en el panel y en la web.

**Seguridad**

- El servidor abre el historial en solo lectura: un test intenta escribir y falla.

### D8: «Al ritmo actual, se llena en…»

- [x] **Issue:** #87
- **PR:**
- **Depende de:** D7

**Archivos:** `desktop/src-tauri/src/prediccion.rs (nuevo)`, `desktop/src-tauri/src/estado_panel.rs`,
`web/src/panel/Disco.tsx`

**Diseño**

```rust
pub fn dias_hasta_lleno(serie: &[(i64, f64)], eventos: &[(i64, u64)], ahora: i64) -> Option<f64>;
```

1. Se toman las últimas 72 h en cubos de 600 s.
2. Se corta en la última subida brusca: una limpieza registrada, o un salto mayor que
   el máximo entre 1 GB y el 2 % del disco.
3. Hacen falta al menos 12 h tras el corte.
4. Pendiente con Theil–Sen.
5. Si pierde menos de 0,5 GB al día, no se dice nada.
6. Solo se muestra si sale ≤ 60 días.

En el panel es una cifra del bloque principal («se llena en ~N días», en ámbar con
≤ 7) y una línea discontinua de proyección en la gráfica de 24 h. En el menú, una fila
bajo el libre solo con ≤ 7 días.

**Tareas**

- [x] Pruebas con series sintéticas: llana, ruido, caída lineal (±10 %), caída con
  limpieza en medio, menos de 12 h, más de 60 días
- [x] `prediccion.rs`, la cifra, la proyección y la fila del menú
- [ ] Revisar en un Mac real que no aparece con un disco estable

**Hecho cuando**

- [ ] Con un disco estable no aparece; con una caída sostenida, sí, con una cifra
  razonable.

### D9 = E4.2: Crecimiento brusco con culpable

- [x] **Issue:** #88
- **PR:**
- **Depende de:** D4, D7

Cierra la rebanada B (E4.2): en vez de vigilar carpetas, vigila la caída del espacio
libre y nombra quién estaba escribiendo.

**Archivos:** `desktop/src-tauri/src/crecimiento.rs (nuevo)`, `desktop/src-tauri/src/lib.rs`,
`docs/ROADMAP.md`

**Diseño**

- **Detector (puro).** Si el libre cae más de X GB en Y min (5 GB y 10 min por
  defecto; configurable en B4), salta un episodio. Se rearma tras 30 min sin caer más
  de 1 GB.
- **Atribución.** Con la regla activa, cada 60 s se toma una `Instantanea` de D4 y se
  guardan las últimas 15. Al saltar el episodio salen las tres apps que más escribieron
  en la ventana.
- **Texto honrado.** Bytes escritos no es espacio ocupado: «El disco perdió N GB en
  N min. Lo que más escribió: Docker (N GB), Xcode (N GB).» Al pulsar la notificación
  se abre el panel en Actividad.

**Tareas**

- [x] Pruebas puras del detector: caída rápida salta; lenta no; rearme; dos episodios
- [x] Pruebas de la atribución (reutiliza las instantáneas de D4)
- [x] Integración, notificación y apertura del panel
- [ ] Revisar en un Mac real creando un archivo grande con `mkfile`
- [x] ROADMAP: E4.2 marcada como cubierta por D9

**Hecho cuando**

- [ ] Crear varios GB en pocos minutos avisa una vez y nombra la app que los escribió.

---

## 8. Memoria, CPU y plataforma

### S1: Pestaña Memoria

- [x] **Issue:** #89
- **PR:**
- **Depende de:** D4 (`procesos.rs`), PN.4

**Archivos:** `desktop/src-tauri/src/memoria.rs`, `desktop/src-tauri/src/estado_panel.rs`,
`web/src/panel/Memoria.tsx (nuevo)`, `web/src/panel/Memoria.test.tsx (nuevo)`

**Diseño**

- `host_statistics64(mach_host_self(), HOST_VM_INFO64, …)`; página de `hw.pagesize`;
  total de `hw.memsize`.
- Con las definiciones de Monitor de Actividad:
  - App = `internal_page_count − purgeable_count`
  - Wired = `wire_count`
  - Comprimida = `compressor_page_count`
  - Caché = `external_page_count + purgeable_count`
  - Usada = App + Wired + Comprimida
- Presión: `kern.memorystatus_vm_pressure_level` → 1 normal, 2 aviso, 4 crítica.
- Apps: `ri_phys_footprint` de `proc_pid_rusage`, agrupado con `procesos.rs` (solo
  con la pestaña abierta, cada 2 s).
- **Panel, pestaña Memoria:**
  - Bloque principal: un anillo App/Wired/Comprimida/Libre con el % usado en el
    centro, y a la derecha usada, presión (con color) y swap.
  - «Últimas 24 h» de memoria usada y swap (del historial).
  - Detalles con una `BarraApilada` y sus filas.
  - **Swap con su culpable y «Cerrar…»**, que Stats no tiene.
  - «Apps que más usan» con icono y «Cerrar…» (el mismo flujo, sin forzar).
  - «Abrir Monitor de Actividad».
- **Menú.** Sin cambios: la fila de Swap con su culpable ya está.
- Historial: métricas `memoria` y `presion`. Regla de B4 «presión ≥ aviso durante
  5 min», desactivada por defecto.

**Tareas**

- [x] Pruebas puras: desglose desde un `vm_statistics64` sintético; presión
  desconocida → None; agrupación
- [x] Lector cada 5 s y apps según la `Demanda`
- [x] `MemoriaPanel`, `Memoria.tsx` y sus tests
- [ ] Revisar en un Mac real: cuadra con Monitor de Actividad (±5 %)

**Hecho cuando**

- [ ] La pestaña Memoria coincide con Monitor de Actividad y deja cerrar la app que
  retiene el swap.

### S2: Pestaña CPU

- [x] **Issue:** #90
- **PR:**
- **Depende de:** S1

**Archivos:** `desktop/src-tauri/src/cpu.rs (nuevo)`, `desktop/src-tauri/src/estado_panel.rs`,
`web/src/panel/Cpu.tsx (nuevo)`, `web/src/panel/Cpu.test.tsx (nuevo)`

**Diseño.** Carga total con `sysinfo` y carga media con `libc::getloadavg`. La pestaña
tiene un anillo de carga, «Últimas 24 h», la carga media de 1, 5 y 15 min en tres
cifras grandes (como Stats), las 5 apps que más consumen (agrupadas; procesos de
`sysinfo` solo con la pestaña abierta) y «Abrir Monitor de Actividad». Sin núcleos,
frecuencias ni temperaturas (S5). La pestaña se oculta salvo en el preset
«Desarrollador» o si se activa en Ajustes › Secciones (B9).

**Tareas**

- [x] Pruebas puras: agrupación y formato
- [x] Lector, `CpuPanel` y `Cpu.tsx`
- [ ] Revisar en un Mac real durante un análisis

**Hecho cuando**

- [ ] Durante un análisis se ve cuánta CPU consume y qué app es.

### B4: Reglas de aviso

- [x] **Issue:** #91
- **PR:**
- **Depende de:** P0.1, P0.2

**Archivos:** `desktop/src-tauri/src/reglas.rs (nuevo)`, `desktop/src-tauri/src/avisos.rs`,
`desktop/src-tauri/src/lib.rs`, `disk_analyzer_web.py`, `web/src/components/Settings.tsx`,
`web/src/components/ReglasEditor.tsx (nuevo)`, `web/src/components/ReglasEditor.test.tsx (nuevo)`

**Diseño**

```rust
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]          // an "accion" field is rejected, not ignored
pub struct Regla {
    pub id: String,
    pub metrica: Metrica,
    pub volumen: Option<String>,
    pub umbral: f64,
    pub histeresis: f64,
    pub durante_s: u64,
    pub tipo: TipoAviso,               // Notificacion | Dialogo (critical only)
    pub activa: bool,
}
pub enum Metrica { LibreGbMenorQue, UsadoPctMayorQue, SwapGbMayorQue, PresionAlMenos,
                   SaludDisco, Crecimiento { minutos: u32 }, LlenoEnDiasMenorQue }
pub struct Evaluador { /* per rule: since when it holds, armed or not */ }
impl Evaluador {
    pub fn al_arrancar(reglas: &[Regla], ultimas: &Ultimas) -> (Self, Vec<Aviso>);
    pub fn observar(&mut self, ultimas: &Ultimas, ahora: Instant) -> Vec<Aviso>;
}
```

- **Las reglas por defecto reproducen hoy exactamente**: libre < 20 GB y < 5 GB con
  2 GB de histéresis, en silencio al arrancar salvo el crítico. Las pruebas de
  `avisos.rs` se portan al evaluador sin cambiar sus expectativas.
- **Solo avisan.** No hay campo de acción, y un `reglas.json` con `"accion"` se
  rechaza entero.
- **Dónde se editan** (E8.b). La página `/settings` gana «Avisos de la app de la
  barra». El servidor que lanza la app recibe `--config-bandeja <dir>` y expone `GET`
  y `PUT /api/bandeja/reglas`, que validan el esquema y escriben `reglas.json` de forma
  atómica. La app relee el fichero si cambia su `mtime`.
- **Panel.** No hace falta una pestaña de avisos: el pie del panel enlaza «Avisos…»
  a `/settings#avisos`.

**Tareas**

- [x] Portar las pruebas de `avisos.rs` (sin cambiar expectativas)
- [x] Pruebas nuevas: duración; histéresis; por volumen; desactivada; `"accion"` →
  rechazado; versión futura → rechazado; corrupto → reglas por defecto y aviso
- [x] `reglas.rs`
- [x] Endpoints con sus tests (validación, escritura atómica, sin `--config-bandeja`
  → 404, *path traversal*)
- [x] `ReglasEditor.tsx` con su test
- [ ] Revisar en un Mac real con una regla por encima del libre actual

**Hecho cuando**

- [ ] Sin tocar nada, los avisos son idénticos a los de hoy.
- [ ] Una regla creada en la web se aplica sin reiniciar la app.

**Seguridad**

- Un test fija que `Regla` no tiene ningún campo que nombre un comando, una ruta o
  una regla de limpieza.

### B5: Atajo global

- [x] **Issue:** #92
- **PR:**
- **Depende de:** PN.1

**Archivos:** `desktop/src-tauri/Cargo.toml`, `desktop/src-tauri/src/lib.rs`,
`desktop/src-tauri/src/ajustes.rs`, `desktop/src-tauri/capabilities/default.json`

**Diseño.** Menú › Ajustes › Atajo para abrir el panel: Ninguno (por defecto), ⌥⌘D,
⌃⌥D o ⌃⌥⌘D. Al pulsarlo se alterna el panel, anclado al icono como con el clic (el
rectángulo del icono se guarda del último evento de la bandeja o se lee del
`NSStatusItem`). Si otra app usa ya el atajo, la opción sale «(en uso)».

**Tareas**

- [x] Prueba: un valor desconocido vuelve a Ninguno
- [x] Plugin, registro y cambio en caliente
- [ ] Revisar en un Mac real desde una app a pantalla completa

**Hecho cuando**

- [ ] El atajo abre el panel desde cualquier app.

### B6: Monitor de Actividad en su pestaña

- [x] **Issue:** #93
- **PR:**

**Archivos:** `desktop/src-tauri/src/liberar.rs`, `desktop/src-tauri/src/lib.rs`

**Diseño.** Ids de menú `externo:monitor:<seccion>`. Antes de abrir, se escribe
`com.apple.ActivityMonitor` › `SelectedTab` con `CFPreferencesSetAppValue`. **Por
verificar** los índices y si una instancia ya abierta cambia de pestaña; si no
cambia, se acepta.

**Tareas**

- [x] Prueba pura del mapa de sección a índice
- [x] Botones en las pestañas Actividad, Memoria y CPU del panel, y la fila del
  submenú Swap
- [ ] Revisar en un Mac real con Monitor de Actividad cerrado y abierto

**Hecho cuando**

- [ ] Desde la pestaña Actividad, Monitor de Actividad abre en Disco.

### B7: Exportar, importar y restablecer ajustes

- [x] **Issue:** #94
- **PR:**

**Archivos:** `desktop/src-tauri/src/ajustes.rs`, `desktop/src-tauri/src/lib.rs`

**Diseño.** Un JSON `{"version": 1, "ajustes": {…}, "reglas": […]}`, con los diálogos
de `tauri-plugin-dialog`. Las claves desconocidas se ignoran y se nombran, las
ausentes toman su valor por defecto, y una versión futura se rechaza con un mensaje.

**Tareas**

- [x] Pruebas: ida y vuelta; desconocidas; ausentes; versión futura; corrupto
- [x] Las tres acciones en el menú › Ajustes
- [ ] Revisar en un Mac real

**Hecho cuando**

- [ ] Exportar en un Mac e importar en otro deja la app igual.

### B10: VoiceOver en el icono

- [x] **Issue:** #96
- **PR:**
- **Depende de:** P0.5

**Archivos:** `desktop/src-tauri/src/barra.rs`, `desktop/src-tauri/src/lib.rs`

**Diseño.** `setAccessibilityLabel` en el botón de la barra con el estado
(«Disk Use Analyzer: N GB libres, aviso»), actualizado cuando cambia. El panel ya es
accesible desde PN.5.

**Tareas**

- [x] Prueba pura del texto para cada estado
- [x] Etiqueta en el botón
- [ ] Revisar en un Mac real con VoiceOver

**Hecho cuando**

- [ ] Con VoiceOver se sabe cuánto queda libre sin abrir nada.

### B1: Intervalo y pausa

- [x] **Issue:** #101
- **PR:**
- **Depende de:** P0.2

**Diseño.** Menú › Ajustes › Actualizar cada: 2, 5 (por defecto), 10 o 30 s, para
disco y swap. «Pausar mediciones» congela el planificador: el anillo se atenúa, y el
texto y el panel dicen «en pausa».

**Tareas**

- [x] Pruebas: el intervalo se aplica solo a los lectores afectados; la pausa no
  pierde el estado de los avisos
- [x] Ajustes, anillo atenuado y aviso en el panel
- [ ] Revisar en un Mac real

**Hecho cuando**

- [ ] Con 30 s, la app despierta seis veces menos que con 5 s.

### B2: Etiqueta con plantilla

- [x] **Issue:** #102
- **PR:**
- **Depende de:** D3, P0.5

**Archivos:** `desktop/src-tauri/src/plantilla.rs (nuevo)`, `desktop/src-tauri/src/ajustes.rs`,
`desktop/src-tauri/src/barra.rs`

**Diseño**

- Variables: `$libre`, `$usado`, `$usado%`, `$libre%`, `$purgable`, `$lectura`,
  `$escritura`, `$swap`, `$memoria%`, `$cpu%`.
- Una variable desconocida se deja tal cual, y `\n` parte en dos líneas.
- Las tres opciones de hoy pasan a ser plantillas predefinidas, y los ajustes
  antiguos se migran.
- «Personalizado…» abre un `NSAlert` con un campo de texto y la lista de variables.
- La doble línea se hace con el `attributedTitle` del botón (P0.5). **Por verificar**
  la altura con y sin *notch*.

**Tareas**

- [x] Pruebas puras de `render`: cada variable; desconocida intacta; la variable más
  larga gana (`$usado%` frente a `$usado`); dos líneas; vacía → solo el anillo
- [x] Migración de ajustes
- [x] `NSAlert` con campo de texto (helper reutilizado por B8)
- [ ] Revisar en un Mac real en una y dos líneas

**Hecho cuando**

- [ ] `$libre\n↓$lectura ↑$escritura` se ve en dos líneas legibles.

### B3: Segundo ítem de actividad

- [x] **Issue:** #103
- **PR:**
- **Depende de:** D3

**Diseño.** Un segundo `TrayIcon` (`id = "actividad"`), apagado por defecto: flechas
↓↑ con las tasas en texto pequeño, como el ítem de red de Stats. El clic izquierdo
abre el panel en la pestaña Actividad, anclado a este ítem. Se activa en el menú ›
Ajustes › «Mostrar actividad en la barra».

**Tareas**

- [x] Prueba: el ajuste enciende y apaga el ítem sin reiniciar
- [x] Segundo ítem y anclaje del panel
- [ ] Revisar en un Mac real

**Hecho cuando**

- [ ] Se puede vigilar la actividad sin abrir nada.

### B8: Colores

- [x] **Issue:** #104
- **PR:**

**Diseño.** Menú › Ajustes › Colores › «Personalizados…»: un hex por categoría (el
`NSAlert` de B2). «Tono según estado» tiñe el hueco libre del anillo (blanco → ámbar
→ rojo). Los colores llegan al panel en `EstadoPanel`, así que el panel y el icono
siempre coinciden.

**Tareas**

- [x] Pruebas: parseo de hex (`#RGB`, `#RRGGBB`, sin `#`, inválido); `trozos` con
  tono por estado; el panel recibe los colores elegidos
- [x] Ajustes y diálogo
- [ ] Revisar en un Mac real en claro y oscuro

**Hecho cuando**

- [ ] Los colores elegidos se ven en el icono, en el menú y en el panel, y sobreviven
  a reiniciar.

### B9: Primera ejecución

- [x] **Issue:** #105
- **PR:**

**Archivos:** `desktop/src-tauri/src/primera_vez.rs (nuevo)`, `desktop/src-tauri/src/ajustes.rs`,
`web/src/panel/PrimeraVez.tsx (nuevo)`

**Diseño.** La primera vez (con un marcador), el panel se abre solo con una
bienvenida en lugar de las pestañas. Es la superficie natural, y mejor que una
cadena de `NSAlert`. Cinco pasos:

1. Qué hace la app, en dos frases.
2. El Acceso total al disco, con un botón que abre
   `x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles`
   (id de menú nuevo `externo:acceso_total`). El paso se marca solo cuando
   `hay_acceso_total_al_disco` pasa a cierto (tras relanzar).
3. Las notificaciones (`notificar::pedir_permiso`).
4. «Buscar actualizaciones automáticamente» (R2), sí o no.
5. Un preset de pestañas y secciones: «Solo disco», «Disco y memoria» o
   «Desarrollador» (más CPU, Proyectos, Worktrees, Ambientes y Docker en el menú).

Aparece **Menú › Ajustes › Secciones**, con casillas para las pestañas Actividad,
Memoria y CPU, y para las secciones de Desarrollo del menú.

**Tareas**

- [x] Pruebas: cada preset → secciones; el marcador evita repetir; cerrar a mitad
  deja valores por defecto razonables
- [x] Secciones en ajustes, menú y panel
- [x] `PrimeraVez.tsx`, con capturas sobre datos sintéticos
- [ ] Revisar en un Mac real con un usuario nuevo

**Hecho cuando**

- [ ] Un usuario nuevo acaba con permisos y secciones elegidos sin leer el README.

### B11: Inglés

- [x] **Issue:** #106
- **PR:** (cuatro: B11a menú, B11b panel, B11c web, B11d motor)
- **Depende de:** E8.e

**Diseño**

- **B11a, menú.** `textos.rs` con dos tablas (`es`, `en`) y `t(Clave)`, donde `Clave`
  es un enum. El idioma sale de `NSLocale.preferredLanguages`.
- **B11b, panel.** El idioma llega en `EstadoPanel`; diccionario en
  `web/src/panel/textos.ts`.
- **B11c, web.** `web/src/lib/i18n.ts` con `navigator.language`.
- **B11d, motor.** Los títulos de reglas llegan al menú y al panel desde el motor:
  `--idioma en|es`, con los textos en `analyzer/textos.py`. El CLI respeta `LANG`.
- Cada PR lleva un test de paridad de claves. Se actualiza `CLAUDE.md` en B11a.

**Desviación.** En B11a la clave no es un enum sino el propio texto en español, al
estilo gettext (`t("Salir")`): el test de paridad recorre el código fuente y exige
una entrada en inglés con los mismos `{}` para cada literal que pasa por `t`/`tf`.
El idioma se elige una vez al arrancar y llega al panel en `EstadoPanel.idioma` y al
motor como `--idioma`. Quedan en español los textos largos del motor (descripciones
de recomendaciones, informe de consola y HTML), los agentes y los `detail` de error
del servidor.

**Hecho cuando**

- [ ] Con el Mac en inglés, el menú, el panel, la web y el CLI salen enteros en
  inglés. Hecho en código y en las capturas del panel; falta verlo en un Mac real.

---

## 9. Distribución

### R1 = E5.1: Certificado autofirmado

- [x] **Issue:** #97
- **PR:**

Paso manual tuyo, documentado en el [runbook](../../runbooks/app-bandeja.md). El PR
cambia la firma para usar la identidad del llavero y anota la prueba: actualizar y
comprobar que el Acceso total al disco sigue concedido.

**Hecho cuando**

- [ ] Instalar una versión nueva encima no pierde el permiso de disco.

### R2: Autoactualización

- [x] **Issue:** #98
- **PR:**
- **Depende de:** R1

**Archivos:** `desktop/src-tauri/Cargo.toml`, `desktop/src-tauri/tauri.conf.json`,
`desktop/src-tauri/src/actualizar.rs (nuevo)`, `desktop/src-tauri/src/estado_panel.rs`,
`docs/runbooks/app-bandeja.md`

**Diseño**

- `tauri-plugin-updater` con el endpoint
  `https://github.com/ArtemioPadilla/Disk-Use-Analyzer/releases/latest/download/latest.json`.
- Las actualizaciones se firman con una clave de Tauri (`tauri signer generate`), no
  con Apple. La clave privada no entra en el repo; la pública va en
  `tauri.conf.json`. `bundle.createUpdaterArtifacts: true`, en
  `tauri.actualizador.conf.json`, que `empaquetar-release.sh` añade solo con la clave
  privada puesta: en `tauri.conf.json` rompería todo `tauri build` sin ella.
- Comprueba al arrancar (con 60 s de retraso) y cada 24 h, solo si está activado.
  También desde el menú › «Buscar actualizaciones ahora».
- Con versión nueva: un aviso en el pie del panel y una fila en el menú, «Actualización
  disponible: vX.Y», con «Ver novedades» e «Instalar y reiniciar…» (confirmación
  nativa; antes se cancela lo que esté en curso). Nunca se instala sola.
- Runbook de release: firmar con R1, generar los artefactos del actualizador, subir
  `latest.json`. El motor (unos 77 MB) va en cada actualización.

**Tareas**

- [x] Prueba pura: comparar versiones (`0.4.0` < `0.4.1` < `0.10.0`; sin
  prerreleases)
- [x] Plugin, comprobación, aviso en el panel y fila del menú (Ajustes ›
  Actualizaciones, y una fila en el menú principal mientras hay versión nueva)
- [x] Runbook de release
- [ ] Probar en un Mac real de una versión a la siguiente, conservando el Acceso
  total al disco

**Hecho cuando**

- [ ] Una release nueva se ofrece en ≤ 24 h y se instala sin perder permisos.

**Seguridad**

- Un `.sig` alterado se rechaza (se prueba).
- La única llamada a red nueva es a `github.com`, y se puede desactivar.

### R3 = E5.3: Intel

- [x] **Issue:** #99
- **PR:**

**Diseño.** Dos `.zip`, uno por arquitectura. El motor Python no se une con `lipo`, y
dos motores en un binario universal duplicarían el tamaño. `preparar-motor.sh` gana
`--arch arm64|x86_64`. La build Intel se hace con `--target x86_64-apple-darwin` y se
prueba con Rosetta, o en un runner Intel si GitHub aún lo ofrece.

**Tareas**

- [ ] `preparar-motor.sh --arch` y prueba del motor x86_64 bajo Rosetta (el script
  está; la prueba bajo Rosetta necesita un Mac)
- [ ] Build x86_64 y artefacto en la release (`empaquetar-release.sh --arch x86_64`
  y `generar-latest-json.sh` están; falta la build en un Mac)
- [ ] Revisar en Intel o con Rosetta: menú, panel, análisis y «Liberar lo seguro»

**Hecho cuando**

- [ ] El `.zip` de Intel abre y analiza en un Mac Intel.

### R4: Homebrew

- [x] **Issue:** #100
- **PR:**
- **Depende de:** R3

**Diseño.** Un tap propio (`ArtemioPadilla/homebrew-tap`, repositorio nuevo: lo creas
tú) con `Casks/disk-use-analyzer.rb`: `on_arm` y `on_intel`, `sha256` y un `caveats`
sobre el clic derecho → Abrir mientras no haya notarización. No se quita la
cuarentena. El cask oficial espera a R5. La plantilla está en
`packaging/homebrew/disk-use-analyzer.rb` y `desktop/tools/generar-cask.sh vX.Y.Z` la
rellena; el repositorio del tap lo creas tú.

**Hecho cuando**

- [ ] `brew install --cask artemiopadilla/tap/disk-use-analyzer` instala la versión
  publicada.

---

## 10. Diseño sin tareas: S3–S7 y B12

E8.a se decidió por el monitor completo: S3–S7 están implementadas, cada una como
pestaña o sección del panel (Red; Sistema con batería, temperaturas, ventiladores y
dispositivos; la GPU en la pestaña CPU). B12 no: necesita R5 (cuenta de desarrollador
de Apple, decisión E5.2). La IP pública es la única llamada externa además de las
actualizaciones, y está apagada salvo que se encienda en Ajustes › Red (E8.c).

| | Qué | Cómo | Bloqueos |
|---|---|---|---|
| S3 | Red: subida, bajada, IP local, latencia | `getifaddrs` y `sysctl NET_RT_IFLIST2`; interfaz primaria con `SCDynamicStore`. IP pública solo si E8.c lo permite. SSID con CoreWLAN, que pide Ubicación: apagado por defecto | E8.c · **Implementado** (ver abajo) |
| S4 | Batería | `IOPSCopyPowerSourcesInfo` (en `objc2-io-kit`, feature `ps`) y `AppleSmartBattery`: ciclos, capacidad de diseño y máxima, temperatura, adaptador | — · **Implementado** (`bateria.rs`, pestaña Sistema, `$bateria%`): IOPS declarado a mano; «Capacidad máxima» = `NominalChargeCapacity` / `DesignCapacity`, tope 100 % como Ajustes del Sistema. Cada 30 s solo con la pestaña o la etiqueta. Aviso de batería baja después (ronda 3: métrica `bateria_pct_menor_que` en `reglas.rs`, solo descargando, apagado por defecto) y su serie en `/monitor`; sin apps por energía (no es público). Falta un Mac: claves, esa capacidad, «sin batería» en un sobremesa |
| S5 | Temperaturas | Apple Silicon: `IOHIDEventSystemClient` (API privada). Intel: SMC. La del SSD ya la da D5 | API privada |
| | **S5 implementado** (`sensores.rs`, `Sensores.tsx`, sección de la pestaña Sistema; `$temp` en la barra) | Grupos CPU (núcleos de rendimiento y eficiencia), GPU, chip, SSD (la SMART de D5 si no hay sensor vivo), batería, otros; ventiladores del SMC (rpm, mín., máx.), solo lectura. Las funciones privadas se buscan con `dlsym`: si faltan, no hay lectura | **Falta un Mac:** que los grupos cuadren con Stats en Apple Silicon M1–M4 y en Intel; ventiladores en un portátil con ventilador y en uno sin él |
| S6 | GPU, ANE, FPS | `IOAccelerator` › `PerformanceStatistics`; ANE y FPS con IOReport (privada) | API privada |
| | **S6 implementado** (`gpu.rs`, sección GPU de la pestaña CPU; `$gpu%` en la barra) | Uso por acelerador con su serie de 2 min, renderizado y teselado; vatios de GPU y ANE por IOReport solo en Apple Silicon. FPS fuera: no hay API estable | **Falta un Mac:** uso frente a Monitor de Actividad › GPU; vatios frente a `powermetrics`; Intel con gráfica dedicada (dos filas) |
| S7 | Batería de Bluetooth | IOBluetooth y `system_profiler` (lento, en caché); pide permiso de Bluetooth | Permiso TCC · **Implementado** (`bluetooth.rs`): `BatteryPercent` del IORegistry sin permiso; auriculares con `system_profiler` solo con Ajustes › Sistema › «Incluir auriculares» (apagado), en su hilo, cada 10 min como mucho, tope 20 s; `NSBluetoothAlwaysUsageDescription` en `Info.plist`. Falta un Mac: qué clases publican la batería, el JSON real, si sale el diálogo |
| B12 | Widget de escritorio | Extensión WidgetKit en Swift; la app escribe `widget.json` en un App Group | **R5** |

- **S3 hecho** (pestaña Red): tasas por interfaz y total (`red.rs`, `NET_RT_IFLIST2`),
  interfaz primaria, IP local y router (`SCDynamicStore`, `getifaddrs`), latencia al
  router con ICMP sin privilegios (`latencia.rs`), apps que más usan la red con
  `nettop` cada 3 s solo con la pestaña abierta (`red_apps.rs`), `$bajada` y `$subida`
  en la plantilla. IP pública y SSID son ajustes del menú (Ajustes › Red), apagados por
  defecto (`red_opciones.rs`, `red_menu.rs`). Falta comprobar en un Mac: el formato de
  `nettop`, el eco ICMP, las llamadas a SystemConfiguration, CoreWLAN y CoreLocation, y
  que el aviso de Ubicación salga en una app sin Dock.

## 11. Al cerrar la épica

- [x] El mapa comparativo actualizado con lo hecho (nota de estado al principio;
  las tablas se reescriben al cerrar la revisión en un Mac).
- [ ] ROADMAP: E8 marcada; E4.3 (rebanada C), E4.2, E5.1 y E5.3 cerradas por PN.x, D9,
  R1 y R3.
- [x] `CLAUDE.md`: los módulos nuevos en «Menu-bar app»; el panel y sus reglas (solo
  ids vigentes, sin rutas ni comandos) en una sección propia; el cuarto camino de
  borrado (P0.1).
- [ ] Medido en un Mac real y anotado **sin cifras** en el PR final: la CPU en reposo
  de la app no empeora de forma apreciable frente a `7a566b0`, y la memoria con el
  panel destruido vuelve a la base.
- [ ] Una revisión adversarial final: qué se probó con datos reales y qué no.
