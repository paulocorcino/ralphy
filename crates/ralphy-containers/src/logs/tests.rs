use super::*;

const TIME: &str = "2026-12-20T10:00:00.5Z";

fn out(bytes: &[u8]) -> LogOutput {
    LogOutput::StdOut {
        message: bytes.to_vec().into(),
    }
}

fn terminal(text: &str) -> LogOutput {
    LogOutput::Console {
        message: text.to_owned().into(),
    }
}

fn texts(lines: &[LogLine]) -> Vec<&str> {
    lines.iter().map(|line| line.text.as_str()).collect()
}

#[test]
fn a_line_that_comes_in_parts_is_one_line() {
    let mut lines = Lines::new(true);
    assert_eq!(lines.add(out(format!("{TIME} one ").as_bytes())), []);
    // Docker writes the time before each part, and a terminal does not.
    let framed = lines.add(out(format!("{TIME} two\n").as_bytes()));
    assert_eq!(texts(&framed), ["one two"]);
    assert_eq!(framed[0].at.as_deref(), Some(TIME));

    assert_eq!(lines.add(terminal("2026-12-20T10:")), []);
    let raw = lines.add(terminal("00:00.5Z a\r\nno time\r\nlast"));
    assert_eq!(texts(&raw), ["a", "no time"]);
    assert_eq!(raw[0].at.as_deref(), Some(TIME));
    assert_eq!(raw[1].at, None);
    let rest = lines.rest().expect("the last line has no end");
    assert_eq!(texts(&rest), ["last"]);
    assert_eq!(lines.rest(), None);
}

#[test]
fn a_line_with_no_end_is_given_out_in_parts() {
    let mut lines = Lines::new(false);
    let mut long = vec![b'x'; LONGEST - 1];
    long.extend_from_slice(&"é".as_bytes()[..1]);
    let part = lines.add(out(&long));
    assert_eq!(part.len(), 1, "memory does not grow with the line");
    assert_eq!(part[0].text.len(), LONGEST - 1);
    let mut rest = "é".as_bytes()[1..].to_vec();
    rest.push(b'\n');
    assert_eq!(texts(&lines.add(out(&rest))), ["é"], "no character is cut");
}
