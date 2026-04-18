pub mod accounts;
pub mod classify;
pub mod events;
pub mod gmail;
pub mod notify;
pub mod store;
#[cfg(target_os = "windows")]
pub mod taskbar_overlay;
pub mod worker;

use tauri::Manager;

#[tauri::command]
fn list_accounts() -> Result<Vec<accounts::Account>, String> {
    accounts::list().map_err(|e| e.to_string())
}

#[tauri::command]
fn list_messages(
    account_scope: accounts::AccountScope,
    label: String,
) -> Result<Vec<store::MessageSummary>, String> {
    store::list_messages(&account_scope, &label).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_events(
    account_scope: accounts::AccountScope,
    year: i32,
    month: u32,
) -> Result<Vec<events::Event>, String> {
    events::list_for_month(&account_scope, year, month).map_err(|e| e.to_string())
}

#[tauri::command]
async fn start_oauth(app: tauri::AppHandle) -> Result<accounts::Account, String> {
    gmail::oauth::run_flow(&app).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn remove_account(email: String) -> Result<(), String> {
    accounts::remove(&email).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn sync_now(app: tauri::AppHandle) -> Result<(), String> {
    worker::trigger_cycle(app).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn backfill_recent(app: tauri::AppHandle, limit: u32) -> Result<u32, String> {
    worker::backfill_recent(app, limit).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn unread_counts() -> Result<std::collections::HashMap<String, u32>, String> {
    store::unread_counts().map_err(|e| e.to_string())
}

#[tauri::command]
fn mark_tab_seen(label: String) -> Result<(), String> {
    store::mark_tab_seen(&label).map_err(|e| e.to_string())
}

#[tauri::command]
fn mark_message_seen(account_id: i64, msg_id: String) -> Result<(), String> {
    store::mark_message_seen(account_id, &msg_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn mark_message_unseen(account_id: i64, msg_id: String) -> Result<(), String> {
    store::mark_message_unseen(account_id, &msg_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn reclassify_message(account_id: i64, msg_id: String, label: String) -> Result<(), String> {
    store::reclassify_message(account_id, &msg_id, &label).map_err(|e| e.to_string())
}

// Window-icon variants compiled into the binary at build time
// (include_image! decodes the PNG into RGBA during compilation so the
// runtime swap never touches the filesystem or the PNG decoder).
#[tauri::command]
fn set_unread_indicator(app: tauri::AppHandle, count: u32) -> Result<(), String> {
    let img = match count {
        0 => tauri::include_image!("icons/icon.png"),
        1 => tauri::include_image!("icons/icon-badge-1.png"),
        2 => tauri::include_image!("icons/icon-badge-2.png"),
        3 => tauri::include_image!("icons/icon-badge-3.png"),
        4 => tauri::include_image!("icons/icon-badge-4.png"),
        5 => tauri::include_image!("icons/icon-badge-5.png"),
        6 => tauri::include_image!("icons/icon-badge-6.png"),
        7 => tauri::include_image!("icons/icon-badge-7.png"),
        8 => tauri::include_image!("icons/icon-badge-8.png"),
        9 => tauri::include_image!("icons/icon-badge-9.png"),
        _ => tauri::include_image!("icons/icon-badge-9plus.png"),
    };
    for (_, win) in app.webview_windows() {
        win.set_icon(img.clone()).map_err(|e| e.to_string())?;
        #[cfg(target_os = "windows")]
        {
            if let Ok(hwnd) = win.hwnd() {
                let overlay = overlay_png_for(count);
                if let Err(e) = taskbar_overlay::set_overlay(hwnd, overlay) {
                    tracing::warn!(error = %e, "taskbar overlay failed");
                }
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
const OVERLAY_1: &[u8] = include_bytes!("../icons/overlay-1.png");
#[cfg(target_os = "windows")]
const OVERLAY_2: &[u8] = include_bytes!("../icons/overlay-2.png");
#[cfg(target_os = "windows")]
const OVERLAY_3: &[u8] = include_bytes!("../icons/overlay-3.png");
#[cfg(target_os = "windows")]
const OVERLAY_4: &[u8] = include_bytes!("../icons/overlay-4.png");
#[cfg(target_os = "windows")]
const OVERLAY_5: &[u8] = include_bytes!("../icons/overlay-5.png");
#[cfg(target_os = "windows")]
const OVERLAY_6: &[u8] = include_bytes!("../icons/overlay-6.png");
#[cfg(target_os = "windows")]
const OVERLAY_7: &[u8] = include_bytes!("../icons/overlay-7.png");
#[cfg(target_os = "windows")]
const OVERLAY_8: &[u8] = include_bytes!("../icons/overlay-8.png");
#[cfg(target_os = "windows")]
const OVERLAY_9: &[u8] = include_bytes!("../icons/overlay-9.png");
#[cfg(target_os = "windows")]
const OVERLAY_9PLUS: &[u8] = include_bytes!("../icons/overlay-9plus.png");

#[cfg(target_os = "windows")]
fn overlay_png_for(count: u32) -> Option<&'static [u8]> {
    match count {
        0 => None,
        1 => Some(OVERLAY_1),
        2 => Some(OVERLAY_2),
        3 => Some(OVERLAY_3),
        4 => Some(OVERLAY_4),
        5 => Some(OVERLAY_5),
        6 => Some(OVERLAY_6),
        7 => Some(OVERLAY_7),
        8 => Some(OVERLAY_8),
        9 => Some(OVERLAY_9),
        _ => Some(OVERLAY_9PLUS),
    }
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.show();
                let _ = win.set_focus();
            }
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None, // no extra args; just run the installed binary
        ))
        .setup(|app| {
            store::db::init(&app.handle())?;
            worker::spawn(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_accounts,
            list_messages,
            list_events,
            start_oauth,
            remove_account,
            sync_now,
            backfill_recent,
            unread_counts,
            mark_tab_seen,
            mark_message_seen,
            mark_message_unseen,
            reclassify_message,
            set_unread_indicator,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
