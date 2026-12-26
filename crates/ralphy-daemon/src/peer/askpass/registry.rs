//! The askpass registry: a nonce maps to the secret it may give, the rule that
//! says which prompts get it, and a deadline.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

/// Which prompts a nonce answers, and how often. Each variant is a kind of
/// secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rule {
    /// The account password (ADR-0067 P3): the first prompt that asks for a
    /// password gets it once; the same prompt again means the host refused it.
    Password { served: Option<String> },
    /// An exact list of prompts, each with the number of answers left.
    Listed(Vec<(String, u32)>),
}

impl Rule {
    pub fn password() -> Rule {
        Rule::Password { served: None }
    }

    /// `ssh-keygen` that makes the key `path` with a new passphrase. It asks
    /// one of the two first prompts: OpenSSH 9.5 the plain one, and OpenSSH 10.0
    /// the one with the path (measured 2026-12-25).
    pub fn new_key(path: &Path) -> Rule {
        Rule::once_each([
            "Enter passphrase (empty for no passphrase):".to_owned(),
            format!(
                "Enter passphrase for \"{}\" (empty for no passphrase):",
                path.display()
            ),
            "Enter same passphrase again:".to_owned(),
        ])
    }

    /// `ssh-keygen -p` on a key that has no passphrase. A key that has one makes
    /// it ask `Enter old passphrase:`, which gets no answer.
    pub fn first_passphrase() -> Rule {
        Rule::once_each([
            "Enter new passphrase (empty for no passphrase):".to_owned(),
            "Enter same passphrase again:".to_owned(),
        ])
    }

    /// `ssh-keygen -y` that opens the key `path`: OpenSSH 8.2, 8.9 and 9.5 ask the
    /// plain prompt, and OpenSSH 10.0 the one with the path (measured 2026-12-25).
    pub fn open_key(path: &Path) -> Rule {
        Rule::once_each([
            "Enter passphrase:".to_owned(),
            format!("Enter passphrase for \"{}\":", path.display()),
        ])
    }

    /// `ssh` that signs in with the key file `path`, the exact path in its argv.
    pub fn peer_key(path: &Path) -> Rule {
        Rule::once_each([format!("Enter passphrase for key '{}':", path.display())])
    }

    fn once_each(prompts: impl IntoIterator<Item = String>) -> Rule {
        Rule::Listed(prompts.into_iter().map(|prompt| (prompt, 1)).collect())
    }

    /// Whether to send the secret for `prompt`. A prompt that no rule answers
    /// and that is not a repeat of the answered one goes to `unhandled`.
    pub(super) fn decide(&mut self, prompt: &str, unhandled: &mut Option<String>) -> bool {
        match self {
            Rule::Password { served } => match served {
                None if is_password_prompt(prompt) => {
                    *served = Some(prompt.to_owned());
                    true
                }
                Some(first) if first == prompt => false,
                _ => {
                    unhandled.get_or_insert_with(|| prompt.to_owned());
                    false
                }
            },
            Rule::Listed(list) => {
                let open = list
                    .iter_mut()
                    .find(|(text, left)| text == prompt && *left > 0);
                if let Some((_, left)) = open {
                    *left -= 1;
                    return true;
                }
                unhandled.get_or_insert_with(|| prompt.to_owned());
                false
            }
        }
    }
}

/// Whether `prompt` asks for the account password, as opposed to a second
/// factor or a question.
fn is_password_prompt(prompt: &str) -> bool {
    prompt.to_ascii_lowercase().contains("password")
}

/// What the prompts of one nonce were.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asked {
    /// Whether a prompt got the secret.
    pub answered: bool,
    /// The first prompt that the rule did not answer.
    pub unhandled: Option<String>,
}

/// `secret` is `None` after the deadline; `asked` stays until the nonce is
/// forgotten, because an `ssh` can end long after its sign-in.
struct Entry {
    nonce: String,
    secret: Option<Zeroizing<String>>,
    rule: Rule,
    deadline: Instant,
    asked: Asked,
}

/// The secrets that askpass children may ask for, by nonce.
#[derive(Default)]
pub struct Registry {
    entries: Mutex<Vec<Entry>>,
}

impl std::fmt::Debug for Registry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Registry({} entries, <hidden>)", self.entries().len())
    }
}

fn drop_late_secrets(entries: &mut [Entry]) {
    let now = Instant::now();
    for entry in entries.iter_mut().filter(|e| e.deadline <= now) {
        entry.secret = None;
    }
}

/// Equal bytes, compared in a time that does not depend on where they differ.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

impl Registry {
    fn entries(&self) -> std::sync::MutexGuard<'_, Vec<Entry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Let `secret` be given for the prompts of `rule`, until `ttl` passes.
    /// Returns the nonce that names it, until [`Registry::forget`].
    pub fn register(&self, secret: &str, rule: Rule, ttl: Duration) -> String {
        let nonce = crate::auth::generate_token();
        let mut entries = self.entries();
        drop_late_secrets(&mut entries);
        entries.push(Entry {
            nonce: nonce.clone(),
            secret: Some(Zeroizing::new(secret.to_owned())),
            rule,
            deadline: Instant::now() + ttl,
            asked: Asked::default(),
        });
        nonce
    }

    /// The secret for `prompt`, when `nonce` is known, not past its deadline,
    /// and its rule still answers that prompt.
    pub fn answer(&self, nonce: &[u8], prompt: &str) -> Option<Zeroizing<String>> {
        let mut entries = self.entries();
        drop_late_secrets(&mut entries);
        let Entry {
            secret,
            rule,
            asked,
            ..
        } = entries
            .iter_mut()
            .find(|e| same(e.nonce.as_bytes(), nonce))?;
        let secret = secret.as_ref()?;
        if !rule.decide(prompt, &mut asked.unhandled) {
            return None;
        }
        asked.answered = true;
        Some(secret.clone())
    }

    /// What was asked with `nonce` so far.
    pub fn asked(&self, nonce: &str) -> Asked {
        self.entries()
            .iter()
            .find(|e| same(e.nonce.as_bytes(), nonce.as_bytes()))
            .map_or_default(|e| e.asked.clone())
    }

    /// Drop `nonce` and its secret.
    pub fn forget(&self, nonce: &str) {
        self.entries()
            .retain(|e| !same(e.nonce.as_bytes(), nonce.as_bytes()));
    }
}
