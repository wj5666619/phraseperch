//! 管理员开机自启：通过任务计划程序登记 ONLOGON 触发器 + `HighestAvailable` 级别任务。
//!
//! 注册表 Run 键无法以提升权限启动程序；要在登录时直接拉起管理员实例，只能用任务计划任务。
//! 非管理员调用时由 UAC 提权拉起一个临时实例，识别命令行参数后完成建/删任务即退出。
//!
//! 仅 Windows 生效；其他平台为空实现，便于跨平台编译。

#[cfg(windows)]
pub mod inner {
  use std::os::windows::process::CommandExt;
  use std::process::Command;

  /// 任务名（带子目录，避免与其他计划任务混淆）。
  pub const TASK_NAME: &str = r"PhrasePerch\ElevatedAutostart";
  /// 隐藏控制台窗口标志。
  const CREATE_NO_WINDOW: u32 = 0x0800_0000;

  fn exe_path() -> Result<String, String> {
    Ok(std::env::current_exe()
      .map_err(|e| e.to_string())?
      .to_string_lossy()
      .into_owned())
  }

  fn current_user() -> String {
    let name = std::env::var("USERNAME").unwrap_or_default();
    match std::env::var("USERDOMAIN") {
      Ok(domain) if !domain.is_empty() => format!("{domain}\\{name}"),
      _ => name,
    }
  }

  fn xml_escape(value: &str) -> String {
    value
      .replace('&', "&amp;")
      .replace('<', "&lt;")
      .replace('>', "&gt;")
      .replace('"', "&quot;")
  }

  /// 生成任务定义 XML：登录触发、最高可用权限、电池可用、无执行时长限制。
  fn task_xml(exe: &str, user: &str) -> String {
    let exe = xml_escape(exe);
    let user = xml_escape(user);
    format!(
      r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{user}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe}</Command>
      <Arguments></Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
  }

  /// 任务是否已登记。
  pub fn is_installed() -> bool {
    Command::new("schtasks")
      .args(["/Query", "/TN", TASK_NAME])
      .creation_flags(CREATE_NO_WINDOW)
      .output()
      .map(|o| o.status.success())
      .unwrap_or(false)
  }

  /// 清理 HKCU Run 键下旧的普通自启值，避免普通自启与提权任务并存。
  fn clear_registry_run_entry() -> Result<(), String> {
    use winreg::enums::*;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
      .open_subkey_with_flags(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
        KEY_WRITE | KEY_READ,
      )
      .map_err(|e| e.to_string())?;
    let _ = key.delete_value("PhrasePerch");
    Ok(())
  }

  /// 登记提权任务（需要管理员权限）。
  pub fn install() -> Result<(), String> {
    let xml = task_xml(&exe_path()?, &current_user());
    // schtasks 按声明编码读取，写入 UTF-16 LE 带 BOM 的临时文件。
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(xml.encode_utf16().flat_map(u16::to_le_bytes));
    let xml_path = std::env::temp_dir().join(format!(
      "phraseperch-autostart-{}.xml",
      std::process::id()
    ));
    std::fs::write(&xml_path, bytes).map_err(|e| format!("写入任务定义失败：{e}"))?;
    let status = Command::new("schtasks")
      .args(["/Create", "/TN", TASK_NAME, "/XML"])
      .arg(&xml_path)
      .arg("/F")
      .creation_flags(CREATE_NO_WINDOW)
      .status();
    let _ = std::fs::remove_file(&xml_path);
    let status = status.map_err(|e| format!("schtasks 创建任务失败：{e}"))?;
    if !status.success() {
      return Err("创建提权自启任务失败（需要管理员权限）".to_string());
    }
    clear_registry_run_entry()?;
    Ok(())
  }

  /// 移除提权任务。
  pub fn uninstall() -> Result<(), String> {
    if !is_installed() {
      return Ok(());
    }
    let status = Command::new("schtasks")
      .args(["/Delete", "/TN", TASK_NAME, "/F"])
      .creation_flags(CREATE_NO_WINDOW)
      .status();
    let status = status.map_err(|e| format!("schtasks 删除任务失败：{e}"))?;
    if !status.success() {
      return Err("移除提权自启任务失败".to_string());
    }
    Ok(())
  }

  /// 通过 UAC 提权拉起一个临时实例执行建/删任务，随后轮询状态。
  /// 临时实例识别命令行参数后自行退出，不进入主界面。
  pub fn run_elevated(install: bool) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let exe = exe_path()?;
    let arg = if install {
      "--install-elevated-autostart"
    } else {
      "--uninstall-elevated-autostart"
    };

    let exe_wide: Vec<u16> = OsStr::new(&exe)
      .encode_wide()
      .chain(std::iter::once(0))
      .collect();
    let args_wide: Vec<u16> = OsStr::new(arg)
      .encode_wide()
      .chain(std::iter::once(0))
      .collect();
    let runas: Vec<u16> = OsStr::new("runas")
      .encode_wide()
      .chain(std::iter::once(0))
      .collect();

    unsafe {
      let result = ShellExecuteW(
        std::ptr::null_mut() as HWND,
        runas.as_ptr(),
        exe_wide.as_ptr(),
        args_wide.as_ptr(),
        std::ptr::null(),
        SW_HIDE,
      );
      // ShellExecuteW 返回值 <= 32 视为失败（含用户取消 UAC）。
      if result.is_null() || result as usize <= 32 {
        return Err("提权启动失败或被取消".to_string());
      }
    }

    // 轮询任务登记状态，最多等待约 2 秒。
    for _ in 0..20 {
      if is_installed() == install {
        return Ok(());
      }
      std::thread::sleep(std::time::Duration::from_millis(100));
    }

    if install {
      Err("提权自启任务未能创建".to_string())
    } else if is_installed() {
      Err("提权自启任务未能移除".to_string())
    } else {
      Ok(())
    }
  }
}

#[cfg(not(windows))]
pub mod inner {
  pub fn is_installed() -> bool {
    false
  }
  pub fn install() -> Result<(), String> {
    Ok(())
  }
  pub fn uninstall() -> Result<(), String> {
    Ok(())
  }
  pub fn run_elevated(_install: bool) -> Result<(), String> {
    Ok(())
  }
}
