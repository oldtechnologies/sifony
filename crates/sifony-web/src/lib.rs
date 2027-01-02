//! Sifony Cloudflare Worker: static marketing site, auth, admin-only metrics
//! dashboard API, privacy policy, and privacy-first anonymous telemetry backed by D1.

pub mod auth;
pub mod telemetry;

#[cfg(feature = "wasm")]
mod edge {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use serde::Deserialize;
    use serde_json::{json, Value};
    use worker::*;

    use crate::auth::{
        build_github_auth_url, build_google_auth_url, clear_oauth_state_cookie,
        clear_session_cookie, extract_cookie, generate_otp_code, hash_otp,
        hash_password_with_salt, is_valid_otp_format, normalize_email, normalize_full_name,
        normalize_username, oauth_state_set_cookie, random_hex, session_set_cookie, sha256_hex,
        url_encode, username_from_seed, validate_password, verify_password, OAUTH_STATE_COOKIE,
        OTP_MAX_ATTEMPTS, OTP_TTL_SECS, SESSION_COOKIE, SESSION_TTL_SECS,
    };
    use crate::telemetry::{
        constant_time_eq, download_target_url, extract_bearer, normalize_event, parse_days_param,
        unix_secs_to_date, IncomingEvent, NormalizedEvent, MAX_EVENT_BODY_BYTES,
    };

    #[derive(Deserialize)]
    struct Row {
        day: String,
        component: String,
        #[allow(dead_code)]
        os: String,
        version: String,
        event: String,
        error_type: String,
        count: u64,
    }

    #[derive(Deserialize)]
    struct SignupBody {
        full_name: String,
        username: String,
        email: String,
        password: String,
    }

    #[derive(Deserialize)]
    struct LoginBody {
        username: String,
        password: String,
    }

    #[derive(Deserialize)]
    struct ProfileUpdateBody {
        full_name: String,
        #[serde(default)]
        username: Option<String>,
    }

    #[derive(Deserialize)]
    struct PasswordChangeBody {
        #[serde(default)]
        current_password: String,
        new_password: String,
    }

    #[derive(Deserialize)]
    struct UserRow {
        id: String,
        full_name: String,
        username: Option<String>,
        username_changed: Option<i64>,
        has_password: Option<i64>,
        email_verified: Option<i64>,
        email: String,
        password_hash: String,
        role: String,
        google_email: Option<String>,
        github_login: Option<String>,
    }

    #[derive(Deserialize)]
    struct SessionUserRow {
        id: String,
        full_name: String,
        username: Option<String>,
        username_changed: Option<i64>,
        has_password: Option<i64>,
        email_verified: Option<i64>,
        email: String,
        role: String,
        google_email: Option<String>,
        github_login: Option<String>,
        expires_at: f64,
    }

    #[derive(Clone)]
    struct AuthedUser {
        id: String,
        full_name: String,
        username: String,
        username_changed: bool,
        has_password: bool,
        email_verified: bool,
        email: String,
        role: String,
        google_email: Option<String>,
        github_login: Option<String>,
    }

    impl AuthedUser {
        fn to_json(&self) -> Value {
            json!({
                "id": self.id,
                "full_name": self.full_name,
                "username": self.username,
                "username_changed": self.username_changed,
                "has_password": self.has_password,
                "email_verified": self.email_verified,
                "email": self.email,
                "role": self.role,
                "type": match self.role.as_str() {
                    "admin" => "Admin",
                    "dev" => "Dev",
                    "qa" => "QA",
                    _ => "User",
                },
                "google_connected": self.google_email.is_some(),
                "google_email": self.google_email,
                "github_connected": self.github_login.is_some(),
                "github_login": self.github_login,
            })
        }
    }

    fn now_secs() -> u64 {
        Date::now().as_millis() / 1000
    }

    fn apply_security_headers(mut resp: Response) -> Result<Response> {
        let h = resp.headers_mut();
        h.set("X-Content-Type-Options", "nosniff")?;
        h.set("X-Frame-Options", "DENY")?;
        h.set("Referrer-Policy", "no-referrer")?;
        h.set(
            "Permissions-Policy",
            "camera=(), microphone=(), geolocation=(), interest-cohort=()",
        )?;
        h.set(
            "Strict-Transport-Security",
            "max-age=31536000; includeSubDomains; preload",
        )?;
        h.set(
            "Content-Security-Policy",
            "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https://img.shields.io https://glama.ai; connect-src 'self'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'",
        )?;
        Ok(resp)
    }

    fn json_response(status: u16, body: &Value) -> Result<Response> {
        let mut resp = Response::from_json(body)?;
        resp = resp.with_status(status);
        resp.headers_mut().set("Cache-Control", "no-store")?;
        apply_security_headers(resp)
    }

    fn json_with_cookie(status: u16, body: &Value, cookie: &str) -> Result<Response> {
        let mut resp = json_response(status, body)?;
        resp.headers_mut().set("Set-Cookie", cookie)?;
        Ok(resp)
    }

    async fn current_user(req: &Request, env: &Env) -> Result<Option<AuthedUser>> {
        let cookie_hdr = req.headers().get("Cookie").ok().flatten();
        let Some(token) = extract_cookie(cookie_hdr.as_deref(), SESSION_COOKIE) else {
            return Ok(None);
        };
        let token_hash = sha256_hex(token.as_bytes());
        let db = env.d1("DB")?;
        let row = db
            .prepare(
                "SELECT u.id, u.full_name, u.username, u.username_changed, u.has_password, u.email_verified, u.email, u.role, u.google_email, u.github_login, s.expires_at
                 FROM sessions s
                 JOIN users u ON u.id = s.user_id
                 WHERE s.token_hash = ?1",
            )
            .bind(&[token_hash.clone().into()])?
            .first::<SessionUserRow>(None)
            .await?;
        let Some(u) = row else {
            return Ok(None);
        };
        if (u.expires_at as u64) <= now_secs() {
            let _ = db
                .prepare("DELETE FROM sessions WHERE token_hash = ?1")
                .bind(&[token_hash.into()])?
                .run()
                .await;
            return Ok(None);
        }
        Ok(Some(AuthedUser {
            id: u.id,
            full_name: u.full_name,
            username: u.username.unwrap_or_default(),
            username_changed: u.username_changed.unwrap_or(0) != 0,
            has_password: u.has_password.unwrap_or(1) != 0,
            email_verified: u.email_verified.unwrap_or(0) != 0,
            email: u.email,
            role: u.role,
            google_email: u.google_email,
            github_login: u.github_login,
        }))
    }

    // Zero-D1-cost in-isolate rate limiter (keyed by SHA-256 of IP + bucket; raw IPs never stored).
    const RATE_WINDOW_SECS: u64 = 60;
    const RATE_MAX_KEYS: usize = 4096;
    static RATE_BUCKETS: OnceLock<Mutex<HashMap<String, (u64, u32)>>> = OnceLock::new();

    fn is_same_origin(req: &Request) -> bool {
        if let Ok(Some(site)) = req.headers().get("Sec-Fetch-Site") {
            if site.eq_ignore_ascii_case("cross-site") {
                return false;
            }
        }
        if let Ok(Some(origin_hdr)) = req.headers().get("Origin") {
            if let Ok(url) = req.url() {
                let expected = url.origin().ascii_serialization();
                if origin_hdr.trim() != expected {
                    return false;
                }
            }
        }
        true
    }

    fn current_session_hash(req: &Request) -> String {
        let cookie_hdr = req.headers().get("Cookie").ok().flatten();
        extract_cookie(cookie_hdr.as_deref(), SESSION_COOKIE)
            .map(|t| sha256_hex(t.as_bytes()))
            .unwrap_or_default()
    }

    fn check_rate_limit(req: &Request, bucket: &str, max_per_min: u32) -> bool {
        let ip = req
            .headers()
            .get("CF-Connecting-IP")
            .ok()
            .flatten()
            .unwrap_or_else(|| "unknown".to_string());
        let key_hash = sha256_hex(format!("{bucket}:{ip}").as_bytes());
        let key = &key_hash[..24];
        let now = now_secs();
        let map = RATE_BUCKETS.get_or_init(|| Mutex::new(HashMap::new()));
        let Ok(mut guard) = map.lock() else {
            return true;
        };
        if guard.len() >= RATE_MAX_KEYS {
            guard.retain(|_, (start, _)| now.saturating_sub(*start) < RATE_WINDOW_SECS);
            if guard.len() >= RATE_MAX_KEYS && !guard.contains_key(key) {
                return false;
            }
        }
        let entry = guard.entry(key.to_string()).or_insert((now, 0));
        if now.saturating_sub(entry.0) >= RATE_WINDOW_SECS {
            *entry = (now, 1);
            return true;
        }
        if entry.1 >= max_per_min {
            return false;
        }
        entry.1 += 1;
        true
    }

    fn too_many_requests() -> Result<Response> {
        let mut resp = json_response(429, &json!({ "ok": false, "error": "rate_limited" }))?;
        resp.headers_mut().set("Retry-After", "60")?;
        Ok(resp)
    }

    async fn create_session(env: &Env, user_id: &str) -> Result<String> {
        let raw_token = random_hex(32).map_err(|e| Error::RustError(e.to_string()))?;
        let token_hash = sha256_hex(raw_token.as_bytes());
        let now = now_secs();
        let expires = now + SESSION_TTL_SECS;
        let db = env.d1("DB")?;
        // Best-effort cleanup of expired sessions to keep table compact.
        let _ = db
            .prepare("DELETE FROM sessions WHERE expires_at <= ?1")
            .bind(&[(now as f64).into()])?
            .run()
            .await;
        db.prepare(
            "INSERT INTO sessions (token_hash, user_id, expires_at, created_at)
             VALUES (?1, ?2, ?3, ?4)",
        )
        .bind(&[
            token_hash.into(),
            user_id.into(),
            (expires as f64).into(),
            (now as f64).into(),
        ])?
        .run()
        .await?;
        Ok(raw_token)
    }

    async fn handle_signup(mut req: Request, env: &Env) -> Result<Response> {
        if !is_same_origin(&req) {
            return json_response(403, &json!({ "ok": false, "error": "forbidden_origin" }));
        }
        let ct = req
            .headers()
            .get("content-type")
            .ok()
            .flatten()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !ct.starts_with("application/json") {
            return json_response(415, &json!({ "ok": false, "error": "unsupported_media_type" }));
        }
        let text = req.text().await?;
        if text.len() > MAX_EVENT_BODY_BYTES {
            return json_response(413, &json!({ "ok": false, "error": "payload_too_large" }));
        }
        let body: SignupBody = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(_) => return json_response(400, &json!({ "ok": false, "error": "invalid_json" })),
        };
        let full_name = match normalize_full_name(&body.full_name) {
            Ok(v) => v,
            Err(e) => return json_response(400, &json!({ "ok": false, "error": e.as_str() })),
        };
        let username = match normalize_username(&body.username) {
            Ok(v) => v,
            Err(e) => return json_response(400, &json!({ "ok": false, "error": e.as_str() })),
        };
        let email = match normalize_email(&body.email) {
            Ok(v) => v,
            Err(e) => return json_response(400, &json!({ "ok": false, "error": e.as_str() })),
        };
        if let Err(e) = validate_password(&body.password) {
            return json_response(400, &json!({ "ok": false, "error": e.as_str() }));
        }

        let db = env.d1("DB")?;
        let exists = db
            .prepare("SELECT id FROM users WHERE email = ?1 OR username = ?2")
            .bind(&[email.clone().into(), username.clone().into()])?
            .first::<Value>(None)
            .await?;
        if exists.is_some() {
            return json_response(409, &json!({ "ok": false, "error": "account_already_exists" }));
        }

        let user_id = random_hex(16).map_err(|e| Error::RustError(e.to_string()))?;
        let mut salt = [0u8; 16];
        getrandom::getrandom(&mut salt).map_err(|e| Error::RustError(e.to_string()))?;
        let pw_hash = hash_password_with_salt(&body.password, &salt);

        // New accounts always start with least-privilege role 'user'.
        db.prepare(
            "INSERT INTO users (id, full_name, username, email, password_hash, role, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'user', ?6)",
        )
        .bind(&[
            user_id.clone().into(),
            full_name.clone().into(),
            username.clone().into(),
            email.clone().into(),
            pw_hash.into(),
            (now_secs() as f64).into(),
        ])?
        .run()
        .await?;

        let token = create_session(env, &user_id).await?;
        let user = AuthedUser {
            id: user_id,
            full_name,
            username,
            username_changed: false,
            has_password: true,
            email_verified: false,
            email,
            role: "user".to_string(),
            google_email: None,
            github_login: None,
        };
        json_with_cookie(
            201,
            &json!({ "ok": true, "user": user.to_json() }),
            &session_set_cookie(&token, SESSION_TTL_SECS),
        )
    }

    async fn handle_login(mut req: Request, env: &Env) -> Result<Response> {
        if !is_same_origin(&req) {
            return json_response(403, &json!({ "ok": false, "error": "forbidden_origin" }));
        }
        let ct = req
            .headers()
            .get("content-type")
            .ok()
            .flatten()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !ct.starts_with("application/json") {
            return json_response(415, &json!({ "ok": false, "error": "unsupported_media_type" }));
        }
        let text = req.text().await?;
        if text.len() > MAX_EVENT_BODY_BYTES {
            return json_response(413, &json!({ "ok": false, "error": "payload_too_large" }));
        }
        let body: LoginBody = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(_) => return json_response(400, &json!({ "ok": false, "error": "invalid_json" })),
        };
        let username = match normalize_username(&body.username) {
            Ok(v) => v,
            Err(_) => {
                return json_response(401, &json!({ "ok": false, "error": "invalid_credentials" }));
            }
        };

        let db = env.d1("DB")?;
        let row = db
            .prepare(
                "SELECT id, full_name, username, username_changed, has_password, email_verified, email, password_hash, role, google_email, github_login
                 FROM users WHERE username = ?1",
            )
            .bind(&[username.into()])?
            .first::<UserRow>(None)
            .await?;
        let Some(u) = row else {
            return json_response(401, &json!({ "ok": false, "error": "invalid_credentials" }));
        };
        if !verify_password(&body.password, &u.password_hash) {
            return json_response(401, &json!({ "ok": false, "error": "invalid_credentials" }));
        }

        let token = create_session(env, &u.id).await?;
        let user = AuthedUser {
            id: u.id,
            full_name: u.full_name,
            username: u.username.unwrap_or_default(),
            username_changed: u.username_changed.unwrap_or(0) != 0,
            has_password: u.has_password.unwrap_or(1) != 0,
            email_verified: u.email_verified.unwrap_or(0) != 0,
            email: u.email,
            role: u.role,
            google_email: u.google_email,
            github_login: u.github_login,
        };
        json_with_cookie(
            200,
            &json!({ "ok": true, "user": user.to_json() }),
            &session_set_cookie(&token, SESSION_TTL_SECS),
        )
    }

    async fn handle_logout(req: Request, env: &Env) -> Result<Response> {
        let cookie_hdr = req.headers().get("Cookie").ok().flatten();
        if let Some(token) = extract_cookie(cookie_hdr.as_deref(), SESSION_COOKIE) {
            let token_hash = sha256_hex(token.as_bytes());
            let db = env.d1("DB")?;
            let _ = db
                .prepare("DELETE FROM sessions WHERE token_hash = ?1")
                .bind(&[token_hash.into()])?
                .run()
                .await;
        }
        json_with_cookie(200, &json!({ "ok": true }), &clear_session_cookie())
    }

    async fn handle_me(req: Request, env: &Env) -> Result<Response> {
        let Some(user) = current_user(&req, env).await? else {
            return json_response(401, &json!({ "ok": false, "error": "unauthorized" }));
        };
        json_response(200, &json!({ "ok": true, "user": user.to_json() }))
    }

    async fn handle_profile_update(mut req: Request, env: &Env) -> Result<Response> {
        let Some(mut user) = current_user(&req, env).await? else {
            return json_response(401, &json!({ "ok": false, "error": "unauthorized" }));
        };
        let text = req.text().await?;
        if text.len() > MAX_EVENT_BODY_BYTES {
            return json_response(413, &json!({ "ok": false, "error": "payload_too_large" }));
        }
        let body: ProfileUpdateBody = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(_) => return json_response(400, &json!({ "ok": false, "error": "invalid_json" })),
        };
        let full_name = match normalize_full_name(&body.full_name) {
            Ok(v) => v,
            Err(e) => return json_response(400, &json!({ "ok": false, "error": e.as_str() })),
        };
        let db = env.d1("DB")?;

        if let Some(raw_username) = body.username.as_deref() {
            let trimmed = raw_username.trim().to_ascii_lowercase();
            if !trimmed.is_empty() && trimmed != user.username {
                if user.username_changed {
                    return json_response(
                        403,
                        &json!({ "ok": false, "error": "username_already_changed" }),
                    );
                }
                let next_username = match normalize_username(&trimmed) {
                    Ok(v) => v,
                    Err(e) => return json_response(400, &json!({ "ok": false, "error": e.as_str() })),
                };
                let taken = db
                    .prepare("SELECT id FROM users WHERE username = ?1 AND id != ?2")
                    .bind(&[next_username.clone().into(), user.id.clone().into()])?
                    .first::<Value>(None)
                    .await?;
                if taken.is_some() {
                    return json_response(409, &json!({ "ok": false, "error": "username_taken" }));
                }
                db.prepare(
                    "UPDATE users SET full_name = ?1, username = ?2, username_changed = 1 WHERE id = ?3",
                )
                .bind(&[
                    full_name.clone().into(),
                    next_username.clone().into(),
                    user.id.clone().into(),
                ])?
                .run()
                .await?;
                user.full_name = full_name;
                user.username = next_username;
                user.username_changed = true;
                return json_response(200, &json!({ "ok": true, "user": user.to_json() }));
            }
        }

        db.prepare("UPDATE users SET full_name = ?1 WHERE id = ?2")
            .bind(&[full_name.clone().into(), user.id.clone().into()])?
            .run()
            .await?;
        user.full_name = full_name;
        json_response(200, &json!({ "ok": true, "user": user.to_json() }))
    }

    async fn handle_password_change(mut req: Request, env: &Env) -> Result<Response> {
        let Some(user) = current_user(&req, env).await? else {
            return json_response(401, &json!({ "ok": false, "error": "unauthorized" }));
        };
        let text = req.text().await?;
        if text.len() > MAX_EVENT_BODY_BYTES {
            return json_response(413, &json!({ "ok": false, "error": "payload_too_large" }));
        }
        let body: PasswordChangeBody = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(_) => return json_response(400, &json!({ "ok": false, "error": "invalid_json" })),
        };
        if let Err(e) = validate_password(&body.new_password) {
            return json_response(400, &json!({ "ok": false, "error": e.as_str() }));
        }
        let db = env.d1("DB")?;
        if user.has_password {
            let row = db
                .prepare("SELECT password_hash FROM users WHERE id = ?1")
                .bind(&[user.id.clone().into()])?
                .first::<Value>(None)
                .await?;
            let stored_hash = row
                .as_ref()
                .and_then(|v| v.get("password_hash"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !verify_password(&body.current_password, stored_hash) {
                return json_response(
                    401,
                    &json!({ "ok": false, "error": "current_password_incorrect" }),
                );
            }
        }
        let mut salt = [0u8; 16];
        getrandom::getrandom(&mut salt).map_err(|e| Error::RustError(e.to_string()))?;
        let new_hash = hash_password_with_salt(&body.new_password, &salt);
        let cur_hash = current_session_hash(&req);
        db.prepare("UPDATE users SET password_hash = ?1, has_password = 1 WHERE id = ?2")
            .bind(&[new_hash.into(), user.id.clone().into()])?
            .run()
            .await?;
        // Revoke all other active sessions so stolen tokens cannot survive a password change.
        let _ = db
            .prepare("DELETE FROM sessions WHERE user_id = ?1 AND token_hash != ?2")
            .bind(&[user.id.into(), cur_hash.into()])?
            .run()
            .await;
        json_response(200, &json!({ "ok": true, "has_password": true }))
    }

    async fn is_stats_authorized(req: &Request, env: &Env) -> Result<bool> {
        if let Some(user) = current_user(req, env).await? {
            if user.role == "admin" {
                return Ok(true);
            }
        }
        if let Ok(expected) = env.secret("STATS_TOKEN") {
            let auth = req.headers().get("Authorization").ok().flatten();
            if let Some(provided) = extract_bearer(auth.as_deref()) {
                if constant_time_eq(provided, &expected.to_string()) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    async fn record_daily(env: &Env, ev: &NormalizedEvent) -> Result<()> {
        let db = env.d1("DB")?;
        let day = unix_secs_to_date(now_secs());
        db.prepare(
            "INSERT INTO events_daily (day, component, version, os, event, error_type, count)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(day, component, version, os, event, error_type)
             DO UPDATE SET count = count + excluded.count",
        )
        .bind(&[
            day.into(),
            ev.component.clone().into(),
            ev.version.clone().into(),
            ev.os.clone().into(),
            ev.event.clone().into(),
            ev.error_type.clone().into(),
            (ev.count as f64).into(),
        ])?
        .run()
        .await?;
        Ok(())
    }

    async fn handle_event(mut req: Request, env: &Env) -> Result<Response> {
        let text = req.text().await?;
        if text.len() > MAX_EVENT_BODY_BYTES {
            return json_response(413, &json!({ "ok": false, "error": "payload_too_large" }));
        }
        let parsed: IncomingEvent = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(_) => return json_response(400, &json!({ "ok": false, "error": "invalid_json" })),
        };
        let ev = match normalize_event(parsed) {
            Ok(v) => v,
            Err(e) => return json_response(400, &json!({ "ok": false, "error": e.as_str() })),
        };
        if let Err(_e) = record_daily(env, &ev).await {
            return json_response(202, &json!({ "ok": false, "stored": false }));
        }
        json_response(202, &json!({ "ok": true, "stored": true }))
    }

    #[derive(Deserialize)]
    struct RevokeBody {
        #[serde(default)]
        id_prefix: Option<String>,
        #[serde(default)]
        others: bool,
    }

    #[derive(Deserialize)]
    struct SessionListRow {
        token_hash: String,
        created_at: f64,
        expires_at: f64,
    }

    async fn handle_sessions_list(req: Request, env: &Env) -> Result<Response> {
        let Some(user) = current_user(&req, env).await? else {
            return json_response(401, &json!({ "ok": false, "error": "unauthorized" }));
        };
        let cookie_hdr = req.headers().get("Cookie").ok().flatten();
        let cur_hash = extract_cookie(cookie_hdr.as_deref(), SESSION_COOKIE)
            .map(|t| sha256_hex(t.as_bytes()))
            .unwrap_or_default();
        let db = env.d1("DB")?;
        let now = now_secs();
        let res = db
            .prepare(
                "SELECT token_hash, created_at, expires_at
                 FROM sessions
                 WHERE user_id = ?1 AND expires_at > ?2
                 ORDER BY created_at DESC
                 LIMIT 25",
            )
            .bind(&[user.id.into(), (now as f64).into()])?
            .all()
            .await?;
        let rows: Vec<SessionListRow> = res.results()?;
        let sessions: Vec<Value> = rows
            .into_iter()
            .map(|r| {
                let prefix: String = r.token_hash.chars().take(12).collect();
                json!({
                    "id_prefix": prefix,
                    "created_at": r.created_at as u64,
                    "expires_at": r.expires_at as u64,
                    "is_current": constant_time_eq(&r.token_hash, &cur_hash),
                })
            })
            .collect();
        json_response(200, &json!({ "ok": true, "sessions": sessions }))
    }

    async fn handle_sessions_revoke(mut req: Request, env: &Env) -> Result<Response> {
        let Some(user) = current_user(&req, env).await? else {
            return json_response(401, &json!({ "ok": false, "error": "unauthorized" }));
        };
        let cookie_hdr = req.headers().get("Cookie").ok().flatten();
        let cur_hash = extract_cookie(cookie_hdr.as_deref(), SESSION_COOKIE)
            .map(|t| sha256_hex(t.as_bytes()))
            .unwrap_or_default();
        let text = req.text().await.unwrap_or_default();
        if text.len() > MAX_EVENT_BODY_BYTES {
            return json_response(413, &json!({ "ok": false, "error": "payload_too_large" }));
        }
        let body: RevokeBody = serde_json::from_str(&text).unwrap_or(RevokeBody {
            id_prefix: None,
            others: false,
        });
        let db = env.d1("DB")?;
        if body.others {
            db.prepare("DELETE FROM sessions WHERE user_id = ?1 AND token_hash != ?2")
                .bind(&[user.id.into(), cur_hash.into()])?
                .run()
                .await?;
        } else if let Some(prefix) = body.id_prefix {
            let clean: String = prefix
                .chars()
                .filter(|c| c.is_ascii_hexdigit())
                .take(12)
                .collect();
            if clean.len() == 12 {
                let like = format!("{clean}%");
                db.prepare("DELETE FROM sessions WHERE user_id = ?1 AND token_hash LIKE ?2")
                    .bind(&[user.id.into(), like.into()])?
                    .run()
                    .await?;
            }
        }
        json_response(200, &json!({ "ok": true }))
    }

    async fn handle_account_export(req: Request, env: &Env) -> Result<Response> {
        let Some(user) = current_user(&req, env).await? else {
            return json_response(401, &json!({ "ok": false, "error": "unauthorized" }));
        };
        let mut resp = json_response(
            200,
            &json!({
                "ok": true,
                "exported_at": now_secs(),
                "account": user.to_json(),
            }),
        )?;
        resp.headers_mut().set(
            "Content-Disposition",
            "attachment; filename=\"sifony-account.json\"",
        )?;
        Ok(resp)
    }

    async fn handle_account_delete(req: Request, env: &Env) -> Result<Response> {
        let Some(user) = current_user(&req, env).await? else {
            return json_response(401, &json!({ "ok": false, "error": "unauthorized" }));
        };
        let db = env.d1("DB")?;
        let _ = db
            .prepare("DELETE FROM sessions WHERE user_id = ?1")
            .bind(&[user.id.clone().into()])?
            .run()
            .await;
        db.prepare("DELETE FROM users WHERE id = ?1")
            .bind(&[user.id.into()])?
            .run()
            .await?;
        json_with_cookie(200, &json!({ "ok": true }), &clear_session_cookie())
    }

    #[derive(Deserialize)]
    struct DisconnectBody {
        provider: String,
    }

    async fn handle_provider_disconnect(mut req: Request, env: &Env) -> Result<Response> {
        let Some(mut user) = current_user(&req, env).await? else {
            return json_response(401, &json!({ "ok": false, "error": "unauthorized" }));
        };
        let text = req.text().await.unwrap_or_default();
        if text.len() > MAX_EVENT_BODY_BYTES {
            return json_response(413, &json!({ "ok": false, "error": "payload_too_large" }));
        }
        let body: DisconnectBody = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(_) => return json_response(400, &json!({ "ok": false, "error": "invalid_json" })),
        };
        let db = env.d1("DB")?;
        match body.provider.trim().to_ascii_lowercase().as_str() {
            "google" => {
                if !user.has_password && user.github_login.is_none() {
                    return json_response(
                        400,
                        &json!({ "ok": false, "error": "last_login_method" }),
                    );
                }
                db.prepare("UPDATE users SET google_sub = NULL, google_email = NULL WHERE id = ?1")
                    .bind(&[user.id.clone().into()])?
                    .run()
                    .await?;
                user.google_email = None;
            }
            "github" => {
                if !user.has_password && user.google_email.is_none() {
                    return json_response(
                        400,
                        &json!({ "ok": false, "error": "last_login_method" }),
                    );
                }
                db.prepare("UPDATE users SET github_id = NULL, github_login = NULL WHERE id = ?1")
                    .bind(&[user.id.clone().into()])?
                    .run()
                    .await?;
                user.github_login = None;
            }
            _ => {
                return json_response(400, &json!({ "ok": false, "error": "invalid_provider" }));
            }
        }
        json_response(200, &json!({ "ok": true, "user": user.to_json() }))
    }

    #[derive(Deserialize)]
    struct OtpVerifyBody {
        code: String,
    }

    #[derive(Deserialize)]
    struct OtpRow {
        code_hash: String,
        expires_at: f64,
        attempts: f64,
    }

    fn brevo_sender_email(env: &Env) -> Option<String> {
        env.var("BREVO_SENDER_EMAIL")
            .or_else(|_| env.secret("BREVO_SENDER_EMAIL"))
            .ok()
            .map(|v| v.to_string().trim().to_string())
            .filter(|v| !v.is_empty())
    }

    async fn send_brevo_otp(env: &Env, to_email: &str, code: &str) -> Result<bool> {
        let Ok(api_key) = env.secret("BREVO_API_KEY") else {
            return Ok(false);
        };
        let Some(sender_email) = brevo_sender_email(env) else {
            return Ok(false);
        };
        let body = serde_json::to_string(&json!({
            "sender": { "name": "Sifony", "email": sender_email },
            "to": [{ "email": to_email }],
            "subject": format!("Your Sifony verification code: {code}"),
            "textContent": format!("Your Sifony verification code is {code}. It expires in 10 minutes. If you did not request this, you can ignore this email."),
            "htmlContent": format!(
                "<p>Your Sifony verification code is:</p><p style=\"font-size:28px;font-weight:700;letter-spacing:4px;\">{code}</p><p>This code expires in 10 minutes. If you did not request this, ignore this email.</p>"
            )
        }))?;
        let mut init = RequestInit::new();
        init.with_method(Method::Post);
        init.with_body(Some(body.into()));
        let headers = Headers::new();
        headers.set("Content-Type", "application/json")?;
        headers.set("Accept", "application/json")?;
        headers.set("api-key", &api_key.to_string())?;
        init.with_headers(headers);
        let req = Request::new_with_init("https://api.brevo.com/v3/smtp/email", &init)?;
        let resp = Fetch::Request(req).send().await?;
        Ok((200..300).contains(&resp.status_code()))
    }

    async fn handle_otp_send(req: Request, env: &Env) -> Result<Response> {
        let Some(user) = current_user(&req, env).await? else {
            return json_response(401, &json!({ "ok": false, "error": "unauthorized" }));
        };
        if user.email_verified {
            return json_response(200, &json!({ "ok": true, "already_verified": true }));
        }
        if env.secret("BREVO_API_KEY").is_err() || brevo_sender_email(env).is_none() {
            return json_response(503, &json!({ "ok": false, "error": "brevo_not_configured" }));
        }
        let code = generate_otp_code().map_err(|e| Error::RustError(e.to_string()))?;
        let code_hash = hash_otp(&user.id, &code);
        let expires_at = now_secs() + OTP_TTL_SECS;
        let db = env.d1("DB")?;
        db.prepare(
            "INSERT INTO email_otps (user_id, email, code_hash, expires_at, attempts)
             VALUES (?1, ?2, ?3, ?4, 0)
             ON CONFLICT(user_id) DO UPDATE SET email = excluded.email, code_hash = excluded.code_hash, expires_at = excluded.expires_at, attempts = 0",
        )
        .bind(&[
            user.id.clone().into(),
            user.email.clone().into(),
            code_hash.into(),
            (expires_at as f64).into(),
        ])?
        .run()
        .await?;
        let sent = send_brevo_otp(env, &user.email, &code).await.unwrap_or(false);
        if !sent {
            return json_response(502, &json!({ "ok": false, "error": "email_send_failed" }));
        }
        json_response(200, &json!({ "ok": true, "sent": true }))
    }

    async fn handle_otp_verify(mut req: Request, env: &Env) -> Result<Response> {
        let Some(mut user) = current_user(&req, env).await? else {
            return json_response(401, &json!({ "ok": false, "error": "unauthorized" }));
        };
        if user.email_verified {
            return json_response(200, &json!({ "ok": true, "user": user.to_json() }));
        }
        let text = req.text().await.unwrap_or_default();
        if text.len() > MAX_EVENT_BODY_BYTES {
            return json_response(413, &json!({ "ok": false, "error": "payload_too_large" }));
        }
        let body: OtpVerifyBody = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(_) => return json_response(400, &json!({ "ok": false, "error": "invalid_json" })),
        };
        let code = body.code.trim();
        if !is_valid_otp_format(code) {
            return json_response(400, &json!({ "ok": false, "error": "invalid_otp" }));
        }
        let db = env.d1("DB")?;
        let row = db
            .prepare("SELECT code_hash, expires_at, attempts FROM email_otps WHERE user_id = ?1")
            .bind(&[user.id.clone().into()])?
            .first::<OtpRow>(None)
            .await?;
        let Some(otp) = row else {
            return json_response(400, &json!({ "ok": false, "error": "otp_missing" }));
        };
        if (otp.expires_at as u64) <= now_secs() {
            let _ = db
                .prepare("DELETE FROM email_otps WHERE user_id = ?1")
                .bind(&[user.id.into()])?
                .run()
                .await;
            return json_response(400, &json!({ "ok": false, "error": "otp_expired" }));
        }
        let reserved = db
            .prepare("UPDATE email_otps SET attempts = attempts + 1 WHERE user_id = ?1 AND attempts < ?2 AND expires_at > ?3 RETURNING code_hash")
            .bind(&[
                user.id.clone().into(),
                (OTP_MAX_ATTEMPTS as f64).into(),
                (now_secs() as f64).into(),
            ])?
            .first::<serde_json::Value>(None)
            .await?;
        let Some(row) = reserved else {
            let _ = db
                .prepare("DELETE FROM email_otps WHERE user_id = ?1 AND attempts >= ?2")
                .bind(&[user.id.into(), (OTP_MAX_ATTEMPTS as f64).into()])?
                .run()
                .await;
            return json_response(429, &json!({ "ok": false, "error": "otp_locked" }));
        };
        let reserved_hash = row
            .get("code_hash")
            .and_then(|v| v.as_str())
            .unwrap_or(&otp.code_hash);
        let candidate_hash = hash_otp(&user.id, code);
        if !constant_time_eq(&candidate_hash, reserved_hash) {
            let _ = db
                .prepare("DELETE FROM email_otps WHERE user_id = ?1 AND attempts >= ?2")
                .bind(&[user.id.into(), (OTP_MAX_ATTEMPTS as f64).into()])?
                .run()
                .await;
            return json_response(400, &json!({ "ok": false, "error": "otp_incorrect" }));
        }
        db.prepare("UPDATE users SET email_verified = 1 WHERE id = ?1")
            .bind(&[user.id.clone().into()])?
            .run()
            .await?;
        let _ = db
            .prepare("DELETE FROM email_otps WHERE user_id = ?1")
            .bind(&[user.id.clone().into()])?
            .run()
            .await;
        user.email_verified = true;
        json_response(200, &json!({ "ok": true, "user": user.to_json() }))
    }

    async fn handle_providers(env: &Env) -> Result<Response> {
        let google = env.secret("GOOGLE_CLIENT_ID").is_ok()
            && env.secret("GOOGLE_CLIENT_SECRET").is_ok();
        let github = env.secret("GITHUB_CLIENT_ID").is_ok()
            && env.secret("GITHUB_CLIENT_SECRET").is_ok();
        json_response(200, &json!({ "ok": true, "google": google, "github": github }))
    }

    fn redirect_with_cookies(dest: &str, cookies: &[String]) -> Result<Response> {
        // Response::empty keeps headers mutable (worker redirect helper returns immutable headers).
        let mut resp = Response::empty()?.with_status(302);
        let h = resp.headers_mut();
        h.set("Location", dest)?;
        h.set("Cache-Control", "no-store")?;
        for c in cookies {
            h.append("Set-Cookie", c)?;
        }
        apply_security_headers(resp)
    }

    async fn unique_username(env: &Env, seed: &str) -> Result<String> {
        let base = username_from_seed(seed);
        let db = env.d1("DB")?;
        let taken = db
            .prepare("SELECT id FROM users WHERE username = ?1")
            .bind(&[base.clone().into()])?
            .first::<Value>(None)
            .await?;
        if taken.is_none() {
            return Ok(base);
        }
        // Keep generated username strictly 4..=8 alphanumeric chars (`4 + 4 = 8`).
        let short: String = base.chars().take(4).collect();
        let suffix = random_hex(2).map_err(|e| Error::RustError(e.to_string()))?;
        Ok(format!("{short}{suffix}"))
    }

    fn verify_oauth_state(req: &Request) -> Option<String> {
        let url = req.url().ok()?;
        let query_state = url
            .query_pairs()
            .find(|(k, _)| k == "state")
            .map(|(_, v)| v.into_owned())?;
        let cookie_hdr = req.headers().get("Cookie").ok().flatten();
        let cookie_state = extract_cookie(cookie_hdr.as_deref(), OAUTH_STATE_COOKIE)?;
        if !constant_time_eq(&query_state, cookie_state) {
            return None;
        }
        url.query_pairs()
            .find(|(k, _)| k == "code")
            .map(|(_, v)| v.into_owned())
    }

    async fn oauth_error_redirect(req: &Request, env: &Env, origin: &str, code: &str, clear: &[String]) -> Result<Response> {
        let signed_in = current_user(req, env).await.ok().flatten().is_some();
        let page = if signed_in { "profile.html" } else { "auth.html" };
        redirect_with_cookies(&format!("{origin}/{page}?error={code}"), clear)
    }

    async fn upsert_oauth_user(
        req: &Request,
        env: &Env,
        provider: &str,
        ext_id: &str,
        ext_label: &str,
        email: &str,
        full_name: &str,
    ) -> Result<std::result::Result<String, &'static str>> {
        let db = env.d1("DB")?;
        // 1) If already signed in, link provider directly to current account.
        if let Some(u) = current_user(req, env).await? {
            let conflict_sql = if provider == "google" {
                "SELECT id FROM users WHERE google_sub = ?1 AND id != ?2"
            } else {
                "SELECT id FROM users WHERE github_id = ?1 AND id != ?2"
            };
            let conflict = db
                .prepare(conflict_sql)
                .bind(&[ext_id.into(), u.id.clone().into()])?
                .first::<Value>(None)
                .await?;
            if conflict.is_some() {
                let err_code = if provider == "google" {
                    "google_already_linked"
                } else {
                    "github_already_linked"
                };
                return Ok(Err(err_code));
            }
            let sql = if provider == "google" {
                "UPDATE users SET google_sub = ?1, google_email = ?2 WHERE id = ?3"
            } else {
                "UPDATE users SET github_id = ?1, github_login = ?2 WHERE id = ?3"
            };
            db.prepare(sql)
                .bind(&[ext_id.into(), ext_label.into(), u.id.clone().into()])?
                .run()
                .await?;
            return Ok(Ok(u.id));
        }

        // 2) Existing account matched by provider ID.
        let by_provider_sql = if provider == "google" {
            "SELECT id FROM users WHERE google_sub = ?1"
        } else {
            "SELECT id FROM users WHERE github_id = ?1"
        };
        if let Some(row) = db
            .prepare(by_provider_sql)
            .bind(&[ext_id.into()])?
            .first::<Value>(None)
            .await?
        {
            if let Some(id) = row.get("id").and_then(|v| v.as_str()) {
                return Ok(Ok(id.to_string()));
            }
        }

        // 3) Existing account matched by verified email — link provider.
        // If local account was never email-verified, neutralize any attacker-set password/sessions
        // before handing ownership to the verified OAuth identity.
        let norm_email = email.trim().to_ascii_lowercase();
        if let Some(row) = db
            .prepare("SELECT id, email_verified FROM users WHERE email = ?1")
            .bind(&[norm_email.clone().into()])?
            .first::<Value>(None)
            .await?
        {
            if let Some(id) = row.get("id").and_then(|v| v.as_str()) {
                let verified = row
                    .get("email_verified")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0)
                    == 1;
                if !verified {
                    let random_pw = random_hex(24).map_err(|e| Error::RustError(e.to_string()))?;
                    let mut salt = [0u8; 16];
                    getrandom::getrandom(&mut salt).map_err(|e| Error::RustError(e.to_string()))?;
                    let pw_hash = hash_password_with_salt(&random_pw, &salt);
                    let sql = if provider == "google" {
                        "UPDATE users SET google_sub = ?1, google_email = ?2, password_hash = ?3, has_password = 0, email_verified = 1 WHERE id = ?4"
                    } else {
                        "UPDATE users SET github_id = ?1, github_login = ?2, password_hash = ?3, has_password = 0, email_verified = 1 WHERE id = ?4"
                    };
                    let update_stmt = db
                        .prepare(sql)
                        .bind(&[ext_id.into(), ext_label.into(), pw_hash.into(), id.into()])?;
                    let revoke_stmt = db
                        .prepare("DELETE FROM sessions WHERE user_id = ?1")
                        .bind(&[id.into()])?;
                    db.batch(vec![update_stmt, revoke_stmt]).await?;
                } else {
                    let sql = if provider == "google" {
                        "UPDATE users SET google_sub = ?1, google_email = ?2 WHERE id = ?3"
                    } else {
                        "UPDATE users SET github_id = ?1, github_login = ?2 WHERE id = ?3"
                    };
                    db.prepare(sql)
                        .bind(&[ext_id.into(), ext_label.into(), id.into()])?
                        .run()
                        .await?;
                }
                return Ok(Ok(id.to_string()));
            }
        }

        // 4) Create new account with least-privilege role 'user' and unusable random password hash.
        let user_id = random_hex(16).map_err(|e| Error::RustError(e.to_string()))?;
        let username = unique_username(env, ext_label).await?;
        let display_name = normalize_full_name(full_name).unwrap_or_else(|_| username.clone());
        let random_pw = random_hex(24).map_err(|e| Error::RustError(e.to_string()))?;
        let mut salt = [0u8; 16];
        getrandom::getrandom(&mut salt).map_err(|e| Error::RustError(e.to_string()))?;
        let pw_hash = hash_password_with_salt(&random_pw, &salt);
        let insert_sql = if provider == "google" {
            "INSERT INTO users (id, full_name, username, email, password_hash, has_password, email_verified, role, google_sub, google_email, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 0, 1, 'user', ?6, ?7, ?8)"
        } else {
            "INSERT INTO users (id, full_name, username, email, password_hash, has_password, email_verified, role, github_id, github_login, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 0, 1, 'user', ?6, ?7, ?8)"
        };
        db.prepare(insert_sql)
            .bind(&[
                user_id.clone().into(),
                display_name.into(),
                username.into(),
                norm_email.into(),
                pw_hash.into(),
                ext_id.into(),
                ext_label.into(),
                (now_secs() as f64).into(),
            ])?
            .run()
            .await?;
        Ok(Ok(user_id))
    }

    async fn handle_google_start(req: Request, env: &Env) -> Result<Response> {
        let Ok(client_id) = env.secret("GOOGLE_CLIENT_ID") else {
            let origin = req.url()?.origin().ascii_serialization();
            return redirect_with_cookies(&format!("{origin}/auth.html?error=google_not_configured"), &[]);
        };
        if env.secret("GOOGLE_CLIENT_SECRET").is_err() {
            let origin = req.url()?.origin().ascii_serialization();
            return redirect_with_cookies(&format!("{origin}/auth.html?error=google_not_configured"), &[]);
        }
        let origin = req.url()?.origin().ascii_serialization();
        let redirect_uri = format!("{origin}/api/auth/google/callback");
        let state = random_hex(16).map_err(|e| Error::RustError(e.to_string()))?;
        let url = build_google_auth_url(&client_id.to_string(), &redirect_uri, &state);
        redirect_with_cookies(&url, &[oauth_state_set_cookie(&state)])
    }

    async fn handle_google_callback(req: Request, env: &Env) -> Result<Response> {
        let origin = req.url()?.origin().ascii_serialization();
        let clear = [clear_oauth_state_cookie()];
        let Some(code) = verify_oauth_state(&req) else {
            return redirect_with_cookies(&format!("{origin}/auth.html?error=oauth_state_invalid"), &clear);
        };
        let (Ok(client_id), Ok(client_secret)) = (
            env.secret("GOOGLE_CLIENT_ID"),
            env.secret("GOOGLE_CLIENT_SECRET"),
        ) else {
            return redirect_with_cookies(&format!("{origin}/auth.html?error=google_not_configured"), &clear);
        };
        let redirect_uri = format!("{origin}/api/auth/google/callback");
        let form_body = format!(
            "code={}&client_id={}&client_secret={}&redirect_uri={}&grant_type=authorization_code",
            url_encode(&code),
            url_encode(&client_id.to_string()),
            url_encode(&client_secret.to_string()),
            url_encode(&redirect_uri),
        );
        let mut init = RequestInit::new();
        init.with_method(Method::Post);
        init.with_body(Some(form_body.into()));
        let headers = Headers::new();
        headers.set("Content-Type", "application/x-www-form-urlencoded")?;
        init.with_headers(headers);
        let token_req = Request::new_with_init("https://oauth2.googleapis.com/token", &init)?;
        let mut token_resp = Fetch::Request(token_req).send().await?;
        let token_json: Value = token_resp.json().await.unwrap_or_default();
        let Some(access_token) = token_json.get("access_token").and_then(|v| v.as_str()) else {
            return redirect_with_cookies(&format!("{origin}/auth.html?error=google_token_failed"), &clear);
        };

        let mut info_init = RequestInit::new();
        info_init.with_method(Method::Get);
        let info_headers = Headers::new();
        info_headers.set("Authorization", &format!("Bearer {access_token}"))?;
        info_init.with_headers(info_headers);
        let info_req = Request::new_with_init("https://openidconnect.googleapis.com/v1/userinfo", &info_init)?;
        let mut info_resp = Fetch::Request(info_req).send().await?;
        let info: Value = info_resp.json().await.unwrap_or_default();
        let Some(sub) = info.get("sub").and_then(|v| v.as_str()) else {
            return redirect_with_cookies(&format!("{origin}/auth.html?error=google_profile_failed"), &clear);
        };
        let Some(email) = info.get("email").and_then(|v| v.as_str()) else {
            return redirect_with_cookies(&format!("{origin}/auth.html?error=google_email_missing"), &clear);
        };
        if info.get("email_verified").and_then(|v| v.as_bool()) != Some(true) {
            return redirect_with_cookies(&format!("{origin}/auth.html?error=google_email_unverified"), &clear);
        }
        let name = info.get("name").and_then(|v| v.as_str()).unwrap_or(email);

        let user_id = match upsert_oauth_user(&req, env, "google", sub, email, email, name).await? {
            Ok(id) => id,
            Err(err_code) => return oauth_error_redirect(&req, env, &origin, err_code, &clear).await,
        };
        let session_token = create_session(env, &user_id).await?;
        redirect_with_cookies(
            &format!("{origin}/profile.html"),
            &[clear_oauth_state_cookie(), session_set_cookie(&session_token, SESSION_TTL_SECS)],
        )
    }

    async fn handle_github_start(req: Request, env: &Env) -> Result<Response> {
        let Ok(client_id) = env.secret("GITHUB_CLIENT_ID") else {
            let origin = req.url()?.origin().ascii_serialization();
            return redirect_with_cookies(&format!("{origin}/auth.html?error=github_not_configured"), &[]);
        };
        if env.secret("GITHUB_CLIENT_SECRET").is_err() {
            let origin = req.url()?.origin().ascii_serialization();
            return redirect_with_cookies(&format!("{origin}/auth.html?error=github_not_configured"), &[]);
        }
        let origin = req.url()?.origin().ascii_serialization();
        let redirect_uri = format!("{origin}/api/auth/github/callback");
        let state = random_hex(16).map_err(|e| Error::RustError(e.to_string()))?;
        let url = build_github_auth_url(&client_id.to_string(), &redirect_uri, &state);
        redirect_with_cookies(&url, &[oauth_state_set_cookie(&state)])
    }

    async fn handle_github_callback(req: Request, env: &Env) -> Result<Response> {
        let origin = req.url()?.origin().ascii_serialization();
        let clear = [clear_oauth_state_cookie()];
        let Some(code) = verify_oauth_state(&req) else {
            return redirect_with_cookies(&format!("{origin}/auth.html?error=oauth_state_invalid"), &clear);
        };
        let (Ok(client_id), Ok(client_secret)) = (
            env.secret("GITHUB_CLIENT_ID"),
            env.secret("GITHUB_CLIENT_SECRET"),
        ) else {
            return redirect_with_cookies(&format!("{origin}/auth.html?error=github_not_configured"), &clear);
        };
        let redirect_uri = format!("{origin}/api/auth/github/callback");
        let payload = serde_json::to_string(&json!({
            "client_id": client_id.to_string(),
            "client_secret": client_secret.to_string(),
            "code": code,
            "redirect_uri": redirect_uri,
        }))?;
        let mut init = RequestInit::new();
        init.with_method(Method::Post);
        init.with_body(Some(payload.into()));
        let headers = Headers::new();
        headers.set("Content-Type", "application/json")?;
        headers.set("Accept", "application/json")?;
        headers.set("User-Agent", "sifony-web")?;
        init.with_headers(headers);
        let token_req = Request::new_with_init("https://github.com/login/oauth/access_token", &init)?;
        let mut token_resp = Fetch::Request(token_req).send().await?;
        let token_json: Value = token_resp.json().await.unwrap_or_default();
        let Some(access_token) = token_json.get("access_token").and_then(|v| v.as_str()) else {
            return redirect_with_cookies(&format!("{origin}/auth.html?error=github_token_failed"), &clear);
        };

        let gh_headers = Headers::new();
        gh_headers.set("Authorization", &format!("Bearer {access_token}"))?;
        gh_headers.set("Accept", "application/vnd.github+json")?;
        gh_headers.set("User-Agent", "sifony-web")?;
        let mut user_init = RequestInit::new();
        user_init.with_method(Method::Get);
        user_init.with_headers(gh_headers.clone());
        let user_req = Request::new_with_init("https://api.github.com/user", &user_init)?;
        let mut user_resp = Fetch::Request(user_req).send().await?;
        let gh_user: Value = user_resp.json().await.unwrap_or_default();
        let Some(gh_id) = gh_user.get("id").and_then(|v| v.as_u64()).map(|n| n.to_string()) else {
            return redirect_with_cookies(&format!("{origin}/auth.html?error=github_profile_failed"), &clear);
        };
        let gh_login = gh_user.get("login").and_then(|v| v.as_str()).unwrap_or("github_user");
        let gh_name = gh_user.get("name").and_then(|v| v.as_str()).unwrap_or(gh_login);
        // Always require primary + verified email from /user/emails (never trust unverified /user.email).
        let mut gh_email = String::new();
        let mut em_init = RequestInit::new();
        em_init.with_method(Method::Get);
        em_init.with_headers(gh_headers);
        let em_req = Request::new_with_init("https://api.github.com/user/emails", &em_init)?;
        if let Ok(mut em_resp) = Fetch::Request(em_req).send().await {
            if let Ok(emails) = em_resp.json::<Vec<Value>>().await {
                if let Some(found) = emails
                    .iter()
                    .find(|e| {
                        e.get("primary").and_then(|v| v.as_bool()) == Some(true)
                            && e.get("verified").and_then(|v| v.as_bool()) == Some(true)
                    })
                    .and_then(|e| e.get("email").and_then(|v| v.as_str()))
                {
                    gh_email = found.to_string();
                }
            }
        }
        if gh_email.is_empty() {
            gh_email = format!("{gh_id}+{gh_login}@users.noreply.github.com");
        }

        let user_id = match upsert_oauth_user(&req, env, "github", &gh_id, gh_login, &gh_email, gh_name).await? {
            Ok(id) => id,
            Err(err_code) => return oauth_error_redirect(&req, env, &origin, err_code, &clear).await,
        };
        let session_token = create_session(env, &user_id).await?;
        redirect_with_cookies(
            &format!("{origin}/profile.html"),
            &[clear_oauth_state_cookie(), session_set_cookie(&session_token, SESSION_TTL_SECS)],
        )
    }

    async fn handle_stats(req: Request, env: &Env) -> Result<Response> {
        if !is_stats_authorized(&req, env).await? {
            return json_response(403, &json!({ "ok": false, "error": "admin_required" }));
        }

        let url = req.url()?;
        let days = parse_days_param(
            url.query_pairs()
                .find(|(k, _)| k == "days")
                .map(|(_, v)| v.into_owned())
                .as_deref(),
        );
        let since_secs = now_secs().saturating_sub((days as u64).saturating_sub(1) * 86_400);
        let since = unix_secs_to_date(since_secs);

        let db = env.d1("DB")?;
        let res = db
            .prepare(
                "SELECT day, component, version, os, event, error_type, count
                 FROM events_daily
                 WHERE day >= ?1
                 ORDER BY day DESC
                 LIMIT 10000",
            )
            .bind(&[since.clone().into()])?
            .all()
            .await?;

        let rows: Vec<Row> = res.results()?;
        let mut page_views = 0u64;
        let mut downloads = 0u64;
        let mut ok_count = 0u64;
        let mut err_count = 0u64;
        let mut by_component = serde_json::Map::new();
        let mut by_event = serde_json::Map::new();
        let mut by_error = serde_json::Map::new();
        let mut daily = serde_json::Map::new();
        let mut daily_errors = serde_json::Map::new();

        for r in &rows {
            if r.event == "page_view" {
                page_views += r.count;
            } else if r.event == "download" {
                downloads += r.count;
            }
            let is_err = r.event.ends_with("_err")
                || r.event.ends_with("_miss")
                || r.event == "error"
                || r.event == "crash";
            if r.event.ends_with("_ok") || r.event.ends_with("_hit") {
                ok_count += r.count;
            } else if is_err {
                err_count += r.count;
                let de_entry = daily_errors.entry(r.day.clone()).or_insert_with(|| json!(0));
                *de_entry = json!(de_entry.as_u64().unwrap_or(0) + r.count);
            }

            let comp_entry = by_component
                .entry(r.component.clone())
                .or_insert_with(|| json!(0));
            *comp_entry = json!(comp_entry.as_u64().unwrap_or(0) + r.count);

            let ev_entry = by_event.entry(r.event.clone()).or_insert_with(|| json!(0));
            *ev_entry = json!(ev_entry.as_u64().unwrap_or(0) + r.count);

            let day_entry = daily.entry(r.day.clone()).or_insert_with(|| json!(0));
            *day_entry = json!(day_entry.as_u64().unwrap_or(0) + r.count);

            if !r.error_type.is_empty() {
                let key = format!("{}:{}:{}", r.component, r.version, r.error_type);
                let err_entry = by_error.entry(key).or_insert_with(|| json!(0));
                *err_entry = json!(err_entry.as_u64().unwrap_or(0) + r.count);
            }
        }

        let outcome_total = ok_count + err_count;
        let success_rate = if outcome_total > 0 {
            ((ok_count as f64 / outcome_total as f64) * 10_000.0).round() / 100.0
        } else {
            0.0
        };

        json_response(
            200,
            &json!({
                "ok": true,
                "days": days,
                "since": since,
                "page_views": page_views,
                "downloads": downloads,
                "outcomes": {
                    "ok": ok_count,
                    "err": err_count,
                    "success_rate": success_rate
                },
                "by_component": by_component,
                "by_event": by_event,
                "errors": by_error,
                "daily": daily,
                "daily_errors": daily_errors
            }),
        )
    }

    async fn handle_download(target: &str, env: &Env) -> Result<Response> {
        let repo = env
            .var("GITHUB_REPO")
            .map(|v| v.to_string())
            .unwrap_or_else(|_| "oldtechnologies/sifony".to_string());
        let Some((dest, label)) = download_target_url(target, &repo) else {
            return json_response(404, &json!({ "ok": false, "error": "unknown_target" }));
        };
        let ev = NormalizedEvent {
            component: "web".to_string(),
            version: "web".to_string(),
            os: "web".to_string(),
            event: "download".to_string(),
            error_type: label.to_string(),
            count: 1,
        };
        let _ = record_daily(env, &ev).await;
        redirect_with_cookies(&dest, &[])
    }

    fn is_beta_env(env: &Env) -> bool {
        env.var("ENVIRONMENT")
            .map(|v| v.to_string().eq_ignore_ascii_case("beta"))
            .unwrap_or(false)
    }

    fn is_beta_public_path(path: &str) -> bool {
        matches!(
            path,
            "/api/health"
                | "/auth.html"
                | "/auth"
                | "/styles.css"
                | "/app.js"
                | "/favicon.ico"
                | "/favicon-16x16.png"
                | "/favicon-32x32.png"
                | "/favicon-48x48.png"
                | "/icon-192.png"
                | "/icon-512.png"
                | "/apple-touch-icon.png"
        ) || path.starts_with("/api/auth/")
            || path.starts_with("/assets/")
    }

    fn is_beta_allowed_role(role: &str) -> bool {
        matches!(role, "admin" | "dev" | "qa")
    }

    #[event(fetch)]
    pub async fn main(req: Request, env: Env, _ctx: Context) -> Result<Response> {
        let path = req.path();
        let method = req.method();

        // Beta environment restricts all pages and APIs to logged-in QA / DEV / ADMIN accounts.
        if is_beta_env(&env) && !is_beta_public_path(&path) {
            let user = current_user(&req, &env).await?;
            let is_api = path.starts_with("/api/") || path.starts_with("/download/");
            match user {
                Some(u) if is_beta_allowed_role(&u.role) => {}
                Some(_) => {
                    return if is_api {
                        json_response(403, &json!({ "error": "Beta access requires QA, DEV, or ADMIN role." }))
                    } else {
                        Response::error("Forbidden: beta access requires QA, DEV, or ADMIN role.", 403)
                    };
                }
                None => {
                    return if is_api {
                        json_response(401, &json!({ "error": "Authentication required for beta environment." }))
                    } else {
                        redirect_with_cookies("/auth.html", &[])
                    };
                }
            }
        }

        match (method, path.as_str()) {
            (Method::Get, "/api/health") => {
                return json_response(200, &json!({ "ok": true, "service": "sifony" }));
            }
            (Method::Post, "/api/event") => {
                if !check_rate_limit(&req, "event", 60) {
                    return too_many_requests();
                }
                return handle_event(req, &env).await;
            }
            (Method::Get, "/api/stats") => return handle_stats(req, &env).await,
            (Method::Post, "/api/auth/signup") => {
                if !check_rate_limit(&req, "auth_signup", 5) {
                    return too_many_requests();
                }
                return handle_signup(req, &env).await;
            }
            (Method::Post, "/api/auth/login") => {
                if !check_rate_limit(&req, "auth_login", 10) {
                    return too_many_requests();
                }
                return handle_login(req, &env).await;
            }
            (Method::Post, "/api/auth/logout") => {
                if !is_same_origin(&req) {
                    return json_response(403, &json!({ "ok": false, "error": "csrf_blocked" }));
                }
                return handle_logout(req, &env).await;
            }
            (Method::Get, "/api/auth/me") => return handle_me(req, &env).await,
            (Method::Post, "/api/auth/profile") => {
                if !is_same_origin(&req) {
                    return json_response(403, &json!({ "ok": false, "error": "csrf_blocked" }));
                }
                return handle_profile_update(req, &env).await;
            }
            (Method::Post, "/api/auth/password") => {
                if !is_same_origin(&req) {
                    return json_response(403, &json!({ "ok": false, "error": "csrf_blocked" }));
                }
                if !check_rate_limit(&req, "auth_pw", 10) {
                    return too_many_requests();
                }
                return handle_password_change(req, &env).await;
            }
            (Method::Get, "/api/auth/sessions") => return handle_sessions_list(req, &env).await,
            (Method::Post, "/api/auth/sessions/revoke") => {
                if !is_same_origin(&req) {
                    return json_response(403, &json!({ "ok": false, "error": "csrf_blocked" }));
                }
                return handle_sessions_revoke(req, &env).await;
            }
            (Method::Get, "/api/auth/export") => return handle_account_export(req, &env).await,
            (Method::Post, "/api/auth/delete") => {
                if !is_same_origin(&req) {
                    return json_response(403, &json!({ "ok": false, "error": "csrf_blocked" }));
                }
                return handle_account_delete(req, &env).await;
            }
            (Method::Post, "/api/auth/disconnect") => {
                if !is_same_origin(&req) {
                    return json_response(403, &json!({ "ok": false, "error": "csrf_blocked" }));
                }
                return handle_provider_disconnect(req, &env).await;
            }
            (Method::Post, "/api/auth/otp/send") => {
                if !is_same_origin(&req) {
                    return json_response(403, &json!({ "ok": false, "error": "csrf_blocked" }));
                }
                if !check_rate_limit(&req, "otp_send", 3) {
                    return too_many_requests();
                }
                return handle_otp_send(req, &env).await;
            }
            (Method::Post, "/api/auth/otp/verify") => {
                if !is_same_origin(&req) {
                    return json_response(403, &json!({ "ok": false, "error": "csrf_blocked" }));
                }
                if !check_rate_limit(&req, "otp_verify", 5) {
                    return too_many_requests();
                }
                return handle_otp_verify(req, &env).await;
            }
            (Method::Get, "/api/auth/providers") => return handle_providers(&env).await,
            (Method::Get, "/api/auth/google/start") => return handle_google_start(req, &env).await,
            (Method::Get, "/api/auth/google/callback") => return handle_google_callback(req, &env).await,
            (Method::Get, "/api/auth/github/start") => return handle_github_start(req, &env).await,
            (Method::Get, "/api/auth/github/callback") => return handle_github_callback(req, &env).await,
            (Method::Get, "/dashboard.html" | "/dashboard" | "/dashboard/") => {
                let is_admin = matches!(current_user(&req, &env).await?, Some(u) if u.role == "admin");
                if !is_admin {
                    let origin = req.url()?.origin().ascii_serialization();
                    let dest = format!("{origin}/auth.html?next=/dashboard.html");
                    return redirect_with_cookies(&dest, &[]);
                }
            }
            (Method::Get, p) if p.starts_with("/download/") => {
                if let Some(target) = p.strip_prefix("/download/") {
                    return handle_download(target, &env).await;
                }
            }
            _ => {}
        }

        let assets = env.assets("ASSETS")?;
        // Edge asset responses can have immutable headers; public/_headers sets security headers.
        let resp = assets.fetch_request(req).await?;
        Ok(resp)
    }
}
