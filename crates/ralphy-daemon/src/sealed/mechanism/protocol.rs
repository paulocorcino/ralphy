//! The words between Ralphy in WSL and the Ralphy binary for Windows (ADR-0109 D4 item 3), as
//! pure functions over bytes. A question is `RALPHY-SEAL 1 protect|open\n`, then the bytes. An
//! answer is `RALPHY-SEAL 1 ok\n`, then the bytes, or `RALPHY-SEAL 1 refused <reason>\n`. The two
//! binaries are updated at different times: a change of these words is a new version.

use zeroize::Zeroizing;

const NAME: &str = "RALPHY-SEAL ";
pub(super) const VERSION: u32 = 1;
/// The size that a question or an answer has at most.
pub(super) const CAP: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Verb {
    Protect,
    Open,
}

impl Verb {
    fn word(self) -> &'static str {
        match self {
            Verb::Protect => "protect",
            Verb::Open => "open",
        }
    }

    fn from_word(word: &str) -> Option<Verb> {
        [Verb::Protect, Verb::Open]
            .into_iter()
            .find(|verb| verb.word() == word)
    }
}

/// Why the binary does not do what it is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(super) enum Refusal {
    #[error("it does not know the version of the request")]
    Version,
    #[error("it does not understand the request")]
    Request,
    #[error("the protected bytes are damaged, or were not made for this use")]
    Damaged,
    #[error(
        "it was made by another Windows account or on another computer, or the Windows password \
         was reset"
    )]
    OtherAccount,
    #[error("the keys of the Windows account are not available in this session")]
    NoKeys,
    /// Another error of the system, or a system that is not Windows.
    #[error("the system refused, with no known reason")]
    System,
}

impl Refusal {
    const ALL: [Refusal; 6] = [
        Refusal::Version,
        Refusal::Request,
        Refusal::Damaged,
        Refusal::OtherAccount,
        Refusal::NoKeys,
        Refusal::System,
    ];

    fn word(self) -> &'static str {
        match self {
            Refusal::Version => "version",
            Refusal::Request => "request",
            Refusal::Damaged => "damaged",
            Refusal::OtherAccount => "other-account",
            Refusal::NoKeys => "no-keys",
            Refusal::System => "system",
        }
    }
}

/// The version, the words after it and the bytes after the first line of a message.
fn parts_of(message: &[u8]) -> Option<(u32, &str, &[u8])> {
    let rest = message.strip_prefix(NAME.as_bytes())?;
    let end = rest.iter().position(|byte| *byte == b'\n')?;
    let line = std::str::from_utf8(rest.get(..end)?).ok()?;
    let (version, words) = line.split_once(' ')?;
    Some((version.parse().ok()?, words, rest.get(end + 1..)?))
}

fn message(version: u32, words: &str, bytes: &[u8]) -> Zeroizing<Vec<u8>> {
    let line = format!("{NAME}{version} {words}\n");
    Zeroizing::new([line.as_bytes(), bytes].concat())
}

pub(super) fn question(verb: Verb, bytes: &[u8]) -> Zeroizing<Vec<u8>> {
    message(VERSION, verb.word(), bytes)
}

fn refusal(version: u32, why: Refusal) -> (Zeroizing<Vec<u8>>, bool) {
    let words = format!("refused {}", why.word());
    (message(version, &words, b""), false)
}

/// The answer to `question` of a binary whose version is `own`, and whether it did what it was
/// asked. It answers its own version and the one before, each in the version of the question.
pub(super) fn answer(
    own: u32,
    question: &[u8],
    seal: impl FnOnce(Verb, &[u8]) -> Result<Zeroizing<Vec<u8>>, Refusal>,
) -> (Zeroizing<Vec<u8>>, bool) {
    if question.len() > CAP {
        return refusal(own, Refusal::Request);
    }
    let Some((version, word, bytes)) = parts_of(question) else {
        return refusal(own, Refusal::Request);
    };
    if version != own && version.checked_add(1) != Some(own) {
        return refusal(own, Refusal::Version);
    }
    let done = Verb::from_word(word)
        .ok_or(Refusal::Request)
        .and_then(|verb| seal(verb, bytes));
    match done {
        Ok(bytes) => (message(version, "ok", &bytes), true),
        Err(why) => refusal(version, why),
    }
}

/// Why an answer gives no bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(super) enum NoBytes {
    #[error(transparent)]
    Refused(Refusal),
    #[error("{0}")]
    Unknown(&'static str),
}

/// The bytes that `answer` gives. An error quotes no word of the answer: it can hold anything.
pub(super) fn read_answer(answer: &[u8]) -> Result<Zeroizing<Vec<u8>>, NoBytes> {
    let unknown = |why| Err(NoBytes::Unknown(why));
    let Some((version, words, bytes)) = parts_of(answer) else {
        return unknown("it did not answer the request");
    };
    match words {
        _ if version < VERSION => unknown("it is older than this Ralphy"),
        _ if version > VERSION => unknown("it is newer than this Ralphy: update Ralphy in WSL"),
        "ok" if bytes.is_empty() => unknown("it returned no bytes"),
        "ok" => Ok(Zeroizing::new(bytes.to_vec())),
        _ => Err(reason_in(words)),
    }
}

fn reason_in(words: &str) -> NoBytes {
    let known = |why: &Refusal| words.strip_prefix("refused ") == Some(why.word());
    Refusal::ALL.into_iter().find(known).map_or(
        NoBytes::Unknown("it answered with words that this Ralphy does not know"),
        NoBytes::Refused,
    )
}

#[cfg(test)]
mod tests;
