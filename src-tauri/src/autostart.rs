/// 开机自启：通过当前用户注册表 Run 键登记/移除本程序。
/// 仅 Windows 生效；其他平台为空实现，便于跨平台编译。

#[cfg(windows)]
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE_NAME: &str = "PhrasePerch";

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (run, _) = hkcu
        .create_subkey(RUN_KEY)
        .map_err(|e| format!("打开自启注册表项失败：{e}"))?;

    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let quoted = format!("\"{}\"", exe.display());
        run.set_value(VALUE_NAME, &quoted)
            .map_err(|e| format!("写入自启项失败：{e}"))?;
    } else if run.delete_value(VALUE_NAME).is_err() {
        // 原本未登记不算错误
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_autostart(_enabled: bool) -> Result<(), String> {
    Ok(())
}
