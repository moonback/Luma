// Pas de console en version publiée.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod show;

use luma_engine::runtime::Snapshot;
use luma_engine::Command;
use luma_model::{builtin_profiles, Fixture, MemBehavior, Memory, Profile};
use luma_store::library::FixtureLibrary;
use luma_dmx::artnet::Node;
use luma_dmx::usb::PortInfo;
use luma_midi::{MidiPorts, MidiStatus};
use show::{AddFixtures, App, OutputChoice, OutputState, PatchView, RecoveryInfo, ShowInfo};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::ipc::Channel;
use tauri::{Manager, State, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

struct AppState {
    app: Mutex<App>,
    subs: Mutex<HashMap<u32, Arc<AtomicBool>>>,
    next_sub: AtomicU32,
    library: Mutex<FixtureLibrary>,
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
fn library_search(state: State<AppState>, query: String, limit: Option<usize>) -> Res<Vec<Profile>> {
    state.library.lock().map_err(|_| "bibliothèque indisponible".to_string())?
        .search(&query, limit.unwrap_or(50)).map_err(|e| e.to_string())
}

#[tauri::command]
fn library_import_profile(state: State<AppState>, profile: Profile) -> Res<Profile> {
    let mut library = state.library.lock().map_err(|_| "bibliothèque indisponible".to_string())?;
    library.upsert_profile(&profile).map_err(|e| e.to_string())?;
    Ok(profile)
}

#[tauri::command]
fn library_import_qxf(state: State<AppState>, xml: String) -> Res<Profile> {
    let profile = luma_store::qxf::parse_qxf(&xml)?;
    let mut library = state.library.lock().map_err(|_| "bibliothèque indisponible".to_string())?;
    library.upsert_profile(&profile).map_err(|e| e.to_string())?;
    Ok(profile)
}

#[tauri::command]
fn library_import_ofl(state: State<AppState>, json: String) -> Res<Profile> {
    let profile = luma_store::ofl::parse_ofl(&json)?;
    let mut library = state.library.lock().map_err(|_| "bibliothèque indisponible".to_string())?;
    library.upsert_profile(&profile).map_err(|e| e.to_string())?;
    Ok(profile)
}

#[tauri::command]
fn library_import_ofl_batch(state: State<AppState>, documents: Vec<String>) -> Res<Vec<Profile>> {
    let profiles = documents.iter().map(|json| luma_store::ofl::parse_ofl(json)).collect::<Result<Vec<_>, _>>()?;
    let mut library = state.library.lock().map_err(|_| "bibliothèque indisponible".to_string())?;
    for profile in &profiles { library.upsert_profile(profile).map_err(|e| e.to_string())?; }
    Ok(profiles)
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
    lock(&state)?.patch_undo()
}

#[tauri::command]
fn patch_redo(state: State<AppState>) -> Res<PatchView> {
    lock(&state)?.patch_redo()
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

fn main() {
    let data_root = std::env::var_os("APPDATA").or_else(|| std::env::var_os("LOCALAPPDATA"))
        .map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let mut library = FixtureLibrary::open(&data_root.join("Luma").join("library.db"))
        .expect("ouverture de la bibliothèque de projecteurs");
    for profile in builtin_profiles() {
        library.upsert_profile(&profile).expect("initialisation des profils intégrés");
    }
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
        .manage(AppState { app: Mutex::new(app), subs: Mutex::new(HashMap::new()), next_sub: AtomicU32::new(1), library: Mutex::new(library) })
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
            library_search,
            library_import_profile,
            library_import_qxf,
            library_import_ofl,
            library_import_ofl_batch,
            patch_add,
            patch_update_fixture,
            patch_set_groups,
            patch_delete,
            patch_undo,
            patch_redo,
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
            memory_delete
        ])
        .setup(|app| {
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
