//! Whether an organization's Gateway has projects on. The app asks `GET /v1/projects` once after a sign-in and after
//! an organization switch: a 200 means Gateway mode, a 404 means Local mode (the Gateway keeps projects off, or is
//! older). Any other answer keeps the mode saved for that organization, or Local mode when none is. The mode is saved
//! per Gateway, person and organization, so the next start draws it at once, before the probe answers.
//!
//! [`ProjectsMode`] is one window's model of it. The window reads it and redraws when it changes. In Local mode the
//! project cloud parts (Members, Setup, Secrets, the status chip, cloud by default) are drawn but unavailable, with one
//! quiet line (`workspace/projects_mode.rs`). Repository cloud sessions work in both modes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gpui_kit::{Context, Task};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::backend::DetailedRequest;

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

/// One window's mode: for which account it is, and the probe running for it.
#[derive(Default)]
pub struct ProjectsMode {
    scope: Option<String>,
    mode: Mode,
    probe: Option<Task<()>>,
}

impl ProjectsMode {
    pub fn mode(&self) -> Mode {
        self.mode
    }

    #[cfg(test)]
    pub fn probing(&self) -> bool {
        self.probe.is_some()
    }

    /// Signed out or on another Gateway: the next account read probes again.
    pub fn forget(&mut self) {
        self.scope = None;
        self.probe = None;
    }

    /// The account was read, for `scope` ([`scope`]). Another account or organization draws its saved mode at once,
    /// then probes once with the call `probe` makes. No call (no account Gateway) probes nothing.
    pub fn account_read(
        &mut self,
        scope: Option<String>,
        probe: impl FnOnce() -> Option<DetailedRequest>,
        cx: &mut Context<Self>,
    ) {
        if scope.is_some() && scope == self.scope {
            return;
        }
        self.scope = scope.clone();
        self.mode = scope.as_deref().and_then(load).unwrap_or_default();
        self.probe = None;
        cx.notify();
        let Some(scope) = scope else {
            return;
        };
        let Some(request) = probe() else {
            return;
        };
        let deadline = cx.background_executor().timer(PROBE_DEADLINE);
        self.probe = Some(cx.spawn(async move |this, cx| {
            let mode = match futures::future::select(request, Box::pin(deadline)).await {
                futures::future::Either::Left((answer, _)) => from_probe(&answer),
                futures::future::Either::Right(_) => None,
            };
            let _ = this.update(cx, |this, cx| this.probed(&scope, mode, cx));
        }));
    }

    /// The probe answered for `scope`. An answer for an account or organization left meanwhile is dropped.
    fn probed(&mut self, scope: &str, mode: Option<Mode>, cx: &mut Context<Self>) {
        if self.scope.as_deref() != Some(scope) {
            return;
        }
        self.probe = None;
        let Some(mode) = mode else {
            return;
        };
        if let Err(error) = save(scope, mode) {
            eprintln!("nexus-desktop-gpui: projects mode: {error}");
        }
        if self.mode != mode {
            self.mode = mode;
            cx.notify();
        }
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
    fn the_line_names_the_organization() {
        assert_eq!(unavailable_line("Acme"), "Cloud projects aren't on for Acme yet.");
    }
}
