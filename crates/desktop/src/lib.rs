//! Snapshort application shell (desktop + Android + web entry points).
//!
//! One crate, three mains (renamite-editor / repadio / yadaw pattern):
//! desktop and Android run the full native backend, web runs an in-memory
//! backend. File pickers are rlobkit on every platform, polled from the UI
//! pump (yadaw `Picker::poll` pattern).

pub mod control;
pub mod pickers;
pub mod state;
pub mod views;

#[cfg(not(target_arch = "wasm32"))]
mod backend;
#[cfg(target_arch = "wasm32")]
mod backend_wasm;
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
mod voice_model;
#[cfg(target_arch = "wasm32")]
mod wasm_persist;

#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
use anyhow::Result;
#[cfg(not(target_arch = "wasm32"))]
use snapshort_usecases::AppEvent;
use std::rc::Rc;

/// Drain one picker outcome and apply it on the UI thread. Paths dispatch
/// backend commands; the web-only bytes arms go to the in-memory backend.
fn apply_picker_outcome(store: &Rc<state::Store>, outcome: pickers::CompletedPicker) {
    use pickers::CompletedPicker;
    match outcome {
        CompletedPicker::OpenPath(path) => {
            store.dispatch_project(snapshort_usecases::ProjectCommand::Open { path });
        }
        CompletedPicker::ImportPaths(paths) => {
            store.dispatch_asset(snapshort_usecases::AssetCommand::Import { paths });
        }
        CompletedPicker::RelinkAssetPath { asset_id, path } => {
            store.dispatch_asset(snapshort_usecases::AssetCommand::Relink {
                asset_id,
                new_path: path,
            });
        }
        CompletedPicker::RelinkSearchDir(dir) => {
            store.dispatch_asset(snapshort_usecases::AssetCommand::RelinkInFolder { dir });
        }
        CompletedPicker::SavePath { path, markers } => {
            store.dispatch_project(snapshort_usecases::ProjectCommand::SaveAs { path, markers });
        }
        CompletedPicker::ExportPath(path) => {
            store.state.export_output_path.set(Some(path));
            store.state.status_msg.set("Export output selected.".into());
        }
        CompletedPicker::ExportCommandPath { command, path } => {
            store.run_engine_command(
                &command,
                serde_json::json!({"path": path.display().to_string()}),
            );
            store
                .state
                .status_msg
                .set(format!("Exporting via {command}…"));
        }
        CompletedPicker::ImportTimelinePath(path) => {
            store.run_engine_command(
                "timeline.import",
                serde_json::json!({"path": path.display().to_string()}),
            );
            store.state.status_msg.set("Importing timeline…".into());
        }
        CompletedPicker::SaveTextPath { path, text } => {
            #[cfg(not(target_arch = "wasm32"))]
            match std::fs::write(&path, &text) {
                Ok(()) => store
                    .state
                    .status_msg
                    .set(format!("Captions saved to {}", path.display())),
                Err(e) => store
                    .state
                    .status_msg
                    .set(format!("Caption export failed: {e}")),
            }
            #[cfg(target_arch = "wasm32")]
            {
                let _ = (path, text);
                store
                    .state
                    .status_msg
                    .set("Caption export downloads directly on web".into());
            }
        }
        CompletedPicker::SubtitleFilePath(path) => {
            // Captions land as a subtitle track clip through the engine.
            store.run_engine_command(
                "timeline.addSubtitles",
                serde_json::json!({"path": path.display().to_string()}),
            );
        }
        CompletedPicker::SaveDownload { .. }
        | CompletedPicker::OpenBytes { .. }
        | CompletedPicker::ImportBytes(_) => {
            #[cfg(target_arch = "wasm32")]
            {
                // Handled by the wasm pump, which owns the backend.
                store
                    .state
                    .status_msg
                    .set("Internal error: web picker outcome reached the shared applier.".into());
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                store
                    .state
                    .status_msg
                    .set("Download-style picker outcome is web-only.".into());
            }
        }
        CompletedPicker::Cancelled => {}
        CompletedPicker::Failed(e) => {
            store.state.status_msg.set(format!("Picker failed: {e}"));
        }
    }
}

/// Desktop entry: logging + native backend thread + desktop window.
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
pub fn desktop_main() -> Result<()> {
    use tracing_subscriber::prelude::*;

    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            "info,snapshort=debug,symphonia=error,symphonia_core=error,\
             symphonia_format_isomp4=error,symphonia_format_mkv=error,\
             symphonia_format_ogg=error,symphonia_format_riff=error,\
             symphonia_format_caf=error",
        ))
        .with(tracing_subscriber::fmt::layer())
        .init();
    rlobkit_dialogs::init();

    let (cmd_tx, cmd_rx) = flume::unbounded::<state::BackendCommand>();
    let (evt_tx, evt_rx) = flume::unbounded::<AppEvent>();

    let dock_state = views::panels::create_default_layout();
    let store = Rc::new(state::Store::new(cmd_tx, dock_state));

    // `snapshort --control <port>`: an agent (or a script) may drive this
    // window over the loopback control channel.
    let control_port = std::env::args()
        .position(|arg| arg == "--control")
        .and_then(|index| std::env::args().nth(index + 1))
        .and_then(|port| port.parse::<u16>().ok());
    if control_port.is_none() && std::env::args().any(|arg| arg == "--control") {
        eprintln!("snapshort: --control needs a port, e.g. `--control 9876`");
    }

    let ui = store.ui.clone();
    std::thread::spawn(move || backend::run_backend(cmd_rx, evt_tx, control_port, ui));

    let config = repose_platform::AppConfig {
        window_title: "Snapshort".to_string(),
        ..Default::default()
    };
    repose_platform::run_desktop_app_with_config(
        move |_sched, ctx| {
            store.ensure_render_context(ctx);
            let mut events = false;
            while let Ok(event) = evt_rx.try_recv() {
                store.handle_event(event);
                events = true;
            }
            if let Some(outcome) = pickers::drain_picker(&store) {
                apply_picker_outcome(&store, outcome);
                events = true;
            }
            // Control-channel requests run here, on the UI thread.
            store.ui.drain(&store);
            if events {
                repose_core::request_frame();
            }
            views::root_view(store.clone())
        },
        config,
    )?;
    Ok(())
}

/// Android entry: native backend on a worker thread, app-private storage.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn android_main(android_app: winit::platform::android::activity::AndroidApp) {
    rlobkit_app_events::android_log::init(
        env!("CARGO_PKG_NAME"),
        concat!(env!("CARGO_PKG_NAME"), "=info"),
    );
    rlobkit_dialogs::init_shared_pending_state();
    rlobkit_dialogs::init_with_android_context(
        android_app.vm_as_ptr().cast(),
        android_app.activity_as_ptr().cast(),
    );
    rlobkit_dialogs::init();
    log::info!(
        "rlobkit helper activity available: {}",
        rlobkit_dialogs::helper_activity_available_for_host()
    );
    // if nothing in Rust references that symbol,
    // linker section GC would drop it from the .so.
    let _keep_jni =
        rlobkit_app_events::jni::Java_rust_rlobkit_RlobKitMainActivity_nativeOnWindowInsets
            as usize;
    rlobkit_app_events::insets::set_on_insets(|insets| {
        repose_core::locals::set_window_insets_default(repose_core::locals::WindowInsets {
            top: insets.top,
            bottom: insets.bottom,
            left: insets.left,
            right: insets.right,
            ime_bottom: insets.ime_bottom,
            corner_radius: insets.corner_radius,
        });
    });
    if let Some(dir) = android_app.internal_data_path() {
        game_utils::set_android_data_dir(dir.join("files"));
    }

    let (cmd_tx, cmd_rx) = flume::unbounded::<state::BackendCommand>();
    let (evt_tx, evt_rx) = flume::unbounded::<AppEvent>();

    let dock_state = views::panels::create_default_layout();
    let store = Rc::new(state::Store::new(cmd_tx, dock_state));

    let ui = store.ui.clone();
    std::thread::spawn(move || backend::run_backend(cmd_rx, evt_tx, None, ui));

    let _ = repose_platform::android::run_android_app_with_options(
        android_app,
        move |_sched, ctx| {
            store.ensure_render_context(ctx);
            let mut events = false;
            while let Ok(event) = evt_rx.try_recv() {
                store.handle_event(event);
                events = true;
            }
            if let Some(outcome) = pickers::drain_picker(&store) {
                apply_picker_outcome(&store, outcome);
                events = true;
            }
            store.ui.drain(&store);
            if events {
                repose_core::request_frame();
            }
            views::root_view(store.clone())
        },
        Default::default(),
    );
}

/// Web entry (`cdylib`, loaded by Trunk): in-memory backend over OPFS
/// project storage, JSON up/download for file interchange.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn wasm_start() -> Result<(), wasm_bindgen::prelude::JsValue> {
    use pickers::CompletedPicker;

    rlobkit_dialogs::init();

    let (cmd_tx, cmd_rx) = flume::unbounded::<state::BackendCommand>();
    let (restore_tx, restore_rx) = flume::unbounded::<Vec<u8>>();
    let dock_state = views::panels::create_default_layout();
    let store = Rc::new(state::Store::new(cmd_tx.clone(), dock_state));
    let mut backend = backend_wasm::WasmBackend::new(restore_rx);

    // Boot project immediately; an autosave restore overwrites it if present.
    cmd_tx
        .send(state::BackendCommand::Project(
            snapshort_usecases::ProjectCommand::Create {
                name: "Untitled".to_string(),
            },
        ))
        .ok();
    web_workers::spawn_async_unified(move || async move {
        if wasm_persist::init().await.is_err() {
            return;
        }
        if let Some(bytes) = wasm_persist::load_autosave().await {
            let _ = restore_tx.send(bytes);
        }
    });

    let options = repose_platform::web::WebOptions::new(None);
    repose_platform::web::run_web_app(
        move |_sched, ctx| {
            store.ensure_render_context(ctx);
            backend.drain(&store, &cmd_rx);
            if let Some(outcome) = pickers::drain_picker(&store) {
                match outcome {
                    CompletedPicker::OpenBytes { name, data } => {
                        backend.open_json(&store, name, &data)
                    }
                    CompletedPicker::ImportBytes(files) => {
                        for (name, data) in files {
                            backend.ingest_media_bytes(&store, name, data);
                        }
                    }
                    CompletedPicker::SaveDownload { name, markers } => {
                        backend.save_download(&store, name, markers)
                    }
                    other => apply_picker_outcome(&store, other),
                }
            }
            views::root_view(store.clone())
        },
        options,
    )
}
