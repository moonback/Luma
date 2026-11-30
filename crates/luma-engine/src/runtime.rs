//! Exécution temps réel : un thread moteur cadencé et un thread de sortie par backend.
//! L'interface lit un instantané (ArcSwap) sans jamais bloquer le tick : si elle gèle,
//! la lumière continue de sortir (architecture.md § 4.3).

use crate::ai::LiveView;
use crate::timeline::{RecTake, RecView};
use crate::{Command, CommandError, Engine, FixtureView, SurfaceView};
use arc_swap::ArcSwap;
use luma_dmx::{DmxOutput, LinkStatus};
use luma_model::DmxFrame;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Serialize, Clone, Debug)]
pub struct OutputInfo {
    pub name: String,
    pub status: LinkStatus,
    pub frames_sent: u64,
    pub last_error: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Stats {
    pub fps: u32,
    pub ticks: u64,
    /// Retard maximal du tick sur sa date prévue depuis le démarrage (µs).
    pub max_late_us: u64,
    /// Retard moyen glissant (µs).
    pub avg_late_us: u64,
}

#[derive(Serialize, Clone, Debug)]
pub struct Snapshot {
    pub surface: SurfaceView,
    pub fixtures: Vec<FixtureView>,
    pub output: OutputInfo,
    pub stats: Stats,
    /// Position du média (horloge maître), None hors lecture.
    pub media_ms: Option<u64>,
    pub rec: Option<RecView>,
    pub live: LiveView,
    /// Dernière passe REC terminée (lue par l'application, pas envoyée à l'interface).
    #[serde(skip)]
    pub take: Option<Arc<RecTake>>,
}

struct OutputShared {
    name: Mutex<String>,
    status: Mutex<LinkStatus>,
    frames: AtomicU64,
    last_error: Mutex<Option<String>>,
}

pub struct EngineHandle {
    tx: Sender<Command>,
    swap: Sender<Box<dyn DmxOutput>>,
    snapshot: Arc<ArcSwap<Snapshot>>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl EngineHandle {
    /// Valide puis met la commande en file. Le moteur l'applique au prochain tick.
    pub fn send(&self, cmd: Command) -> Result<(), CommandError> {
        cmd.check()?;
        self.tx.send(cmd).map_err(|_| CommandError("moteur arrêté".into()))
    }

    /// Remplace la sortie DMX à chaud (le moteur ne s'arrête pas). L'ancienne sortie est fermée.
    pub fn set_output(&self, output: Box<dyn DmxOutput>) -> Result<(), CommandError> {
        self.swap.send(output).map_err(|_| CommandError("moteur arrêté".into()))
    }

    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.snapshot.load_full()
    }

    /// Arrêt propre : le dernier état reste tenu par l'interface DMX (comportement « hold »).
    pub fn shutdown(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

impl Drop for EngineHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// Horloge maître absente (aucun média) dans l'atomique partagé.
pub const NO_CLOCK: u64 = u64::MAX;

/// Démarre le moteur à `fps` images par seconde (25..=44) avec une sortie.
pub fn spawn(engine: Engine, output: Box<dyn DmxOutput>, fps: u32) -> EngineHandle {
    spawn_with_clock(engine, output, fps, Arc::new(AtomicU64::new(NO_CLOCK)))
}

/// Idem, avec la position du lecteur audio comme horloge maître (lue avant chaque tick, sans verrou).
pub fn spawn_with_clock(mut engine: Engine, mut output: Box<dyn DmxOutput>, fps: u32, clock: Arc<AtomicU64>) -> EngineHandle {
    let fps = fps.clamp(25, 44);
    let (tx, rx): (Sender<Command>, Receiver<Command>) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let shared = Arc::new(OutputShared {
        name: Mutex::new(output.name()),
        status: Mutex::new(output.status()),
        frames: AtomicU64::new(0),
        last_error: Mutex::new(None),
    });

    let first = {
        let out = engine.tick(0);
        Snapshot {
            surface: engine.surface(),
            fixtures: out.fixtures,
            output: OutputInfo { name: output.name(), status: output.status(), frames_sent: 0, last_error: None },
            stats: Stats { fps, ..Default::default() },
            media_ms: None,
            rec: None,
            live: engine.live_view(),
            take: None,
        }
    };
    let snapshot = Arc::new(ArcSwap::from_pointee(first));

    // Thread de sortie : envoie la dernière trame reçue. File de 1 : si la sortie traîne,
    // les trames intermédiaires sont abandonnées plutôt que mises en retard.
    let (ftx, frx): (SyncSender<DmxFrame>, Receiver<DmxFrame>) = mpsc::sync_channel(1);
    let (swap_tx, swap_rx): (Sender<Box<dyn DmxOutput>>, Receiver<Box<dyn DmxOutput>>) = mpsc::channel();
    let out_shared = shared.clone();
    let out_thread = thread::Builder::new()
        .name("luma-dmx-out".into())
        .spawn(move || {
            for frame in frx {
                // Changement de sortie demandé : l'ancienne est libérée (port / socket fermés) ici.
                while let Ok(next) = swap_rx.try_recv() {
                    output = next;
                    *out_shared.name.lock().unwrap() = output.name();
                    *out_shared.last_error.lock().unwrap() = None;
                }
                match output.send(&frame) {
                    Ok(()) => {
                        out_shared.frames.fetch_add(1, Ordering::Relaxed);
                        *out_shared.last_error.lock().unwrap() = None;
                    }
                    Err(e) => *out_shared.last_error.lock().unwrap() = Some(e.0),
                }
                *out_shared.status.lock().unwrap() = output.status();
            }
        })
        .expect("thread de sortie");

    let snap = snapshot.clone();
    let stop_e = stop.clone();
    let engine_thread = thread::Builder::new()
        .name("luma-engine".into())
        .spawn(move || {
            let _timer = HighResTimer::new();
            let period = Duration::from_micros(1_000_000 / fps as u64);
            let start = Instant::now();
            let mut deadline = start + period;
            let mut stats = Stats { fps, ..Default::default() };
            let mut last = start;
            while !stop_e.load(Ordering::SeqCst) {
                sleep_until(deadline);
                let now = Instant::now();
                let late = now.saturating_duration_since(deadline).as_micros() as u64;
                stats.max_late_us = stats.max_late_us.max(late);
                stats.avg_late_us = (stats.avg_late_us * 15 + late) / 16;
                stats.ticks += 1;

                while let Ok(cmd) = rx.try_recv() {
                    // Déjà validée par send() ; une erreur ici ne peut venir que d'un état incohérent.
                    if let Err(e) = engine.apply(cmd) {
                        *shared.last_error.lock().unwrap() = Some(e.0);
                    }
                }
                let dt = now.duration_since(last).as_millis() as u32;
                last = now;
                let ms = clock.load(Ordering::Relaxed);
                engine.set_media_clock((ms != NO_CLOCK).then_some(ms));
                let out = engine.tick(dt);
                match ftx.try_send(out.frame) {
                    Ok(()) | Err(TrySendError::Full(_)) => {}
                    Err(TrySendError::Disconnected(_)) => break,
                }
                snap.store(Arc::new(Snapshot {
                    surface: engine.surface(),
                    fixtures: out.fixtures,
                    output: OutputInfo {
                        name: shared.name.lock().unwrap().clone(),
                        status: *shared.status.lock().unwrap(),
                        frames_sent: shared.frames.load(Ordering::Relaxed),
                        last_error: shared.last_error.lock().unwrap().clone(),
                    },
                    stats: stats.clone(),
                    media_ms: engine.media_ms(),
                    rec: engine.rec_view(),
                    live: engine.live_view(),
                    take: engine.take(),
                }));
                // Échéance absolue : pas de dérive cumulée. Si on a pris plus d'une période de retard, on se recale.
                deadline += period;
                if Instant::now() > deadline + period {
                    deadline = Instant::now() + period;
                }
            }
        })
        .expect("thread moteur");

    EngineHandle { tx, swap: swap_tx, snapshot, stop, threads: vec![engine_thread, out_thread] }
}

fn sleep_until(deadline: Instant) {
    loop {
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        let left = deadline - now;
        if left > Duration::from_millis(2) {
            thread::sleep(left - Duration::from_millis(1));
        } else {
            thread::yield_now();
        }
    }
}

/// Résolution du minuteur système à 1 ms le temps du moteur (sinon ~15,6 ms sous Windows).
struct HighResTimer;
impl HighResTimer {
    fn new() -> Self {
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::Media::timeBeginPeriod(1);
        }
        HighResTimer
    }
}
impl Drop for HighResTimer {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::Media::timeEndPeriod(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::sample_patch;
    use luma_dmx::Simulation;

    #[test]
    fn engine_survives_ui_freeze_and_applies_commands() {
        let (sim, probe) = Simulation::new();
        let mut engine = Engine::new();
        engine.apply(Command::SetPatch { patch: sample_patch() }).unwrap();
        let h = spawn(engine, Box::new(sim), 40);
        h.send(Command::PadPress { col: 1, row: 2 }).unwrap();
        h.send(Command::Fader { col: 1, value: 100 }).unwrap();

        // « Interface gelée » : personne ne lit l'instantané pendant 500 ms.
        thread::sleep(Duration::from_millis(500));
        let frames = probe.frames.load(Ordering::Relaxed);
        assert!(frames >= 15, "seulement {frames} trames en 500 ms à 40 fps");
        assert_eq!(probe.last.lock().unwrap().get(1, 1), 255, "la commande n'a pas atteint la sortie");

        let s = h.snapshot();
        assert_eq!(s.output.status, LinkStatus::Simulation);
        assert_eq!(s.surface.columns[0].level, 100);
        eprintln!(
            "cadence : {} ticks, retard moyen {} µs, max {} µs, {} trames envoyées",
            s.stats.ticks, s.stats.avg_late_us, s.stats.max_late_us, s.output.frames_sent
        );
        h.shutdown();
    }

    #[test]
    fn output_can_be_swapped_while_running() {
        let (a, pa) = Simulation::new();
        let (b, pb) = Simulation::new();
        let mut engine = Engine::new();
        engine.apply(Command::SetPatch { patch: sample_patch() }).unwrap();
        let h = spawn(engine, Box::new(a), 40);
        thread::sleep(Duration::from_millis(150));
        h.set_output(Box::new(b)).unwrap();
        h.send(Command::Fader { col: 1, value: 100 }).unwrap();
        thread::sleep(Duration::from_millis(200));
        let a_frames = pa.frames.load(Ordering::Relaxed);
        thread::sleep(Duration::from_millis(150));
        assert_eq!(pa.frames.load(Ordering::Relaxed), a_frames, "l'ancienne sortie ne doit plus rien recevoir");
        assert!(pb.frames.load(Ordering::Relaxed) >= 5, "la nouvelle sortie doit recevoir les trames");
        assert_eq!(pb.last.lock().unwrap().get(1, 1), 255);
        h.shutdown();
    }

    #[test]
    fn invalid_command_is_refused_before_queueing() {
        let (sim, _) = Simulation::new();
        let h = spawn(Engine::new(), Box::new(sim), 40);
        assert!(h.send(Command::Fader { col: 0, value: 10 }).is_err());
        h.shutdown();
    }
}
