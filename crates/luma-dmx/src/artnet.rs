//! Art-Net 4 (UDP 6454) : ArtDMX en unicast vers les nodes, découverte ArtPoll / ArtPollReply.
//! Spécification publique d'Artistic Licence ; implémentation écrite pour Luma.
//!
//! Honnêteté du statut : un node n'est « connecté » que s'il a répondu (ArtPollReply) depuis
//! moins de 10 s. Sinon on envoie quand même, mais le statut reste « non confirmé ».

use crate::{DmxOutput, LinkStatus, OutputError};
use luma_model::DmxFrame;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const PORT: u16 = 6454;
const ID: &[u8; 8] = b"Art-Net\0";
const OP_POLL: u16 = 0x2000;
const OP_POLL_REPLY: u16 = 0x2100;
const OP_DMX: u16 = 0x5000;
const PROT_VER: u16 = 14;
/// Délai au-delà duquel un node qui ne répond plus n'est plus « connecté ».
pub const CONFIRM_WINDOW: Duration = Duration::from_secs(10);
const POLL_EVERY: Duration = Duration::from_secs(3);

/// Paquet ArtDMX. `port_address` sur 15 bits (Net:7, Sub-Net:4, Univers:4).
pub fn art_dmx(sequence: u8, port_address: u16, data: &[u8; 512]) -> Vec<u8> {
    let mut p = Vec::with_capacity(18 + 512);
    p.extend_from_slice(ID);
    p.extend_from_slice(&OP_DMX.to_le_bytes());
    p.extend_from_slice(&PROT_VER.to_be_bytes());
    p.push(sequence);
    p.push(0); // physical
    p.push((port_address & 0xFF) as u8); // SubUni
    p.push(((port_address >> 8) & 0x7F) as u8); // Net
    p.extend_from_slice(&512u16.to_be_bytes()); // longueur paire, 2..=512
    p.extend_from_slice(data);
    p
}

/// Paquet ArtPoll minimal (14 octets, accepté par les nodes Art-Net 3 et 4).
pub fn art_poll() -> Vec<u8> {
    let mut p = Vec::with_capacity(14);
    p.extend_from_slice(ID);
    p.extend_from_slice(&OP_POLL.to_le_bytes());
    p.extend_from_slice(&PROT_VER.to_be_bytes());
    p.push(0); // flags
    p.push(0); // priorité de diagnostic
    p
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Node {
    pub ip: Ipv4Addr,
    pub short_name: String,
    pub long_name: String,
    /// Port-addresses des sorties DMX annoncées.
    pub outputs: Vec<u16>,
    /// Secondes depuis la dernière réponse.
    pub seen_secs_ago: u64,
}

fn cstr(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).trim().to_string()
}

/// Décode un ArtPollReply. `None` si ce n'en est pas un (ou s'il est tronqué).
pub fn parse_poll_reply(b: &[u8]) -> Option<(Ipv4Addr, String, String, Vec<u16>)> {
    if b.len() < 207 || &b[0..8] != ID || u16::from_le_bytes([b[8], b[9]]) != OP_POLL_REPLY {
        return None;
    }
    let ip = Ipv4Addr::new(b[10], b[11], b[12], b[13]);
    let net = (b[18] & 0x7F) as u16;
    let sub = (b[19] & 0x0F) as u16;
    let n = (b[173] as usize).min(4);
    let outputs = (0..n).map(|i| (net << 8) | (sub << 4) | (b[190 + i] & 0x0F) as u16).collect();
    Some((ip, cstr(&b[26..44]), cstr(&b[44..108]), outputs))
}

/// Une ligne d'aiguillage : un univers Luma vers un univers Art-Net d'un node.
/// Deux lignes avec le même univers Luma = miroir.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Route {
    pub line: u8,
    pub enabled: bool,
    /// 1..=4
    pub luma_universe: u8,
    /// Port-address Art-Net 0..=32767
    pub artnet_universe: u16,
    /// None = node principal (`ArtNetConfig::node_ip`).
    pub node_ip: Option<Ipv4Addr>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ArtNetConfig {
    pub node_ip: Ipv4Addr,
    pub routes: Vec<Route>,
}

impl Default for ArtNetConfig {
    fn default() -> Self {
        Self {
            node_ip: Ipv4Addr::new(2, 0, 0, 15),
            routes: (1..=4)
                .map(|l| Route { line: l, enabled: l == 1, luma_universe: l, artnet_universe: (l - 1) as u16, node_ip: None })
                .collect(),
        }
    }
}

impl ArtNetConfig {
    pub fn validate(&self) -> Result<(), String> {
        let bad_ip = |ip: Ipv4Addr| ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast();
        if bad_ip(self.node_ip) {
            return Err(format!("adresse de node invalide : {}", self.node_ip));
        }
        for r in &self.routes {
            if !(1..=4).contains(&r.luma_universe) {
                return Err(format!("ligne {} : univers Luma hors de 1 à 4", r.line));
            }
            if r.artnet_universe > 0x7FFF {
                return Err(format!("ligne {} : univers Art-Net hors de 0 à 32767", r.line));
            }
            if let Some(ip) = r.node_ip.filter(|ip| bad_ip(*ip)) {
                return Err(format!("ligne {} : adresse de node invalide {ip}", r.line));
            }
        }
        if !self.routes.iter().any(|r| r.enabled) {
            return Err("aucune ligne active".into());
        }
        Ok(())
    }

    fn targets(&self) -> Vec<Ipv4Addr> {
        let mut t: Vec<Ipv4Addr> = self.routes.iter().filter(|r| r.enabled).map(|r| r.node_ip.unwrap_or(self.node_ip)).collect();
        t.sort();
        t.dedup();
        t
    }
}

/// Socket Art-Net partagé : écoute des réponses (thread) + émission. Créé uniquement quand
/// l'utilisateur lance une recherche ou connecte une sortie Art-Net (pas de trafic au démarrage).
pub struct ArtNetService {
    socket: UdpSocket,
    dest_port: u16,
    /// Lié à la boucle locale (tests) : aucune diffusion sur les vrais réseaux.
    local_only: bool,
    nodes: Mutex<HashMap<Ipv4Addr, (String, String, Vec<u16>, Instant)>>,
    stop: AtomicBool,
}

impl ArtNetService {
    /// Production : écoute 0.0.0.0:6454 (avec SO_REUSEADDR pour cohabiter avec un autre logiciel).
    pub fn start() -> Result<Arc<Self>, String> {
        Self::start_on(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, PORT), PORT)
    }

    /// Tests : adresse d'écoute et port de destination libres.
    pub fn start_on(bind: SocketAddrV4, dest_port: u16) -> Result<Arc<Self>, String> {
        use socket2::{Domain, Protocol, Socket, Type};
        let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).map_err(|e| e.to_string())?;
        s.set_reuse_address(true).map_err(|e| e.to_string())?;
        s.set_broadcast(true).map_err(|e| e.to_string())?;
        s.bind(&SocketAddr::V4(bind).into())
            .map_err(|e| format!("port Art-Net {} indisponible : {e}", bind.port()))?;
        let socket: UdpSocket = s.into();
        socket.set_read_timeout(Some(Duration::from_millis(300))).map_err(|e| e.to_string())?;
        let svc = Arc::new(Self { socket, dest_port, local_only: bind.ip().is_loopback(), nodes: Mutex::new(HashMap::new()), stop: AtomicBool::new(false) });
        // Le thread d'écoute ne garde qu'une référence faible : il s'arrête quand le service est libéré.
        let weak = Arc::downgrade(&svc);
        thread::Builder::new()
            .name("luma-artnet-rx".into())
            .spawn(move || {
                let mut buf = [0u8; 1024];
                while let Some(rx) = weak.upgrade() {
                    if rx.stop.load(Ordering::Relaxed) {
                        break;
                    }
                    if let Ok((n, from)) = rx.socket.recv_from(&mut buf) {
                        if let Some((ip, short, long, outs)) = parse_poll_reply(&buf[..n]) {
                            // Certains nodes annoncent 0.0.0.0 : l'adresse source fait foi.
                            let ip = match (ip.is_unspecified(), from) {
                                (true, SocketAddr::V4(a)) => *a.ip(),
                                _ => ip,
                            };
                            rx.nodes.lock().unwrap().insert(ip, (short, long, outs, Instant::now()));
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(svc)
    }

    /// ArtPoll en diffusion sur chaque interface IPv4 (hors boucle locale), plus des envois directs.
    pub fn poll(&self, also: &[Ipv4Addr]) -> Result<(), String> {
        let pkt = art_poll();
        let mut dests: Vec<Ipv4Addr> = if self.local_only { vec![] } else { if_addrs::get_if_addrs()
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|i| !i.is_loopback())
            .filter_map(|i| match i.addr {
                if_addrs::IfAddr::V4(v4) => v4.broadcast,
                _ => None,
            })
            .collect() };
        if !self.local_only {
            dests.push(Ipv4Addr::new(2, 255, 255, 255)); // plage Art-Net historique 2.x.x.x
        }
        dests.extend_from_slice(also);
        let mut last_err = None;
        let mut sent = 0;
        for d in dests {
            match self.socket.send_to(&pkt, SocketAddrV4::new(d, self.dest_port)) {
                Ok(_) => sent += 1,
                Err(e) => last_err = Some(e.to_string()),
            }
        }
        if sent == 0 {
            return Err(last_err.unwrap_or_else(|| "aucune interface réseau".into()));
        }
        Ok(())
    }

    pub fn nodes(&self) -> Vec<Node> {
        let mut v: Vec<Node> = self
            .nodes
            .lock()
            .unwrap()
            .iter()
            .map(|(ip, (s, l, o, t))| Node {
                ip: *ip,
                short_name: s.clone(),
                long_name: l.clone(),
                outputs: o.clone(),
                seen_secs_ago: t.elapsed().as_secs(),
            })
            .collect();
        v.sort_by_key(|n| n.ip);
        v
    }

    fn confirmed(&self, ip: Ipv4Addr) -> bool {
        self.nodes.lock().unwrap().get(&ip).is_some_and(|n| n.3.elapsed() < CONFIRM_WINDOW)
    }

    #[cfg(test)]
    fn record_reply(&self, ip: Ipv4Addr) {
        self.nodes.lock().unwrap().insert(ip, ("test".into(), "test".into(), vec![0], Instant::now()));
    }
}

impl Drop for ArtNetService {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Sortie Art-Net : une trame ArtDMX par ligne active et par image.
pub struct ArtNetOutput {
    svc: Arc<ArtNetService>,
    cfg: ArtNetConfig,
    seq: HashMap<u16, u8>,
    last_poll: Option<Instant>,
    send_error: Option<String>,
}

impl ArtNetOutput {
    pub fn new(svc: Arc<ArtNetService>, cfg: ArtNetConfig) -> Result<Self, String> {
        cfg.validate()?;
        Ok(Self { svc, cfg, seq: HashMap::new(), last_poll: None, send_error: None })
    }
}

impl DmxOutput for ArtNetOutput {
    fn name(&self) -> String {
        format!("Art-Net {}", self.cfg.node_ip)
    }

    fn send(&mut self, frame: &DmxFrame) -> Result<(), OutputError> {
        // Relance périodique de la découverte vers les nodes visés, pour pouvoir confirmer le lien.
        if self.last_poll.is_none_or(|t| t.elapsed() >= POLL_EVERY) {
            self.last_poll = Some(Instant::now());
            let _ = self.svc.poll(&self.cfg.targets());
        }
        let mut err = None;
        for r in self.cfg.routes.iter().filter(|r| r.enabled) {
            let s = self.seq.entry(r.artnet_universe).or_insert(0);
            *s = if *s == 255 { 1 } else { *s + 1 }; // 0 désactive le séquencement : on reste dans 1..=255
            let pkt = art_dmx(*s, r.artnet_universe, &frame.0[(r.luma_universe - 1) as usize]);
            let dest = SocketAddrV4::new(r.node_ip.unwrap_or(self.cfg.node_ip), self.svc.dest_port);
            if let Err(e) = self.svc.socket.send_to(&pkt, dest) {
                err = Some(format!("ligne {} → {dest} : {e}", r.line));
            }
        }
        self.send_error = err.clone();
        err.map_or(Ok(()), |e| Err(OutputError(e)))
    }

    fn status(&self) -> LinkStatus {
        if self.send_error.is_some() {
            LinkStatus::Disconnected
        } else if self.cfg.targets().iter().all(|ip| self.svc.confirmed(*ip)) {
            LinkStatus::Connected
        } else {
            LinkStatus::Unconfirmed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn art_dmx_layout() {
        let mut data = [0u8; 512];
        data[0] = 255;
        data[511] = 7;
        let p = art_dmx(42, 0x0123, &data);
        assert_eq!(&p[0..8], b"Art-Net\0");
        assert_eq!(&p[8..10], &[0x00, 0x50]); // OpCode little-endian
        assert_eq!(&p[10..12], &[0, 14]); // version big-endian
        assert_eq!(p[12], 42);
        assert_eq!(p[14], 0x23); // SubUni
        assert_eq!(p[15], 0x01); // Net
        assert_eq!(&p[16..18], &[0x02, 0x00]); // 512 big-endian
        assert_eq!(p.len(), 18 + 512);
        assert_eq!((p[18], p[18 + 511]), (255, 7));
    }

    #[test]
    fn art_poll_layout() {
        assert_eq!(art_poll(), [b'A', b'r', b't', b'-', b'N', b'e', b't', 0, 0x00, 0x20, 0, 14, 0, 0]);
    }

    fn reply(ip: [u8; 4], net: u8, sub: u8, outs: &[u8]) -> Vec<u8> {
        let mut b = vec![0u8; 239];
        b[0..8].copy_from_slice(ID);
        b[8..10].copy_from_slice(&OP_POLL_REPLY.to_le_bytes());
        b[10..14].copy_from_slice(&ip);
        b[18] = net;
        b[19] = sub;
        b[26..31].copy_from_slice(b"NodeA");
        b[44..55].copy_from_slice(b"Node A long");
        b[173] = outs.len() as u8;
        b[190..190 + outs.len()].copy_from_slice(outs);
        b
    }

    #[test]
    fn poll_reply_is_parsed() {
        let (ip, short, long, outs) = parse_poll_reply(&reply([2, 0, 0, 15], 0, 1, &[0, 1])).unwrap();
        assert_eq!(ip, Ipv4Addr::new(2, 0, 0, 15));
        assert_eq!((short.as_str(), long.as_str()), ("NodeA", "Node A long"));
        assert_eq!(outs, vec![0x10, 0x11]);
        assert!(parse_poll_reply(&art_poll()).is_none());
        assert!(parse_poll_reply(&reply([1, 2, 3, 4], 0, 0, &[0])[..100]).is_none());
    }

    #[test]
    fn config_validation() {
        assert!(ArtNetConfig::default().validate().is_ok());
        let mut c = ArtNetConfig::default();
        c.routes[0].artnet_universe = 40000;
        assert!(c.validate().is_err());
        let mut c = ArtNetConfig::default();
        c.routes.iter_mut().for_each(|r| r.enabled = false);
        assert!(c.validate().is_err());
        let c = ArtNetConfig { node_ip: Ipv4Addr::BROADCAST, ..Default::default() };
        assert!(c.validate().is_err());
    }

    /// Bout en bout sur la boucle locale : de vrais paquets UDP, une vraie réception.
    #[test]
    fn loopback_routes_mirror_and_honest_status() {
        let node = UdpSocket::bind("127.0.0.1:0").unwrap();
        node.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
        let node_port = node.local_addr().unwrap().port();
        let svc = ArtNetService::start_on(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0), node_port).unwrap();

        let mut cfg = ArtNetConfig { node_ip: Ipv4Addr::LOCALHOST, ..Default::default() };
        cfg.routes[1] = Route { line: 2, enabled: true, luma_universe: 1, artnet_universe: 5, node_ip: None }; // miroir de l'univers 1
        let mut out = ArtNetOutput::new(svc.clone(), cfg).unwrap();

        let mut frame = DmxFrame::default();
        frame.0[0][0] = 200;
        out.send(&frame).unwrap();

        let mut got = Vec::new();
        let mut buf = [0u8; 1024];
        while let Ok((_, _)) = node.recv_from(&mut buf) {
            if u16::from_le_bytes([buf[8], buf[9]]) == OP_DMX {
                got.push((u16::from(buf[14]) | (u16::from(buf[15]) << 8), buf[18], buf[12]));
            }
            if got.len() == 2 {
                break;
            }
        }
        got.sort();
        assert_eq!(got, vec![(0, 200, 1), (5, 200, 1)], "les deux lignes (dont le miroir) doivent recevoir l'univers 1");

        // Aucun ArtPollReply : on émet, mais on ne prétend pas être connecté.
        assert_eq!(out.status(), LinkStatus::Unconfirmed);
        svc.record_reply(Ipv4Addr::LOCALHOST);
        assert_eq!(out.status(), LinkStatus::Connected);
    }

    #[test]
    fn sequence_wraps_without_zero() {
        let node = UdpSocket::bind("127.0.0.1:0").unwrap();
        let svc = ArtNetService::start_on(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0), node.local_addr().unwrap().port()).unwrap();
        let mut out = ArtNetOutput::new(svc, ArtNetConfig { node_ip: Ipv4Addr::LOCALHOST, ..Default::default() }).unwrap();
        let f = DmxFrame::default();
        for _ in 0..300 {
            out.send(&f).unwrap();
            assert_ne!(out.seq[&0], 0);
        }
    }
}
