//! Latency to the router (S3): one ICMP echo, as `ping` sends it.
//!
//! macOS lets any user open `socket(AF_INET, SOCK_DGRAM, IPPROTO_ICMP)`
//! without root (Apple's SimplePing sample does the same), so no helper and no
//! privileges. The packet is built and checked here; the kernel adds the IP
//! header when sending, and on macOS hands the reply back with it, which
//! `respuesta` skips.
//!
//! Only the router of the primary interface is pinged: never anything outside
//! the local network.

use std::net::Ipv4Addr;
use std::time::Duration;

/// How long a reply may take before it counts as none.
pub const TOPE: Duration = Duration::from_secs(1);

const ECO: u8 = 8;
const RESPUESTA_ECO: u8 = 0;
/// What follows the ICMP header: recognisable, so another program's reply
/// on the same kind of socket is not taken for ours.
pub const MARCA: &[u8; 16] = b"disk-use-analyzr";

/// The Internet checksum (RFC 1071): one's complement of the one's complement
/// sum of the 16-bit words, an odd last byte padded with zero.
pub fn suma_control(datos: &[u8]) -> u16 {
    let mut suma: u32 = 0;
    let mut trozos = datos.chunks_exact(2);
    for w in &mut trozos {
        suma += u32::from(u16::from_be_bytes([w[0], w[1]]));
    }
    if let [ultimo] = trozos.remainder() {
        suma += u32::from(u16::from_be_bytes([*ultimo, 0]));
    }
    while suma >> 16 != 0 {
        suma = (suma & 0xffff) + (suma >> 16);
    }
    !(suma as u16)
}

/// An echo request: type 8, code 0, checksum, identifier, sequence, `MARCA`.
pub fn eco(id: u16, secuencia: u16) -> Vec<u8> {
    let mut p = vec![ECO, 0, 0, 0];
    p.extend(id.to_be_bytes());
    p.extend(secuencia.to_be_bytes());
    p.extend(MARCA);
    let s = suma_control(&p);
    p[2..4].copy_from_slice(&s.to_be_bytes());
    p
}

/// Whether `paquete` is the reply to our echo number `secuencia`. On macOS
/// the datagram starts with the IPv4 header, which is skipped; without it
/// (Linux) the ICMP header comes first. The identifier is not compared: Linux
/// replaces it with the socket's own. The checksum must hold.
pub fn respuesta(paquete: &[u8], secuencia: u16) -> bool {
    let icmp = match paquete.first() {
        // An IPv4 header: version 4, its length in 32-bit words.
        Some(b) if b >> 4 == 4 => {
            let largo = usize::from(b & 0x0f) * 4;
            if largo < 20 || paquete.len() < largo {
                return false;
            }
            &paquete[largo..]
        }
        _ => paquete,
    };
    icmp.len() >= 8 + MARCA.len()
        && icmp[0] == RESPUESTA_ECO
        && icmp[1] == 0
        && u16::from_be_bytes([icmp[6], icmp[7]]) == secuencia
        && &icmp[8..8 + MARCA.len()] == MARCA
        && suma_control(icmp) == 0
}

/// The round trip to `destino`, or None when there was no reply within
/// `tope` (or the socket could not be opened). Blocks for up to `tope`: call
/// it from a thread of its own (`red::Fondo`).
#[cfg(unix)]
pub fn medir(destino: Ipv4Addr, tope: Duration) -> Option<Duration> {
    use std::sync::atomic::{AtomicU16, Ordering};
    use std::time::Instant;

    static SECUENCIA: AtomicU16 = AtomicU16::new(1);
    let secuencia = SECUENCIA.fetch_add(1, Ordering::Relaxed);
    let id = (std::process::id() & 0xffff) as u16;

    struct Socket(libc::c_int);
    impl Drop for Socket {
        fn drop(&mut self) {
            unsafe { libc::close(self.0) };
        }
    }
    let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM, libc::IPPROTO_ICMP) };
    if fd < 0 {
        return None;
    }
    let s = Socket(fd);
    let mut dir: libc::sockaddr_in = unsafe { std::mem::zeroed() };
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
    {
        dir.sin_len = std::mem::size_of::<libc::sockaddr_in>() as u8;
    }
    dir.sin_family = libc::AF_INET as libc::sa_family_t;
    dir.sin_addr.s_addr = u32::from(destino).to_be();
    let paquete = eco(id, secuencia);
    let inicio = Instant::now();
    let enviado = unsafe {
        libc::sendto(
            s.0,
            paquete.as_ptr().cast(),
            paquete.len(),
            0,
            (&dir as *const libc::sockaddr_in).cast(),
            std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
        )
    };
    if enviado < 0 {
        return None;
    }
    let limite = inicio + tope;
    let mut buf = [0u8; 512];
    loop {
        let queda = limite.checked_duration_since(Instant::now())?;
        let mut pfd = libc::pollfd {
            fd: s.0,
            events: libc::POLLIN,
            revents: 0,
        };
        let ms = queda.as_millis().clamp(1, i32::MAX as u128) as libc::c_int;
        let r = unsafe { libc::poll(&mut pfd, 1, ms) };
        if r < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return None;
        }
        if r == 0 {
            return None;
        }
        let mut de: libc::sockaddr_in = unsafe { std::mem::zeroed() };
        let mut largo_de = std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t;
        let n = unsafe {
            libc::recvfrom(
                s.0,
                buf.as_mut_ptr().cast(),
                buf.len(),
                0,
                (&mut de as *mut libc::sockaddr_in).cast(),
                &mut largo_de,
            )
        };
        if n <= 0 {
            continue;
        }
        let llega = Instant::now();
        let de_quien = Ipv4Addr::from(u32::from_be(de.sin_addr.s_addr));
        if de_quien == destino && respuesta(&buf[..n as usize], secuencia) {
            return Some(llega.saturating_duration_since(inicio));
        }
    }
}

#[cfg(not(unix))]
pub fn medir(_: Ipv4Addr, _: Duration) -> Option<Duration> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_suma_de_control_del_rfc() {
        // RFC 1071's example: 0001 f203 f4f5 f6f7 sums to ddf2, complement 220d.
        assert_eq!(
            suma_control(&[0x00, 0x01, 0xf2, 0x03, 0xf4, 0xf5, 0xf6, 0xf7]),
            0x220d
        );
        assert_eq!(suma_control(&[0xff]), 0x00ff, "odd length pads with zero");
        assert_eq!(suma_control(&[]), 0xffff);
    }

    #[test]
    fn el_eco_lleva_tipo_8_y_una_suma_que_cuadra() {
        let p = eco(0x1234, 7);
        assert_eq!(p[0], 8);
        assert_eq!(p[1], 0);
        assert_eq!(&p[4..6], &[0x12, 0x34]);
        assert_eq!(&p[6..8], &[0, 7]);
        assert_eq!(&p[8..], MARCA);
        assert_eq!(
            suma_control(&p),
            0,
            "a packet with its checksum sums to zero"
        );
    }

    /// What the router sends back: the same packet as a reply (type 0).
    fn contestar(eco: &[u8]) -> Vec<u8> {
        let mut r = eco.to_vec();
        r[0] = 0;
        r[2] = 0;
        r[3] = 0;
        let s = suma_control(&r);
        r[2..4].copy_from_slice(&s.to_be_bytes());
        r
    }

    fn con_cabecera_ip(icmp: &[u8]) -> Vec<u8> {
        let mut ip = vec![
            0x45, 0, 0, 0, 0, 0, 0, 0, 64, 1, 0, 0, 192, 0, 2, 1, 192, 0, 2, 10,
        ];
        ip.extend(icmp);
        ip
    }

    #[test]
    fn la_respuesta_se_reconoce_con_y_sin_cabecera_ip() {
        let r = contestar(&eco(1, 9));
        assert!(respuesta(&r, 9), "Linux: ICMP first");
        assert!(
            respuesta(&con_cabecera_ip(&r), 9),
            "macOS: IPv4 header first"
        );
        // Linux rewrites the identifier: it is not compared.
        let mut otro_id = contestar(&eco(2, 9));
        otro_id[4] = 0xaa;
        let s = {
            otro_id[2] = 0;
            otro_id[3] = 0;
            suma_control(&otro_id)
        };
        otro_id[2..4].copy_from_slice(&s.to_be_bytes());
        assert!(respuesta(&otro_id, 9));
    }

    #[test]
    fn lo_que_no_es_nuestra_respuesta_se_descarta() {
        let r = contestar(&eco(1, 9));
        assert!(!respuesta(&r, 10), "another sequence");
        assert!(!respuesta(&eco(1, 9), 9), "our own request, not a reply");
        let mut rota = r.clone();
        rota[12] ^= 0xff;
        assert!(!respuesta(&rota, 9), "bad checksum");
        let mut ajena = r.clone();
        ajena[8] = b'X';
        assert!(!respuesta(&ajena, 9), "someone else's payload");
        assert!(!respuesta(&r[..10], 9), "truncated");
        assert!(!respuesta(&[0x45, 0, 0], 9), "a header and nothing else");
        assert!(!respuesta(&[0x4f], 9));
        assert!(!respuesta(&[], 9));
    }

    #[cfg(unix)]
    #[test]
    fn sin_respuesta_no_hay_lectura_y_no_se_espera_de_mas() {
        // TEST-NET-1 (RFC 5737) answers nothing; on a machine without ICMP
        // sockets the call returns at once. Either way: no reading, within
        // the deadline.
        let t0 = std::time::Instant::now();
        let r = medir(Ipv4Addr::new(192, 0, 2, 1), Duration::from_millis(300));
        assert_eq!(r, None);
        assert!(t0.elapsed() < Duration::from_secs(3));
    }
}
