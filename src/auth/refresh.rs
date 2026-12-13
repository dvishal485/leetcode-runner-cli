use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use color_eyre::eyre::{Context, Result};

use super::cdp::{capture_session_via_cdp, find_chromium_binary, verify_session_with_graphql};
use super::storage::{AuthConfig, CredentialStore, now_unix_secs};

const LOCK_STALE_AGE: Duration = Duration::from_secs(120);
const VERIFY_STALE_SECS: i64 = 24 * 3600;
const EXPIRY_SOON_SECS: i64 = 3 * 24 * 3600;
const HEADLESS_CDP_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshOutcome {
    SkippedLockHeld,
    NoSession,
    RefreshedViaHttp,
    RefreshedViaHeadlessCdp,
    SessionExpired,
}

pub struct RefreshLock {
    path: PathBuf,
}

impl RefreshLock {
    pub fn acquire(path: &Path) -> Result<Option<Self>> {
        Self::acquire_with_stale_age(path, LOCK_STALE_AGE)
    }

    pub fn acquire_with_stale_age(path: &Path, stale_after: Duration) -> Result<Option<Self>> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).wrap_err_with(|| {
                format!("Failed to create lock directory {}", parent.display())
            })?;
        }

        for attempt in 0..2 {
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(mut file) => {
                    let _ = writeln!(file, "pid={} ts={}", std::process::id(), now_unix_secs());
                    return Ok(Some(Self {
                        path: path.to_path_buf(),
                    }));
                }
                Err(err) if err.kind() == ErrorKind::AlreadyExists => {
                    if attempt == 0 && is_lock_stale(path, stale_after) {
                        let _ = std::fs::remove_file(path);
                        continue;
                    }
                    return Ok(None);
                }
                Err(err) => {
                    return Err(err).wrap_err_with(|| {
                        format!("Failed to create refresh lock at {}", path.display())
                    });
                }
            }
        }

        Ok(None)
    }
}

impl Drop for RefreshLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn is_lock_stale(path: &Path, stale_after: Duration) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    match SystemTime::now().duration_since(modified) {
        Ok(age) => age > stale_after,
        Err(_) => false,
    }
}

pub fn refresh_session_silent(store: &CredentialStore) -> Result<RefreshOutcome> {
    let Some(_lock) = RefreshLock::acquire(&store.refresh_lock_path())? else {
        return Ok(RefreshOutcome::SkippedLockHeld);
    };

    let mut config = store.load_config()?;
    let secrets_opt = store.load_secrets()?;
    let profile_dir = store.browser_profile_dir();

    if secrets_opt.is_none() && !profile_dir.exists() {
        return Ok(RefreshOutcome::NoSession);
    }

    let now = now_unix_secs();

    // Step 1: Fast HTTP ping if we have stored secrets
    if let Some(mut secrets) = secrets_opt
        && let Ok((status, harvested)) = verify_session_with_graphql(&mut secrets, &mut config)
    {
        if harvested {
            store.save_secrets(&secrets)?;
        }
        if status.is_signed_in {
            store.save_config(&config)?;
            let expires_far_enough = config
                .expires_at
                .map(|exp| exp - now > EXPIRY_SOON_SECS)
                .unwrap_or(false);
            if expires_far_enough {
                return Ok(RefreshOutcome::RefreshedViaHttp);
            }
        }
    }

    // Step 2: Headless CDP fallback against persistent browser-profile/
    if !profile_dir.exists() {
        return Ok(RefreshOutcome::SessionExpired);
    }

    let browser_path = find_chromium_binary(config.browser_path.as_deref())?;
    let cdp_result = capture_session_via_cdp(
        &profile_dir,
        &browser_path,
        true,
        false,
        config.user_agent.as_deref(),
        HEADLESS_CDP_TIMEOUT,
    );

    let (mut new_secrets, new_expires) = match cdp_result {
        Ok(session) => (session.secrets, session.expires_at),
        Err(_) => return Ok(RefreshOutcome::SessionExpired),
    };

    let (status, _) = verify_session_with_graphql(&mut new_secrets, &mut config)?;
    if !status.is_signed_in {
        return Ok(RefreshOutcome::SessionExpired);
    }

    if let Some(exp) = new_expires {
        config.expires_at = Some(exp);
    }
    config.last_verified_at = Some(now_unix_secs());
    if let Some(uname) = status.username {
        config.username = Some(uname);
    }

    store.save_secrets(&new_secrets)?;
    store.save_config(&config)?;

    Ok(RefreshOutcome::RefreshedViaHeadlessCdp)
}

pub fn should_spawn_background_refresh(config: &AuthConfig, now: i64) -> bool {
    let verify_stale = match config.last_verified_at {
        Some(ts) => now - ts > VERIFY_STALE_SECS,
        None => true,
    };
    let expires_soon = match config.expires_at {
        Some(exp) => exp - now <= EXPIRY_SOON_SECS,
        None => true,
    };
    verify_stale || expires_soon
}

pub fn maybe_spawn_background_refresh(config: &AuthConfig) {
    if !should_spawn_background_refresh(config, now_unix_secs()) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let _ = Command::new(exe)
        .args(["auth", "--refresh"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[allow(dead_code)]
fn _touch_file(file: &mut File) {
    let _ = file.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_lock_path(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lc_runner_lock_test_{}_{}_{}",
            label,
            std::process::id(),
            now_unix_secs()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("refresh.lock")
    }

    #[test]
    fn lock_prevents_concurrent_acquisition_and_releases_on_drop() {
        let lock_path = temp_lock_path("concurrent");
        let lock1 = RefreshLock::acquire(&lock_path).unwrap();
        assert!(lock1.is_some());

        // Second acquisition while held should return None
        let lock2 = RefreshLock::acquire(&lock_path).unwrap();
        assert!(lock2.is_none());

        drop(lock1);
        assert!(!lock_path.exists());

        // After drop, acquisition succeeds again
        let lock3 = RefreshLock::acquire(&lock_path).unwrap();
        assert!(lock3.is_some());
        drop(lock3);

        let _ = std::fs::remove_dir_all(lock_path.parent().unwrap());
    }

    #[test]
    fn stale_lock_is_reclaimed() {
        let lock_path = temp_lock_path("stale");
        {
            let file = File::create(&lock_path).unwrap();
            let old_time = SystemTime::now() - Duration::from_secs(180);
            file.set_modified(old_time).unwrap();
        }

        // Should detect stale (> 120s), remove, and acquire
        let lock = RefreshLock::acquire(&lock_path).unwrap();
        assert!(lock.is_some());
        drop(lock);

        let _ = std::fs::remove_dir_all(lock_path.parent().unwrap());
    }

    #[test]
    fn background_refresh_trigger_thresholds() {
        let now = 1_700_000_000;
        let fresh = AuthConfig {
            username: Some("u".into()),
            expires_at: Some(now + 10 * 86_400),
            last_verified_at: Some(now - 3600),
            ..Default::default()
        };
        assert!(!should_spawn_background_refresh(&fresh, now));

        let stale_verify = AuthConfig {
            last_verified_at: Some(now - 25 * 3600),
            ..fresh.clone()
        };
        assert!(should_spawn_background_refresh(&stale_verify, now));

        let expiring_soon = AuthConfig {
            expires_at: Some(now + 2 * 86_400),
            ..fresh
        };
        assert!(should_spawn_background_refresh(&expiring_soon, now));
    }
}
