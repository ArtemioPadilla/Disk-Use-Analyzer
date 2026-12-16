# Roadmap

Última revisión: 16 de diciembre de 2026, tras la ronda 3 de saneamiento (E1,
E2.3, E3, E4.6) y el monitor completo de E8.

Este es el mapa de **qué hay, qué falta, en qué orden y por qué**. No sustituye a
los planes de implementación: los enlaza. Si vas a ejecutar algo, el plan
enlazado es la fuente de verdad; si quieres saber qué hacer después, empieza
aquí.

## Cómo leerlo

- **Épica**: un área del producto con un objetivo propio.
- **Historia**: algo que cambia lo que el usuario puede hacer o lo que el
  código garantiza. Cada una lleva un criterio de aceptación: **"hecho cuando…"**.
- **Plan**: el documento con los tasks. Cuando una historia no tiene plan, es
  que todavía no se ha diseñado.

Estados: ✅ hecho · 🔶 en parte · ⬜ pendiente · ❓ pendiente de una decisión tuya.

## De un vistazo

| Épica | Hecho | Abierto | Lo más urgente |
|---|---|---|---|
| [E1 · Motor de análisis](#e1--motor-de-análisis-y-cli) | Motor compartido, niveles unificados, `id` y `efecto`; reglas muertas fuera, cifras de lo que se ofrece, informe HTML por la verja | — | Probarlo en un Mac real |
| [E2 · Seguridad de la limpieza](#e2--seguridad-de-la-limpieza) | Verja en los cuatro caminos que borran, que termina en «no»; tests de seguridad con dientes | E2.4 (papelera para lo tuyo) | — |
| [E3 · Interfaz web](#e3--interfaz-web) | Páginas, terminal, hoja de revisión, ahorro medido (nunca la estimación), lo que solo lista enlaza a Archivos | — | — |
| [E4 · App de barra de menús](#e4--app-de-barra-de-menús) | Rebanadas A, B y C, «Liberar lo seguro» con casillas | Revisión en un Mac real; E4.4 | Probarlo en un Mac real |
| [E5 · Distribución](#e5--distribución) | App autocontenida, releases firmados ad hoc | Certificado, notarización, Intel | Certificado autofirmado |
| [E6 · Salud del repo](#e6--salud-del-repo-y-del-proceso) | CI en tres suites, Fase 0 | `main` sin proteger, Dependabot apagado | Proteger `main` |
| [E7 · Exhaustividad](#e7--exhaustividad) | Limpiezas por categoría en el menú | Proyectos, worktrees, ambientes, desglose de "Sistema y otros" | E7.12 y E7.1 |
| [E8 · Paridad con Stats e iStat Menus](#e8--paridad-con-stats-e-istat-menus) | Panel anclado al icono con seis pestañas: disco, actividad, memoria, CPU y GPU, red, sistema (batería, temperaturas, Bluetooth); historial y avisos, batería incluida | Revisión en un Mac real; pasos manuales de R1, R2 y R4; B12 espera a E5.2 | Probarlo en un Mac real |

## Orden recomendado

**Actualización del 16 de diciembre de 2026:** con la ronda 3 de saneamiento (E1,
E2.3, E3, E4.6 y los avisos e historial de batería, temperatura y red) ya no queda
trabajo que se pueda hacer sin un Mac o sin una decisión tuya. Lo siguiente es
**probarlo todo en un Mac real** (cada historia del plan E8 dice qué mirar) y las
decisiones E2.4, E4.4, E5.2, E6.3 y E6.4. El orden de abajo es el histórico.

1. ~~**E6.1 — Fase 0.**~~ Hecha el 22 de septiembre. Queda **E6.3**, proteger `main`: es una decisión tuya.
2. **E2.1 y el resto de E2/E3 abierto — cerrar el saneamiento.** Un plan de unos
   cinco tasks. Empieza por E2.1, el bug más visible.
3. **E4.1 — "Liberar lo seguro" en el menú.** Lo que originó el saneamiento.
   Depende de 2: sin él, el botón heredaría defectos conocidos.
4. **E4.2 — rebanada B, vigilancia de carpetas.**
5. **E5.1 — certificado autofirmado**, cuando la actualización que rompe el
   permiso de disco empiece a molestar. Es un paso manual tuyo.
6. **E4.3 — rebanada C**: el panel anclado al icono, historias PN.1–PN.5 del plan E8.

---

## E1 · Motor de análisis y CLI

Objetivo: que lo que el motor recomienda sea cierto — que cada regla dispare
cuando debe, borre lo que dice y prometa el espacio que puede liberar.

| | Historia | Hecho cuando… | Plan |
|---|---|---|---|
| ✅ | Un solo motor para CLI, web y bandeja | `disk_analyzer.py` delega en el core; un test compara las dos interfaces | [Saneamiento T6](superpowers/plans/2026-08-21-saneamiento-limpieza.md) |
| ✅ | Cada recomendación declara `id` estable y `efecto` | Las 18 reglas traen ambos campos | Saneamiento T4, T6 |
| ✅ | Reglas para cachés de apps, papelera y Docker sin escaneo completo | Salen sobre un estado sintético | Saneamiento T7 |
| ✅ | **E1.1** Las reglas muertas vuelven a funcionar o desaparecen | `node_modules_huerfano` y `git_pack_files` disparan sobre un disco real, o se borran junto con el caso de patrón `node_modules` de la verja | Ronda 3: borradas (los proyectos ya cubren `node_modules` con más evidencia); `es_artefacto` solo vale dentro de las carpetas de proyectos del home, así que `/Volumes/…/node_modules` y los paquetes globales de npm ya no pasan |
| ✅ | **E1.2** La cifra de cabecera suma solo lo que se ofrece | `cache_size` deja de contar `~/Downloads`, datos de Docker, `/private/var/folders` y simuladores instalados | Ronda 3: `cifras_de_lo_ofrecido()` en el motor, el mismo criterio que la hoja de revisión; la web suma con `recuperable()` |
| ✅ | **E1.3** `simuladores` promete lo que puede liberar | Su `space` sale de lo que borra su comando, no de todo `CoreSimulator` | Ronda 3: dos reglas, `simuladores` (la caché, `regenera`) y `simuladores_no_disponibles` (`simctl delete unavailable`, `permanente`: se lleva sus datos) |
| ✅ | **E1.4** Los comandos del informe HTML pasan por el mismo camino | `delete_cmd` usa `comandos.py` y la verja; el script de duplicados funciona con apóstrofos en el nombre | Ronda 3: `comandos.borrar_fichero` (solo ficheros dentro de una caché conocida; lo tuyo, a la papelera desde el Finder) y `borrar_duplicado` (compara con `cmp` al ejecutarse); JSON y HTML escapados |

**Por qué E1.1 importa más de lo que parece:** `node_modules` y `.git/objects`
están en `IGNORE_PATTERNS`, así que el escáner nunca los ve y esas dos reglas no
pueden dispararse. Para una de ellas se abrió un hueco por nombre en la verja
(`puede_borrarse('/Volumes/Ext/x/node_modules') == True`) que hoy protege algo
que no existe.

Deuda menor: cerrada en la ronda 3 (`_get_cleanup_command_for_downloads`
borrado, `tmutil deletelocalsnapshots` con su argumento entre comillas). Queda:
el asistente del informe HTML dice «Espacio liberado» para estimaciones al pulsar
«aplicar», que no ejecuta nada; las ramas de Windows de los comandos por categoría
siguen borrando (`rd /s /q`).

## E2 · Seguridad de la limpieza

Objetivo: que ninguna limpieza pueda borrar datos del usuario, y que cuando
diga que liberó espacio sea verdad.

| | Historia | Hecho cuando… | Plan |
|---|---|---|---|
| ✅ | El nombre de una carpeta no puede ejecutar comandos | Todo comando de borrado pasa por `analyzer/comandos.py` con `shlex.quote` | Saneamiento T1 |
| ✅ | Existe una verja de lo que se puede borrar, y la consultan todos los caminos | `comandos.py`, `clean_cache` y `_perform_cleanup_deletes` llaman a `puede_borrarse` | Saneamiento T2, T7 y ola final |
| ✅ | El clasificador no ve el nombre de usuario | Un usuario `logan` no tiene sus Descargas clasificadas como logs | Ola final |
| ✅ | Ninguna regla filtra solo por tipo de caché | Toda regla que filtra por `type` acota además por ruta | Ola final |
| ✅ | **E2.1** Una subcarpeta sin permiso no convierte una limpieza en "fallo" | `caches_de_apps` sale con 0 en un Mac real; `borrar_contenido` no aborta el resto tras la primera ruta fallida | `find -mindepth 1` encadenado con `;` y `true` (v0.4.0) |
| ✅ | **E2.2** "Vaciar el contenido" incluye los ficheros ocultos | `rm -rf dir/*` deja hoy `.env` y similares; la papelera es donde más se nota | v0.4.0; de paso, ya no vacía el destino si la ruta es un enlace |
| ✅ | **E2.3** Los tests de seguridad fallan si se quita lo que protegen | Los nueve tests que la revisión final encontró vacuos o tautológicos fallan por mutación | Ronda 3: cada uno probado con su mutación; de paso, la red de último recurso de `comandos.py` normaliza la ruta (`///`, `/..`) |
| ❓ | **E2.4** Papelera para los ficheros del propio usuario | Decisión tomada: no para cachés regenerables; sí cuando se borren ficheros tuyos (Descargas, carpetas propias) | — |

**E2.1 es el bug más visible que queda.** `rm -rf ~/Library/Caches/*` se
encuentra con subcarpetas del sistema que el usuario no puede recorrer, borra
unos 21 GB, sale con código 1, y la interfaz no acredita nada, muestra un error
y vuelve a ofrecer la recomendación en el siguiente escaneo.

Deuda menor: cerrada en la ronda 3. La verja termina en `return False`
(`/Network`, `/cores` y `/nix` ya no pasan) y rechaza una ruta con `~` sin
expandir; `comandos.py` expande `~` antes de preguntarle. Queda una excepción
documentada: el script de duplicados del informe HTML borra ficheros tuyos sin
`puede_borrarse`, protegido línea a línea por `cmp` contra la copia que se queda.

## E3 · Interfaz web

Objetivo: que la interfaz distinga lo que borra de lo que solo informa, y que
todos los botones por lotes apliquen la misma regla.

| | Historia | Hecho cuando… | Plan |
|---|---|---|---|
| ✅ | Web alojada: 7 páginas, terminal flotante, historial, exportación | Existe y está en producción | [Web alojada](superpowers/plans/2026-04-06-hosted-web-ui.md) |
| ✅ | Todos los flujos de limpieza pasan por un único runner | `useCleanupRunner` es lo único que lanza comandos | [Fase 4](superpowers/plans/2026-08-10-mejoras-fase4-frontend.md) |
| ✅ | El ahorro se mide del disco, no del código de salida | Delta de espacio libre, acotado a 3 s | Saneamiento T5 |
| ✅ | La web avisa cuando el servidor no responde | Banner distinto del de sesión caducada | PR #20 |
| ✅ | **E3.1** Lo que solo lista deja de ser un botón | Los componentes leen `efecto`; `solo_lista` abre el navegador de ficheros filtrado en vez de ejecutar | Ronda 3: la hoja solo acepta acciones que borran; «Ver en Archivos →»; si la medición falla, «sin medir», nunca la estimación |
| ✅ | **E3.2** Los cuatro botones por lotes usan `nivelDe` | `ReverseView`, `WhatIfSandbox` y `GuidedDeclutter` dejan de leer `tier` en crudo | Obsoleta: esos componentes y `nivelDe` se borraron en `52a0096`; un test impide volver a leer `tier` |
| ✅ | **E3.3** El total "recuperable" excluye lo que no se ejecuta | `CleanupWizard` no suma `space` de recomendaciones `solo_lista` | Ronda 3: los cinco sitios que lo mostraban usan `recuperable()` |
| ✅ | **E3.4** Un pase de idioma | Etiquetas en español (hoy "Clean Safe Items", "Cleaned:", "freed") | Ronda 3: categorías y botón de la terminal por `i18n` |

**E3.1 es lo que cierra el bug original.** Hoy `descargas_antiguas` ejecuta un
`find -ls` que sale con 0; si la medición de disco falla o tarda más de 3 s, se
acreditan los 18 GB estimados. Es exactamente el fallo que empezó todo esto,
alcanzable por el camino de reserva.

Deuda menor: cerrada en la ronda 3 (`request()` se rinde a los 30 s,
`cleanup/execute` en seco responde como una ejecución real sin borrar nada,
`Docker.raw` y `estimado` fuera).

## E4 · App de barra de menús

Objetivo: enterarte de que algo se come el disco mientras pasa, y poder
liberarlo sin abrir nada más.
Spec: [app de bandeja](superpowers/specs/2026-08-19-app-bandeja-tauri-design.md) ·
Runbook: [app-bandeja](runbooks/app-bandeja.md)

| | Historia | Hecho cuando… | Plan |
|---|---|---|---|
| ✅ | Rebanada A: indicador en vivo y análisis cancelable | Icono de estado, menú vivo, sin huérfanos al salir | [Rebanada A](superpowers/plans/2026-08-20-app-bandeja-rebanada-a.md) |
| ✅ | La app no depende del repositorio | Lleva su CPython y su motor dentro | PR #12 |
| ✅ | "Abrir analizador completo" arranca el servidor de verdad | Puerto efímero, atado a 127.0.0.1, reaping del hijo | PR #19, #21 |
| ✅ | El aviso de permisos distingue "falta acceso total" de "pide sudo" | Sonda directa sobre `com.apple.TCC` | PR #18 |
| ✅ | **E4.1** "Liberar lo seguro" en el menú | Un clic muestra qué se borra y cuánto; ejecuta solo nivel 1 tras confirmar; el resultado es el espacio medido | Submenú "Liberar espacio": lo que `regenera` y, aparte, la papelera (v0.4.0) |
| ✅ | El anillo se anima mientras trabaja | Una estela recorre el anillo durante un análisis o una limpieza | v0.4.0 |
| 🔶 | **E4.2** Rebanada B: vigilancia de carpetas | Te avisa cuando una carpeta crece de golpe, sin que la abras | Cubierta por [D9](superpowers/plans/2026-12-10-e8-plan-detallado.md#d9--e42-crecimiento-brusco-con-culpable): en vez de vigilar carpetas, vigila la caída del espacio libre y nombra qué app escribía. Falta revisarlo en un Mac real |
| 🔶 | **E4.3** Rebanada C: ventana del panel | Clic izquierdo en el icono abre un panel anclado con pestañas Disco, Actividad, Memoria, CPU, Red y Sistema; clic derecho abre el menú de siempre. El panel no tiene acciones propias: cada botón dispara un id del menú vigente | [E8](superpowers/plans/2026-12-10-e8-plan-detallado.md#6-el-panel), historias PN.1–PN.5. Implementadas y en `main`; falta revisarlas en un Mac real |
| ✅ | **E4.3a** ¿Ventana nativa con gráficas propias, o ventana sobre la web que ya lleva dentro? | Decidida el 10 de diciembre de 2026: panel con webview anclado al icono, con un frontend React ligero que comparte formatos, colores y tipos con la web y recibe los datos de Rust sin el servidor Python | [E8](superpowers/plans/2026-12-10-e8-plan-detallado.md#decisión-de-partida-e43a-panel-anclado-al-icono) |
| ❓ | **E4.4** ¿El servidor que lanza la bandeja lleva la terminal desactivada? | Decisión pendiente desde el spec. Hoy va **activada** (atada a loopback) | — |
| ✅ | **E4.5** Arranque al iniciar sesión | La app vuelve tras reiniciar el Mac | v0.3.0 |
| ✅ | Avisos de poco espacio y del swap | Notificación al cruzar 20 y 5 GB libres; el menú nombra la app que retiene el swap | v0.3.0 |
| ✅ | Anillo en vivo por categorías | El icono de la barra reparte lo usado por categorías; texto y paleta elegibles desde el menú | v0.3.0 |
| 🔶 | **E4.6** La configuración de qué es "seguro" | Casillas por categoría en el diálogo de confirmación; nada de pantalla de ajustes (los otros tres ejes se descartaron) | Ronda 3: una casilla por regla, lo desmarcado se recuerda (`seguro_excluidas`) y la fila del menú no lo suma. Falta verlo en un Mac |

Deuda conocida del servidor que lanza la bandeja: los shells del PTY hacen
`os.setsid()` y escapan del grupo de procesos, así que sobreviven al cerrar la
app; un `SIGKILL` de la app deja el servidor vivo con el token válido; el bucle
de arranque no detecta que el hijo murió y espera 45 s en silencio; el
comentario de `puerto_libre` promete un reintento que nadie hace.

## E5 · Distribución

| | Historia | Hecho cuando… | Plan |
|---|---|---|---|
| ✅ | App autocontenida y descargable | Releases v0.1.0 → v0.2.2 con `.zip` y sha256 | PR #12, #13 |
| 🔶 | **E5.1** El permiso de disco sobrevive a las actualizaciones | Certificado autofirmado en el llavero y la firma lo usa (paso manual: [runbook](runbooks/app-bandeja.md)) | [E8 R1](superpowers/plans/2026-12-10-e8-plan-detallado.md#r1--e51-certificado-autofirmado): `empaquetar-release.sh` firma con él si está en el llavero; falta crearlo y probar una actualización en un Mac |
| ❓ | **E5.2** Firma con Developer ID y notarización | Decisión D4: cuenta de Apple, 99 $/año | — |
| 🔶 | **E5.3** Build para Intel o universal | Un `.zip` que abre en un Mac Intel | [E8 R3](superpowers/plans/2026-12-10-e8-plan-detallado.md#r3--e53-intel): un `.zip` por arquitectura con `--arch x86_64`; falta construirlo y probarlo en Intel o con Rosetta |
| ⬜ | **E5.4** Linux y Windows | Documentado en el spec con sus obstáculos; `analisis.rs` solo compila en Unix | — |

## E6 · Salud del repo y del proceso

| | Historia | Hecho cuando… | Plan |
|---|---|---|---|
| ✅ | CI en las tres suites | Backend, frontend y Rust en cada PR | [Fase 5](superpowers/plans/2026-08-01-mejoras-fase5-tests-y-ci.md) |
| ✅ | **E6.1** Fase 0: higiene | 0 ficheros de `root` en el repo y 0 `.pyc` versionados. No hizo falta `sudo`: los 20 de root eran informes sin versionar en un directorio propio | [Roadmap de mejoras](superpowers/plans/2026-07-15-roadmap-mejoras.md#fase-0--higiene-del-repo-15-min-sin-plan-tdd) |
| ✅ | **E6.2** `CLAUDE.md` dice la verdad | El párrafo de estado ya no dice "Phase 4 pending merge, 66 tests" ni que el ahorro se acredita por el código de salida | Este roadmap |
| ❓ | **E6.3** `main` protegida | El CI bloquea el merge en rojo. Ya se mergeó una vez con el backend en rojo (PR #16) | — |
| ⬜ | **E6.4** Dependabot activo | Alertas de dependencias encendidas (hoy desactivadas) | — |
| ❓ | **E6.5** Convención de idioma | `CLAUDE.md` pide comentarios en inglés; varios módulos nuevos están en español. Actualizar la regla o traducir | — |

Deuda menor: `/docs` y `/openapi.json` quedan sin autenticación.

---

## E7 · Exhaustividad

Objetivo: recuperar más espacio sin perder nada irrecuperable, y que todo el disco tenga
explicación. Plan con tareas, issues y PR:
[E7](superpowers/plans/2026-11-03-exhaustividad.md) · Épica: [#47](https://github.com/ArtemioPadilla/Disk-Use-Analyzer/issues/47).

En `main` desde los PR #48 a #61. Lo que falta probar con datos reales está en #62.

## E8 · Paridad con Stats e iStat Menus

Objetivo: que nadie necesite otro monitor de barra para vigilar el disco, sin
convertir la app en un monitor general. Mapa comparativo:
[paridad](superpowers/plans/2026-12-10-paridad-stats-istat.md) · Plan de implementación:
[E8](superpowers/plans/2026-12-10-e8-plan-detallado.md) · Épica: [#107](https://github.com/ArtemioPadilla/Disk-Use-Analyzer/issues/107).

**P0.1 está cerrado**: los agentes de fondo ya no llevan comandos propios, solo
nombran reglas del motor, y `CLAUDE.md` lista los cuatro caminos que borran. El
panel anclado al icono (E4.3), las secciones que le añaden volúmenes, actividad de
lectura y escritura, quién escribe, SMART, historial, reglas, memoria y CPU, y los
ajustes de la barra, la bienvenida, el inglés (B11) y la distribución (R1–R4:
firma con el certificado del llavero, autoactualización, build Intel y cask de
Homebrew) están en `main`, probados sin un Mac. E8.a se decidió por el monitor
completo: también están red (S3), batería (S4), temperaturas y ventiladores (S5),
GPU (S6) y baterías de Bluetooth (S7), más un aviso de batería baja (apagado por
defecto) y el historial de batería, temperatura y red en `/monitor`. El widget de escritorio (B12) espera a la
cuenta de desarrollador (E5.2). Lo que queda
es la revisión en un Mac real que pide cada historia del plan y los pasos manuales
de distribución del [runbook](runbooks/app-bandeja.md): crear el certificado, la
clave de firma de actualizaciones y el repositorio del tap. Las decisiones
E8.b–E8.e están en el plan.

## Decisiones abiertas

Todas son tuyas; ninguna bloquea el paso siguiente del orden recomendado.

| | Decisión | Qué depende de ella |
|---|---|---|
| E4.4 | Terminal activada o desactivada en el servidor que lanza la bandeja | La postura de seguridad de «Abrir analizador completo» (el panel de la rebanada C no arranca el servidor) |
| E5.2 | Cuenta de desarrollador de Apple | Notarización y distribución sin "clic derecho → Abrir"; el widget de escritorio (B12 del plan E8) |
| E6.3 | Proteger `main` | Que el CI deje de ser solo informativo |
| E6.5 | Idioma de los comentarios de código | Consistencia de los módulos nuevos |

## Historial: planes cerrados

Todos terminados. Se listan para que nadie los tome por trabajo pendiente.

| Plan | Resultado | Evidencia |
|---|---|---|
| [Informe HTML interactivo](superpowers/plans/2026-04-06-interactive-ux-overhaul.md) (abril) | ✅ Sus 10 tasks de funcionalidad. **Las casillas nunca se marcaron** | `36c28dc`, `7837fb5`, `b53b0d0`, `7908b68` |
| [Web alojada](superpowers/plans/2026-04-06-hosted-web-ui.md) (abril) | ✅ Sus 14 tasks, y bastante más. **Casillas sin marcar** | `e6fea81` → `fa88a8d` |
| [Mejoras UX](superpowers/specs/2026-04-06-ux-improvements.md) (abril, spec) | ✅ Sus ideas de alto impacto | `0b8ad49`, `0a77074`, `19122dc`… |
| [Plan de mejoras, fases 1–5](superpowers/plans/README.md) | ✅ Mergeadas (PR #5–#10). La Fase 0 sigue abierta como E6.1 | [Registro](superpowers/plans/2026-07-15-registro-ejecucion.md) |
| [Rebanada A de la bandeja](superpowers/plans/2026-08-20-app-bandeja-rebanada-a.md) | ✅ Publicada y ampliada hasta v0.2.1 | PR #11–#20 |
| [Saneamiento de la limpieza](superpowers/plans/2026-08-21-saneamiento-limpieza.md) | ✅ 8 tasks más una ola de arreglos. Lo que quedó fuera está repartido arriba | PR #21, v0.2.2 |
