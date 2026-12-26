//! The Telegram lines of `doctor`: this daemon's and one for each peer.

use ralphy_daemon::telegram_state::{FleetTelegram, TelegramState};

use super::{Tool, ToolLine};

/// The Telegram lines: this daemon's, then one for each peer. They never
/// fail doctor: no bot at all is a choice. A bot that cannot send (no chat,
/// a broken file) is a warning with its fix, which is run on that machine.
pub(super) fn telegram_lines(fleet: &FleetTelegram) -> Vec<ToolLine> {
    let own = state_line("telegram", &fleet.state, fleet.main_name.as_deref());
    let peers = fleet.peers.iter().map(|p| {
        let name = format!(
            "telegram on {}",
            peer_label(&p.peer.name, &p.peer.environment)
        );
        state_line(&name, &p.state, p.main_name.as_deref())
    });
    let silent = fleet.unanswered.iter().map(|p| ToolLine {
        tool: Tool::Telegram,
        name: format!("telegram on {}", peer_label(&p.name, &p.environment)),
        ok: true,
        required: false,
        version: None,
        text: "the daemon did not answer".to_owned(),
        fix: None,
    });
    std::iter::once(own).chain(peers).chain(silent).collect()
}

/// A peer as a line names it: its name, or its environment when it has none.
fn peer_label<'a>(name: &'a str, environment: &'a str) -> &'a str {
    if name.is_empty() {
        environment
    } else {
        name
    }
}

fn state_line(name: &str, state: &TelegramState, main_name: Option<&str>) -> ToolLine {
    let fault = state.is_fault();
    ToolLine {
        tool: Tool::Telegram,
        name: name.to_owned(),
        ok: !fault,
        required: false,
        version: None,
        text: state.text_naming(main_name),
        fix: fault.then(|| "ralphy telegram setup".to_owned()),
    }
}
