use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use color_eyre::eyre::{self, Context, Result, bail};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};

use super::storage::{
    AuthConfig, CredentialStore, SessionSecrets, harvest_set_cookie_headers, now_unix_secs,
};

const LEETCODE_LOGIN_URL: &str = "https://leetcode.com/accounts/login/";
const LEETCODE_PROBLEMSET_URL: &str = "https://leetcode.com/problemset/";
const LEETCODE_GRAPHQL_URL: &str = "https://leetcode.com/graphql";
const CDP_STARTUP_TIMEOUT: Duration = Duration::from_secs(10);
const CDP_POLL_INTERVAL: Duration = Duration::from_millis(750);
const VERIFY_RECHECK_INTERVAL: Duration = Duration::from_secs(3);

#[derive(Debug, Clone)]
pub struct CdpSession {
    pub secrets: SessionSecrets,
    pub expires_at: Option<i64>,
    pub user_agent: Option<String>,
}

pub(crate) fn valid_user_agent_header(
    user_agent: Option<&str>,
) -> Option<reqwest::header::HeaderValue> {
    let trimmed = user_agent?.trim();
    if trimmed.is_empty() {
        return None;
    }
    reqwest::header::HeaderValue::from_str(trimmed).ok()
}

fn parse_cdp_user_agent(version_result: &Value) -> Option<String> {
    let raw = version_result.get("userAgent")?.as_str()?.trim();
    valid_user_agent_header(Some(raw))?;
    Some(raw.to_string())
}

#[derive(Debug, Clone)]
pub struct UserStatus {
    pub is_signed_in: bool,
    pub username: Option<String>,
}

struct ChildGuard(Option<Child>);

impl ChildGuard {
    fn new(child: Child) -> Self {
        Self(Some(child))
    }

    fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        match self.0.as_mut() {
            Some(child) => child.try_wait(),
            None => Ok(None),
        }
    }

    fn terminate(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        self.terminate();
    }
}

pub fn find_chromium_binary(override_path: Option<&Path>) -> Result<PathBuf> {
    if let Some(path) = override_path {
        if path.is_file() {
            return Ok(path.to_path_buf());
        }
        if path.components().count() == 1
            && let Ok(resolved) = which::which(path)
        {
            return Ok(resolved);
        }
        bail!(
            "Configured Chromium browser was not found at '{}'. Update it with `leetcode-runner-cli auth --browser <PATH>`.",
            path.display()
        );
    }

    #[cfg(target_os = "macos")]
    {
        let candidates = [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
        ];
        for candidate in candidates {
            let path = PathBuf::from(candidate);
            if path.is_file() {
                return Ok(path);
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        let mut candidates = Vec::new();
        for env_key in ["ProgramFiles", "ProgramFiles(x86)"] {
            let base = std::env::var_os(env_key)
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    if env_key == "ProgramFiles" {
                        PathBuf::from(r"C:\Program Files")
                    } else {
                        PathBuf::from(r"C:\Program Files (x86)")
                    }
                });
            candidates.push(base.join(r"Google\Chrome\Application\chrome.exe"));
            candidates.push(base.join(r"Microsoft\Edge\Application\msedge.exe"));
            candidates.push(base.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"));
            candidates.push(base.join(r"Chromium\Application\chrome.exe"));
        }
        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            candidates.push(local_app_data.join(r"Google\Chrome\Application\chrome.exe"));
            candidates
                .push(local_app_data.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"));
            candidates.push(local_app_data.join(r"Chromium\Application\chrome.exe"));
        }
        for path in candidates {
            if path.is_file() {
                return Ok(path);
            }
        }
    }

    let binary_names = [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
        "brave-browser",
        "microsoft-edge",
    ];
    for name in binary_names {
        if let Ok(resolved) = which::which(name) {
            return Ok(resolved);
        }
    }

    bail!(
        "No supported Chromium-based browser found (Google Chrome, Chromium, Brave, or Microsoft Edge).\n\
         Install one of these browsers or configure a custom binary path via:\n  \
         leetcode-runner-cli auth --browser <PATH>"
    )
}

pub fn capture_session_via_cdp(
    profile_dir: &Path,
    browser_path: &Path,
    headless: bool,
    clear_existing: bool,
    stored_user_agent: Option<&str>,
    timeout: Duration,
) -> Result<CdpSession> {
    std::fs::create_dir_all(profile_dir).wrap_err_with(|| {
        format!(
            "Failed to create browser profile directory {}",
            profile_dir.display()
        )
    })?;

    let port = allocate_ephemeral_port()?;

    let mut cmd = Command::new(browser_path);
    cmd.arg(format!("--remote-debugging-port={}", port))
        .arg(format!("--user-data-dir={}", profile_dir.display()))
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    if headless {
        cmd.arg("--headless=new").arg(LEETCODE_PROBLEMSET_URL);
    } else {
        cmd.arg("--window-size=520,740")
            .arg(format!("--app={}", LEETCODE_LOGIN_URL));
    }

    let child = cmd.spawn().wrap_err_with(|| {
        format!(
            "Failed to launch Chromium browser at {}",
            browser_path.display()
        )
    })?;
    let mut guard = ChildGuard::new(child);

    let ws_url = wait_for_cdp_ws_url(port, &mut guard, CDP_STARTUP_TIMEOUT)?;

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .wrap_err("Failed to initialize async runtime for CDP")?;

    let result = rt.block_on(poll_cdp_cookies(
        &ws_url,
        headless,
        clear_existing,
        stored_user_agent,
        timeout,
        &mut guard,
    ));
    guard.terminate();
    result
}

fn allocate_ephemeral_port() -> Result<u16> {
    let listener =
        TcpListener::bind("127.0.0.1:0").wrap_err("Failed to bind ephemeral port for CDP")?;
    let port = listener.local_addr()?.port();
    drop(listener);
    Ok(port)
}

#[derive(Debug, Deserialize)]
struct CdpTarget {
    #[serde(rename = "type")]
    target_type: Option<String>,
    #[serde(rename = "webSocketDebuggerUrl")]
    web_socket_debugger_url: Option<String>,
}

fn wait_for_cdp_ws_url(port: u16, guard: &mut ChildGuard, timeout: Duration) -> Result<String> {
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(1))
        .build()?;
    let url = format!("http://127.0.0.1:{}/json/list", port);
    let deadline = Instant::now() + timeout;

    while Instant::now() < deadline {
        if let Some(status) = guard.try_wait()? {
            bail!(
                "Browser exited before CDP became ready (exit status: {})",
                status
            );
        }

        if let Ok(resp) = client.get(&url).send()
            && let Ok(targets) = resp.json::<Vec<CdpTarget>>()
            && let Some(ws) = targets.into_iter().find_map(|t| {
                if t.target_type.as_deref() == Some("page") {
                    t.web_socket_debugger_url.filter(|s| !s.is_empty())
                } else {
                    None
                }
            })
        {
            return Ok(ws);
        }

        std::thread::sleep(Duration::from_millis(200));
    }

    bail!(
        "Timed out waiting for Chrome DevTools Protocol endpoint on port {}",
        port
    )
}

async fn poll_cdp_cookies(
    ws_url: &str,
    headless: bool,
    clear_existing: bool,
    stored_user_agent: Option<&str>,
    timeout: Duration,
    guard: &mut ChildGuard,
) -> Result<CdpSession> {
    let (mut ws, _) = connect_async(ws_url)
        .await
        .wrap_err("Failed to connect to browser CDP WebSocket")?;
    let mut next_id: u64 = 1;

    let captured_user_agent = if headless {
        None
    } else {
        send_cdp_command(
            &mut ws,
            &mut next_id,
            "Browser.getVersion",
            json!({}),
            guard,
        )
        .await
        .ok()
        .and_then(|res| parse_cdp_user_agent(&res))
    };
    let active_user_agent = captured_user_agent.as_deref().or(stored_user_agent);

    if clear_existing {
        let _ = send_cdp_command(&mut ws, &mut next_id, "Network.enable", json!({}), guard).await?;
        let _ = send_cdp_command(
            &mut ws,
            &mut next_id,
            "Network.clearBrowserCookies",
            json!({}),
            guard,
        )
        .await?;
        let _ = send_cdp_command(
            &mut ws,
            &mut next_id,
            "Page.navigate",
            json!({ "url": LEETCODE_LOGIN_URL }),
            guard,
        )
        .await?;
    }

    let http_client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?;
    let mut last_checked: Option<SessionSecrets> = None;
    let mut last_check_at: Option<Instant> = None;
    let mut last_verify_err: Option<eyre::Report> = None;

    let deadline = Instant::now() + timeout;
    loop {
        if guard.try_wait()?.is_some() {
            bail!("Login cancelled: browser window closed");
        }

        let res = send_cdp_command(
            &mut ws,
            &mut next_id,
            "Network.getCookies",
            json!({ "urls": ["https://leetcode.com"] }),
            guard,
        )
        .await?;

        if let Some((secrets, expires)) = extract_leetcode_cookies(&res) {
            // OAuth flows (e.g. Google/GitHub) and stale profiles can set an unauthenticated
            // LEETCODE_SESSION before sign-in completes, so verify isSignedIn before closing.
            let cookies_changed = last_checked.as_ref() != Some(&secrets);
            let recheck_due = last_check_at
                .map(|t| t.elapsed() >= VERIFY_RECHECK_INTERVAL)
                .unwrap_or(true);

            if cookies_changed || recheck_due {
                last_checked = Some(secrets.clone());
                last_check_at = Some(Instant::now());

                match check_user_status_async(&http_client, &secrets, active_user_agent).await {
                    Ok(status) if status.is_signed_in => {
                        return Ok(CdpSession {
                            secrets,
                            expires_at: expires,
                            user_agent: captured_user_agent,
                        });
                    }
                    Ok(_) => {
                        last_verify_err = None;
                    }
                    Err(err) => {
                        last_verify_err = Some(err);
                    }
                }
            }
        }

        if Instant::now() >= deadline {
            if let Some(err) = last_verify_err {
                bail!(
                    "Timed out waiting for signed-in LeetCode session (last check error: {})",
                    err
                );
            }
            bail!("Timed out waiting for LeetCode session cookies");
        }

        tokio::select! {
            _ = tokio::time::sleep(CDP_POLL_INTERVAL) => {}
            _ = tokio::signal::ctrl_c() => {
                bail!("Login cancelled by user");
            }
        }
    }
}

async fn send_cdp_command(
    ws: &mut WebSocketStream<MaybeTlsStream<TcpStream>>,
    next_id: &mut u64,
    method: &str,
    params: Value,
    guard: &mut ChildGuard,
) -> Result<Value> {
    let id = *next_id;
    *next_id += 1;

    let payload = json!({
        "id": id,
        "method": method,
        "params": params,
    });
    ws.send(Message::Text(payload.to_string().into()))
        .await
        .wrap_err_with(|| format!("Failed to send CDP command {}", method))?;

    loop {
        let frame = tokio::select! {
            msg = ws.next() => msg,
            _ = tokio::signal::ctrl_c() => {
                bail!("Login cancelled by user");
            }
        };

        let Some(msg) = frame else {
            if guard.try_wait()?.is_some() {
                bail!("Login cancelled: browser window closed");
            }
            bail!("Browser CDP WebSocket closed unexpectedly");
        };

        match msg.wrap_err("Error reading CDP WebSocket frame")? {
            Message::Text(txt) => {
                let parsed: Value =
                    serde_json::from_str(&txt).wrap_err("Failed to parse CDP JSON response")?;
                if parsed.get("id").and_then(|v| v.as_u64()) == Some(id) {
                    if let Some(err) = parsed.get("error") {
                        bail!("CDP error for {}: {}", method, err);
                    }
                    return Ok(parsed.get("result").cloned().unwrap_or(Value::Null));
                }
            }
            Message::Ping(data) => {
                ws.send(Message::Pong(data)).await?;
            }
            Message::Close(_) => {
                if guard.try_wait()?.is_some() {
                    bail!("Login cancelled: browser window closed");
                }
                bail!("Browser CDP WebSocket closed");
            }
            _ => {}
        }
    }
}

fn extract_leetcode_cookies(result: &Value) -> Option<(SessionSecrets, Option<i64>)> {
    let cookies = result.get("cookies")?.as_array()?;
    let mut leetcode_session: Option<String> = None;
    let mut csrftoken: Option<String> = None;
    let mut expires: Option<i64> = None;

    for cookie_obj in cookies {
        let name = cookie_obj
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let value = cookie_obj
            .get("value")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if value.is_empty() {
            continue;
        }
        match name {
            "LEETCODE_SESSION" => {
                leetcode_session = Some(value.to_string());
                if let Some(exp) = cookie_obj.get("expires").and_then(|v| v.as_f64())
                    && exp > 0.0
                {
                    expires = Some(exp.round() as i64);
                }
            }
            "csrftoken" => {
                csrftoken = Some(value.to_string());
            }
            _ => {}
        }
    }

    match (leetcode_session, csrftoken) {
        (Some(leetcode_session), Some(csrftoken)) => Some((
            SessionSecrets {
                leetcode_session,
                csrftoken,
            },
            expires,
        )),
        _ => None,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GqlUserStatus {
    is_signed_in: bool,
    username: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GqlData {
    user_status: GqlUserStatus,
}

#[derive(Deserialize)]
struct GqlResp {
    data: Option<GqlData>,
}

fn parse_user_status_response(status_code: u16, body: &str) -> Result<UserStatus> {
    if status_code == 401 {
        return Ok(UserStatus {
            is_signed_in: false,
            username: None,
        });
    }
    if status_code == 403 {
        bail!("LeetCode returned HTTP 403 Forbidden while verifying session");
    }

    let parsed: GqlResp =
        serde_json::from_str(body).wrap_err("Failed to parse userStatus GraphQL response")?;

    Ok(match parsed.data {
        Some(d) => UserStatus {
            is_signed_in: d.user_status.is_signed_in,
            username: d.user_status.username.filter(|u| !u.is_empty()),
        },
        None => UserStatus {
            is_signed_in: false,
            username: None,
        },
    })
}

async fn check_user_status_async(
    client: &reqwest::Client,
    secrets: &SessionSecrets,
    user_agent: Option<&str>,
) -> Result<UserStatus> {
    let mut req = client
        .post(LEETCODE_GRAPHQL_URL)
        .header(
            reqwest::header::COOKIE,
            CredentialStore::to_cookie_header(secrets),
        )
        .header("x-csrftoken", &secrets.csrftoken)
        .header(reqwest::header::ORIGIN, "https://leetcode.com")
        .header(reqwest::header::REFERER, "https://leetcode.com/");
    if let Some(ua) = valid_user_agent_header(user_agent) {
        req = req.header(reqwest::header::USER_AGENT, ua);
    }
    let resp = req
        .json(&json!({ "query": "{ userStatus { isSignedIn username } }" }))
        .send()
        .await
        .wrap_err("Failed to reach LeetCode GraphQL API to verify session")?;

    let status_code = resp.status().as_u16();
    let body = resp
        .text()
        .await
        .wrap_err("Failed to read userStatus GraphQL response")?;
    parse_user_status_response(status_code, &body)
}

pub fn verify_session_with_graphql(
    secrets: &mut SessionSecrets,
    config: &mut AuthConfig,
) -> Result<(UserStatus, bool)> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()?;

    let mut req = client
        .post(LEETCODE_GRAPHQL_URL)
        .header(
            reqwest::header::COOKIE,
            CredentialStore::to_cookie_header(secrets),
        )
        .header("x-csrftoken", &secrets.csrftoken)
        .header(reqwest::header::ORIGIN, "https://leetcode.com")
        .header(reqwest::header::REFERER, "https://leetcode.com/");
    if let Some(ua) = valid_user_agent_header(config.user_agent.as_deref()) {
        req = req.header(reqwest::header::USER_AGENT, ua);
    }
    let resp = req
        .json(&json!({ "query": "{ userStatus { isSignedIn username } }" }))
        .send()
        .wrap_err("Failed to reach LeetCode GraphQL API to verify session")?;

    let harvested = harvest_set_cookie_headers(resp.headers(), secrets, config);
    let status_code = resp.status().as_u16();
    let body = resp
        .text()
        .wrap_err("Failed to read userStatus GraphQL response")?;
    let status = parse_user_status_response(status_code, &body)?;

    if status.is_signed_in {
        config.last_verified_at = Some(now_unix_secs());
        if let Some(ref uname) = status.username {
            config.username = Some(uname.clone());
        }
    }

    Ok((status, harvested))
}

pub fn interactive_login_and_save(
    store: &CredentialStore,
    clear_existing: bool,
) -> Result<(SessionSecrets, AuthConfig)> {
    let mut config = store.load_config()?;
    let browser_path = find_chromium_binary(config.browser_path.as_deref())?;
    let profile_dir = store.browser_profile_dir();
    let timeout = Duration::from_secs(300);

    let captured = capture_session_via_cdp(
        &profile_dir,
        &browser_path,
        false,
        clear_existing,
        config.user_agent.as_deref(),
        timeout,
    )?;
    let mut secrets = captured.secrets;
    let expires = captured.expires_at;
    if let Some(ua) = captured.user_agent {
        config.user_agent = Some(ua);
    }

    let (status, _) = verify_session_with_graphql(&mut secrets, &mut config)?;
    if !status.is_signed_in {
        bail!("Login could not be verified: LeetCode reported the session is not signed in.");
    }

    if let Some(exp) = expires {
        config.expires_at = Some(exp);
    }
    config.last_verified_at = Some(now_unix_secs());
    if let Some(uname) = status.username {
        config.username = Some(uname);
    }

    store.save_secrets(&secrets)?;
    store.save_config(&config)?;

    Ok((secrets, config))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_leetcode_cookies_requires_both_non_empty() {
        let missing_session = json!({
            "cookies": [
                { "name": "csrftoken", "value": "abc", "expires": 1767000000.0 }
            ]
        });
        assert!(extract_leetcode_cookies(&missing_session).is_none());

        let empty_session = json!({
            "cookies": [
                { "name": "csrftoken", "value": "abc", "expires": 1767000000.0 },
                { "name": "LEETCODE_SESSION", "value": "", "expires": 1767000000.0 }
            ]
        });
        assert!(extract_leetcode_cookies(&empty_session).is_none());

        let valid = json!({
            "cookies": [
                { "name": "csrftoken", "value": "csrf123", "expires": -1 },
                { "name": "LEETCODE_SESSION", "value": "sess456", "expires": 1767000000.0 }
            ]
        });
        let (secrets, exp) = extract_leetcode_cookies(&valid).unwrap();
        assert_eq!(secrets.csrftoken, "csrf123");
        assert_eq!(secrets.leetcode_session, "sess456");
        assert_eq!(exp, Some(1_767_000_000));
    }

    #[test]
    fn find_chromium_binary_honors_valid_override_and_rejects_missing() {
        let dir = std::env::temp_dir().join(format!(
            "lc_runner_browser_test_{}_{}",
            std::process::id(),
            now_unix_secs()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let fake_browser = dir.join("fake-chrome");
        std::fs::write(&fake_browser, b"#!/bin/sh\n").unwrap();

        let resolved = find_chromium_binary(Some(&fake_browser)).unwrap();
        assert_eq!(resolved, fake_browser);

        let missing = dir.join("does-not-exist");
        assert!(find_chromium_binary(Some(&missing)).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_user_status_handles_signed_in_signed_out_and_http_errors() {
        let signed_in = r#"{"data":{"userStatus":{"isSignedIn":true,"username":"dvishal485"}}}"#;
        let status = parse_user_status_response(200, signed_in).unwrap();
        assert!(status.is_signed_in);
        assert_eq!(status.username.as_deref(), Some("dvishal485"));

        // Pre-OAuth / anonymous LEETCODE_SESSION returns 200 with isSignedIn: false
        let pre_oauth = r#"{"data":{"userStatus":{"isSignedIn":false,"username":""}}}"#;
        let status = parse_user_status_response(200, pre_oauth).unwrap();
        assert!(!status.is_signed_in);
        assert!(status.username.is_none());

        let unauth = parse_user_status_response(401, "").unwrap();
        assert!(!unauth.is_signed_in);

        assert!(parse_user_status_response(403, "Forbidden").is_err());
    }

    #[test]
    fn parse_cdp_user_agent_extracts_valid_trimmed_header() {
        let valid = json!({
            "product": "Chrome/135.0.0.0",
            "userAgent": "  Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/135.0.0.0 Safari/537.36  "
        });
        assert_eq!(
            parse_cdp_user_agent(&valid).as_deref(),
            Some(
                "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/135.0.0.0 Safari/537.36"
            )
        );

        assert!(parse_cdp_user_agent(&json!({})).is_none());
        assert!(parse_cdp_user_agent(&json!({ "userAgent": "   " })).is_none());
        assert!(parse_cdp_user_agent(&json!({ "userAgent": "Bad\nHeader" })).is_none());
    }
}
