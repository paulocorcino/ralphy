//! The conversation of a launch, for an agent that takes its id from Ralphy
//! (ADR-0083 D1, D22): Claude Code and Grok Build, with the same two flags.

use std::ffi::OsString;

use super::{LaunchConversation, SessionSpec};

/// The flag that gives a new conversation its id.
const NEW_CONVERSATION: &str = "--session-id";

/// Make the launch `spec` open a new conversation with an id of Ralphy's.
pub(super) fn open_conversation(spec: &mut SessionSpec) {
    let id = uuid::Uuid::new_v4().to_string();
    spec.args.push(OsString::from(NEW_CONVERSATION));
    spec.args.push(OsString::from(&id));
    spec.conversation = Some(LaunchConversation {
        id,
        continued: false,
    });
}

/// Make the launch `spec` continue the conversation `id` in place of the new
/// one it opens. A spec with no conversation stays as it is.
pub fn continue_conversation(spec: &mut SessionSpec, id: String) {
    let mut args = spec
        .args
        .iter_mut()
        .skip_while(|a| a.as_os_str() != NEW_CONVERSATION);
    let (Some(flag), Some(value)) = (args.next(), args.next()) else {
        return;
    };
    *flag = OsString::from("--resume");
    *value = OsString::from(&id);
    spec.conversation = Some(LaunchConversation {
        id,
        continued: true,
    });
}
