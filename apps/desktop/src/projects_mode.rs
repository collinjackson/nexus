//! Whether an organization's Gateway has projects on. The app asks `GET /v1/projects` once after a sign-in and after
//! an organization switch: a 200 means Gateway mode, a 404 means Local mode (the Gateway keeps projects off, or is
//! older). Any other answer keeps the mode saved for that organization, or Local mode when none is. The mode is saved
//! per Gateway, person and organization, so the next start draws it at once, before the probe answers.
//!
//! In Local mode the project cloud parts (Members, Setup, Secrets, the status chip, cloud by default) are drawn but
//! unavailable, with one quiet line. Repository cloud sessions work in both modes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The probe's path. A list read: the Gateway answers it with the organization's projects when projects are on.
pub const PROBE_PATH: &str = "/v1/projects";

/// How long the probe may wait. Past it, the saved mode stays.
pub const PROBE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(15);

/// Where projects come from for an organization.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Projects are this computer's folders; the project cloud parts are unavailable.
    #[default]
    Local,
    /// The Gateway has projects on.
    Gateway,
}

impl Mode {
    pub fn gateway(self) -> bool {
        self == Mode::Gateway
    }
}

/// The mode a probe's answer decides: `None` keeps the saved one (a 5xx, a refusal, a timeout, no network).
pub fn from_probe(answer: &nexus_client::Result<Value>) -> Option<Mode> {
    match answer {
        Ok(_) => Some(Mode::Gateway),
        Err(nexus_client::Error::Core(error)) if error.status == 404 => Some(Mode::Local),
        Err(_) => None,
    }
}

/// The saved mode's key: the Gateway, the person (else the API key's user) and the organization. None while the
/// account names nobody.
pub fn scope(gateway: &str, account: &crate::gateway::Account) -> Option<String> {
    let person = account.person_id.as_deref().or(account.user_id.as_deref())?;
    Some(format!("{}|{person}|{}", gateway.trim_end_matches('/'), account.org))
}

/// The one quiet line in Local mode. `org` is the organization's display name.
pub fn unavailable_line(org: &str) -> String {
    format!("Cloud projects aren't on for {org} yet.")
}

fn file() -> Option<PathBuf> {
    crate::paths::own_data_dir().map(|dir| dir.join("projects-mode.json"))
}

/// The mode saved for `scope`, if any. A missing or unreadable file is none.
pub fn load(scope: &str) -> Option<Mode> {
    load_at(&file()?, scope)
}

pub(crate) fn load_at(file: &Path, scope: &str) -> Option<Mode> {
    read_all(file).ok()?.get(scope).copied()
}

/// Save `mode` for `scope`. A failure keeps the mode for this launch only.
pub fn save(scope: &str, mode: Mode) -> Result<(), String> {
    save_at(&file().ok_or("No data folder")?, scope, mode)
}

/// Serializes the read-modify-write of the file: two windows probing at once each keep their organization's mode.
static FILE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn save_at(file: &Path, scope: &str, mode: Mode) -> Result<(), String> {
    let _lock = FILE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // A file that doesn't parse is replaced: it holds only these modes, and each comes back with the next probe.
    let mut all = read_all(file).unwrap_or_default();
    if all.get(scope) == Some(&mode) {
        return Ok(());
    }
    all.insert(scope.to_string(), mode);
    let bytes = serde_json::to_vec_pretty(&all).map_err(|error| error.to_string())?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    }
    nexus_desktop_core::atomic_file::write_atomic(file, &bytes).map_err(|error| error.to_string())
}

fn accounts_file() -> Option<PathBuf> {
    crate::paths::own_data_dir().map(|dir| dir.join("projects-accounts.json"))
}

/// The account a sign-in was last read in, by the Gateway and the sign-in's marker (a hash of its token, never the
/// token): an offline start, whose account read fails, still draws that account's mode and saved list.
pub fn remembered(gateway: &str, marker: &str) -> Option<String> {
    remembered_at(&accounts_file()?, gateway, marker)
}

pub fn remember(gateway: &str, marker: &str, scope: &str) -> Result<(), String> {
    remember_at(&accounts_file().ok_or("No data folder")?, gateway, marker, scope)
}

fn account_key(gateway: &str, marker: &str) -> String {
    format!("{}|{marker}", gateway.trim_end_matches('/'))
}

pub(crate) fn remembered_at(file: &Path, gateway: &str, marker: &str) -> Option<String> {
    read_map::<String>(file).ok()?.remove(&account_key(gateway, marker))
}

pub(crate) fn remember_at(file: &Path, gateway: &str, marker: &str, scope: &str) -> Result<(), String> {
    let _lock = FILE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut all: BTreeMap<String, String> = read_map(file).unwrap_or_default();
    let key = account_key(gateway, marker);
    if all.get(&key).map(String::as_str) == Some(scope) {
        return Ok(());
    }
    all.insert(key, scope.to_string());
    let bytes = serde_json::to_vec_pretty(&all).map_err(|error| error.to_string())?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    }
    nexus_desktop_core::atomic_file::write_atomic(file, &bytes).map_err(|error| error.to_string())
}

fn read_map<T: serde::de::DeserializeOwned>(file: &Path) -> Result<BTreeMap<String, T>, String> {
    match std::fs::read(file) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| error.to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(error) => Err(error.to_string()),
    }
}

fn read_all(file: &Path) -> Result<BTreeMap<String, Mode>, String> {
    match std::fs::read(file) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| error.to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn core(status: u16) -> nexus_client::Result<Value> {
        Err(nexus_client::error::failed_answer(status, r#"{"error":{"code":"x","message":"x"}}"#).into())
    }

    #[test]
    fn a_200_is_gateway_a_404_is_local_and_anything_else_keeps_the_saved_mode() {
        assert_eq!(from_probe(&Ok(json!({"projects": []}))), Some(Mode::Gateway));
        assert_eq!(from_probe(&core(404)), Some(Mode::Local));
        for status in [401, 403, 500, 502, 503] {
            assert_eq!(from_probe(&core(status)), None, "{status}");
        }
        let timeout = Err(nexus_client::Error::Transport(nexus_client::Transport::Timeout));
        assert_eq!(from_probe(&timeout), None);
        let offline = Err(nexus_client::Error::Transport(nexus_client::Transport::Unreachable(
            "refused".into(),
        )));
        assert_eq!(from_probe(&offline), None);
    }

    #[test]
    fn the_scope_names_the_gateway_the_person_and_the_organization() {
        let account = |person: Option<&str>, user: Option<&str>, org: &str| {
            let mut account = crate::gateway::Account::from_json(&json!({
                "tenant": {"id": org, "slug": org, "kind": "organization"},
                "user": {"id": "u", "email": "a@example.test"}
            }))
            .unwrap();
            account.person_id = person.map(String::from);
            account.user_id = user.map(String::from);
            account
        };
        assert_eq!(
            scope("https://g.test/", &account(Some("p1"), Some("u1"), "acme")).as_deref(),
            Some("https://g.test|p1|acme")
        );
        assert_eq!(
            scope("https://g.test", &account(None, Some("u1"), "acme")).as_deref(),
            Some("https://g.test|u1|acme")
        );
        assert_eq!(scope("https://g.test", &account(None, None, "acme")), None);
    }

    #[test]
    fn modes_save_per_scope_and_a_broken_file_reads_as_none() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("projects-mode.json");
        assert_eq!(load_at(&file, "a"), None);
        save_at(&file, "a", Mode::Gateway).unwrap();
        save_at(&file, "b", Mode::Local).unwrap();
        assert_eq!(load_at(&file, "a"), Some(Mode::Gateway));
        assert_eq!(load_at(&file, "b"), Some(Mode::Local));
        std::fs::write(&file, b"{\"a\": ").unwrap();
        assert_eq!(load_at(&file, "a"), None);
        save_at(&file, "a", Mode::Local).unwrap();
        assert_eq!(load_at(&file, "a"), Some(Mode::Local));
    }

    #[test]
    fn a_sign_in_remembers_its_account_per_gateway() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("projects-accounts.json");
        assert_eq!(remembered_at(&file, "https://g.test", "m1"), None);
        remember_at(&file, "https://g.test/", "m1", "https://g.test|p1|acme").unwrap();
        remember_at(&file, "https://other.test", "m1", "https://other.test|p1|x").unwrap();
        assert_eq!(
            remembered_at(&file, "https://g.test", "m1").as_deref(),
            Some("https://g.test|p1|acme")
        );
        assert_eq!(remembered_at(&file, "https://g.test", "m2"), None);
    }

    #[test]
    fn the_line_names_the_organization() {
        assert_eq!(unavailable_line("Acme"), "Cloud projects aren't on for Acme yet.");
    }
}
