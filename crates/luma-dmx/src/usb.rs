//! Interfaces USB-DMX sur port série : ENTTEC DMX USB Pro (et compatibles) et Open DMX (FTDI simple).
//! Une interface USB = un seul univers (le premier).
//!
//! Honnêteté du statut :
//! - USB Pro : « connecté » seulement si le boîtier a répondu à la requête de paramètres (label 3).
//! - Open DMX : le circuit ne répond jamais ; au mieux « envoi, non confirmé ».

use crate::{DmxOutput, LinkStatus, OutputError};
use luma_model::DmxFrame;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

const FTDI_VID: u16 = 0x0403;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UsbKind {
    EnttecPro,
    OpenDmx,
}

/// Ce que l'on sait d'un port série, sans l'ouvrir.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PortInfo {
    pub name: String,
    pub description: String,
    /// Puce FTDI (VID 0x0403) : la quasi-totalité des interfaces USB-DMX.
    pub ftdi: bool,
    /// Type deviné d'après la description USB ; None = inconnu.
    pub guess: Option<UsbKind>,
}

pub fn list_ports() -> Vec<PortInfo> {
    serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            let (description, ftdi) = match &p.port_type {
                serialport::SerialPortType::UsbPort(u) => {
                    let d = [u.manufacturer.as_deref(), u.product.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" ");
                    (if d.is_empty() { format!("USB {:04x}:{:04x}", u.vid, u.pid) } else { d }, u.vid == FTDI_VID)
                }
                serialport::SerialPortType::PciPort => ("Port PCI (pas une interface USB-DMX)".into(), false),
                serialport::SerialPortType::BluetoothPort => ("Bluetooth (pas une interface USB-DMX)".into(), false),
                serialport::SerialPortType::Unknown => ("Type inconnu".into(), false),
            };
            let low = description.to_lowercase();
            let guess = if ftdi && low.contains("pro") {
                Some(UsbKind::EnttecPro)
            } else if ftdi {
                Some(UsbKind::OpenDmx)
            } else {
                None
            };
            PortInfo { name: p.port_name, description, ftdi, guess }
        })
        .collect()
}

/// Ce dont une sortie série a besoin : écrire, lire, et poser un « break » sur la ligne.
pub trait DmxSerial: Read + Write + Send {
    fn set_break(&mut self) -> std::io::Result<()>;
    fn clear_break(&mut self) -> std::io::Result<()>;
}

impl DmxSerial for Box<dyn serialport::SerialPort> {
    fn set_break(&mut self) -> std::io::Result<()> {
        serialport::SerialPort::set_break(self.as_ref()).map_err(std::io::Error::other)
    }
    fn clear_break(&mut self) -> std::io::Result<()> {
        serialport::SerialPort::clear_break(self.as_ref()).map_err(std::io::Error::other)
    }
}

fn open_port(name: &str, baud: u32, stop_two: bool) -> Result<Box<dyn serialport::SerialPort>, String> {
    serialport::new(name, baud)
        .data_bits(serialport::DataBits::Eight)
        .parity(serialport::Parity::None)
        .stop_bits(if stop_two { serialport::StopBits::Two } else { serialport::StopBits::One })
        .flow_control(serialport::FlowControl::None)
        .timeout(Duration::from_millis(100))
        .open()
        .map_err(|e| match e.kind {
            serialport::ErrorKind::NoDevice => format!("{name} : port introuvable ou occupé par un autre logiciel"),
            _ => format!("{name} : {e}"),
        })
}

/// Trame de l'API USB Pro : 0x7E, label, longueur LSB/MSB, données, 0xE7.
pub fn pro_packet(label: u8, data: &[u8]) -> Vec<u8> {
    let n = data.len() as u16;
    let mut p = Vec::with_capacity(data.len() + 5);
    p.push(0x7E);
    p.push(label);
    p.extend_from_slice(&n.to_le_bytes());
    p.extend_from_slice(data);
    p.push(0xE7);
    p
}

const LABEL_GET_PARAMS: u8 = 3;
const LABEL_SEND_DMX: u8 = 6;

pub struct EnttecPro<P: DmxSerial> {
    port: P,
    name: String,
    confirmed: bool,
    error: Option<String>,
}

impl EnttecPro<Box<dyn serialport::SerialPort>> {
    pub fn open(port_name: &str) -> Result<Self, String> {
        Ok(Self::with_port(open_port(port_name, 115_200, false)?, port_name))
    }
}

impl<P: DmxSerial> EnttecPro<P> {
    /// Interroge le boîtier : seule une réponse label 3 bien formée confirme sa présence.
    pub fn with_port(mut port: P, name: &str) -> Self {
        let confirmed = port.write_all(&pro_packet(LABEL_GET_PARAMS, &[0, 0])).is_ok() && read_reply(&mut port, LABEL_GET_PARAMS);
        Self { port, name: name.into(), confirmed, error: None }
    }
}

/// Lit jusqu'à 300 ms une réponse 0x7E <label> … 0xE7.
fn read_reply(port: &mut impl Read, label: u8) -> bool {
    let start = Instant::now();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 64];
    while start.elapsed() < Duration::from_millis(300) {
        match port.read(&mut chunk) {
            Ok(0) => {}
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => return false,
        }
        if let Some(i) = buf.iter().position(|&b| b == 0x7E) {
            let b = &buf[i..];
            if b.len() >= 4 {
                let len = u16::from_le_bytes([b[2], b[3]]) as usize;
                if b.len() >= 5 + len {
                    return b[1] == label && b[4 + len] == 0xE7;
                }
            }
        }
    }
    false
}

impl<P: DmxSerial> DmxOutput for EnttecPro<P> {
    fn name(&self) -> String {
        format!("USB Pro {}", self.name)
    }
    fn send(&mut self, frame: &DmxFrame) -> Result<(), OutputError> {
        let mut data = Vec::with_capacity(513);
        data.push(0); // start code
        data.extend_from_slice(&frame.0[0]);
        let r = self.port.write_all(&pro_packet(LABEL_SEND_DMX, &data)).and_then(|_| self.port.flush());
        self.error = r.as_ref().err().map(|e| e.to_string());
        r.map_err(|e| OutputError(format!("{} : {e}", self.name)))
    }
    fn status(&self) -> LinkStatus {
        match (&self.error, self.confirmed) {
            (Some(_), _) => LinkStatus::Disconnected,
            (None, true) => LinkStatus::Connected,
            (None, false) => LinkStatus::Unconfirmed,
        }
    }
}

/// Open DMX : 250 000 bauds 8N2, break puis MAB générés par le logiciel, puis start code + 512 octets.
/// shortcut: durées de break/MAB tenues par attente active, mais l'appel système qui pose le break
/// ajoute un délai inconnu ; timing réel à mesurer à l'oscilloscope (architecture.md § 12, V3).
pub struct OpenDmx<P: DmxSerial> {
    port: P,
    name: String,
    error: Option<String>,
}

impl OpenDmx<Box<dyn serialport::SerialPort>> {
    pub fn open(port_name: &str) -> Result<Self, String> {
        Ok(Self::with_port(open_port(port_name, 250_000, true)?, port_name))
    }
}

impl<P: DmxSerial> OpenDmx<P> {
    pub fn with_port(port: P, name: &str) -> Self {
        Self { port, name: name.into(), error: None }
    }
}

fn spin(d: Duration) {
    let t = Instant::now();
    while t.elapsed() < d {
        std::hint::spin_loop();
    }
}

impl<P: DmxSerial> DmxOutput for OpenDmx<P> {
    fn name(&self) -> String {
        format!("Open DMX {}", self.name)
    }
    fn send(&mut self, frame: &DmxFrame) -> Result<(), OutputError> {
        let mut data = Vec::with_capacity(513);
        data.push(0);
        data.extend_from_slice(&frame.0[0]);
        let r = (|| {
            self.port.set_break()?;
            spin(Duration::from_micros(120)); // break ≥ 92 µs
            self.port.clear_break()?;
            spin(Duration::from_micros(16)); // MAB ≥ 12 µs
            self.port.write_all(&data)?;
            self.port.flush()
        })();
        self.error = r.as_ref().err().map(|e| e.to_string());
        r.map_err(|e| OutputError(format!("{} : {e}", self.name)))
    }
    fn status(&self) -> LinkStatus {
        // Un Open DMX ne renvoie rien : impossible de prouver qu'il est là.
        if self.error.is_some() { LinkStatus::Disconnected } else { LinkStatus::Unconfirmed }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Port simulé : enregistre tout, peut répondre ou tomber en panne.
    #[derive(Default)]
    struct Mock {
        written: Vec<u8>,
        events: Vec<&'static str>,
        to_read: VecDeque<u8>,
        fail: bool,
    }
    impl Read for Mock {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = buf.len().min(self.to_read.len());
            for b in buf.iter_mut().take(n) {
                *b = self.to_read.pop_front().unwrap();
            }
            if n == 0 { Err(std::io::ErrorKind::TimedOut.into()) } else { Ok(n) }
        }
    }
    impl Write for Mock {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            if self.fail {
                return Err(std::io::Error::other("câble débranché"));
            }
            self.events.push("write");
            self.written.extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl DmxSerial for Mock {
        fn set_break(&mut self) -> std::io::Result<()> {
            self.events.push("break_on");
            Ok(())
        }
        fn clear_break(&mut self) -> std::io::Result<()> {
            self.events.push("break_off");
            Ok(())
        }
    }

    fn frame() -> DmxFrame {
        let mut f = DmxFrame::default();
        f.0[0][0] = 11;
        f.0[0][511] = 22;
        f.0[1][0] = 99; // univers 2 : jamais envoyé en USB
        f
    }

    #[test]
    fn pro_packet_framing() {
        assert_eq!(pro_packet(6, &[0, 1, 2]), vec![0x7E, 6, 3, 0, 0, 1, 2, 0xE7]);
        assert_eq!(pro_packet(6, &[0u8; 513])[2..4], [0x01, 0x02]); // 513 en LSB/MSB
    }

    #[test]
    fn enttec_pro_confirmed_only_when_widget_answers() {
        let mut answering = Mock::default();
        answering.to_read.extend(pro_packet(3, &[1, 4, 9, 1, 40]));
        let mut out = EnttecPro::with_port(answering, "COM9");
        assert_eq!(out.status(), LinkStatus::Connected);
        out.send(&frame()).unwrap();
        let w = &out.port.written;
        let dmx = &w[w.len() - (513 + 5)..];
        assert_eq!(&dmx[0..4], &[0x7E, 6, 0x01, 0x02]);
        assert_eq!((dmx[4], dmx[5], dmx[4 + 512]), (0, 11, 22)); // start code, canal 1, canal 512
        assert_eq!(*dmx.last().unwrap(), 0xE7);

        let silent = EnttecPro::with_port(Mock::default(), "COM9");
        assert_eq!(silent.status(), LinkStatus::Unconfirmed);
    }

    #[test]
    fn open_dmx_breaks_before_data_and_never_claims_connected() {
        let mut out = OpenDmx::with_port(Mock::default(), "COM8");
        out.send(&frame()).unwrap();
        assert_eq!(out.port.events, vec!["break_on", "break_off", "write"]);
        assert_eq!(out.port.written.len(), 513);
        assert_eq!((out.port.written[0], out.port.written[1], out.port.written[512]), (0, 11, 22));
        assert_eq!(out.status(), LinkStatus::Unconfirmed);
    }

    #[test]
    fn write_failure_shows_disconnected() {
        let mut out = OpenDmx::with_port(Mock { fail: true, ..Default::default() }, "COM8");
        assert!(out.send(&frame()).is_err());
        assert_eq!(out.status(), LinkStatus::Disconnected);
        let mut pro = EnttecPro::with_port(Mock { fail: true, ..Default::default() }, "COM9");
        assert!(pro.send(&frame()).is_err());
        assert_eq!(pro.status(), LinkStatus::Disconnected);
    }

    #[test]
    fn listing_ports_does_not_open_them() {
        // Ne fait qu'énumérer : sûr sur n'importe quelle machine (ici, COM3 est un port Intel AMT).
        for p in list_ports() {
            assert!(!p.name.is_empty());
            if !p.ftdi {
                assert_eq!(p.guess, None, "{} ne doit pas être pris pour une interface DMX", p.name);
            }
        }
    }
}
