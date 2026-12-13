//! 枚举本机已安装应用（注册表卸载项），供默认打开程序选择器使用。
//! 仅 Windows 读取注册表；其他平台返回空列表。

#[derive(serde::Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApp {
    pub name: String,
    pub path: String,
}

/// 命令行里提取首个可执行文件：去掉引号、剥离图标索引 `,n`，
/// 校验为绝对路径且文件存在、扩展名 exe。
fn extract_exe(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }

    // 取首段命令：引号内整体；无引号取到首个空白。
    let mut cmd = if let Some(q) = s.strip_prefix('"') {
        q.split('"').next().unwrap_or("")
    } else {
        s.split_whitespace().next().unwrap_or("")
    };

    // 剥离图标/资源索引后缀：`,0`、`,1`、`,-101`
    if let Some(comma) = cmd.rfind(',') {
        let tail = &cmd[comma + 1..];
        if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit() || c == '-') {
            cmd = &cmd[..comma];
        }
    }

    let check = |p: &str| -> Option<String> {
        let p = p.trim();
        if p.is_empty() {
            return None;
        }
        let ext = std::path::Path::new(p)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("exe"))
            .unwrap_or(false);
        if !ext {
            return None;
        }
        let path = std::path::PathBuf::from(p);
        if !path.is_absolute() {
            return None;
        }
        Some(p.to_string())
    };

    if let Some(v) = check(cmd) {
        return Some(v);
    }

    // 回退：整串中定位第一个 .exe（兼容含空格文件名且未加引号），截取到其后。
    let lower = s.to_lowercase();
    if let Some(idx) = lower.find(".exe") {
        let end = idx + 4;
        if end <= s.len() {
            let cand = s[..end].trim_matches('"').trim();
            if let Some(v) = check(cand) {
                return Some(v);
            }
        }
    }
    None
}

/// 是否为卸载器/安装器/运行时等非应用本体（不作为打开程序候选）。
fn is_noise(exe: &str) -> bool {
    let base = std::path::Path::new(exe)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    const NOISE: &[&str] = &[
        "msiexec.exe",
        "rundll32.exe",
        "regsvr32.exe",
        "regedit.exe",
        "uninstall.exe",
        "unins000.exe",
        "unins001.exe",
        "setup.exe",
        "install.exe",
        "vs_setup.exe",
        "winsdksetup.exe",
        "vc_redist.x64.exe",
        "vc_redist.x86.exe",
    ];
    if NOISE.contains(&base.as_str()) {
        return true;
    }
    // 卸载/安装器常见前缀与运行时包
    if base.starts_with("unins") || base.starts_with("vc_redist") {
        return true;
    }
    false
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

        // 过滤系统组件与父级子安装项
        if let Ok(comp) = sub_key.get_value::<u32, _>("SystemComponent") {
            if comp != 0 {
                continue;
            }
        }
        if let Ok(parent) = sub_key.get_value::<String, _>("ParentKeyName") {
            if !parent.trim().is_empty() {
                continue;
            }
        }

        let icon = sub_key
            .get_value::<String, _>("DisplayIcon")
            .unwrap_or_default();
        let uninstall = sub_key
            .get_value::<String, _>("UninstallString")
            .unwrap_or_default();

        // 优先图标指向的本体程序，其次卸载命令；两者都不可用则跳过。
        let Some(exe) = extract_exe(&icon).or_else(|| extract_exe(&uninstall)) else {
            continue;
        };
        if !std::path::Path::new(&exe).exists() {
            continue;
        }
        if is_noise(&exe) {
            continue;
        }

        out.push(InstalledApp {
            name: display,
            path: exe,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_icon_index_suffix() {
        let exe = extract_exe(r"C:\App\LiuliMusic.exe,0").unwrap();
        assert_eq!(exe, r"C:\App\LiuliMusic.exe");
        let exe = extract_exe(r"C:\App\OneDriveSetup.exe,-101").unwrap();
        assert_eq!(exe, r"C:\App\OneDriveSetup.exe");
    }

    #[test]
    fn rejects_noise_installers() {
        assert!(is_noise("MsiExec.exe"));
        assert!(is_noise("rundll32.exe"));
        assert!(is_noise(r"D:\App\unins000.exe"));
        assert!(!is_noise(r"D:\App\TieZ.exe"));
    }

    #[test]
    fn extract_empty_and_relative() {
        assert!(extract_exe("").is_none());
        assert!(extract_exe("   ").is_none());
        assert!(extract_exe("MsiExec.exe /X{GUID}").is_none());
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
