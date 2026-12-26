use super::*;

/// Stands for Windows: it changes each byte.
fn changed(bytes: &[u8]) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(bytes.iter().map(|byte| byte ^ 1).collect())
}

/// What a binary of version `own` says to `question`; it ends well only when it did the work.
fn said(own: u32, question: &[u8]) -> Vec<u8> {
    let (said, done) = answer(own, question, |_, bytes| Ok(changed(bytes)));
    let is_ok = said.windows(4).any(|part| part == b" ok\n");
    assert_eq!(done, is_ok);
    said.to_vec()
}

/// The bytes of version 1 are on both sides of an update: they never change.
#[test]
fn the_binary_answers_two_versions() {
    assert_eq!(VERSION, 1);
    assert_eq!(
        question(Verb::Protect, b"\x00\n").as_slice(),
        b"RALPHY-SEAL 1 protect\n\x00\n"
    );
    assert_eq!(
        question(Verb::Open, b"ab").as_slice(),
        b"RALPHY-SEAL 1 open\nab"
    );

    let asked = |version: u32| format!("RALPHY-SEAL {version} open\n\x01\n").into_bytes();
    let ok = |version: u32| format!("RALPHY-SEAL {version} ok\n\x00\x0b").into_bytes();
    for own in [1, 2, 3] {
        assert_eq!(said(own, &asked(own)), ok(own));
        assert_eq!(said(own, &asked(own - 1)), ok(own - 1), "the one before");
        let refused = format!("RALPHY-SEAL {own} refused version\n").into_bytes();
        for other in [own + 1, own + 2, u32::MAX] {
            assert_eq!(said(own, &asked(other)), refused);
        }
    }
    assert_eq!(said(3, &asked(1)), b"RALPHY-SEAL 3 refused version\n");
}

#[test]
fn a_question_that_is_not_one_is_refused() {
    let refused = b"RALPHY-SEAL 1 refused request\n";
    for other in [
        &b""[..],
        b"RALPHY-SEAL",
        b"RALPHY-SEAL 1 open",
        b"RALPHY-SEAL one open\nab",
        b"RALPHY-SEAL 1 delete\nab",
        b"RALPHY-SEAL 1 open \nab",
        b"RALPHY-SEAL 1 \xff\nab",
        b"RALPHY-STORE-KEY 1 open\nab",
    ] {
        assert_eq!(said(VERSION, other), refused, "{other:?}");
    }
    let mut long = question(Verb::Open, &[]);
    long.resize(CAP, 7);
    assert!(said(VERSION, &long).starts_with(b"RALPHY-SEAL 1 ok\n"));
    long.push(7);
    assert_eq!(said(VERSION, &long), refused);
}

#[test]
fn the_answer_is_the_bytes_or_a_reason() {
    let read = |answer: &[u8]| read_answer(answer).map(|bytes| bytes.to_vec());
    assert_eq!(read(b"RALPHY-SEAL 1 ok\na\nb"), Ok(b"a\nb".to_vec()));
    for why in Refusal::ALL {
        let (said, _) = answer(VERSION, &question(Verb::Open, b"ab"), |_, _| Err(why));
        assert_eq!(read(&said), Err(NoBytes::Refused(why)));
    }
    for (said, reason) in [
        (&b""[..], "did not answer"),
        (b"error: unrecognized subcommand\n", "did not answer"),
        (b"RALPHY-SEAL 1 ok", "did not answer"),
        (b"RALPHY-SEAL 0 ok\nab", "older than this Ralphy"),
        (b"RALPHY-SEAL 2 refused version\n", "update Ralphy in WSL"),
        (b"RALPHY-SEAL 1 ok\n", "no bytes"),
        (
            b"RALPHY-SEAL 1 refused s3cret\n",
            "words that this Ralphy does not know",
        ),
        (
            b"RALPHY-SEAL 1 s3cret\nab",
            "words that this Ralphy does not know",
        ),
    ] {
        let Err(NoBytes::Unknown(error)) = read(said) else {
            panic!("a reason, or bytes, in {said:?}");
        };
        assert!(error.contains(reason), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
    }
}
