# E8 · Paridad con Stats e iStat Menus: plan de implementación

Mapa comparativo y razones: [2026-12-10-paridad-stats-istat.md](2026-12-10-paridad-stats-istat.md).
Este documento es el detalle: historias, tareas, archivos, interfaces, pruebas y
criterios de aceptación. Los identificadores (P0.1, D1, B4…) son los del mapa.

**Objetivo:** que nadie necesite otro monitor de barra para vigilar el disco, sin
convertir la app en un monitor general.

**Alcance de este plan.** Está escrito para el alcance recomendado en la decisión
**E8.a**: Fases 0 a 3, más S1 (memoria completa) y S2 (CPU mínima). Para S3–S7 y
B12, el plan solo deja el diseño ([§9](#9-diseño-sin-tareas-s3s7-y-b12)). La Fase 5
queda fuera. Si eliges el monitor general completo, esas historias se desarrollan
con el mismo formato antes de empezarlas.

**Cómo usar este plan.** Cada historia es un issue y un PR. Al abrir el PR, escribe
su número en la línea **PR**; al mergearlo, marca la historia y sus tareas. El PR
lleva `Closes #N`. Las tareas van en orden: la primera de cada historia es una
prueba que falla.

---

## 1. Reglas para todo el plan

- **Nada nuevo borra.** Si una métrica sugiere una acción, la acción es la que ya
  existe: `pedirLimpieza()` en la web y `--limpieza-rapida` en el menú. Las reglas
  de aviso **solo avisan** (B4 lo fija con un test).
- **La verja sigue siendo la única puerta.** P0.1 cierra el único camino que hoy
  no pasa por ella.
- **Ningún aviso de permisos nuevo.** Lo que necesite Ubicación, Bluetooth o
  Acceso total al disco se queda apagado o se degrada en silencio, como
  `categorias.rs`.
- **El icono nunca muere.** Ningún fallo de un lector nuevo (IOKit, SQLite,
  DiskArbitration) puede tumbar el poller ni el menú. Cada lector devuelve
  `Option` y se registra el fallo una vez.
- **Coste declarado.** Cada lector nuevo declara en un comentario cuánto cuesta una
  lectura y por qué su intervalo es el que es, como hace hoy `POLL_INTERVAL`. Lo que
  tarde más de unos milisegundos va en su propio hilo.
- **Separar FFI de interpretación.** Cada lector tiene una parte que llama a macOS
  (fina, sin lógica) y una función pura que interpreta. Las pruebas cubren la parte
  pura con fixtures sintéticos y corren en cualquier runner. La parte FFI se prueba
  en el job de Rust de `macos-latest` con aserciones de forma (por ejemplo: «hay un
  volumen montado en `/`»), nunca de valor.
- **Comprobado en pantalla.** Toda historia que cambie el menú termina con una tarea
  «revisar en un Mac real», porque `NSMenu` tiene sorpresas (spec del menú, §«Lo que
  se comprobó en pantalla»). El PR dice qué se vio y qué no.
- **Repo público.** Ningún dato medido en un Mac concreto en issues, PR, commits,
  documentos ni fixtures. Los fixtures son sintéticos y lo dicen.
- **Idioma.** Los mensajes de cara al usuario, en español. Los comentarios de código
  siguen la convención vigente (E6.5 sigue abierta).
- **Antes de mergear,** CI en verde: `clippy -D warnings`, `cargo test`, `pytest` y
  `npm test`.

## 2. Dependencias nuevas

Todas comprobadas en crates.io el 10 de diciembre de 2026. Las funciones que hacen
falta están en los bindings, salvo la interfaz SMART de NVMe, que se declara a mano
(D5).

| Crate | Versión | Para qué | Historias |
|---|---|---|---|
| `objc2-io-kit` | 0.3.2 | `IOBSDNameMatching`, `IOServiceGetMatchingService`, `IORegistryEntryGetParentIterator`, `IORegistryEntryCreateCFProperty`, `IOObjectConformsTo`, `IORegistryEntryGetRegistryEntryID`, `IOCreatePlugInInterfaceForService`, `IODestroyPlugInInterface` | D3, D5 |
| `objc2-disk-arbitration` | 0.3.2 | `DASessionCreate`, `DADiskCreateFromBSDName`, `DADiskCopyDescription` y las claves `kDADiskDescription*` | D1 |
| `rusqlite` (feature `bundled`) | 0.44 | El historial (P0.3) | P0.3, D7–D9 |
| `tauri-plugin-global-shortcut` | 2.4 | El atajo global | B5 |
| `tauri-plugin-updater` | 2.14 | La autoactualización | R2 |

`libc` 0.2.189 (ya es dependencia) declara `getmntinfo`, `proc_listallpids`,
`proc_pidpath`, `proc_pid_rusage`, `rusage_info_v4` (con `ri_diskio_bytesread`,
`ri_diskio_byteswritten` y `ri_phys_footprint`), `host_statistics64`,
`vm_statistics64` y `HOST_VM_INFO64`. `tray-icon` 0.24 (que trae Tauri) expone
`ns_status_item()` mediante `TrayIcon::with_inner_tray_icon`: de ahí sale el
`NSStatusBarButton` que necesitan B2, B5 y B10.

Desactiva las features por defecto de `objc2-io-kit` (`default-features = false`) y
activa solo las que compilen las funciones de arriba. Por defecto trae USB, HID,
red y serie.

## 3. Orden y dependencias

```
P0.1 ──────────────────────────────────────────────► B4
P0.2 ─┬─► D1 ─┬─► D2
      │       ├─► D3 ─┬─► D4 ─┬─► D9
      │       │       │       └─► S1 ─► S2
      │       │       └─► B2, B3
      │       └─► D5 ─► D6
      ├─► P0.3 ─► D7 ─► D8
      └─► B1
P0.4 ─► D3, D7, S1
P0.5 ─► B2, B5, B10
R1 ─► R2 ;  R3 ─► R4 ;  R5 (decisión) ─► B12
```

| # | Historia | Talla | PR |
|---|---|---|---|
| 1 | [P0.1](#p01-los-agentes-de-fondo-pasan-por-el-motor) Los agentes de fondo pasan por el motor | M | |
| 2 | [P0.2](#p02-capa-de-lectores-con-muestreo) Capa de lectores con muestreo | M | |
| 3 | [P0.4](#p04-gráficas-pequeñas-en-el-menú) Gráficas pequeñas en el menú | S | |
| 4 | [P0.5](#p05-acceso-al-botón-de-la-barra) Acceso al botón de la barra | S | |
| 5 | [D1](#d1-todos-los-volúmenes) Todos los volúmenes | M | |
| 6 | [D2](#d2-analizar-un-volumen-desde-el-menú) Analizar un volumen desde el menú | S | |
| 7 | [D3](#d3-actividad-de-lectura-y-escritura) Actividad de lectura y escritura | M | |
| 8 | [D4](#d4-quién-usa-el-disco) Quién usa el disco | M | |
| 9 | [D5](#d5-salud-smart-nvme) Salud SMART (NVMe) | M | |
| 10 | [D6](#d6-aviso-de-salud-del-disco) Aviso de salud del disco | S | |
| 11 | [P0.3](#p03-historial-persistente) Historial persistente | M | |
| 12 | [D7](#d7-historial-en-el-menú-y-en-la-web) Historial en el menú y en la web | M | |
| 13 | [D8](#d8-al-ritmo-actual-se-llena-en) «Al ritmo actual, se llena en…» | S | |
| 14 | [D9](#d9--e42-crecimiento-brusco-con-culpable) = E4.2 Crecimiento brusco con culpable | M | |
| 15 | [B4](#b4-reglas-de-aviso) Reglas de aviso | M | |
| 16 | [B5](#b5-atajo-global) Atajo global | S | |
| 17 | [B6](#b6-monitor-de-actividad-en-su-pestaña) Monitor de Actividad en su pestaña | S | |
| 18 | [B7](#b7-exportar-importar-y-restablecer-ajustes) Exportar, importar y restablecer ajustes | S | |
| 19 | [B10](#b10-voiceover) VoiceOver | S | |
| 20 | [S1](#s1-memoria-completa) Memoria completa | M | |
| 21 | [S2](#s2-cpu-mínima) CPU mínima | S | |
| 22 | [R1](#r1--e51-certificado-autofirmado) = E5.1 Certificado autofirmado | S | |
| 23 | [R2](#r2-autoactualización) Autoactualización | M | |
| 24 | [R3](#r3--e53-intel) = E5.3 Intel | M | |
| 25 | [R4](#r4-homebrew) Homebrew | S | |
| 26 | [B1](#b1-intervalo-y-pausa) Intervalo y pausa | S | |
| 27 | [B2](#b2-etiqueta-con-plantilla) Etiqueta con plantilla | M | |
| 28 | [B3](#b3-segundo-ítem-de-actividad) Segundo ítem de actividad | S | |
| 29 | [B8](#b8-colores) Colores | S | |
| 30 | [B9](#b9-primera-ejecución) Primera ejecución | M | |
| 31 | [B11](#b11-inglés) Inglés | L | |

P0.1 va primero porque es seguridad y porque B4 automatiza. P0.3 va después de la
Fase 1 de disco: D1, D3 y D5 se ven en el menú sin historial, y así el formato del
almacén se decide con las métricas reales sobre la mesa.

## 4. Decisiones que este plan da por tomadas

Son las recomendaciones del mapa. Si eliges otra cosa, cambian las historias
indicadas.

| | Decisión | Lo que asume el plan | Si eliges otra cosa |
|---|---|---|---|
| E8.a | Alcance | Fases 0–3 + S1 + S2 | Se desarrollan S3–S7 y B12 |
| E8.b | Dónde viven los ajustes nuevos | Valores sueltos: submenús nativos y un `NSAlert` con campo de texto. Reglas: la página `/settings` de la web, que escribe `reglas.json` en el directorio de config de la app; la app lo relee | B4, B8 y B9 necesitarían una ventana nativa (rebanada C) |
| E8.c | Llamadas externas | Ninguna, salvo comprobar actualizaciones en `github.com`, que se puede desactivar y se pregunta en B9 | Sin R2, o R2 solo manual |
| E8.d | Almacén del historial | SQLite. El servidor Python lo lee con el `sqlite3` de la biblioteca estándar, sin dependencias nuevas | P0.3 y D7 |
| E8.e | Inglés | Sí, con el español como referencia | Sin B11 |

---

## 5. Fase 0 · Precondiciones

### P0.1: Los agentes de fondo pasan por el motor

- [ ] **Issue:**
- **PR:**

`agents_manager.py` lleva comandos propios: `rm -rf ~/Library/Caches/*`,
`rm -rf /tmp/*`, `docker system prune -f` y `find ~/Library/Logs … -delete`. Los
ejecuta con `subprocess.run(cmd, shell=True)` cuando llega
`POST /api/agents/{id}/run?confirm=true`. Ninguno pasa por `puede_borrarse`. Hay
dos problemas más: `rm -rf ~/Library/Caches/*` es justo el comando que E2.1 tuvo que
sustituir, y `docker system prune -f` borra contenedores parados, que la regla de
Docker del menú nunca toca.

**Archivos:** `agents_manager.py`, `disk_analyzer_web.py`, `tests/test_agents.py`,
`tests/test_agents_api.py`, `web/src/components/AgentsPanel.tsx`, `CLAUDE.md`

**Diseño**

Cada agente nombra **ids de regla** en lugar de comandos. Los comandos salen de
`DiskAnalyzerCore(...).limpieza_rapida()`, pasado por `limpiezas_rapidas()`, que ya
filtra por consecuencia, quita lo `solo_lista` y solo devuelve comandos construidos
por `analyzer/comandos.py`.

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

`run_agent(dry_run=True)` devuelve `would_run` con los comandos que daría el motor
en ese momento: lo que se ve en la simulación es lo que se ejecutaría.
`run_agent(dry_run=False)` ejecuta esos mismos comandos y mide lo liberado como
hasta ahora (delta de `shutil.disk_usage("/")`). Si una regla no sale en
`limpieza_rapida()` porque no hay nada que limpiar, el agente no ejecuta nada y lo
dice.

**Tareas**

- [ ] Prueba que falla: ninguna definición contiene `rm `, `-delete`, `prune` ni la
  clave `commands`
- [ ] Prueba que falla: con `limpieza_rapida` sustituido por una lista falsa,
  `would_run` es exactamente su `command` filtrado por ids, y un id ausente no
  ejecuta nada
- [ ] Prueba que falla: `docker_pruner` nunca produce una regla con consecuencia
  distinta de `regenera`
- [ ] Sustituir `commands` por `reglas` y resolverlas contra el motor
- [ ] El panel de agentes muestra las reglas (título y consecuencia), no comandos
- [ ] Añadir el camino a la lista de `CLAUDE.md` («Safety invariant: the deletion
  gate»)

**Hecho cuando**

- [ ] Ningún agente puede ejecutar un comando que no haya pasado por la verja.
- [ ] La simulación y la ejecución muestran los mismos comandos.
- [ ] `CLAUDE.md` nombra los cuatro caminos que borran.

**Seguridad**

- Un test de mutación: si `run_agent` vuelve a aceptar una cadena de comando,
  falla.
- El planificador sigue siendo siempre simulación (no cambia).

### P0.2: Capa de lectores con muestreo

- [ ] **Issue:**
- **PR:**

Hoy, en `lib.rs`, un solo bucle lee el disco cada 5 s y el swap con su culpable cada
12 vueltas. Las historias siguientes añaden lectores con intervalos muy distintos:
E/S cada segundo, SMART cada 30 min, volúmenes cada 5 s. Sin una capa común, `run()`
(ya pasa de 1.100 líneas) acabaría con un bucle por lector.

**Archivos:** `desktop/src-tauri/src/muestreo.rs (nuevo)`, `desktop/src-tauri/src/lib.rs`

**Interfaces**

```rust
/// What a reader produced. One variant per kind of measurement; consumers
/// match on the ones they care about and ignore the rest.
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
    fn intervalo(&self) -> Duration;
    /// `None` means "could not read this time", never zero.
    fn leer(&mut self) -> Option<Muestra>;
}

pub struct Planificador { /* readers with their next due Instant */ }
impl Planificador {
    pub fn nuevo(lectores: Vec<Box<dyn Lector>>, pausado: Arc<AtomicBool>) -> Self;
    /// Pure scheduling: which readers are due at `ahora`, and when to wake next.
    pub fn vencidos(&mut self, ahora: Instant) -> (Vec<usize>, Instant);
    /// Runs on its own thread; sends every sample to `salida`.
    pub fn arrancar(self, salida: mpsc::Sender<Muestra>);
}
```

Un consumidor único (el hilo que hoy es el poller) recibe las `Muestra`, guarda la
última de cada tipo en un `Arc<Mutex<Ultimas>>` y actualiza el menú. Así el menú y
las reglas leen siempre del mismo sitio.

**Tareas**

- [ ] Pruebas puras de `vencidos` con un reloj falso: cada lector respeta su
  intervalo; el siguiente despertar es el mínimo; con `pausado` no vence nada; un
  lector que devuelve `None` no retrasa a los demás
- [ ] `muestreo.rs` con el planificador
- [ ] Mover la lectura de disco y la de swap a dos lectores; el poller pasa a
  consumir `Muestra`
- [ ] Revisar en un Mac real que el menú, el anillo y los avisos se comportan igual
  que antes

**Hecho cuando**

- [ ] Sin cambios visibles: mismas cifras, mismos avisos, mismo ritmo.
- [ ] Añadir un lector es implementar `Lector` y registrarlo en una línea.
- [ ] Las pruebas de `lib.rs` siguen pasando sin tocarlas.

**Seguridad**

- Un lector que entra en pánico no tumba el planificador: cada `leer()` va dentro de
  `catch_unwind` y el lector se desactiva tras tres pánicos seguidos, con un registro.

### P0.3: Historial persistente

- [ ] **Issue:**
- **PR:**
- **Depende de:** P0.2

**Archivos:** `desktop/src-tauri/src/historial.rs (nuevo)`,
`desktop/src-tauri/src/historial.sql (nuevo)`, `desktop/src-tauri/Cargo.toml`,
`desktop/src-tauri/src/lib.rs`

**Diseño**

Un fichero SQLite en el directorio de config de la app (`historial.sqlite`), en modo
WAL para que el servidor Python lo lea mientras la app escribe. El esquema vive en
`historial.sql`: Rust lo carga con `include_str!` y los tests de Python lo leen del
mismo fichero, así que hay una sola definición.

```sql
-- historial.sql (user_version = 1)
CREATE TABLE IF NOT EXISTS serie (
  metrica  TEXT    NOT NULL,          -- 'libre', 'purgable', 'swap', 'lectura', 'escritura', 'memoria', 'presion', 'cpu'
  volumen  TEXT    NOT NULL DEFAULT '', -- '' = boot volume; otherwise the volume UUID
  cubo     INTEGER NOT NULL,          -- unix seconds, start of the bucket
  ancho    INTEGER NOT NULL,          -- 60 or 600 seconds
  minimo   REAL, maximo REAL, suma REAL, n INTEGER,
  PRIMARY KEY (metrica, volumen, ancho, cubo)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS evento (
  ts INTEGER NOT NULL, tipo TEXT NOT NULL, bytes INTEGER, detalle TEXT  -- 'limpieza', 'aviso'
);
```

- **Escritura:** `registrar(metrica, volumen, ts, valor)` hace un *upsert* que acumula
  mínimo, máximo, suma y n en el cubo de 60 s. Las escrituras se agrupan en una
  transacción por minuto, no una por muestra.
- **Compactación:** una vez por hora, los cubos de 60 s con más de 48 h pasan a cubos
  de 600 s. Es el mismo esquema que iStat (6 s y 144 s), con más margen.
- **Poda:** se borra lo que tenga más días que la retención (30 por defecto; 7, 30 o
  90 elegibles).
- **Lectura:** `serie(metrica, volumen, desde, hasta) -> Vec<Punto>` con
  `Punto { ts, media, minimo, maximo }`. Donde no hay cubos, no hay puntos: el reposo
  se ve como un hueco, nunca como un cero.
- **Eventos:** `liberar.rs` registra cada limpieza medida (`tipo='limpieza'`,
  `bytes` = lo liberado medido). D8 los usa para no confundir una limpieza con una
  tendencia.
- **Tamaño esperado:** por métrica, unos 2.900 cubos de 60 s más unos 4.300 de 600 s.
  Con ocho métricas son unos 3 MB. Se comprueba en la tarea de medir.
- **Fallos:** si el fichero no se puede abrir (disco lleno, permisos), el historial se
  desactiva para esa sesión y el menú lo dice en Ajustes. Nunca bloquea al poller:
  escribe un hilo propio que recibe por canal.

**Tareas**

- [ ] Pruebas con `Connection::open_in_memory()`: agregación en un cubo; cambio de
  cubo; compactación a 600 s conserva mínimo, máximo y media; poda; lectura con
  huecos sin inventar ceros; migración por `user_version`
- [ ] Prueba con un fichero temporal: un lector en WAL abierto mientras se escribe
  no bloquea ni falla
- [ ] `historial.rs` y su hilo escritor; el consumidor de P0.2 le envía libre,
  purgable y swap
- [ ] Ajustes › Historial: «Guardar historial» (activado), «Conservar: 7 / 30 /
  90 días» y «Borrar historial…» con confirmación nativa
- [ ] Medir en un Mac real el tamaño tras 24 h y la CPU del hilo escritor

**Hecho cuando**

- [ ] Tras un reposo, la serie tiene un hueco y no ceros.
- [ ] El fichero no pasa de lo estimado tras la compactación.
- [ ] Borrar el historial lo deja vacío y la app sigue grabando.

**Seguridad**

- El historial solo guarda cifras agregadas y nombres de métrica: ninguna ruta,
  nombre de archivo ni nombre de app (las apps de D4 y D9 no se persisten).

### P0.4: Gráficas pequeñas en el menú

- [ ] **Issue:**
- **PR:**

**Archivos:** `desktop/src-tauri/src/grafica.rs (nuevo)`, `desktop/src-tauri/src/menu_nativo.rs`

**Diseño**

`grafica.rs` dibuja con `tiny-skia`, igual que `anillo.rs`:

```rust
pub enum Forma { Linea, Espejo }  // Espejo: one series up, the other down (read/write)
pub struct Serie<'a> { pub puntos: &'a [Option<f64>], pub color: Rgb }
/// PNG at 2x for a row `ancho_pt` x `alto_pt` points. `None` if there is nothing to draw.
pub fn png(series: &[Serie], forma: Forma, ancho_pt: u32, alto_pt: u32) -> Option<Vec<u8>>;
/// Pure: data to pixel coordinates; `None` points split the path (gaps).
fn trazos(puntos: &[Option<f64>], ancho: f32, alto: f32, max: f64) -> Vec<Vec<(f32, f32)>>;
```

`menu_nativo.rs` gana `poner_grafica(item_id, png)`: un `NSImageView` dentro de la
vista propia del ítem, con el mismo mecanismo que las filas informativas
(`poner_etiqueta` con `setView`). No se usa `NSMenuItem.image`, que no se dibuja en
ítems con submenú (spec del menú). El escalado vertical es automático, con un mínimo
para que el ruido no parezca actividad.

**Tareas**

- [ ] Pruebas puras de `trazos`: escala; huecos; serie constante sin dividir por
  cero; todo `None` → sin trazos; `Espejo` mantiene las dos series en su mitad
- [ ] `grafica.rs` y `poner_grafica`
- [ ] Revisar en un Mac real en claro, oscuro y con «Aumentar contraste»

**Hecho cuando**

- [ ] Una fila de prueba muestra una línea nítida a 2× en los tres modos.
- [ ] `menu_nativo::aplicar` no borra la gráfica al reescribir los textos.

### P0.5: Acceso al botón de la barra

- [ ] **Issue:**
- **PR:**

B2 (doble línea), B5 (abrir el menú con un atajo) y B10 (etiqueta de VoiceOver)
necesitan el `NSStatusBarButton`. Tauri no lo expone directamente, pero
`TrayIcon::with_inner_tray_icon(|t| t.ns_status_item())` devuelve el
`NSStatusItem`.

**Archivos:** `desktop/src-tauri/src/barra.rs (nuevo)`

**Tareas**

- [ ] `barra::con_boton(&TrayIcon, |&NSStatusBarButton| ...)`, en el hilo principal
  (`run_on_main_thread`)
- [ ] `barra::abrir_menu(&TrayIcon)` con `performClick`
- [ ] Revisar en un Mac real que `abrir_menu` despliega el menú y que repetirlo no
  deja dos abiertos

**Hecho cuando**

- [ ] Las tres historias que dependen de esto pueden llamar a `barra.rs` sin tocar
  Tauri.

---

## 6. Fase 1 · El disco

### D1: Todos los volúmenes

- [ ] **Issue:**
- **PR:**
- **Depende de:** P0.2

**Archivos:** `desktop/src-tauri/src/volumenes.rs (nuevo)`, `desktop/src-tauri/src/lib.rs`,
`desktop/src-tauri/src/ajustes.rs`, `disk_analyzer_core.py` (`get_all_drives`),
`tests/test_core_engine.py`, `docs/runbooks/app-bandeja.md`

**Diseño**

```rust
pub enum TipoVolumen { Arranque, Interno, Externo, Red, Imagen }
pub struct Volumen {
    pub id: String,              // media UUID when DiskArbitration gives one, else the mount path
    pub montaje: PathBuf,
    pub nombre: String,
    pub bsd: Option<String>,     // "disk4s1"
    pub fs: String,              // "apfs", "exfat", "smbfs"…
    pub total: u64,
    pub libre: u64,
    pub tipo: TipoVolumen,
    pub expulsable: bool,
    pub cifrado: Option<bool>,
    pub protocolo: Option<String>, // "USB", "Thunderbolt", "PCI-Express"…
    pub modelo: Option<String>,
}
/// FFI: getmntinfo(MNT_NOWAIT) + DiskArbitration descriptions.
pub fn listar() -> Vec<Volumen>;
/// Pure: what the menu shows.
pub fn clasificar(fs: &str, flags: u32, montaje: &Path, desc: &Descripcion) -> TipoVolumen;
pub fn visibles(todos: &[Volumen], ocultos: &[String], externos: bool) -> Vec<&Volumen>;
```

- **Qué se lista.** `getmntinfo(MNT_NOWAIT)`. Se omite lo que lleva `MNT_DONTBROWSE`
  (los volúmenes de sistema de APFS: `/System/Volumes/*`, VM, Preboot) y los sistemas
  `devfs`, `autofs` y `nullfs`. Sale lo mismo que en la barra lateral del Finder.
- **El de arranque** sigue leyéndose con `disk::read()`, con su libre estricto y su
  purgable aparte. Los demás usan el `f_bavail` de `statfs`.
- **Volúmenes de red.** Un `statfs` sobre un montaje SMB caído puede colgarse.
  `MNT_NOWAIT` devuelve las cifras en caché sin preguntar al servidor; el refresco
  de los volúmenes `smbfs`, `nfs`, `afpfs` y `webdav` va en un hilo aparte con un
  tope de 2 s, y si no responde, la fila dice «sin respuesta».
- **Menú.** Bajo las categorías, una fila por volumen visible:
  `● Nombre   N GB libres de N GB ›`. El submenú tiene «Abrir en Finder»,
  «Analizar» (D2), «Expulsar…» si es expulsable, y la información (sistema de
  archivos, conexión, modelo y si está cifrado). El anillo de categorías sigue
  siendo solo del arranque.
- **Expulsar.** Pide confirmación nativa («¿Expulsar «Nombre»?») y llama a
  `NSWorkspace.unmountAndEjectDeviceAtURL:error:`. Si falla porque algo lo usa, se
  muestra el mensaje de macOS.
- **Ajustes › Volúmenes.** «Mostrar discos externos» (activado), una casilla por
  volumen visto (se recuerda por `id`) y «Volumen de la barra», con el de arranque
  por defecto. Si eliges otro, el anillo muestra solo usado y libre, sin categorías,
  porque las categorías solo se miden en el arranque.
- **Web.** En Unix, `get_all_drives` deja de devolver solo `/`: devuelve `/` más cada
  `/Volumes/*` que sea un punto de montaje (`os.path.ismount`), con
  `shutil.disk_usage`. `/api/system/drives` ya lo sirve.

**Tareas**

- [ ] Pruebas puras: `clasificar` con descripciones sintéticas (USB extraíble →
  Externo; `smbfs` → Red; `.dmg` montado → Imagen; el arranque); `visibles` respeta
  ocultos y el ajuste de externos; ordenar con el arranque primero y luego por nombre
- [ ] Prueba de forma en macOS: `listar()` contiene un volumen con `montaje == "/"`
- [ ] `volumenes.rs` como `Lector` cada 5 s (`getmntinfo` con `MNT_NOWAIT` no toca el
  disco; medir el coste y anotarlo)
- [ ] Filas, submenús y Ajustes › Volúmenes
- [ ] Expulsar con confirmación
- [ ] `get_all_drives` en Unix, con su test sobre un `ismount` sustituido
- [ ] Revisar en un Mac real con un USB, una imagen `.dmg` y, si se puede, un recurso
  SMB; desconectar la red con el SMB montado y comprobar que el menú no se congela

**Hecho cuando**

- [ ] Conectar un disco lo muestra en el menú en ≤ 5 s y expulsarlo lo quita.
- [ ] Un volumen de red caído no congela el menú.
- [ ] Ocultar un volumen sobrevive a reiniciar la app.

**Seguridad**

- Ningún volumen nuevo gana acciones de borrado. Un test fija que
  `limpiezas_rapidas` no devuelve ninguna regla cuya ruta empiece por `/Volumes/`
  (hoy no hay ninguna; la prueba evita que aparezca).

### D2: Analizar un volumen desde el menú

- [ ] **Issue:**
- **PR:**
- **Depende de:** D1

**Archivos:** `desktop/src-tauri/src/lib.rs`, `desktop/src-tauri/src/analisis.rs`

**Tareas**

- [ ] Prueba: el id de menú `analizar:<id>` resuelve a la ruta de montaje del volumen
  y un id desconocido no lanza nada
- [ ] El submenú Analizar lista los volúmenes visibles, después de «Elegir carpeta…»;
  reutiliza el camino de «Elegir carpeta»
- [ ] «Ver último resultado» dice de qué volumen es el informe
- [ ] Revisar en un Mac real con un USB

**Hecho cuando**

- [ ] Se analiza un disco externo sin pasar por el selector de carpetas.

**Seguridad**

- El análisis de un volumen externo no añade nada a «Liberar lo seguro», que es del
  arranque (cubierto por la prueba de D1).

### D3: Actividad de lectura y escritura

- [ ] **Issue:**
- **PR:**
- **Depende de:** D1, P0.4

**Archivos:** `desktop/src-tauri/src/actividad.rs (nuevo)`, `desktop/src-tauri/Cargo.toml`,
`desktop/src-tauri/src/lib.rs`

**Diseño**

- **De volumen a disco físico.** `IOBSDNameMatching(kIOMainPortDefault, 0, bsd)` →
  `IOServiceGetMatchingService` da el `IOMedia`. Desde ahí se recorren los padres en
  el plano de servicios (`IORegistryEntryGetParentIterator`, a lo ancho, con un tope
  de 256 nodos y un conjunto de visitados por `IORegistryEntryGetRegistryEntryID`)
  hasta el primero que cumpla `IOObjectConformsTo(…, "IOBlockStorageDriver")`. Así lo
  hace Stats; es lo que arregla los APFS externos que daban 0.
- **Contadores.** `IORegistryEntryCreateCFProperty(driver, "Statistics")` → claves
  `"Bytes (Read)"` y `"Bytes (Write)"`. Son acumulados desde el arranque.
- **Un disco físico, una fila.** Varios volúmenes APFS comparten driver. Se agrupan
  por el id de registro del driver, así que la actividad se muestra por disco físico
  (con los nombres de sus volúmenes) y no se cuenta dos veces.
- **Tasa.** Pura y testeable:

  ```rust
  pub struct Contadores { pub leidos: u64, pub escritos: u64, pub en: Instant }
  /// None when the counters went backwards (driver reset, disk reconnected) or no time passed.
  pub fn tasa(antes: &Contadores, ahora: &Contadores) -> Option<(f64, f64)>;
  pub fn formato_tasa(bytes_por_s: f64) -> String; // "0 KB/s", "850 KB/s", "12,4 MB/s", "1,2 GB/s"
  ```

- **Intervalo.** 1 s mientras el menú esté abierto o la etiqueta o el segundo ítem
  (B2, B3) muestren actividad. Si no, 60 s, que basta para el historial: la media del
  minuto sale de la diferencia de acumulados, sin muestrear cada segundo. Leer una
  propiedad del IORegistry no lanza procesos; su coste se mide y se anota.
- **Menú.** Una fila `Actividad   ↓ N MB/s  ↑ N MB/s ›` bajo Disco, con una gráfica
  `Espejo` de los últimos 2 min debajo. El submenú tiene una fila por disco físico y,
  por disco, «Leído desde el arranque» y «Escrito desde el arranque».

**Tareas**

- [ ] Pruebas puras: `tasa` con contadores normales, contadores que retroceden y
  tiempo cero; `formato_tasa` en sus cuatro rangos con coma decimal (como `cifra()`)
- [ ] Prueba pura de la búsqueda del driver sobre un grafo sintético
  (`fn buscar(inicio, padres: impl Fn(Id) -> Vec<Id>, es_driver: impl Fn(Id) -> bool)`):
  driver directo; varios niveles; ciclo; dos drivers → ninguno, como Stats
- [ ] Prueba de forma en macOS: el disco de arranque devuelve contadores y el
  acumulado de escritura no baja entre dos lecturas
- [ ] `actividad.rs` como `Lector`, con el intervalo variable
- [ ] Fila, gráfica y submenú
- [ ] Revisar en un Mac real: copiar un archivo grande y ver subir la escritura; un
  USB APFS no sale a 0

**Hecho cuando**

- [ ] La actividad del menú se mueve al copiar un archivo y vuelve a cero al
  terminar.
- [ ] Con el menú cerrado y sin etiqueta de actividad, la app no muestrea cada
  segundo.

### D4: Quién usa el disco

- [ ] **Issue:**
- **PR:**
- **Depende de:** D3

**Archivos:** `desktop/src-tauri/src/procesos.rs (nuevo)`, `desktop/src-tauri/src/memoria.rs`,
`desktop/src-tauri/src/lib.rs`

**Diseño**

- **Agrupar por app, una sola vez.** `memoria.rs` ya sube por el árbol de procesos
  hasta el `.app` (`parsear_ps`, `app_de`). Esa lógica pasa a `procesos.rs`, con la
  tabla construida desde `proc_listallpids` + `proc_pidpath` +
  `proc_pidinfo(PROC_PIDTBSDINFO)` (padre). Así deja de hacer falta lanzar `ps`.
  `memoria.rs` la usa sin cambiar su comportamiento: sus pruebas siguen igual.
- **Instantánea.** Por PID, `proc_pid_rusage(pid, RUSAGE_INFO_V4)` da
  `ri_diskio_bytesread`, `ri_diskio_byteswritten` y `ri_proc_start_abstime`.

  ```rust
  pub struct Instantanea { pub en: Instant, pub por_pid: HashMap<i32, (u64 /*start*/, u64, u64)> }
  /// Per-app (read, written) between two snapshots. A PID whose start time changed
  /// is a different process (PID reuse) and counts from zero.
  pub fn diferencia(a: &Instantanea, b: &Instantanea, app_de: impl Fn(i32) -> Option<String>)
      -> Vec<(String, u64, u64)>;
  ```

- **Procesos ajenos.** `proc_pid_rusage` devuelve `EPERM` con procesos de otro
  usuario o de root, y se omiten en silencio. **Por verificar en un Mac real** si
  salen los del sistema que más escriben (`mds_stores`, `backupd`, `kernel_task`). Si
  no salen, el submenú lo dice al final: «Los procesos del sistema no se pueden
  medir sin permisos».
- **Cuándo.** Solo con el submenú «Quién usa el disco» abierto (cada 2 s), o cada 60 s
  si la regla de crecimiento de D9 está activa. No se persiste ningún nombre de app.
- **Menú.** Dentro de «Actividad ›»: «Quién usa el disco», con las 5 apps que más leen
  o escriben ahora (`Nombre  ↓ N MB/s  ↑ N MB/s`), «Mostrar en Finder» para las que
  son `.app` (el prefijo `ver_app:` ya existe) y «Abrir Monitor de Actividad» (B6).

**Tareas**

- [ ] Pruebas puras de `diferencia`: reutilización de PID; proceso desaparecido;
  contador que baja; varios helpers de la misma app suman en una fila; orden por el
  mayor de lectura y escritura; corte a N
- [ ] Extraer `procesos.rs` desde `memoria.rs` sin cambiar sus pruebas
- [ ] FFI de la tabla y de la instantánea, con prueba de forma (el propio PID de la app
  aparece)
- [ ] Submenú
- [ ] Revisar en un Mac real: con una copia grande en marcha, el Finder aparece
  arriba; anotar en el PR si salen los procesos del sistema

**Hecho cuando**

- [ ] Una app que escribe mucho aparece arriba en ≤ 4 s con su nombre de app, no el
  del helper.
- [ ] Con el submenú cerrado, no se recorren procesos (salvo la regla de D9).

### D5: Salud SMART (NVMe)

- [ ] **Issue:**
- **PR:**
- **Depende de:** D1

**Archivos:** `desktop/src-tauri/src/smart.rs (nuevo)`, `desktop/src-tauri/src/lib.rs`

**Diseño**

- **Encontrar el dispositivo.** Desde el `IOMedia` del volumen de arranque, se suben
  padres hasta el primero con la propiedad `"NVMe SMART Capable" == true`.
- **Interfaz.** No está en `objc2-io-kit`, así que se declara a mano:

  ```rust
  #[repr(C)] pub struct NvmeSmartLog { /* 512 bytes, NVMe spec "SMART / Health Information" */ }
  const _: () = assert!(std::mem::size_of::<NvmeSmartLog>() == 512);
  #[repr(C)] struct IONVMeSMARTInterface {
      _reserved: *mut c_void,
      query_interface: extern "C" fn(*mut c_void, CFUUIDBytes, *mut *mut c_void) -> i32,
      add_ref: extern "C" fn(*mut c_void) -> u32,
      release: extern "C" fn(*mut c_void) -> u32,
      version: u16, revision: u16,
      smart_read_data: extern "C" fn(*mut c_void, *mut NvmeSmartLog) -> i32,
      // the rest of the vtable is not used
  }
  // kIONVMeSMARTUserClientTypeID  AA0FA6F9-C2D6-457F-B10B-59A13253292F
  // kIONVMeSMARTInterfaceID       CCD1DB19-FD9A-4DAF-BF95-12454B230AB6
  // kIOCFPlugInInterfaceID        C244E858-109C-11D4-91D4-0050E4C6426F
  ```

  `IOCreatePlugInInterfaceForService(dev, UserClientTypeID, CFPlugInInterfaceID)` →
  `QueryInterface(InterfaceID)` → `SMARTReadData` → `Release` y
  `IODestroyPlugInInterface` siempre, también en el camino de error.
- **Interpretación.** Pura, sobre los 512 bytes:

  ```rust
  pub struct Salud {
      pub vida_restante: u8,        // 100 - percent_used, saturating (percent_used can exceed 100)
      pub escrito: u64, pub leido: u64, // data units x 512_000 bytes, from 128-bit LE, saturating
      pub temperatura_c: Option<i16>,   // u16 LE in Kelvin, minus 273; None when 0
      pub horas: u64, pub ciclos: u64, pub apagados_inesperados: u64, pub errores_de_medio: u64,
      pub repuesto: u8, pub umbral_repuesto: u8,
      pub avisos: AvisosNvme,       // critical_warning bits 0..4
  }
  pub enum Veredicto { Buena, Desgastada, Revisar }
  pub fn interpretar(log: &[u8; 512]) -> Salud;
  pub fn veredicto(s: &Salud) -> Veredicto; // Revisar: any warning bit or media errors > 0; Desgastada: life < 20 %
  ```

- **Cuándo.** Al arrancar y cada 30 min, en su hilo. El dato cambia despacio.
- **Menú.** Una fila `Salud del disco   Buena ›` bajo Disco. El submenú tiene vida
  restante, datos escritos, temperatura, horas encendido, ciclos, apagados
  inesperados, errores de medio y repuesto (con su umbral). Si el disco no expone
  SMART (USB, SATA, algunos Intel): «Salud: este disco no la informa». SATA queda
  fuera, como hace Stats por defecto.
- **Sin privilegios.** La app no está en sandbox. Stats lee esto sin helper. **Por
  verificar** en la primera tarea FFI con la app sin firmar.

**Tareas**

- [ ] Pruebas puras con logs sintéticos: temperatura little-endian (`[0x3A, 0x01]` →
  314 K → 41 °C); `percent_used` 120 → vida 0; unidades de datos de 128 bits que
  desbordan u64 → saturan; cada bit de `critical_warning` a su texto; veredictos en
  los tres casos
- [ ] FFI con liberación garantizada (un `Drop` sobre el plugin)
- [ ] Prueba de forma en macOS: en Apple Silicon, `leer()` devuelve `Some` y la vida
  está entre 0 y 100. Si el runner de CI no expone NVMe, la prueba se salta **y lo
  dice en su salida**
- [ ] Fila y submenú
- [ ] Revisar en un Mac real con el disco interno y con un USB

**Hecho cuando**

- [ ] El disco interno de un Mac con Apple Silicon muestra su salud.
- [ ] Un disco sin SMART lo dice y no deja la fila vacía.

### D6: Aviso de salud del disco

- [ ] **Issue:**
- **PR:**
- **Depende de:** D5

**Archivos:** `desktop/src-tauri/src/avisos.rs`, `desktop/src-tauri/src/ajustes.rs`

**Diseño**

Una notificación cuando aparece un aviso nuevo o cuando la vida baja de un escalón:
10 %, 5 % y 1 %. Lo ya avisado se guarda en los ajustes (bits de aviso y último
escalón) para no repetirlo en cada arranque, porque un disco desgastado lo sigue
estando mañana. Si un bit desaparece y vuelve, se avisa de nuevo.

Texto de ejemplo: «El disco informa de un problema: queda poco espacio de reserva.
Haz una copia de seguridad.» Nunca dice «tu disco va a fallar».

**Tareas**

- [ ] Pruebas puras de `VigiaSalud`: primer aviso; mismo aviso tras reiniciar no
  repite; bit nuevo sí avisa; escalones de vida; bit que desaparece y vuelve
- [ ] Persistencia en `ajustes.rs` con valor por defecto para ajustes antiguos
- [ ] Revisar el texto de la notificación en un Mac real (con un `Salud` falso
  inyectado por una variable de entorno de depuración, solo en builds de debug)

**Hecho cuando**

- [ ] Cada condición nueva avisa una vez, y no vuelve a avisar en el siguiente
  arranque.

### D7: Historial en el menú y en la web

- [ ] **Issue:**
- **PR:**
- **Depende de:** P0.3

**Archivos:** `desktop/src-tauri/src/lib.rs`, `desktop/src-tauri/src/servidor.rs`,
`analyzer/historial.py (nuevo)`, `disk_analyzer_web.py`, `tests/test_historial.py (nuevo)`,
`web/src/pages/monitor.astro (nuevo)`, `web/src/components/MonitorCharts.tsx (nuevo)`,
`web/src/components/MonitorCharts.test.tsx (nuevo)`, `web/src/components/Sidebar.astro`,
`web/src/lib/api.ts`

**Diseño**

- **Menú.** Una gráfica de 24 h del espacio libre bajo «N GB libres de N GB», y
  «Ver historial…», que abre el analizador en `/monitor` con el prefijo `ir:` que ya
  existe.
- **Servidor.** `servidor.rs` pasa `--historial <ruta>` al arrancar
  `disk_analyzer_web.py`. Sin ese argumento (`make web`), el endpoint responde 404 con
  «El historial lo graba la app de la barra» y la página lo explica.
- **`analyzer/historial.py`.** Abre el fichero en solo lectura
  (`sqlite3.connect('file:…?mode=ro', uri=True)`) y expone
  `series(ruta, metrica, volumen, desde, hasta) -> list[dict]`, eligiendo cubos de
  60 s o de 600 s según el rango.
- **Endpoint.** `GET /api/monitor/series?metrica=libre&rango=24h|7d|30d&volumen=`,
  detrás del token como el resto. `metrica` se valida contra una lista cerrada.
- **Página.** `MonitorCharts.tsx` con Plotly (ya es dependencia): espacio libre con
  purgable apilado, swap y E/S. Los huecos se dibujan como huecos
  (`connectgaps: false`, valores `null`). Las limpiezas medidas se marcan sobre la
  línea del libre.

**Tareas**

- [ ] `tests/test_historial.py`: crea un SQLite con `historial.sql` (el mismo fichero
  que usa Rust), inserta cubos sintéticos y comprueba la selección de ancho, el rango
  y que los huecos no se rellenan
- [ ] Tests del endpoint: sin `--historial` → 404 con mensaje; métrica fuera de la
  lista → 422; sin token → 401
- [ ] Test de `MonitorCharts`: los `null` llegan a Plotly como `null`
- [ ] Endpoint, página y entrada «Monitor» en la barra lateral
- [ ] Gráfica de 24 h y «Ver historial…» en el menú
- [ ] Revisar en un Mac real con unas horas de historial y un reposo en medio

**Hecho cuando**

- [ ] Desde el menú se llega a una página con 24 h, 7 días y 30 días.
- [ ] Un reposo se ve como un hueco en el menú y en la web.

**Seguridad**

- El servidor abre el historial en solo lectura: un test intenta escribir con esa
  conexión y comprueba que falla.

### D8: «Al ritmo actual, se llena en…»

- [ ] **Issue:**
- **PR:**
- **Depende de:** D7

**Archivos:** `desktop/src-tauri/src/prediccion.rs (nuevo)`, `desktop/src-tauri/src/lib.rs`

**Diseño**

```rust
/// Days until the boot volume is full at the current trend, or None when there is no clear trend.
pub fn dias_hasta_lleno(serie: &[(i64 /*ts*/, f64 /*free bytes*/)], eventos: &[(i64, u64)], ahora: i64) -> Option<f64>;
```

1. Se toman las últimas 72 h en cubos de 600 s.
2. Se corta en la última subida brusca del libre: un evento `limpieza`, o un salto
   mayor que el máximo entre 1 GB y el 2 % del disco. Lo de antes no cuenta, porque
   después de una limpieza la tendencia vieja ya no sirve.
3. Hacen falta al menos 12 h de datos tras el corte.
4. Pendiente con Theil–Sen (mediana de las pendientes entre pares), que aguanta el
   ruido del swap y de las cachés.
5. Si la pendiente no es claramente negativa (pierde menos de 0,5 GB al día), no se
   dice nada.
6. Solo se muestra si sale ≤ 60 días: «Al ritmo de las últimas N h, se llena en
   ~N días». Con ≤ 7 días, la fila va en negrita.

**Tareas**

- [ ] Pruebas con series sintéticas: llana → None; ruido sin tendencia → None; caída
  lineal → días esperados ±10 %; caída con una limpieza en medio → solo cuenta lo de
  después; menos de 12 h → None; caída que sale a más de 60 días → None
- [ ] `prediccion.rs` y la fila bajo el libre, recalculada cada 10 min
- [ ] Revisar en un Mac real que no aparece con un disco estable

**Hecho cuando**

- [ ] Con un disco estable, la fila no aparece; con una caída sostenida, aparece con
  una cifra razonable.

### D9 = E4.2: Crecimiento brusco con culpable

- [ ] **Issue:**
- **PR:**
- **Depende de:** D4, D7

Cierra la rebanada B de la app (E4.2) con un enfoque distinto: en vez de vigilar
carpetas, vigila la caída del espacio libre y nombra quién estaba escribiendo. La
vigilancia por carpetas pasa a ser un refinamiento opcional.

**Archivos:** `desktop/src-tauri/src/crecimiento.rs (nuevo)`, `desktop/src-tauri/src/lib.rs`,
`docs/ROADMAP.md`

**Diseño**

- **Detector (puro).** Sobre los cubos de 60 s: si el libre cae más de X GB en Y min
  (5 GB y 10 min por defecto; configurable en B4), salta un episodio. Se rearma
  cuando el libre lleva 30 min sin caer más de 1 GB.
- **Atribución.** Mientras la regla está activa, cada 60 s se toma una
  `Instantanea` de D4 y se guardan las últimas 15. Al saltar el episodio, se compara
  la instantánea del inicio de la ventana con la actual y salen las tres apps que más
  escribieron.
- **Texto honrado.** Bytes escritos no es espacio ocupado: una app que reescribe el
  mismo archivo escribe mucho y no ocupa nada. Por eso el aviso dice «lo que más
  escribió», no «lo que lo llenó»: «El disco perdió N GB en N min. Lo que más
  escribió: Docker (N GB), Xcode (N GB).»

**Tareas**

- [ ] Pruebas puras del detector: caída rápida salta; caída lenta no; rearme; dos
  episodios separados avisan dos veces
- [ ] Pruebas de la atribución con instantáneas sintéticas (reutiliza las de D4)
- [ ] Integración y notificación
- [ ] Revisar en un Mac real creando un archivo grande con `mkfile`
- [ ] ROADMAP: E4.2 marcada como cubierta por D9

**Hecho cuando**

- [ ] Crear varios GB en pocos minutos avisa una vez y nombra la app que los
  escribió.

---

## 7. Fase 2 · Plataforma de la barra

### B4: Reglas de aviso

- [ ] **Issue:**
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
    pub volumen: Option<String>,        // None = boot volume
    pub umbral: f64,
    pub histeresis: f64,
    pub durante_s: u64,                 // condition must hold this long
    pub tipo: TipoAviso,                // Notificacion | Dialogo (critical only)
    pub activa: bool,
}
pub enum Metrica { LibreGbMenorQue, UsadoPctMayorQue, SwapGbMayorQue, PresionAlMenos,
                   SaludDisco, Crecimiento { minutos: u32 }, LlenoEnDiasMenorQue }
pub struct Evaluador { /* per-rule: since when the condition holds, armed or not */ }
impl Evaluador {
    pub fn al_arrancar(reglas: &[Regla], ultimas: &Ultimas) -> (Self, Vec<Aviso>);
    pub fn observar(&mut self, ultimas: &Ultimas, ahora: Instant) -> Vec<Aviso>;
}
```

- **Las reglas por defecto reproducen hoy exactamente:** libre < 20 GB y < 5 GB con
  2 GB de histéresis, en silencio al arrancar salvo el crítico. Las pruebas de
  `avisos.rs` se portan para que pasen por el evaluador sin cambiar sus
  expectativas. Esa es la garantía de no regresión.
- **Solo avisan.** No existe un campo de acción. `deny_unknown_fields` hace que un
  `reglas.json` con `"accion"` se rechace entero, con un mensaje en Ajustes, en vez
  de ignorarse.
- **Dónde se editan** (E8.b). La página `/settings` gana una sección «Avisos de la
  app de la barra». El servidor que lanza la app recibe `--config-bandeja <dir>` y
  expone `GET` y `PUT /api/bandeja/reglas`, que validan contra el mismo esquema
  (versión, campos cerrados) y escriben `reglas.json` de forma atómica (temporal más
  `rename`). La app comprueba el `mtime` del fichero en cada vuelta y lo recarga. Sin
  `--config-bandeja`, la sección no aparece.
- **Menú.** Ajustes › Avisos lista las reglas activas, con una casilla para
  activarlas o desactivarlas, y «Editar avisos…» abre `/settings#avisos`.

**Tareas**

- [ ] Portar las pruebas de `avisos.rs` al evaluador (deben pasar sin cambiar
  expectativas)
- [ ] Pruebas nuevas: duración mínima; histéresis por regla; regla por volumen; regla
  desactivada; `reglas.json` con `"accion"` → rechazado; versión futura → rechazado
  con mensaje; fichero corrupto → se usan las reglas por defecto y se avisa
- [ ] `reglas.rs`, y `avisos.rs` queda como textos y reglas por defecto
- [ ] Endpoints con sus tests (validación, escritura atómica, sin `--config-bandeja`
  → 404)
- [ ] `ReglasEditor.tsx` con su test
- [ ] Revisar en un Mac real: crear una regla «libre < N GB» por encima del libre
  actual y ver que avisa

**Hecho cuando**

- [ ] Sin tocar nada, los avisos son idénticos a los de hoy.
- [ ] Se puede crear, cambiar y desactivar una regla desde la web, y la app la aplica
  sin reiniciar.

**Seguridad**

- Un test fija que `Regla` no tiene ningún campo que nombre un comando, una ruta o
  una regla de limpieza.
- `PUT /api/bandeja/reglas` solo escribe `reglas.json` dentro del directorio
  recibido; un test de *path traversal* lo fija.

### B5: Atajo global

- [ ] **Issue:**
- **PR:**
- **Depende de:** P0.5

**Archivos:** `desktop/src-tauri/Cargo.toml`, `desktop/src-tauri/src/lib.rs`,
`desktop/src-tauri/src/ajustes.rs`, `desktop/src-tauri/capabilities/default.json`

**Diseño.** Ajustes › Atajo para abrir el menú: Ninguno (por defecto, para no pisar
atajos de otras apps), ⌥⌘D, ⌃⌥D o ⌃⌥⌘D. Son opciones fijas: grabar un atajo
arbitrario necesitaría una ventana. Al pulsarlo, `barra::abrir_menu`. Si el registro
falla porque otra app ya lo usa, la opción sale marcada «(en uso)».

**Tareas**

- [ ] Prueba: el ajuste se serializa y un valor desconocido vuelve a Ninguno
- [ ] Plugin, registro y cambio en caliente
- [ ] Revisar en un Mac real desde otra app a pantalla completa

**Hecho cuando**

- [ ] El atajo abre el menú desde cualquier app y se puede quitar.

### B6: Monitor de Actividad en su pestaña

- [ ] **Issue:**
- **PR:**

**Archivos:** `desktop/src-tauri/src/liberar.rs`, `desktop/src-tauri/src/lib.rs`

**Diseño.** Antes de abrir Monitor de Actividad, se escribe
`com.apple.ActivityMonitor` › `SelectedTab` con `CFPreferencesSetAppValue`. **Por
verificar** los índices (CPU, Memoria, Energía, Disco, Red) y si una instancia ya
abierta cambia de pestaña. Si no cambia, se acepta: se abre en la pestaña que tenga.

**Tareas**

- [ ] Prueba pura del mapa de sección a índice
- [ ] «Abrir Monitor de Actividad» en Actividad (Disco), en Memoria (Memoria) y en CPU
  (CPU)
- [ ] Revisar en un Mac real, con Monitor de Actividad cerrado y abierto

**Hecho cuando**

- [ ] Desde Actividad, Monitor de Actividad abre en la pestaña Disco.

### B7: Exportar, importar y restablecer ajustes

- [ ] **Issue:**
- **PR:**

**Archivos:** `desktop/src-tauri/src/ajustes.rs`, `desktop/src-tauri/src/lib.rs`

**Diseño.** Un JSON `{"version": 1, "ajustes": {…}, "reglas": […]}`. Exportar e
importar usan los diálogos de guardar y abrir de `tauri-plugin-dialog`. Restablecer
pide confirmación. Al importar, las claves desconocidas se ignoran y se nombran, las
ausentes toman su valor por defecto y una versión futura se rechaza con un mensaje.

**Tareas**

- [ ] Pruebas: ida y vuelta; claves desconocidas; claves ausentes; versión futura;
  fichero corrupto
- [ ] Las tres acciones en Ajustes
- [ ] Revisar en un Mac real

**Hecho cuando**

- [ ] Exportar en un Mac e importar en otro deja la app igual.

### B10: VoiceOver

- [ ] **Issue:**
- **PR:**
- **Depende de:** P0.5

**Archivos:** `desktop/src-tauri/src/barra.rs`, `desktop/src-tauri/src/menu_nativo.rs`,
`desktop/src-tauri/src/lib.rs`

**Diseño.** El botón de la barra lleva `setAccessibilityLabel` con el estado
(«Disk Use Analyzer: N GB libres, aviso») y se actualiza cuando cambia el texto o
el estado. Las vistas propias de `menu_nativo.rs` (`NSTextField`, gráficas) llevan
la etiqueta de su fila; las gráficas, un resumen («Actividad de los últimos 2
minutos: máximo N MB/s de escritura»).

**Tareas**

- [ ] Prueba pura del texto accesible para cada estado
- [ ] Etiquetas en el botón, las filas y las gráficas
- [ ] Revisar en un Mac real con VoiceOver: el icono se anuncia y el menú se recorre
  sin filas mudas

**Hecho cuando**

- [ ] Con VoiceOver se sabe cuánto queda libre sin ver la pantalla.

### B1: Intervalo y pausa

- [ ] **Issue:**
- **PR:**
- **Depende de:** P0.2

**Archivos:** `desktop/src-tauri/src/muestreo.rs`, `desktop/src-tauri/src/ajustes.rs`, `desktop/src-tauri/src/lib.rs`

**Diseño.** Ajustes › Actualizar cada: 2, 5 (por defecto), 10 o 30 s. Afecta a los
lectores de disco y swap. Los demás tienen su propio intervalo (D3 se adapta, D5 va
cada 30 min). «Pausar mediciones» congela el planificador; el anillo se dibuja
atenuado y el texto dice «en pausa».

**Tareas**

- [ ] Pruebas: el intervalo se aplica a los lectores afectados y a ningún otro; la
  pausa no pierde el estado de los avisos
- [ ] Ajustes y anillo atenuado
- [ ] Revisar en un Mac real

**Hecho cuando**

- [ ] Con 30 s, la app despierta seis veces menos que con 5 s.

### B2: Etiqueta con plantilla

- [ ] **Issue:**
- **PR:**
- **Depende de:** D3, P0.5

**Archivos:** `desktop/src-tauri/src/plantilla.rs (nuevo)`, `desktop/src-tauri/src/ajustes.rs`,
`desktop/src-tauri/src/barra.rs`, `desktop/src-tauri/src/lib.rs`

**Diseño**

- Variables: `$libre`, `$usado`, `$usado%`, `$libre%`, `$purgable`, `$lectura`,
  `$escritura`, `$swap`, `$memoria%` (S1), `$cpu%` (S2). Una variable desconocida se
  deja tal cual, para que se vea el error. `\n` parte en dos líneas.
- Las tres opciones de hoy pasan a ser plantillas predefinidas: «GB libres» =
  `$libre`, «Porcentaje usado» = `$usado%`, «Ambos» = `$libre · $usado%`. Los ajustes
  guardados con el enum antiguo se migran.
- «Personalizado…» abre un `NSAlert` con un campo de texto (un helper en `barra.rs`,
  reutilizado por B8) y una línea de ayuda con las variables.
- Doble línea: `attributedTitle` del botón con fuente monoespaciada pequeña y
  párrafo de dos líneas. **Por verificar** la altura en la barra con y sin *notch*.

**Tareas**

- [ ] Pruebas puras de `render`: cada variable; desconocida intacta; `$usado` frente
  a `$usado%` (la variable más larga gana); dos líneas; plantilla vacía → solo el
  anillo
- [ ] Migración de ajustes antiguos
- [ ] `NSAlert` con campo de texto
- [ ] Revisar en un Mac real en una y dos líneas

**Hecho cuando**

- [ ] `$libre\n↓$lectura ↑$escritura` se ve en dos líneas legibles.

### B3: Segundo ítem de actividad

- [ ] **Issue:**
- **PR:**
- **Depende de:** D3

**Archivos:** `desktop/src-tauri/src/lib.rs`, `desktop/src-tauri/src/ajustes.rs`

**Diseño.** Un segundo `TrayIcon` (`id = "actividad"`), apagado por defecto: flechas
↓↑ con las tasas de D3 en texto pequeño, con un menú propio igual al submenú
Actividad. Se activa en Ajustes › «Mostrar actividad en la barra».

**Tareas**

- [ ] Prueba: el ajuste enciende y apaga el ítem sin reiniciar
- [ ] Segundo ítem y su menú
- [ ] Revisar en un Mac real: los dos ítems conviven y el orden se mantiene

**Hecho cuando**

- [ ] Se puede vigilar la actividad sin abrir el menú.

### B8: Colores

- [ ] **Issue:**
- **PR:**

**Archivos:** `desktop/src-tauri/src/ajustes.rs`, `desktop/src-tauri/src/anillo.rs`

**Diseño.** Ajustes › Colores › «Personalizados…»: un hex por categoría, con el
`NSAlert` de B2 y un campo por categoría. «Tono según estado» tiñe el hueco libre
del anillo (blanco → ámbar → rojo con `Estado`), además de los colores por
categoría.

**Tareas**

- [ ] Pruebas: parseo de hex (`#RGB`, `#RRGGBB`, sin `#`, inválido → se rechaza con
  mensaje); `trozos` con tono por estado
- [ ] Ajustes y diálogo
- [ ] Revisar en un Mac real en claro y oscuro

**Hecho cuando**

- [ ] Los colores elegidos sobreviven a reiniciar y se ven en el anillo y en los
  puntos del menú.

### B9: Primera ejecución

- [ ] **Issue:**
- **PR:**

**Archivos:** `desktop/src-tauri/src/lib.rs`, `desktop/src-tauri/src/ajustes.rs`,
`desktop/src-tauri/src/primera_vez.rs (nuevo)`

**Diseño.** La primera vez (con un marcador, como `arranque-configurado`), una
secuencia de `NSAlert`:

1. Qué hace la app, en dos frases.
2. El Acceso total al disco: por qué hace falta, con un botón que abre
   `x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles`. Ya
   sabemos sondearlo (`hay_acceso_total_al_disco`).
3. Las notificaciones (`notificar::pedir_permiso`).
4. «Buscar actualizaciones automáticamente» (R2), sí o no.
5. Un preset de secciones visibles: «Solo disco», «Disco y memoria» o
   «Desarrollador» (más Proyectos, Worktrees, Ambientes y Docker).

Para que el preset signifique algo, aparece el ajuste **Ajustes › Secciones**, con
casillas para Memoria, Actividad, Salud, Desarrollo y CPU. Disco siempre está.

**Tareas**

- [ ] Pruebas: cada preset → secciones; el marcador evita repetir; cancelar a mitad
  deja valores por defecto razonables
- [ ] Ajustes › Secciones, y el menú oculta lo que esté apagado
- [ ] Secuencia de diálogos
- [ ] Revisar en un Mac real con un usuario nuevo

**Hecho cuando**

- [ ] Un usuario nuevo acaba con permisos y secciones elegidos sin leer el README.

### B11: Inglés

- [ ] **Issue:**
- **PR:** (tres: B11a, B11b, B11c)
- **Depende de:** E8.e

**Diseño**

- **B11a, app de barra.** `textos.rs` con dos tablas estáticas (`es`, `en`) y
  `t(Clave) -> &'static str`. `Clave` es un enum, así que una clave que falta no
  compila. El idioma se elige al arrancar con `NSLocale.preferredLanguages`: el
  primero que empiece por `es` da español; si no, inglés.
- **B11b, web.** `web/src/lib/i18n.ts` con un diccionario por idioma, `t()` y la
  detección por `navigator.language`. Un test falla si una clave existe en un idioma
  y no en el otro.
- **B11c, motor.** Los títulos y descripciones de las reglas llegan al menú desde el
  motor, así que el motor gana `--idioma en|es`, que la app pasa al lanzarlo. Los
  textos de reglas se mueven a un diccionario en `analyzer/textos.py`. El CLI
  respeta `LANG`.
- El español sigue siendo la referencia: un texto nuevo se escribe primero en español.
  Se actualiza `CLAUDE.md` («User-facing messages are in Spanish») en B11a.

**Tareas** (por PR)

- [ ] Test de paridad de claves
- [ ] Mover los textos a las tablas
- [ ] Selección de idioma y prueba con el sistema en inglés
- [ ] Revisar en un Mac real en inglés que nada sale cortado ni mezclado

**Hecho cuando**

- [ ] Con el Mac en inglés, la app, la web y el CLI salen enteros en inglés.

---

## 8. Fase 3 · Distribución y Fase 4 recomendada

### R1 = E5.1: Certificado autofirmado

- [ ] **Issue:**
- **PR:**

Paso manual tuyo, documentado en el [runbook](../../runbooks/app-bandeja.md). El PR
solo cambia la configuración de firma para usar la identidad del llavero y anota en
el runbook la prueba: actualizar y comprobar que el Acceso total al disco sigue
concedido.

**Hecho cuando**

- [ ] Instalar una versión nueva encima no pierde el permiso de disco.

### R2: Autoactualización

- [ ] **Issue:**
- **PR:**
- **Depende de:** R1

**Archivos:** `desktop/src-tauri/Cargo.toml`, `desktop/src-tauri/tauri.conf.json`,
`desktop/src-tauri/src/actualizar.rs (nuevo)`, `desktop/src-tauri/src/lib.rs`,
`docs/runbooks/app-bandeja.md`

**Diseño**

- `tauri-plugin-updater` con un endpoint
  `https://github.com/ArtemioPadilla/Disk-Use-Analyzer/releases/latest/download/latest.json`.
- Las actualizaciones se firman con una clave de Tauri (`tauri signer generate`), no
  con Apple. La clave privada no entra en el repo; la pública va en
  `tauri.conf.json`. `bundle.createUpdaterArtifacts: true` genera el `.tar.gz` y su
  `.sig`.
- **Comprobar:** al arrancar (con 60 s de retraso) y cada 24 h, solo si está activado
  (B9 lo pregunta; Ajustes › «Buscar actualizaciones automáticamente»). Además,
  «Buscar actualizaciones ahora».
- **Si hay versión nueva:** una fila «Actualización disponible: vX.Y ›» con «Ver
  novedades» (abre la release) e «Instalar y reiniciar…» (confirmación nativa; antes
  se cancela un análisis o una limpieza en curso). Nunca se instala sola.
- **Runbook de release:** firmar con R1, generar los artefactos del actualizador,
  subir `latest.json`. El tamaño del motor (unos 77 MB) va en cada actualización:
  queda anotado.

**Tareas**

- [ ] Prueba pura: comparar versiones (`0.4.0` < `0.4.1` < `0.10.0`; ignorar
  prerreleases)
- [ ] Plugin, comprobación periódica y fila del menú
- [ ] Runbook de release actualizado
- [ ] Probar en un Mac real de una versión a la siguiente: se actualiza y conserva el
  Acceso total al disco

**Hecho cuando**

- [ ] Publicar una release hace que una app instalada la ofrezca en ≤ 24 h, y
  aceptarla la instala sin perder permisos.

**Seguridad**

- Una actualización con firma inválida se rechaza (lo hace el plugin); se prueba con
  un `.sig` alterado.
- La única llamada a red nueva es a `github.com`, y se puede desactivar.

### R3 = E5.3: Intel

- [ ] **Issue:**
- **PR:**

**Diseño.** Dos `.zip`, uno por arquitectura, en vez de un binario universal. El motor
Python no se puede unir con `lipo` sin rehacer cada extensión nativa, y llevar dos
motores en un universal duplica el tamaño. `preparar-motor.sh` gana
`--arch arm64|x86_64` (python-build-standalone publica las dos). La build Intel se
hace con `--target x86_64-apple-darwin` y se prueba con Rosetta
(`arch -x86_64 open …`), o en un runner Intel si GitHub aún lo ofrece.

**Tareas**

- [ ] `preparar-motor.sh --arch` y prueba de que el motor x86_64 arranca bajo Rosetta
- [ ] Build x86_64 y artefacto en la release
- [ ] Revisar en un Mac Intel (o con Rosetta) el menú, un análisis y «Liberar lo
  seguro»

**Hecho cuando**

- [ ] El `.zip` de Intel abre y analiza en un Mac Intel.

### R4: Homebrew

- [ ] **Issue:**
- **PR:**
- **Depende de:** R3

**Diseño.** Un tap propio (`ArtemioPadilla/homebrew-tap`, repositorio nuevo: lo creas
tú) con `Casks/disk-use-analyzer.rb`: `url` por arquitectura con `on_arm` y
`on_intel`, `sha256`, y un `caveats` que explica el clic derecho → Abrir mientras no
haya notarización (R5). No se quita la cuarentena automáticamente. El cask del
repositorio oficial queda para después de R5, porque exige pasar Gatekeeper.

**Hecho cuando**

- [ ] `brew install --cask artemiopadilla/tap/disk-use-analyzer` instala la versión
  publicada.

### S1: Memoria completa

- [ ] **Issue:**
- **PR:**
- **Depende de:** D4 (`procesos.rs`), P0.4

**Archivos:** `desktop/src-tauri/src/memoria.rs`, `desktop/src-tauri/src/lib.rs`

**Diseño**

- `host_statistics64(mach_host_self(), HOST_VM_INFO64, …)` →
  `vm_statistics64`; tamaño de página de `hw.pagesize`; total de `hw.memsize`.
- Con las mismas definiciones que Monitor de Actividad:
  - App = `internal_page_count − purgeable_count`
  - Wired = `wire_count`
  - Comprimida = `compressor_page_count`
  - Archivos en caché = `external_page_count + purgeable_count`
  - Usada = App + Wired + Comprimida
- Presión: `sysctl kern.memorystatus_vm_pressure_level` → 1 normal, 2 aviso,
  4 crítica.
- Apps que más usan: `ri_phys_footprint` de `proc_pid_rusage` (la columna «Memoria»
  de Monitor de Actividad), agrupado por app con `procesos.rs`. No lanza `top`.
- **Menú.** La sección Memoria pasa a tener una fila `Memoria   N de N GB ›` con un
  punto de color de presión y una gráfica de uso. El submenú tiene App, Wired,
  Comprimida, Caché y Swap, las 5 apps que más usan (con «Cerrar…», el mismo flujo
  que el swap) y «Abrir Monitor de Actividad». La fila de Swap con su culpable no
  cambia.
- Historial: métricas `memoria` y `presion`. Reglas: «presión ≥ aviso durante 5 min»
  (desactivada por defecto).

**Tareas**

- [ ] Pruebas puras: desglose desde un `vm_statistics64` sintético; mapa de presión
  (valores desconocidos → None); agrupación y corte
- [ ] Lector cada 5 s; apps solo con el submenú abierto
- [ ] Menú, historial y métrica para B4
- [ ] Revisar en un Mac real: las cifras cuadran con Monitor de Actividad (±5 %)

**Hecho cuando**

- [ ] El desglose de memoria coincide con Monitor de Actividad y el swap sigue
  nombrando a su culpable.

### S2: CPU mínima

- [ ] **Issue:**
- **PR:**
- **Depende de:** S1

**Archivos:** `desktop/src-tauri/src/cpu.rs (nuevo)`, `desktop/src-tauri/src/lib.rs`

**Diseño.** Carga total con `sysinfo` (ya es dependencia; dos lecturas separadas al
menos por `MINIMUM_CPU_UPDATE_INTERVAL`) y carga media con `libc::getloadavg`.
Fila `CPU   N % ›` con su gráfica. El submenú tiene las 5 apps que más consumen
(refresco de procesos de `sysinfo` solo con el submenú abierto, cada 2 s), la carga
media de 1, 5 y 15 min y «Abrir Monitor de Actividad». Sin núcleos ni frecuencias.
Apagada por defecto salvo en el preset «Desarrollador» (B9).

**Tareas**

- [ ] Pruebas puras: agrupación por app de los consumos por proceso; formato
- [ ] Lector y menú
- [ ] Revisar en un Mac real durante un análisis

**Hecho cuando**

- [ ] Durante un análisis se ve la CPU que consume y qué app es.

---

## 9. Diseño sin tareas: S3–S7 y B12

Para desarrollar solo si E8.a se decide por el monitor completo.

| | Qué | Cómo | Bloqueos |
|---|---|---|---|
| S3 | Red: subida, bajada, IP local | `getifaddrs` y `sysctl NET_RT_IFLIST2` con contadores de 64 bits; autodetectar la interfaz primaria con `SCDynamicStore`. IP pública solo si E8.c lo permite. SSID con CoreWLAN, que pide Ubicación: apagado por defecto | E8.c |
| S4 | Batería | `IOPSCopyPowerSourcesInfo` (está en `objc2-io-kit`, feature `ps`) y el diccionario `AppleSmartBattery` del IORegistry: ciclos, capacidad de diseño y máxima, temperatura | — |
| S5 | Temperaturas | Apple Silicon: `IOHIDEventSystemClient` (API privada; firmas declaradas a mano). Intel: SMC (`AppleSMC`). La del SSD ya la da D5 | API privada |
| S6 | GPU, ANE, FPS | `IOAccelerator` › `PerformanceStatistics` › `Device Utilization %`. ANE y FPS con IOReport (privada) | API privada |
| S7 | Batería de Bluetooth | IOBluetooth más `system_profiler SPBluetoothDataType` (lento, en caché); pide permiso de Bluetooth | Permiso TCC |
| B12 | Widget de escritorio | Extensión WidgetKit en Swift (`desktop/widget/`). La app escribe `widget.json` en un App Group, y el `.appex` se copia en `Contents/PlugIns` con un paso de build propio | **R5**: los App Groups exigen firma con Developer ID |

## 10. Al cerrar la épica

- [ ] El mapa comparativo (§2 de [paridad](2026-12-10-paridad-stats-istat.md))
  actualizado con lo hecho.
- [ ] ROADMAP: E8 marcada, y E4.2 y E5.1/E5.3 cerradas por D9, R1 y R3.
- [ ] `CLAUDE.md`: los módulos nuevos de `desktop/src-tauri/src/` en la lista de la
  sección «Menu-bar app», y el cuarto camino de borrado (P0.1).
- [ ] Medido en un Mac real y anotado **sin cifras** en el PR final: la CPU en reposo
  de la app no empeora de forma apreciable frente a `7a566b0`.
- [ ] Una revisión adversarial final, como en E7: qué se probó con datos reales y qué
  no.
