//! The line that a verb of the command socket writes in the audit log (ADR-0074
//! D12): which verb writes one, and what it names.

use crate::audit::{self, Actor, Event, EventKind};
use crate::device::DeviceId;
use crate::dispatch::{EffectClass, Verb};
use crate::protocol::Command;

/// The line a command-socket verb writes, or `None` for a verb that only
/// reads (D12). The line names the verb and its project, never the
/// arguments, and it is written when the verb is asked for, before its result.
/// `file.upload` writes its line after the last part instead ([`upload_event`]),
/// and an Engine verb when its container is known ([`engine_event`]).
pub(super) fn command_event(
    verb: Verb,
    cmd: &Command,
    device: Option<DeviceId>,
    actor: Actor,
    ip: Option<String>,
) -> Option<Event> {
    if verb == Verb::FileUpload {
        return None;
    }
    match verb.effect_class() {
        // A vault verb of the Native class changes state: it is recorded (ADR-0092 D10).
        EffectClass::Native if crate::vault::VaultVerb::of(verb).is_some() => {
            Some(verb_event(cmd, device, actor, ip))
        }
        EffectClass::Native | EffectClass::Observe | EffectClass::Query | EffectClass::Engine => {
            None
        }
        EffectClass::Spawn | EffectClass::Mutate | EffectClass::Write => {
            Some(verb_event(cmd, device, actor, ip))
        }
    }
}

fn verb_event(cmd: &Command, device: Option<DeviceId>, actor: Actor, ip: Option<String>) -> Event {
    let mut e = Event::new(EventKind::Command, device, actor);
    e.verb = Some(audit::clip(&cmd.verb));
    e.repo = cmd
        .payload
        .get("repo")
        .and_then(|v| v.as_str())
        .map(audit::clip)
        .filter(|r| !r.is_empty());
    e.ip = ip;
    e
}

/// The line of an Engine verb (ADR-0105 D10), with the engine and the container
/// it changes; a request that is refused before it has a `target` names none.
pub(super) fn engine_event(
    cmd: &Command,
    target: Option<(&str, &str)>,
    device: Option<DeviceId>,
    actor: Actor,
    ip: Option<String>,
) -> Event {
    let mut e = verb_event(cmd, device, actor, ip);
    if let Some((engine, container)) = target {
        e.engine = Some(audit::clip(engine));
        e.target = Some(audit::clip(container));
    }
    e
}

/// The line of a `file.upload` part, from its reply: only the last part
/// writes one, with the target, the size and the result (ADR-0036 amendment
/// 2026-10-19). Every other part, and a refusal other than a conflict, writes
/// none.
pub(super) fn upload_event(
    cmd: &Command,
    reply: &serde_json::Value,
    device: Option<DeviceId>,
    actor: Actor,
    ip: Option<String>,
) -> Option<Event> {
    let text =
        |v: &serde_json::Value, key: &str| v.get(key).and_then(|x| x.as_str()).map(str::to_owned);
    let (file, result) = match text(reply, "status").as_deref() {
        Some("ok") => (text(reply, "path")?, text(reply, "result")?),
        _ if text(reply, "reason").as_deref() == Some("conflict") => {
            (text(&cmd.payload, "path")?, "conflict".to_owned())
        }
        _ => return None,
    };
    let mut e = verb_event(cmd, device, actor, ip);
    e.file = Some(audit::clip(&file));
    e.size = cmd.payload.get("total").and_then(serde_json::Value::as_u64);
    e.result = Some(result);
    Some(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(verb: &str, payload: serde_json::Value) -> Command {
        Command {
            id: 1,
            verb: verb.to_owned(),
            payload,
        }
    }

    #[test]
    fn a_command_that_changes_state_is_a_line_and_a_read_is_not() {
        let switch = command(
            "branch.switch",
            serde_json::json!({"repo": "ralphy", "name": "secret-branch"}),
        );
        let verb = Verb::from_query(&switch.verb).expect("a known verb");
        let line = command_event(verb, &switch, None, Actor::Device, None)
            .expect("a verb that changes state writes a line");
        let json = serde_json::to_value(&line).unwrap();
        assert_eq!(json["event"], "command");
        assert_eq!(json["verb"], "branch.switch");
        assert_eq!(json["repo"], "ralphy");
        assert!(
            !json.to_string().contains("secret-branch"),
            "the arguments stay out: {json}"
        );

        let list = command("branch.list", serde_json::json!({"repo": "ralphy"}));
        let verb = Verb::from_query(&list.verb).expect("a known verb");
        assert!(command_event(verb, &list, None, Actor::Device, None).is_none());
    }

    #[test]
    fn only_the_last_part_of_an_upload_is_a_line() {
        let part = command(
            "file.upload",
            serde_json::json!({
                "repo": "ralphy", "path": "docs/r.pdf", "total": 7,
                "data": "c2VjcmV0"
            }),
        );
        assert!(
            command_event(Verb::FileUpload, &part, None, Actor::Device, None).is_none(),
            "no line when the part is asked for"
        );
        let middle = serde_json::json!({"status": "ok", "received": 3});
        assert!(upload_event(&part, &middle, None, Actor::Device, None).is_none());
        let offset = serde_json::json!({"status": "error", "reason": "offset", "expected": 3});
        assert!(upload_event(&part, &offset, None, Actor::Device, None).is_none());

        let last =
            serde_json::json!({"status": "ok", "path": "docs/r (1).pdf", "result": "created"});
        let json = serde_json::to_value(
            upload_event(&part, &last, None, Actor::Device, None)
                .expect("the last part writes a line"),
        )
        .unwrap();
        assert_eq!(json["verb"], "file.upload");
        assert_eq!(json["file"], "docs/r (1).pdf");
        assert_eq!(json["size"], 7);
        assert_eq!(json["result"], "created");
        assert!(
            !json.to_string().contains("c2VjcmV0"),
            "the bytes stay out: {json}"
        );

        let conflict = serde_json::json!({"status": "error", "reason": "conflict"});
        let json = serde_json::to_value(
            upload_event(&part, &conflict, None, Actor::Device, None)
                .expect("a conflict writes a line"),
        )
        .unwrap();
        assert_eq!(json["file"], "docs/r.pdf");
        assert_eq!(json["result"], "conflict");
    }
}
