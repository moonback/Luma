//! Capture audio pour le mode Live : son de l'ordinateur (loopback WASAPI : flux d'entrée ouvert
//! sur la sortie par défaut) ou une entrée micro / ligne.
//! Le callback cpal ne fait que copier vers une file (`try_send`) ; l'analyse tourne dans son propre fil.

use crate::analysis::LiveAnalyzer;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use luma_model::AudioFeatures;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CaptureSource {
    /// Ce que joue l'ordinateur (sortie par défaut, en loopback).
    System,
    /// Micro ou entrée ligne, par son nom.
    Input { name: String },
}

/// Noms des entrées audio (micro, ligne) de l'ordinateur.
pub fn input_devices() -> Vec<String> {
    let host = cpal::default_host();
    host.input_devices().map(|it| it.filter_map(|d| d.description().ok().map(|x| x.name().to_string())).collect()).unwrap_or_default()
}

/// Capture en cours ; s'arrête quand elle est relâchée.
pub struct Capture {
    pub device: String,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    error: Arc<Mutex<Option<String>>>,
}

impl Capture {
    pub fn error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|e| e.clone())
    }

    /// Ouvre la source et appelle `sink` avec les mesures, environ 40 fois par seconde.
    pub fn start(source: &CaptureSource, mut sink: impl FnMut(AudioFeatures) + Send + 'static) -> Result<Capture, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let error = Arc::new(Mutex::new(None));
        let (tx, rx): (SyncSender<Vec<f32>>, Receiver<Vec<f32>>) = mpsc::sync_channel(256);
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(String, u32), String>>();
        let (stop_c, err_c, src) = (stop.clone(), error.clone(), source.clone());
        let capture = std::thread::Builder::new()
            .name("luma-audio-in".into())
            .spawn(move || {
                let stream = match open_input(&src, tx, err_c) {
                    Ok((s, name, rate)) => {
                        let _ = ready_tx.send(Ok((name, rate)));
                        s
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                while !stop_c.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(50));
                }
                drop(stream);
            })
            .map_err(|e| e.to_string())?;
        let (device, rate) = match ready_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(r) => r?,
            Err(_) => return Err("l'entrée audio ne répond pas".into()),
        };
        let stop_a = stop.clone();
        let analysis = std::thread::Builder::new()
            .name("luma-audio-analysis".into())
            .spawn(move || {
                let mut live = LiveAnalyzer::new(rate);
                let mut last = Instant::now();
                while !stop_a.load(Ordering::SeqCst) {
                    match rx.recv_timeout(Duration::from_millis(100)) {
                        Ok(chunk) => live.push(&chunk),
                        Err(mpsc::RecvTimeoutError::Timeout) => live.push(&vec![0.0; rate as usize / 10]), // rien ne joue : silence
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                    if last.elapsed() >= Duration::from_millis(25) {
                        last = Instant::now();
                        sink(live.take());
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Capture { device, stop, threads: vec![capture, analysis], error })
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

fn open_input(source: &CaptureSource, tx: SyncSender<Vec<f32>>, error: Arc<Mutex<Option<String>>>) -> Result<(cpal::Stream, String, u32), String> {
    let host = cpal::default_host();
    let (device, config, label) = match source {
        CaptureSource::System => {
            // WASAPI : un flux d'entrée sur un périphérique de sortie capture ce qu'il joue (loopback).
            let d = host.default_output_device().ok_or("aucune sortie audio à capturer sur cet ordinateur")?;
            let c = d.default_output_config().map_err(|e| format!("son de l'ordinateur : {e}"))?;
            let name = d.description().map(|x| x.name().to_string()).unwrap_or_default();
            (d, c, format!("Son de l'ordinateur ({name})"))
        }
        CaptureSource::Input { name } => {
            let d = host
                .input_devices()
                .map_err(|e| e.to_string())?
                .find(|d| d.description().is_ok_and(|x| x.name() == name))
                .ok_or_else(|| format!("{name} : entrée introuvable"))?;
            let c = d.default_input_config().map_err(|e| format!("{name} : {e}"))?;
            (d, c, name.clone())
        }
    };
    let format = config.sample_format();
    let config: cpal::StreamConfig = config.into();
    let (channels, rate) = (config.channels as usize, config.sample_rate);
    let err_fn = move |e: cpal::Error| {
        if let Ok(mut slot) = error.lock() {
            *slot = Some(e.to_string());
        }
    };
    // Downmix mono puis envoi sans attente : si l'analyse prend du retard, le paquet est abandonné.
    fn send<T: Copy>(data: &[T], channels: usize, tx: &SyncSender<Vec<f32>>, conv: fn(T) -> f32) {
        let mono = data.chunks(channels.max(1)).map(|f| f.iter().map(|&s| conv(s)).sum::<f32>() / channels.max(1) as f32).collect();
        let _ = tx.try_send(mono);
    }
    use cpal::SampleFormat as F;
    let stream = match format {
        F::F32 => device.build_input_stream(config, move |d: &[f32], _: &cpal::InputCallbackInfo| send(d, channels, &tx, |s| s), err_fn, None),
        F::I16 => device.build_input_stream(config, move |d: &[i16], _: &cpal::InputCallbackInfo| send(d, channels, &tx, |s| s as f32 / 32768.0), err_fn, None),
        F::I32 => device.build_input_stream(config, move |d: &[i32], _: &cpal::InputCallbackInfo| send(d, channels, &tx, |s| (s as f64 / 2_147_483_648.0) as f32), err_fn, None),
        other => return Err(format!("format d'entrée audio non pris en charge : {other}")),
    }
    .map_err(|e| format!("{label} : {e}"))?;
    stream.play().map_err(|e| format!("{label} : {e}"))?;
    Ok((stream, label, rate))
}
