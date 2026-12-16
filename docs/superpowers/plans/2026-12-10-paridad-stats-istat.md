# E8 · Paridad con Stats e iStat Menus: mapa comparativo y plan

Fecha: 10 de diciembre de 2026 · Base: `main` en `7a566b0`.

Este documento compara la solución actual (app de barra, web, CLI y motor) con
[Stats](https://github.com/exelban/stats) (exelban, MIT, gratis) e
[iStat Menus 7.5](https://bjango.com/mac/istatmenus/) (Bjango, de pago). Después
propone un plan para cubrir lo que ellos tienen y nosotros no. El detalle de
implementación (tareas, archivos, interfaces y pruebas) está en el
[plan detallado](2026-12-10-e8-plan-detallado.md).

**Actualización del mismo día: E4.3a decidida.** Tras ver los paneles de Stats, la
rebanada C será un **panel con webview anclado al icono**: clic izquierdo abre el
panel y clic derecho, el menú de hoy. Las gráficas van en el panel, no en el menú, y
la antigua P0.4 (gráficas pequeñas en el menú) se sustituye por las historias PN.1–PN.5.
Las tablas de abajo ya lo reflejan; el detalle está en el plan.

**Actualización del 15 de diciembre de 2026: implementado en la rama de E8.** Las
tablas siguen describiendo `7a566b0`. Con las historias del plan ya en código, la
columna «Nosotros» pasa a ✅ en: varios volúmenes, elegir el de la barra, ocultarlos,
expulsar y abrir en Finder; velocidad de lectura y escritura, su gráfica en la barra
(segundo ítem, B3), historial de actividad y totales desde el arranque; procesos con
más E/S; SMART NVMe con su temperatura y su aviso; avisos configurables (umbral,
duración, histéresis) y el de crecimiento brusco con la app que más escribió;
historial persistente de 30 días y predicción de cuándo se llena; memoria, swap y CPU
con sus apps; etiqueta con plantilla y dos líneas, paletas, atajo, intervalo,
VoiceOver, bienvenida, inglés, autoactualización, build Intel y cask de Homebrew.
Todo está probado sin un Mac (comprobación de tipos para macOS, pruebas puras,
capturas sobre datos sintéticos); falta la revisión en un Mac real que pide cada
historia, y los pasos manuales de distribución del runbook.

**Actualización del 16 de diciembre de 2026: monitor completo (E8.a).** También pasan a
✅ red (tasas por interfaz, IP local, router, latencia, apps que más usan la red; IP
pública y SSID como opción apagada), batería (carga, tiempo, salud, ciclos,
adaptador), temperaturas y ventiladores, GPU y, en Apple Silicon, vatios de GPU y
Neural Engine, y baterías de dispositivos Bluetooth. Siguen fuera: FPS (no hay API
estable), apps por consumo de energía (no es público) y el widget de escritorio (B12,
espera a la cuenta de desarrollador).

**Fuentes.** De Stats se leyó el código fuente en `master` (`8f748c2`, 2026-12-10):
módulos, lectores, widgets y notificaciones. Las novedades del último año se
reconstruyeron a partir de las etiquetas y los commits, porque las notas de
versión no se pudieron leer. De iStat Menus se leyeron la página del producto, el
historial de versiones, la ayuda de la v7 y la ficha de la Mac App Store, más
reseñas. Lo marcado **(sin confirmar)** no está verificado para la versión actual.

Leyenda de las tablas: ✅ lo tiene · 🔶 en parte · ❌ no lo tiene.

---

## 1. La conclusión en un párrafo

Stats e iStat Menus son **monitores del sistema**: miden *cuánto* (CPU, RAM, red,
batería, sensores, y del disco solo el volumen: libre, usado, lectura/escritura,
SMART). Ninguno mira **dentro** del disco: no dicen qué ocupa el espacio, no
clasifican y no limpian nada. Nosotros somos lo contrario: profundidad en el
almacenamiento (qué ocupa, por qué, qué se puede borrar sin perder nada y cuánto se
liberó de verdad) y casi nada del resto del sistema. La brecha se divide en tres
partes:

1. **Lo del disco que ellos tienen y nosotros no.** Varios volúmenes, actividad de
   lectura/escritura, procesos que más escriben, salud SMART e historial. Es
   barato, refuerza el producto y lo recomiendo entero.
2. **La plataforma de la barra.** Un panel con gráficas anclado al icono, etiqueta configurable,
   reglas de aviso, atajos, idiomas, autoactualización y firma. Hace falta para
   cualquier cosa que se añada después.
3. **El monitor general.** CPU, GPU, red, batería, sensores, ventiladores, reloj,
   clima y remoto. Copiarlo nos convierte en un tercer iStat sin ventaja. Recomiendo
   solo memoria completa y una CPU mínima. El resto queda documentado abajo, con su
   coste, por si decides hacerlo igualmente.

---

## 2. Mapa comparativo

### 2.1 Disco: el volumen (lo que miden ellos)

| Función | Nosotros | Stats | iStat Menus | Notas |
|---|---|---|---|---|
| Libre / usado / total del arranque | ✅ `statvfs`, cada 5 s | ✅ `statfs`, 10 s (configurable) | ✅ | |
| Espacio purgable | ✅ **aparte, nunca como libre** | 🔶 lo suma al libre | 🔶 oculto por defecto (como Finder); opcional | Nuestro criterio es el más estricto: los avisos salen antes |
| Varios volúmenes (externos, red, imágenes) | ❌ solo `/` en la barra; la web lista solo `/` en Unix | ✅ DiskArbitration; externos opcionales | ✅ | |
| Elegir qué volumen va en la barra | ❌ | ✅ | ✅ | |
| Ocultar volúmenes concretos | ❌ | ✅ por volumen | ✅ y «Reset Disk Filtering» | |
| Expulsar un volumen | ❌ | ✅ en la vista previa | ✅ desde la v2 (sin confirmar en la v7) | |
| Abrir un volumen en Finder | ❌ | ✅ clic en el nombre | 🔶 (sin confirmar) | |
| Velocidad de lectura/escritura | ❌ | ✅ IOKit `IOBlockStorageDriver`, 1 s | ✅ | |
| Gráfica de actividad en la barra | ❌ | ✅ widget de red/velocidad | ✅ | |
| Historial de actividad en el desplegable | ❌ | ✅ de 1 a 10 min en vivo y 24 h persistentes | ✅ de 10 min a 28 días | |
| Totales leídos/escritos desde el arranque | ❌ | ✅ | 🔶 (sin confirmar) | |
| Procesos con más E/S de disco | ❌ | ✅ `proc_pid_rusage`, top N | ✅ por app; los congelados en rojo | |
| SMART NVMe: vida, TBW, horas, avisos críticos | ❌ | ✅ completo | ✅ solo la versión directa | |
| SMART SATA | ❌ | 🔶 apagado por defecto | ✅ (sin confirmar) | |
| Temperatura del disco | ❌ | ✅ vía SMART | ✅ en Sensores | |
| Información del volumen: FS, cifrado, conexión, modelo | ❌ | ✅ | 🔶 | |
| Aviso de poco espacio | ✅ fijo a 20 y 5 GB libres, con histéresis | 🔶 solo % usado, una regla | ✅ regla configurable | El nuestro es mejor por defecto; el suyo, configurable |
| Aviso configurable: umbral + duración | ❌ | 🔶 2 lecturas seguidas | ✅ umbral + duración | |
| Aviso de salud SMART | ❌ | ❌ | 🔶 (sin confirmar) | Ninguno lo hace bien: oportunidad |
| Aviso de crecimiento brusco | ⬜ planeado (E4.2) | ❌ | ❌ | Lo nuestro, sin hacer |
| Historial persistente de espacio libre | 🔶 solo por escaneo (web, últimos 10) | 🔶 24 h | ✅ hasta 28 días | |
| Predicción de cuándo se llena | ❌ | ❌ | ❌ | Nadie lo tiene |

### 2.2 Disco: el contenido (lo que solo tenemos nosotros)

| Función | Nosotros | Stats | iStat |
|---|---|---|---|
| Escaneo de qué ocupa el espacio (bloques reales, sin dobles cuentas APFS) | ✅ | ❌ | ❌ |
| Reparto en vivo por categorías en el icono (Docker, cachés, tus archivos, sistema) | ✅ anillo, sin avisos de TCC | ❌ | ❌ |
| Desglose de «Sistema y otros», incluido lo que no se pudo medir | ✅ | ❌ | ❌ |
| Limpieza por categoría desde el menú | ✅ | ❌ | ❌ |
| «Liberar lo seguro» con confirmación nativa | ✅ | ❌ | ❌ |
| Verja de borrado (`puede_borrarse`), artefactos con evidencia | ✅ | — | — |
| Consecuencia por regla: vuelve sola, hay que descargarla, se pierde | ✅ | — | — |
| Ahorro **medido** con el espacio libre de antes y después | ✅ | — | — |
| Docker: caché de build, imágenes y volúmenes por nombre | ✅ | ❌ | ❌ |
| Proyectos inactivos y sus artefactos (`node_modules`, `.venv`, `target`, `.next`) | ✅ | ❌ | ❌ |
| Worktrees de git (solo `git worktree remove`, tras comprobar el merge) | ✅ | ❌ | ❌ |
| Ambientes: conda, Python, Node | ✅ | ❌ | ❌ |
| Apps pesadas y lo que dejan en `~/Library` | ✅ | ❌ | ❌ |
| Swap con **la app que lo retiene** y el botón para cerrarla | ✅ | 🔶 swap sin culpable | 🔶 swap sin culpable |
| Análisis de disco completo, carpeta personal o carpeta elegida | ✅ | ❌ | ❌ |
| Interfaz web: navegador de archivos, terminal, historial, resumen, proyectos | ✅ | ❌ | ❌ |
| Informe HTML autónomo (Sankey por categoría) y exportación JSON/CSV | ✅ | ❌ | ❌ |
| Duplicados, archivos gigantes, descargas antiguas | ✅ | ❌ | ❌ |
| Recomendaciones según el perfil (desarrollador, gamer…) | ✅ | ❌ | ❌ |
| CLI completa con `make` | ✅ | ❌ (solo argumentos de arranque) | ❌ |
| Acceso desde la LAN con token | ✅ | 🔶 en la nube, de pago (System Stats) | 🔶 apps aparte (iStat View/Server) |
| Sondeo de Acceso total al disco para saber qué falta | ✅ | ❌ | ❌ |
| CLI en Windows | 🔶 | ❌ | ❌ |

### 2.3 Plataforma de la barra de menús

| Función | Nosotros | Stats | iStat Menus |
|---|---|---|---|
| Ítems en la barra | 1 (anillo + texto) | 1 por módulo, o combinado | 1 por módulo, o combinado |
| Modo combinado (un ítem para todo) | — (solo hay uno) | ✅ con orden, separador y popup único | ✅ con contenido de barra y de menú independientes |
| Tipos de widget | anillo por categorías + texto (GB/%/ambos) | 15: mini, línea, barras, tarta, velocidad, batería, pila, memoria, tacómetro, punto, texto con `$variables`, icono… | gráficas, barras, números, iconos, doble línea |
| Plantilla de texto con variables | ❌ | ✅ | 🔶 (reloj con tokens) |
| Paletas de color | ✅ 4, una accesible (Okabe-Ito) | ✅ ~25 colores con nombre, «según uso», hex propio | ✅ temas para barra y menú, claro/oscuro |
| Gráficas dentro del desplegable | ❌ (solo filas de texto, una barra de progreso) | ✅ en todos los módulos | ✅ en todos los módulos |
| Vista grande o ventana de detalle | 🔶 la web hace de ventana | ✅ «Preview» por módulo | 🔶 submenús |
| Historial persistente | ❌ en la barra | ✅ LevelDB, 24 h por minuto | ✅ base local, de 10 min a 28 días |
| Intervalo de actualización configurable | ❌ fijo a 5 s | ✅ de 1 a 60 s por módulo | ✅ global |
| Pausar el muestreo | ❌ | ✅ | 🔶 |
| Reglas de aviso | 🔶 2 umbrales fijos de disco + swap | 🔶 umbral por métrica, 2 lecturas seguidas | ✅ motor de reglas: métrica + umbral + duración, banner o alerta persistente, acciones (ventiladores) |
| Atajo global para abrir un menú | ❌ (solo aceleradores dentro del menú: ⌘R, ⌘O, ⌘Q) | ✅ por módulo | ✅ como regla |
| Botón «Monitor de Actividad» | 🔶 en el submenú de Swap | ✅ en todos, abre la pestaña correcta | ✅ en CPU y Memoria |
| Lanzador de apps en el menú | ❌ | ❌ | ✅ |
| Asistente de primera ejecución | 🔶 activa el arranque al iniciar sesión | ✅ con presets | 🔶 |
| Exportar, importar y restablecer ajustes | ❌ | ✅ | ✅ |
| Arranque al iniciar sesión | ✅ activo la primera vez | ✅ | ✅ |
| Icono en el Dock opcional | — (app de barra) | ✅ | 🔶 |
| Widgets de escritorio (WidgetKit) | ❌ | ✅ `systemSmall`, apagados por defecto | ❌ (se quitaron en la v7) |
| Idiomas | 1 (español) | 41 | 42 |
| Accesibilidad (VoiceOver) | 🔶 menús nativos; el icono no tiene etiqueta | 🔶 mínima | (sin confirmar) |
| Autoactualización | ❌ | ✅ propia: diaria, semanal, silenciosa | ✅ |
| Firma y notarización | ❌ firma ad hoc | ✅ Developer ID + notarización | ✅ |
| Arquitecturas | arm64 | universal | universal |
| Homebrew | ❌ | ✅ `brew install stats` | ✅ cask (sin confirmar) |
| Requisito de macOS | (sin fijar) | 12+ | 13.5+ (App Store: 14+) |
| Telemetría | ninguna | ninguna | ninguna |
| Llamadas a red | ninguna (todo local) | actualizaciones, IP pública, nube opcional | actualizaciones, clima, IP pública, ping |
| Precio y licencia | MIT, gratis | MIT, gratis (nube de pago) | 11,99 $ una vez; clima aparte |

### 2.4 Monitor general del sistema

| Módulo | Nosotros | Stats | iStat Menus |
|---|---|---|---|
| **Memoria**: app/wired/comprimida/libre | ❌ | ✅ | ✅ |
| Presión de memoria | ❌ | ✅ con punto de color | ✅ |
| Swap | ✅ con la app culpable | ✅ | ✅ |
| Procesos por memoria, agrupados por app | 🔶 solo los 3 de swap | ✅ | ✅ «Combine Processes» |
| Avisos de memoria | 🔶 solo el swap | ✅ uso, libre, presión, swap | ✅ reglas |
| **CPU**: total, por núcleo, E/P/super | ❌ | ✅ | ✅ |
| Frecuencia, carga media, tiempo encendido | ❌ | ✅ IOReport | ✅ |
| Procesos por CPU | ❌ | ✅ | ✅ |
| **GPU**: uso y memoria | ❌ | ✅ | ✅ |
| Neural Engine y FPS | ❌ | ✅ ANE + FPS | 🔶 FPS; ANE (sin confirmar) |
| **Red**: subida/bajada, por interfaz | ❌ | ✅ | ✅ |
| Red por app | ❌ | ✅ con `nettop` | ✅ |
| IP local y pública, Wi-Fi (SSID, canal, RSSI) | ❌ | ✅ | ✅ |
| Ping, latencia, avisos de conexión | ❌ | ✅ | ✅ |
| **Batería**: nivel, salud, ciclos, adaptador | ❌ | ✅ | ✅ y modo de energía |
| Batería de dispositivos Bluetooth | ❌ | ✅ | ✅ AirPods y teclado/ratón |
| **Sensores**: temperaturas, voltajes, potencia | ❌ | ✅ SMC + HID | ✅ |
| Control de ventiladores | ❌ | 🔶 «legacy, sin mantener» | ✅ curvas y reglas (solo versión directa) |
| Reloj, zonas horarias, calendario | ❌ | ✅ | ✅ con eventos, sol y luna |
| Clima | ❌ | ❌ | ✅ de pago aparte |
| Astronomía | ❌ | ❌ | ✅ (7.5) |
| Monitorización remota de varios Mac | 🔶 web por LAN | ✅ nube System Stats, control remoto | 🔶 iStat View/Server |
| Pruebas de estrés | ❌ | ✅ | ❌ |
| Panel de información del Mac (modelo, serie, macOS) | ❌ | ✅ | 🔶 |

---

## 3. Antes de empezar: dos hallazgos

**El gestor de agentes borra sin pasar por la verja.** `agents_manager.py` define
`cache_cleaner` con `rm -rf ~/Library/Caches/*` y `rm -rf /tmp/*`, y
`log_rotator` con un `find … -delete`. Los ejecuta con `subprocess.run(…,
shell=True)` cuando se llama a `POST /api/agents/{id}/run?confirm=true`. Es un
cuarto camino de borrado que `CLAUDE.md` no lista y que no consulta
`puede_borrarse`. El planificador sigue en simulación, así que hoy solo se ejecuta
a mano. Pero el motor de reglas de este plan (B4) automatiza acciones, así que este
camino tiene que pasar por el motor (`limpiezas_rapidas`) **antes** que nada.
Es la tarea P0.1.

**Las gráficas van en un panel, no en el menú** (E4.3a, decidida el 10 de
diciembre). Antes este apartado proponía dibujar *sparklines* dentro del `NSMenu`.
Tras ver los paneles de Stats se eligió otra cosa: una ventana de Tauri anclada al
icono, con un frontend React ligero que comparte formatos, colores y tipos con la
web, y que recibe los datos de Rust sin arrancar el servidor Python. Así no se
duplica la visualización, que era lo que temían las dos revisiones de E4.3a, y el
menú nativo se queda para las acciones y los ajustes. El panel no tiene acciones
propias: cada botón dispara un id del menú vigente.

---

## 4. Plan

Sigue el formato del [ROADMAP](../../ROADMAP.md): cada historia tiene su criterio
**«hecho cuando…»**. Tallas: **S** ≤ 1 día · **M** 2–4 días · **L** ≥ 1 semana.

Reglas que valen para todo el plan:

- **Solo lectura.** Nada nuevo borra. Si una métrica lleva a una acción, la acción
  es la de siempre (`pedirLimpieza()` en la web y `--limpieza-rapida` en el menú).
- **Ningún aviso de permisos nuevo sin pedirlo.** Igual que `categorias.rs`: lo que
  necesite un permiso de TCC (Ubicación para el SSID, Bluetooth) se queda apagado
  hasta que el usuario lo active.
- **Coste medido.** Cada lector declara su coste por lectura en un comentario,
  como `POLL_INTERVAL`. Lo que tarde más de unos ms va en su propio hilo y con su
  propio intervalo.
- **Tests sin hardware.** Cada lector se separa en una parte que lee (FFI) y otra
  que interpreta (pura, con fixtures). Así son testeables en el CI de macOS sin
  depender del disco del runner.
- **Sin datos medidos en el repo** (regla del repo público). Los fixtures son
  sintéticos.

### Fase 0 · Precondiciones

| | Historia | Hecho cuando… | Talla | Depende de |
|---|---|---|---|---|
| ⬜ | **P0.1** Los agentes de fondo pasan por el motor | `agents_manager.py` deja de llevar comandos propios. Cada agente nombra ids de regla (`caches_de_apps`, `docker_build`…) y ejecuta los comandos de `limpiezas_rapidas()`. Un test falla si un agente contiene `rm` o `-delete`. `CLAUDE.md` lista el camino | M | — |
| ⬜ | **P0.2** Capa de lectores con muestreo | Un trait `Lector` (`leer() -> Muestra`, intervalo, coste) y un planificador en un hilo que respeta los intervalos y se puede pausar. El poller actual de disco y swap pasa a ser dos lectores, sin cambiar lo que se ve | M | — |
| ⬜ | **P0.3** Historial persistente | Un almacén local en el directorio de config de la app, con agregación por minuto, retención configurable (30 días por defecto) y borrado desde Ajustes. Un test comprueba la agregación y la poda. Formato a decidir en **E8.d** (`rusqlite` frente a ficheros por día) | M | P0.2, E8.d |

### El panel (E4.3, rebanada C)

| | Historia | Hecho cuando… | Talla | Depende de |
|---|---|---|---|---|
| ⬜ | **PN.1** La ventana del panel | Clic izquierdo abre una ventana sin bordes con efecto `Popover` anclada bajo el icono, también sobre apps a pantalla completa; clic derecho abre el menú de siempre. Se cierra al perder el foco o con Esc, y si no se puede crear, el clic izquierdo abre el menú | M | — |
| ⬜ | **PN.2** El frontend del panel | Un build aparte en `web/` (React, sin Plotly, ≤ 150 KB comprimidos) con componentes SVG propios y una fuente de datos falsa para diseñarlo en un navegador | M | — |
| ⬜ | **PN.3** El puente entre Rust y el panel | `EstadoPanel` serializado sin rutas ni comandos (un test lo fija), un evento solo con el panel visible y un comando `accion` que solo acepta ids del menú vigente | M | P0.2, PN.1 |
| ⬜ | **PN.4** Pestaña Disco con los datos de hoy | Todo lo que hoy muestran y hacen las secciones Disco y Memoria del menú se ve y se hace desde el panel | M | PN.2, PN.3 |
| ⬜ | **PN.5** Teclado, VoiceOver y movimiento | El panel se usa entero con teclado y VoiceOver, y respeta «Reducir movimiento» | S | PN.4 |

### Fase 1 · El disco a la altura de ellos (recomendada entera)

| | Historia | Hecho cuando… | Cómo | Talla | Depende de |
|---|---|---|---|---|---|
| ⬜ | **D1** Todos los volúmenes | La sección Disco lista cada volumen montado (interno, externo, red, imagen) con libre/total. Los extraíbles se pueden ocultar. Hay un ajuste «Volumen de la barra» y cada fila tiene «Abrir en Finder» y «Expulsar» (este último con confirmación nativa). El anillo de categorías sigue siendo solo del arranque | `getmntinfo`/`statfs` + DiskArbitration para nombre, protocolo, extraíble y cifrado; `NSWorkspace.unmountAndEjectDevice`. La web: `get_all_drives` deja de devolver solo `/` en Unix | M | P0.2 |
| ⬜ | **D2** Analizar un volumen externo desde el menú | El submenú Analizar ofrece cada volumen montado. La verja no aprueba nada nuevo por ello (un test lo fija) | Reutiliza «Elegir carpeta…» con la ruta del volumen | S | D1 |
| ⬜ | **D3** Actividad de lectura/escritura | La pestaña Actividad del panel muestra lectura y escritura actuales y una gráfica en espejo de los últimos minutos, con una tarjeta por disco físico y sus totales desde el arranque. Opcionalmente, la etiqueta de la barra las lleva (ver B2) | IOKit: `IOBlockStorageDriver` → `Statistics` (`Bytes (Read)` / `Bytes (Write)`), subiendo por los padres del IORegistry para APFS externo, como Stats. Delta por segundo. `objc2-io-kit` o FFI a mano | M | P0.2, PN.4 |
| ⬜ | **D4** Quién escribe en el disco | Una sección del panel con las 5 apps que más leen y escriben ahora, **agrupadas por app**, con «Mostrar en Monitor de Actividad» | `proc_pid_rusage(RUSAGE_INFO_V4)` → `ri_diskio_bytesread/written`, diferencia por PID. La agrupación por `.app` ya existe en `memoria.rs`: se extrae a un módulo común | M | D3 |
| ⬜ | **D5** Salud SMART (NVMe) | Una sección «Salud» del panel muestra vida restante, datos escritos, horas, ciclos de encendido, temperatura y apagados inesperados. Si el disco no expone SMART, lo dice en vez de quedarse vacío | IOKit `IONVMeSMARTInterface` (plugin CFPlugIn) → `nvme_smart_log`. Cada 30 min; el dato cambia despacio. SATA queda fuera, como en Stats (apagado por defecto, da problemas) | M | D1 |
| ⬜ | **D6** Aviso de salud del disco | Una notificación si el NVMe levanta un *critical warning* (repuesto bajo, temperatura, solo lectura, fiabilidad) o si la vida baja del 10 %. Una vez por condición, como `avisos.rs`. **Ninguno de los dos lo hace bien** | Reutiliza el patrón de `Vigia` | S | D5 |
| ⬜ | **D7** Historial del espacio libre | Una gráfica de 24 h en el panel y una página `/monitor` en la web con 7 y 30 días (libre, purgable, swap, E/S). Los huecos del reposo se ven como huecos, no como ceros | P0.3 + un endpoint `GET /api/monitor/series` que lee el mismo almacén. La web lo dibuja con lo que ya usa | M | P0.3 |
| ⬜ | **D8** «Al ritmo actual, se llena en…» | Si el libre baja de forma sostenida, el panel dice en cuántos días se llena. Si no hay tendencia clara, no dice nada. Tests con series sintéticas: llano, ruido, caída, caída tras una limpieza | Regresión sobre las últimas 72 h, ignorando saltos por limpiezas medidas | S | D7 |
| ⬜ | **D9** = **E4.2** Crecimiento brusco | Aviso cuando el libre cae más de X GB en Y minutos, nombrando las apps que más escribieron en ese rato (D4). Así la rebanada B sale casi gratis y con culpable | La vigilancia por carpetas de E4.2 pasa a ser un refinamiento opcional | M | D4, D7 |

### Fase 2 · Plataforma de la barra

| | Historia | Hecho cuando… | Cómo | Talla | Depende de |
|---|---|---|---|---|---|
| ⬜ | **B1** Intervalo y pausa | Ajustes › Actualizar cada: 2, 5, 10 o 30 s, y «Pausar» | P0.2 | S | P0.2 |
| ⬜ | **B2** Etiqueta con plantilla | «Mostrar junto al icono» suma «Personalizado…» con variables (`$libre`, `$usado%`, `$purgable`, `$lectura`, `$escritura`, `$swap`) y una o dos líneas. Las tres opciones de hoy pasan a ser plantillas predefinidas | Renderer de plantillas puro y testeado; la doble línea se dibuja con `NSAttributedString` en `menu_nativo.rs` | M | D3 |
| ⬜ | **B3** Segundo ítem opcional | Se puede añadir a la barra un segundo ítem de actividad de disco (flechas ↑↓ o mini-gráfica), además del anillo. Apagado por defecto | Un segundo `TrayIcon` de Tauri | S | D3 |
| ⬜ | **B4** Reglas de aviso | Cada aviso es una regla: métrica (libre GB o %, por volumen; swap; presión de memoria; salud SMART; crecimiento), umbral, duración mínima y tipo (banner o alerta). Los avisos de hoy (20 y 5 GB, con histéresis) son las reglas por defecto. Las reglas **solo avisan**: ninguna ejecuta limpiezas (decisión explícita, véase P0.1) | `avisos.rs` generalizado. Las reglas se guardan en el JSON de ajustes | M | P0.2, **E8.b** |
| ⬜ | **B5** Atajo global | Un atajo configurable abre el panel desde cualquier app | `tauri-plugin-global-shortcut` + el panel de PN.1 | S | — |
| ⬜ | **B6** Monitor de Actividad en su pestaña | «Abrir Monitor de Actividad» está en Disco (pestaña Disco) y en Memoria (pestaña Memoria) | Escribir `com.apple.ActivityMonitor SelectedTab` antes de abrir, como Stats | S | — |
| ⬜ | **B7** Exportar, importar y restablecer ajustes | Las tres acciones en Ajustes. Un JSON con versión, que rechaza claves desconocidas sin romperse | `ajustes.rs` ya serializa | S | — |
| ⬜ | **B8** Colores | Hex propio por categoría y modo «según presión» (el anillo cambia de tono con el estado) | `ajustes.rs` + `anillo.rs` | S | E8.b |
| ⬜ | **B9** Primera ejecución | El panel explica el Acceso total al disco (ya lo sondeamos), pide permiso de notificaciones y ofrece tres presets: «Solo disco», «Disco y memoria» y «Desarrollador» (proyectos, Docker, worktrees) | Una bienvenida dentro del panel la primera vez | M | E8.b |
| ⬜ | **B10** VoiceOver | El ítem de la barra tiene etiqueta accesible («82 GB libres, aviso») y se actualiza con el estado. Las vistas propias del menú la llevan también. Superaríamos a los dos | `setAccessibilityLabel` en el `NSStatusBarButton` y en cada `NSTextField` | S | — |
| ⬜ | **B11** Inglés | La app, la web y el CLI salen en inglés si el sistema no está en español. El español sigue siendo la referencia | Catálogo de cadenas en Rust (`rust-i18n` o propio); la web con un diccionario. Un test falla si falta una clave. Más idiomas, por contribución | L | **E8.e** |
| ⬜ | **B12** Widget de escritorio | Un widget pequeño con libre, anillo y tendencia | Extensión WidgetKit en Swift, alimentada por un App Group que escribe la app. **Requiere firma con Developer ID** (E5.2). Prioridad baja: iStat lo quitó porque WidgetKit no da tiempo real, y Stats lo trae apagado | L | E5.2 |

### Fase 3 · Distribución a la altura

| | Historia | Hecho cuando… | Cómo | Talla | Depende de |
|---|---|---|---|---|---|
| ⬜ | **R1** = **E5.1** Certificado autofirmado | El permiso de disco sobrevive a una actualización | [Runbook](../../runbooks/app-bandeja.md) | S | Paso manual |
| ⬜ | **R2** Autoactualización | La app comprueba la última release (al arrancar y una vez al día, desactivable), enseña las notas y se actualiza con un clic | `tauri-plugin-updater` con `latest.json` en GitHub Releases. La firma de las actualizaciones es la de Tauri (minisign) y no exige cuenta de Apple. **Sin R1, cada actualización rompe el Acceso total al disco**: no se activa hasta que R1 esté hecho | M | R1 |
| ⬜ | **R3** = **E5.3** Universal | Un `.zip` que abre en Intel y en Apple Silicon | `--target universal-apple-darwin` en Tauri. El motor Python necesita las dos builds de python-build-standalone (unir con `lipo` o llevar dos y elegir al arrancar): `preparar-motor.sh` se amplía | M | — |
| ⬜ | **R4** Homebrew | `brew install --cask <tap>/disk-use-analyzer` | Un tap propio. El repositorio oficial de casks exige pasar Gatekeeper, así que entrar ahí depende de R5 | S | R3 |
| ❓ | **R5** = **E5.2** Developer ID y notarización | Abre con doble clic | Decisión D4 (99 $/año). Desbloquea B12 y el helper privilegiado de S6 | M | Decisión |

### Fase 4 · Monitor general (recomendada solo en parte)

| | Historia | Hecho cuando… | Cómo | Talla | Recomendación |
|---|---|---|---|---|---|
| ⬜ | **S1** Memoria completa | La pestaña Memoria del panel suma app/wired/comprimida/libre, presión (con color) y las 5 apps que más usan, agrupadas. El swap con su culpable se queda como está | `host_statistics64` (`vm_statistics64`), `kern.memorystatus_vm_pressure_level`; la agrupación de D4 | M | **Sí**: el swap vive en el disco y ya estamos ahí |
| ⬜ | **S2** CPU mínima | Una pestaña con la carga total y su gráfica, las 5 apps que más consumen y la carga media. Sin núcleos ni frecuencias | `sysinfo` (ya es dependencia) | S | **Sí, mínima**: explica por qué un análisis va lento |
| ⬜ | **S3** Red | Subida/bajada e IP local; la IP pública solo si se activa | `getifaddrs` / `sysctl` `NET_RT_IFLIST2`. La IP pública es una llamada externa: decisión **E8.c**. SSID: pide Ubicación, apagado por defecto | M | No (fuera del foco) |
| ⬜ | **S4** Batería | Nivel, salud, ciclos y tiempo restante | `IOPSCopyPowerSourcesInfo` + `AppleSmartBattery` | S | No |
| ⬜ | **S5** Temperaturas | Temperaturas de CPU, GPU y SSD | Apple Silicon: `IOHIDEventSystemClient` (API privada); Intel: SMC. La del SSD ya sale de D5 | M | No, salvo la del SSD (D5) |
| ⬜ | **S6** GPU, ANE, FPS | Uso de GPU y su memoria | IOAccelerator `PerformanceStatistics`; ANE y FPS por IOReport (API privada) | M | No |
| ⬜ | **S7** Bluetooth | Batería de AirPods y periféricos | IOBluetooth + `system_profiler`; pide permiso de Bluetooth | M | No |

### Fase 5 · Fuera del producto (recomiendo no hacerlo)

Documentado para que la decisión sea explícita y nadie lo tome por trabajo
olvidado.

| Función | Lo tiene | Por qué no |
|---|---|---|
| Control de ventiladores | iStat (directa), Stats (sin mantener) | Necesita un helper privilegiado (`SMAppService.daemon`) y firma. Tocar el hardware no tiene nada que ver con el disco, y el propio Stats lo abandonó |
| Reloj, zonas horarias, calendario | ambos | Sin relación con el disco; macOS ya lo hace |
| Clima y astronomía | iStat | APIs de pago, llamadas externas, cero relación |
| Monitorización remota en la nube | Stats (System Stats, MQTT) | Rompe «todo local». La web por LAN ya cubre ver un Mac desde otro. Si hiciera falta, la página `/monitor` de D7 servida por la LAN es la versión nuestra, sin nube |
| Control remoto (dormir, reiniciar) | Stats | Superficie de ataque. Ya vigilamos de cerca la terminal |
| Pruebas de estrés de CPU/GPU | Stats | Fuera del foco |
| Lanzador de apps en el menú | iStat | Fuera del foco |

---

## 5. Orden recomendado

1. **P0.1** — cerrar el cuarto camino de borrado. Es seguridad y bloquea B4.
2. **P0.2 → PN.1–PN.4 → D1 → D3 → D4.** Lectores, el panel con los datos de hoy,
   volúmenes, E/S y quién escribe. Es la mayor parte de la brecha visible.
3. **D5 → D6.** SMART y su aviso. Aquí pasamos a ir por delante.
4. **P0.3 → D7 → D8 → D9.** Historial, predicción y crecimiento con culpable.
   Cierra E4.2 de paso.
5. **B4, B5, B6, B7, B10.** Reglas, atajo, Monitor de Actividad, ajustes
   portables y VoiceOver.
6. **S1 → S2.** Memoria completa y CPU mínima.
7. **R1 → R2 → R3 → R4.** Distribución, cuando el producto lo merezca.
8. **B2, B3, B8, B9, B11.** Pulido de la barra e idioma.
9. **B12, S3–S7, Fase 5.** Solo si se decide ampliar el alcance (E8.a).

Con 1–5 hecho, la tabla 2.1 queda en verde salvo SATA SMART. Además tendríamos
tres funciones que ninguno de los dos tiene: aviso de salud, predicción de
llenado y crecimiento con culpable. Y todo lo de la tabla 2.2 sigue siendo solo
nuestro.

## 6. Decisiones abiertas

| | Decisión | Qué depende de ella | Recomendación |
|---|---|---|---|
| **E8.a** | ¿Alcance: monitor de almacenamiento (Fases 0–3 + S1/S2) o monitor general completo (Fases 0–4)? | Fase 4 y el tamaño del menú | Almacenamiento. La ventaja está en la profundidad, no en la amplitud |
| **E8.b** | ¿Dónde viven los ajustes nuevos (reglas, plantillas, colores)? Hoy son submenús, y E4.6 descartó una pantalla de ajustes | B4, B8, B9 | Página `/settings` de la web que ya existe, abierta desde el menú. No hace falta una ventana nativa |
| **E8.c** | ¿Se permite una llamada externa (IP pública)? | S3 | No: hoy la app no sale a la red, y eso es un argumento de privacidad |
| **E8.d** | Almacén del historial: SQLite o ficheros por día | P0.3 | SQLite (`rusqlite` con `bundled`): consultas por rango y poda triviales |
| **E8.e** | ¿Inglés? Choca con «los mensajes al usuario en español» de `CLAUDE.md` | B11 | Sí, con el español como referencia; actualizar `CLAUDE.md` en el mismo PR |

## 7. Riesgos técnicos

- **APIs de IOKit desde Rust.** `objc2-io-kit` existe en la familia `objc2` que ya
  usamos (verificar que expone `IORegistryEntryCreateCFProperties` y los plugins
  CFPlugIn). Si no, FFI a mano con `core-foundation`. SMART NVMe usa
  `IOCreatePlugInInterfaceForService` + `QueryInterface`. Es el punto más
  delicado. Stats lo hace sin helper, así que no necesita privilegios.
- **`proc_pid_rusage`** está en `libproc`. Verificar que el crate `libc` declara
  `rusage_info_v4`; si no, se declara a mano. Los procesos de otro usuario o de root
  devuelven `EPERM`: se omiten en silencio, como Stats.
- **Coste en reposo.** D3 y D4 muestrean cada segundo. Hay que medir la CPU de la
  app en reposo antes y después; el objetivo es que no se note frente a hoy. D4 solo
  muestrea con el menú abierto o si hay una regla de crecimiento activa.
- **CI.** Los lectores FFI solo corren en `macos-latest`. La parte que interpreta es
  pura y se prueba en cualquier runner.
- **Tamaño del menú.** Con D1, D4, S1 y S2 el menú crece. Cada sección nueva va en
  un submenú, y la portada sigue cabiendo en una pantalla de portátil (comprobarlo
  en pantalla, como se hizo en el spec del menú).
