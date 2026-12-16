use std::{
    collections::HashSet,
    fs,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

const CONFIG_FILE_NAME: &str = "local-browsers.json";
/// 前端与 Rust 共用的“系统默认浏览器”保留标识。
pub const DEFAULT_BROWSER_ID: &str = "default";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalBrowser {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub executable: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub profile: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalBrowserConfig {
    #[serde(default)]
    pub browsers: Vec<LocalBrowser>,
    /// None 表示系统默认浏览器。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_selected_browser_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalBrowserPortStatus {
    pub available: bool,
    pub message: String,
}

#[derive(Debug)]
struct BrowserLaunchPlan {
    command: Command,
    notice: Option<String>,
}

fn config_path() -> Result<PathBuf, String> {
    let dirs = ProjectDirs::from("com", "coter", "CoterEncrypt")
        .ok_or_else(|| "无法解析应用配置目录".to_string())?;
    Ok(dirs.config_dir().join(CONFIG_FILE_NAME))
}

fn write_config(config: &LocalBrowserConfig) -> Result<(), String> {
    let path = config_path()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("创建本地浏览器配置目录失败 {}: {error}", parent.display()))?;
    }
    let content = serde_json::to_string_pretty(config)
        .map_err(|error| format!("序列化本地浏览器配置失败: {error}"))?;
    fs::write(&path, content)
        .map_err(|error| format!("写入本地浏览器配置失败 {}: {error}", path.display()))
}

fn normalize_browser_id(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != DEFAULT_BROWSER_ID)
        .map(str::to_string)
}

fn normalize_config(config: LocalBrowserConfig) -> Result<LocalBrowserConfig, String> {
    let mut browsers = Vec::with_capacity(config.browsers.len());
    let mut seen_ids = HashSet::new();
    let mut seen_names = HashSet::new();

    for browser in config.browsers {
        let browser = LocalBrowser {
            id: browser.id.trim().to_string(),
            name: browser.name.trim().to_string(),
            executable: browser.executable.trim().to_string(),
            port: browser.port,
            profile: browser.profile.trim().to_string(),
        };
        if browser.id.is_empty() {
            return Err("浏览器配置缺少 ID，请刷新后重试".into());
        }
        if browser.name.is_empty() {
            return Err("请填写浏览器名称".into());
        }
        if browser.executable.is_empty() {
            return Err("请填写浏览器可执行文件路径".into());
        }
        if browser.profile.is_empty() {
            return Err("请填写独立用户数据目录".into());
        }
        if browser.port == 0 {
            return Err("调试端口必须在 1 到 65535 之间".into());
        }
        if !seen_ids.insert(browser.id.clone()) {
            return Err(format!("浏览器配置 ID 重复：{}", browser.id));
        }
        if !seen_names.insert(browser.name.clone()) {
            return Err(format!("浏览器配置名称重复：{}", browser.name));
        }
        browsers.push(browser);
    }

    let last_selected_browser_id = normalize_browser_id(
        config.last_selected_browser_id.as_deref(),
    )
    .filter(|id| browsers.iter().any(|browser| browser.id == *id));

    Ok(LocalBrowserConfig {
        browsers,
        last_selected_browser_id,
    })
}

#[tauri::command]
pub fn load_local_browsers() -> Result<Option<LocalBrowserConfig>, String> {
    let path = config_path()?;
    if !path.is_file() {
        return Ok(None);
    }
    let content = fs::read_to_string(&path)
        .map_err(|error| format!("读取本地浏览器配置失败 {}: {error}", path.display()))?;
    let config: LocalBrowserConfig = serde_json::from_str(&content)
        .map_err(|error| format!("解析本地浏览器配置失败: {error}"))?;
    normalize_config(config).map(Some)
}

#[tauri::command]
pub fn save_local_browsers(config: LocalBrowserConfig) -> Result<LocalBrowserConfig, String> {
    let normalized = normalize_config(config)?;
    write_config(&normalized)?;
    Ok(normalized)
}

fn port_is_available(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_ok()
}

#[tauri::command]
pub fn check_local_browser_port(port: u16) -> Result<LocalBrowserPortStatus, String> {
    if port == 0 {
        return Err("请输入 1 到 65535 之间的端口".into());
    }
    if port_is_available(port) {
        Ok(LocalBrowserPortStatus {
            available: true,
            message: format!("调试端口 {port} 可用"),
        })
    } else {
        Ok(LocalBrowserPortStatus {
            available: false,
            message: format!("调试端口 {port} 已被占用"),
        })
    }
}

fn website_url(address: &str) -> Result<url::Url, String> {
    url::Url::parse(address.trim())
        .ok()
        .filter(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.has_host()
                && url.username().is_empty()
                && url.password().is_none()
        })
        .ok_or_else(|| "请配置有效的 HTTP 或 HTTPS 网站地址".to_string())
}

fn resolve_executable(executable: &str) -> Result<PathBuf, String> {
    let executable = executable.trim();
    if executable.is_empty() {
        return Err("请填写浏览器可执行文件路径".into());
    }
    let path = Path::new(executable);
    if !path.is_absolute() {
        return Err(format!("浏览器可执行文件必须填写完整路径：{executable}"));
    }
    if !path.is_file() {
        return Err(format!("浏览器可执行文件不存在：{executable}"));
    }
    Ok(path.to_path_buf())
}

fn resolve_profile_directory(profile: &str) -> Result<PathBuf, String> {
    let profile = profile.trim();
    if profile.is_empty() {
        return Err("请填写独立用户数据目录".into());
    }
    let directory = if let Some(relative) = profile
        .strip_prefix("~/")
        .or_else(|| profile.strip_prefix("$HOME/"))
    {
        directories::BaseDirs::new()
            .ok_or("无法定位用户主目录")?
            .home_dir()
            .join(relative)
    } else {
        PathBuf::from(profile)
    };
    if !directory.is_absolute() {
        return Err(format!(
            "用户数据目录必须使用绝对路径或以 ~/ 开头：{profile}"
        ));
    }
    if directory.is_file() {
        return Err(format!(
            "用户数据目录不能是文件：{}",
            directory.display()
        ));
    }
    Ok(directory)
}

fn build_browser_command(
    browser: &LocalBrowser,
    url: Option<&str>,
    strict_port: bool,
) -> Result<BrowserLaunchPlan, String> {
    if browser.port == 0 {
        return Err("请输入 1 到 65535 之间的端口".into());
    }
    let port_available = port_is_available(browser.port);
    if strict_port && !port_available {
        return Err(format!("调试端口 {} 已被占用，已取消启动", browser.port));
    }

    let executable = resolve_executable(&browser.executable)?;
    let profile = resolve_profile_directory(&browser.profile)?;

    let mut command = Command::new(executable);
    command
        .arg(format!("--user-data-dir={}", profile.display()))
        .args(["--no-first-run", "--no-default-browser-check"]);

    let notice = if port_available {
        command.arg(format!("--remote-debugging-port={}", browser.port));
        None
    } else {
        Some(format!(
            "调试端口 {} 已被占用，已跳过调试端口打开；如页面未出现，请关闭占用该端口的程序后重试",
            browser.port
        ))
    };

    if let Some(address) = url {
        let parsed = website_url(address)?;
        command.arg(parsed.as_str());
    }

    Ok(BrowserLaunchPlan { command, notice })
}

fn spawn_browser(
    browser: &LocalBrowser,
    url: Option<&str>,
    strict_port: bool,
) -> Result<Option<String>, String> {
    let BrowserLaunchPlan { mut command, notice } =
        build_browser_command(browser, url, strict_port)?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("无法启动浏览器：{err}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(notice)
}

/// 按配置 ID 解析本地浏览器，配置缺失或失效时返回明确提示。
pub(crate) fn resolve_browser(id: &str) -> Result<LocalBrowser, String> {
    let id = id.trim();
    let config = load_local_browsers()?
        .ok_or_else(|| "未找到浏览器配置，请先在「设置 → 本地浏览器」中保存配置".to_string())?;
    config
        .browsers
        .into_iter()
        .find(|browser| browser.id == id)
        .ok_or_else(|| {
            format!(
                "未找到所选浏览器配置（{id}），可能已被删除，请在「设置 → 本地浏览器」中重新选择"
            )
        })
}

/// 在指定本地浏览器中打开桥接页，端口被占用时复用已运行环境并返回提示。
pub(crate) fn open_url_in_browser(
    browser: &LocalBrowser,
    url: &str,
) -> Result<Option<String>, String> {
    spawn_browser(browser, Some(url), false)
}

#[tauri::command]
pub fn launch_local_browser(
    executable: String,
    profile: String,
    port: u16,
    url: Option<String>,
) -> Result<(), String> {
    let browser = LocalBrowser {
        id: String::new(),
        name: String::new(),
        executable,
        port,
        profile,
    };
    spawn_browser(&browser, url.as_deref(), true)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn website_addresses_only() {
        assert!(website_url("https://example.com/path?q=1#home").is_ok());
        for value in [
            "--flag",
            "file:///tmp",
            "javascript:void(0)",
            "https://user@example.com",
        ] {
            assert!(website_url(value).is_err());
        }
    }

    #[test]
    fn occupied_port_blocks_launch_before_spawn() {
        let socket = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = socket.local_addr().unwrap().port();
        let error = launch_local_browser(String::new(), String::new(), port, None).unwrap_err();
        assert!(error.contains(&format!("{port} 已被占用")));
        drop(socket);
        assert!(check_local_browser_port(port).unwrap().available);
        assert!(check_local_browser_port(0).is_err());
    }

    #[test]
    fn normalizes_config_and_clears_stale_selection() {
        let config = normalize_config(LocalBrowserConfig {
            browsers: vec![
                LocalBrowser {
                    id: "a".into(),
                    name: " 乌兰察布公积金 ".into(),
                    executable: " /opt/chrome ".into(),
                    port: 9222,
                    profile: " ~/.bfa/profiles/a ".into(),
                },
                LocalBrowser {
                    id: "b".into(),
                    name: "西宁公积金".into(),
                    executable: "/opt/chrome".into(),
                    port: 9223,
                    profile: "/tmp/b".into(),
                },
            ],
            last_selected_browser_id: Some("missing".into()),
        })
        .unwrap();
        assert_eq!(config.browsers[0].name, "乌兰察布公积金");
        assert_eq!(config.browsers[0].executable, "/opt/chrome");
        assert!(config.last_selected_browser_id.is_none());

        let config = normalize_config(LocalBrowserConfig {
            browsers: vec![LocalBrowser {
                id: "a".into(),
                name: "A".into(),
                executable: "/opt/chrome".into(),
                port: 9222,
                profile: "/tmp/a".into(),
            }],
            last_selected_browser_id: Some(DEFAULT_BROWSER_ID.into()),
        })
        .unwrap();
        assert!(config.last_selected_browser_id.is_none());
    }

    #[test]
    fn rejects_invalid_or_duplicate_configs() {
        let base = LocalBrowser {
            id: "a".into(),
            name: "A".into(),
            executable: "/opt/chrome".into(),
            port: 9222,
            profile: "/tmp/a".into(),
        };
        assert!(normalize_config(LocalBrowserConfig {
            browsers: vec![LocalBrowser {
                port: 0,
                ..base.clone()
            }],
            last_selected_browser_id: None,
        })
        .is_err());
        assert!(normalize_config(LocalBrowserConfig {
            browsers: vec![base.clone(), LocalBrowser { id: "b".into(), ..base.clone() }],
            last_selected_browser_id: None,
        })
        .is_err());
    }

    #[test]
    fn occupied_port_opens_without_debug_port_and_notice() {
        let dir = tempdir().unwrap();
        let executable = dir.path().join("chrome");
        fs::write(&executable, b"").unwrap();
        let socket = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = socket.local_addr().unwrap().port();
        let browser = LocalBrowser {
            id: "a".into(),
            name: "A".into(),
            executable: executable.to_string_lossy().to_string(),
            port,
            profile: dir.path().join("profile").to_string_lossy().to_string(),
        };

        let plan = build_browser_command(&browser, Some("https://example.com/"), false).unwrap();
        assert!(plan
            .notice
            .as_deref()
            .unwrap_or_default()
            .contains(&format!("{port} 已被占用")));
        let args: Vec<String> = plan
            .command
            .get_args()
            .map(|arg| arg.to_string_lossy().to_string())
            .collect();
        assert!(!args
            .iter()
            .any(|arg| arg.starts_with("--remote-debugging-port=")));
        assert!(args.iter().any(|arg| arg == "https://example.com/"));

        let error = build_browser_command(&browser, None, true).unwrap_err();
        assert!(error.contains(&format!("{port} 已被占用")));
    }
}
