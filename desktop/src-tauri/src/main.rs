#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::Mutex;
use tauri::{Manager, PhysicalPosition, Position};

struct BackendProcess(Mutex<Option<Child>>);

#[derive(serde::Serialize, serde::Deserialize, Default, Clone)]
struct OrbPosition {
    x: i32,
    y: i32,
    always_on_top: bool,
}

fn orb_state_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path()
        .app_local_data_dir()
        .ok()
        .map(|d| d.join("orb_position.json"))
}

#[tauri::command]
fn show_floating_orb(app: tauri::AppHandle, minimize_main: bool) -> Result<(), String> {
    if minimize_main {
        if let Some(main_win) = app.get_webview_window("main") {
            let _ = main_win.minimize();
        }
    }
    if let Some(orb_win) = app.get_webview_window("orb") {
        if let Some(path) = orb_state_path(&app) {
            if let Ok(raw) = fs::read_to_string(path) {
                if let Ok(pos) = serde_json::from_str::<OrbPosition>(&raw) {
                    let _ = orb_win.set_position(Position::Physical(PhysicalPosition { x: pos.x, y: pos.y }));
                    let _ = orb_win.set_always_on_top(pos.always_on_top);
                }
            }
        }
        orb_win.show().map_err(|e| e.to_string())?;
        let _ = orb_win.set_focus();
    }
    Ok(())
}

#[tauri::command]
fn hide_floating_orb(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(orb_win) = app.get_webview_window("orb") {
        orb_win.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn restore_main_dashboard(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(orb_win) = app.get_webview_window("orb") {
        let _ = orb_win.hide();
    }
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.unminimize();
        let _ = main_win.show();
        let _ = main_win.set_focus();
    }
    Ok(())
}

#[tauri::command]
fn set_orb_always_on_top(app: tauri::AppHandle, always_on_top: bool) -> Result<(), String> {
    if let Some(orb_win) = app.get_webview_window("orb") {
        orb_win.set_always_on_top(always_on_top).map_err(|e| e.to_string())?;
        if let Ok(pos) = orb_win.outer_position() {
            if let Some(path) = orb_state_path(&app) {
                if let Some(parent) = path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let data = OrbPosition { x: pos.x, y: pos.y, always_on_top };
                let _ = fs::write(path, serde_json::to_string(&data).unwrap_or_default());
            }
        }
    }
    Ok(())
}

#[tauri::command]
fn save_orb_position(app: tauri::AppHandle, x: i32, y: i32, always_on_top: bool) -> Result<(), String> {
    if let Some(path) = orb_state_path(&app) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let data = OrbPosition { x, y, always_on_top };
        fs::write(path, serde_json::to_string(&data).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .invoke_handler(tauri::generate_handler![
            show_floating_orb,
            hide_floating_orb,
            restore_main_dashboard,
            set_orb_always_on_top,
            save_orb_position
        ])
        .setup(|app| {
            let child = Command::new("py")
                .args(["-m", "alsy.server.app"])
                .spawn()
                .ok();
            app.manage(BackendProcess(Mutex::new(child)));
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                if window.label() == "main" {
                    let state = window.state::<BackendProcess>();
                    if let Ok(mut guard) = state.0.lock() {
                        if let Some(mut child) = guard.take() {
                            let _ = child.kill();
                        }
                    }
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running ALSY desktop shell");
}
