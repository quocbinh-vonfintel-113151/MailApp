//! OAuth2 loopback flow for Gmail (Google "Desktop app" client).
//!
//! `run_flow` binds a listener on `127.0.0.1:<random>`, opens the consent
//! screen in the system browser, waits for the redirect, exchanges the code
//! with PKCE, fetches the user's email from the OIDC userinfo endpoint, and
//! persists `{access,refresh,expires_at,scope}` JSON in the OS keychain
//! keyed by that email. `refresh_if_needed` swaps in a fresh access token
//! when the cached one is within 60 s of expiry.
//!
//! Client credentials come from `GOOGLE_CLIENT_ID` / `GOOGLE_CLIENT_SECRET`.

use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Duration, Utc};
use oauth2::basic::BasicClient;
use oauth2::reqwest::async_http_client;
use oauth2::{
    AuthUrl, AuthorizationCode, ClientId, ClientSecret, CsrfToken, PkceCodeChallenge,
    RedirectUrl, RefreshToken, Scope, TokenResponse, TokenUrl,
};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use tauri::AppHandle;

use crate::accounts::{keystore, Account};

const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const USERINFO_URL: &str = "https://openidconnect.googleapis.com/v1/userinfo";
const GMAIL_SCOPE: &str = "https://www.googleapis.com/auth/gmail.readonly";

#[derive(Debug, Serialize, Deserialize)]
pub struct StoredToken {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: DateTime<Utc>,
    pub scope: String,
}

#[derive(Debug, Deserialize)]
struct UserInfo {
    email: String,
    name: Option<String>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct OAuthConfig {
    client_id: String,
    client_secret: String,
}

fn config_path() -> Result<std::path::PathBuf> {
    let appdata = std::env::var_os("APPDATA")
        .ok_or_else(|| anyhow!("%APPDATA% not set; can't locate oauth.json"))?;
    Ok(std::path::PathBuf::from(appdata)
        .join("MailApp")
        .join("oauth.json"))
}

/// Load `(client_id, client_secret)` from, in order: `%APPDATA%\MailApp\
/// oauth.json`, or `GOOGLE_CLIENT_ID` / `GOOGLE_CLIENT_SECRET` env vars.
/// If env vars are present but the file isn't, write the file so future
/// non-terminal launches (pinned taskbar shortcut) pick it up.
fn load_credentials() -> Result<(String, String)> {
    let path = config_path()?;

    if let Ok(raw) = std::fs::read_to_string(&path) {
        let cfg: OAuthConfig = serde_json::from_str(&raw)
            .with_context(|| format!("parse {}", path.display()))?;
        return Ok((cfg.client_id, cfg.client_secret));
    }

    let env_id = std::env::var("GOOGLE_CLIENT_ID").ok();
    let env_secret = std::env::var("GOOGLE_CLIENT_SECRET").ok();
    if let (Some(id), Some(secret)) = (env_id, env_secret) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let cfg = OAuthConfig {
            client_id: id.clone(),
            client_secret: secret.clone(),
        };
        if let Ok(contents) = serde_json::to_string_pretty(&cfg) {
            let _ = std::fs::write(&path, contents);
            tracing::info!(path = %path.display(), "seeded oauth.json from env");
        }
        return Ok((id, secret));
    }

    Err(anyhow!(
        "OAuth credentials not configured. Create {} with {{\"client_id\":\"…\",\"client_secret\":\"…\"}} or set GOOGLE_CLIENT_ID / GOOGLE_CLIENT_SECRET env vars.",
        path.display()
    ))
}

fn oauth_client() -> Result<BasicClient> {
    let (client_id, client_secret) = load_credentials()?;
    Ok(BasicClient::new(
        ClientId::new(client_id),
        Some(ClientSecret::new(client_secret)),
        AuthUrl::new(AUTH_URL.to_string())?,
        Some(TokenUrl::new(TOKEN_URL.to_string())?),
    ))
}

pub async fn run_flow(_app: &AppHandle) -> Result<Account> {
    let listener = TcpListener::bind("127.0.0.1:0").context("bind loopback listener")?;
    let port = listener.local_addr()?.port();
    let redirect_url = format!("http://127.0.0.1:{port}/");

    let client = oauth_client()?.set_redirect_uri(RedirectUrl::new(redirect_url)?);
    let (pkce_challenge, pkce_verifier) = PkceCodeChallenge::new_random_sha256();
    let (auth_url, csrf_token) = client
        .authorize_url(CsrfToken::new_random)
        .add_scope(Scope::new(GMAIL_SCOPE.to_string()))
        .add_scope(Scope::new("openid".to_string()))
        .add_scope(Scope::new("email".to_string()))
        .add_scope(Scope::new("profile".to_string()))
        .add_extra_param("access_type", "offline")
        // Force a consent prompt so Google issues a refresh_token even if the
        // user has previously granted the same client — without this, repeat
        // sign-ins can return an access_token with no refresh_token.
        .add_extra_param("prompt", "consent")
        .set_pkce_challenge(pkce_challenge)
        .url();

    open_in_browser(auth_url.as_str())?;

    let expected_state = csrf_token.secret().clone();
    let (code, state) =
        tokio::task::spawn_blocking(move || accept_redirect(listener, &expected_state)).await??;
    if state.secret() != csrf_token.secret() {
        anyhow::bail!("OAuth state mismatch (possible CSRF)");
    }

    let token_res = client
        .exchange_code(code)
        .set_pkce_verifier(pkce_verifier)
        .request_async(async_http_client)
        .await
        .context("code→token exchange failed")?;

    let access_token = token_res.access_token().secret().clone();
    let refresh_token = token_res
        .refresh_token()
        .ok_or_else(|| anyhow!("no refresh_token returned; try revoking app access and retrying"))?
        .secret()
        .clone();
    let expires_at = expires_at_from(token_res.expires_in());
    let scope = token_res
        .scopes()
        .map(|s| {
            s.iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();

    let userinfo: UserInfo = reqwest::Client::new()
        .get(USERINFO_URL)
        .bearer_auth(&access_token)
        .send()
        .await
        .context("userinfo request failed")?
        .error_for_status()?
        .json()
        .await
        .context("userinfo JSON parse failed")?;

    let stored = StoredToken {
        access_token,
        refresh_token,
        expires_at,
        scope,
    };
    keystore::save_token(&userinfo.email, &serde_json::to_string(&stored)?)?;

    upsert_account(&userinfo.email, userinfo.name.as_deref())
}

pub async fn refresh_if_needed(email: &str) -> Result<String> {
    let raw = keystore::load_token(email)?
        .ok_or_else(|| anyhow!("no token saved for {email}"))?;
    let mut token: StoredToken = serde_json::from_str(&raw)?;

    if token.expires_at > Utc::now() + Duration::seconds(60) {
        return Ok(token.access_token);
    }

    let refreshed = oauth_client()?
        .exchange_refresh_token(&RefreshToken::new(token.refresh_token.clone()))
        .request_async(async_http_client)
        .await
        .context("refresh_token exchange failed")?;

    token.access_token = refreshed.access_token().secret().clone();
    token.expires_at = expires_at_from(refreshed.expires_in());
    // Google may rotate refresh tokens; keep the new one if it did.
    if let Some(new_refresh) = refreshed.refresh_token() {
        token.refresh_token = new_refresh.secret().clone();
    }

    keystore::save_token(email, &serde_json::to_string(&token)?)?;
    Ok(token.access_token)
}

fn expires_at_from(expires_in: Option<std::time::Duration>) -> DateTime<Utc> {
    let dur = expires_in
        .and_then(|d| Duration::from_std(d).ok())
        .unwrap_or_else(|| Duration::seconds(3600));
    Utc::now() + dur
}

/// Accept connections on `listener` until one carries `?code=` or `?error=`.
/// Browsers commonly fetch `/favicon.ico` after navigating — 404 those and
/// keep waiting.
fn accept_redirect(
    listener: TcpListener,
    _expected_state: &str,
) -> Result<(AuthorizationCode, CsrfToken)> {
    loop {
        let (mut stream, _) = listener.accept().context("accept loopback connection")?;
        let mut reader = BufReader::new(&stream);
        let mut request_line = String::new();
        reader
            .read_line(&mut request_line)
            .context("read HTTP request line")?;

        let path = request_line.split_whitespace().nth(1).unwrap_or("/");
        let url = url::Url::parse(&format!("http://localhost{path}"))
            .context("parse redirect URL")?;

        let mut code = None;
        let mut state = None;
        let mut error = None;
        for (k, v) in url.query_pairs() {
            match k.as_ref() {
                "code" => code = Some(v.into_owned()),
                "state" => state = Some(v.into_owned()),
                "error" => error = Some(v.into_owned()),
                _ => {}
            }
        }

        if code.is_none() && error.is_none() {
            let _ = stream.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
            continue;
        }

        let body = if error.is_some() || code.is_none() {
            "<!doctype html><meta charset=utf-8><title>MailApp</title>\
             <h1>Authorization failed</h1><p>You can close this tab.</p>"
        } else {
            "<!doctype html><meta charset=utf-8><title>MailApp</title>\
             <h1>MailApp is authorized</h1><p>You can close this tab.</p>"
        };
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();

        if let Some(err) = error {
            anyhow::bail!("OAuth error from Google: {err}");
        }
        return Ok((
            AuthorizationCode::new(code.expect("checked above")),
            CsrfToken::new(state.ok_or_else(|| anyhow!("no state in redirect"))?),
        ));
    }
}

fn open_in_browser(url: &str) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        // `cmd /C start` can't be used here: OAuth URLs contain `&` which
        // cmd treats as a command separator even when the arg is quoted,
        // silently truncating query params after the first `&`. `rundll32
        // url.dll,FileProtocolHandler` hands the URL directly to the shell
        // open handler, matching the default browser behavior without going
        // through cmd's parser.
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
            .context("failed to launch default browser via rundll32")?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = url;
        anyhow::bail!("open_in_browser is only wired for Windows");
    }
}

fn upsert_account(email: &str, display_name: Option<&str>) -> Result<Account> {
    crate::store::db::with_conn(|conn| {
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO accounts (email, display_name, added_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(email) DO UPDATE SET display_name = excluded.display_name",
            rusqlite::params![email, display_name, now],
        )?;
        let mut stmt = conn.prepare(
            "SELECT id, email, display_name, history_id, added_at, last_synced_at
             FROM accounts WHERE email = ?1",
        )?;
        let acct = stmt.query_row([email], |row| {
            Ok(Account {
                id: row.get(0)?,
                email: row.get(1)?,
                display_name: row.get(2)?,
                history_id: row.get(3)?,
                added_at: row.get(4)?,
                last_synced_at: row.get(5)?,
            })
        })?;
        Ok(acct)
    })
}
