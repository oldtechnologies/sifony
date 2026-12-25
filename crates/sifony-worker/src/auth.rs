//! Pure authentication, password hashing, and session cookie helpers.
//!
//! Uses PBKDF2-HMAC-SHA256 (100,000 iterations) with a 16-byte random salt and
//! stores only SHA-256 hashes of opaque session tokens. Runs natively in unit
//! tests without `worker` / WASM dependencies.

use crate::telemetry::constant_time_eq;
use hmac::Hmac;
use pbkdf2::pbkdf2;
use sha2::{Digest, Sha256};

/// Email OTP lifetime (10 minutes) and max failed verification attempts.
pub const OTP_TTL_SECS: u64 = 600;
pub const OTP_MAX_ATTEMPTS: u32 = 5;

/// OAuth CSRF state cookie name & lifetime (10 minutes).
pub const OAUTH_STATE_COOKIE: &str = "sifony_oauth_state";
pub const OAUTH_STATE_TTL_SECS: u64 = 600;

/// Session cookie name.
pub const SESSION_COOKIE: &str = "sifony_session";

/// Session lifetime in seconds (7 days).
pub const SESSION_TTL_SECS: u64 = 7 * 24 * 60 * 60;

/// PBKDF2-HMAC-SHA256 iteration count (OWASP baseline for Workers CPU budget).
const PBKDF2_ITERS: u32 = 100_000;

/// Maximum email, full name, and username bounds.
pub const MAX_EMAIL_LEN: usize = 254;
pub const MIN_FULL_NAME_LEN: usize = 2;
pub const MAX_FULL_NAME_LEN: usize = 80;
pub const MIN_USERNAME_LEN: usize = 4;
pub const MAX_USERNAME_LEN: usize = 8;

/// Reserved usernames that cannot be registered by public users.
pub const RESERVED_USERNAMES: &[&str] = &[
    "admin",
    "user",
    "sifony",
    "developer",
    "root",
    "support",
    "system",
    "api",
    "security",
];

/// Minimum and maximum password length accepted.
pub const MIN_PASSWORD_LEN: usize = 6;
pub const MAX_PASSWORD_LEN: usize = 18;

/// Allowed special characters inside passwords.
pub const ALLOWED_PASSWORD_SYMBOLS: &str = "!@#$*_-";

/// Common disposable / temporary email domains blocked at signup (server-side).
pub const DISPOSABLE_EMAIL_DOMAINS: &[&str] = &[
    "10minutemail.com",
    "10minutemail.net",
    "dispostable.com",
    "fakeinbox.com",
    "getairmail.com",
    "guerrillamail.biz",
    "guerrillamail.com",
    "guerrillamail.de",
    "guerrillamail.info",
    "guerrillamail.net",
    "guerrillamail.org",
    "maildrop.cc",
    "mailinator.com",
    "mailinator.net",
    "mailnesia.com",
    "mintemail.com",
    "mohmal.com",
    "sharklasers.com",
    "temp-mail.io",
    "temp-mail.org",
    "tempail.com",
    "tempmail.com",
    "tempmail.net",
    "throwawaymail.com",
    "trashmail.com",
    "trashmail.net",
    "yopmail.com",
    "yopmail.fr",
    "yopmail.net",
];

/// Return true if the email domain (or any parent domain) is a known disposable provider.
pub fn is_disposable_email_domain(domain: &str) -> bool {
    let lower = domain.trim().to_ascii_lowercase();
    DISPOSABLE_EMAIL_DOMAINS
        .iter()
        .any(|d| lower == *d || lower.ends_with(&format!(".{d}")))
}

/// Normalized auth validation errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthValidationError {
    InvalidFullName,
    InvalidUsername,
    ReservedUsername,
    InvalidEmail,
    DisposableEmail,
    PasswordTooShort,
    PasswordTooLong,
    PasswordTooWeak,
    PasswordInvalidChar,
}

impl AuthValidationError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InvalidFullName => "invalid_full_name",
            Self::InvalidUsername => "invalid_username",
            Self::ReservedUsername => "username_reserved",
            Self::InvalidEmail => "invalid_email",
            Self::DisposableEmail => "disposable_email",
            Self::PasswordTooShort => "password_too_short",
            Self::PasswordTooLong => "password_too_long",
            Self::PasswordTooWeak => "password_too_weak",
            Self::PasswordInvalidChar => "password_invalid_char",
        }
    }
}

/// Normalize and validate a user's full name (trimmed, 2..=80 chars, no control chars).
pub fn normalize_full_name(raw: &str) -> Result<String, AuthValidationError> {
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let len = name.chars().count();
    if !(MIN_FULL_NAME_LEN..=MAX_FULL_NAME_LEN).contains(&len)
        || name.chars().any(|c| c.is_control())
    {
        return Err(AuthValidationError::InvalidFullName);
    }
    Ok(name)
}

/// Normalize and validate a username (alphanumeric only `[a-z0-9]`, 4..=8 chars, not reserved).
pub fn normalize_username(raw: &str) -> Result<String, AuthValidationError> {
    let username = raw.trim().to_ascii_lowercase();
    if RESERVED_USERNAMES.contains(&username.as_str()) {
        return Err(AuthValidationError::ReservedUsername);
    }
    let len = username.len();
    if !(MIN_USERNAME_LEN..=MAX_USERNAME_LEN).contains(&len) {
        return Err(AuthValidationError::InvalidUsername);
    }
    if !username.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(AuthValidationError::InvalidUsername);
    }
    Ok(username)
}

/// Normalize and validate an email address.
pub fn normalize_email(raw: &str) -> Result<String, AuthValidationError> {
    let email = raw.trim().to_ascii_lowercase();
    if email.is_empty() || email.len() > MAX_EMAIL_LEN || email.contains(char::is_whitespace) {
        return Err(AuthValidationError::InvalidEmail);
    }
    let Some((local, domain)) = email.split_once('@') else {
        return Err(AuthValidationError::InvalidEmail);
    };
    if local.is_empty()
        || domain.is_empty()
        || domain.contains('@')
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
    {
        return Err(AuthValidationError::InvalidEmail);
    }
    if is_disposable_email_domain(domain) {
        return Err(AuthValidationError::DisposableEmail);
    }
    Ok(email)
}

/// Validate raw password length (6..=18), allowed chars (`[A-Za-z0-9!@#$*_-]`), and letter + digit.
pub fn validate_password(raw: &str) -> Result<(), AuthValidationError> {
    let len = raw.chars().count();
    if len < MIN_PASSWORD_LEN {
        return Err(AuthValidationError::PasswordTooShort);
    }
    if len > MAX_PASSWORD_LEN {
        return Err(AuthValidationError::PasswordTooLong);
    }
    if !raw
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || ALLOWED_PASSWORD_SYMBOLS.contains(c))
    {
        return Err(AuthValidationError::PasswordInvalidChar);
    }
    let has_letter = raw.chars().any(|c| c.is_ascii_alphabetic());
    let has_digit = raw.chars().any(|c| c.is_ascii_digit());
    if !has_letter || !has_digit {
        return Err(AuthValidationError::PasswordTooWeak);
    }
    Ok(())
}

/// Compute lowercase hex SHA-256 digest of input bytes.
pub fn sha256_hex(input: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input);
    hex::encode(hasher.finalize())
}

/// Hash a password with a caller-supplied 16-byte salt using PBKDF2-HMAC-SHA256.
/// Format: `pbkdf2_sha256$<iters>$<salt_hex>$<hash_hex>`.
pub fn hash_password_with_salt(password: &str, salt: &[u8]) -> String {
    let mut out = [0u8; 32];
    let _ = pbkdf2::<Hmac<Sha256>>(password.as_bytes(), salt, PBKDF2_ITERS, &mut out);
    format!(
        "pbkdf2_sha256${PBKDF2_ITERS}${}${}",
        hex::encode(salt),
        hex::encode(out)
    )
}

/// Verify a password against a stored `pbkdf2_sha256$<iters>$<salt>$<hash>` string.
pub fn verify_password(password: &str, stored: &str) -> bool {
    let mut parts = stored.split('$');
    let Some("pbkdf2_sha256") = parts.next() else {
        return false;
    };
    let Some(iters_str) = parts.next() else {
        return false;
    };
    let Some(salt_hex) = parts.next() else {
        return false;
    };
    let Some(expected_hex) = parts.next() else {
        return false;
    };
    if parts.next().is_some() {
        return false;
    }
    let Ok(iters) = iters_str.parse::<u32>() else {
        return false;
    };
    if iters == 0 || iters > 1_000_000 {
        return false;
    }
    let Ok(salt) = hex::decode(salt_hex) else {
        return false;
    };
    let mut out = [0u8; 32];
    if pbkdf2::<Hmac<Sha256>>(password.as_bytes(), &salt, iters, &mut out).is_err() {
        return false;
    }
    constant_time_eq(&hex::encode(out), expected_hex)
}

/// Generate a cryptographically random 6-digit numeric OTP code (`100000..=999999`).
pub fn generate_otp_code() -> Result<String, getrandom::Error> {
    let mut buf = [0u8; 4];
    getrandom::getrandom(&mut buf)?;
    let num = u32::from_le_bytes(buf) % 900_000 + 100_000;
    Ok(num.to_string())
}

/// Hash a 6-digit OTP bound to the owning `user_id`.
pub fn hash_otp(user_id: &str, code: &str) -> String {
    sha256_hex(format!("{user_id}:{code}").as_bytes())
}

/// Return true if input is strictly 6 ASCII digits.
pub fn is_valid_otp_format(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.len() == 6 && trimmed.chars().all(|c| c.is_ascii_digit())
}

/// Generate a cryptographically random lowercase hex string of `n_bytes`.
pub fn random_hex(n_bytes: usize) -> Result<String, getrandom::Error> {
    let mut buf = vec![0u8; n_bytes];
    getrandom::getrandom(&mut buf)?;
    Ok(hex::encode(buf))
}

/// Extract a named cookie value from an HTTP `Cookie` header.
pub fn extract_cookie<'a>(cookie_header: Option<&'a str>, name: &str) -> Option<&'a str> {
    let header = cookie_header?;
    for part in header.split(';') {
        let Some((k, v)) = part.trim().split_once('=') else {
            continue;
        };
        if k.trim() == name {
            let val = v.trim();
            if !val.is_empty() {
                return Some(val);
            }
        }
    }
    None
}

/// Build a hardened `Set-Cookie` header value for the session cookie.
pub fn session_set_cookie(token: &str, max_age_secs: u64) -> String {
    format!(
        "{SESSION_COOKIE}={token}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age={max_age_secs}"
    )
}

/// Build a clearing `Set-Cookie` header value for logout.
pub fn clear_session_cookie() -> String {
    format!("{SESSION_COOKIE}=; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=0")
}

/// Build an `HttpOnly` cookie holding the OAuth CSRF state token.
pub fn oauth_state_set_cookie(state: &str) -> String {
    format!(
        "{OAUTH_STATE_COOKIE}={state}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age={OAUTH_STATE_TTL_SECS}"
    )
}

/// Clear the OAuth CSRF state cookie after callback handling.
pub fn clear_oauth_state_cookie() -> String {
    format!("{OAUTH_STATE_COOKIE}=; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=0")
}

/// Percent-encode a string for URL query parameters (RFC 3986 unreserved kept).
pub fn url_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Build Google OAuth 2.0 authorization URL.
pub fn build_google_auth_url(client_id: &str, redirect_uri: &str, state: &str) -> String {
    format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&state={}&prompt=select_account",
        url_encode(client_id),
        url_encode(redirect_uri),
        url_encode("openid email profile"),
        url_encode(state),
    )
}

/// Build GitHub OAuth 2.0 authorization URL.
pub fn build_github_auth_url(client_id: &str, redirect_uri: &str, state: &str) -> String {
    format!(
        "https://github.com/login/oauth/authorize?client_id={}&redirect_uri={}&scope={}&state={}",
        url_encode(client_id),
        url_encode(redirect_uri),
        url_encode("read:user user:email"),
        url_encode(state),
    )
}

/// Derive a valid base username (alphanumeric only `[a-z0-9]`, 4..=8 chars, non-reserved).
pub fn username_from_seed(seed: &str) -> String {
    let base: String = seed
        .split('@')
        .next()
        .unwrap_or(seed)
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(MAX_USERNAME_LEN)
        .collect();
    if base.len() >= MIN_USERNAME_LEN && !RESERVED_USERNAMES.contains(&base.as_str()) {
        base
    } else {
        "member".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_and_normalizes_email() {
        assert_eq!(
            normalize_email("  Alice@Example.COM ").unwrap(),
            "alice@example.com"
        );
        assert_eq!(normalize_email("no-at"), Err(AuthValidationError::InvalidEmail));
        assert_eq!(
            normalize_email("a@nodot"),
            Err(AuthValidationError::InvalidEmail)
        );
        assert_eq!(
            normalize_email("a b@example.com"),
            Err(AuthValidationError::InvalidEmail)
        );
        assert_eq!(
            normalize_email("a@.example.com"),
            Err(AuthValidationError::InvalidEmail)
        );
    }

    #[test]
    fn generates_and_hashes_otp() {
        let code = generate_otp_code().expect("otp");
        assert!(is_valid_otp_format(&code));
        assert!(!is_valid_otp_format("12345"));
        assert!(!is_valid_otp_format("12345a"));
        assert_eq!(hash_otp("u1", &code), hash_otp("u1", &code));
        assert_ne!(hash_otp("u1", &code), hash_otp("u2", &code));
    }

    #[test]
    fn blocks_disposable_emails() {
        assert!(is_disposable_email_domain("mailinator.com"));
        assert!(is_disposable_email_domain("sub.yopmail.com"));
        assert!(!is_disposable_email_domain("gmail.com"));
        assert!(!is_disposable_email_domain("oldtechnologies.com"));
        assert_eq!(
            normalize_email("test@10minutemail.com"),
            Err(AuthValidationError::DisposableEmail)
        );
        assert_eq!(
            normalize_email("bot@sub.guerrillamail.com"),
            Err(AuthValidationError::DisposableEmail)
        );
    }

    #[test]
    fn worker_never_uses_immutable_response_redirect() {
        let src = include_str!("lib.rs");
        assert!(
            !src.contains("Response::redirect("),
            "Use redirect_with_cookies() (Response::empty + 302) instead of Response::redirect()"
        );
    }

    #[test]
    fn validates_full_name_and_username() {
        assert_eq!(normalize_full_name("  Ada   Lovelace ").unwrap(), "Ada Lovelace");
        assert_eq!(normalize_full_name("A"), Err(AuthValidationError::InvalidFullName));
        assert_eq!(normalize_username("  Alice01 ").unwrap(), "alice01");
        assert_eq!(normalize_username("abc"), Err(AuthValidationError::InvalidUsername));
        assert_eq!(normalize_username("toolong99"), Err(AuthValidationError::InvalidUsername));
        assert_eq!(normalize_username("ada_01"), Err(AuthValidationError::InvalidUsername));
        assert_eq!(normalize_username("ada-01"), Err(AuthValidationError::InvalidUsername));
        assert_eq!(normalize_username("bad name"), Err(AuthValidationError::InvalidUsername));
        for reserved in ["admin", "user", "sifony", "developer"] {
            assert_eq!(
                normalize_username(reserved),
                Err(AuthValidationError::ReservedUsername)
            );
        }
    }

    #[test]
    fn validates_password_bounds() {
        assert_eq!(validate_password("ab12!"), Err(AuthValidationError::PasswordTooShort));
        assert_eq!(validate_password("onlyletters"), Err(AuthValidationError::PasswordTooWeak));
        assert_eq!(validate_password("12345678"), Err(AuthValidationError::PasswordTooWeak));
        assert_eq!(validate_password("bad pass1"), Err(AuthValidationError::PasswordInvalidChar));
        assert_eq!(validate_password("bad(pass)1"), Err(AuthValidationError::PasswordInvalidChar));
        assert!(validate_password("Pass!1").is_ok());
        assert!(validate_password("Good_Pass#2026").is_ok());
        assert_eq!(
            validate_password(&"a1".repeat(10)),
            Err(AuthValidationError::PasswordTooLong)
        );
    }

    #[test]
    fn hashes_and_verifies_password() {
        let mut salt = [0u8; 16];
        getrandom::getrandom(&mut salt).expect("random salt");
        let candidate = random_hex(8).expect("random password");
        let other = random_hex(8).expect("random wrong password");
        let hash = hash_password_with_salt(&candidate, &salt);
        assert!(hash.starts_with("pbkdf2_sha256$100000$"));
        assert!(verify_password(&candidate, &hash));
        assert!(!verify_password(&other, &hash));
        assert!(!verify_password(&candidate, "bad-format"));
    }

    #[test]
    fn extracts_session_cookie() {
        let hdr = "theme=dark; sifony_session=tok123; foo=bar";
        assert_eq!(extract_cookie(Some(hdr), SESSION_COOKIE), Some("tok123"));
        assert_eq!(extract_cookie(Some("other=1"), SESSION_COOKIE), None);
        assert_eq!(extract_cookie(None, SESSION_COOKIE), None);
    }

    #[test]
    fn cookie_flags_are_hardened() {
        let c = session_set_cookie("abc", 3600);
        assert!(c.contains("HttpOnly"));
        assert!(c.contains("Secure"));
        assert!(c.contains("SameSite=Lax"));
        assert!(c.contains("Max-Age=3600"));
        assert!(clear_session_cookie().contains("Max-Age=0"));
        let sc = oauth_state_set_cookie("st123");
        assert!(sc.contains("sifony_oauth_state=st123"));
        assert!(sc.contains("HttpOnly"));
    }

    #[test]
    fn builds_oauth_urls_and_username_seed() {
        let g = build_google_auth_url("cid", "https://sifony.example/api/auth/google/callback", "s1");
        assert!(g.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
        assert!(g.contains("state=s1"));
        assert!(g.contains("redirect_uri=https%3A%2F%2Fsifony.example"));
        let gh = build_github_auth_url("cid", "https://sifony.example/api/auth/github/callback", "s2");
        assert!(gh.starts_with("https://github.com/login/oauth/authorize?"));
        assert!(gh.contains("state=s2"));
        assert_eq!(username_from_seed("Ada.Lovelace@example.com"), "adalovel");
        assert_eq!(username_from_seed("admin@example.com"), "member");
        assert_eq!(username_from_seed("_x"), "member");
    }
}
