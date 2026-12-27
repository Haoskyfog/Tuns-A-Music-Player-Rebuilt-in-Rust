//! 记住用户的选择，下次打开时恢复。

use crate::player::Mode;
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    pub frosted: bool,
    pub lyrics: bool,
    /// 用户点过“连接 Apple Music”，下次自动连接
    pub connected: bool,
    pub mode: Mode,
    /// 上次选的歌单
    pub playlist: Option<String>,
}

fn path() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(home.join("Library/Application Support/tuns/settings.json"))
}

/// 程序万一出错退出，把原因记到 ~/Library/Logs/Tuns/crash.log，方便查找
pub fn log_crashes() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(home) = std::env::var_os("HOME") {
            let folder = PathBuf::from(home).join("Library/Logs/Tuns");
            let _ = std::fs::create_dir_all(&folder);
            let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs());
            let trace = std::backtrace::Backtrace::force_capture();
            if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(folder.join("crash.log")) {
                let _ = std::io::Write::write_all(&mut file, format!("[{when}] {info}\n{trace}\n\n").as_bytes());
            }
        }
        usual(info);
    }));
}

/// 软件以前叫 pixel-player：把旧的设置和缓存搬过来，不用重新设置
pub fn adopt_old_files() {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return };
    for folder in ["Library/Application Support", "Library/Caches"] {
        merge(&home.join(folder).join("pixel-player"), &home.join(folder).join("tuns"));
    }
}

/// 把旧文件夹里的东西搬进新文件夹；新的里已经有的就不覆盖
fn merge(old: &std::path::Path, new: &std::path::Path) {
    if !new.exists() {
        let _ = std::fs::rename(old, new);
        return;
    }
    for entry in std::fs::read_dir(old).into_iter().flatten().flatten() {
        merge(&entry.path(), &new.join(entry.file_name()));
    }
}

impl Settings {
    pub fn load() -> Self {
        let text = path().and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default();
        Self::parse(&text)
    }

    /// 文件缺失或损坏时用默认值
    fn parse(text: &str) -> Self {
        let value: Value = serde_json::from_str(text).unwrap_or_default();
        let on = |name: &str| value[name].as_bool().unwrap_or(false);
        let mode = value["mode"].as_u64().and_then(|at| Mode::ALL.get(at as usize)).copied().unwrap_or_default();
        Self { frosted: on("frosted"), lyrics: on("lyrics"), connected: on("connected"), mode, playlist: value["playlist"].as_str().map(Into::into) }
    }

    fn text(&self) -> String {
        json!({ "frosted": self.frosted, "lyrics": self.lyrics, "connected": self.connected, "mode": self.mode as usize, "playlist": self.playlist }).to_string()
    }

    pub fn save(&self) {
        if let Some(path) = path() {
            let _ = path.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(path, self.text());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_files_move_without_overwriting_new_ones() {
        let root = std::env::temp_dir().join(format!("tuns-test-{}", std::process::id()));
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("old/covers/a", "旧");
        write("old/covers/b", "旧");
        write("new/covers/b", "新");
        merge(&root.join("old"), &root.join("new"));
        let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap();
        assert_eq!((read("new/covers/a").as_str(), read("new/covers/b").as_str()), ("旧", "新"));
        merge(&root.join("missing"), &root.join("new")); // 没有旧文件也没关系
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn survives_a_round_trip_and_damage() {
        let settings = Settings { frosted: true, lyrics: false, connected: true, mode: Mode::Shuffle, playlist: Some("ABC".into()) };
        assert_eq!(Settings::parse(&settings.text()), settings);
        assert_eq!(Settings::parse("{坏了"), Settings::default());
    }
}
