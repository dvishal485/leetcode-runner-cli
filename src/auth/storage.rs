use std::fmt;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use color_eyre::eyre::{self, Context, Result};
use cookie::Cookie;
use directories::ProjectDirs;
use reqwest::header::{HeaderMap, SET_COOKIE};
use serde::{Deserialize, Serialize};

const KEYRING_SERVICE: &str = "leetcode-runner-cli";
const KEYRING_ACCOUNT: &str = "session";
const CONFIG_FILE_NAME: &str = "config.json";
const BROWSER_PROFILE_DIR: &str = "browser-profile";
const REFRESH_LOCK_FILE: &str = "refresh.lock";
pub const DEFAULT_REFRESH_INTERVAL_DAYS: u64 = 3;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionSecrets {
    pub leetcode_session: String,
    pub csrftoken: String,
}

impl fmt::Debug for SessionSecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionSecrets")
            .field("leetcode_session", &"[REDACTED]")
            .field("csrftoken", &"[REDACTED]")
            .finish()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuthConfig {
    pub username: Option<String>,
    pub expires_at: Option<i64>,
    pub last_verified_at: Option<i64>,
    pub browser_path: Option<PathBuf>,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub auto_refresh_enabled: bool,
    #[serde(default = "default_refresh_interval_days")]
    pub refresh_interval_days: u64,
}

fn default_refresh_interval_days() -> u64 {
    DEFAULT_REFRESH_INTERVAL_DAYS
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            username: None,
            expires_at: None,
            last_verified_at: None,
            browser_path: None,
            user_agent: None,
            auto_refresh_enabled: false,
            refresh_interval_days: DEFAULT_REFRESH_INTERVAL_DAYS,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CredentialStore {
    config_dir: PathBuf,
    data_local_dir: PathBuf,
}

impl CredentialStore {
    pub fn new() -> Result<Self> {
        let proj_dirs = ProjectDirs::from("com", "dvishal485", "leetcode-runner-cli")
            .ok_or_else(|| eyre::eyre!("Could not determine OS config/data directories"))?;

        Ok(Self {
            config_dir: proj_dirs.config_dir().to_path_buf(),
            data_local_dir: proj_dirs.data_local_dir().to_path_buf(),
        })
    }

    #[cfg(test)]
    pub fn with_dirs(config_dir: PathBuf, data_local_dir: PathBuf) -> Self {
        Self {
            config_dir,
            data_local_dir,
        }
    }

    pub fn config_path(&self) -> PathBuf {
        self.config_dir.join(CONFIG_FILE_NAME)
    }

    pub fn browser_profile_dir(&self) -> PathBuf {
        self.data_local_dir.join(BROWSER_PROFILE_DIR)
    }

    pub fn refresh_lock_path(&self) -> PathBuf {
        self.data_local_dir.join(REFRESH_LOCK_FILE)
    }

    fn keyring_entry() -> Result<keyring::Entry> {
        keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
            .map_err(map_keyring_error)
            .wrap_err("Failed to initialize OS keyring entry")
    }

    pub fn load_secrets(&self) -> Result<Option<SessionSecrets>> {
        let entry = Self::keyring_entry()?;
        match entry.get_password() {
            Ok(raw) => {
                if raw.trim().is_empty() {
                    return Ok(None);
                }
                let secrets: SessionSecrets = serde_json::from_str(&raw)
                    .wrap_err("Stored session in OS keyring is corrupted; run `leetcode-runner-cli auth --login`")?;
                if secrets.leetcode_session.is_empty() || secrets.csrftoken.is_empty() {
                    return Ok(None);
                }
                Ok(Some(secrets))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => {
                Err(map_keyring_error(err)).wrap_err("Failed to read session from OS keyring")
            }
        }
    }

    pub fn save_secrets(&self, secrets: &SessionSecrets) -> Result<()> {
        let entry = Self::keyring_entry()?;
        let serialized =
            serde_json::to_string(secrets).wrap_err("Failed to serialize session secrets")?;
        entry
            .set_password(&serialized)
            .map_err(map_keyring_error)
            .wrap_err("Failed to store session in OS keyring")
    }

    pub fn clear_secrets(&self) -> Result<()> {
        let entry = Self::keyring_entry()?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => {
                Err(map_keyring_error(err)).wrap_err("Failed to clear session from OS keyring")
            }
        }
    }

    pub fn load_config(&self) -> Result<AuthConfig> {
        let path = self.config_path();
        match std::fs::read_to_string(&path) {
            Ok(contents) => match serde_json::from_str::<AuthConfig>(&contents) {
                Ok(cfg) => Ok(cfg),
                Err(err) => {
                    eprintln!(
                        "Warning: malformed config file at {} ({}); falling back to defaults.",
                        path.display(),
                        err
                    );
                    Ok(AuthConfig::default())
                }
            },
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(AuthConfig::default()),
            Err(err) => Err(err).wrap_err_with(|| format!("Failed to read {}", path.display())),
        }
    }

    pub fn save_config(&self, config: &AuthConfig) -> Result<()> {
        std::fs::create_dir_all(&self.config_dir).wrap_err_with(|| {
            format!(
                "Failed to create config directory {}",
                self.config_dir.display()
            )
        })?;

        let target = self.config_path();
        let tmp_name = format!(".{}.{}.tmp", CONFIG_FILE_NAME, std::process::id());
        let tmp_path = self.config_dir.join(tmp_name);
        let serialized =
            serde_json::to_string_pretty(config).wrap_err("Failed to serialize auth config")?;

        {
            use std::io::Write;
            let mut file = std::fs::File::create(&tmp_path).wrap_err_with(|| {
                format!(
                    "Failed to create temporary config file {}",
                    tmp_path.display()
                )
            })?;
            file.write_all(serialized.as_bytes())?;
            file.write_all(b"\n")?;
            file.sync_all()?;
        }

        std::fs::rename(&tmp_path, &target).wrap_err_with(|| {
            let _ = std::fs::remove_file(&tmp_path);
            format!("Failed to write config file {}", target.display())
        })?;

        Ok(())
    }

    pub fn to_cookie_header(secrets: &SessionSecrets) -> String {
        format!(
            "csrftoken={}; LEETCODE_SESSION={};",
            secrets.csrftoken, secrets.leetcode_session
        )
    }
}

fn map_keyring_error(err: keyring::Error) -> eyre::Report {
    #[cfg(target_os = "linux")]
    {
        match &err {
            keyring::Error::PlatformFailure(_) | keyring::Error::NoStorageAccess(_) => {
                return eyre::eyre!(
                    "{err}. On Linux, ensure a Secret Service daemon (such as gnome-keyring or kwallet) is installed, running, and unlocked."
                );
            }
            _ => {}
        }
    }
    eyre::eyre!("{err}")
}

/// Parses incoming `Set-Cookie` headers from LeetCode HTTP responses and updates
/// `current` and `config` when non-empty `LEETCODE_SESSION` or `csrftoken` values change.
///
/// Returns `true` if either token changed and callers should persist the updates.
pub fn harvest_set_cookie_headers(
    headers: &HeaderMap,
    current: &mut SessionSecrets,
    config: &mut AuthConfig,
) -> bool {
    let mut changed = false;
    let now = now_unix_secs();

    for value in headers.get_all(SET_COOKIE) {
        let Ok(raw) = value.to_str() else {
            continue;
        };
        let Ok(parsed) = Cookie::parse(raw) else {
            continue;
        };

        let val = parsed.value_trimmed();
        if val.is_empty() {
            continue;
        }

        match parsed.name() {
            "LEETCODE_SESSION" => {
                if current.leetcode_session != val {
                    current.leetcode_session = val.to_string();
                    changed = true;
                }
                if let Some(exp) = extract_cookie_expiry(&parsed, now)
                    && config.expires_at != Some(exp)
                {
                    config.expires_at = Some(exp);
                }
                config.last_verified_at = Some(now);
            }
            "csrftoken" => {
                if current.csrftoken != val {
                    current.csrftoken = val.to_string();
                    changed = true;
                }
                config.last_verified_at = Some(now);
            }
            _ => {}
        }
    }

    changed
}

fn extract_cookie_expiry(parsed: &Cookie<'_>, now: i64) -> Option<i64> {
    if let Some(max_age) = parsed.max_age() {
        let secs = max_age.whole_seconds();
        if secs > 0 {
            return Some(now + secs);
        }
        return None;
    }
    parsed.expires_datetime().map(|dt| dt.unix_timestamp())
}

pub fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub fn format_unix_utc(ts: i64) -> String {
    if ts < 0 {
        return format!("{}s", ts);
    }
    let days = ts.div_euclid(86_400);
    let rem = ts.rem_euclid(86_400);
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    // Howard Hinnant's civil_from_days algorithm (days since 1970-01-01)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };

    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
        year, m, d, hour, minute, second
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lc_runner_test_{}_{}_{}",
            label,
            std::process::id(),
            now_unix_secs()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn config_round_trip_and_missing_fallback() {
        let root = temp_dir("cfg_roundtrip");
        let store = CredentialStore::with_dirs(root.join("cfg"), root.join("data"));

        // Missing file -> defaults
        let loaded = store.load_config().unwrap();
        assert_eq!(loaded, AuthConfig::default());

        let cfg = AuthConfig {
            username: Some("dvishal485".to_string()),
            expires_at: Some(1_767_000_000),
            last_verified_at: Some(1_765_600_000),
            browser_path: Some(PathBuf::from("/usr/bin/chromium")),
            user_agent: Some(
                "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/135.0.0.0 Safari/537.36".to_string(),
            ),
            auto_refresh_enabled: true,
            refresh_interval_days: 5,
        };
        store.save_config(&cfg).unwrap();
        let reloaded = store.load_config().unwrap();
        assert_eq!(reloaded, cfg);

        // Legacy config without `user_agent` deserializes with `user_agent: None`
        let legacy_json = r#"{
            "username": "dvishal485",
            "expires_at": null,
            "last_verified_at": null,
            "browser_path": null,
            "auto_refresh_enabled": false,
            "refresh_interval_days": 3
        }"#;
        let legacy: AuthConfig = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(legacy.user_agent, None);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupt_config_falls_back_to_default() {
        let root = temp_dir("cfg_corrupt");
        let cfg_dir = root.join("cfg");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        std::fs::write(cfg_dir.join(CONFIG_FILE_NAME), "{ not valid json !!!").unwrap();

        let store = CredentialStore::with_dirs(cfg_dir, root.join("data"));
        let loaded = store.load_config().unwrap();
        assert_eq!(loaded, AuthConfig::default());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn to_cookie_header_and_debug_redaction() {
        let secrets = SessionSecrets {
            leetcode_session: "super_secret_session".to_string(),
            csrftoken: "super_secret_csrf".to_string(),
        };
        assert_eq!(
            CredentialStore::to_cookie_header(&secrets),
            "csrftoken=super_secret_csrf; LEETCODE_SESSION=super_secret_session;"
        );
        let debug_str = format!("{:?}", secrets);
        assert!(!debug_str.contains("super_secret_session"));
        assert!(!debug_str.contains("super_secret_csrf"));
        assert!(debug_str.contains("REDACTED"));
    }

    #[test]
    fn harvest_set_cookie_rotates_and_ignores_empty_and_unrelated() {
        let mut secrets = SessionSecrets {
            leetcode_session: "old_sess".to_string(),
            csrftoken: "old_csrf".to_string(),
        };
        let mut config = AuthConfig::default();

        let mut headers = HeaderMap::new();
        headers.append(
            SET_COOKIE,
            HeaderValue::from_static("csrftoken=new_csrf; Path=/; Secure"),
        );
        headers.append(
            SET_COOKIE,
            HeaderValue::from_static(
                "LEETCODE_SESSION=new_sess; Max-Age=1209600; HttpOnly; Path=/",
            ),
        );
        headers.append(
            SET_COOKIE,
            HeaderValue::from_static("cf_clearance=ignored_val; Path=/"),
        );

        assert!(harvest_set_cookie_headers(
            &headers,
            &mut secrets,
            &mut config
        ));
        assert_eq!(secrets.csrftoken, "new_csrf");
        assert_eq!(secrets.leetcode_session, "new_sess");
        assert!(config.expires_at.is_some());
        assert!(config.last_verified_at.is_some());

        // Same values again -> returns false
        assert!(!harvest_set_cookie_headers(
            &headers,
            &mut secrets,
            &mut config
        ));

        // Empty logout headers -> ignored
        let mut logout_headers = HeaderMap::new();
        logout_headers.append(
            SET_COOKIE,
            HeaderValue::from_static("LEETCODE_SESSION=\"\"; Path=/; Max-Age=0"),
        );
        logout_headers.append(SET_COOKIE, HeaderValue::from_static("csrftoken=; Path=/"));
        assert!(!harvest_set_cookie_headers(
            &logout_headers,
            &mut secrets,
            &mut config
        ));
        assert_eq!(secrets.leetcode_session, "new_sess");
        assert_eq!(secrets.csrftoken, "new_csrf");

        // Expires header parsing
        let mut expires_headers = HeaderMap::new();
        expires_headers.append(
            SET_COOKIE,
            HeaderValue::from_static(
                "LEETCODE_SESSION=sess_exp; Expires=Wed, 31 Dec 2025 23:59:59 GMT; HttpOnly",
            ),
        );
        assert!(harvest_set_cookie_headers(
            &expires_headers,
            &mut secrets,
            &mut config
        ));
        assert_eq!(secrets.leetcode_session, "sess_exp");
        assert_eq!(config.expires_at, Some(1_767_225_599));
    }

    #[test]
    fn format_unix_utc_works() {
        assert_eq!(format_unix_utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(format_unix_utc(1_767_225_599), "2025-12-31 23:59:59 UTC");
    }
}
