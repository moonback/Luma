//! Sorties DMX derrière une seule interface.
//! Phase build : seule la sortie Simulation existe. Art-Net et USB-DMX arrivent en phase backend,
//! derrière ce même trait ; rien n'est donc émis sur le réseau ni sur un port COM pour l'instant.

use luma_model::DmxFrame;
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Statut affiché. « Connected » n'est autorisé que sur preuve venant de l'appareil
/// (architecture.md § 8.4) ; la simulation n'est jamais « connectée ».
#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum LinkStatus {
    Simulation,
    Connected,
    Unconfirmed,
    Disconnected,
    Busy,
    Off,
}

#[derive(Debug)]
pub struct OutputError(pub String);

pub trait DmxOutput: Send {
    fn name(&self) -> String;
    fn send(&mut self, frame: &DmxFrame) -> Result<(), OutputError>;
    fn status(&self) -> LinkStatus;
}

/// Compteurs partagés de la simulation, lisibles depuis l'app et les tests.
#[derive(Default)]
pub struct SimulationProbe {
    pub frames: AtomicU64,
    pub last: Mutex<DmxFrame>,
}

/// Sortie simulée : garde la dernière trame et compte les envois. Aucune émission physique.
pub struct Simulation {
    probe: Arc<SimulationProbe>,
}

impl Simulation {
    pub fn new() -> (Self, Arc<SimulationProbe>) {
        let probe = Arc::new(SimulationProbe::default());
        (Self { probe: probe.clone() }, probe)
    }
}

impl DmxOutput for Simulation {
    fn name(&self) -> String {
        "Simulation".into()
    }
    fn send(&mut self, frame: &DmxFrame) -> Result<(), OutputError> {
        *self.probe.last.lock().map_err(|_| OutputError("verrou empoisonné".into()))? = frame.clone();
        self.probe.frames.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
    fn status(&self) -> LinkStatus {
        LinkStatus::Simulation
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulation_keeps_last_frame_and_never_claims_connected() {
        let (mut sim, probe) = Simulation::new();
        let mut f = DmxFrame::default();
        f.0[0][0] = 255;
        sim.send(&f).unwrap();
        sim.send(&f).unwrap();
        assert_eq!(probe.frames.load(Ordering::Relaxed), 2);
        assert_eq!(probe.last.lock().unwrap().get(1, 1), 255);
        assert_eq!(sim.status(), LinkStatus::Simulation);
    }
}
