// feat: 实现前后端通信命令
//! Tauri 命令层：把核心逻辑暴露给前端。
//!
//! 所有命令返回 `Result<T, String>`，错误以字符串传给前端做降级提示。

use std::sync::Mutex;

use chrono::NaiveDate;
use tauri::{Manager, State};

use crate::core::{
    self,
    ai::{self, RecognitionResult},
    conflict::{self, Conflict},
    model::{Adjustment, AiConfig, AppData, TeacherSchedule},
    storage::Store,
};

/// 全局状态：持有数据存储句柄。
pub struct AppState {
    pub store: Mutex<Store>,
}

/// 读取应用完整数据。
#[tauri::command]
pub fn load_data(state: State<AppState>) -> Result<AppData, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    store.load().map_err(|e| e.to_string())
}

/// 保存应用完整数据（覆盖写）。
#[tauri::command]
pub fn save_data(state: State<AppState>, data: AppData) -> Result<(), String> {
    // 保存前校验作息时间合法性
    core::schedule::validate_slots(&data.slots)?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    store.save(&data).map_err(|e| e.to_string())
}

/// 弹出系统目录选择对话框，让用户挑选备份目标目录（如 U 盘）。
/// 返回用户选中的目录路径；用户取消时返回 None。
#[tauri::command]
pub async fn pick_backup_dir(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<String>>();
    app.dialog().file().pick_folder(move |folder| {
        // Tauri v2 回调返回 FilePath 枚举，转成 PathBuf 再取字符串
        let value = folder
            .and_then(|p| p.into_path().ok())
            .map(|p| p.to_string_lossy().to_string());
        let _ = tx.send(value);
    });
    rx.await.map_err(|e| e.to_string())
}

/// 导出备份到指定目录（如 U 盘），返回导出的文件路径。
#[tauri::command]
pub fn export_backup(state: State<AppState>, target_dir: String) -> Result<String, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    let path = store
        .export(std::path::Path::new(&target_dir))
        .map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

/// 检查某日期自己课表（固定 + 调整后）的冲突。
#[tauri::command]
pub fn check_day_conflicts(data: AppData, date: String) -> Vec<Conflict> {
    match NaiveDate::parse_from_str(&date, "%Y-%m-%d") {
        Ok(d) => conflict::check_day(&data, d),
        Err(_) => vec![],
    }
}

/// 检查某条换课/顶课调整是否引入新冲突（对照自己课表 + 教师课表）。
#[tauri::command]
pub fn check_adjustment_conflicts(data: AppData, adjustment: Adjustment) -> Vec<Conflict> {
    conflict::check_adjustment(&data, &adjustment, &data.teachers)
}

/// 检查导入的教师课表内部冲突。
#[tauri::command]
pub fn check_teacher_conflicts(teacher: TeacherSchedule) -> Vec<Conflict> {
    conflict::check_teacher_schedule(&teacher)
}

/// 调用 AI 识别课表图片。
#[tauri::command]
pub async fn recognize_schedule(
    image_bytes: Vec<u8>,
    mime: String,
    config: AiConfig,
) -> Result<RecognitionResult, String> {
    ai::recognize(&config, &image_bytes, &mime)
        .await
        .map_err(|e| e.to_string())
}

/// 计算某日期的教学周。
#[tauri::command]
pub fn teaching_week(term: core::model::Term, date: String) -> u32 {
    match NaiveDate::parse_from_str(&date, "%Y-%m-%d") {
        Ok(d) => core::term::teaching_week(&term, d),
        Err(_) => 0,
    }
}

/// 显示悬浮窗。
#[tauri::command]
pub fn show_float_window(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("floating") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// 隐藏悬浮窗。
#[tauri::command]
pub fn hide_float_window(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("floating") {
        let _ = w.hide();
    }
}

/// 发送系统通知（用于上课提醒）。
#[tauri::command]
pub fn send_reminder(app: tauri::AppHandle, title: String, body: String) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app.notification().builder().title(title).body(body).show();
}

/// 设置开机自动启动（前端设置开关调用）。
#[tauri::command]
pub fn set_autostart(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    if enabled {
        app.autolaunch().enable()
    } else {
        app.autolaunch().disable()
    }
    .map_err(|e| e.to_string())
}
