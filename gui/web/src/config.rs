//! The `[gui_web.web_users]` table of the deew config (layout v2). Configs
//! without `config_version = 2` are read from the old `[deew_web]` table
//! (`user` + `pass`), read-only fallback for when the CLI could not update them.

use argon2::PasswordHash;
use std::path::Path;

/// The login users: (name, argon2 PHC hash), at least one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credentials {
    pub users: Vec<(String, String)>,
}

impl Credentials {
    /// Credentials of a single user (the hash is not validated).
    pub fn single(user: &str, hash: &str) -> Credentials {
        Credentials {
            users: vec![(user.to_string(), hash.to_string())],
        }
    }

    /// The user names, in file order.
    pub fn names(&self) -> Vec<&str> {
        self.users.iter().map(|(user, _)| user.as_str()).collect()
    }
}

const HASH_HINT: &str = "generate one with `deew-web --hash-password`";

/// Parses the config text. `Ok(None)` means no login is required.
pub fn parse_credentials(text: &str) -> Result<Option<Credentials>, String> {
    let table: toml::Table = text
        .parse()
        .map_err(|e| format!("the config is not valid TOML: {e}"))?;
    let v2 = table
        .get("config_version")
        .and_then(toml::Value::as_integer)
        .is_some_and(|v| v >= 2);
    if v2 {
        parse_web_users(&table)
    } else {
        parse_v1(&table)
    }
}

fn parse_web_users(table: &toml::Table) -> Result<Option<Credentials>, String> {
    let Some(section) = table.get("gui_web") else {
        return Ok(None);
    };
    let section = section
        .as_table()
        .ok_or("[gui_web] in the config must be a table")?;
    let Some(users) = section.get("web_users") else {
        return Ok(None);
    };
    let users = users
        .as_table()
        .ok_or("[gui_web.web_users] in the config must be a table")?;
    let mut list = Vec::new();
    for (name, value) in users {
        if name.is_empty() {
            return Err(format!(
                "[gui_web.web_users] has a user with an empty name; use name = '<hash>' ({HASH_HINT})"
            ));
        }
        let hash = value.as_str().ok_or_else(|| {
            format!("[gui_web.web_users] {name} in the config must be a string (the argon2 hash)")
        })?;
        validate_hash(hash)?;
        list.push((name.clone(), hash.to_string()));
    }
    Ok((!list.is_empty()).then_some(Credentials { users: list }))
}

/// The old `[deew_web]` user + pass.
fn parse_v1(table: &toml::Table) -> Result<Option<Credentials>, String> {
    let Some(section) = table.get("deew_web") else {
        return Ok(None);
    };
    let section = section
        .as_table()
        .ok_or("[deew_web] in the config must be a table")?;
    let get = |key: &str| -> Result<String, String> {
        match section.get(key) {
            None => Ok(String::new()),
            Some(toml::Value::String(s)) => Ok(s.clone()),
            Some(_) => Err(format!("[deew_web] {key} in the config must be a string")),
        }
    };
    let user = get("user")?;
    let pass = get("pass")?;
    match (user.is_empty(), pass.is_empty()) {
        (true, true) => Ok(None),
        (false, true) => Err(format!(
            "[deew_web] user is set but pass is empty; set both or neither ({HASH_HINT})"
        )),
        (true, false) => {
            Err("[deew_web] pass is set but user is empty; set both or neither".into())
        }
        (false, false) => {
            validate_hash(&pass)?;
            Ok(Some(Credentials::single(&user, &pass)))
        }
    }
}

/// Checks that `hash` is an argon2 PHC string.
pub fn validate_hash(hash: &str) -> Result<(), String> {
    let parsed = PasswordHash::new(hash).map_err(|_| {
        format!("[gui_web.web_users] a hash is not a valid argon2 hash (PHC string); {HASH_HINT}")
    })?;
    let algorithm = parsed.algorithm.as_str();
    if !matches!(algorithm, "argon2id" | "argon2i" | "argon2d") {
        return Err(format!(
            "[gui_web.web_users] a hash uses {algorithm}, only argon2 hashes are supported; {HASH_HINT}"
        ));
    }
    Ok(())
}

/// Reads the credentials from the config file. A missing file means no login.
pub fn load_credentials(path: Option<&Path>) -> Result<Option<Credentials>, String> {
    let Some(path) = path else {
        return Ok(None);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    parse_credentials(&text).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(pw: &str) -> String {
        crate::auth::hash_password(pw).unwrap()
    }

    #[test]
    fn no_table_or_empty_means_no_login() {
        assert_eq!(parse_credentials("").unwrap(), None);
        assert_eq!(parse_credentials("config_version = 2\n").unwrap(), None);
        assert_eq!(
            parse_credentials("config_version = 2\n[other]\nx = 1").unwrap(),
            None
        );
        assert_eq!(
            parse_credentials("config_version = 2\n[gui_web]\ntheme = 'dark'").unwrap(),
            None
        );
        assert_eq!(
            parse_credentials("config_version = 2\n[gui_web.web_users]\n").unwrap(),
            None
        );
    }

    #[test]
    fn several_users() {
        let (a, b) = (hash("pw"), hash("other"));
        let text = format!(
            "config_version = 2\n[gui_web]\ntheme = 'dark'\n[gui_web.web_users]\nbob = '{a}'\n'al ice' = '{b}'\n"
        );
        let creds = parse_credentials(&text).unwrap().unwrap();
        assert_eq!(creds.users.len(), 2);
        assert!(creds.users.contains(&("bob".to_string(), a)));
        assert!(creds.users.contains(&("al ice".to_string(), b)));
        assert_eq!(creds.names().len(), 2);
    }

    #[test]
    fn invalid_entries_are_errors() {
        let t = |body: &str| {
            parse_credentials(&format!("config_version = 2\n[gui_web.web_users]\n{body}"))
        };
        let err = t("a = 'plaintext'").unwrap_err();
        assert!(
            err.contains("--hash-password") && err.contains("[gui_web.web_users]"),
            "{err}"
        );
        let err = t("a = '$2b$12$abc'").unwrap_err();
        assert!(err.contains("--hash-password"), "{err}");
        assert!(t("a = 5").is_err());
        let err = t(&format!("'' = '{}'", hash("x"))).unwrap_err();
        assert!(err.contains("empty name"), "{err}");
        // one bad hash among good ones is still an error
        assert!(t(&format!("a = '{}'\nb = 'x'", hash("x"))).is_err());
    }

    #[test]
    fn wrong_types_and_bad_toml() {
        assert!(parse_credentials("config_version = 2\ngui_web = 5").is_err());
        assert!(parse_credentials("config_version = 2\n[gui_web]\nweb_users = 5").is_err());
        assert!(parse_credentials("[gui_web.web_users").is_err());
    }

    #[test]
    fn old_layout_is_read_as_one_user() {
        let h = hash("pw");
        let text = format!("[deew_web]\nuser = 'bob'\npass = '{h}'\n");
        assert_eq!(
            parse_credentials(&text).unwrap().unwrap(),
            Credentials::single("bob", &h)
        );
        assert_eq!(parse_credentials("[deew_web]").unwrap(), None);
        assert_eq!(
            parse_credentials("[deew_web]\nuser = ''\npass = ''").unwrap(),
            None
        );
        assert!(parse_credentials("[deew_web]\nuser = 'bob'").is_err());
        assert!(parse_credentials(&format!("[deew_web]\npass = '{h}'")).is_err());
        assert!(parse_credentials("[deew_web]\nuser='a'\npass='plaintext'").is_err());
        // a v2 config ignores a leftover [deew_web]
        assert_eq!(
            parse_credentials("config_version = 2\n[deew_web]\nuser = 'bob'").unwrap(),
            None
        );
    }

    #[test]
    fn missing_file_means_no_login() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            load_credentials(Some(&dir.path().join("config.toml"))).unwrap(),
            None
        );
        assert_eq!(load_credentials(None).unwrap(), None);
    }

    #[test]
    fn loads_from_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            format!(
                "config_version = 2\n[gui_web.web_users]\nu = '{}'\n",
                hash("x")
            ),
        )
        .unwrap();
        assert_eq!(
            load_credentials(Some(&path)).unwrap().unwrap().names(),
            ["u"]
        );
        std::fs::write(&path, "config_version = 2\n[gui_web.web_users]\nu = 'x'\n").unwrap();
        let err = load_credentials(Some(&path)).unwrap_err();
        assert!(err.contains("config.toml"), "{err}");
    }
}
