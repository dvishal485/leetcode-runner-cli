use std::path::PathBuf;
use std::process::Command;

use color_eyre::eyre::{self, Context, Result, bail};
use directories::BaseDirs;

use super::storage::{AuthConfig, CredentialStore};

#[cfg(target_os = "linux")]
const SYSTEMD_SERVICE_NAME: &str = "leetcode-runner-refresh.service";
#[cfg(target_os = "linux")]
const SYSTEMD_TIMER_NAME: &str = "leetcode-runner-refresh.timer";

#[cfg(target_os = "macos")]
const LAUNCHD_LABEL: &str = "com.dvishal485.leetcode-runner-refresh";

#[cfg(target_os = "windows")]
const WINDOWS_TASK_NAME: &str = "LeetCodeRunnerRefresh";

pub fn enable_auto_refresh(store: &CredentialStore) -> Result<()> {
    let mut config = store.load_config()?;
    let interval_days = config.refresh_interval_days.max(1);
    let exe_path = std::env::current_exe().wrap_err("Failed to resolve current executable path")?;

    install_os_scheduler(&exe_path, interval_days)?;

    config.auto_refresh_enabled = true;
    store.save_config(&config)?;
    Ok(())
}

pub fn disable_auto_refresh(store: &CredentialStore) -> Result<()> {
    uninstall_os_scheduler()?;

    let mut config = store.load_config()?;
    config.auto_refresh_enabled = false;
    store.save_config(&config)?;
    Ok(())
}

pub fn scheduler_status_summary(config: &AuthConfig) -> String {
    if !config.auto_refresh_enabled {
        return "disabled".to_string();
    }

    #[cfg(target_os = "linux")]
    {
        if let Ok(output) = Command::new("systemctl")
            .args(["--user", "is-enabled", SYSTEMD_TIMER_NAME])
            .output()
        {
            let state = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if output.status.success() {
                return format!(
                    "enabled (systemd timer: {}, every {} days)",
                    state, config.refresh_interval_days
                );
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(plist) = macos_plist_path() {
            if plist.exists() {
                return format!(
                    "enabled (launchd agent, every {} days)",
                    config.refresh_interval_days
                );
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(output) = Command::new("schtasks")
            .args(["/Query", "/TN", WINDOWS_TASK_NAME])
            .output()
        {
            if output.status.success() {
                return format!(
                    "enabled (Task Scheduler, every {} days)",
                    config.refresh_interval_days
                );
            }
        }
    }

    format!(
        "enabled in config (every {} days)",
        config.refresh_interval_days
    )
}

#[cfg(target_os = "linux")]
fn systemd_user_dir() -> Result<PathBuf> {
    let base =
        BaseDirs::new().ok_or_else(|| eyre::eyre!("Could not determine user home directory"))?;
    Ok(base.config_dir().join("systemd").join("user"))
}

#[cfg(target_os = "linux")]
fn install_os_scheduler(exe_path: &std::path::Path, interval_days: u64) -> Result<()> {
    let unit_dir = systemd_user_dir()?;
    std::fs::create_dir_all(&unit_dir).wrap_err_with(|| {
        format!(
            "Failed to create systemd user directory {}",
            unit_dir.display()
        )
    })?;

    let service_content = format!(
        "[Unit]\n\
         Description=LeetCode Runner CLI background session refresh\n\n\
         [Service]\n\
         Type=oneshot\n\
         ExecStart=\"{}\" auth --refresh\n",
        exe_path.display()
    );

    let timer_content = format!(
        "[Unit]\n\
         Description=Periodic LeetCode Runner CLI session refresh\n\n\
         [Timer]\n\
         OnBootSec=15min\n\
         OnUnitActiveSec={}d\n\
         Persistent=true\n\n\
         [Install]\n\
         WantedBy=timers.target\n",
        interval_days
    );

    std::fs::write(unit_dir.join(SYSTEMD_SERVICE_NAME), service_content)?;
    std::fs::write(unit_dir.join(SYSTEMD_TIMER_NAME), timer_content)?;

    let reload = Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .output()
        .wrap_err("Failed to execute `systemctl --user daemon-reload`")?;
    if !reload.status.success() {
        bail!(
            "`systemctl --user daemon-reload` failed: {}",
            String::from_utf8_lossy(&reload.stderr).trim()
        );
    }

    let enable = Command::new("systemctl")
        .args(["--user", "enable", "--now", SYSTEMD_TIMER_NAME])
        .output()
        .wrap_err("Failed to execute `systemctl --user enable --now`")?;
    if !enable.status.success() {
        bail!(
            "`systemctl --user enable --now {}` failed: {}",
            SYSTEMD_TIMER_NAME,
            String::from_utf8_lossy(&enable.stderr).trim()
        );
    }

    Ok(())
}

#[cfg(target_os = "linux")]
fn uninstall_os_scheduler() -> Result<()> {
    let unit_dir = systemd_user_dir()?;
    let service_path = unit_dir.join(SYSTEMD_SERVICE_NAME);
    let timer_path = unit_dir.join(SYSTEMD_TIMER_NAME);

    if timer_path.exists() || service_path.exists() {
        let _ = Command::new("systemctl")
            .args(["--user", "disable", "--now", SYSTEMD_TIMER_NAME])
            .output();
        if timer_path.exists() {
            std::fs::remove_file(&timer_path)?;
        }
        if service_path.exists() {
            std::fs::remove_file(&service_path)?;
        }
        let _ = Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .output();
    }

    Ok(())
}

#[cfg(target_os = "macos")]
fn macos_plist_path() -> Result<PathBuf> {
    let base =
        BaseDirs::new().ok_or_else(|| eyre::eyre!("Could not determine user home directory"))?;
    Ok(base
        .home_dir()
        .join("Library")
        .join("LaunchAgents")
        .join(format!("{}.plist", LAUNCHD_LABEL)))
}

#[cfg(target_os = "macos")]
fn install_os_scheduler(exe_path: &std::path::Path, interval_days: u64) -> Result<()> {
    let plist_path = macos_plist_path()?;
    if let Some(parent) = plist_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let interval_secs = interval_days.saturating_mul(86_400);
    let plist_content = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
           <key>Label</key>\n\
           <string>{label}</string>\n\
           <key>ProgramArguments</key>\n\
           <array>\n\
             <string>{exe}</string>\n\
             <string>auth</string>\n\
             <string>--refresh</string>\n\
           </array>\n\
           <key>StartInterval</key>\n\
           <integer>{interval}</integer>\n\
           <key>RunAtLoad</key>\n\
           <false/>\n\
         </dict>\n\
         </plist>\n",
        label = LAUNCHD_LABEL,
        exe = exe_path.display(),
        interval = interval_secs,
    );

    let _ = Command::new("launchctl")
        .args(["unload", &plist_path.to_string_lossy()])
        .output();

    std::fs::write(&plist_path, plist_content)?;

    let out = Command::new("launchctl")
        .args(["load", "-w", &plist_path.to_string_lossy()])
        .output()
        .wrap_err("Failed to execute `launchctl load`")?;
    if !out.status.success() {
        bail!(
            "`launchctl load` failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }

    Ok(())
}

#[cfg(target_os = "macos")]
fn uninstall_os_scheduler() -> Result<()> {
    let plist_path = macos_plist_path()?;
    if plist_path.exists() {
        let _ = Command::new("launchctl")
            .args(["unload", &plist_path.to_string_lossy()])
            .output();
        std::fs::remove_file(&plist_path)?;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn install_os_scheduler(exe_path: &std::path::Path, interval_days: u64) -> Result<()> {
    let task_run = format!("\"{}\" auth --refresh", exe_path.display());
    let days_str = interval_days.to_string();
    let out = Command::new("schtasks")
        .args([
            "/Create",
            "/TN",
            WINDOWS_TASK_NAME,
            "/TR",
            &task_run,
            "/SC",
            "DAILY",
            "/MO",
            &days_str,
            "/F",
        ])
        .output()
        .wrap_err("Failed to execute `schtasks /Create`")?;

    if !out.status.success() {
        bail!(
            "`schtasks /Create` failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn uninstall_os_scheduler() -> Result<()> {
    let _ = Command::new("schtasks")
        .args(["/Delete", "/TN", WINDOWS_TASK_NAME, "/F"])
        .output();
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn install_os_scheduler(_exe_path: &std::path::Path, _interval_days: u64) -> Result<()> {
    bail!("OS-native periodic refresh scheduling is only supported on Linux, macOS, and Windows.")
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn uninstall_os_scheduler() -> Result<()> {
    Ok(())
}
