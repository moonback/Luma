//! Contrôleurs MIDI. Entrées → mêmes `Command` que la souris (une seule file vers le moteur),
//! retour LED calculé depuis l'instantané du moteur. Les messages MIDI ne passent jamais par l'interface.
//!
//! Honnêteté du statut : « connecté » seulement si l'appareil a répondu à la requête d'identité MIDI ;
//! sinon « ouvert, non confirmé ».

pub mod apc;
pub mod clock;

use luma_engine::runtime::EngineHandle;
use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const CLIENT: &str = "Luma";

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct MidiPorts {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
}

pub fn list_ports() -> Result<MidiPorts, String> {
    let i = MidiInput::new(CLIENT).map_err(|e| e.to_string())?;
    let o = MidiOutput::new(CLIENT).map_err(|e| e.to_string())?;
    Ok(MidiPorts {
        inputs: i.ports().iter().filter_map(|p| i.port_name(p).ok()).collect(),
        outputs: o.ports().iter().filter_map(|p| o.port_name(p).ok()).collect(),
    })
}

/// Ports de l'APC mini mk2. Sous Windows le contrôleur expose aussi un second port
/// (« MIDIIN2 » / « MIDIOUT2 ») qui n'est pas celui des pads : on l'écarte.
pub fn find_apc(ports: &MidiPorts) -> Option<(String, String)> {
    let pick = |v: &[String]| {
        v.iter()
            .find(|n| {
                let l = n.to_lowercase();
                l.contains("apc mini mk2") && !l.contains("midiin2") && !l.contains("midiout2")
            })
            .cloned()
    };
    Some((pick(&ports.inputs)?, pick(&ports.outputs)?))
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MidiLink {
    /// L'appareil a répondu à la requête d'identité.
    Connected,
    /// Ports ouverts, pas (encore) de réponse.
    Unconfirmed,
    /// Écriture impossible : débranché ou port perdu.
    Disconnected,
}

#[derive(Serialize, Clone, Debug)]
pub struct MidiStatus {
    pub input: String,
    pub output: String,
    pub link: MidiLink,
    pub messages_in: u64,
    pub last_error: Option<String>,
}

struct Shared {
    status: Mutex<MidiStatus>,
    stop: AtomicBool,
}

/// Connexion active à un APC mini mk2. Se ferme (et éteint les LED) quand elle est libérée.
pub struct ApcLink {
    shared: Arc<Shared>,
    _input: MidiInputConnection<()>,
    led_thread: Option<JoinHandle<()>>,
}

impl ApcLink {
    pub fn connect(input_name: &str, output_name: &str, engine: Arc<EngineHandle>) -> Result<Self, String> {
        let mut mi = MidiInput::new(CLIENT).map_err(|e| e.to_string())?;
        mi.ignore(Ignore::TimeAndActiveSense); // garder les SysEx (réponse d'identité)
        let ip = mi
            .ports()
            .into_iter()
            .find(|p| mi.port_name(p).ok().as_deref() == Some(input_name))
            .ok_or_else(|| format!("entrée MIDI « {input_name} » introuvable"))?;
        let mo = MidiOutput::new(CLIENT).map_err(|e| e.to_string())?;
        let op = mo
            .ports()
            .into_iter()
            .find(|p| mo.port_name(p).ok().as_deref() == Some(output_name))
            .ok_or_else(|| format!("sortie MIDI « {output_name} » introuvable"))?;
        let out = Arc::new(Mutex::new(
            mo.connect(&op, "luma-apc-out")
                .map_err(|e| format!("« {output_name} » : {e} (port déjà utilisé par un autre logiciel ?)"))?,
        ));

        let shared = Arc::new(Shared {
            status: Mutex::new(MidiStatus {
                input: input_name.into(),
                output: output_name.into(),
                link: MidiLink::Unconfirmed,
                messages_in: 0,
                last_error: None,
            }),
            stop: AtomicBool::new(false),
        });

        let sh = shared.clone();
        let eng = engine.clone();
        let input = mi
            .connect(
                &ip,
                "luma-apc-in",
                move |_t, msg, _| {
                    let mut st = sh.status.lock().unwrap();
                    st.messages_in += 1;
                    if apc::is_akai_identity_reply(msg) {
                        st.link = MidiLink::Connected;
                        return;
                    }
                    drop(st);
                    if let Some(cmd) = apc::map_input(msg, &eng.snapshot().surface) {
                        if let Err(e) = eng.send(cmd) {
                            sh.status.lock().unwrap().last_error = Some(e.0);
                        }
                    }
                },
                (),
            )
            .map_err(|e| format!("« {input_name} » : {e} (port déjà utilisé par un autre logiciel ?)"))?;

        if let Err(e) = out.lock().unwrap().send(&apc::IDENTITY_REQUEST) {
            return Err(format!("« {output_name} » : {e}"));
        }

        // Retour LED : ~25 Hz, seulement les changements. Une erreur d'envoi = appareil perdu.
        let sh = shared.clone();
        let led_thread = thread::Builder::new()
            .name("luma-apc-leds".into())
            .spawn(move || {
                let mut last: Option<apc::Leds> = None;
                let mut last_identity = Instant::now();
                while !sh.stop.load(Ordering::Relaxed) {
                    let want = apc::Leds::from_surface(&engine.snapshot().surface);
                    let mut conn = out.lock().unwrap();
                    for m in want.diff(last.as_ref()) {
                        if let Err(e) = conn.send(&m) {
                            let mut st = sh.status.lock().unwrap();
                            st.link = MidiLink::Disconnected;
                            st.last_error = Some(e.to_string());
                            return;
                        }
                    }
                    // Redemande l'identité tant qu'elle n'est pas confirmée.
                    let unconfirmed = sh.status.lock().unwrap().link == MidiLink::Unconfirmed;
                    if unconfirmed && last_identity.elapsed() > Duration::from_secs(2) {
                        last_identity = Instant::now();
                        let _ = conn.send(&apc::IDENTITY_REQUEST);
                    }
                    drop(conn);
                    last = Some(want);
                    thread::sleep(Duration::from_millis(40));
                }
                // Déconnexion volontaire : on éteint le contrôleur.
                let mut conn = out.lock().unwrap();
                for m in apc::Leds::off().diff(last.as_ref()) {
                    let _ = conn.send(&m);
                }
            })
            .map_err(|e| e.to_string())?;

        Ok(Self { shared, _input: input, led_thread: Some(led_thread) })
    }

    pub fn status(&self) -> MidiStatus {
        self.shared.status.lock().unwrap().clone()
    }
}

impl Drop for ApcLink {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.led_thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apc_detection_skips_secondary_ports() {
        let p = MidiPorts {
            inputs: vec!["Clavier USB".into(), "MIDIIN2 (APC mini mk2)".into(), "APC mini mk2".into()],
            outputs: vec!["MIDIOUT2 (APC mini mk2)".into(), "APC mini mk2".into(), "Microsoft GS Wavetable Synth".into()],
        };
        assert_eq!(find_apc(&p), Some(("APC mini mk2".into(), "APC mini mk2".into())));
        let none = MidiPorts { inputs: vec!["Clavier USB".into()], outputs: vec![] };
        assert_eq!(find_apc(&none), None);
    }

    #[test]
    fn listing_ports_works_on_this_machine() {
        // Énumère seulement (n'ouvre rien). Sur une machine sans contrôleur, la liste peut être vide.
        let p = list_ports().expect("le sous-système MIDI de Windows doit répondre");
        eprintln!("entrées MIDI : {:?} ; sorties : {:?}", p.inputs, p.outputs);
    }
}
