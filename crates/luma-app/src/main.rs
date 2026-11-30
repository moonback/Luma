// Pas de console en version publiée.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod library;
mod media;
mod show;
mod timeline;

use luma_engine::runtime::Snapshot;
use luma_engine::Command;
use luma_model::{Effect, Fixture, MemBehavior, Memory, PlaylistItem, Position, Profile};
use luma_dmx::artnet::Node;
use luma_dmx::usb::PortInfo;
use luma_midi::{MidiPorts, MidiStatus};
use media::{PendingLoad, PlaylistEntry, TransportView};
use luma_model::Sequence;
use show::{AddFixtures, AnalysisView, App, EffectsState, LiveConfig, LiveSource, LiveState, OutputChoice, OutputState, PatchView, PendingAnalysis, RecoveryInfo, ShowInfo, TimelineData, WizardRow};
use timeline::{GenOptions, Imported};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

struct AppState {
    app: Mutex<App>,
    subs: Mutex<HashMap<u32, Arc<AtomicBool>>>,
    next_sub: AtomicU32,
}

type Res<T> = Result<T, String>;

fn lock<'a>(s: &'a State<AppState>) -> Res<std::sync::MutexGuard<'a, App>> {
    s.app.lock().map_err(|_| "état de l'application indisponible".to_string())
}

#[tauri::command]
fn engine_command(state: State<AppState>, cmd: Command) -> Res<()> {
    lock(&state)?.command(cmd)
}

/// Flux d'instantanés vers l'interface à ~30 Hz.
/// shortcut: JSON par instantané (quelques Ko) ; passer en octets bruts si le profilage le demande.
#[tauri::command]
fn subscribe(state: State<AppState>, on_snapshot: Channel<Snapshot>) -> Res<u32> {
    let engine = lock(&state)?.engine();
    let id = state.next_sub.fetch_add(1, Ordering::Relaxed);
    eprintln!("[luma] interface abonnée au flux (n°{id})");
    let stop = Arc::new(AtomicBool::new(false));
    state.subs.lock().map_err(|e| e.to_string())?.insert(id, stop.clone());
    std::thread::Builder::new()
        .name(format!("luma-ui-stream-{id}"))
        .spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                // Le moteur ne dépend jamais de ce thread : s'il bloque, la sortie DMX continue.
                if on_snapshot.send((*engine.snapshot()).clone()).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(33));
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(id)
}

#[tauri::command]
fn unsubscribe(state: State<AppState>, id: u32) -> Res<()> {
    if let Some(stop) = state.subs.lock().map_err(|e| e.to_string())?.remove(&id) {
        stop.store(true, Ordering::Relaxed);
        eprintln!("[luma] abonnement n°{id} fermé");
    }
    Ok(())
}

#[tauri::command]
fn show_info(state: State<AppState>) -> Res<ShowInfo> {
    let info = lock(&state)?.info();
    eprintln!("[luma] show_info : « {} »{}", info.name, if info.dirty { " (non enregistré)" } else { "" });
    Ok(info)
}

#[tauri::command]
fn show_new(state: State<AppState>) -> Res<ShowInfo> {
    lock(&state)?.new_show()
}

#[tauri::command]
fn show_open(state: State<AppState>, path: PathBuf) -> Res<ShowInfo> {
    lock(&state)?.open_show(&path)
}

#[tauri::command]
fn show_save(state: State<AppState>, path: Option<PathBuf>) -> Res<ShowInfo> {
    lock(&state)?.save_show(path.as_deref())
}

#[tauri::command]
fn patch_get(state: State<AppState>) -> Res<PatchView> {
    lock(&state)?.patch()
}

#[tauri::command]
fn profiles_list(state: State<AppState>) -> Res<Vec<Profile>> {
    Ok(lock(&state)?.profiles())
}

#[tauri::command]
fn patch_add(state: State<AppState>, req: AddFixtures) -> Res<PatchView> {
    lock(&state)?.add_fixtures(req)
}

#[tauri::command]
fn patch_update_fixture(state: State<AppState>, fixture: Fixture) -> Res<PatchView> {
    lock(&state)?.update_fixture(fixture)
}

#[tauri::command]
fn patch_set_groups(state: State<AppState>, fixture_id: String, group_ids: Vec<String>) -> Res<PatchView> {
    lock(&state)?.set_fixture_groups(&fixture_id, &group_ids)
}

#[tauri::command]
fn patch_delete(state: State<AppState>, ids: Vec<String>) -> Res<PatchView> {
    lock(&state)?.delete_fixtures(&ids)
}

#[tauri::command]
fn patch_undo(state: State<AppState>) -> Res<PatchView> {
    lock(&state)?.undo()
}

#[tauri::command]
fn patch_redo(state: State<AppState>) -> Res<PatchView> {
    lock(&state)?.redo()
}

#[tauri::command]
fn patch_duplicate(state: State<AppState>, ids: Vec<String>) -> Res<PatchView> {
    lock(&state)?.duplicate_fixtures(&ids)
}

#[tauri::command]
fn patch_rename(state: State<AppState>, ids: Vec<String>, base: String) -> Res<PatchView> {
    lock(&state)?.rename_fixtures(&ids, &base)
}

#[tauri::command]
fn group_add(state: State<AppState>, name: String) -> Res<PatchView> {
    lock(&state)?.add_group(&name)
}

#[tauri::command]
fn group_rename(state: State<AppState>, id: String, name: String) -> Res<PatchView> {
    lock(&state)?.rename_group(&id, &name)
}

#[tauri::command]
fn group_delete(state: State<AppState>, id: String) -> Res<PatchView> {
    lock(&state)?.delete_group(&id)
}

#[tauri::command]
fn patch_export(state: State<AppState>, path: PathBuf) -> Res<()> {
    lock(&state)?.export_patch(&path)
}

#[tauri::command]
fn patch_import(state: State<AppState>, path: PathBuf) -> Res<PatchView> {
    lock(&state)?.import_patch(&path)
}

#[tauri::command]
fn library_import_qxf(state: State<AppState>, path: PathBuf) -> Res<Profile> {
    let r = lock(&state)?.import_qxf(&path);
    match &r {
        Ok(p) => eprintln!("[luma] profil importé : {} {} ({} modes)", p.manufacturer, p.model, p.modes.len()),
        Err(e) => eprintln!("[luma] import .qxf refusé : {e}"),
    }
    r
}

#[tauri::command]
fn profile_save(state: State<AppState>, profile: Profile) -> Res<Profile> {
    lock(&state)?.save_profile(profile)
}

#[tauri::command]
fn profile_delete(state: State<AppState>, id: String) -> Res<()> {
    lock(&state)?.delete_profile(&id)
}

#[tauri::command]
fn patch_wizard(state: State<AppState>, rows: Vec<WizardRow>) -> Res<PatchView> {
    lock(&state)?.patch_wizard(&rows)
}

#[tauri::command]
fn patch_demo(state: State<AppState>) -> Res<PatchView> {
    lock(&state)?.demo_patch()
}

#[tauri::command]
fn patch_move(state: State<AppState>, moves: Vec<(String, f32, f32)>) -> Res<PatchView> {
    lock(&state)?.move_fixtures(&moves)
}

#[tauri::command]
fn patch_export_csv(state: State<AppState>, path: PathBuf) -> Res<()> {
    lock(&state)?.export_patch_csv(&path)
}

#[tauri::command]
fn effects_get(state: State<AppState>) -> Res<EffectsState> {
    lock(&state)?.effects()
}

#[tauri::command]
fn effect_save(state: State<AppState>, effect: Effect) -> Res<EffectsState> {
    lock(&state)?.save_effect(effect)
}

#[tauri::command]
fn effect_delete(state: State<AppState>, id: String) -> Res<EffectsState> {
    lock(&state)?.delete_effect(&id)
}

#[tauri::command]
fn effect_slot_set(state: State<AppState>, slot: u8, effect_id: Option<String>) -> Res<EffectsState> {
    lock(&state)?.set_effect_slot(slot, effect_id)
}

#[tauri::command]
fn effects_restore_factory(state: State<AppState>) -> Res<EffectsState> {
    lock(&state)?.restore_factory_effects()
}

#[tauri::command]
fn positions_list(state: State<AppState>) -> Res<Vec<Position>> {
    lock(&state)?.positions()
}

#[tauri::command]
fn position_record(state: State<AppState>, name: String, fixtures: Vec<String>) -> Res<Vec<Position>> {
    lock(&state)?.record_position(&name, &fixtures)
}

#[tauri::command]
fn position_delete(state: State<AppState>, id: String) -> Res<Vec<Position>> {
    lock(&state)?.delete_position(&id)
}

#[tauri::command]
fn output_state(state: State<AppState>) -> Res<OutputState> {
    Ok(lock(&state)?.output_state())
}

#[tauri::command]
fn output_ports(state: State<AppState>) -> Res<Vec<PortInfo>> {
    Ok(lock(&state)?.output_ports())
}

#[tauri::command]
fn output_connect(state: State<AppState>, choice: OutputChoice) -> Res<OutputState> {
    let r = lock(&state)?.connect_output(choice);
    match &r {
        Ok(s) => eprintln!("[luma] sortie : {:?}", s.current),
        Err(e) => eprintln!("[luma] sortie refusée : {e}"),
    }
    r
}

/// Recherche des nodes Art-Net (ArtPoll en diffusion) ; attend 1,5 s les réponses.
/// Le verrou de l'application n'est pas tenu pendant l'attente.
#[tauri::command]
async fn artnet_discover(state: State<'_, AppState>, also: Vec<std::net::Ipv4Addr>) -> Res<Vec<Node>> {
    let svc = lock(&state)?.artnet_service()?;
    svc.poll(&also)?;
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(Duration::from_millis(1500));
        svc.nodes()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn midi_ports(state: State<AppState>) -> Res<MidiPorts> {
    lock(&state)?.midi_ports()
}

#[tauri::command]
fn midi_connect(state: State<AppState>, input: String, output: String) -> Res<MidiStatus> {
    lock(&state)?.midi_connect(&input, &output)
}

#[tauri::command]
fn midi_disconnect(state: State<AppState>) -> Res<()> {
    lock(&state)?.midi_disconnect();
    Ok(())
}

#[tauri::command]
fn midi_status(state: State<AppState>) -> Res<Option<MidiStatus>> {
    Ok(lock(&state)?.midi_status())
}

#[tauri::command]
fn recovery_check(state: State<AppState>) -> Res<Option<RecoveryInfo>> {
    Ok(lock(&state)?.recovery_check())
}

#[tauri::command]
fn recovery_restore(state: State<AppState>) -> Res<ShowInfo> {
    lock(&state)?.recovery_restore()
}

#[tauri::command]
fn recovery_discard(state: State<AppState>) -> Res<()> {
    lock(&state)?.recovery_discard();
    Ok(())
}

#[tauri::command]
fn memories_list(state: State<AppState>) -> Res<Vec<Memory>> {
    lock(&state)?.memories()
}

#[tauri::command]
fn memory_record(state: State<AppState>, page: u8, col: u8, row: u8) -> Res<Vec<Memory>> {
    lock(&state)?.record_memory(page, col, row)
}

#[tauri::command]
fn memory_update(state: State<AppState>, page: u8, col: u8, row: u8, name: Option<String>, behavior: Option<MemBehavior>, fade_ms: Option<u32>) -> Res<Vec<Memory>> {
    lock(&state)?.update_memory(page, col, row, name, behavior, fade_ms)
}

#[tauri::command]
fn memory_delete(state: State<AppState>, page: u8, col: u8, row: u8) -> Res<Vec<Memory>> {
    lock(&state)?.delete_memory(page, col, row)
}

#[tauri::command]
fn memory_color(state: State<AppState>, page: u8, col: u8, row: u8, color: Option<luma_model::Rgb>) -> Res<Vec<Memory>> {
    lock(&state)?.set_memory_color(page, col, row, color)
}

#[tauri::command]
fn memory_move(state: State<AppState>, from: (u8, u8, u8), to: (u8, u8, u8)) -> Res<Vec<Memory>> {
    lock(&state)?.move_memory(from, to)
}

// ---------- Playlist et transport ----------

/// Décode le morceau hors du verrou de l'application, puis le confie au transport.
fn spawn_load(handle: AppHandle, p: Option<PendingLoad>) {
    let Some(p) = p else { return };
    let _ = std::thread::Builder::new().name("luma-audio-load".into()).spawn(move || {
        let track = luma_audio::Track::open(&p.path);
        if let Err(e) = &track {
            eprintln!("[luma] lecture impossible : {e}");
        }
        if let Ok(mut a) = handle.state::<AppState>().app.lock() {
            a.transport_loaded(&p, track);
        }
    });
}

#[tauri::command]
fn playlist_get(state: State<AppState>) -> Res<Vec<PlaylistEntry>> {
    lock(&state)?.playlist()
}

#[tauri::command]
fn playlist_add(state: State<AppState>, paths: Vec<PathBuf>) -> Res<Vec<PlaylistEntry>> {
    lock(&state)?.playlist_add(&paths)
}

#[tauri::command]
fn playlist_add_pause(state: State<AppState>, duration_ms: Option<u64>) -> Res<Vec<PlaylistEntry>> {
    lock(&state)?.playlist_add_pause(duration_ms)
}

#[tauri::command]
fn playlist_update(state: State<AppState>, item: PlaylistItem) -> Res<Vec<PlaylistEntry>> {
    lock(&state)?.playlist_update(item)
}

#[tauri::command]
fn playlist_delete(state: State<AppState>, id: String) -> Res<Vec<PlaylistEntry>> {
    lock(&state)?.playlist_delete(&id)
}

#[tauri::command]
fn playlist_move(state: State<AppState>, id: String, to: usize) -> Res<Vec<PlaylistEntry>> {
    lock(&state)?.playlist_move(&id, to)
}

#[tauri::command]
fn playlist_locate(state: State<AppState>, id: String, path: PathBuf) -> Res<Vec<PlaylistEntry>> {
    lock(&state)?.playlist_locate(&id, &path)
}

#[tauri::command]
fn transport_get(state: State<AppState>) -> Res<TransportView> {
    Ok(lock(&state)?.transport())
}

#[tauri::command]
fn transport_go(app: AppHandle, state: State<AppState>, index: usize) -> Res<TransportView> {
    let p = lock(&state)?.transport_go(index)?;
    spawn_load(app, p);
    Ok(lock(&state)?.transport())
}

#[tauri::command]
fn transport_step(app: AppHandle, state: State<AppState>, delta: i64) -> Res<TransportView> {
    let p = lock(&state)?.transport_step(delta)?;
    spawn_load(app, p);
    Ok(lock(&state)?.transport())
}

#[tauri::command]
fn transport_toggle(app: AppHandle, state: State<AppState>) -> Res<TransportView> {
    let p = lock(&state)?.transport_toggle()?;
    spawn_load(app, p);
    Ok(lock(&state)?.transport())
}

#[tauri::command]
fn transport_stop(state: State<AppState>) -> Res<TransportView> {
    let mut a = lock(&state)?;
    a.transport_stop();
    Ok(a.transport())
}

#[tauri::command]
fn transport_seek(state: State<AppState>, ms: u64) -> Res<TransportView> {
    let mut a = lock(&state)?;
    a.transport_seek(ms);
    Ok(a.transport())
}

#[tauri::command]
fn transport_master(state: State<AppState>, value: u8) -> Res<TransportView> {
    let mut a = lock(&state)?;
    a.transport_master(value);
    Ok(a.transport())
}

// ---------- Timeline, REC Lumière, analyse (lot 11) ----------

/// Décode et analyse le média hors du verrou de l'application (quelques secondes pour un morceau).
fn spawn_analysis(handle: AppHandle, job: Option<PendingAnalysis>) {
    let Some(job) = job else { return };
    let _ = std::thread::Builder::new().name("luma-analysis".into()).spawn(move || {
        let t0 = std::time::Instant::now();
        let r = luma_audio::Track::open(&job.path).map(|t| luma_audio::analysis::analyze(&t));
        match &r {
            Ok(a) => eprintln!("[luma] analyse : {} ({:?} BPM, {} temps, {} sections) en {} ms", job.path.display(), a.bpm, a.beats_ms.len(), a.sections.len(), t0.elapsed().as_millis()),
            Err(e) => eprintln!("[luma] analyse impossible : {e}"),
        }
        if let Ok(mut a) = handle.state::<AppState>().app.lock() {
            a.analysis_done(&job.item_id, r);
        }
    });
}

#[tauri::command]
fn timeline_get(state: State<AppState>, item_id: String) -> Res<TimelineData> {
    lock(&state)?.timeline(&item_id)
}

#[tauri::command]
fn analysis_get(app: AppHandle, state: State<AppState>, item_id: String, retry: bool) -> Res<AnalysisView> {
    let (view, job) = {
        let mut a = lock(&state)?;
        if retry { a.analysis_retry(&item_id)? } else { a.analysis_request(&item_id)? }
    };
    spawn_analysis(app, job);
    Ok(view)
}

#[tauri::command]
fn sequence_save(state: State<AppState>, item_id: String, sequence: Option<Sequence>) -> Res<Option<Sequence>> {
    lock(&state)?.sequence_save(&item_id, sequence)
}

#[tauri::command]
fn sequence_export(state: State<AppState>, item_id: String, path: PathBuf) -> Res<()> {
    lock(&state)?.sequence_export(&item_id, &path)
}

#[tauri::command]
fn sequence_import(state: State<AppState>, item_id: String, path: PathBuf) -> Res<Imported> {
    lock(&state)?.sequence_import(&item_id, &path)
}

#[tauri::command]
fn sequence_generate(state: State<AppState>, item_id: String, options: GenOptions) -> Res<Sequence> {
    lock(&state)?.sequence_generate(&item_id, &options)
}

#[tauri::command]
fn rec_start(state: State<AppState>, item_id: String, groups: Vec<String>, effects: bool, overwrite: bool) -> Res<()> {
    lock(&state)?.rec_start(&item_id, groups, effects, overwrite)
}

/// Arrête le REC, attend la prise du moteur (sans tenir le verrou), puis l'ajoute à la séquence.
#[tauri::command]
async fn rec_stop(state: State<'_, AppState>, item_id: String) -> Res<Option<Sequence>> {
    let (engine, before) = lock(&state)?.rec_stop()?;
    let take = tauri::async_runtime::spawn_blocking(move || {
        let start = std::time::Instant::now();
        loop {
            if let Some(t) = engine.snapshot().take.clone().filter(|t| Some(t.id) != before) {
                return Ok(t);
            }
            if start.elapsed() > Duration::from_secs(2) {
                return Err("le moteur n'a pas rendu l'enregistrement".to_string());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    let r = lock(&state)?.rec_merge(&item_id, &take);
    eprintln!("[luma] REC : {} blocs de {} à {} ms", take.blocks.len(), take.start_ms, take.end_ms);
    r
}

// ---------- IA lumière et mode Live (lot 12) ----------

#[tauri::command]
fn live_get(state: State<AppState>) -> Res<LiveState> {
    lock(&state)?.live_state()
}

#[tauri::command]
fn live_set(state: State<AppState>, config: LiveConfig) -> Res<LiveState> {
    lock(&state)?.live_set(config)
}

#[tauri::command]
fn live_source(state: State<AppState>, source: Option<LiveSource>) -> Res<LiveState> {
    let r = lock(&state)?.live_source(source);
    match &r {
        Ok(s) => eprintln!("[luma] source Live : {:?}", s.device),
        Err(e) => eprintln!("[luma] source Live refusée : {e}"),
    }
    r
}

#[tauri::command]
fn group_set_max(state: State<AppState>, id: String, level: u8) -> Res<PatchView> {
    lock(&state)?.group_set_max(&id, level)
}

fn main() {
    let settings = std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("Luma").join("settings.json"));
    let mut app = App::start(settings).expect("démarrage du moteur");
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        app = app.with_recovery(PathBuf::from(local).join("Luma").join("recovery"));
    }
    match app.midi_autoconnect() {
        Some(st) => eprintln!("[luma] contrôleur MIDI ouvert : {} ({:?})", st.input, st.link),
        None => eprintln!("[luma] aucun APC mini mk2 détecté"),
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState { app: Mutex::new(app), subs: Mutex::new(HashMap::new()), next_sub: AtomicU32::new(1) })
        // Fermer avec un show non enregistré : on demande avant de perdre le travail.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let dirty = window.state::<AppState>().app.lock().map(|a| a.info().dirty).unwrap_or(false);
                if dirty {
                    api.prevent_close();
                    let w = window.clone();
                    window
                        .dialog()
                        .message("Le show contient des modifications non enregistrées. Fermer Luma quand même ?")
                        .title("Luma")
                        .kind(MessageDialogKind::Warning)
                        .buttons(MessageDialogButtons::OkCancelCustom("Fermer sans enregistrer".into(), "Annuler".into()))
                        .show(move |close| {
                            if close {
                                // Choix explicite de perdre les modifications : la copie de secours part aussi.
                                if let Ok(mut a) = w.state::<AppState>().app.lock() {
                                    a.recovery_discard();
                                }
                                let _ = w.destroy();
                            }
                        });
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            engine_command,
            subscribe,
            unsubscribe,
            show_info,
            show_new,
            show_open,
            show_save,
            patch_get,
            profiles_list,
            patch_add,
            patch_update_fixture,
            patch_set_groups,
            patch_delete,
            patch_undo,
            patch_redo,
            patch_duplicate,
            patch_rename,
            group_add,
            group_rename,
            group_delete,
            patch_export,
            patch_import,
            library_import_qxf,
            profile_save,
            profile_delete,
            patch_wizard,
            patch_demo,
            patch_move,
            patch_export_csv,
            effects_get,
            effect_save,
            effect_delete,
            effect_slot_set,
            effects_restore_factory,
            positions_list,
            position_record,
            position_delete,
            output_state,
            output_ports,
            output_connect,
            artnet_discover,
            midi_ports,
            midi_connect,
            midi_disconnect,
            midi_status,
            recovery_check,
            recovery_restore,
            recovery_discard,
            memories_list,
            memory_record,
            memory_update,
            memory_delete,
            memory_color,
            memory_move,
            playlist_get,
            playlist_add,
            playlist_add_pause,
            playlist_update,
            playlist_delete,
            playlist_move,
            playlist_locate,
            transport_get,
            transport_go,
            transport_step,
            transport_toggle,
            transport_stop,
            transport_seek,
            transport_master,
            timeline_get,
            analysis_get,
            sequence_save,
            sequence_export,
            sequence_import,
            sequence_generate,
            rec_start,
            rec_stop,
            live_get,
            live_set,
            live_source,
            group_set_max
        ])
        .setup(|app| {
            // Enchaînement de la playlist : fin de morceau ou de pause → ligne suivante (20 fois par seconde).
            // Puis la lumière suit le média en cours (séquence, IA par média).
            let h = app.handle().clone();
            std::thread::Builder::new().name("luma-playlist".into()).spawn(move || loop {
                std::thread::sleep(Duration::from_millis(50));
                let (next, job) = match h.state::<AppState>().app.lock() {
                    Ok(mut a) => {
                        let next = a.transport_tick().unwrap_or_else(|e| {
                            a.transport_error(e);
                            None
                        });
                        let job = a.light_tick().unwrap_or_else(|e| {
                            eprintln!("[luma] lumière du média : {e}");
                            None
                        });
                        (next, job)
                    }
                    Err(_) => (None, None),
                };
                spawn_load(h.clone(), next);
                spawn_analysis(h.clone(), job);
            })?;
            // Sauvegarde automatique toutes les 30 s (en plus de celle qui suit chaque modification).
            let handle = app.handle().clone();
            std::thread::Builder::new().name("luma-autosave".into()).spawn(move || loop {
                std::thread::sleep(Duration::from_secs(30));
                let state = handle.state::<AppState>();
                if let Ok(mut a) = state.app.lock() {
                    if let Err(e) = a.autosave() {
                        eprintln!("[luma] sauvegarde automatique impossible : {e}");
                    }
                }
            })?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("erreur au lancement de Luma");
}
