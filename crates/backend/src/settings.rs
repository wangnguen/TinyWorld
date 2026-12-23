//! Loads and saves `settings.json` next to `world.json`. The settings themselves are in `tinyworld_core`.

use crate::error::AppResult;
use crate::storage::write_atomic;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
pub use tinyworld_core::settings::*;

pub struct SettingsStore {
    path: PathBuf,
    current: Mutex<Settings>,
}

impl SettingsStore {
    /// Chưa có file hoặc file hỏng thì dùng mặc định (file hỏng sẽ bị ghi đè ở lần lưu sau).
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("settings.json");
        let settings = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice::<Settings>(&bytes).unwrap_or_else(|e| {
                log!("settings.json hỏng, dùng cài đặt mặc định: {e}");
                Settings::default()
            }),
            Err(e) if e.kind() == ErrorKind::NotFound => Settings::default(),
            Err(e) => {
                log!("Không đọc được settings.json, dùng cài đặt mặc định: {e}");
                Settings::default()
            }
        };
        Self {
            path,
            current: Mutex::new(settings.sanitized()),
        }
    }

    pub fn get(&self) -> Settings {
        self.current.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Lưu và trả về giá trị thật sự được dùng (đã kẹp lại).
    pub fn set(&self, settings: Settings) -> AppResult<Settings> {
        let settings = settings.sanitized();
        write_atomic(&self.path, &serde_json::to_vec_pretty(&settings)?)?;
        *self.current.lock().unwrap_or_else(|e| e.into_inner()) = settings.clone();
        Ok(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tinyworld-settings-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn chua_co_file_thi_dung_mac_dinh_luu_roi_doc_lai() {
        let dir = temp_dir("roundtrip");
        let store = SettingsStore::load(&dir);
        assert_eq!(store.get(), Settings::default());
        let saved = store
            .set(Settings {
                size: 1.5,
                speed: 0.5,
                pets: vec!["b-kitsu".into(), "a-momo".into()],
                ..Settings::default()
            })
            .unwrap();
        assert_eq!(SettingsStore::load(&dir).get(), saved);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn gia_tri_ngoai_khoang_thi_kep_lai() {
        let dir = temp_dir("clamp");
        let saved = SettingsStore::load(&dir)
            .set(Settings {
                size: 10.0,
                speed: 0.0,
                ..Settings::default()
            })
            .unwrap();
        assert_eq!(
            saved,
            Settings {
                size: 2.0,
                speed: 0.5,
                ..Settings::default()
            }
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn file_hong_hoac_thieu_truong_van_chay() {
        let dir = temp_dir("corrupt");
        fs::write(dir.join("settings.json"), b"{ not json").unwrap();
        assert_eq!(SettingsStore::load(&dir).get(), Settings::default());
        fs::write(dir.join("settings.json"), br#"{ "speed": 1.5, "moi": true }"#).unwrap();
        assert_eq!(
            SettingsStore::load(&dir).get(),
            Settings {
                speed: 1.5,
                ..Settings::default()
            }
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn file_ban_cu_mot_nhan_vat_thanh_danh_sach() {
        let dir = temp_dir("legacy");
        fs::write(dir.join("settings.json"), br#"{ "size": 1.5, "pet": "b-kitsu" }"#).unwrap();
        let store = SettingsStore::load(&dir);
        assert_eq!(store.get().pets, vec!["b-kitsu".to_string()]);
        // Chọn thêm rồi lưu: có `pets`, `pet` là con đầu tiên để bản cũ vẫn đọc được.
        store
            .set(Settings {
                pets: vec!["c-lumi".into(), "b-kitsu".into()],
                ..store.get()
            })
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("settings.json")).unwrap()).unwrap();
        assert_eq!(json["pets"], serde_json::json!(["c-lumi", "b-kitsu"]));
        assert_eq!(json["pet"], "c-lumi");
        // `pets` có rồi thì `pet` không ghi đè lên.
        assert_eq!(SettingsStore::load(&dir).get().pets, ["c-lumi", "b-kitsu"]);
        fs::remove_dir_all(dir).unwrap();
    }
}
