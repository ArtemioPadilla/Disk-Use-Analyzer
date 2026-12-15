//! Every mounted volume the Finder would show: boot, internal, external,
//! network and disk images.
//!
//! - **Which.** `getmntinfo(MNT_NOWAIT)`, minus what carries
//!   `MNT_DONTBROWSE` (APFS system volumes) and `devfs`, `autofs`, `nullfs`.
//! - **Network.** `MNT_NOWAIT` returns cached figures. Network volumes are
//!   refreshed with `statfs` on a thread of their own, capped at 2 s; one
//!   that does not answer is shown as such and is not asked again until its
//!   last call returns, so a dead server never piles up threads.
//! - **Cost.** One `getmntinfo` plus a DiskArbitration description per local
//!   volume: well under a millisecond each, so the reader runs every 5 s,
//!   which is how long a plugged-in disk may take to appear.
//!
//! The mount path never reaches the panel: volumes travel by an opaque id.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use crate::categorias::tamano;
pub use crate::estado_panel::TipoVolumen;
use crate::estado_panel::{accion_panel, id_panel, VolumenPanel};
use crate::muestreo::{Demanda, Lector, Muestra};
use crate::textos::{t, tf};
use crate::vista::{self, AccionVista, FilaVista, Foto, GrupoVista};

/// Flags of `statfs.f_flags` on macOS (`sys/mount.h`), copied so the pure
/// part compiles anywhere.
pub const MNT_RDONLY: u32 = 0x0000_0001;
pub const MNT_LOCAL: u32 = 0x0000_1000;
pub const MNT_DONTBROWSE: u32 = 0x0010_0000;

const FS_OCULTOS: [&str; 3] = ["devfs", "autofs", "nullfs"];
const FS_RED: [&str; 5] = ["smbfs", "nfs", "afpfs", "webdav", "cifs"];

/// How long a network volume gets to answer `statfs`.
pub const ESPERA_RED: Duration = Duration::from_secs(2);
pub const INTERVALO: Duration = Duration::from_secs(5);

/// What DiskArbitration says about a volume. Every field is optional: a
/// network share or a FUSE mount has none of them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Descripcion {
    pub nombre: Option<String>,
    pub uuid: Option<String>,
    pub interno: Option<bool>,
    pub expulsable: Option<bool>,
    pub extraible: Option<bool>,
    pub red: Option<bool>,
    pub protocolo: Option<String>,
    pub modelo: Option<String>,
    pub cifrado: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Volumen {
    /// Volume UUID when DiskArbitration gives one, else the mount path.
    pub id: String,
    /// Never sent to the panel.
    pub montaje: PathBuf,
    pub nombre: String,
    pub bsd: Option<String>,
    pub fs: String,
    pub total: u64,
    pub libre: u64,
    pub tipo: TipoVolumen,
    pub expulsable: bool,
    pub cifrado: Option<bool>,
    pub protocolo: Option<String>,
    pub modelo: Option<String>,
    /// A network volume that did not answer: its figures are stale.
    pub sin_respuesta: bool,
}

/// Whether a mount is one the Finder would list.
pub fn se_muestra(fs: &str, flags: u32, montaje: &Path) -> bool {
    if montaje == Path::new("/") {
        return true;
    }
    flags & MNT_DONTBROWSE == 0
        && !FS_OCULTOS.contains(&fs)
        // Belt and braces: APFS's system volumes all live here.
        && !montaje.starts_with("/System/Volumes")
        && !montaje.starts_with("/private/var/vm")
}

pub fn es_red(fs: &str, flags: u32) -> bool {
    FS_RED.contains(&fs) || flags & MNT_LOCAL == 0
}

pub fn clasificar(fs: &str, flags: u32, montaje: &Path, desc: &Descripcion) -> TipoVolumen {
    if montaje == Path::new("/") {
        return TipoVolumen::Arranque;
    }
    if es_red(fs, flags) || desc.red == Some(true) {
        return TipoVolumen::Red;
    }
    let imagen = |s: &Option<String>| s.as_deref().is_some_and(|s| s.contains("Disk Image"));
    if imagen(&desc.protocolo) || imagen(&desc.modelo) {
        return TipoVolumen::Imagen;
    }
    match desc.interno {
        Some(true) => TipoVolumen::Interno,
        Some(false) => TipoVolumen::Externo,
        None if montaje.starts_with("/Volumes") => TipoVolumen::Externo,
        None => TipoVolumen::Interno,
    }
}

fn orden(t: &TipoVolumen) -> u8 {
    match t {
        TipoVolumen::Arranque => 0,
        TipoVolumen::Interno => 1,
        TipoVolumen::Externo => 2,
        TipoVolumen::Imagen => 3,
        TipoVolumen::Red => 4,
    }
}

/// What the user chose to see, boot volume first, then by kind and name.
/// The boot volume is always shown: it is the one the ring is about.
pub fn visibles<'a>(todos: &'a [Volumen], ocultos: &[String], externos: bool) -> Vec<&'a Volumen> {
    let mut v: Vec<&Volumen> = todos
        .iter()
        .filter(|v| {
            v.tipo == TipoVolumen::Arranque
                || (!ocultos.contains(&v.id)
                    && (externos || matches!(v.tipo, TipoVolumen::Interno)))
        })
        .collect();
    v.sort_by(|a, b| {
        orden(&a.tipo)
            .cmp(&orden(&b.tipo))
            .then_with(|| a.nombre.to_lowercase().cmp(&b.nombre.to_lowercase()))
    });
    v
}

/// The name shown: DiskArbitration's, else the mount point's last part.
pub fn nombre_de(desc: &Descripcion, montaje: &Path) -> String {
    desc.nombre
        .clone()
        .filter(|n| !n.is_empty())
        .or_else(|| {
            montaje
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| t("Disco").to_string())
}

/// `/dev/disk3s1` → `disk3s1`.
pub fn bsd_de(origen: &str) -> Option<String> {
    origen
        .strip_prefix("/dev/")
        .filter(|b| b.starts_with("disk"))
        .map(str::to_string)
}

/// The menu ids of a volume. They carry the volume id (a UUID, or a mount
/// path for volumes without one); the panel only ever sees their hash.
pub const PREFIJO: &str = "vol:";
pub fn id_abrir(v: &Volumen) -> String {
    format!("{PREFIJO}abrir:{}", v.id)
}
pub fn id_analizar(v: &Volumen) -> String {
    format!("{PREFIJO}analizar:{}", v.id)
}
pub fn id_expulsar(v: &Volumen) -> String {
    format!("{PREFIJO}expulsar:{}", v.id)
}
pub fn id_mostrar(v: &Volumen) -> String {
    format!("{PREFIJO}mostrar:{}", v.id)
}
pub fn id_barra(v: &Volumen) -> String {
    format!("{PREFIJO}barra:{}", v.id)
}
pub const ID_EXTERNOS: &str = "vol:externos";
pub const ID_BARRA_ARRANQUE: &str = "vol:barra:";

/// What a `vol:` menu id asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Pedido<'a> {
    Abrir(&'a Volumen),
    Analizar(&'a Volumen),
    Expulsar(&'a Volumen),
    Mostrar(&'a str),
    Barra(Option<&'a str>),
    Externos,
}

/// Resolves a menu id against the volumes there are now. An unknown volume
/// resolves to nothing: a disk unplugged between the menu opening and the
/// click must not run anything.
pub fn resolver<'a>(id: &'a str, todos: &'a [Volumen]) -> Option<Pedido<'a>> {
    let resto = id.strip_prefix(PREFIJO)?;
    if id == ID_EXTERNOS {
        return Some(Pedido::Externos);
    }
    let (accion, vol) = resto.split_once(':')?;
    let buscar = || todos.iter().find(|v| v.id == vol);
    match accion {
        "abrir" => buscar().map(Pedido::Abrir),
        "analizar" => buscar().map(Pedido::Analizar),
        "expulsar" => buscar().filter(|v| v.expulsable).map(Pedido::Expulsar),
        // Hiding works for volumes not plugged in right now too.
        "mostrar" if !vol.is_empty() => Some(Pedido::Mostrar(vol)),
        "barra" if vol.is_empty() => Some(Pedido::Barra(None)),
        "barra" => buscar().map(|v| Pedido::Barra(Some(&v.id))),
        _ => None,
    }
}

/// Volume preferences, in `volumenes.json` beside `ajustes.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AjustesVolumenes {
    /// Show external disks, images and network volumes.
    pub externos: bool,
    /// Ids of volumes the user hid.
    pub ocultos: Vec<String>,
    /// The volume the ring shows; None = the boot volume.
    pub barra: Option<String>,
    /// Volumes seen before, with their names, so Ajustes can list them
    /// while unplugged. Id → name.
    pub vistos: Vec<(String, String)>,
}

impl Default for AjustesVolumenes {
    fn default() -> Self {
        Self {
            externos: true,
            ocultos: Vec::new(),
            barra: None,
            vistos: Vec::new(),
        }
    }
}

const FICHERO: &str = "volumenes.json";
/// Enough to remember the disks of a desk; the oldest are forgotten first.
const VISTOS_MAXIMO: usize = 20;

impl AjustesVolumenes {
    pub fn cargar(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join(FICHERO))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn guardar(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!("{FICHERO}.tmp"));
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, dir.join(FICHERO))
    }

    /// Notes the volumes seen now. Returns whether anything changed.
    pub fn recordar(&mut self, todos: &[Volumen]) -> bool {
        let mut cambio = false;
        for v in todos.iter().filter(|v| v.tipo != TipoVolumen::Arranque) {
            match self.vistos.iter_mut().find(|(id, _)| *id == v.id) {
                Some((_, n)) if *n == v.nombre => {}
                Some((_, n)) => {
                    *n = v.nombre.clone();
                    cambio = true;
                }
                None => {
                    self.vistos.push((v.id.clone(), v.nombre.clone()));
                    cambio = true;
                }
            }
        }
        while self.vistos.len() > VISTOS_MAXIMO {
            self.vistos.remove(0);
            cambio = true;
        }
        cambio
    }

    pub fn alternar_oculto(&mut self, id: &str) {
        if let Some(i) = self.ocultos.iter().position(|o| o == id) {
            self.ocultos.remove(i);
        } else {
            self.ocultos.push(id.to_string());
        }
    }
}

/// The actions a volume offers, for the menu and for the panel: the same ids
/// in both, so the panel can only ask for what the menu offers.
pub fn acciones(v: &Volumen, hay_motor: bool) -> Vec<FilaVista> {
    let mut f = vec![
        vista::accion(&id_abrir(v), t("Abrir en Finder"), true),
        vista::accion(&id_analizar(v), t("Analizar"), hay_motor),
    ];
    if v.expulsable {
        f.push(vista::accion(&id_expulsar(v), t("Expulsar…"), true));
    }
    f
}

/// What the volume rows of the menu and the panel's group hold, in order.
pub fn grupo(visibles: &[&Volumen], hay_motor: bool) -> GrupoVista {
    let mut filas = Vec::new();
    for (i, v) in visibles.iter().enumerate() {
        if i > 0 {
            filas.push(FilaVista::Separador);
        }
        filas.push(FilaVista::Texto(format!(
            "{}\t{}",
            v.nombre,
            texto_libre(v)
        )));
        filas.extend(acciones(v, hay_motor));
    }
    GrupoVista {
        titulo: t("Volúmenes").into(),
        filas,
        ..GrupoVista::default()
    }
}

pub fn texto_libre(v: &Volumen) -> String {
    if v.sin_respuesta {
        t("sin respuesta").into()
    } else {
        tf("{} libres de {}", &[&tamano(v.libre), &tamano(v.total)])
    }
}

/// The panel's volume cards. Actions come from the registry, so a button
/// exists only while the menu offers it; analyzing waits for a running scan.
/// `disco` gives the panel id of the physical disk a volume lives on
/// (`actividad::disco_de_volumen`), so the panel can tie it to Actividad.
pub fn panel(
    visibles: &[&Volumen],
    foto: &Foto,
    disco: &dyn Fn(&Volumen) -> Option<String>,
) -> Vec<VolumenPanel> {
    let registradas: Vec<&AccionVista> = foto
        .grupos
        .get(vista::grupo::VOLUMENES)
        .map(|g| {
            g.filas
                .iter()
                .filter_map(|f| match f {
                    FilaVista::Accion(a) => Some(a),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    visibles
        .iter()
        .map(|v| {
            let acciones = [id_abrir(v), id_analizar(v), id_expulsar(v)]
                .iter()
                .filter_map(|id| registradas.iter().find(|a| a.id == *id))
                .map(|a| {
                    let mut p = accion_panel(a);
                    if a.id.starts_with("vol:analizar:") && foto.analisis.analizando {
                        p.habilitada = false;
                    }
                    p
                })
                .collect();
            VolumenPanel {
                id: id_panel(&format!("{PREFIJO}{}", v.id)),
                nombre: v.nombre.clone(),
                tipo: v.tipo.clone(),
                fs: v.fs.clone(),
                total: v.total,
                libre: v.libre,
                cifrado: v.cifrado,
                protocolo: v.protocolo.clone(),
                modelo: v.modelo.clone(),
                disco: disco(v),
                sin_respuesta: v.sin_respuesta,
                acciones,
            }
        })
        .collect()
}

/// What decides whether the menu has to be rebuilt: the set of volumes and
/// their buttons, not their free space, which moves every tick.
pub fn firma(visibles: &[&Volumen]) -> String {
    visibles
        .iter()
        .map(|v| format!("{}|{}|{}|{}", v.id, v.nombre, v.expulsable, v.sin_respuesta))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Reads the volume list every 5 s.
pub struct LectorVolumenes {
    pub leer: fn() -> Vec<Volumen>,
}

impl Lector for LectorVolumenes {
    fn nombre(&self) -> &'static str {
        "volumenes"
    }
    fn intervalo(&self, _: &Demanda) -> Duration {
        INTERVALO
    }
    fn leer(&mut self) -> Option<Muestra> {
        Some(Muestra::Volumenes((self.leer)()))
    }
}

/// The ring's figures for a volume other than the boot one.
pub fn como_uso(v: &Volumen) -> crate::disk::DiskUsage {
    let usado = v.total.saturating_sub(v.libre);
    crate::disk::DiskUsage {
        total: v.total,
        used: usado,
        available: v.libre,
        purgeable: 0,
        percent: if v.total > 0 {
            usado as f64 / v.total as f64 * 100.0
        } else {
            0.0
        },
    }
}

/// Network mounts whose last `statfs` has not returned yet.
static COLGADOS: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// `statfs` on a thread, with a cap. Returns (total, free) or None when it
/// did not answer in time or failed.
fn statfs_con_tope(ruta: &Path, tope: Duration) -> Option<(u64, u64)> {
    {
        let mut c = COLGADOS.lock().unwrap();
        let c = c.get_or_insert_with(HashSet::new);
        if c.contains(ruta) {
            return None;
        }
        c.insert(ruta.to_path_buf());
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let r = ruta.to_path_buf();
    let lanzado = std::thread::Builder::new()
        .name("statfs-red".into())
        .spawn(move || {
            let cifras = statfs_de(&r);
            if let Some(c) = COLGADOS.lock().unwrap().as_mut() {
                c.remove(&r);
            }
            let _ = tx.send(cifras);
        });
    if lanzado.is_err() {
        if let Some(c) = COLGADOS.lock().unwrap().as_mut() {
            c.remove(ruta);
        }
        return None;
    }
    rx.recv_timeout(tope).ok().flatten()
}

fn statfs_de(ruta: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(ruta.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    #[allow(clippy::unnecessary_cast)]
    let bloque = s.f_bsize as u64;
    #[allow(clippy::unnecessary_cast)]
    Some((s.f_blocks as u64 * bloque, s.f_bavail as u64 * bloque))
}

/// The raw mount list. Only macOS has `getmntinfo` with these fields.
#[derive(Debug, Clone)]
pub struct Montaje {
    pub montaje: PathBuf,
    pub origen: String,
    pub fs: String,
    pub flags: u32,
    pub total: u64,
    pub libre: u64,
}

/// Builds the volumes from the mount list and a description per BSD name.
/// Pure apart from the network refresh, which `refrescar_red` lets tests
/// replace.
pub fn armar(
    montajes: &[Montaje],
    describir: impl Fn(&str) -> Descripcion,
    refrescar_red: impl Fn(&Path) -> Option<(u64, u64)>,
) -> Vec<Volumen> {
    let mut vistos = HashSet::new();
    montajes
        .iter()
        .filter(|m| se_muestra(&m.fs, m.flags, &m.montaje))
        .filter(|m| vistos.insert(m.montaje.clone()))
        .map(|m| {
            let bsd = bsd_de(&m.origen);
            let desc = bsd.as_deref().map(&describir).unwrap_or_default();
            let tipo = clasificar(&m.fs, m.flags, &m.montaje, &desc);
            let (mut total, mut libre, mut sin_respuesta) = (m.total, m.libre, false);
            if tipo == TipoVolumen::Red {
                match refrescar_red(&m.montaje) {
                    Some((t, l)) => (total, libre) = (t, l),
                    None => sin_respuesta = true,
                }
            }
            Volumen {
                id: desc
                    .uuid
                    .clone()
                    .unwrap_or_else(|| m.montaje.to_string_lossy().into_owned()),
                nombre: nombre_de(&desc, &m.montaje),
                montaje: m.montaje.clone(),
                bsd,
                fs: m.fs.clone(),
                total,
                libre,
                expulsable: tipo != TipoVolumen::Arranque
                    && (desc.expulsable == Some(true)
                        || desc.extraible == Some(true)
                        || matches!(
                            tipo,
                            TipoVolumen::Externo | TipoVolumen::Imagen | TipoVolumen::Red
                        )),
                tipo,
                cifrado: desc.cifrado,
                protocolo: desc.protocolo,
                modelo: desc.modelo,
                sin_respuesta,
            }
        })
        .collect()
}

/// Every volume the Finder would list, now.
pub fn listar() -> Vec<Volumen> {
    #[cfg(target_os = "macos")]
    {
        let da = mac::Sesion::nueva();
        armar(
            &mac::montajes(),
            |bsd| da.as_ref().map(|s| s.describir(bsd)).unwrap_or_default(),
            |ruta| statfs_con_tope(ruta, ESPERA_RED),
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = statfs_con_tope;
        Vec::new()
    }
}

/// Unmounts and ejects through the Finder's own call. The error is macOS's
/// message, to show as is.
#[cfg(target_os = "macos")]
pub fn expulsar(montaje: &Path) -> Result<(), String> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSString, NSURL};
    let ruta = NSString::from_str(&montaje.to_string_lossy());
    let url = NSURL::fileURLWithPath(&ruta);
    let ws = NSWorkspace::sharedWorkspace();
    ws.unmountAndEjectDeviceAtURL_error(&url)
        .map_err(|e| e.localizedDescription().to_string())
}

#[cfg(target_os = "macos")]
mod mac {
    use super::{Descripcion, Montaje};
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::path::PathBuf;

    type CFTypeRef = *const c_void;
    type CFAllocatorRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFTypeID = usize;
    const UTF8: u32 = 0x0800_0100;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: CFTypeRef);
        fn CFGetTypeID(cf: CFTypeRef) -> CFTypeID;
        fn CFStringGetTypeID() -> CFTypeID;
        fn CFBooleanGetTypeID() -> CFTypeID;
        fn CFUUIDGetTypeID() -> CFTypeID;
        fn CFBooleanGetValue(b: CFTypeRef) -> u8;
        fn CFStringCreateWithCString(a: CFAllocatorRef, s: *const c_char, enc: u32) -> CFStringRef;
        fn CFStringGetCString(s: CFStringRef, buf: *mut c_char, len: isize, enc: u32) -> u8;
        fn CFUUIDCreateString(a: CFAllocatorRef, uuid: CFTypeRef) -> CFStringRef;
        fn CFDictionaryGetValue(d: CFDictionaryRef, key: *const c_void) -> *const c_void;
    }

    #[link(name = "DiskArbitration", kind = "framework")]
    extern "C" {
        fn DASessionCreate(a: CFAllocatorRef) -> CFTypeRef;
        fn DADiskCreateFromBSDName(
            a: CFAllocatorRef,
            s: CFTypeRef,
            name: *const c_char,
        ) -> CFTypeRef;
        fn DADiskCopyDescription(d: CFTypeRef) -> CFDictionaryRef;
    }

    /// Releases a Core Foundation object on every path out.
    struct Cf(CFTypeRef);
    impl Drop for Cf {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) }
            }
        }
    }

    fn cadena(s: CFStringRef) -> Option<String> {
        let mut buf = vec![0 as c_char; 1024];
        let ok = unsafe { CFStringGetCString(s, buf.as_mut_ptr(), buf.len() as isize, UTF8) };
        (ok != 0).then(|| {
            unsafe { CStr::from_ptr(buf.as_ptr()) }
                .to_string_lossy()
                .into_owned()
        })
    }

    /// The description keys, by their string values so no symbol needs to
    /// exist on older systems.
    fn valor(d: CFDictionaryRef, clave: &str) -> Option<CFTypeRef> {
        let c = CString::new(clave).ok()?;
        let k = Cf(unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), UTF8) });
        if k.0.is_null() {
            return None;
        }
        let v = unsafe { CFDictionaryGetValue(d, k.0) };
        (!v.is_null()).then_some(v)
    }

    fn texto(d: CFDictionaryRef, clave: &str) -> Option<String> {
        let v = valor(d, clave)?;
        unsafe {
            if CFGetTypeID(v) == CFStringGetTypeID() {
                cadena(v)
            } else if CFGetTypeID(v) == CFUUIDGetTypeID() {
                let s = Cf(CFUUIDCreateString(std::ptr::null(), v));
                (!s.0.is_null()).then(|| cadena(s.0)).flatten()
            } else {
                None
            }
        }
    }

    fn si_no(d: CFDictionaryRef, clave: &str) -> Option<bool> {
        let v = valor(d, clave)?;
        unsafe { (CFGetTypeID(v) == CFBooleanGetTypeID()).then(|| CFBooleanGetValue(v) != 0) }
    }

    pub struct Sesion(Cf);

    impl Sesion {
        pub fn nueva() -> Option<Sesion> {
            let s = unsafe { DASessionCreate(std::ptr::null()) };
            (!s.is_null()).then(|| Sesion(Cf(s)))
        }

        pub fn describir(&self, bsd: &str) -> Descripcion {
            let Ok(nombre) = CString::new(bsd) else {
                return Descripcion::default();
            };
            let disco = Cf(unsafe {
                DADiskCreateFromBSDName(std::ptr::null(), self.0 .0, nombre.as_ptr())
            });
            if disco.0.is_null() {
                return Descripcion::default();
            }
            let d = Cf(unsafe { DADiskCopyDescription(disco.0) });
            if d.0.is_null() {
                return Descripcion::default();
            }
            Descripcion {
                nombre: texto(d.0, "DAVolumeName"),
                uuid: texto(d.0, "DAVolumeUUID").or_else(|| texto(d.0, "DAMediaUUID")),
                interno: si_no(d.0, "DADeviceInternal"),
                expulsable: si_no(d.0, "DAMediaEjectable"),
                extraible: si_no(d.0, "DAMediaRemovable"),
                red: si_no(d.0, "DAVolumeNetwork"),
                protocolo: texto(d.0, "DADeviceProtocol"),
                modelo: texto(d.0, "DADeviceModel").map(|m| m.trim().to_string()),
                cifrado: si_no(d.0, "DAMediaEncrypted"),
            }
        }
    }

    pub fn montajes() -> Vec<Montaje> {
        let mut lista: *mut libc::statfs = std::ptr::null_mut();
        let n = unsafe { libc::getmntinfo(&mut lista, libc::MNT_NOWAIT) };
        if n <= 0 || lista.is_null() {
            return Vec::new();
        }
        // getmntinfo's buffer belongs to libc and is reused by the next call.
        let todos = unsafe { std::slice::from_raw_parts(lista, n as usize) };
        let c = |b: &[c_char]| {
            unsafe { CStr::from_ptr(b.as_ptr()) }
                .to_string_lossy()
                .into_owned()
        };
        todos
            .iter()
            .map(|s| {
                let bloque = u64::from(s.f_bsize);
                Montaje {
                    montaje: PathBuf::from(c(&s.f_mntonname)),
                    origen: c(&s.f_mntfromname),
                    fs: c(&s.f_fstypename),
                    flags: s.f_flags,
                    total: s.f_blocks.saturating_mul(bloque),
                    libre: s.f_bavail.saturating_mul(bloque),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(montaje: &str, origen: &str, fs: &str, flags: u32) -> Montaje {
        Montaje {
            montaje: PathBuf::from(montaje),
            origen: origen.into(),
            fs: fs.into(),
            flags,
            total: 100,
            libre: 40,
        }
    }

    fn desc(interno: Option<bool>, uuid: &str, nombre: &str) -> Descripcion {
        Descripcion {
            nombre: Some(nombre.into()),
            uuid: Some(uuid.into()),
            interno,
            ..Descripcion::default()
        }
    }

    #[test]
    fn se_omite_lo_que_el_finder_no_ensena() {
        assert!(se_muestra("apfs", MNT_LOCAL, Path::new("/")));
        assert!(!se_muestra(
            "apfs",
            MNT_LOCAL | MNT_DONTBROWSE,
            Path::new("/System/Volumes/VM")
        ));
        assert!(!se_muestra(
            "apfs",
            MNT_LOCAL,
            Path::new("/System/Volumes/Data")
        ));
        assert!(!se_muestra("devfs", MNT_LOCAL, Path::new("/dev")));
        assert!(!se_muestra("autofs", 0, Path::new("/net")));
        assert!(se_muestra("msdos", MNT_LOCAL, Path::new("/Volumes/USB")));
        // The boot volume is shown even if it carries DONTBROWSE.
        assert!(se_muestra(
            "apfs",
            MNT_LOCAL | MNT_DONTBROWSE,
            Path::new("/")
        ));
    }

    #[test]
    fn clasifica_cada_tipo() {
        let d = Descripcion::default();
        assert_eq!(
            clasificar("apfs", MNT_LOCAL, Path::new("/"), &d),
            TipoVolumen::Arranque
        );
        assert_eq!(
            clasificar("smbfs", 0, Path::new("/Volumes/Share"), &d),
            TipoVolumen::Red
        );
        assert_eq!(
            clasificar("nfs", MNT_LOCAL, Path::new("/Volumes/N"), &d),
            TipoVolumen::Red
        );
        let imagen = Descripcion {
            protocolo: Some("Disk Image".into()),
            interno: Some(false),
            ..d.clone()
        };
        assert_eq!(
            clasificar("apfs", MNT_LOCAL, Path::new("/Volumes/Inst"), &imagen),
            TipoVolumen::Imagen
        );
        let usb = Descripcion {
            interno: Some(false),
            protocolo: Some("USB".into()),
            ..d.clone()
        };
        assert_eq!(
            clasificar("exfat", MNT_LOCAL, Path::new("/Volumes/USB"), &usb),
            TipoVolumen::Externo
        );
        let interno = Descripcion {
            interno: Some(true),
            ..d.clone()
        };
        assert_eq!(
            clasificar("apfs", MNT_LOCAL, Path::new("/Volumes/Datos"), &interno),
            TipoVolumen::Interno
        );
        assert_eq!(
            clasificar("apfs", MNT_LOCAL, Path::new("/Volumes/X"), &d),
            TipoVolumen::Externo
        );
    }

    #[test]
    fn armar_usa_el_uuid_y_refresca_la_red() {
        let montajes = vec![
            m("/", "/dev/disk3s1s1", "apfs", MNT_LOCAL | MNT_RDONLY),
            m(
                "/System/Volumes/Data",
                "/dev/disk3s5",
                "apfs",
                MNT_LOCAL | MNT_DONTBROWSE,
            ),
            m("/Volumes/USB", "/dev/disk5s1", "exfat", MNT_LOCAL),
            m("/Volumes/Compartido", "//u@servidor/c", "smbfs", 0),
            m("/Volumes/Caido", "//u@otro/c", "smbfs", 0),
        ];
        let v = armar(
            &montajes,
            |bsd| match bsd {
                "disk3s1s1" => desc(Some(true), "UUID-A", "Macintosh HD"),
                "disk5s1" => desc(Some(false), "UUID-B", "USB"),
                _ => Descripcion::default(),
            },
            |ruta| (ruta == Path::new("/Volumes/Compartido")).then_some((1000, 500)),
        );
        assert_eq!(v.len(), 4);
        assert_eq!(
            (v[0].id.as_str(), v[0].tipo.clone()),
            ("UUID-A", TipoVolumen::Arranque)
        );
        assert!(!v[0].expulsable);
        assert_eq!(
            (v[1].nombre.as_str(), v[1].tipo.clone(), v[1].expulsable),
            ("USB", TipoVolumen::Externo, true)
        );
        assert_eq!(
            (v[2].total, v[2].libre, v[2].sin_respuesta),
            (1000, 500, false)
        );
        assert_eq!(v[2].id, "/Volumes/Compartido", "no UUID: the mount path");
        assert_eq!(v[2].nombre, "Compartido");
        assert!(v[3].sin_respuesta);
        assert_eq!((v[3].total, v[3].libre), (100, 40), "stale figures stay");
    }

    fn vol(id: &str, nombre: &str, tipo: TipoVolumen) -> Volumen {
        Volumen {
            id: id.into(),
            montaje: PathBuf::from(format!("/Volumes/{nombre}")),
            nombre: nombre.into(),
            bsd: None,
            fs: "apfs".into(),
            total: 10,
            libre: 5,
            expulsable: tipo != TipoVolumen::Arranque,
            tipo,
            cifrado: None,
            protocolo: None,
            modelo: None,
            sin_respuesta: false,
        }
    }

    #[test]
    fn visibles_ordena_y_filtra() {
        let todos = vec![
            vol("r", "red", TipoVolumen::Red),
            vol("u", "usb", TipoVolumen::Externo),
            vol("b", "Mac", TipoVolumen::Arranque),
            vol("i", "Datos", TipoVolumen::Interno),
            vol("a", "Archivo", TipoVolumen::Externo),
        ];
        let ids = |v: Vec<&Volumen>| v.iter().map(|v| v.id.clone()).collect::<Vec<_>>();
        assert_eq!(
            ids(visibles(&todos, &[], true)),
            vec!["b", "i", "a", "u", "r"]
        );
        assert_eq!(
            ids(visibles(&todos, &["u".into()], true)),
            vec!["b", "i", "a", "r"]
        );
        assert_eq!(ids(visibles(&todos, &[], false)), vec!["b", "i"]);
        // The boot volume cannot be hidden.
        assert_eq!(
            ids(visibles(&todos, &["b".into(), "i".into()], false)),
            vec!["b"]
        );
    }

    #[test]
    fn resolver_solo_lo_que_existe() {
        let mut todos = vec![
            vol("b", "Mac", TipoVolumen::Arranque),
            vol("u", "usb", TipoVolumen::Externo),
        ];
        assert_eq!(
            resolver(&id_analizar(&todos[1]), &todos),
            Some(Pedido::Analizar(&todos[1]))
        );
        assert_eq!(resolver("vol:analizar:desconocido", &todos), None);
        assert_eq!(
            resolver("vol:expulsar:b", &todos),
            None,
            "the boot volume is not ejectable"
        );
        assert_eq!(
            resolver("vol:mostrar:viejo", &todos),
            Some(Pedido::Mostrar("viejo"))
        );
        assert_eq!(
            resolver(ID_BARRA_ARRANQUE, &todos),
            Some(Pedido::Barra(None))
        );
        assert_eq!(
            resolver("vol:barra:u", &todos),
            Some(Pedido::Barra(Some("u")))
        );
        assert_eq!(resolver(ID_EXTERNOS, &todos), Some(Pedido::Externos));
        assert_eq!(resolver("otra:cosa", &todos), None);
        todos[1].expulsable = false;
        assert_eq!(resolver("vol:expulsar:u", &todos), None);
    }

    #[test]
    fn los_ajustes_recuerdan_y_se_guardan() {
        let mut a = AjustesVolumenes::default();
        assert!(a.externos);
        let todos = vec![
            vol("b", "Mac", TipoVolumen::Arranque),
            vol("u", "usb", TipoVolumen::Externo),
        ];
        assert!(a.recordar(&todos));
        assert!(!a.recordar(&todos));
        assert_eq!(a.vistos, vec![("u".to_string(), "usb".to_string())]);
        a.alternar_oculto("u");
        assert_eq!(a.ocultos, vec!["u"]);
        a.alternar_oculto("u");
        assert!(a.ocultos.is_empty());
        for i in 0..30 {
            a.recordar(&[vol(&format!("x{i}"), "x", TipoVolumen::Externo)]);
        }
        assert_eq!(a.vistos.len(), VISTOS_MAXIMO);

        let d = std::env::temp_dir().join(format!("volumenes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(AjustesVolumenes::cargar(&d), AjustesVolumenes::default());
        a.guardar(&d).unwrap();
        assert_eq!(AjustesVolumenes::cargar(&d), a);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn el_panel_solo_tiene_botones_registrados_y_sin_rutas() {
        let todos = vec![
            vol("b", "Mac", TipoVolumen::Arranque),
            vol("u", "usb", TipoVolumen::Externo),
        ];
        let vis = visibles(&todos, &[], true);
        let mut foto = Foto::default();
        assert!(
            panel(&vis, &foto, &|_| None)
                .iter()
                .all(|v| v.acciones.is_empty()),
            "nothing offered, no buttons"
        );
        foto.grupos
            .insert(vista::grupo::VOLUMENES.into(), grupo(&vis, true));
        let p = panel(&vis, &foto, &|_| None);
        assert_eq!(p[0].acciones.len(), 2, "the boot volume cannot be ejected");
        assert_eq!(p[1].acciones.len(), 3);
        assert!(p.iter().flat_map(|v| &v.acciones).all(|a| a.habilitada));
        foto.analisis.analizando = true;
        let p = panel(&vis, &foto, &|_| None);
        assert!(
            !p[1].acciones[1].habilitada,
            "no second scan while one runs"
        );
        let json = serde_json::to_value(&p).unwrap();
        assert!(
            crate::estado_panel::rutas_o_comandos(&json).is_empty(),
            "{json}"
        );
        // Every panel id resolves to a menu id that is offered.
        for a in p.iter().flat_map(|v| &v.acciones) {
            assert!(vista::resolver(&foto, &a.id).is_some());
        }
    }

    #[test]
    fn la_firma_ignora_el_espacio_libre() {
        let mut todos = vec![vol("u", "usb", TipoVolumen::Externo)];
        let a = firma(&visibles(&todos, &[], true));
        todos[0].libre = 1;
        assert_eq!(a, firma(&visibles(&todos, &[], true)));
        todos[0].sin_respuesta = true;
        assert_ne!(a, firma(&visibles(&todos, &[], true)));
    }

    #[test]
    fn bsd_desde_el_origen() {
        assert_eq!(bsd_de("/dev/disk3s1s1").as_deref(), Some("disk3s1s1"));
        assert_eq!(bsd_de("//u@servidor/c"), None);
        assert_eq!(bsd_de("map auto_home"), None);
    }

    #[test]
    fn statfs_con_tope_responde_en_local() {
        let (total, libre) = statfs_con_tope(Path::new("/"), ESPERA_RED).unwrap();
        assert!(total >= libre && total > 0);
        assert!(statfs_con_tope(Path::new("/no/existe/de/verdad"), ESPERA_RED).is_none());
    }
}
