# Runbook: app de bandeja (Disk Use Analyzer)

Operación de la app de la barra de menús: firmarla, darle permisos,
desinstalarla del todo y volver atrás cuando algo sale mal.

- **Identificador del bundle:** `dev.diskanalyzer.app`
- **Nombre del producto:** `Disk Use Analyzer`
- **Dónde queda al compilar:**
  `desktop/src-tauri/target/release/bundle/macos/Disk Use Analyzer.app`
- **Código:** `desktop/src-tauri/src/` (`disk.rs`, `estado.rs`, `analisis.rs`, `lib.rs`)

## Qué lleva dentro, y qué le falta

La `.app` es **autocontenida**: pesa unos 122 MB porque lleva su propio CPython
—una compilación de [python-build-standalone](https://github.com/astral-sh/python-build-standalone),
recortada—, una copia del motor de análisis y el servidor web completo con sus
dependencias (FastAPI, uvicorn) y el frontend ya construido. No necesita este
repositorio, ni `venv-web`, ni ningún Python instalado en el sistema. Se puede
mover a otro Mac.

## "Abrir analizador completo"

El ítem arranca el servidor web empaquetado en un **puerto efímero** que pide al
sistema, y abre el navegador en él. Solo reutiliza un servidor si es el que
arrancó la propia app y su proceso sigue vivo.

Antes usaba el 8000 fijo y solo comprobaba que *algo* aceptara conexiones ahí,
así que un Django o un Rails tuyo en ese puerto se abría en el navegador como si
fuera el analizador. Como la app abre el navegador ella misma, el número de
puerto nunca lo ves: fijarlo solo servía para chocar. `make web` se queda con el
8000, que es su comportamiento documentado.

**Se ata solo a `127.0.0.1`, no a toda la red.** El servidor por defecto escucha
en `0.0.0.0` porque el acceso desde otros dispositivos es una función
documentada de `make web`. Pero desde la bandeja lo arranca un clic, y la
interfaz web incluye una terminal que corre con tus privilegios: publicarla en
la red sin que nadie lo haya pedido sería una sorpresa desagradable. La app le
pasa `--host 127.0.0.1`, un flag que se añadió para esto.

El token de autenticación viaja por la variable de entorno
`DISK_ANALYZER_TOKEN`, no por la línea de órdenes: el servidor corre con
`reload=True`, así que uvicorn reimporta el módulo en un subproceso y lo que
solo existe en el bloque `__main__` no llega al worker que atiende las
peticiones.

Al salir de la app, el servidor muere con ella. Se lanza en su propio grupo de
procesos justamente por eso: uvicorn con recarga levanta un worker aparte, y
matar solo al proceso lanzado dejaría ese worker vivo ocupando el puerto.

Si algo va mal, el propio ítem del menú lo dice ("No se pudo abrir: …") en vez
de abrir una pestaña con un error de conexión, que es lo que hacía antes.

Lo que sí le falta: **no está notarizada** (decisión D4, sin cuenta de
desarrollador de Apple). Gatekeeper la bloquea con doble clic; hay que abrirla la
primera vez con clic derecho → **Abrir**. Hay una build por arquitectura: Apple
Silicon (`arm64`) e Intel (`x86_64`), en dos `.zip` (ver [Intel](#intel)).

### Construir el artefacto distribuible

Un solo comando hace las cuatro cosas —preparar el motor, compilar, firmar y
comprimir— y deja el `.zip` en `desktop/dist/`:

```bash
./desktop/tools/empaquetar-release.sh v0.1.0                 # Apple Silicon
./desktop/tools/empaquetar-release.sh --arch x86_64 v0.1.0   # Intel
```

Sin versión, toma la de `tauri.conf.json`. Si el certificado de [Firma](#firma)
está en el llavero firma con él; si no, ad hoc. Con la clave del actualizador
en el entorno deja además los artefactos de la autoactualización (ver
[Publicar una versión](#publicar-una-versión)).

**La firma ad hoc no es opcional.** Tauri deja el ejecutable con la firma del
enlazador pero **no firma el bundle**: queda sin `_CodeSignature`, con
`Sealed Resources=none`, y `codesign --verify` lo rechaza con *"code has no
resources but signature indicates they must be present"*. macOS puede matar una
app en ese estado por considerarla dañada. El script la firma ad hoc de dentro
hacia fuera, y deja `Identifier=dev.diskanalyzer.app` en vez del
`desktop-<hash>` que ponía el enlazador.

Se comprime con `ditto`, no con `zip`: `zip` a secas pierde metadatos y permisos
de macOS y la `.app` llega rota al otro lado.

### Regenerar el motor empaquetado

Los ~47 MB del motor **no están en git**: se regeneran. Antes de compilar:

```bash
./desktop/tools/preparar-motor.sh
cd desktop && npm run tauri build -- --bundles app
```

El script descarga el CPython, lo recorta y le copia al lado `disk_analyzer.py`,
`disk_analyzer_core.py` y `analyzer/`. Si te saltas ese paso, la `.app` se
construye igual pero sin motor: el indicador de disco funciona y "Analizar ahora"
sale apagado con el texto "Motor de análisis no encontrado".

### Por qué no PyInstaller

Fue el primer intento y quedó descartado: el antivirus de esta máquina puso en
cuarentena los tres binarios que produjo, con una firma genérica de malware. Es
un falso positivo conocido de su *bootloader* autoextraíble, que está presente
tanto en `--onefile` como en `--onedir` — cambiar de modo no habría servido de
nada. `python-build-standalone` es un CPython normal y sin modificar, sin
autoextraíble, y pasó sin incidentes en la misma máquina.

### Dónde busca el motor la app

Por orden:

1. `Contents/Resources/resources/engine/` dentro de la `.app` (el prefijo
   `resources/` aparece dos veces porque Tauri conserva la ruta relativa
   declarada en `bundle.resources`).
2. `venv-web/bin/python` del repositorio desde el que se compiló, para que
   `npm run tauri dev` funcione sin preparar el motor.

Esa reserva es cómoda y **traicionera**: en la máquina de desarrollo tapa un
empaquetado roto, porque la app funciona igual tirando del repositorio. Para
comprobar de verdad qué motor está usando, lanza un análisis y mira:

```bash
ps -ax -o command | grep disk_analyzer.py | grep -v grep
```

Si la ruta empieza por la `.app`, el empaquetado está bien. Si empieza por el
repositorio, la `.app` no lleva motor y en otro Mac no funcionaría.

## Arranque al iniciar sesión

La primera vez que se abre la `.app`, se registra para arrancar al iniciar
sesión, así que tras reiniciar el Mac vuelve a estar en la barra sin que hagas
nada. Se hace una sola vez: si lo desactivas desde el menú (**Abrir al iniciar
sesión**), se queda desactivado. La app recuerda que ya lo configuró con un
fichero marca en `~/Library/Application Support/dev.diskanalyzer.app/`.

El registro es un `LaunchAgent` en `~/Library/LaunchAgents/Disk Use
Analyzer.plist`, que apunta a la `.app` instalada. Se vuelve a escribir en cada
arranque, para que siga a la app si la mueves o la actualizas. macOS lo
confirma con una notificación propia ("puede ejecutarse en segundo plano") y lo
lista en Ajustes → General → Elementos de inicio.

Solo se registra desde una `.app` empaquetada. Ejecutada con `cargo run`, la
opción aparece desactivada: registrar un binario de `target/debug` dejaría un
elemento de inicio apuntando a un artefacto de compilación.

Para quitarlo del todo, además de desactivarlo en el menú:

```bash
rm ~/Library/LaunchAgents/"Disk Use Analyzer.plist"
rm ~/Library/Application\ Support/dev.diskanalyzer.app/arranque-configurado
```

## Avisos de poco espacio

La app manda una notificación **al cruzar** cada umbral, una sola vez por
cruce: al bajar de **20 GB** libres y al bajar de **5 GB**. Al arrancar no avisa
de "poco espacio", porque quien vive con 15 GB libres recibiría el aviso cada
mañana y acabaría desactivando las notificaciones. Sí avisa si arranca ya por
debajo de 5 GB, porque ahí macOS ya está fallando. Para volver a avisar del
mismo umbral, el disco tiene que recuperarse al menos 2 GB por encima de él;
así una oscilación de 19,9 a 20,1 GB no dispara una tormenta de avisos.

El número que cuenta es el espacio **estrictamente libre**, el mismo que usa el
motor Python. El espacio **purgable** —el que macOS puede recuperar por su
cuenta— se muestra aparte en el menú ("+N GB purgables") y nunca se cuenta
como libre, porque macOS lo devuelve cuando decide, no cuando tú lo necesitas.

La primera vez que arranca, macOS pide permiso para mostrar notificaciones. Si
lo niegas, se cambia en Ajustes → Notificaciones → Disk Use Analyzer.

Las notificaciones usan `UNUserNotificationCenter`. `tauri-plugin-notification`
no sirve: publica con `NSUserNotification`, obsoleta desde macOS 11, y en macOS
27 sus avisos no llegaban ni daban error.

## Cuando el disco se llena por el swap

El menú muestra una línea **Swap**. Si pasa de 4 GB, nombra la app que lo
retiene: *"Swap: N GB · lo retiene <app>"*. Los avisos lo
repiten.

El swap vive en ficheros del propio disco. Si una app acumula mucha memoria,
macOS crea ficheros de swap que pueden ocupar decenas de GB y casi nunca los
devuelve hasta reiniciar. Ninguna limpieza lo arregla: hay que cerrar o
reiniciar la app que lo retiene.

La app se averigua subiendo por el árbol de procesos hasta el primer `.app`,
porque `top` corta los nombres a 16 caracteres y un servidor de lenguaje
aparece como `java` a secas. Las extensiones de un editor, por ejemplo, pueden
retener mucho swap y casi llenar el disco.

## El anillo de la barra

El icono de la barra es un anillo que se dibuja en vivo (`anillo.rs`, con
tiny-skia) a partir de lo que mide la app: un trozo por categoría y el hueco
libre en blanco, como lo que queda en el icono de la batería. A su lado va un
texto.

- **Cada categoría lleva siempre su color**, quede lo que quede: el desglose es
  para lo que está el anillo. Se probó a teñirlo todo de naranja o rojo al
  avisar, como la batería, y se descartó porque se perdía el reparto. El
  estado se lee en el hueco blanco que mengua, la cifra de al lado y las
  notificaciones.
- **Lo libre nunca se dibuja por debajo del 8 % del círculo** (unos 30°), y lo
  usado se encoge en proporción. Proporcional, poco espacio libre era una raya
  que no se veía justo cuando más importa; la cifra exacta ya va en el texto.
  Solo un disco lleno del todo (0 bytes libres) se dibuja sin hueco.

- **El hueco libre** se actualiza en cada lectura (cada 5 s).
- **Las categorías** se miden en segundo plano al arrancar y cada 30 min, con
  `du` a prioridad baja: Docker, cachés, tus archivos y "sistema y el resto".
- **Sin Acceso total al disco** solo se miden las cachés (y Docker si su
  daemon está arrancado, a través de su CLI). Docker guarda los datos en
  `~/Library/Containers`, y Documentos, Escritorio y Descargas también están
  protegidos: leerlos sin ese permiso haría que macOS pidiera acceso carpeta
  por carpeta. Lo que no se pudo medir cae en el gris de "el resto", en lugar
  de inventarse, y se dibuja **translúcido** para que no pase por "sistema"
  medido. El menú lo dice en la línea del desglose ("Cachés 22 GB · sin
  Acceso total al disco, el resto no se desglosa"). Tras conceder el permiso,
  **cierra y vuelve a abrir la app**: macOS no lo reevalúa en un proceso que
  ya está en marcha.
  Recuerda que **cada rebuild invalida el permiso** (ver
  [Acceso a disco completo](#acceso-a-disco-completo)).

**Mientras analiza o libera espacio**, una estela blanca recorre el anillo en
sentido horario (12 fotogramas, uno cada 120 ms), para que se vea que está
trabajando sin abrir el menú. Al terminar, cancelar o fallar vuelve el anillo
quieto.

Durante el análisis, la sección Análisis del menú dice cuánto lleva, en dos
líneas: "Analizando… 23 % · faltan ~1 min" y "71 de 313 GB · 506 mil archivos". El motor
escribe su progreso en un temporal cada segundo (`disk_analyzer.py --progreso`)
y la app lo lee. El total es una estimación: un escaneo de `/` nunca cuenta todo
lo que `df` da por usado (el volumen sellado del sistema, carpetas ilegibles),
así que se toma lo usado hoy por la proporción que contó el último escaneo. Sin escaneo anterior no hay
porcentaje ni tiempo, solo GB y archivos contados. El porcentaje se queda en 99 %
si el escaneo encuentra más de lo estimado, el tiempo no se estima en los
primeros 20 s, y tras el recorrido la línea nombra la fase (duplicados, cachés,
Docker, informe).

En el menú se elige el texto (**Mostrar junto al icono**: GB libres, que es lo
que viene por defecto, porcentaje usado, o ambos) y la paleta (**Colores**:
Sistema por defecto, Pastel, Accesible —Okabe-Ito, pensada para el
daltonismo— y Monocromo). Se guarda en
`~/Library/Application Support/dev.diskanalyzer.app/ajustes.json`. Si ese
fichero está dañado, la app arranca con los valores por defecto.

En un Mac con notch y la barra llena, "ambos" es lo bastante ancho para que
macOS, o un gestor como Ice o Bartender, esconda el ítem entero. Si deja de
verse, vuelve a "GB libres".

El icono de la app (Dock, Finder, notificaciones) es el mismo anillo, estático
y con el porcentaje en el centro. Se regenera con
`./desktop/tools/gen_icono_app.sh` (necesita Chrome y node); los ficheros de
`desktop/src-tauri/icons/` son su salida versionada.

## Proyectos

La sección **Desarrollo** lista lo que los proyectos pueden reconstruir
(`disk_analyzer.py --proyectos`): `node_modules`, `.venv`, `target` y `.next`, en las
carpetas de `analyzer/proyectos.py::ROOTS`. Tarda bastante más que las cachés, así que se
mide al final, en segundo plano. La lista completa está en `/projects` del analizador.

Un artefacto no se ofrece si git no lo ignora, porque podría estar versionado, o si el
proyecto no dice cómo reconstruirlo. Para borrarlo, `puede_borrarse` exige evidencia junto
al nombre (`analyzer/protection.py::es_artefacto`). **Liberar lo seguro** no incluye nada de
esto: reinstalar es trabajo.

## Worktrees

**Worktrees** lista los worktrees de git de esas mismas carpetas
(`disk_analyzer.py --worktrees`). Solo ofrece quitar los limpios, con la rama mergeada y sin
un proceso trabajando dentro, y los demás dicen por qué se quedan. Un squash cuenta como no
mergeado, porque el commit no es alcanzable desde la rama principal: ese worktree se queda
aunque el trabajo ya esté dentro.

También se queda el que tiene archivos ignorados que no se reconstruyen, como un `.env`:
`git worktree remove` los borra sin avisar. Quitar usa ese comando sin `--force`, y justo
antes vuelve a comprobar el commit, que sigue mergeado, que nada trabaja dentro y que no
aparecieron ignorados nuevos. La rama no se borra.

`git worktree prune` actúa sobre todo el repo, y una carpeta ausente puede ser un disco sin
montar o una carpeta movida. Solo se ofrece si ninguna ausente está en `/Volumes` ni bloqueada,
y el commit de cada una sobrevive porque tiene rama o está mergeado.

## Ambientes

**Ambientes** muestra lo que hay de Python y Node (`disk_analyzer.py --ambientes`). Solo conda
ofrece limpiar, con sus propios comandos: `conda clean --all` y `conda env remove`. Las
versiones de Homebrew, uv, pyenv y nvm, y los paquetes globales de npm, solo se informan:
quitar una fórmula puede romper otras que dependen de ella.

## Qué es «Sistema y otros»

Esa fila es lo que sobra tras medir lo demás. Su submenú lo desglosa (`desglose.rs`): apps,
herramientas de desarrollo, `/Library` y `/private/var`, datos de apps, Mail y Mensajes, macOS
y swap, estos dos con los volúmenes de `diskutil apfs list`. **Sin medir** es lo que queda
hasta la cifra de la fila. Solo informa: nada de esto se ofrece borrar.

Sin Acceso total al disco no se lee `~/Library`, porque macOS preguntaría carpeta por carpeta,
así que todo eso cae en «Sin medir». Con clones de APFS o mediciones de distintos momentos, lo
medido puede pasarse de la fila; entonces no aparece «Sin medir».

## Apps con sus datos

El submenú de «Sistema y otros» nombra las apps que más ocupan, sumando sus datos de
`~/Library` (`disk_analyzer.py --apps`). Solo informa y lleva a Finder: los datos de una app
pueden ser irrecuperables. Los datos se atan a una app por identificador o nombre exacto, así
que algunos pueden quedar sin contar. Sin Acceso total al disco solo cuenta el paquete de la
app. No hay fecha de último uso: Spotlight no la dio para las apps probadas.

## Limpiezas que piden contraseña

**Cachés de simuladores** (`/Library/Developer/CoreSimulator/Caches`) aparece en «Sistema y
otros» y corre con el diálogo de administrador de macOS: la app no ve la contraseña. Es una
lista cerrada: el comando viene del motor y la app lo compara con su propia copia
(`CON_ADMIN` en `liberar.rs`) antes de pedir nada, y una prueba comprueba que coinciden.
Es una excepción a `puede_borrarse`, que rechaza `/Library` con razón. Cancelar el diálogo no
cuenta como fallo, y nada de esto entra en **Liberar lo seguro**.

## Swap y Analizar desde el menú

**Swap** no borra nada: el archivo de swap lo gestiona macOS. Su submenú ofrece
cerrar las tres apps que más retienen, nunca una de `/System` ni esta misma, con
confirmación y de forma normal: la app puede preguntar si guardar o negarse. El swap
puede tardar en bajar, o no bajar hasta reiniciar.

**Analizar** escanea el disco completo (⌘R), la carpeta personal o una carpeta a
elegir. **Ver último resultado** abre el informe HTML del último análisis del menú
(`~/.disk-analyzer/ultimo-informe.html`). Cada análisis del menú también deja su resultado
en `~/.disk-analyzer/results`, reemplazando el anterior del menú, y así lo ve el analizador web.

**Tus archivos** agrupa los archivos grandes de ese último análisis (`disk_analyzer.py
--archivos`): videos, imágenes de disco, instaladores, datos y comprimidos. Cada grupo abre su
lista en el analizador, donde se eligen uno por uno y van a la papelera.

## El formato del menú

Tauri solo sabe de títulos planos, así que `menu_nativo.rs` escribe sobre el
`NSMenu`: títulos en negrita, filas informativas legibles, cifras alineadas y puntos
de color. Si una fila sale gris o sin alinear, falta llamar a `menu_nativo::aplicar`
después de cambiar su texto: `set_text` borra el formato. Las razones de cada técnica,
comprobadas en pantalla en macOS 27, están en
`docs/superpowers/specs/2026-11-02-menu-barra-design.md`.

## Liberar espacio desde el menú

Cada categoría del menú abre sus acciones al pasar el cursor, con su tamaño:

- **Docker**: la caché de build, que vuelve sola, y las imágenes sin usar con los
  contenedores parados, que hay que volver a descargar. Nada toca los volúmenes. Con el
  daemon apagado solo ofrece encenderlo, con un clic. Con él encendido nombra las imágenes,
  que se quitan una a una con `docker image rm` sin forzar, y los volúmenes, que solo se
  listan. Docker guarda todo en una imagen de disco que no se reduce al momento, sino un
  rato después. Tras limpiarlo el menú vuelve a estar disponible, y la app vigila esa imagen
  hasta tres minutos, hasta que lleve un rato sin encoger, porque lo hace a tramos, para dar
  la cifra. Esa cifra sale de la imagen
  y no del espacio libre, que también cambia con lo que haga cualquier otra app. Sin Acceso
  total al disco no se puede vigilar, y se da lo medido al terminar. El total de
  «recuperable» que da `docker system df` cuenta capas compartidas más de una vez, así que
  puede pasarse de lo que realmente se libera.
- **Cachés**: cada caché por separado y, con más de una, **Limpiar todas**.
- **Tus archivos**: la papelera, bajo **No vuelve**, y enlaces a los archivos más
  grandes y las descargas más antiguas en el analizador, donde se elige uno por uno.
- **Sistema y otros**: lo que el motor proponga, como DerivedData de Xcode; si no
  propone nada, solo el desglose y Almacenamiento de macOS.

Mientras borra, la fila de **Liberar lo seguro** dice el paso y lo liberado, por
ejemplo "Liberando 2 de 4: Cache de npm · 5,0 GB de 12 GB". La primera cifra se mide
cada segundo en el disco, así que puede ir por detrás del borrado o moverse si otra
app escribe; la segunda es la estimación del motor.

**Liberar lo seguro…** ejecuta lo que vuelve solo de una vez. Nunca incluye la papelera
ni Docker. Solo Cachés ofrece limpiar todo.

La lista sale del motor (`disk_analyzer.py --limpieza-rapida`), que mide solo las
cachés conocidas (unos 10 s) y devuelve las reglas con consecuencia `regenera` o
`permanente`; la app vuelve a filtrar por si acaso. Los comandos los construye
`analyzer/comandos.py` y pasan la verja `puede_borrarse`: la app no arma ningún
borrado. Se remide al arrancar, cada 30 min, tras cada análisis y tras cada
limpieza.

Cada clic abre un diálogo nativo con lo que se borra y cuánto. El botón por
defecto es el de borrar (el plugin de diálogos no deja cambiarlo); Esc o
**Cancelar** no hacen nada. Al terminar, una notificación da el espacio
**medido** con el disco antes y después, no la estimación, y nombra lo que
falló. Los comandos se ejecutan con `/opt/homebrew/bin` y `/usr/local/bin` en el
`PATH`: una app abierta desde Finder no hereda el del shell, y sin eso `npm` no
se encuentra. Si npm está instalado con nvm, esa línea fallará y lo dirá.

## Firma

### Por qué hay que firmar aunque no se distribuya

macOS ata el permiso de **Acceso a disco completo** a la identidad firmada del
bundle, no a su ruta. Sin certificado, Tauri firma *ad hoc* y el hash cambia en
cada compilación: el permiso se rompe en cada build y —lo peor— la lista de
Ajustes sigue mostrando la app como autorizada mientras el binario nuevo no lo
está. Un certificado autofirmado da una identidad **estable** y evita eso.

No sirve para distribuir ni para notarizar. Eso sigue esperando a una cuenta de
desarrollador de Apple (decisión D4, pospuesta).

### Crear el certificado autofirmado (una sola vez)

Necesita tu contraseña del llavero, así que hazlo tú desde la interfaz:

1. Abre **Acceso a Llaveros**.
2. Menú **Acceso a Llaveros → Asistente para certificados → Crear un
   certificado…**
3. Nombre: `Disk Analyzer Dev`. Tipo de identidad: **Root autofirmado**. Tipo de
   certificado: **Firma de código**. Marca *Permitirme sobrescribir estos
   valores* solo si quieres alargar la caducidad.
4. Comprueba que aparece:

```bash
security find-identity -v -p codesigning
```

También se puede crear sin la interfaz. El certificado solo sirve para firmar
código y caduca en 10 años; la clave privada no sale del llavero, y solo
`codesign` puede usarla:

```bash
cat > /tmp/firma.cnf <<'CNF'
[req]
distinguished_name = dn
x509_extensions = ext
prompt = no
[dn]
CN = Disk Analyzer Dev
[ext]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
CNF
cd "$(mktemp -d)"
openssl req -x509 -newkey rsa:2048 -nodes -keyout k.pem -out c.pem -days 3650 -config /tmp/firma.cnf
P=$(openssl rand -hex 16)
openssl pkcs12 -export -legacy -inkey k.pem -in c.pem -name "Disk Analyzer Dev" -out id.p12 -passout pass:$P
security import id.p12 -k ~/Library/Keychains/login.keychain-db -P "$P" -T /usr/bin/codesign
rm -f k.pem id.p12
```

`security find-identity -p codesigning` lo lista como `CSSMERR_TP_NOT_TRUSTED`:
es lo esperado en un autofirmado, y no impide firmar.

### Cómo lo usa la build

`empaquetar-release.sh` lo busca con `security find-identity -p codesigning`
(sin `-v`, que esconde los autofirmados). Otro nombre: `FIRMA_IDENTIDAD="…"`.

- **Con el certificado**, firma de dentro hacia fuera: primero los binarios del
  motor (el intérprete y sus `.so`) en `resources/engine/`, y luego exporta
  `APPLE_SIGNING_IDENTITY` para que Tauri firme el ejecutable y el bundle con
  la misma identidad al construirlo. Así el `.app` que Tauri comprime para el
  actualizador ya es el definitivo: el `.zip` y la actualización llevan la
  misma app, con la misma firma. `bundle.macOS.hardenedRuntime` está a `false`
  en `tauri.conf.json`, por lo que se cuenta abajo.
- **Sin él**, Tauri no firma el bundle y el script lo firma ad hoc después,
  como siempre, avisando de que el permiso se perderá en cada build. Una build
  sin certificado no puede llevar actualizaciones: el script se niega si
  encuentra la clave del actualizador, porque cada usuario que actualizase
  perdería el Acceso total al disco.

Para una build a mano con el certificado, sin el script:

```bash
APPLE_SIGNING_IDENTITY="Disk Analyzer Dev" npm --prefix desktop run tauri build -- --bundles app
```

(así el motor queda con la firma del enlazador; el script es el camino bueno).

### Comprobar que el permiso sobrevive a una versión nueva

Es la prueba de R1, y solo se puede hacer en un Mac:

1. Construye e instala en `/Applications` una versión firmada con el
   certificado, concédele el Acceso total al disco y comprueba que el menú no
   dice «sin Acceso total al disco».
2. Sube `version` en `tauri.conf.json`, vuelve a construir con el mismo
   certificado y copia la `.app` nueva **encima** de la anterior.
3. Abre la nueva: el desglose sigue completo y la entrada de Ajustes sigue
   valiendo, sin quitarla ni volver a añadirla.
4. `codesign -dv --verbose=4 "/Applications/Disk Use Analyzer.app" 2>&1 | grep -E "Authority|Identifier"`
   dice `Authority=Disk Analyzer Dev` e `Identifier=dev.diskanalyzer.app`.

Si se pierde, mira si alguna de las dos builds se coló ad hoc: `codesign -dv`
dice entonces `Signature=adhoc` y no hay línea `Authority`.

### Firmar la app

```bash
codesign --force --timestamp=none \
  --sign "Disk Analyzer Dev" \
  "desktop/src-tauri/target/release/bundle/macos/Disk Use Analyzer.app"

# Verificar
codesign -dv --verbose=4 "desktop/src-tauri/target/release/bundle/macos/Disk Use Analyzer.app"
spctl -a -vvv "desktop/src-tauri/target/release/bundle/macos/Disk Use Analyzer.app"
```

Dos diferencias respecto a lo que suele encontrarse escrito por ahí:

- **Sin `--deep`.** Apple lo desaconseja desde hace años para firmar (solo para
  verificar): firma los componentes anidados con las mismas opciones que el
  contenedor, que casi nunca es lo que quieres. El motor Python va dentro del
  bundle, así que se firma **de dentro hacia fuera**: primero los binarios
  anidados, el bundle al final. Es lo que hace `empaquetar-release.sh`.
- **Sin `--options runtime`.** El *hardened runtime* solo es obligatorio para
  notarizar, y además restringe la ejecución de intérpretes no firmados, que es
  exactamente lo que esta versión hace. Se activará cuando se aborde la
  notarización, junto con los entitlements que la hagan compatible.

`spctl` va a **rechazar** la app: un certificado autofirmado no es una autoridad
en la que Gatekeeper confíe. Es lo esperado. Para abrirla la primera vez: clic
derecho sobre la `.app` → **Abrir** → **Abrir**.

## Actualizaciones

La app busca versiones nuevas en las releases de GitHub
(`actualizar.rs`, con `tauri-plugin-updater`):

- **Cuándo.** Un minuto después de arrancar y luego una vez al día, solo con
  **Buscar actualizaciones automáticamente** activado (viene activado; se apaga
  en el menú o en la primera ejecución). Si falla, lo reintenta a la hora. A
  mano, siempre: **Buscar actualizaciones ahora**.
- **Qué hace al encontrarla.** Nada por su cuenta. Pone una fila en el menú,
  «Actualización disponible: vX.Y.Z» (abre las novedades), con **Instalar y
  reiniciar…**, y un botón en el pie del panel. Instalar pide confirmación en
  un diálogo nativo; solo entonces descarga, comprueba la firma, sustituye la
  `.app` y reinicia. Lo que esté en curso (un análisis, una limpieza) se
  cancela antes de reiniciar.
- **Nunca ofrece una prerrelease**, diga lo que diga `latest.json`, ni una
  versión igual o anterior. Las versiones se comparan como números:
  `0.4.1` < `0.10.0`.
- **Red.** La única llamada nueva es a `github.com` (el `latest.json` de la
  última release, y el `.tar.gz` si se instala), que redirige a los servidores
  de descarga de GitHub. Con el ajuste apagado no hay ninguna salvo que la pidas.

**La firma de las actualizaciones no es la de Apple.** Cada actualización va
firmada con una clave de Tauri (minisign): la pública está en
`tauri.conf.json` (`plugins.updater.pubkey`) y la privada solo la tiene quien
publica, **nunca en el repositorio**. Si la firma no coincide, no se instala
nada. **Con `pubkey` vacío el actualizador está apagado**: la fila del menú
dice «no disponibles en esta compilación» y la app no pregunta nada a GitHub.
Así queda el repositorio hasta que pongas la clave; también está apagado en
`cargo run`, que no tiene `.app` que sustituir.

La `.app` instalada conserva el Acceso total al disco **solo si la versión
nueva va firmada con el mismo certificado** que la anterior (ver
[Firma](#firma)). Por eso `empaquetar-release.sh` se niega a generar
actualizaciones sin él.

## Publicar una versión

### Una sola vez: la clave del actualizador

```bash
npm --prefix desktop run tauri signer generate -- -w ~/.tauri/disk-use-analyzer.key
```

Pide una contraseña (ponla: protege la clave si el fichero se escapa). Deja dos
ficheros:

- `~/.tauri/disk-use-analyzer.key`: la **privada**. Fuera del repositorio,
  con copia de seguridad (un gestor de contraseñas vale). **Si se pierde, las
  apps instaladas no aceptarán ninguna actualización más**: habría que
  reinstalar a mano una versión con la clave nueva.
- `~/.tauri/disk-use-analyzer.key.pub`: la pública. Su contenido (una línea)
  va en `desktop/src-tauri/tauri.conf.json`, en `plugins.updater.pubkey`, y
  eso sí se commitea. Desde esa versión, la app tiene el actualizador
  encendido.

Un test (`la_configuracion_del_repo_…` en `actualizar/logica.rs`) comprueba
que la sección del plugin existe y que, con clave, está bien formada.

### Cada versión

1. **Versión.** Sube `version` en `desktop/src-tauri/tauri.conf.json` y en
   `desktop/src-tauri/Cargo.toml` (la del `tauri.conf.json` es la que compara
   el actualizador). Commit y tag `vX.Y.Z`.
2. **Las dos builds**, con el certificado en el llavero y la clave del
   actualizador en el entorno (el contenido o la ruta del fichero):

   ```bash
   export TAURI_SIGNING_PRIVATE_KEY=~/.tauri/disk-use-analyzer.key
   export TAURI_SIGNING_PRIVATE_KEY_PASSWORD='…'   # o lo pregunta
   ./desktop/tools/empaquetar-release.sh vX.Y.Z
   ./desktop/tools/empaquetar-release.sh --arch x86_64 vX.Y.Z
   ```

   Cada una deja en `desktop/dist/` el `.zip`, el `.app.tar.gz` y su `.sig`. La
   clave activa `bundle.createUpdaterArtifacts` a través de
   `tauri.actualizador.conf.json`; no está en `tauri.conf.json` porque haría
   fallar cualquier `tauri build` sin la clave privada. El script también se
   niega si la versión pedida no es la de `tauri.conf.json` (la app ofrecería
   la misma actualización sin fin) o si falta la clave pública.
3. **`latest.json`**, con las firmas de las dos arquitecturas:

   ```bash
   ./desktop/tools/generar-latest-json.sh vX.Y.Z
   ```

4. **La release**, no como borrador ni prerrelease (la app pide
   `releases/latest/download/latest.json`, y GitHub no cuenta ninguna de las
   dos como «latest»):

   ```bash
   gh release create vX.Y.Z --title "vX.Y.Z" --notes-file NOTAS.md \
     desktop/dist/DiskUseAnalyzer-vX.Y.Z-macos-* desktop/dist/latest.json
   ```

5. **Homebrew** (ver [Homebrew](#homebrew)).

El motor (unos 77 MB) va entero en cada actualización: no hay parches.

### Probarlo de una versión a la siguiente

Solo en un Mac, con dos versiones publicadas (o una release de prueba en un
fork con su propia `pubkey`):

1. Instala la anterior en `/Applications`, dale el Acceso total al disco.
2. Publica la nueva. **Buscar actualizaciones ahora** muestra «Actualización
   disponible: vX.Y.Z» en el menú y el botón en el pie del panel.
3. **Instalar y reiniciar…** → Cancelar: no pasa nada. Otra vez → aceptar: se
   reinicia en la versión nueva, y el desglose sigue completo (el permiso
   sobrevivió).
4. **Firma alterada:** cambia un carácter de la `signature` de `latest.json`
   en una release de prueba. Instalar falla con «no pasó la comprobación de
   firma» y la app sigue en la versión que tenía.

## Intel

`preparar-motor.sh --arch x86_64` descarga el CPython de Intel de
python-build-standalone y las ruedas de Intel de las dependencias (pip con
`--platform`, sin compilar nada), así que el motor de Intel se prepara desde
un Mac con Apple Silicon. Su comprobación final lo ejecuta con **Rosetta**; si
no está: `softwareupdate --install-rosetta --agree-to-license`.

La app se compila con `--target x86_64-apple-darwin`, que necesita el destino
de Rust una vez:

```bash
(cd desktop/src-tauri && rustup target add x86_64-apple-darwin)
./desktop/tools/empaquetar-release.sh --arch x86_64
```

Queda en `desktop/src-tauri/target/x86_64-apple-darwin/release/bundle/macos/`
y su `.zip` lleva `x86_64` en el nombre. El script comprueba que el motor
empaquetado es de la misma arquitectura que la app (lo marca el fichero
`ARCH` del motor): un `.app` de Intel con el motor de Apple Silicon abriría,
pero no analizaría nada.

Probarlo con Rosetta en Apple Silicon: abre el `.app` de Intel (Información →
el tipo dice «Intel»), y revisa el menú, el panel, un análisis y **Liberar lo
seguro**. `ps -ax -o command | grep disk_analyzer.py` debe mostrar el Python de
dentro de la `.app`. Lo definitivo es un Mac Intel de verdad.

## Homebrew

El cask vive en un tap propio, **`ArtemioPadilla/homebrew-tap`**, un
repositorio que creas tú (no lo crea ningún script). La plantilla está en
`packaging/homebrew/disk-use-analyzer.rb`: instala el `.zip` de Apple Silicon
o el de Intel según el Mac (`on_arm` / `on_intel`), declara `auto_updates`
porque la app se actualiza sola, y su `caveats` explica el clic derecho →
Abrir mientras no haya notarización. **No quita la cuarentena**: Gatekeeper
sigue avisando la primera vez, como con el `.zip`.

Una vez:

```bash
gh repo create ArtemioPadilla/homebrew-tap --public
git clone https://github.com/ArtemioPadilla/homebrew-tap && mkdir -p homebrew-tap/Casks
```

En cada versión, después de subir la release (los `sha256` son de los `.zip`
de `desktop/dist/`, que tienen que ser los mismos bytes que se subieron):

```bash
./desktop/tools/generar-cask.sh vX.Y.Z
cp desktop/dist/disk-use-analyzer.rb ../homebrew-tap/Casks/
(cd ../homebrew-tap && git add Casks && git commit -m "disk-use-analyzer X.Y.Z" && git push)
brew tap artemiopadilla/tap && brew update
brew audit --cask artemiopadilla/tap/disk-use-analyzer
brew install --cask artemiopadilla/tap/disk-use-analyzer
```

`brew uninstall --cask disk-use-analyzer` cierra la app y debería quitar el
`LaunchAgent` (`launchctl: "Disk Use Analyzer"`; compruébalo la primera vez
con `ls ~/Library/LaunchAgents`); `--zap` borra también sus ajustes y su historial, pero no
`~/.disk-analyzer`, que comparten el CLI y el analizador web. El cask oficial de
Homebrew espera a la notarización (R5).

## Acceso a disco completo

### Concederlo

Ajustes del Sistema → Privacidad y Seguridad → **Acceso total al disco** → `+` →
elige la `.app`. Después **cierra y vuelve a abrir la app**: macOS no reevalúa
el permiso de un proceso ya en marcha.

Sin este permiso el análisis **no falla**: el motor se salta los directorios
protegidos y termina con éxito, con un informe incompleto. La app lo detecta
sondeando directamente si puede listar
`/Library/Application Support/com.apple.TCC` (la de todo el sistema; la de
usuario, `~/Library/…`, desapareció en macOS 27 y hacía creer a la app que
nunca tenía el permiso), y lo dice en el menú **al
arrancar**, sin hacerte esperar a un escaneo que tarda minutos.

**No confundas esto con los directorios que piden `sudo`.** Un escaneo del disco
entero siempre topa con un puñado de carpetas de `root` en modo 700
—`/usr/sbin/authserver`, cachés de Apple, algún antivirus— que no se leen ni con
Acceso total al disco. Ninguna está protegida por TCC. La app las reporta aparte,
como "N carpetas de sistema omitidas, piden sudo", en vez de mandarte a activar
un permiso que ya tienes.

### Revocarlo, y la trampa de la entrada huérfana

Ajustes del Sistema → Privacidad y Seguridad → Acceso total al disco →
selecciona la app → `−`.

**Cuidado con esto:** si recompilas la app con una firma distinta (o sin firma),
la entrada vieja de la lista se queda apuntando a una identidad que ya no
existe. La interfaz sigue mostrando "Disk Use Analyzer" con el interruptor
encendido, pero el binario nuevo **no** tiene el permiso. Los síntomas son
confusos: la lista dice que sí y los análisis siguen saliendo incompletos.

Cuando pase: quita la entrada con `−`, vuelve a añadirla con `+` apuntando a la
`.app` nueva, y reinicia la app. Si sigue sin funcionar, comprueba que la
identidad es la que crees:

```bash
codesign -dv --verbose=4 "/Applications/Disk Use Analyzer.app" 2>&1 | grep -E "Authority|Identifier"
```

Reiniciar el subsistema de permisos entero (`tccutil reset SystemPolicyAllFiles`)
revoca el acceso a **todas** las apps del sistema, no solo a esta. Para una sola:

```bash
tccutil reset SystemPolicyAllFiles dev.diskanalyzer.app
```

## Desinstalar del todo

```bash
# 1. Parar la app
pkill -f "Disk Use Analyzer.app"

# 2. Comprobar que no queda ningún análisis vivo
ps aux | grep -i disk_analyzer | grep -v grep

# 3. Borrar la app
rm -rf "/Applications/Disk Use Analyzer.app"
rm -rf "desktop/src-tauri/target/release/bundle/macos/Disk Use Analyzer.app"

# 4. Preferencias y estado
rm -f ~/Library/Preferences/dev.diskanalyzer.app.plist
rm -rf ~/Library/Application\ Support/dev.diskanalyzer.app
rm -rf ~/Library/Saved\ Application\ State/dev.diskanalyzer.app.savedState
rm -rf ~/Library/Caches/dev.diskanalyzer.app

# 5. Temporales de análisis que hayan quedado de un cierre brusco
rm -f "$TMPDIR"/disk-analyzer-tray-*
```

Falta un paso que **no es un comando**: quitar la entrada de Acceso total al
disco a mano (ver arriba). Borrar la `.app` no la borra; queda ahí, huérfana.

Esta versión **no instala ningún elemento de inicio de sesión**: no hay
`LaunchAgent`, no hay entrada en Ajustes → General → Elementos de inicio. Si
alguna vez se añade, este runbook tiene que crecer con ella. Para comprobarlo:

```bash
ls ~/Library/LaunchAgents | grep -i diskanalyzer   # debe salir vacío
```

## Volver atrás

1. Cierra la app (`pkill -f "Disk Use Analyzer.app"`) y comprueba que no queda ningún análisis
   vivo (`ps aux | grep disk_analyzer`).
2. Vuelve al commit anterior y recompila:

```bash
git log --oneline -- desktop/
git checkout <commit-anterior> -- desktop/
cd desktop && npm run tauri build -- --bundles app
```

3. Vuelve a firmar (la firma no sobrevive a la recompilación) y **rehaz la
   entrada de Acceso total al disco**, por lo de la entrada huérfana.

Si Gatekeeper bloquea la app y no sabes por qué, la respuesta está en:

```bash
spctl -a -vvv "<ruta>.app"          # qué decide Gatekeeper y por qué
codesign --verify --deep --strict --verbose=4 "<ruta>.app"   # aquí --deep sí vale: es verificación
log show --last 5m --predicate 'subsystem == "com.apple.TCC"' --info   # denegaciones de permisos
```

## Notarización (pendiente de D4)

No se puede hacer todavía: requiere cuenta de desarrollador de Apple. Cuando la
haya, el proceso es firmar con Developer ID **con hardened runtime**, comprimir y
enviar:

```bash
codesign --force --options runtime --timestamp \
  --sign "Developer ID Application: TU NOMBRE (TEAMID)" "<ruta>.app"
ditto -c -k --keepParent "<ruta>.app" app.zip
xcrun notarytool submit app.zip --apple-id <tu-id> --team-id <TEAMID> --wait
xcrun stapler staple "<ruta>.app"
```

**Si rechaza, lee el log antes de reintentar.** Reenviar lo mismo devuelve el
mismo rechazo:

```bash
xcrun notarytool log <id-de-envío> --apple-id <tu-id> --team-id <TEAMID>
```

Causas habituales al empaquetar Python: falta de *hardened runtime*, extensiones
`.so` anidadas sin firmar, y falta de marca de tiempo segura (`--timestamp`, que
arriba desactivamos a propósito para el certificado autofirmado).
