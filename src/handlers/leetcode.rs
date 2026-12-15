use std::cell::RefCell;
use std::time::Duration;

use color_eyre::eyre::{self, Context, Result};
use reqwest::header::{COOKIE, HeaderMap, HeaderValue, ORIGIN, REFERER, USER_AGENT};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::auth::cdp::{valid_user_agent_header, verify_session_with_graphql};
use crate::auth::storage::{
    AuthConfig, CredentialStore, SessionSecrets, harvest_set_cookie_headers,
};
use crate::auth::{ensure_session_loaded, recover_expired_session};
use crate::file_parser::codefile::CodeFile;

use super::helpers::*;
use super::user::*;
use super::utils::*;

mod api;

pub struct Authorized;
pub struct Unauthorized;

#[derive(Clone, Copy)]
pub(crate) enum RateLimitedOperation {
    RunningTestcases,
    SubmittingSolution,
}

impl RateLimitedOperation {
    fn description(self) -> &'static str {
        match self {
            Self::RunningTestcases => "running testcases",
            Self::SubmittingSolution => "submitting solution",
        }
    }
}

pub struct LeetCode<State = Unauthorized> {
    state: std::marker::PhantomData<State>,
    client: reqwest::blocking::Client,
    store: Option<CredentialStore>,
    secrets: RefCell<Option<SessionSecrets>>,
    config: RefCell<AuthConfig>,
}

impl LeetCode {
    pub fn new() -> LeetCode<Unauthorized> {
        LeetCode {
            state: std::marker::PhantomData::<Unauthorized>,
            client: Default::default(),
            store: None,
            secrets: RefCell::new(None),
            config: RefCell::new(AuthConfig::default()),
        }
    }
}

impl LeetCode<Unauthorized> {
    /// Loads credentials from the OS keyring (prompting interactive login if missing)
    /// and returns an authorized `LeetCode` client.
    pub fn authenticate_from_store(&self, store: CredentialStore) -> Result<LeetCode<Authorized>> {
        let (secrets, config) = ensure_session_loaded(&store)?;
        self.authenticate_with_session(store, secrets, config)
    }

    /// Builds an authorized `LeetCode` client from an already-loaded session.
    pub fn authenticate_with_session(
        &self,
        store: CredentialStore,
        secrets: SessionSecrets,
        config: AuthConfig,
    ) -> Result<LeetCode<Authorized>> {
        let mut headers = HeaderMap::with_capacity(3);
        if let Some(ua) = valid_user_agent_header(config.user_agent.as_deref()) {
            headers.insert(USER_AGENT, ua);
        }
        headers.insert(ORIGIN, HeaderValue::from_static("https://leetcode.com"));
        headers.insert(REFERER, HeaderValue::from_static("https://leetcode.com/"));

        let client = reqwest::blocking::Client::builder()
            .default_headers(headers)
            .build()?;

        Ok(LeetCode {
            state: std::marker::PhantomData::<Authorized>,
            client,
            store: Some(store),
            secrets: RefCell::new(Some(secrets)),
            config: RefCell::new(config),
        })
    }
}

impl LeetCode<Authorized> {
    pub fn http_client(&self) -> &reqwest::blocking::Client {
        &self.client
    }

    pub fn auth_config(&self) -> AuthConfig {
        self.config.borrow().clone()
    }

    fn store(&self) -> &CredentialStore {
        self.store
            .as_ref()
            .expect("Authorized LeetCode client always has CredentialStore")
    }

    fn harvest_response(&self, headers: &HeaderMap) {
        let changed = {
            let mut secrets_ref = self.secrets.borrow_mut();
            let mut config_ref = self.config.borrow_mut();
            if let Some(ref mut secrets) = *secrets_ref {
                harvest_set_cookie_headers(headers, secrets, &mut config_ref)
            } else {
                false
            }
        };

        if changed {
            if let Some(ref secrets) = *self.secrets.borrow() {
                let _ = self.store().save_secrets(secrets);
            }
            let _ = self.store().save_config(&self.config.borrow());
        }
    }

    pub(crate) fn try_recover_session(&self) -> Result<()> {
        let (new_secrets, new_config) = recover_expired_session(self.store())?;
        *self.secrets.borrow_mut() = Some(new_secrets);
        *self.config.borrow_mut() = new_config;
        Ok(())
    }

    fn is_currently_signed_in(&self) -> bool {
        let mut secrets_opt = self.secrets.borrow().clone();
        let mut cfg = self.config.borrow().clone();
        if let Some(ref mut secrets) = secrets_opt
            && let Ok((status, harvested)) = verify_session_with_graphql(secrets, &mut cfg)
        {
            if harvested {
                let _ = self.store().save_secrets(secrets);
                let _ = self.store().save_config(&cfg);
                *self.secrets.borrow_mut() = Some(secrets.clone());
                *self.config.borrow_mut() = cfg;
            }
            return status.is_signed_in;
        }
        true
    }

    fn send_once<F>(&self, build: &F) -> Result<reqwest::blocking::Response>
    where
        F: Fn(&reqwest::blocking::Client) -> reqwest::blocking::RequestBuilder,
    {
        let (cookie_header, csrf, user_agent) = {
            let secrets_guard = self.secrets.borrow();
            let secrets = secrets_guard
                .as_ref()
                .ok_or_else(|| eyre::eyre!("No active LeetCode session"))?;
            let ua = valid_user_agent_header(self.config.borrow().user_agent.as_deref());
            (
                CredentialStore::to_cookie_header(secrets),
                secrets.csrftoken.clone(),
                ua,
            )
        };

        let mut req = build(&self.client)
            .header(COOKIE, cookie_header)
            .header("x-csrftoken", csrf);
        if let Some(ua) = user_agent {
            req = req.header(USER_AGENT, ua);
        }
        let resp = req.send()?;

        self.harvest_response(resp.headers());
        Ok(resp)
    }

    pub(crate) fn send_request<F>(&self, build: F) -> Result<reqwest::blocking::Response>
    where
        F: Fn(&reqwest::blocking::Client) -> reqwest::blocking::RequestBuilder,
    {
        let resp = self.send_once(&build)?;
        let code = resp.status().as_u16();
        if code == 401 || code == 403 {
            self.try_recover_session()?;
            return self.send_once(&build);
        }
        Ok(resp)
    }

    pub(crate) fn send_post_json_parsed<B, T, F>(
        &self,
        url: &str,
        body: &B,
        parse_err_context: F,
    ) -> Result<T>
    where
        B: serde::Serialize + ?Sized,
        T: DeserializeOwned,
        F: Fn() -> &'static str,
    {
        self.send_post_json_parsed_with_rate_limit_retry(url, body, parse_err_context, None)
    }

    pub(crate) fn send_post_json_parsed_with_rate_limit_retry<B, T, F>(
        &self,
        url: &str,
        body: &B,
        parse_err_context: F,
        operation: Option<RateLimitedOperation>,
    ) -> Result<T>
    where
        B: serde::Serialize + ?Sized,
        T: DeserializeOwned,
        F: Fn() -> &'static str,
    {
        let mut send_post = || self.send_request(|c| c.post(url).json(body));
        let resp = send_post_with_rate_limit_retry(operation, &mut send_post)?;
        let text = resp.text()?;
        match serde_json::from_str::<T>(&text) {
            Ok(parsed) => Ok(parsed),
            Err(first_err) => {
                if !self.is_currently_signed_in() {
                    self.try_recover_session()?;
                    let retry_resp = send_post_with_rate_limit_retry(operation, &mut send_post)?;
                    return retry_resp.json::<T>().wrap_err(parse_err_context());
                }
                Err(first_err).wrap_err(parse_err_context())
            }
        }
    }
}

const MAX_RATE_LIMIT_ATTEMPTS: usize = 3;
const RATE_LIMIT_RETRY_DELAY: Duration = Duration::from_secs(2);
const RATE_LIMIT_EXPLANATION: &str = "You are submitting too frequently. This is a LeetCode limitation; shorter wait times are part of LeetCode Premium.";

fn send_post_with_rate_limit_retry<F>(
    operation: Option<RateLimitedOperation>,
    send: &mut F,
) -> Result<reqwest::blocking::Response>
where
    F: FnMut() -> Result<reqwest::blocking::Response>,
{
    match operation {
        Some(operation) => retry_rate_limited(
            operation,
            || {
                let response = send()?;
                Ok((response.status().as_u16(), response))
            },
            std::thread::sleep,
        ),
        None => send(),
    }
}

fn retry_rate_limited<T, F, S>(
    operation: RateLimitedOperation,
    mut send: F,
    mut sleep: S,
) -> Result<T>
where
    F: FnMut() -> Result<(u16, T)>,
    S: FnMut(Duration),
{
    for attempt in 1..=MAX_RATE_LIMIT_ATTEMPTS {
        let (status, response) = send()?;
        if status != reqwest::StatusCode::TOO_MANY_REQUESTS.as_u16() {
            return Ok(response);
        }

        eprintln!("Warning: {RATE_LIMIT_EXPLANATION}");
        if attempt == MAX_RATE_LIMIT_ATTEMPTS {
            color_eyre::eyre::bail!(
                "{RATE_LIMIT_EXPLANATION} Stopped {} after {MAX_RATE_LIMIT_ATTEMPTS} attempts because LeetCode continued returning HTTP 429.",
                operation.description()
            );
        }

        eprintln!(
            "Retrying {} in {} seconds (attempt {}/{}).",
            operation.description(),
            RATE_LIMIT_RETRY_DELAY.as_secs(),
            attempt + 1,
            MAX_RATE_LIMIT_ATTEMPTS
        );
        sleep(RATE_LIMIT_RETRY_DELAY);
    }

    unreachable!("rate-limit retry loop always returns or errors")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limit_retry_succeeds_after_waiting_between_attempts() {
        let mut statuses = [429, 429, 200].into_iter();
        let mut delays = Vec::new();

        let result = retry_rate_limited(
            RateLimitedOperation::RunningTestcases,
            || Ok((statuses.next().unwrap(), "accepted")),
            |delay| delays.push(delay),
        )
        .unwrap();

        assert_eq!(result, "accepted");
        assert_eq!(delays, [Duration::from_secs(2), Duration::from_secs(2)]);
    }

    #[test]
    fn rate_limit_retry_stops_after_three_attempts() {
        let mut attempts = 0;
        let mut delays = Vec::new();

        let error = retry_rate_limited(
            RateLimitedOperation::SubmittingSolution,
            || {
                attempts += 1;
                Ok((429, ()))
            },
            |delay| delays.push(delay),
        )
        .unwrap_err()
        .to_string();

        assert_eq!(attempts, 3);
        assert_eq!(delays, [Duration::from_secs(2), Duration::from_secs(2)]);
        assert!(error.contains("You are submitting too frequently."));
        assert!(error.contains("LeetCode limitation"));
        assert!(error.contains("LeetCode Premium"));
        assert!(error.contains("after 3 attempts"));
    }
}
