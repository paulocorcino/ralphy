//! The daemon on this computer, asked with its token: one `POST /api/command` per verb.
//! The token makes the CLI a bearer caller, which reaches only the vault verbs of the CLI and
//! is located by its folder or the folder of `--in` (ADR-0092 D10, D12).

use std::path::Path;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use ralphy_daemon::auth;
use ralphy_wording::Failure;
use serde_json::{json, Value};

use super::at;

/// The daemon of the recorded store and port, the folder the CLI runs in, and the folder of
/// `--in`, whose vault the verbs use.
pub(super) struct Daemon {
    agent: ureq::Agent,
    url: String,
    token: String,
    cwd: String,
    in_folder: Option<String>,
}

impl Daemon {
    pub(super) fn on_this_computer(in_folder: Option<&Path>) -> Result<Daemon> {
        let store = auth::store_dir()?;
        let port = crate::daemon::daemon_port(&store);
        let cwd = std::env::current_dir().context("reading the current folder")?;
        let in_folder = in_folder.map(|folder| cwd.join(folder).to_string_lossy().into_owned());
        let agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(5)))
            .timeout_global(Some(Duration::from_secs(120)))
            .proxy(None)
            .http_status_as_error(false)
            .build()
            .into();
        Ok(Daemon {
            agent,
            url: format!("http://127.0.0.1:{port}/api/command"),
            token: token()?,
            cwd: cwd.to_string_lossy().into_owned(),
            in_folder,
        })
    }

    /// The reply of `verb` to `payload` sent from the current folder. A refusal of the daemon
    /// is the error, with its words.
    pub(super) fn ask(&self, verb: &str, mut payload: Value) -> Result<Value> {
        if let Some(fields) = payload.as_object_mut() {
            fields.insert("cwd".to_owned(), json!(self.cwd));
            if let Some(folder) = &self.in_folder {
                fields.insert("in".to_owned(), json!(folder));
            }
        }
        let body = json!({ "id": 1, "verb": verb, "payload": payload });
        let sent = self
            .agent
            .post(&self.url)
            .header("Authorization", &format!("Bearer {}", self.token))
            .send_json(&body);
        let mut resp = match sent {
            Ok(resp) => resp,
            Err(ureq::Error::Io(_) | ureq::Error::ConnectionFailed) => {
                bail!("the daemon on this computer does not answer: start it with `ralphy daemon`")
            }
            Err(e) => return Err(e).context("asking the daemon on this computer"),
        };
        let status = resp.status().as_u16();
        if status != 200 {
            bail!("the daemon on this computer answered {status}");
        }
        let reply: Value = resp
            .body_mut()
            .read_json()
            .context("reading the reply of the daemon")?;
        refusal(reply)
    }
}

/// `reply`, or its refusal as an error.
fn refusal(reply: Value) -> Result<Value> {
    if at(&reply, "status") != "error" {
        return Ok(reply);
    }
    match serde_json::from_value::<Failure>(at(&reply, "failure").clone()) {
        Ok(failure) => Err(failure.into()),
        Err(_not_a_failure) => bail!(
            "the daemon refused: {}",
            at(&reply, "message").as_str().unwrap_or("")
        ),
    }
}

/// The daemon's token. A store with no token gets one now, as the announce to a peer does: on
/// this computer's address the daemon takes any token, so the policy does not change.
// ADR-0032 §4, ADR-0052 §3.
fn token() -> Result<String> {
    // The daemon reads a request with no bearer as the operator's, so none is sent without one.
    if let Some(token) = crate::daemon::bearer::of_this_computer().token()? {
        return Ok(token);
    }
    let (token, _minted) = auth::ensure_token_at(&auth::token_path()?)?;
    Ok(token)
}
