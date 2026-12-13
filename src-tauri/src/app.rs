use crate::domain::{
    AppError, Capabilities, ComponentStatus, Conflict, MediaInfo, PlaylistItem, Preset, Result,
    Settings, Source, Stage, Task,
};
use crate::queue::{Core, Draft, Snapshot};
use crate::runtime::UpdateInfo;
use crate::validate::{display_path, output_folder};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, Theme, WindowEvent};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogResult};
use tauri_plugin_notification::NotificationExt;

type AppCore<'a> = State<'a, Arc<Core>>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Bootstrap {
    settings: Settings,
    queue: Snapshot,
    version: &'static str,
    ready: bool,
}

#[tauri::command]
fn bootstrap(core: AppCore<'_>) -> Bootstrap {
    Bootstrap {
        settings: core.settings(),
        queue: core.snapshot(),
        version: env!("CARGO_PKG_VERSION"),
        ready: core.runtime.available(),
    }
}

#[tauri::command]
async fn analyze_source(
    core: AppCore<'_>,
    request_id: String,
    source: Source,
) -> Result<MediaInfo> {
    core.analyze(request_id, source).await
}

#[tauri::command]
async fn track_versions(
    core: AppCore<'_>,
    request_id: String,
    media_key: String,
) -> Result<Vec<MediaInfo>> {
    core.track_versions(request_id, &media_key).await
}

#[tauri::command]
async fn analyze_playlist(
    core: AppCore<'_>,
    request_id: String,
    url: String,
) -> Result<Vec<PlaylistItem>> {
    core.playlist(request_id, &url).await
}

#[tauri::command]
fn cancel_analysis(core: AppCore<'_>, request_id: String) {
    core.cancel_analysis(&request_id);
}

#[tauri::command]
async fn thumbnail_preview(
    core: AppCore<'_>,
    media_key: String,
    index: usize,
    time: Option<f64>,
) -> Result<String> {
    core.preview(&media_key, index, time).await
}

#[tauri::command]
async fn filename_for(core: AppCore<'_>, media: MediaInfo) -> Result<String> {
    if media.title.len() > 4096 || media.formats.len() > 250 {
        return Err(AppError::new("invalidOptions"));
    }
    Ok(crate::validate::render_template(
        &core.settings().filename_template,
        &media,
    ))
}

#[tauri::command]
async fn media_capabilities(core: AppCore<'_>, test_hardware: bool) -> Result<Capabilities> {
    let token = core.token();
    let mut caps = core.runtime.capabilities(&token).await?;
    if test_hardware {
        caps.hardware = core.runtime.hardware(&token).await?;
    }
    Ok(caps)
}

#[tauri::command]
async fn create_jobs(app: AppHandle, core: AppCore<'_>, drafts: Vec<Draft>) -> Result<Vec<String>> {
    if drafts
        .iter()
        .any(|draft| draft.options.conflict == Conflict::Replace)
    {
        let ru = core.settings().language == "ru";
        let confirmation = if ru {
            "Заменить файлы с совпадающими именами?"
        } else {
            "Replace files with matching names?"
        };
        let allow = tauri::async_runtime::spawn_blocking(move || {
            app.dialog()
                .message(confirmation)
                .title("nextgenY")
                .buttons(MessageDialogButtons::YesNo)
                .blocking_show()
        })
        .await
        .map_err(|_| AppError::new("dialog"))?;
        if !allow {
            return Err(AppError::new("cancelled"));
        }
    }
    core.create(drafts).await
}

#[tauri::command]
fn get_jobs(core: AppCore<'_>) -> Snapshot {
    core.snapshot()
}

#[tauri::command]
fn queue_action(core: AppCore<'_>, id: String, action: String) -> Result<()> {
    core.action(&id, &action)
}

#[tauri::command]
fn move_job(core: AppCore<'_>, id: String, direction: i8) -> Result<()> {
    core.move_task(&id, direction)
}

#[tauri::command]
fn set_queue_paused(core: AppCore<'_>, paused: bool) {
    core.queue_paused(paused);
}

#[tauri::command]
fn clear_history(core: AppCore<'_>) -> Result<()> {
    core.clear_history()
}

#[tauri::command]
fn save_settings(app: AppHandle, core: AppCore<'_>, settings: Settings) -> Result<()> {
    core.save(settings.clone())?;
    set_theme(&app, &settings);
    if settings.tray && app.tray_by_id("nextgeny").is_none() {
        install_tray(&app, settings.language == "ru").map_err(|_| AppError::new("component"))?;
    } else if let Some(tray) = app.tray_by_id("nextgeny") {
        let _ = tray.set_visible(settings.tray);
    }
    Ok(())
}

#[tauri::command]
async fn choose_folder(app: AppHandle, initial: Option<PathBuf>) -> Result<Option<PathBuf>> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<PathBuf>> {
        let mut dialog = app.dialog().file();
        if let Some(window) = app.get_webview_window("main") {
            dialog = dialog.set_parent(&window);
        }
        if let Some(path) = initial.filter(|path| path.is_dir()) {
            dialog = dialog.set_directory(path);
        }
        dialog
            .blocking_pick_folder()
            .map(|path| path.into_path().map_err(|_| AppError::new("dialog")))
            .transpose()
    })
    .await
    .map_err(|_| AppError::new("dialog"))?
}

#[tauri::command]
async fn choose_file(app: AppHandle, core: AppCore<'_>, kind: String) -> Result<Option<PathBuf>> {
    let ru = core.settings().language == "ru";
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<PathBuf>> {
        let dialog = app.dialog().file();
        let dialog = if let Some(window) = app.get_webview_window("main") {
            dialog.set_parent(&window)
        } else {
            dialog
        };
        let dialog = match kind.as_str() {
            "text" => dialog.add_filter(if ru { "Текст" } else { "Text" }, &["txt"]),
            "media" => dialog.add_filter(
                if ru {
                    "Медиафайлы"
                } else {
                    "Media files"
                },
                &[
                    "mp4", "mkv", "mov", "webm", "avi", "ts", "flv", "mpeg", "mp3", "m4a", "wav",
                    "flac", "opus", "ogg", "wma", "wmv", "mka", "3gp", "mts", "m2ts", "m4v", "aac",
                ],
            ),
            _ => return Err(AppError::new("invalidOptions")),
        };
        dialog
            .blocking_pick_file()
            .map(|path| path.into_path().map_err(|_| AppError::new("dialog")))
            .transpose()
    })
    .await
    .map_err(|_| AppError::new("dialog"))?
}

#[tauri::command]
async fn read_links_file(app: AppHandle, core: AppCore<'_>) -> Result<Option<String>> {
    let Some(path) = choose_file(app, core, "text".into()).await? else {
        return Ok(None);
    };
    if path
        .metadata()
        .map_or(true, |file| !file.is_file() || file.len() > 256 * 1024)
    {
        return Err(AppError::new("outputLimit"));
    }
    let mut contents = tokio::fs::read_to_string(path)
        .await
        .map_err(|_| AppError::new("invalidMedia"))?;
    if contents.starts_with('\u{feff}') {
        contents.remove(0);
    }
    Ok(Some(contents))
}

#[tauri::command]
fn special_folder(app: AppHandle, which: String) -> Result<PathBuf> {
    let path = match which.as_str() {
        "desktop" => app.path().desktop_dir(),
        "downloads" => app.path().download_dir(),
        _ => return Err(AppError::new("invalidFolder")),
    };
    path.map_err(|_| AppError::new("invalidFolder"))
}

#[tauri::command]
fn read_clipboard(app: AppHandle) -> Result<String> {
    let text = app.clipboard().read_text().unwrap_or_default();
    if text.len() > 256 * 1024 {
        return Err(AppError::new("outputLimit"));
    }
    Ok(text)
}

#[tauri::command]
fn write_clipboard(app: AppHandle, value: String) -> Result<()> {
    if value.len() > 256 * 1024 {
        return Err(AppError::new("outputLimit"));
    }
    app.clipboard()
        .write_text(value)
        .map_err(|_| AppError::new("clipboard"))
}

#[tauri::command]
fn open_output(core: AppCore<'_>, id: String, reveal: bool) -> Result<()> {
    let output = core.output(&id)?;
    open_path(&output.path, reveal)
}

#[tauri::command]
fn open_folder(path: PathBuf) -> Result<()> {
    open_path(&display_path(&output_folder(&path)?), false)
}

#[tauri::command]
fn open_track(core: AppCore<'_>, media_key: String, audio: Option<bool>) -> Result<()> {
    let url = core.track_url(&media_key, audio.unwrap_or(false))?;
    open_path(Path::new(&url), false).map_err(|_| AppError::new("openTrackFailed"))
}

#[tauri::command]
fn existing_outputs(core: AppCore<'_>, ids: Vec<String>) -> Result<Vec<String>> {
    if ids.len() > 1000 {
        return Err(AppError::new("invalidOptions"));
    }
    Ok(ids
        .into_iter()
        .filter(|id| core.output(id).is_ok())
        .collect())
}

#[tauri::command]
fn load_presets(core: AppCore<'_>) -> Result<Vec<Preset>> {
    core.store.presets()
}

#[tauri::command]
fn save_presets(core: AppCore<'_>, presets: Vec<Preset>) -> Result<()> {
    if presets.len() > 40
        || presets
            .iter()
            .any(|preset| preset.name.trim().is_empty() || preset.name.len() > 120)
        || serde_json::to_vec(&presets).map_or(true, |bytes| bytes.len() > 131_072)
    {
        return Err(AppError::new("invalidOptions"));
    }
    core.store.save_presets(&presets)
}

#[tauri::command]
async fn engine_status(core: AppCore<'_>) -> Result<Vec<ComponentStatus>> {
    Ok(core.runtime.status().await)
}

#[tauri::command]
async fn check_component_update(core: AppCore<'_>) -> Result<UpdateInfo> {
    core.runtime.check_update(&core.token()).await
}

#[tauri::command]
async fn install_component_update(core: AppCore<'_>) -> Result<UpdateInfo> {
    core.runtime.install_update(&core.token()).await
}

#[tauri::command]
async fn restore_component(core: AppCore<'_>) -> Result<()> {
    core.runtime.use_bundle().await
}

#[tauri::command]
fn clear_cache(core: AppCore<'_>) {
    core.clear_previews();
}

#[tauri::command]
async fn diagnostics(app: AppHandle, core: AppCore<'_>, action: String) -> Result<()> {
    let path = core.data.clone();
    match action.as_str() {
        "open" => open_path(&path, false),
        "clear" => {
            for name in ["nextgeny.log", "nextgeny.previous.log"] {
                match std::fs::remove_file(path.join(name)) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    _ => return Err(AppError::new("write")),
                }
            }
            Ok(())
        }
        "export" => {
            let components = core.runtime.status().await;
            let notes = format!(
                "nextgenY {}\nOS: {} {}\n{}\n\n{}",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH,
                components
                    .iter()
                    .map(|component| format!(
                        "{} {}",
                        component.name,
                        component.version.as_deref().unwrap_or("missing")
                    ))
                    .collect::<Vec<_>>()
                    .join("\n"),
                std::fs::read_to_string(path.join("nextgeny.log")).unwrap_or_default()
            );
            tauri::async_runtime::spawn_blocking(move || {
                let dialog = app
                    .dialog()
                    .file()
                    .add_filter("TXT", &["txt"])
                    .set_file_name("nextgenY-diagnostics.txt");
                if let Some(file) = dialog.blocking_save_file() {
                    let path = file.into_path().map_err(|_| AppError::new("dialog"))?;
                    std::fs::write(path, notes).map_err(|_| AppError::new("write"))?;
                }
                Ok(())
            })
            .await
            .map_err(|_| AppError::new("dialog"))?
        }
        _ => Err(AppError::new("invalidOptions")),
    }
}

#[cfg(windows)]
fn open_path(path: &Path, reveal: bool) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    fn wide(value: &std::ffi::OsStr) -> Vec<u16> {
        value.encode_wide().chain(Some(0)).collect()
    }
    let operation = wide(std::ffi::OsStr::new("open"));
    let path = display_path(path);
    let (file, parameters) = if reveal {
        let windows = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .ok_or_else(|| AppError::new("missingFile"))?;
        let mut params = std::ffi::OsString::from("/select,\"");
        params.push(path.as_os_str());
        params.push("\"");
        (
            windows.join("explorer.exe").into_os_string(),
            Some(wide(&params)),
        )
    } else {
        (path.into_os_string(), None)
    };
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            wide(&file).as_ptr(),
            parameters
                .as_ref()
                .map_or(std::ptr::null(), |value| value.as_ptr()),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (result as isize) <= 32 {
        return Err(AppError::new("openFile"));
    }
    Ok(())
}

#[cfg(not(windows))]
fn open_path(path: &Path, reveal: bool) -> Result<()> {
    let path = if reveal {
        path.parent().ok_or_else(|| AppError::new("openFile"))?
    } else {
        path
    };
    let program = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(path)
        .spawn()
        .map_err(|_| AppError::new("openFile"))?;
    Ok(())
}

fn set_theme(app: &AppHandle, settings: &Settings) {
    app.set_theme(match settings.theme.as_str() {
        "dark" => Some(Theme::Dark),
        "light" => Some(Theme::Light),
        _ => None,
    });
}

fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn install_tray(app: &AppHandle, ru: bool) -> tauri::Result<()> {
    let item = |id, left, right| {
        MenuItem::with_id(app, id, if ru { left } else { right }, true, None::<&str>)
    };
    let open = item("show", "Открыть nextgenY", "Open nextgenY")?;
    let paste = item("paste", "Вставить ссылку", "Paste a link")?;
    let jobs = item("jobs", "Показать загрузки", "Show downloads")?;
    let pause = item("pause", "Приостановить очередь", "Pause queue")?;
    let resume = item("resume", "Продолжить очередь", "Resume queue")?;
    let quit = item("quit", "Выйти", "Quit")?;
    let menu = Menu::with_items(app, &[&open, &paste, &jobs, &pause, &resume, &quit])?;
    let mut tray = TrayIconBuilder::with_id("nextgeny")
        .menu(&menu)
        .tooltip("nextgenY")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let core = app.state::<Arc<Core>>();
            match event.id().as_ref() {
                "show" => show_window(app),
                "paste" | "jobs" => {
                    show_window(app);
                    let _ = app.emit("tray-action", event.id().as_ref());
                }
                "pause" => core.queue_paused(true),
                "resume" => core.queue_paused(false),
                "quit" => quit_app(app.clone()),
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                show_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

fn quit_app(app: AppHandle) {
    let core = app.state::<Arc<Core>>().inner().clone();
    tauri::async_runtime::spawn(async move {
        core.shutdown().await;
        app.exit(0);
    });
}

pub fn system_notification(app: &AppHandle, settings: &Settings, task: &Task) {
    if !settings.notifications
        || !matches!(
            task.stage,
            Stage::Completed | Stage::Failed | Stage::Cancelled
        )
    {
        return;
    }
    let active = app.get_webview_window("main").is_some_and(|window| {
        window.is_visible().unwrap_or(false)
            && !window.is_minimized().unwrap_or(false)
            && window.is_focused().unwrap_or(false)
    });
    if active {
        return;
    }
    let text = match (settings.language.as_str(), task.stage) {
        ("ru", Stage::Completed) => "Файл сохранён",
        ("ru", Stage::Failed) => "Не удалось обработать файл",
        ("ru", _) => "Задача отменена",
        (_, Stage::Completed) => "File saved",
        (_, Stage::Failed) => "Could not process the file",
        _ => "Task cancelled",
    };
    let _ = app
        .notification()
        .builder()
        .title(format!("nextgenY · {text}"))
        .body(&task.spec.title)
        .show();
}

pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_window(app)
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let handle = app.handle();
            let data = app.path().app_local_data_dir()?;
            let cache = app.path().app_cache_dir()?;
            let mut runtime = app.path().resource_dir()?.join("runtime");
            if cfg!(debug_assertions) && !runtime.is_dir() {
                runtime = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("runtime");
            }
            let folder = app.path().download_dir()?.join("nextgenY");
            let core = Core::new(handle.clone(), data, cache, runtime, folder)?;
            let settings = core.settings();
            app.manage(core);
            set_theme(handle, &settings);
            if settings.tray {
                install_tray(handle, settings.language == "ru")?;
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            let WindowEvent::CloseRequested { api, .. } = event else {
                return;
            };
            let app = window.app_handle();
            let core = app.state::<Arc<Core>>();
            let settings = core.settings();
            let has_work = core.has_running() || core.has_inflight();
            if settings.tray && !has_work {
                api.prevent_close();
                let _ = window.hide();
                return;
            }
            if !has_work {
                return;
            }
            api.prevent_close();
            let ru = settings.language == "ru";
            let app = app.clone();
            let to_tray = if ru {
                "Свернуть в трей"
            } else {
                "Send to tray"
            };
            let quit = if ru {
                "Прервать и выйти"
            } else {
                "Stop and quit"
            };
            let cancel = if ru { "Вернуться" } else { "Go back" };
            let question = if ru {
                "Есть незавершённые задачи."
            } else {
                "Some tasks are still pending."
            };
            let buttons = if settings.tray {
                MessageDialogButtons::YesNoCancelCustom(to_tray.into(), quit.into(), cancel.into())
            } else {
                MessageDialogButtons::OkCancelCustom(quit.into(), cancel.into())
            };
            app.dialog()
                .message(question)
                .title("nextgenY")
                .buttons(buttons)
                .show_with_result(move |result| {
                    if result == MessageDialogResult::Custom(quit.into()) {
                        quit_app(app);
                    } else if result == MessageDialogResult::Custom(to_tray.into())
                        && let Some(window) = app.get_webview_window("main")
                    {
                        let _ = window.hide();
                    }
                });
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            analyze_source,
            track_versions,
            analyze_playlist,
            cancel_analysis,
            thumbnail_preview,
            filename_for,
            media_capabilities,
            create_jobs,
            get_jobs,
            queue_action,
            set_queue_paused,
            move_job,
            clear_history,
            save_settings,
            choose_folder,
            choose_file,
            read_links_file,
            special_folder,
            read_clipboard,
            write_clipboard,
            open_output,
            open_folder,
            open_track,
            existing_outputs,
            load_presets,
            save_presets,
            engine_status,
            check_component_update,
            install_component_update,
            restore_component,
            clear_cache,
            diagnostics,
        ]);
    builder
        .run(tauri::generate_context!())
        .expect("failed to launch nextgenY");
}
