// feat: 实现本地数据持久化
//! 存储层：应用数据的 JSON 文件读写与备份。
//!
//! 存储位置由调用方（Tauri 命令层）传入 app data dir，保持本层平台无关、可测试。

use std::fs;
use std::path::{Path, PathBuf};

use super::model::AppData;

/// 数据文件名。
const DATA_FILE: &str = "data.json";

/// 存储错误。
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("读取数据失败：{0}")]
    Io(#[from] std::io::Error),
    #[error("数据格式错误：{0}")]
    Parse(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// 数据存储句柄，绑定一个基础目录。
pub struct Store {
    base_dir: PathBuf,
}

impl Store {
    /// 创建存储句柄，确保基础目录存在。
    pub fn new(base_dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&base_dir)?;
        Ok(Self { base_dir })
    }

    /// 数据文件完整路径。
    pub fn data_path(&self) -> PathBuf {
        self.base_dir.join(DATA_FILE)
    }

    /// 读取应用数据；文件不存在时返回默认数据。
    pub fn load(&self) -> Result<AppData> {
        let path = self.data_path();
        if !path.exists() {
            return Ok(AppData::default());
        }
        let raw = fs::read_to_string(&path)?;
        let data: AppData = serde_json::from_str(&raw)?;
        Ok(data)
    }

    /// 保存应用数据（覆盖写）。
    pub fn save(&self, data: &AppData) -> Result<()> {
        let raw = serde_json::to_string_pretty(data)?;
        // 先写临时文件再原子替换，避免写入中断损坏数据
        let tmp = self.base_dir.join("data.json.tmp");
        fs::write(&tmp, raw)?;
        fs::rename(&tmp, self.data_path())?;
        Ok(())
    }

    /// 导出备份到指定目录（如 U 盘）。返回导出的文件路径。
    ///
    /// 备份不包含 AI 接口的 api_key（脱敏）。
    pub fn export(&self, target_dir: &Path) -> Result<PathBuf> {
        fs::create_dir_all(target_dir)?;
        let mut data = self.load()?;
        // 脱敏：备份不含 API Key
        data.settings.ai.api_key = String::new();

        let raw = serde_json::to_string_pretty(&data)?;
        let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
        let name = format!("课表备份_{}.json", stamp);
        let target = target_dir.join(name);
        fs::write(&target, raw)?;
        Ok(target)
    }

    /// 从备份文件恢复数据。
    pub fn restore(&self, backup_path: &Path) -> Result<AppData> {
        let raw = fs::read_to_string(backup_path)?;
        let data: AppData = serde_json::from_str(&raw)?;
        self.save(&data)?;
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("dtt_test_{}_{}", name, uuid::Uuid::new_v4()));
        d
    }

    #[test]
    fn roundtrip_save_load() {
        let dir = tmp_dir("roundtrip");
        let store = Store::new(dir.clone()).unwrap();
        let mut data = AppData::default();
        data.term.name = "测试学期".into();
        store.save(&data).unwrap();

        let loaded = store.load().unwrap();
        assert_eq!(loaded.term.name, "测试学期");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_missing_returns_default() {
        let dir = tmp_dir("missing");
        let store = Store::new(dir.clone()).unwrap();
        let data = store.load().unwrap();
        assert_eq!(data.periods().len(), 6);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn export_redacts_api_key() {
        let dir = tmp_dir("export");
        let store = Store::new(dir.clone()).unwrap();
        let mut data = AppData::default();
        data.settings.ai.api_key = "secret-key".into();
        store.save(&data).unwrap();

        let out = tmp_dir("export_out");
        let path = store.export(&out).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("secret-key"), "备份不应包含 API Key");
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&out).ok();
    }
}
