//! Whether the operator agrees that a host restarts its daemon, which closes the
//! consoles that are open there. Each flow asks before its first change on the host.

use std::io::{IsTerminal, Write};

use anyhow::{bail, Result};

use super::checks::RalphyOnHost;

/// The consoles open on a host, as far as this computer knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Consoles {
    None,
    Open(usize),
    /// A daemon can run there, and its Ralphy does not say how many it has.
    NotKnown,
}

impl Consoles {
    pub(crate) fn of(ralphy: &RalphyOnHost) -> Consoles {
        match ralphy {
            RalphyOnHost::Missing => Consoles::None,
            RalphyOnHost::Old { .. } => Consoles::NotKnown,
            RalphyOnHost::Described(d) if !d.running => Consoles::None,
            RalphyOnHost::Described(d) => match d.open_consoles {
                Some(0) => Consoles::None,
                Some(n) => Consoles::Open(n),
                None => Consoles::NotKnown,
            },
        }
    }

    /// What the restart ends on `host`; `None` when it ends nothing.
    pub(super) fn ended_on(self, host: &str) -> Option<String> {
        match self {
            Consoles::None => None,
            Consoles::Open(1) => Some(format!(
                "1 console is open on {host}. Ralphy restarts there, which closes it and stops \
                 the agent in it"
            )),
            Consoles::Open(n) => Some(format!(
                "{n} consoles are open on {host}. Ralphy restarts there, which closes them and \
                 stops the agents in them"
            )),
            Consoles::NotKnown => Some(format!(
                "Ralphy restarts on {host}, which closes the consoles open there and stops the \
                 agents in them. This computer could not count them"
            )),
        }
    }
}

/// Who can agree to the restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Consent {
    /// The operator agreed before the command started.
    Given,
    /// A person at this terminal.
    Terminal,
    Nobody,
}

impl Consent {
    /// `yes` is the flag of the command. The ADE reads the JSON mode and asks there.
    pub(crate) fn of(yes: bool, json: bool) -> Consent {
        match (yes, json) {
            (true, _) => Consent::Given,
            (false, false) if std::io::stdin().is_terminal() => Consent::Terminal,
            (false, _) => Consent::Nobody,
        }
    }
}

/// Nobody agreed to close the consoles, and nothing changed. The ADE shows the text and asks.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub(crate) struct ClosesConsoles(String);

/// Go on only when the operator agrees to `ends`, what the change of Ralphy on `host` ends or
/// disturbs. `None` needs no agreement. Whether somebody read it.
pub(crate) fn agree(
    (consent, json): (Consent, bool),
    host: &str,
    ends: Option<String>,
    ask: impl FnOnce(&str) -> Result<String>,
    out: &mut impl Write,
) -> Result<bool> {
    let Some(ends) = ends else {
        return Ok(consent != Consent::Given);
    };
    match consent {
        Consent::Given => Ok(false),
        Consent::Terminal => {
            writeln!(out, "{ends}.")?;
            if crate::daemon::confirm::agrees(&ask("Continue?")?) {
                return Ok(true);
            }
            bail!("stopped before any change to Ralphy on {host}")
        }
        Consent::Nobody if json => Err(ClosesConsoles(ends).into()),
        Consent::Nobody => {
            Err(ClosesConsoles(format!("{ends}. Run again with --yes to go on")).into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::checks::tests::description;

    fn decide(consent: Consent, consoles: Consoles, answer: &str) -> (Result<bool>, bool) {
        let mut asked = false;
        let result = agree(
            (consent, false),
            "lab",
            consoles.ended_on("lab"),
            |_| {
                asked = true;
                Ok(answer.to_owned())
            },
            &mut Vec::new(),
        );
        (result, asked)
    }

    #[test]
    fn a_restart_that_closes_a_console_needs_an_agreement() {
        for consoles in [Consoles::Open(2), Consoles::NotKnown] {
            let refused = decide(Consent::Nobody, consoles, "").0.unwrap_err();
            assert!(refused.is::<ClosesConsoles>(), "{refused:#}");
            assert!(refused.to_string().contains("--yes"), "{refused:#}");
            let (declined, asked) = decide(Consent::Terminal, consoles, "n\n");
            assert!(asked && declined.is_err(), "{consoles:?}");
            let (agreed, asked) = decide(Consent::Terminal, consoles, "y\n");
            assert!(
                asked && agreed.expect("agreed"),
                "somebody read {consoles:?}"
            );
            let (given, asked) = decide(Consent::Given, consoles, "");
            assert!(
                !asked && !given.expect("agreed"),
                "nobody read {consoles:?}"
            );
        }
        for consent in [Consent::Nobody, Consent::Terminal] {
            let (nothing_open, asked) = decide(consent, Consoles::None, "");
            assert!(!asked && nothing_open.is_ok(), "{consent:?}");
        }
    }

    #[test]
    fn a_count_that_the_host_does_not_give_is_not_known() {
        let with = |running, open_consoles| {
            let mut d = description("linux");
            d.running = running;
            d.open_consoles = open_consoles;
            Consoles::of(&RalphyOnHost::Described(d))
        };
        assert_eq!(with(true, None), Consoles::NotKnown);
        assert_eq!(with(true, Some(0)), Consoles::None);
        assert_eq!(with(true, Some(3)), Consoles::Open(3));
        assert_eq!(with(false, None), Consoles::None);
        let old = RalphyOnHost::Old { protocol: Some(6) };
        assert_eq!(Consoles::of(&old), Consoles::NotKnown);
    }
}
