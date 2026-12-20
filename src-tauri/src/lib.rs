// feat: 实现系统托盘与悬浮窗入口
//! Tauri 应用入口：初始化、命令注册、托盘、悬浮窗、通知。

mod commands;
mod core;

use std::sync::Mutex;

use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Manager,
};

use commands::AppState;
use core::reminder::{notification_text, ReminderScheduler};
use core::storage::Store;

/// 应用主入口。
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // 初始化数据存储：数据目录位于系统 app data dir
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("无法获取应用数据目录");
            let store = Store::new(data_dir).expect("初始化数据目录失败");
            app.manage(AppState { store: Mutex::new(store) });

            // 系统托盘（Windows 真机行为需验证；Linux 下仅作编译验证）
            setup_tray(app)?;

            // 创建悬浮窗（独立窗口，默认隐藏，通过主窗口按钮显示）
            setup_floating_window(app)?;

            // 启动上课提醒后台调度（进程存活期间持续检查，关窗进托盘后仍提醒）
            start_reminder_loop(app.handle().clone());

            Ok(())
        })
        .on_window_event(|window, event| {
            // 关闭主窗口时最小化到托盘，而非退出（Windows 行为，需真机验证）
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    // 读取设置：若 minimize_to_tray 为 true 则隐藏而非退出
                    let state = window.app_handle().state::<AppState>();
                    let minimize = state
                        .store
                        .lock()
                        .ok()
                        .and_then(|s| s.load().ok())
                        .map(|d| d.settings.minimize_to_tray)
                        .unwrap_or(true);
                    if minimize {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::load_data,
            commands::save_data,
            commands::pick_backup_dir,
            commands::export_backup,
            commands::check_day_conflicts,
            commands::check_adjustment_conflicts,
            commands::check_teacher_conflicts,
            commands::recognize_schedule,
            commands::teaching_week,
            commands::show_float_window,
            commands::hide_float_window,
            commands::send_reminder,
            commands::set_autostart,
        ])
        .run(tauri::generate_context!())
        .expect("运行桌面课表应用失败");
}

/// 创建系统托盘。
fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;

    TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("桌面课表")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .build(app)?;
    Ok(())
}

/// 启动上课提醒后台调度循环。
///
/// 每 30 秒唤醒一次：读取最新数据 → 计算到点事件 → 发送系统通知。
/// 调度器在进程内保持状态（去重、冷启动抑制补发），跨天自动清理。
fn start_reminder_loop(app: tauri::AppHandle) {
    use chrono::Local;
    use tauri_plugin_notification::NotificationExt;

    tauri::async_runtime::spawn(async move {
        let mut scheduler = ReminderScheduler::new();
        let mut ticker = tokio::time::interval(std::time::Duration::from_secs(30));
        // 首帧立即执行一次（冷启动补发当前课/下一节），之后每 30 秒
        ticker.tick().await;
        loop {
            let now = Local::now();
            let date = now.date_naive();
            let time = now.time();

            // 读取当前数据快照（锁的持有范围限制在读取内）
            let data_snapshot = {
                let state = app.state::<AppState>();
                let guard = state.store.lock();
                let loaded = match guard {
                    Ok(store) => store.load().ok(),
                    Err(_) => None,
                };
                loaded
            };

            if let Some(data) = data_snapshot {
                let due = scheduler.tick(&data, date, time);
                for event in due {
                    let (title, body) = notification_text(&event);
                    let _ = app.notification().builder().title(title).body(body).show();
                }
            }

            ticker.tick().await;
        }
    });
}

/// 创建悬浮窗（独立窗口）。
fn setup_floating_window(app: &tauri::App) -> tauri::Result<()> {
    use tauri::WebviewWindowBuilder;

    let _float = WebviewWindowBuilder::new(
        app,
        "floating",
        tauri::WebviewUrl::App("floating.html".into()),
    )
    .title("桌面课表 · 悬浮窗")
    .inner_size(318.0, 380.0)
    .resizable(false)
    .decorations(false)
    .always_on_top(false) // 默认不置顶
    .skip_taskbar(true)
    .visible(false)
    .build()?;

    Ok(())
}
