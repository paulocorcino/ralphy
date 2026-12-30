//! What the host flows print. Text mode is for a person at a terminal. JSON
//! mode, for the workbench, prints one self-describing object per line as soon
//! as it is known, because the daemon relays the output in raw chunks.

use std::io::Write;

use anyhow::Result;
use ralphy_daemon::peer::{PeerDescriptor, HOST_KEEPS_TOKEN, TOKEN_UNCHANGED};
use serde_json::{json, Value};

use super::checks::{print_checks, CheckId, CheckStatus, HostCheck};
use super::consent::{agree, ClosesConsoles, Consent, Consoles};
use super::install::Offer;
use super::pair::{HostKeepsToken, TokenUnchanged};
use super::shell::{render, HostOs};
use super::ssh::SshError;
use super::update::{words, Decision};
use crate::update::checklist::Checklist;

pub(crate) struct Report<W: Write> {
    out: W,
    json: bool,
    consent: Consent,
}

impl<W: Write> Report<W> {
    pub(crate) fn text(out: W) -> Self {
        Report {
            out,
            json: false,
            consent: Consent::Nobody,
        }
    }

    pub(crate) fn json(out: W) -> Self {
        Report {
            out,
            json: true,
            consent: Consent::Nobody,
        }
    }

    pub(crate) fn with_consent(self, consent: Consent) -> Self {
        Report { consent, ..self }
    }

    /// Go on only when the operator agrees to what the restart of the daemon on `host` closes.
    pub(crate) fn agree_to_restart(&mut self, host: &str, consoles: Consoles) -> Result<()> {
        let ends = consoles.ended_on(host);
        let ends = ends.map(|ends| format!("Ralphy restarts on {host}. {ends}"));
        self.agree(host, ends).map(|_| ())
    }

    /// Go on only when the operator agrees to `ends`. `false`: they agreed before the command
    /// started, to whatever it finds.
    pub(crate) fn agree(&mut self, host: &str, ends: Option<String>) -> Result<bool> {
        agree(
            (self.consent, self.json),
            host,
            ends,
            |q| crate::init::ask_yes_no(q, false),
            &mut self.out,
        )
    }

    #[cfg(test)]
    pub(crate) fn into_inner(self) -> W {
        self.out
    }

    fn event(&mut self, value: &Value) -> Result<()> {
        writeln!(self.out, "{value}")?;
        self.out.flush()?;
        Ok(())
    }

    pub(crate) fn note(&mut self, text: &str) -> Result<()> {
        if self.json {
            return self.event(&json!({"event": "note", "text": text}));
        }
        writeln!(self.out, "{text}")?;
        Ok(())
    }

    /// Signed in. Text mode prints nothing: the checks header names the OS.
    pub(crate) fn connected(&mut self, os: HostOs) -> Result<()> {
        if self.json {
            return self.event(&json!({"event": "connected", "os": os.label()}));
        }
        Ok(())
    }

    /// The checks, then what `ralphy host install` would send when Ralphy on
    /// the host must be installed and can be.
    pub(crate) fn checks(
        &mut self,
        dest: &str,
        os: HostOs,
        checks: &[HostCheck],
        offer: Option<&Offer>,
    ) -> Result<()> {
        if !self.json {
            writeln!(self.out, "Checks for {dest} ({}):", os.label())?;
            print_checks(checks, &mut self.out)?;
            if let Some(o) = offer {
                writeln!(
                    self.out,
                    "`ralphy host install {dest}` sends Ralphy {} for {} from {} to {}.",
                    o.version,
                    o.target,
                    o.source.describe(),
                    o.folder
                )?;
            }
            return Ok(());
        }
        for c in checks {
            let command = match &c.status {
                CheckStatus::Copy(cmd) => Some(cmd.clone()),
                CheckStatus::Fix(op) => Some(render(Some(os), op)?),
                CheckStatus::Pass | CheckStatus::Warn | CheckStatus::Pending => None,
            };
            self.event(&json!({
                "event": "check",
                "id": c.id.key(),
                "label": c.id.label(),
                "status": c.status.key(),
                "text": c.text,
                "command": command,
            }))?;
        }
        if let Some(o) = offer {
            self.event(&json!({
                "event": "install",
                "version": o.version,
                "target": o.target,
                "source": o.source.key(),
                "folder": o.folder,
            }))?;
        }
        Ok(())
    }

    /// `check`'s fix ran; `rendered` is the host command.
    pub(crate) fn fixed(&mut self, check: &HostCheck, rendered: &str) -> Result<()> {
        if self.json {
            return self.event(&json!({"event": "fixed", "id": check.id.key()}));
        }
        writeln!(self.out, "Done: {rendered}")?;
        Ok(())
    }

    /// Lingering is off and the user may not turn it on without `sudo`.
    pub(crate) fn linger_needs_sudo(&mut self, user: &str) -> Result<()> {
        let command = format!("sudo loginctl enable-linger {user}");
        if self.json {
            return self.event(&json!({
                "event": "check",
                "id": CheckId::Linger.key(),
                "label": CheckId::Linger.label(),
                "status": CheckStatus::Copy(String::new()).key(),
                "text": "turning on lingering needs an administrator",
                "command": command,
            }));
        }
        writeln!(
            self.out,
            "Turning on lingering needs an administrator. On the host, run: {command}"
        )?;
        Ok(())
    }

    pub(crate) fn added(&mut self, d: &PeerDescriptor, dest: &str, port: u16) -> Result<()> {
        if self.json {
            return self.event(&json!({
                "event": "added",
                "name": d.name,
                "daemon_id": d.daemon_id,
                "port": port,
            }));
        }
        writeln!(
            self.out,
            "Added {} ({dest}). This computer reaches it through 127.0.0.1:{port}.",
            d.name
        )?;
        Ok(())
    }

    /// The question of an update, for the ADE, with the facts that the answer is about.
    pub(crate) fn decision(&mut self, decision: &Decision, facts: &Checklist) -> Result<()> {
        self.event(&json!({
            "event": "decision",
            "from": decision.from,
            "to": decision.to,
            "informs": decision.informs,
            "asks": decision.asks,
            "facts": facts,
        }))
    }

    /// From here on the host can have the new version, even when this command ends.
    pub(crate) fn changing(&mut self) -> Result<()> {
        if self.json {
            self.event(&json!({"event": "changing"}))?;
        }
        self.note("Installing the new version. This can take a few minutes.")
    }

    /// The host has `version`, and its update ended well. Text mode said it in a note.
    pub(crate) fn updated(&mut self, version: &str) -> Result<()> {
        if self.json {
            self.event(&json!({"event": "updated", "version": version}))?;
        }
        Ok(())
    }

    /// The last line of a failed flow, in JSON mode only: in text mode the
    /// error goes to stderr as for every command.
    pub(crate) fn failed(&mut self, e: &anyhow::Error) -> Result<()> {
        if !self.json {
            return Ok(());
        }
        let ssh = e.chain().find_map(|c| c.downcast_ref::<SshError>());
        let kind = match ssh {
            Some(ssh) => ssh.kind.key(),
            None if e.is::<HostKeepsToken>() => HOST_KEEPS_TOKEN,
            None if e.is::<ClosesConsoles>() => "closes_consoles",
            None if e.is::<TokenUnchanged>() => TOKEN_UNCHANGED,
            None => "other",
        };
        let key_line = ssh.and_then(|s| s.key_line.as_deref());
        let (message, detail) = words::parts(e);
        self.event(&json!({
            "event": "failed",
            "kind": kind,
            "message": message,
            "detail": detail,
            "key_line": key_line,
        }))
    }
}

#[cfg(test)]
mod tests;
