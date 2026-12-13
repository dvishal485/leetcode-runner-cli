pub mod cdp;
pub mod refresh;
pub mod scheduler;
pub mod storage;

use std::io::IsTerminal;

use color_eyre::eyre::{Result, bail};

use cdp::{interactive_login_and_save, verify_session_with_graphql};
use refresh::{RefreshOutcome, refresh_session_silent};
use storage::{AuthConfig, CredentialStore, SessionSecrets, now_unix_secs};

/// Ensures a stored session exists, prompting interactive login if missing and a terminal is attached.
pub fn ensure_session_loaded(store: &CredentialStore) -> Result<(SessionSecrets, AuthConfig)> {
    let config = store.load_config()?;
    if let Some(secrets) = store.load_secrets()? {
        return Ok((secrets, config));
    }

    if !std::io::stdout().is_terminal() {
        bail!("Not authenticated. Run `leetcode-runner-cli auth` in an interactive terminal.");
    }

    println!("Not signed in. Opening browser to sign in...");
    interactive_login_and_save(store, false)
}

/// Attempts silent renewal first, and if still unauthenticated in an interactive terminal,
/// prompts the user and runs interactive Chromium CDP login.
pub fn recover_expired_session(store: &CredentialStore) -> Result<(SessionSecrets, AuthConfig)> {
    if let Ok(outcome) = refresh_session_silent(store) {
        if matches!(
            outcome,
            RefreshOutcome::RefreshedViaHttp | RefreshOutcome::RefreshedViaHeadlessCdp
        ) {
            if let Some(secrets) = store.load_secrets()? {
                let config = store.load_config()?;
                return Ok((secrets, config));
            }
        }
    }

    if !std::io::stdout().is_terminal() {
        bail!(
            "LeetCode session expired. Run `leetcode-runner-cli auth` in an interactive terminal."
        );
    }

    println!("Session expired. Opening browser to sign in...");
    interactive_login_and_save(store, true)
}

/// Verifies stored secrets and returns refreshed secrets/config, or triggers interactive login if invalid.
pub fn verify_or_login(store: &CredentialStore) -> Result<(SessionSecrets, AuthConfig)> {
    let mut config = store.load_config()?;
    if let Some(mut secrets) = store.load_secrets()? {
        if let Ok((status, harvested)) = verify_session_with_graphql(&mut secrets, &mut config) {
            if harvested {
                store.save_secrets(&secrets)?;
            }
            if status.is_signed_in {
                config.last_verified_at = Some(now_unix_secs());
                if let Some(uname) = status.username {
                    config.username = Some(uname);
                }
                store.save_config(&config)?;
                return Ok((secrets, config));
            }
        }

        // Stored session is invalid/expired; try silent headless refresh first
        if let Ok(RefreshOutcome::RefreshedViaHeadlessCdp) = refresh_session_silent(store) {
            if let Some(fresh_secrets) = store.load_secrets()? {
                let fresh_config = store.load_config()?;
                return Ok((fresh_secrets, fresh_config));
            }
        }
    }

    if !std::io::stdout().is_terminal() {
        bail!(
            "Session missing or expired. Run `leetcode-runner-cli auth` in an interactive terminal."
        );
    }

    let had_existing = store.load_secrets()?.is_some();
    println!("Opening browser to sign in to LeetCode...");
    interactive_login_and_save(store, had_existing)
}
