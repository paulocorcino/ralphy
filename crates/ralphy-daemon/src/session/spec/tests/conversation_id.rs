use super::*;

/// The Claude arguments after the conversation id that every launch starts with.
pub(super) fn after_conversation(spec: &SessionSpec) -> &[OsString] {
    let id = spec
        .conversation
        .as_ref()
        .map(|c| c.id.as_str())
        .expect("a Claude launch has a conversation id");
    assert_eq!(
        spec.args[..2],
        [OsString::from("--session-id"), OsString::from(id)]
    );
    &spec.args[2..]
}

/// Each Claude and Grok launch gives the vendor a new conversation id, and the
/// spec carries the same id so the custody record can keep it (ADR-0083 D22).
#[test]
fn a_claude_or_grok_launch_gives_the_vendor_a_new_conversation_id() {
    let d = tempfile::tempdir().unwrap();
    let takes_id = [Agent::Claude, Agent::Grok];
    for agent in takes_id {
        let launch = || spec_for(agent, d.path(), d.path().into(), "o/r", (24, 80));
        let (first, second) = (launch(), launch());
        let id = first.conversation.as_ref().map_or("", |c| c.id.as_str());
        assert!(uuid::Uuid::parse_str(id).is_ok(), "not a UUID: {id}");
        let given = [OsString::from("--session-id"), OsString::from(id)];
        assert!(first.args.windows(2).any(|w| w == given), "{agent:?}");
        assert_ne!(first.conversation, second.conversation);
    }
    for agent in Agent::ALL.iter().filter(|a| !takes_id.contains(a)) {
        let other = spec_for(*agent, d.path(), d.path().into(), "o/r", (24, 80));
        assert_eq!(other.conversation, None, "{agent:?}");
        assert!(
            !other.args.contains(&OsString::from("--session-id")),
            "{agent:?}"
        );
    }
}

/// To continue, the launch names the kept conversation in place of a new one
/// and keeps every other flag; a launch with no conversation stays as it is.
#[test]
fn a_continued_launch_resumes_the_conversation_and_keeps_its_other_flags() {
    let d = tempfile::tempdir().unwrap();
    let repo = opted_in_repo(&d);
    let mut spec = spec_for(Agent::Claude, &repo, repo.clone(), "o/r", (24, 80));
    let others = after_conversation(&spec).to_vec();
    continue_conversation(&mut spec, "c1".to_owned());
    assert_eq!(
        spec.args[..2],
        [OsString::from("--resume"), OsString::from("c1")]
    );
    assert_eq!(spec.args[2..], others[..]);
    let continued = LaunchConversation {
        id: "c1".to_owned(),
        continued: true,
    };
    assert_eq!(spec.conversation, Some(continued.clone()));

    let mut grok = spec_for(Agent::Grok, &repo, repo.clone(), "o/r", (24, 80));
    continue_agent_conversation(Agent::Grok, &mut grok, "c1".to_owned());
    let want: Vec<OsString> = ["--no-leader", "--resume", "c1"]
        .map(OsString::from)
        .to_vec();
    assert_eq!((grok.args, grok.conversation), (want, Some(continued)));

    let mut codex = spec_for(Agent::Codex, &repo, repo.clone(), "o/r", (24, 80));
    let before = codex.args.clone();
    continue_conversation(&mut codex, "c1".to_owned());
    assert_eq!((codex.args, codex.conversation), (before, None));
}

/// agy, `OpenCode` and Copilot get no id at launch: a continued launch adds the flag
/// that resumes the kept conversation after the flags it had. Every other
/// agent but Claude keeps its spec as it is.
#[test]
fn a_continued_launch_of_an_agent_with_no_launch_id_adds_its_resume_flag() {
    let spec_with = |args: &[&str]| SessionSpec {
        args: args.iter().map(OsString::from).collect(),
        ..console_spec(PathBuf::from("."), 24, 80, None)
    };
    for (agent, flag) in [
        (Agent::Antigravity, "--conversation"),
        (Agent::OpenCode, "--session"),
        (Agent::Copilot, "--resume"),
    ] {
        let mut spec = spec_with(&["--own"]);
        continue_agent_conversation(agent, &mut spec, "c1".to_owned());
        let want: Vec<OsString> = ["--own", flag, "c1"].map(OsString::from).to_vec();
        assert_eq!(spec.args, want, "{agent:?}");
        let continued = LaunchConversation {
            id: "c1".to_owned(),
            continued: true,
        };
        assert_eq!(spec.conversation, Some(continued), "{agent:?}");
    }
    let mut codex = spec_with(&["--own"]);
    continue_agent_conversation(Agent::Codex, &mut codex, "c1".to_owned());
    let want: Vec<OsString> = ["resume", "c1", "--own"].map(OsString::from).to_vec();
    assert_eq!(codex.args, want, "the subcommand comes first");
    let mut kimi = spec_with(&["--own"]);
    continue_agent_conversation(Agent::Kimi, &mut kimi, "c1".to_owned());
    assert_eq!(kimi.args, [OsString::from("--own")]);
    assert_eq!(kimi.conversation, None);
}
