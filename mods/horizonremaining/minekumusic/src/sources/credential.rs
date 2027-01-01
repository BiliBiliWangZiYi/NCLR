//! 凭证存储目录（对应上游 `CredentialStore.kt`）：
//! - 独立于模组配置文件目录的用户级目录（Linux `$XDG_CONFIG_HOME/dangomusic` 或 `~/.config/dangomusic`，
//!   Windows `%APPDATA%/DangoMusic`，macOS `~/Library/Application Support/DangoMusic`）；
//! - 首次创建时尝试迁移旧目录 `<instance>/config/dangomusic/<provider>` 中的凭证文件（清理 `.tmp`，移动或删除旧文件）；
//! - Unix 下目录权限收紧为 0700；仅在后台线程调用文件 I/O。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct CredentialStore {
    user_dir: PathBuf,
}

static USER_DIR_OVERRIDE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

impl CredentialStore {
    /// 在游戏实例目录初始化后设置凭据根目录（只允许设置一次，优先于系统目录）。
    pub fn set_user_dir_override(dir: PathBuf) -> bool {
        USER_DIR_OVERRIDE.set(dir).is_ok()
    }

    pub fn user_dir() -> PathBuf {
        if let Some(over) = USER_DIR_OVERRIDE.get() {
            return over.clone();
        }
        #[cfg(target_os = "windows")]
        {
            if let Ok(appdata) = std::env::var("APPDATA") {
                if !appdata.trim().is_empty() {
                    return PathBuf::from(appdata).join("DangoMusic");
                }
            }
            home_dir().join("AppData").join("Roaming").join("DangoMusic")
        }
        #[cfg(target_os = "macos")]
        {
            home_dir().join("Library").join("Application Support").join("DangoMusic")
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
                if xdg.starts_with('/') {
                    return PathBuf::from(xdg).join("dangomusic");
                }
            }
            home_dir().join(".config").join("dangomusic")
        }
    }

    pub fn with_user_dir(user_dir: PathBuf) -> Self {
        Self { user_dir }
    }

    /// 在后台线程打开 provider 专属目录（`netease` / `qq` / `kugou`）。
    pub fn open(&self, provider: &str, legacy_root: Option<&Path>) -> io::Result<PathBuf> {
        if !provider.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || provider.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid credential provider name"));
        }
        fs::create_dir_all(&self.user_dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.user_dir, fs::Permissions::from_mode(0o700));
        }
        // 写探针验证目录可写
        let probe = self.user_dir.join(format!(".write-test-{}", std::process::id()));
        fs::write(&probe, b"ok")?;
        let _ = fs::remove_file(&probe);

        let dir = self.user_dir.join(provider);
        if dir.exists() {
            return Ok(dir);
        }
        fs::create_dir_all(&dir)?;

        if let Some(root) = legacy_root {
            let legacy = root.join(provider);
            if legacy.is_dir() && legacy != dir {
                if let Ok(entries) = fs::read_dir(&legacy) {
                    for entry in entries.flatten() {
                        let src = entry.path();
                        if src.extension().and_then(|s| s.to_str()) == Some("tmp") {
                            let _ = fs::remove_file(&src);
                            continue;
                        }
                        if !src.is_file() {
                            continue;
                        }
                        let dst = dir.join(entry.file_name());
                        if dst.exists() {
                            continue;
                        }
                        if fs::rename(&src, &dst).is_err() {
                            if fs::copy(&src, &dst).is_ok() {
                                let _ = fs::remove_file(&src);
                            }
                        }
                    }
                }
            }
        }
        Ok(dir)
    }
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credential_store_migrates_legacy_files_and_ignores_tmp() {
        let base = std::env::temp_dir().join(format!("mkm-cred-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let user_dir = base.join("user");
        let legacy_root = base.join("legacy");
        fs::create_dir_all(legacy_root.join("netease")).unwrap();
        fs::write(legacy_root.join("netease/cookie.txt"), "MUSIC_U=1").unwrap();
        fs::write(legacy_root.join("netease/cookie.txt.tmp"), "partial").unwrap();

        let store = CredentialStore::with_user_dir(user_dir);
        let dir = store.open("netease", Some(&legacy_root)).unwrap();
        assert_eq!(fs::read_to_string(dir.join("cookie.txt")).unwrap(), "MUSIC_U=1");
        assert!(!dir.join("cookie.txt.tmp").exists());
        assert!(store.open("../escape", None).is_err());

        let _ = fs::remove_dir_all(&base);
    }
}
