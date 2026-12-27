//! 客户端写不了控制台，只能先把状态存进静态量 / 本地日志，
//! 再由服务端的钩子顺手打出来——玩家只要把日志发过来就够了。
use mod_api::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;
const NS: &str = "touhou_little_maid";
/// 世界加载完成前不写文件，免得写到一半的世界目录里。
static WORLD: AtomicBool = AtomicBool::new(false);
static DIAG: Mutex<Option<String>> = Mutex::new(None);

pub fn world_ready() {
    WORLD.store(true, Relaxed);
}
fn local_path(path: &str) -> Option<ConfigPath> {
    ConfigPath::new(path).ok()
}
fn local_read(host: &dyn Host, path: &str) -> Option<Vec<u8>> {
    host.data_files().read(&local_path(path)?).ok()
}

/// 存一条客户端状态，等下次服务端钩子触发时打出来。
pub fn diag(line: String) {
    *DIAG.lock().unwrap_or_else(|e| e.into_inner()) = Some(line);
}
pub fn take_diag() -> Option<String> {
    DIAG.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// 直接把一行写进服务器控制台与 latest.log（前缀 `[touhou_little_maid]`）。
pub fn slog(host: &dyn ServerHost, line: &str) {
    let _ = host
        .messages()
        .console_log(NS, ConsoleLevel::Warn, line);
}

/// 追加到 horizon-mod-data 下的「启动记录.txt」（保留末尾 2000 字）。
pub fn crumb(host: &dyn Host, line: &str) {
    if !WORLD.load(Relaxed) {
        return;
    }
    let Some(path) = local_path("启动记录.txt") else {
        return;
    };
    let mut text = local_read(host, "启动记录.txt")
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    text.push_str(line);
    text.push('\n');
    if text.len() > 4000 {
        text = text
            .chars()
            .skip(text.chars().count().saturating_sub(2000))
            .collect();
    }
    let _ = host.data_files().write(&path, text.as_bytes());
}

/// 服务端 tick 的钩子：目前没有客户端统计可打，留空占位（钩子注册在 lib.rs）。
pub fn report(_host: &dyn ServerHost) {}

/// 客户端侧的渲染统计（YSM 皮肤功能移除后为空串）。
pub fn stats() -> String {
    String::new()
}
