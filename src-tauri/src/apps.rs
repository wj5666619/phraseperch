//! 枚举本机已安装应用（注册表卸载项），供默认打开程序选择器使用。
//! 仅 Windows 读取注册表；其他平台返回空列表。

#[derive(serde::Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApp {
    pub name: String,
    pub path: String,
}

/// 从图标/卸载命令字符串中提取第一个可执行文件路径。
fn extract_exe(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let candidate = if s.starts_with('"') {
        s.split('"').nth(1).unwrap_or(s)
    } else {
        s.split_whitespace().next().unwrap_or(s)
    };
    let ext = std::path::Path::new(candidate)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("exe"))
        .unwrap_or(false);
    ext.then(|| candidate.to_string())
}

#[cfg(windows)]
fn scan_root(root: winreg::HKEY, sub: &str, out: &mut Vec<InstalledApp>) {
    use winreg::RegKey;
    let hk = RegKey::predef(root);
    let Ok(key) = hk.open_subkey(sub) else {
        return;
    };
    let subkeys: Vec<String> = key.enum_keys().filter_map(|k| k.ok()).collect();
    for name in subkeys {
        let Ok(sub_key) = key.open_subkey(&name) else {
            continue;
        };
        let Ok(display) = sub_key.get_value::<String, _>("DisplayName") else {
            continue;
        };
        if display.trim().is_empty() {
            continue;
        }
        let icon = sub_key
            .get_value::<String, _>("DisplayIcon")
            .unwrap_or_default();
        let uninstall = sub_key
            .get_value::<String, _>("UninstallString")
            .unwrap_or_default();
        let Some(exe) = extract_exe(&icon).or_else(|| extract_exe(&uninstall)) else {
            continue;
        };
        out.push(InstalledApp {
            name: display,
            path: exe,
        });
    }
}

/// 枚举已安装应用，按名称排序并按名称去重。
#[tauri::command]
pub fn list_installed_apps() -> Vec<InstalledApp> {
    let mut out: Vec<InstalledApp> = Vec::new();
    #[cfg(windows)]
    {
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        scan_root(
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
            &mut out,
        );
        scan_root(
            HKEY_LOCAL_MACHINE,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
            &mut out,
        );
        scan_root(
            HKEY_LOCAL_MACHINE,
            r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
            &mut out,
        );
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    out
}
