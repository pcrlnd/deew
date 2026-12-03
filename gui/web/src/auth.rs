//! Password hashing, credential checks and in-memory login sessions.

use crate::config::Credentials;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;

pub const COOKIE_NAME: &str = "deew_session";
const DAY: u64 = 24 * 3600;
/// Default login lifetime ("remember" missing or unknown).
pub const SESSION_LIFETIME: Duration = Duration::from_secs(7 * DAY);

/// Maps the login `remember` choice to (server-side lifetime, cookie Max-Age
/// in seconds). `session` is a browser-session cookie (no Max-Age) whose
/// server-side lifetime is bounded to one day. Missing/unknown means `7d`.
pub fn remember_lifetime(value: Option<&str>) -> (Duration, Option<u64>) {
    let days = match value {
        Some("session") => return (Duration::from_secs(DAY), None),
        Some("1d") => 1,
        Some("30d") => 30,
        _ => 7,
    };
    (Duration::from_secs(days * DAY), Some(days * DAY))
}

/// The `Set-Cookie` value for a session token. `max_age` None = session cookie.
pub fn session_cookie(token: &str, max_age: Option<u64>, secure: bool) -> String {
    let mut cookie = format!("{COOKIE_NAME}={token}; HttpOnly; SameSite=Strict; Path=/");
    if let Some(seconds) = max_age {
        cookie.push_str(&format!("; Max-Age={seconds}"));
    }
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

/// The `Set-Cookie` value that clears the session cookie.
pub fn clear_cookie(secure: bool) -> String {
    let mut cookie = format!(
        "{COOKIE_NAME}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0; Expires=Thu, 01 Jan 1970 00:00:00 GMT"
    );
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

/// Hashes a password with argon2id (default parameters, random salt) into a PHC string.
pub fn hash_password(password: &str) -> Result<String, String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|e| format!("hashing failed: {e}"))
}

/// Verifies `password` against a PHC string.
pub fn verify_password(password: &str, hash: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

/// Checks user (constant time) and password. Returns the user's name on
/// success. All names are compared and exactly one password verification is
/// done (against the matching user's hash, or the first hash when the user is
/// unknown), so a wrong user and a wrong password take the same time and
/// look the same.
pub fn check_credentials(creds: &Credentials, user: &str, pass: &str) -> Option<String> {
    let mut matched: Option<&(String, String)> = None;
    for entry in &creds.users {
        let same: bool = entry.0.as_bytes().ct_eq(user.as_bytes()).into();
        if same && matched.is_none() {
            matched = Some(entry);
        }
    }
    let hash = matched
        .or(creds.users.first())
        .map(|(_, hash)| hash.as_str())?;
    let pass_ok = verify_password(pass, hash);
    matched.filter(|_| pass_ok).map(|(name, _)| name.clone())
}

/// A random 32-byte token, hex encoded.
pub fn new_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("no random numbers available: {e}"))?;
    Ok(hex::encode(bytes))
}

/// Extracts the session token from a `Cookie` header value.
pub fn token_from_cookie_header(header: &str) -> Option<&str> {
    header.split(';').find_map(|part| {
        let (name, value) = part.trim().split_once('=')?;
        (name == COOKIE_NAME && !value.is_empty()).then_some(value)
    })
}

#[derive(Default)]
pub struct Sessions {
    map: Mutex<HashMap<String, (Instant, String)>>,
}

impl Sessions {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<String, (Instant, String)>> {
        self.map.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A new session of `user`.
    pub fn create_with_lifetime(&self, user: &str, lifetime: Duration) -> Result<String, String> {
        let token = new_token()?;
        let now = Instant::now();
        let mut map = self.map();
        map.retain(|_, (expires, _)| *expires > now);
        map.insert(token.clone(), (now + lifetime, user.to_string()));
        Ok(token)
    }

    pub fn is_valid(&self, token: &str) -> bool {
        let mut map = self.map();
        match map.get(token) {
            Some((expires, _)) if *expires > Instant::now() => true,
            Some(_) => {
                map.remove(token);
                false
            }
            None => false,
        }
    }

    /// The user of a valid session.
    pub fn user_of(&self, token: &str) -> Option<String> {
        self.map()
            .get(token)
            .filter(|(expires, _)| *expires > Instant::now())
            .map(|(_, user)| user.clone())
    }

    pub fn remove(&self, token: &str) {
        self.map().remove(token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_and_verify() {
        let hash = hash_password("correct horse").unwrap();
        assert!(hash.starts_with("$argon2id$"), "{hash}");
        assert!(verify_password("correct horse", &hash));
        assert!(!verify_password("wrong", &hash));
        assert!(!verify_password("correct horse", "garbage"));
        assert_ne!(hash, hash_password("correct horse").unwrap(), "random salt");
    }

    #[test]
    fn credentials_need_both() {
        let creds = Credentials::single("bob", &hash_password("pw").unwrap());
        assert_eq!(
            check_credentials(&creds, "bob", "pw").as_deref(),
            Some("bob")
        );
        assert_eq!(check_credentials(&creds, "bob", "nope"), None);
        assert_eq!(check_credentials(&creds, "bo", "pw"), None);
        assert_eq!(check_credentials(&creds, "bobb", "pw"), None);
    }

    #[test]
    fn each_user_has_their_own_password() {
        let creds = Credentials {
            users: vec![
                ("bob".into(), hash_password("pw1").unwrap()),
                ("alice".into(), hash_password("pw2").unwrap()),
            ],
        };
        assert_eq!(
            check_credentials(&creds, "bob", "pw1").as_deref(),
            Some("bob")
        );
        assert_eq!(
            check_credentials(&creds, "alice", "pw2").as_deref(),
            Some("alice")
        );
        assert_eq!(check_credentials(&creds, "bob", "pw2"), None);
        assert_eq!(check_credentials(&creds, "alice", "pw1"), None);
        assert_eq!(check_credentials(&creds, "carol", "pw1"), None);
        assert_eq!(check_credentials(&creds, "", "pw1"), None);
        let none = Credentials { users: vec![] };
        assert_eq!(check_credentials(&none, "bob", "pw1"), None);
    }

    #[test]
    fn tokens_are_hex_64() {
        let a = new_token().unwrap();
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, new_token().unwrap());
    }

    #[test]
    fn cookie_parsing() {
        assert_eq!(
            token_from_cookie_header("a=b; deew_session=abc; c=d"),
            Some("abc")
        );
        assert_eq!(token_from_cookie_header("deew_session=abc"), Some("abc"));
        assert_eq!(token_from_cookie_header("xdeew_session=abc"), None);
        assert_eq!(token_from_cookie_header("deew_session="), None);
        assert_eq!(token_from_cookie_header(""), None);
    }

    #[test]
    fn sessions_expire_and_logout() {
        let s = Sessions::default();
        let t = s.create_with_lifetime("bob", SESSION_LIFETIME).unwrap();
        assert!(s.is_valid(&t));
        assert!(!s.is_valid("other"));
        assert_eq!(s.user_of(&t).as_deref(), Some("bob"));
        assert_eq!(s.user_of("other"), None);
        s.remove(&t);
        assert!(!s.is_valid(&t));
        let t = s.create_with_lifetime("bob", Duration::ZERO).unwrap();
        assert!(!s.is_valid(&t));
    }

    #[test]
    fn remember_choices() {
        let day = Duration::from_secs(86400);
        assert_eq!(remember_lifetime(Some("session")), (day, None));
        assert_eq!(remember_lifetime(Some("1d")), (day, Some(86400)));
        assert_eq!(remember_lifetime(Some("7d")), (day * 7, Some(604800)));
        assert_eq!(remember_lifetime(Some("30d")), (day * 30, Some(2592000)));
        assert_eq!(remember_lifetime(None), (day * 7, Some(604800)));
        assert_eq!(remember_lifetime(Some("forever")), (day * 7, Some(604800)));
    }

    #[test]
    fn cookie_strings() {
        assert_eq!(
            session_cookie("t", None, false),
            "deew_session=t; HttpOnly; SameSite=Strict; Path=/"
        );
        assert_eq!(
            session_cookie("t", Some(86400), true),
            "deew_session=t; HttpOnly; SameSite=Strict; Path=/; Max-Age=86400; Secure"
        );
        assert!(clear_cookie(false).contains("Max-Age=0"));
        assert!(!clear_cookie(false).contains("Secure"));
        assert!(clear_cookie(true).ends_with("; Secure"));
    }
}
