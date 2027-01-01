//! The adapter end to end against `grok_test_child`, a fake Grok Build, in temp
//! folders.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::fs;
use std::path::PathBuf;

use ralphy_agent_grok::{GrokAgent, GrokSettings};
use ralphy_core::{Agent, HooksUnproven, Issue, Outcome, Plan, PlanLimit, Workspace};

struct Setup {
    dir: tempfile::TempDir,
}

impl Setup {
    fn new(scenario: &str) -> Self {
        let dir = tempfile::tempdir().expect("a temp dir");
        for folder in ["home", "repo/.ralphy", "run"] {
            fs::create_dir_all(dir.path().join(folder)).expect("a folder");
        }
        fs::write(dir.path().join("home/scenario"), scenario).expect("the scenario");
        Self { dir }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn agent(&self) -> GrokAgent {
        let fake = PathBuf::from(env!("CARGO_BIN_EXE_grok_test_child"));
        GrokAgent::new(None, self.path("run")).with_install(fake, self.path("home"))
    }

    fn ws(&self) -> Workspace {
        Workspace::new(self.path("repo"))
    }

    /// The flag of the session and the first line, per prompt the fake got.
    fn prompts(&self) -> Vec<(String, String)> {
        let log = fs::read_to_string(self.path("home/prompts.log")).unwrap_or_default();
        log.lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(flag, text)| (flag.to_owned(), text.to_owned()))
            .collect()
    }
}

fn plan() -> Plan {
    Plan {
        path: PathBuf::from(".ralphy/plan.md"),
        open_steps: 1,
        recommended_model: None,
        usage: ralphy_core::Usage::default(),
        session_id: None,
    }
}

fn issue() -> Issue {
    serde_json::from_value(serde_json::json!({
        "number": 7, "title": "one", "body": "", "labels": [], "url": "",
    }))
    .expect("an issue")
}

#[test]
fn the_task_goes_to_the_session_that_proved_its_guard() {
    let setup = Setup::new("done");
    let done = setup
        .agent()
        .execute(&plan(), &setup.ws())
        .expect("execute");
    assert_eq!(done.outcome, Outcome::Done);
    assert_eq!(
        (done.usage.input, done.usage.output, done.usage.cache_read),
        (100, 7, 20)
    );
    assert_eq!(done.usage.model.as_deref(), Some("grok-4.7"));
    let prompts = setup.prompts();
    assert_eq!(prompts.len(), 2, "{prompts:?}");
    assert_eq!(prompts[0].0, "new");
    assert_eq!(prompts[1].0, "resume", "the same session gets the task");
    let config = fs::read_to_string(setup.path("home/config.toml")).expect("the config");
    assert!(config.contains(r#"disabled = ["postman"]"#), "{config}");
}

#[test]
fn a_hook_that_does_not_run_stops_the_run_before_its_task() {
    let setup = Setup::new("no_hook");
    let stop = setup
        .agent()
        .execute(&plan(), &setup.ws())
        .expect_err("a stop");
    assert!(
        stop.chain()
            .any(<dyn std::error::Error>::is::<HooksUnproven>),
        "{stop:#}"
    );
    assert_eq!(setup.prompts().len(), 1, "the task was never sent");
}

#[test]
fn the_waiver_sends_the_task_to_a_new_session() {
    let setup = Setup::new("no_hook");
    let settings = GrokSettings {
        run_without_guard_proof_i_understand_the_risk: true,
        ..GrokSettings::default()
    };
    let agent = setup.agent().with_settings(settings);
    let done = agent.execute(&plan(), &setup.ws()).expect("execute");
    assert_eq!(done.outcome, Outcome::Done);
    assert_eq!(setup.prompts()[1].0, "new");
}

#[test]
fn a_plan_that_is_used_up_starts_no_session_unless_paid_use_is_allowed() {
    let setup = Setup::new("used_up");
    let stopped = setup
        .agent()
        .execute(&plan(), &setup.ws())
        .expect("a limit");
    let Outcome::Limit(Some(reset)) = stopped.outcome else {
        panic!("a limit with its reset, not {:?}", stopped.outcome);
    };
    assert_eq!(reset.text, "2027-01-08T16:27:39Z");
    let planning = setup
        .agent()
        .plan(&issue(), &setup.ws())
        .expect_err("a limit");
    assert!(planning.is::<PlanLimit>(), "{planning:#}");
    assert!(setup.prompts().is_empty(), "nothing was sent");

    let settings = GrokSettings {
        allow_paid_usage: true,
        ..GrokSettings::default()
    };
    let agent = setup.agent().with_settings(settings);
    let done = agent.execute(&plan(), &setup.ws()).expect("execute");
    assert_eq!(done.outcome, Outcome::Done);
}

#[test]
fn a_limit_of_an_account_with_plan_left_has_no_reset() {
    let setup = Setup::new("limit");
    let stopped = setup
        .agent()
        .execute(&plan(), &setup.ws())
        .expect("a limit");
    assert_eq!(stopped.outcome, Outcome::Limit(None));
}

#[test]
fn a_signed_out_run_says_how_to_sign_in() {
    let setup = Setup::new("signed_out");
    let stop = setup
        .agent()
        .execute(&plan(), &setup.ws())
        .expect_err("a stop");
    assert!(format!("{stop:#}").contains("grok login"), "{stop:#}");
}

#[test]
fn plan_reads_the_plan_the_agent_wrote() {
    let setup = Setup::new("plan");
    let plan = setup.agent().plan(&issue(), &setup.ws()).expect("plan");
    assert_eq!(plan.open_steps, 1);
    assert_eq!(plan.usage.input, 100);
    assert!(plan.session_id.is_some());
}
