//! The app's own texts in English (B11a).
//!
//! Spanish is the reference: every text is written in Spanish in the code, and
//! that text is the key of its English translation, gettext style. With the Mac
//! in Spanish nothing changes; in any other language `t` and `tf` look the key
//! up in `EN`. A key without an entry falls back to the Spanish text, and the
//! parity test fails before that can ship.
//!
//! The language is chosen once, at startup (`poner(del_sistema())`), before
//! any menu is built. Tests never set it: they run in parallel, and one that
//! flipped it would change what the others see. They use `traducir`, which
//! takes the language as an argument.
//!
//! Not translated here: menu ids, file names, JSON keys, log lines, and the
//! engine's own texts (rule titles and reasons come from `disk_analyzer.py`).

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Idioma {
    Es,
    En,
}

/// The app's language: 0 Spanish (the default), 1 English.
static IDIOMA: AtomicU8 = AtomicU8::new(0);

/// Sets the app's language. Call it once, before any text is built.
pub fn poner(idioma: Idioma) {
    let v = match idioma {
        Idioma::Es => 0,
        Idioma::En => 1,
    };
    IDIOMA.store(v, Ordering::Relaxed);
}

/// The app's language now.
pub fn actual() -> Idioma {
    match IDIOMA.load(Ordering::Relaxed) {
        1 => Idioma::En,
        _ => Idioma::Es,
    }
}

impl Idioma {
    /// The code the panel, the web UI and the engine's `--idioma` take.
    pub fn codigo(self) -> &'static str {
        match self {
            Idioma::Es => "es",
            Idioma::En => "en",
        }
    }
}

/// The language for a list of preferred languages, most preferred first
/// (`es-MX`, `en-GB`, `es_ES.UTF-8`…): Spanish when the first one is Spanish,
/// English for anything else. With nothing to go by, Spanish.
pub fn idioma_de<S: AsRef<str>>(preferidos: &[S]) -> Idioma {
    match preferidos.first() {
        None => Idioma::Es,
        Some(p) if p.as_ref().to_ascii_lowercase().starts_with("es") => Idioma::Es,
        Some(_) => Idioma::En,
    }
}

/// The user's language, from `NSLocale.preferredLanguages`: the order set in
/// System Settings › General › Language & Region.
#[cfg(target_os = "macos")]
pub fn del_sistema() -> Idioma {
    let preferidos: Vec<String> = objc2_foundation::NSLocale::preferredLanguages()
        .iter()
        .map(|s| s.to_string())
        .collect();
    idioma_de(&preferidos)
}

/// The user's language, from the locale variables, in the order POSIX reads
/// them.
#[cfg(not(target_os = "macos"))]
pub fn del_sistema() -> Idioma {
    let valor = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .find(|v| !v.is_empty());
    idioma_de(valor.as_slice())
}

/// `es` in `idioma`. Pure: what `t` does with the app's language.
pub fn traducir(es: &'static str, idioma: Idioma) -> &'static str {
    match idioma {
        Idioma::Es => es,
        Idioma::En => ingles().get(es).copied().unwrap_or(es),
    }
}

/// `es` in the app's language.
pub fn t(es: &'static str) -> &'static str {
    traducir(es, actual())
}

/// `es` in the app's language, with each `{}` filled with the next of `args`.
pub fn tf(es: &'static str, args: &[&dyn Display]) -> String {
    rellenar(t(es), args)
}

/// What `tf` does with a given language. Pure.
pub fn traducir_con(es: &'static str, idioma: Idioma, args: &[&dyn Display]) -> String {
    rellenar(traducir(es, idioma), args)
}

/// Fills each `{}` of `plantilla`, in order. A `{}` without an argument stays
/// as written, and an argument without a `{}` is dropped: a slip shows on
/// screen instead of crashing the app.
fn rellenar(plantilla: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(plantilla.len() + 16 * args.len());
    let mut args = args.iter();
    let mut partes = plantilla.split("{}");
    if let Some(primera) = partes.next() {
        out.push_str(primera);
    }
    for parte in partes {
        match args.next() {
            Some(a) => out.push_str(&a.to_string()),
            None => out.push_str("{}"),
        }
        out.push_str(parte);
    }
    out
}

/// A figure formatted with a point (`format!("{:.1}")`), with the decimal
/// separator of the app's language: a comma in Spanish, a point in English.
pub fn decimal(s: String) -> String {
    decimal_en(s, actual())
}

/// What `decimal` does with a given language. Pure.
pub fn decimal_en(s: String, idioma: Idioma) -> String {
    match idioma {
        Idioma::Es => s.replace('.', ","),
        Idioma::En => s,
    }
}

fn ingles() -> &'static HashMap<&'static str, &'static str> {
    static MAPA: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    MAPA.get_or_init(|| EN.iter().copied().collect())
}

/// Whether `es` has an English entry. For the tests of modules that keep their
/// texts in tables, where the parity test cannot see them.
#[cfg(test)]
pub fn tiene_ingles(es: &str) -> bool {
    EN.iter().any(|(k, _)| *k == es)
}

/// Spanish → English. Keep each entry's `{}` in the same order as its key's:
/// `tf` fills them by position.
const EN: &[(&str, &str)] = &[
    ("GB libres", "GB Free"),
    ("Porcentaje usado", "Percent Used"),
    ("Ambos", "Both"),
    ("Personalizada…", "Custom…"),
    ("Sistema", "System"),
    ("Pastel", "Pastel"),
    ("Accesible (daltonismo)", "Accessible (Color Blindness)"),
    ("Monocromo", "Monochrome"),
    ("Personalizados", "Custom"),
    ("Ninguno", "None"),
    ("El archivo no es un archivo de ajustes válido.", "The file isn't a valid settings file."),
    (
        "Estos ajustes son de una versión más nueva de la app. Actualízala antes de importarlos.",
        "These settings are from a newer version of the app. Update it before importing them.",
    ),
    (
        "Hay un valor de los ajustes que esta versión no entiende.",
        "This version doesn't understand one of the settings' values.",
    ),
    ("Último análisis: completado ✓", "Last scan: complete ✓"),
    (
        "Acceso a disco incompleto: ve a Ajustes del Sistema > Privacidad y Seguridad > Acceso total al disco y activa esta app",
        "Incomplete disk access: go to System Settings > Privacy & Security > Full Disk Access and turn on this app",
    ),
    (
        "Último análisis: completado ({} carpetas de sistema omitidas, piden sudo)",
        "Last scan: complete ({} system folders skipped, they need sudo)",
    ),
    ("Análisis cancelado", "Scan cancelled"),
    ("Error al analizar: {}", "Scan failed: {}"),
    ("ya hay un análisis en marcha", "a scan is already running"),
    ("no se encontró el motor de análisis", "the analysis engine was not found"),
    (
        "no se pudo iniciar el motor de análisis ({}): {}",
        "couldn't start the analysis engine ({}): {}",
    ),
    ("no se pudo esperar al proceso: {}", "couldn't wait for the process: {}"),
    ("no se pudo preparar el registro de errores: {}", "couldn't prepare the error log: {}"),
    ("no se generó el reporte: {}", "the report was not generated: {}"),
    ("reporte ilegible: {}", "unreadable report: {}"),
    ("código de salida {}", "exit code {}"),
    ("El disco informa de un problema: {}.", "The disk reports a problem: {}."),
    (
        "El disco informa de varios problemas: {} y {}.",
        "The disk reports several problems: {} and {}.",
    ),
    (
        " Además, estima que le queda un {} % de vida útil.",
        " It also estimates {} % of its useful life is left.",
    ),
    (" Haz una copia de seguridad.", " Back up your data."),
    ("Aviso de salud del disco", "Disk health warning"),
    ("Al disco le queda un {} % de vida útil", "The disk has {} % of its useful life left"),
    (
        "Es la estimación del propio disco según lo que lleva escrito. Conviene tener una copia de seguridad al día.",
        "It is the disk's own estimate, from how much it has written. Keeping a backup up to date is a good idea.",
    ),
    ("bien", "OK"),
    ("aviso", "warning"),
    ("crítico", "critical"),
    ("Disk Use Analyzer: {} GB libres, {}", "Disk Use Analyzer: {} GB free, {}"),
    ("Cachés", "Caches"),
    ("Tus archivos", "Your Files"),
    ("Sistema y otros", "System & Other"),
    ("sin permiso", "no permission"),
    ("Lo que más escribió: {}.", "What wrote the most: {}."),
    ("Aplicaciones", "Applications"),
    ("Herramientas de desarrollo", "Developer Tools"),
    ("/Library y /private/var", "/Library and /private/var"),
    ("Datos de apps", "App Data"),
    ("Mail y Mensajes", "Mail and Messages"),
    ("Sin medir", "Not measured"),
    ("Sin Acceso total al disco falta ~/Library", "Without Full Disk Access, ~/Library is missing"),
    ("Aceptar", "OK"),
    ("Cancelar", "Cancel"),
    ("Disco de arranque", "Startup Disk"),
    ("{} GB libres de {} GB", "{} GB free of {} GB"),
    ("{} (+{} GB purgables)", "{} (+{} GB purgeable)"),
    ("Disco completo", "Entire Disk"),
    ("Carpeta personal", "Home Folder"),
    ("Elegir carpeta…", "Choose Folder…"),
    ("Cancelar análisis", "Cancel Scan"),
    ("Ver último resultado", "Show Last Result"),
    ("Ver último resultado: {}", "Show Last Result: {}"),
    ("Analizando {}…", "Scanning {}…"),
    ("No se pudo iniciar: {}", "Couldn't start: {}"),
    ("en pausa", "paused"),
    ("{} · en pausa", "{} · paused"),
    ("Abrir Monitor de Actividad", "Open Activity Monitor"),
    ("Mostrar en Finder", "Show in Finder"),
    ("Cerrar {}…", "Quit {}…"),
    ("Actividad del disco", "Disk Activity"),
    ("{} (en uso)", "{} (in use)"),
    ("La app aún está arrancando", "The app is still starting"),
    ("Esa acción ya no está disponible", "That action is no longer available"),
    (
        "Se borran las cifras guardadas de espacio libre, swap y limpiezas. La app sigue grabando a partir de ahora.",
        "The saved figures for free space, swap and cleanups are deleted. The app keeps recording from now on.",
    ),
    ("¿Borrar el historial?", "Delete the history?"),
    ("Borrar", "Delete"),
    ("No se pudieron exportar los ajustes", "Couldn't export the settings"),
    ("No se pudieron importar los ajustes", "Couldn't import the settings"),
    ("La app se reinicia para aplicarlos.", "The app restarts to apply them."),
    (
        "\n\nEsta versión no conoce y deja fuera: {}.",
        "\n\nThis version doesn't know these and leaves them out: {}.",
    ),
    ("¿Importar estos ajustes?", "Import these settings?"),
    ("Importar y reiniciar", "Import and Restart"),
    (
        "Vuelven los valores de fábrica: etiqueta, colores, intervalo, volúmenes y avisos. El historial se conserva. La app se reinicia.",
        "The factory values come back: label, colors, interval, volumes and alerts. The history is kept. The app restarts.",
    ),
    ("¿Restablecer los ajustes?", "Reset the settings?"),
    ("Restablecer", "Reset"),
    ("Etiqueta personalizada", "Custom Label"),
    ("Lo que se ve junto al anillo.\n\n{}", "What shows next to the ring.\n\n{}"),
    ("Colores personalizados", "Custom Colors"),
    (
        "Cuatro colores en hexadecimal, separados por espacios, en este orden: Docker, cachés, tus archivos, sistema y otros.",
        "Four hexadecimal colors, separated by spaces, in this order: Docker, caches, your files, system & other.",
    ),
    (
        "Escribe cuatro colores como #0a84ff, separados por espacios.",
        "Type four colors like #0a84ff, separated by spaces.",
    ),
    ("Esos colores no se entienden", "Those colors aren't valid"),
    ("Arrancando el analizador…", "Starting the Analyzer…"),
    ("Abrir analizador completo", "Open Full Analyzer"),
    ("No se pudo abrir: {}", "Couldn't open: {}"),
    (
        "Se cierra como si eligieras Salir: te preguntará si quieres guardar lo que tengas abierto.\n\nEl swap puede tardar en bajar. Si no baja, solo se libera al reiniciar.",
        "It quits as if you chose Quit: it will ask whether to save what you have open.\n\nSwap can take a while to go down. If it doesn't, only a restart frees it.",
    ),
    ("¿Cerrar {}?", "Quit {}?"),
    ("Cerrar", "Quit"),
    ("No se pudo cerrar {}", "Couldn't quit {}"),
    ("Puede que ya estuviera cerrada.", "It may have quit already."),
    ("Cancelando…", "Cancelling…"),
    ("disco completo", "entire disk"),
    ("carpeta personal", "home folder"),
    ("Libre: no disponible", "Free: unavailable"),
    ("Disco", "Disk"),
    ("Memoria", "Memory"),
    ("Análisis", "Scan"),
    ("Analizar", "Scan"),
    ("Sin análisis reciente", "No recent scan"),
    ("Abrir al iniciar sesión", "Open at Login"),
    ("Salir de Disk Use Analyzer", "Quit Disk Use Analyzer"),
    ("Personalizados…", "Custom…"),
    ("Tono según estado", "Tint by Status"),
    ("Mostrar junto al icono", "Show Next to Icon"),
    ("Colores", "Colors"),
    ("Desarrollo", "Development"),
    ("Proyectos", "Projects"),
    ("Ambientes", "Environments"),
    ("Midiendo lo que se puede liberar…", "Measuring what can be freed…"),
    ("Guardar historial", "Record History"),
    ("Conservar {} días", "Keep {} Days"),
    ("Borrar historial…", "Delete History…"),
    ("Ver historial…", "View History…"),
    ("Historial", "History"),
    ("Reglas de aviso…", "Alert Rules…"),
    ("Actualizar cada", "Update Every"),
    ("Atajo para abrir el panel", "Shortcut to Open the Panel"),
    ("Secciones", "Sections"),
    ("Mostrar actividad en la barra", "Show Activity in Menu Bar"),
    ("Pausar mediciones", "Pause Measurements"),
    ("Exportar ajustes…", "Export Settings…"),
    ("Importar ajustes…", "Import Settings…"),
    ("Restablecer ajustes…", "Reset Settings…"),
    ("Ajustes", "Settings"),
    ("Motor de análisis no encontrado", "Analysis engine not found"),
    (
        "Sin acceso total al disco: el análisis saldrá incompleto",
        "No Full Disk Access: scans will be incomplete",
    ),
    ("Guardar historial (no disponible)", "Record History (Unavailable)"),
    ("Hay que volver a descargar", "Must be downloaded again"),
    ("De qué está hecho", "What it's made of"),
    ("Apps con sus datos", "Apps with their data"),
    (" (pide contraseña)", " (asks for password)"),
    ("Nada que limpiar, o Docker está apagado", "Nothing to clean, or Docker is off"),
    ("Encender Docker", "Start Docker"),
    ("Vuelve solo", "Comes back on its own"),
    ("También borra contenedores parados", "Also deletes stopped containers"),
    ("Los volúmenes no se tocan", "Volumes are never touched"),
    ("Imágenes", "Images"),
    ("Volúmenes: guardan datos, no se tocan", "Volumes: they hold data, never touched"),
    ("Nada que limpiar ahora mismo", "Nothing to clean right now"),
    ("Limpiar todas…", "Clean All…"),
    ("Lo demás no se limpia desde aquí", "The rest isn't cleaned from here"),
    ("Abrir en Finder", "Open in Finder"),
    ("No vuelve", "Doesn't come back"),
    ("La papelera está casi vacía", "The Trash is almost empty"),
    ("Revisar antes de borrar", "Review before deleting"),
    ("Archivos más grandes", "Largest Files"),
    ("Descargas más antiguas", "Oldest Downloads"),
    ("Se abren en el analizador", "They open in the analyzer"),
    ("Abrir Descargas en Finder", "Open Downloads in Finder"),
    ("Nada que limpiar desde aquí", "Nothing to clean from here"),
    ("Ver desglose en el analizador", "View Breakdown in Analyzer"),
    ("Abrir Almacenamiento de macOS", "Open macOS Storage"),
    ("Limpiar sin tocar hace {} días…", "Clean Untouched for {} Days…"),
    ("Nada que limpiar en tus proyectos", "Nothing to clean in your projects"),
    ("{} sin ofrecer: podrían no reconstruirse", "{} not offered: they might not rebuild"),
    ("Ver todos en el analizador", "View All in Analyzer"),
    ("Quitar los {} que no pierden nada…", "Remove the {} That Lose Nothing…"),
    ("Ninguno se puede quitar sin perder algo", "None can be removed without losing something"),
    ("No se encontró ninguno", "None found"),
    ("Instalados", "Installed"),
    ("Lo retiene", "Held by"),
    ("Ninguna app en especial", "No app in particular"),
    (
        "Si no baja al cerrar, solo se libera al reiniciar",
        "If it doesn't drop after quitting, only a restart frees it",
    ),
    ("Nada que liberar ahora mismo", "Nothing to free right now"),
    ("Liberar lo seguro…", "Free Up What's Safe…"),
    ("• y {} más", "• and {} more"),
    (
        "Se borra el entorno y todo lo instalado en él, y no se puede deshacer. Si no tienes cómo recrearlo, se pierde.",
        "The environment and everything installed in it are deleted, and this can't be undone. If you have no way to recreate it, it is lost.",
    ),
    (
        "Lo que hay en la papelera se borra para siempre. Esto no se puede deshacer.",
        "What is in the Trash is deleted for good. This can't be undone.",
    ),
    (
        "macOS te pedirá tu contraseña: la app no la ve. Es lo que Simulator reconstruye la próxima vez que lo abras, y la primera vez irá más lento.",
        "macOS will ask for your password: the app never sees it. It is what Simulator rebuilds the next time you open it, and that first time will be slower.",
    ),
    (
        "Solo se quita la copia de trabajo: la rama y sus commits siguen en el repo. Antes se comprueba de nuevo: si algo cambió desde la última medición, no se quita.",
        "Only the working copy is removed: the branch and its commits stay in the repo. It is checked again first: if anything changed since the last measure, it is not removed.",
    ),
    (
        "Tu código no se toca. Cuando vuelvas a esos proyectos habrá que reinstalar las dependencias o volver a compilar.",
        "Your code isn't touched. When you go back to those projects you will have to reinstall the dependencies or build again.",
    ),
    (
        "Habrá que volver a descargarlo cuando lo necesites, y según lo que sea puede tardar y gastar datos.",
        "It will have to be downloaded again when you need it, and depending on what it is, that can take a while and use data.",
    ),
    (
        "Las imágenes habrá que volver a descargarlas cuando las necesites, y los contenedores parados se pierden. Lo que esté corriendo y los volúmenes no se tocan.",
        "The images will have to be downloaded again when you need them, and stopped containers are lost. What is running and the volumes aren't touched.",
    ),
    (
        "Son datos que las apps vuelven a crear solas cuando los necesitan: como mucho, la próxima vez que abras una app o compiles irá un poco más lento.",
        "This is data apps create again on their own when they need it: at most, the next time you open an app or build, it will be a little slower.",
    ),
    ("¿Borrar este entorno ({})?", "Delete this environment ({})?"),
    ("¿Vaciar la papelera ({})?", "Empty the Trash ({})?"),
    ("¿Liberar unos {}?", "Free up about {}?"),
    (
        "La cifra es una estimación; al terminar verás lo que se liberó de verdad.",
        "The figure is an estimate; when it's done you'll see what was really freed.",
    ),
    ("Borrar entorno", "Delete Environment"),
    ("Vaciar la papelera", "Empty Trash"),
    ("Quitar", "Remove"),
    ("Borrar imágenes", "Delete Images"),
    ("Liberar", "Free Up"),
    ("Liberados {}", "Freed {}"),
    ("No se liberó espacio", "No space was freed"),
    ("Docker aún puede devolver más espacio.", "Docker may still give back more space."),
    ("Medido en el disco antes y después.", "Measured on the disk before and after."),
    (
        "Docker puede tardar en devolver el espacio al disco.",
        "Docker can take a while to give the space back to the disk.",
    ),
    (
        "Puede que una app lo estuviera usando, o que ya estuviera vacío.",
        "An app may have been using it, or it was already empty.",
    ),
    ("Liberando {} de {}", "Freeing {} of {}"),
    ("Liberando", "Freeing"),
    ("{} liberados", "{} freed"),
    ("{} de {}", "{} of {}"),
    ("{} de {}: ", "{} of {}: "),
    ("Liberando {}{} · {}", "Freeing {}{} · {}"),
    ("no está en la lista permitida", "not on the allowed list"),
    ("salió con {}", "exited with {}"),
    ("Midiendo…", "Measuring…"),
    ("No se pudo medir", "Couldn't measure"),
    ("Liberando espacio…", "Freeing space…"),
    (
        "{}\n\nEscribe \\n para partirla en dos líneas. Vacía: solo el anillo.",
        "{}\n\nType \\n to split it into two lines. Empty: only the ring.",
    ),
    ("porcentaje libre", "percent free"),
    ("espacio libre", "free space"),
    ("porcentaje usado", "percent used"),
    ("espacio usado", "used space"),
    ("espacio purgable", "purgeable space"),
    ("lectura por segundo", "reads per second"),
    ("escritura por segundo", "writes per second"),
    ("swap en uso", "swap in use"),
    ("memoria usada", "memory used"),
    ("carga de CPU", "CPU load"),
    ("se llena en menos de un día", "full in less than a day"),
    ("se llena en ~{} día", "full in ~{} day"),
    ("se llena en ~{} días", "full in ~{} days"),
    ("Abrir Acceso total al disco", "Open Full Disk Access"),
    ("Permitir avisos", "Allow Notifications"),
    ("Buscar actualizaciones", "Check for Updates"),
    ("No buscar actualizaciones", "Don't Check for Updates"),
    ("Terminar", "Done"),
    ("Solo disco", "Disk only"),
    ("El anillo, la limpieza y los volúmenes.", "The ring, cleanup and volumes."),
    ("Disco y memoria", "Disk and memory"),
    ("Añade la actividad y la pestaña Memoria.", "Adds activity and the Memory tab."),
    ("Desarrollador", "Developer"),
    (
        "Actividad, memoria, CPU, proyectos, worktrees y ambientes.",
        "Activity, memory, CPU, projects, worktrees and environments.",
    ),
    ("Pestaña Actividad", "Activity Tab"),
    ("Pestaña Memoria", "Memory Tab"),
    ("Pestaña CPU", "CPU Tab"),
    (
        "Desarrollo (proyectos, worktrees, ambientes)",
        "Development (Projects, Worktrees, Environments)",
    ),
    ("{} M archivos", "{}M files"),
    ("{} mil archivos", "{}K files"),
    ("{} archivos", "{} files"),
    ("falta menos de 1 min", "less than 1 min left"),
    ("faltan ~{} min", "~{} min left"),
    ("Buscando archivos duplicados…", "Looking for duplicate files…"),
    ("Midiendo cachés…", "Measuring caches…"),
    ("Revisando Docker…", "Checking Docker…"),
    ("Preparando el informe…", "Preparing the report…"),
    ("Analizando…", "Scanning…"),
    ("Analizando… {} %", "Scanning… {} %"),
    ("{} de {} GB · {}", "{} of {} GB · {}"),
    ("menos de un día", "less than a day"),
    ("~{} día", "~{} day"),
    ("~{} días", "~{} days"),
    ("Disco casi lleno: quedan {} GB", "Disk almost full: {} GB left"),
    (
        "macOS empezará a fallar al guardar archivos y al actualizarse.",
        "macOS will start failing to save files and to update.",
    ),
    ("Queda poco espacio: {} GB libres", "Low on space: {} GB free"),
    ("Conviene liberar espacio antes de que se llene.", "Free up some space before it fills up."),
    ("«{}» casi lleno: quedan {} GB", "“{}” almost full: {} GB left"),
    ("Queda poco espacio en «{}»: {} GB libres", "Low on space on “{}”: {} GB free"),
    ("«{}» está al {} %", "“{}” is at {} %"),
    ("El disco está al {} %", "The disk is at {} %"),
    (
        "Has pasado el {} % que pusiste en tus avisos.",
        "You have passed the {} % set in your alerts.",
    ),
    ("Supera los {} GB de tu aviso.", "It is over the {} GB of your alert."),
    (
        " Lo retiene {}: cerrar o reiniciar esa app lo libera.",
        " {} is holding it: quitting or restarting that app frees it.",
    ),
    ("El swap ocupa {} GB", "Swap takes {} GB"),
    ("Presión de memoria crítica", "Critical memory pressure"),
    ("Presión de memoria alta", "High memory pressure"),
    (
        "macOS está comprimiendo memoria y usando swap: cerrar apps que no uses lo alivia.",
        "macOS is compressing memory and using swap: quitting apps you don't use eases it.",
    ),
    ("El disco informa de un problema", "The disk reports a problem"),
    ("Haz una copia de seguridad.", "Back up your data."),
    ("El disco perdió {} GB en {}", "The disk lost {} GB in {}"),
    (
        "Algo está escribiendo mucho: el panel muestra qué app usa el disco.",
        "Something is writing a lot: the panel shows which app is using the disk.",
    ),
    ("Al ritmo actual, el disco se llena en {}", "At this pace, the disk fills up in {}"),
    ("Batería muy baja: {} %", "Battery very low: {} %"),
    ("Batería baja: {} %", "Low battery: {} %"),
    (
        "Conecta el Mac a la corriente: entrará en reposo cuando se agote.",
        "Plug the Mac in: it will go to sleep when the battery runs out.",
    ),
    ("Conecta el Mac a la corriente pronto.", "Plug the Mac in soon."),
    (
        " El swap ocupa {} GB y lo retiene {}: cerrar o reiniciar esa app lo libera.",
        " Swap takes {} GB and {} is holding it: quitting or restarting that app frees it.",
    ),
    ("no se pudo pedir un puerto libre: {}", "couldn't get a free port: {}"),
    ("no se pudo leer el puerto asignado: {}", "couldn't read the assigned port: {}"),
    ("no se pudo generar el token: {}", "couldn't generate the token: {}"),
    (
        "no hay servidor que abrir: falta el motor empaquetado",
        "no server to open: the bundled engine is missing",
    ),
    (
        "el motor empaquetado no trae el servidor web",
        "the bundled engine doesn't include the web server",
    ),
    ("no se pudo arrancar el servidor: {}", "couldn't start the server: {}"),
    ("el servidor no llegó a arrancar", "the server never started"),
    ("queda poco espacio de reserva", "little spare space is left"),
    ("su temperatura ha pasado del límite", "its temperature has gone past the limit"),
    (
        "su fiabilidad ha bajado por errores internos",
        "its reliability has dropped because of internal errors",
    ),
    ("se ha puesto en modo de solo lectura", "it has switched to read-only mode"),
    ("ha fallado su memoria de respaldo", "its backup memory has failed"),
    ("un aviso que esta app no sabe describir", "a warning this app can't describe"),
    ("Expulsar…", "Eject…"),
    ("Volúmenes", "Volumes"),
    ("sin respuesta", "not responding"),
    ("{} libres de {}", "{} free of {}"),
    ("Buscando volúmenes…", "Looking for volumes…"),
    ("Mostrar discos externos", "Show External Disks"),
    ("Mostrar en el menú y el panel", "Show in the Menu and the Panel"),
    ("Volumen de la barra", "Menu Bar Volume"),
    (
        "Cierra antes lo que tengas abierto en «{}». macOS no deja expulsar un disco en uso.",
        "First close what you have open on “{}”. macOS won't eject a disk in use.",
    ),
    ("¿Expulsar «{}»?", "Eject “{}”?"),
    ("Expulsar", "Eject"),
    ("solo en macOS", "only on macOS"),
    ("No se pudo expulsar «{}»", "Couldn't eject “{}”"),
    // Updates (R2).
    ("Actualizaciones", "Updates"),
    ("Actualizaciones: no disponibles en esta compilación", "Updates: not available in this build"),
    ("Buscar actualizaciones ahora", "Check for updates now"),
    ("Buscando actualizaciones…", "Checking for updates…"),
    ("Buscar actualizaciones automáticamente", "Check for updates automatically"),
    ("Actualización disponible", "Update available"),
    ("Actualización disponible: v{}", "Update available: v{}"),
    ("Actualización disponible: v{} — Instalar…", "Update available: v{} — Install…"),
    ("Instalar y reiniciar…", "Install and restart…"),
    ("Instalar y reiniciar", "Install and restart"),
    ("Descargando v{}… {} %", "Downloading v{}… {} %"),
    ("Instalando v{}…", "Installing v{}…"),
    ("Descargando v{}…", "Downloading v{}…"),
    ("Instalar v{}", "Install v{}"),
    ("¿Instalar la versión {}?", "Install version {}?"),
    (
        "Se descarga la versión {}, se comprueba su firma y se reinicia la app. Si la firma no coincide, no se instala nada.\n\nSi hay un análisis o una limpieza en curso, se cancela.",
        "Version {} is downloaded, its signature is checked and the app restarts. If the signature does not match, nothing is installed.\n\nAny scan or cleanup in progress is cancelled.",
    ),
    ("No hay actualizaciones", "No updates"),
    ("Tienes la versión más reciente ({}).", "You have the latest version ({})."),
    ("No se pudo comprobar si hay versiones nuevas.", "Could not check for new versions."),
    ("No se pudo buscar actualizaciones", "Could not check for updates"),
    (
        "Comprueba la conexión e inténtalo más tarde.\n\n{}",
        "Check your connection and try again later.\n\n{}",
    ),
    ("No se instaló la actualización", "The update was not installed"),
    (
        "La descarga no pasó la comprobación de firma, así que no se instaló nada. Sigues con la versión que tenías.",
        "The download failed the signature check, so nothing was installed. You still have the version you had.",
    ),
    (
        "No se pudo descargar o instalar. Sigues con la versión que tenías.\n\n{}",
        "Could not download or install. You still have the version you had.\n\n{}",
    ),
    // S4, S7: battery and Bluetooth (the Sistema tab).
    ("Pestaña Red", "Network Tab"),
    ("Pestaña Sistema", "System Tab"),
    ("Completo", "Everything"),
    ("Todo: también las pestañas Red y Sistema.", "All of it: the Network and System tabs too."),
    ("carga de la batería", "battery charge"),
    (
        "Incluir auriculares (lento: usa system_profiler)",
        "Include Headphones (Slow: Uses system_profiler)",
    ),
    // S3: network.
    ("Red", "Network"),
    (
        "Mostrar la IP pública (consulta un servicio externo)",
        "Show the public IP (asks an outside service)",
    ),
    (
        "Mostrar el nombre de la red Wi-Fi (pide permiso de Ubicación)",
        "Show the Wi-Fi network name (asks for Location permission)",
    ),
    ("bajada de red por segundo", "network download per second"),
    ("subida de red por segundo", "network upload per second"),
    // S5 and S6: temperatures, fans and GPU (the bar template's help).
    ("temperatura de la CPU", "CPU temperature"),
    ("uso de la GPU", "GPU use"),
    // E4.6: the check boxes of "Liberar lo seguro".
    ("¿Qué quieres liberar?", "What do you want to free up?"),
    (
        "Lo que desmarques empezará desmarcado la próxima vez.",
        "Whatever you uncheck will start unchecked next time.",
    ),
    ("Nada marcado: no se liberará nada.", "Nothing checked: nothing will be freed."),
    ("Marcado: unos {}", "Checked: about {}"),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// A Rust string literal starting at `s[0] == '"'`: its value, and where
    /// it ends. Handles the escapes the app's texts use, `\` at the end of a
    /// line included.
    fn literal(s: &[char]) -> Option<(String, usize)> {
        let mut out = String::new();
        let mut i = 1;
        while i < s.len() {
            match s[i] {
                '"' => return Some((out, i + 1)),
                '\\' => {
                    i += 1;
                    match *s.get(i)? {
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        'r' => out.push('\r'),
                        '0' => out.push('\0'),
                        '\\' => out.push('\\'),
                        '"' => out.push('"'),
                        '\'' => out.push('\''),
                        '\n' => {
                            while s.get(i + 1).is_some_and(|c| c.is_whitespace()) {
                                i += 1;
                            }
                        }
                        'u' => {
                            let fin = i + s[i..].iter().position(|c| *c == '}')?;
                            let hex: String = s[i + 2..fin].iter().collect();
                            out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                            i = fin;
                        }
                        otro => panic!("escape \\{otro} not handled by the parity test"),
                    }
                }
                c => out.push(c),
            }
            i += 1;
        }
        None
    }

    /// Every literal passed to `t` or `tf` in `fuente`.
    fn claves_en(fuente: &str) -> Vec<String> {
        let s: Vec<char> = fuente.chars().collect();
        let mut claves = Vec::new();
        let ident = |c: char| c.is_alphanumeric() || c == '_';
        let mut i = 0;
        while i < s.len() {
            let largo = if s[i..].starts_with(&['t', '(']) {
                2
            } else if s[i..].starts_with(&['t', 'f', '(']) {
                3
            } else {
                i += 1;
                continue;
            };
            if i > 0 && ident(s[i - 1]) {
                i += 1;
                continue;
            }
            let mut j = i + largo;
            while s.get(j).is_some_and(|c| c.is_whitespace()) {
                j += 1;
            }
            if s.get(j) == Some(&'"') {
                let (clave, fin) = literal(&s[j..]).expect("unterminated literal");
                claves.push(clave);
                i = j + fin;
            } else {
                i += 1;
            }
        }
        claves
    }

    /// The app's source files: this file's folder and its subfolders (a
    /// module such as `actualizar/logica.rs`). `file!()` is relative to the
    /// package, or absolute when a harness pulls the file in by path.
    fn fuentes() -> Vec<(String, String)> {
        let aqui = std::path::Path::new(file!());
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(aqui.parent().unwrap());
        let mut v = Vec::new();
        let mut pendientes = vec![dir.clone()];
        while let Some(d) = pendientes.pop() {
            for p in std::fs::read_dir(&d)
                .unwrap()
                .filter_map(|e| e.ok())
                .map(|e| e.path())
            {
                if p.is_dir() {
                    pendientes.push(p);
                } else if p.extension().is_some_and(|x| x == "rs")
                    && p != dir.join(aqui.file_name().unwrap())
                {
                    let nombre = p.strip_prefix(&dir).unwrap().to_string_lossy().into_owned();
                    v.push((nombre, std::fs::read_to_string(&p).unwrap()));
                }
            }
        }
        v.sort();
        v
    }

    fn huecos(s: &str) -> usize {
        s.matches("{}").count()
    }

    #[test]
    fn cada_texto_de_la_app_tiene_su_ingles() {
        let fuentes = fuentes();
        assert!(
            fuentes.iter().any(|(n, _)| n == "lib.rs"),
            "the parity test did not find the sources"
        );
        let mut faltan = Vec::new();
        let mut vistas = 0;
        for (nombre, fuente) in &fuentes {
            for clave in claves_en(fuente) {
                vistas += 1;
                if !tiene_ingles(&clave) {
                    faltan.push(format!("{nombre}: {clave:?}"));
                }
            }
        }
        assert!(
            vistas > 100,
            "only {vistas} texts found: is the scanner broken?"
        );
        assert!(faltan.is_empty(), "no English for:\n{}", faltan.join("\n"));
    }

    #[test]
    fn cada_traduccion_tiene_los_mismos_huecos() {
        let malas: Vec<_> = EN
            .iter()
            .filter(|(es, en)| huecos(es) != huecos(en))
            .collect();
        assert!(malas.is_empty(), "{malas:?}");
    }

    #[test]
    fn ninguna_clave_se_repite() {
        let mut vistas = std::collections::HashSet::new();
        let repetidas: Vec<_> = EN.iter().filter(|(es, _)| !vistas.insert(*es)).collect();
        assert!(repetidas.is_empty(), "{repetidas:?}");
    }

    #[test]
    fn ninguna_traduccion_esta_vacia() {
        assert!(EN.iter().all(|(_, en)| !en.trim().is_empty()));
    }

    #[test]
    fn el_escaner_ve_las_formas_que_usa_la_app() {
        let fuente = concat!(
            "let a = t(\"Uno\");\n",
            "let b = textos::tf(\n    \"Dos {} y \\\n     tres\",\n    &[&x],\n);\n",
            "item.set_text(\"no\");\n",
            "let c = tf(\"«{}» \\u{2713}\\n\", &[&y]);\n",
        );
        assert_eq!(
            claves_en(fuente),
            vec!["Uno", "Dos {} y tres", "«{}» \u{2713}\n"]
        );
    }

    #[test]
    fn en_espanol_todo_queda_igual() {
        assert_eq!(traducir("Ajustes", Idioma::Es), "Ajustes");
        assert_eq!(
            traducir("una clave sin entrada", Idioma::Es),
            "una clave sin entrada"
        );
        assert_eq!(
            traducir_con("Liberados {}", Idioma::Es, &[&"3 GB"]),
            "Liberados 3 GB"
        );
    }

    #[test]
    fn algunas_traducciones() {
        assert_eq!(traducir("Ajustes", Idioma::En), "Settings");
        assert_eq!(
            traducir("Salir de Disk Use Analyzer", Idioma::En),
            "Quit Disk Use Analyzer"
        );
        assert_eq!(
            traducir("Abrir analizador completo", Idioma::En),
            "Open Full Analyzer"
        );
        assert_eq!(
            traducir_con("Liberados {}", Idioma::En, &[&"3 GB"]),
            "Freed 3 GB"
        );
        assert_eq!(
            traducir_con("{} libres de {}", Idioma::En, &[&"2 GB", &"8 GB"]),
            "2 GB free of 8 GB"
        );
    }

    #[test]
    fn sin_entrada_queda_el_espanol() {
        assert_eq!(
            traducir("una clave sin entrada", Idioma::En),
            "una clave sin entrada"
        );
    }

    #[test]
    fn rellenar_por_orden_y_sin_romperse() {
        assert_eq!(rellenar("{} de {}", &[&1, &"dos"]), "1 de dos");
        assert_eq!(rellenar("{} y {}", &[&1]), "1 y {}");
        assert_eq!(rellenar("sin huecos", &[&1]), "sin huecos");
        assert_eq!(rellenar("{}", &[]), "{}");
    }

    #[test]
    fn el_separador_decimal_sigue_al_idioma() {
        assert_eq!(decimal_en("13.5 GB".into(), Idioma::Es), "13,5 GB");
        assert_eq!(decimal_en("13.5 GB".into(), Idioma::En), "13.5 GB");
    }

    #[test]
    fn el_idioma_sale_del_primero_preferido() {
        assert_eq!(idioma_de(&["es-MX", "en-US"]), Idioma::Es);
        assert_eq!(idioma_de(&["es"]), Idioma::Es);
        assert_eq!(idioma_de(&["es_ES.UTF-8"]), Idioma::Es);
        assert_eq!(idioma_de(&["en-GB", "es-ES"]), Idioma::En);
        assert_eq!(idioma_de(&["fr-FR"]), Idioma::En);
        assert_eq!(idioma_de(&["C"]), Idioma::En);
        assert_eq!(idioma_de::<&str>(&[]), Idioma::Es);
    }

    #[test]
    fn el_idioma_por_defecto_es_el_espanol() {
        // Never set by any test: see the module's comment.
        assert_eq!(actual(), Idioma::Es);
    }
}
