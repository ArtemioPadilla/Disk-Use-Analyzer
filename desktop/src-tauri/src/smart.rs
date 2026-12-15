//! Health of the boot disk, from its NVMe "SMART / Health Information" log.
//!
//! Two halves, as every reader of the app: `interpretar` and `veredicto` are
//! pure and tested here with synthetic logs on any machine; `leer` is the thin
//! macOS part that asks IOKit for the 512-byte log and hands it over.
//!
//! Cost: one read walks a handful of registry parents, opens the NVMe SMART
//! user client and asks the controller for one log page — a few milliseconds
//! at most, no disk I/O. The figures it reports move over weeks, so the
//! reader runs at start and every 30 minutes (`muestreo::INTERVALO_SALUD`).
//!
//! No failure here may take the tray down: every IOKit or COM call that fails
//! makes `leer` return `None` ("this disk does not report its health"), every
//! object is released by a guard on every path, and nothing panics.

use crate::textos::t;

/// The NVMe "SMART / Health Information" log page (log identifier 02h), as
/// the controller returns it: 512 bytes, multi-byte fields little-endian.
///
/// Every field is a byte array so the layout has no padding to get wrong;
/// `interpretar` reads the bytes at the offsets of these fields.
#[repr(C, align(4))]
#[derive(Clone, Copy)]
pub struct NvmeSmartLog {
    /// Bit field of active warnings (see `AvisosNvme`).
    pub critical_warning: u8,
    /// Composite temperature, Kelvin.
    pub temperature: [u8; 2],
    /// Available spare, percent.
    pub avail_spare: u8,
    /// Spare threshold, percent: below it the spare warning bit sets.
    pub spare_thresh: u8,
    /// Vendor estimate of the life used, percent. May exceed 100.
    pub percent_used: u8,
    pub rsvd6: [u8; 26],
    /// In units of 1000 sectors of 512 bytes.
    pub data_units_read: [u8; 16],
    pub data_units_written: [u8; 16],
    pub host_reads: [u8; 16],
    pub host_writes: [u8; 16],
    pub ctrl_busy_time: [u8; 16],
    pub power_cycles: [u8; 16],
    pub power_on_hours: [u8; 16],
    pub unsafe_shutdowns: [u8; 16],
    pub media_errors: [u8; 16],
    pub num_err_log_entries: [u8; 16],
    /// Thermal counters, sensors and reserved space: not read.
    pub resto: [u8; 320],
}

const _: () = assert!(std::mem::size_of::<NvmeSmartLog>() == 512);
const _: () = assert!(std::mem::offset_of!(NvmeSmartLog, data_units_read) == 32);
const _: () = assert!(std::mem::offset_of!(NvmeSmartLog, power_cycles) == 112);
const _: () = assert!(std::mem::offset_of!(NvmeSmartLog, media_errors) == 160);

impl NvmeSmartLog {
    pub fn vacio() -> Self {
        NvmeSmartLog {
            critical_warning: 0,
            temperature: [0; 2],
            avail_spare: 0,
            spare_thresh: 0,
            percent_used: 0,
            rsvd6: [0; 26],
            data_units_read: [0; 16],
            data_units_written: [0; 16],
            host_reads: [0; 16],
            host_writes: [0; 16],
            ctrl_busy_time: [0; 16],
            power_cycles: [0; 16],
            power_on_hours: [0; 16],
            unsafe_shutdowns: [0; 16],
            media_errors: [0; 16],
            num_err_log_entries: [0; 16],
            resto: [0; 320],
        }
    }

    /// The log as the controller wrote it.
    pub fn bytes(&self) -> &[u8; 512] {
        // SAFETY: `repr(C)`, 512 bytes (asserted above), made only of `u8`
        // fields, so there is no padding and every byte is initialised.
        unsafe { &*(self as *const Self as *const [u8; 512]) }
    }
}

/// The `critical_warning` bits defined by NVMe 1.3 (bits 0 to 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AvisosNvme(pub u8);

impl AvisosNvme {
    /// Available spare fell below its threshold.
    pub const REPUESTO: u8 = 1 << 0;
    /// Temperature above or below a critical threshold.
    pub const TEMPERATURA: u8 = 1 << 1;
    /// Reliability degraded by media or internal errors.
    pub const FIABILIDAD: u8 = 1 << 2;
    /// The media was put in read-only mode.
    pub const SOLO_LECTURA: u8 = 1 << 3;
    /// The volatile memory backup device failed.
    pub const RESPALDO: u8 = 1 << 4;
    /// Every bit this module knows how to describe.
    pub const CONOCIDOS: u8 = 0b1_1111;

    pub fn de(critical_warning: u8) -> Self {
        AvisosNvme(critical_warning & Self::CONOCIDOS)
    }

    pub fn ninguno(self) -> bool {
        self.0 == 0
    }

    /// The bits set, lowest first.
    pub fn bits(self) -> impl Iterator<Item = u8> {
        (0..5).map(|i| 1u8 << i).filter(move |b| self.0 & b != 0)
    }

    /// What each active bit means, as a clause that follows «El disco informa
    /// de un problema: ».
    pub fn textos(self) -> Vec<&'static str> {
        self.bits().map(texto_aviso).collect()
    }
}

/// The meaning of one warning bit, lower case. It says what the disk
/// reports, never that the disk is going to fail.
pub fn texto_aviso(bit: u8) -> &'static str {
    match bit {
        AvisosNvme::REPUESTO => t("queda poco espacio de reserva"),
        AvisosNvme::TEMPERATURA => t("su temperatura ha pasado del límite"),
        AvisosNvme::FIABILIDAD => t("su fiabilidad ha bajado por errores internos"),
        AvisosNvme::SOLO_LECTURA => t("se ha puesto en modo de solo lectura"),
        AvisosNvme::RESPALDO => t("ha fallado su memoria de respaldo"),
        _ => t("un aviso que esta app no sabe describir"),
    }
}

/// What the app shows of the disk's health.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Salud {
    /// 100 - `percent_used`, saturating at 0.
    pub vida_restante: u8,
    /// Bytes written and read over the disk's life, saturating.
    pub escrito: u64,
    pub leido: u64,
    /// `None` when the disk reports 0 K, i.e. no sensor.
    pub temperatura_c: Option<i16>,
    pub horas: u64,
    pub ciclos: u64,
    pub apagados_inesperados: u64,
    pub errores_de_medio: u64,
    /// Available spare and the threshold below which it warns, percent.
    pub repuesto: u8,
    pub umbral_repuesto: u8,
    pub avisos: AvisosNvme,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Veredicto {
    Buena,
    Desgastada,
    Revisar,
}

/// Below this remaining life the disk is called worn.
pub const VIDA_DESGASTADA: u8 = 20;

/// One data unit is 1000 sectors of 512 bytes.
const BYTES_POR_UNIDAD: u128 = 512_000;

fn u128_le(log: &[u8; 512], desde: usize) -> u128 {
    let mut b = [0u8; 16];
    b.copy_from_slice(&log[desde..desde + 16]);
    u128::from_le_bytes(b)
}

fn saturar(v: u128) -> u64 {
    u64::try_from(v).unwrap_or(u64::MAX)
}

/// Reads the figures the app shows out of a raw log page. Pure.
pub fn interpretar(log: &[u8; 512]) -> Salud {
    use std::mem::offset_of;
    let byte = |campo: usize| log[campo];
    let contador = |campo: usize| saturar(u128_le(log, campo));
    let unidades = |campo: usize| saturar(u128_le(log, campo).saturating_mul(BYTES_POR_UNIDAD));

    let t = offset_of!(NvmeSmartLog, temperature);
    let kelvin = u16::from_le_bytes([log[t], log[t + 1]]);
    let temperatura_c = (kelvin != 0).then(|| (i32::from(kelvin) - 273) as i16);

    Salud {
        vida_restante: 100u8.saturating_sub(byte(offset_of!(NvmeSmartLog, percent_used))),
        escrito: unidades(offset_of!(NvmeSmartLog, data_units_written)),
        leido: unidades(offset_of!(NvmeSmartLog, data_units_read)),
        temperatura_c,
        horas: contador(offset_of!(NvmeSmartLog, power_on_hours)),
        ciclos: contador(offset_of!(NvmeSmartLog, power_cycles)),
        apagados_inesperados: contador(offset_of!(NvmeSmartLog, unsafe_shutdowns)),
        errores_de_medio: contador(offset_of!(NvmeSmartLog, media_errors)),
        repuesto: byte(offset_of!(NvmeSmartLog, avail_spare)),
        umbral_repuesto: byte(offset_of!(NvmeSmartLog, spare_thresh)),
        avisos: AvisosNvme::de(byte(offset_of!(NvmeSmartLog, critical_warning))),
    }
}

/// `Revisar` when the disk raises any warning or has recorded media errors;
/// `Desgastada` when less than 20 % of its estimated life remains.
pub fn veredicto(s: &Salud) -> Veredicto {
    if !s.avisos.ninguno() || s.errores_de_medio > 0 {
        Veredicto::Revisar
    } else if s.vida_restante < VIDA_DESGASTADA {
        Veredicto::Desgastada
    } else {
        Veredicto::Buena
    }
}

/// The boot disk's health. `None` when the disk does not report SMART over
/// NVMe (a USB disk, a virtual machine), when IOKit refuses, or off macOS.
pub fn leer() -> Option<Salud> {
    #[cfg(target_os = "macos")]
    {
        macos::leer_arranque()
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

#[cfg(target_os = "macos")]
mod macos {
    //! The IOKit side. Everything acquired is owned by a guard whose `Drop`
    //! releases it, so every early return cleans up.

    use super::{interpretar, NvmeSmartLog, Salud};
    use std::ffi::{c_void, CStr, CString};
    use std::ptr;

    use objc2_core_foundation::{
        CFBoolean, CFDictionary, CFRetained, CFString, CFUUIDBytes, CFUUID, HRESULT, LPVOID,
    };
    use objc2_io_kit::{
        io_object_t, kIOReturnSuccess, kIOServicePlane, IOBSDNameMatching, IOCFPlugInInterface,
        IOCreatePlugInInterfaceForService, IODestroyPlugInInterface, IOObjectRelease,
        IORegistryEntryCreateCFProperty, IORegistryEntryGetParentEntry, IOReturn,
        IOServiceGetMatchingService,
    };

    /// `MACH_PORT_NULL`, which IOKit takes as "the default main port". Used
    /// instead of `kIOMainPortDefault`, a symbol that only exists from macOS 12.
    const PUERTO_POR_DEFECTO: libc::mach_port_t = 0;

    /// How many registry parents to climb before giving up. The NVMe device
    /// sits well under ten levels above an APFS volume.
    const PROFUNDIDAD_MAXIMA: usize = 32;

    const CLAVE_CAPAZ: &str = "NVMe SMART Capable";

    /// `kIONVMeSMARTUserClientTypeID`: AA0FA6F9-C2D6-457F-B10B-59A13253292F
    const TIPO_CLIENTE: [u8; 16] = [
        0xAA, 0x0F, 0xA6, 0xF9, 0xC2, 0xD6, 0x45, 0x7F, 0xB1, 0x0B, 0x59, 0xA1, 0x32, 0x53, 0x29,
        0x2F,
    ];
    /// `kIONVMeSMARTInterfaceID`: CCD1DB19-FD9A-4DAF-BF95-12454B230AB6
    const INTERFAZ_SMART: [u8; 16] = [
        0xCC, 0xD1, 0xDB, 0x19, 0xFD, 0x9A, 0x4D, 0xAF, 0xBF, 0x95, 0x12, 0x45, 0x4B, 0x23, 0x0A,
        0xB6,
    ];
    /// `kIOCFPlugInInterfaceID`: C244E858-109C-11D4-91D4-0050E4C6426F
    const INTERFAZ_PLUGIN: [u8; 16] = [
        0xC2, 0x44, 0xE8, 0x58, 0x10, 0x9C, 0x11, 0xD4, 0x91, 0xD4, 0x00, 0x50, 0xE4, 0xC6, 0x42,
        0x6F,
    ];

    /// `IONVMeSMARTInterface` from `IOKit/storage/nvme/NVMeSMARTLibExternal.h`,
    /// which no Rust binding carries. Only the members up to `SMARTReadData`
    /// are declared: the struct is only ever reached through the pointer
    /// IOKit returns, never built or copied here.
    #[repr(C)]
    struct IONVMeSMARTInterface {
        _reserved: *mut c_void,
        query_interface:
            Option<unsafe extern "C" fn(*mut c_void, CFUUIDBytes, *mut LPVOID) -> HRESULT>,
        add_ref: Option<unsafe extern "C" fn(*mut c_void) -> u32>,
        release: Option<unsafe extern "C" fn(*mut c_void) -> u32>,
        version: u16,
        revision: u16,
        smart_read_data: Option<unsafe extern "C" fn(*mut c_void, *mut NvmeSmartLog) -> IOReturn>,
    }

    /// An IOKit object handle, released on drop.
    struct Objeto(io_object_t);

    impl Drop for Objeto {
        fn drop(&mut self) {
            if self.0 != 0 {
                IOObjectRelease(self.0);
            }
        }
    }

    /// The CF plug-in, destroyed on drop.
    struct Plugin(*mut *mut IOCFPlugInInterface);

    impl Drop for Plugin {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: a plug-in IOCreatePlugInInterfaceForService returned,
                // destroyed once.
                unsafe { IODestroyPlugInInterface(self.0) };
            }
        }
    }

    /// The SMART interface obtained by `QueryInterface`, released on drop.
    struct Interfaz(*mut *mut IONVMeSMARTInterface);

    impl Drop for Interfaz {
        fn drop(&mut self) {
            if self.0.is_null() {
                return;
            }
            // SAFETY: a COM interface QueryInterface handed us with one
            // reference, which this gives back once.
            unsafe {
                let tabla = *self.0;
                if let Some(release) = tabla.as_ref().and_then(|t| t.release) {
                    release(self.0.cast());
                }
            }
        }
    }

    fn uuid(b: [u8; 16]) -> Option<CFRetained<CFUUID>> {
        CFUUID::constant_uuid_with_bytes(
            None, b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12],
            b[13], b[14], b[15],
        )
    }

    /// The BSD name of the device mounted at `/`, without `/dev/`.
    fn bsd_arranque() -> Option<CString> {
        // SAFETY: statfs fills the struct it is given; a zeroed one is valid.
        let mut st: libc::statfs = unsafe { std::mem::zeroed() };
        let raiz = c"/";
        if unsafe { libc::statfs(raiz.as_ptr(), &mut st) } != 0 {
            return None;
        }
        // SAFETY: f_mntfromname is NUL-terminated by the kernel.
        let desde = unsafe { CStr::from_ptr(st.f_mntfromname.as_ptr()) }.to_bytes();
        let nombre = desde.strip_prefix(b"/dev/").unwrap_or(desde);
        if nombre.is_empty() {
            return None;
        }
        CString::new(nombre).ok()
    }

    /// True when the registry entry has `"NVMe SMART Capable" = true`.
    fn capaz(entrada: io_object_t) -> bool {
        let clave = CFString::from_static_str(CLAVE_CAPAZ);
        // SAFETY: a live entry and a valid key; the result is owned.
        let valor = unsafe { IORegistryEntryCreateCFProperty(entrada, Some(&clave), None, 0) };
        valor
            .as_deref()
            .and_then(|v| v.downcast_ref::<CFBoolean>())
            .is_some_and(|b| b.as_bool())
    }

    /// From the IOMedia called `bsd`, the first ancestor that speaks NVMe SMART.
    fn dispositivo_nvme(bsd: &CStr) -> Option<Objeto> {
        // SAFETY: `bsd` is NUL-terminated.
        let busqueda = unsafe { IOBSDNameMatching(PUERTO_POR_DEFECTO, 0, bsd.as_ptr()) }?;
        // SAFETY: a CFMutableDictionary is a CFDictionary.
        let busqueda: CFRetained<CFDictionary> = unsafe { CFRetained::cast_unchecked(busqueda) };
        // SAFETY: the call consumes the dictionary; the service it returns is owned.
        let mut actual =
            Objeto(unsafe { IOServiceGetMatchingService(PUERTO_POR_DEFECTO, Some(busqueda)) });
        for _ in 0..PROFUNDIDAD_MAXIMA {
            if actual.0 == 0 {
                return None;
            }
            if capaz(actual.0) {
                return Some(actual);
            }
            let mut padre: io_object_t = 0;
            // SAFETY: a live entry, a NUL-terminated plane name and an out pointer.
            let kr = unsafe {
                IORegistryEntryGetParentEntry(
                    actual.0,
                    kIOServicePlane.as_ptr() as *mut _,
                    &mut padre,
                )
            };
            if kr != kIOReturnSuccess {
                return None;
            }
            // The old `actual` is released here, the parent takes its place.
            actual = Objeto(padre);
        }
        None
    }

    /// Asks the NVMe controller behind `servicio` for its SMART log.
    fn leer_log(servicio: &Objeto) -> Option<NvmeSmartLog> {
        let tipo_cliente = uuid(TIPO_CLIENTE)?;
        let tipo_plugin = uuid(INTERFAZ_PLUGIN)?;
        let interfaz_smart = uuid(INTERFAZ_SMART)?;

        let mut plugin = Plugin(ptr::null_mut());
        let mut puntuacion: i32 = 0;
        // SAFETY: a live service, valid UUIDs and out pointers.
        let kr = unsafe {
            IOCreatePlugInInterfaceForService(
                servicio.0,
                Some(&tipo_cliente),
                Some(&tipo_plugin),
                &mut plugin.0,
                &mut puntuacion,
            )
        };
        if kr != kIOReturnSuccess || plugin.0.is_null() {
            return None;
        }

        let mut interfaz = Interfaz(ptr::null_mut());
        // SAFETY: the plug-in is live; QueryInterface writes an interface
        // pointer with one reference, which `Interfaz` releases.
        let hr = unsafe {
            let tabla = (*plugin.0).as_ref()?;
            let query = tabla.QueryInterface?;
            query(
                plugin.0.cast(),
                interfaz_smart.uuid_bytes(),
                (&mut interfaz.0 as *mut *mut *mut IONVMeSMARTInterface).cast(),
            )
        };
        if hr != 0 || interfaz.0.is_null() {
            return None;
        }

        let mut log = NvmeSmartLog::vacio();
        // SAFETY: the interface is live and `log` is the 512 bytes it fills.
        let kr = unsafe {
            let tabla = (*interfaz.0).as_ref()?;
            let leer = tabla.smart_read_data?;
            leer(interfaz.0.cast(), &mut log)
        };
        (kr == kIOReturnSuccess).then_some(log)
    }

    pub(super) fn leer_arranque() -> Option<Salud> {
        let bsd = bsd_arranque()?;
        let servicio = dispositivo_nvme(&bsd)?;
        let log = leer_log(&servicio)?;
        Some(interpretar(log.bytes()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;

    fn log() -> [u8; 512] {
        [0u8; 512]
    }

    fn poner_u128(log: &mut [u8; 512], campo: usize, v: u128) {
        log[campo..campo + 16].copy_from_slice(&v.to_le_bytes());
    }

    #[test]
    fn la_temperatura_es_little_endian_en_kelvin() {
        let mut l = log();
        let t = offset_of!(NvmeSmartLog, temperature);
        l[t] = 0x3A;
        l[t + 1] = 0x01;
        // 0x013A = 314 K = 41 °C
        assert_eq!(interpretar(&l).temperatura_c, Some(41));
    }

    #[test]
    fn sin_sensor_no_hay_temperatura_en_vez_de_menos_273() {
        assert_eq!(interpretar(&log()).temperatura_c, None);
    }

    #[test]
    fn un_desgaste_de_mas_del_cien_por_cien_deja_la_vida_en_cero() {
        let mut l = log();
        l[offset_of!(NvmeSmartLog, percent_used)] = 120;
        assert_eq!(interpretar(&l).vida_restante, 0);
        l[offset_of!(NvmeSmartLog, percent_used)] = 3;
        assert_eq!(interpretar(&l).vida_restante, 97);
    }

    #[test]
    fn las_unidades_de_datos_son_de_512_000_bytes() {
        let mut l = log();
        poner_u128(&mut l, offset_of!(NvmeSmartLog, data_units_written), 2);
        poner_u128(&mut l, offset_of!(NvmeSmartLog, data_units_read), 1);
        let s = interpretar(&l);
        assert_eq!(s.escrito, 1_024_000);
        assert_eq!(s.leido, 512_000);
    }

    #[test]
    fn los_contadores_de_128_bits_que_desbordan_saturan() {
        let mut l = log();
        poner_u128(
            &mut l,
            offset_of!(NvmeSmartLog, data_units_written),
            u128::MAX,
        );
        // Fits in u64 as units, but not once multiplied by 512 000.
        poner_u128(
            &mut l,
            offset_of!(NvmeSmartLog, data_units_read),
            u64::MAX as u128,
        );
        poner_u128(
            &mut l,
            offset_of!(NvmeSmartLog, power_on_hours),
            1u128 << 100,
        );
        poner_u128(&mut l, offset_of!(NvmeSmartLog, power_cycles), 7);
        let s = interpretar(&l);
        assert_eq!(s.escrito, u64::MAX);
        assert_eq!(s.leido, u64::MAX);
        assert_eq!(s.horas, u64::MAX);
        assert_eq!(s.ciclos, 7);
    }

    #[test]
    fn cada_campo_se_lee_de_su_sitio() {
        let mut l = log();
        l[offset_of!(NvmeSmartLog, avail_spare)] = 100;
        l[offset_of!(NvmeSmartLog, spare_thresh)] = 10;
        poner_u128(&mut l, offset_of!(NvmeSmartLog, unsafe_shutdowns), 4);
        poner_u128(&mut l, offset_of!(NvmeSmartLog, media_errors), 2);
        let s = interpretar(&l);
        assert_eq!((s.repuesto, s.umbral_repuesto), (100, 10));
        assert_eq!(s.apagados_inesperados, 4);
        assert_eq!(s.errores_de_medio, 2);
    }

    #[test]
    fn cada_bit_de_aviso_tiene_su_texto() {
        let esperados = [
            (AvisosNvme::REPUESTO, "reserva"),
            (AvisosNvme::TEMPERATURA, "temperatura"),
            (AvisosNvme::FIABILIDAD, "fiabilidad"),
            (AvisosNvme::SOLO_LECTURA, "solo lectura"),
            (AvisosNvme::RESPALDO, "respaldo"),
        ];
        let mut vistos = std::collections::HashSet::new();
        for (bit, palabra) in esperados {
            let mut l = log();
            l[offset_of!(NvmeSmartLog, critical_warning)] = bit;
            let textos = interpretar(&l).avisos.textos();
            assert_eq!(textos.len(), 1);
            assert!(textos[0].contains(palabra), "{bit:#04x}: {}", textos[0]);
            assert!(!textos[0].contains("fallar"));
            assert!(vistos.insert(textos[0]), "dos bits con el mismo texto");
        }
    }

    #[test]
    fn los_bits_que_no_conocemos_se_ignoran() {
        let mut l = log();
        l[offset_of!(NvmeSmartLog, critical_warning)] = 0b1110_0001;
        let s = interpretar(&l);
        assert_eq!(s.avisos, AvisosNvme(AvisosNvme::REPUESTO));
        assert_eq!(s.avisos.textos().len(), 1);
    }

    #[test]
    fn los_tres_veredictos() {
        let mut l = log();
        l[offset_of!(NvmeSmartLog, percent_used)] = 10;
        let sano = interpretar(&l);
        assert_eq!(veredicto(&sano), Veredicto::Buena);

        let desgastado = Salud {
            vida_restante: 19,
            ..sano
        };
        assert_eq!(veredicto(&desgastado), Veredicto::Desgastada);
        assert_eq!(
            veredicto(&Salud {
                vida_restante: 20,
                ..sano
            }),
            Veredicto::Buena,
            "el 20 % aún no es desgaste"
        );

        let con_aviso = Salud {
            avisos: AvisosNvme(AvisosNvme::TEMPERATURA),
            ..sano
        };
        assert_eq!(veredicto(&con_aviso), Veredicto::Revisar);
        let con_errores = Salud {
            errores_de_medio: 1,
            ..desgastado
        };
        assert_eq!(
            veredicto(&con_errores),
            Veredicto::Revisar,
            "revisar pesa más que desgastada"
        );
    }

    #[test]
    fn el_struct_y_sus_bytes_coinciden() {
        let mut s = NvmeSmartLog::vacio();
        s.percent_used = 7;
        s.temperature = [0x3A, 0x01];
        let salud = interpretar(s.bytes());
        assert_eq!(salud.vida_restante, 93);
        assert_eq!(salud.temperatura_c, Some(41));
    }

    /// Shape only, never values: this runs on whatever Mac the CI gives.
    #[cfg(target_os = "macos")]
    #[test]
    fn en_macos_la_lectura_real_tiene_forma_valida() {
        match leer() {
            None => println!("Este Mac no expone SMART por NVMe en el disco de arranque: se salta"),
            Some(s) => {
                assert!(s.vida_restante <= 100);
                assert!(s.umbral_repuesto <= 100);
                if let Some(t) = s.temperatura_c {
                    assert!((-60..=200).contains(&t), "temperatura imposible: {t}");
                }
            }
        }
    }
}
