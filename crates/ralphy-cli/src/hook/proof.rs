//! `ralphy hook proof`: the answer that proves the hooks of a Grok Build session
//! run. The adapter starts a session with a code as its prompt and puts the code
//! and the answer in the variable of that one call; this hook blocks the prompt
//! with the answer. In every other call the variable is not set, and the prompt
//! goes on.
// ADR-0114 D8.

use std::io::Read;
use std::process::ExitCode;

use ralphy_proc_util::GUARD_PROOF_ENV;
use serde_json::Value;

pub(crate) fn run() -> ExitCode {
    let Ok(expected) = std::env::var(GUARD_PROOF_ENV) else {
        return ExitCode::SUCCESS;
    };
    let mut payload = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut payload) {
        eoutln!("could not read the hook input: {e}");
        return ExitCode::FAILURE;
    }
    match answer(&expected, &payload) {
        Some(answer) => {
            eoutln!("{answer}");
            ExitCode::from(2)
        }
        None => ExitCode::SUCCESS,
    }
}

/// The answer, when the prompt of `payload` holds the code of `expected`.
fn answer<'a>(expected: &'a str, payload: &str) -> Option<&'a str> {
    let (code, answer) = expected.split_once(' ')?;
    let payload: Value = serde_json::from_str(payload).ok()?;
    let prompt = payload.get("prompt")?.as_str()?;
    prompt.contains(code).then_some(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_prompt_with_the_code_gets_the_answer() {
        let prompt = |text: &str| serde_json::json!({ "prompt": text }).to_string();
        assert_eq!(answer("c0de an5wer", &prompt("c0de\n")), Some("an5wer"));
        assert_eq!(answer("c0de an5wer", &prompt("do the task")), None);
        assert_eq!(answer("c0de an5wer", "not JSON"), None);
        assert_eq!(answer("c0de", &prompt("c0de")), None, "no answer to give");
    }
}
