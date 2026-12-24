use super::windows_buffer::parse;
use super::StartTime;

/// The recorded table: its process count and the entry of the test process
/// that recorded it, read with this machine's own tools on 2026-12-22.
const RECORDED_COUNT: usize = 519;
const RECORDED_PID: u32 = 60_020;
const RECORDED_PARENT: u32 = 23_288;
const RECORDED_NAME: &str = "ralphy_proc_util-33615d4021d1b053.exe";
const RECORDED_START: u64 = 134_424_681_292_733_451;

/// The recorded buffer: the address it was read at, then its bytes.
fn recorded() -> (Vec<u8>, u64) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/windows_process_table.bin");
    let file = std::fs::read(path).expect("the recorded table is in tests/fixtures");
    let (base, buf) = file.split_at(8);
    let base = u64::from_le_bytes(base.try_into().expect("eight bytes"));
    (buf.to_vec(), base)
}

#[test]
fn the_windows_table_parser_reads_a_recorded_buffer() {
    let (buf, base) = recorded();
    let table = parse(&buf, base);
    assert_eq!(table.len(), RECORDED_COUNT);
    let me = table
        .iter()
        .find(|entry| entry.pid == RECORDED_PID)
        .expect("the recording process is in its table");
    assert_eq!(me.parent, Some(RECORDED_PARENT));
    assert_eq!(me.name.as_deref(), Some(RECORDED_NAME));
    assert_eq!(me.start, Some(StartTime::from_stored(RECORDED_START)));
}

#[test]
fn a_truncated_windows_buffer_stops_at_the_last_whole_entry() {
    let (buf, base) = recorded();
    let next = |at: usize| {
        let bytes = buf.get(at..at + 4).expect("an entry header");
        at + usize::try_from(u32::from_le_bytes(bytes.try_into().expect("four bytes")))
            .expect("an offset")
    };
    let third = next(next(0));
    let cut = buf
        .get(..third + 100)
        .expect("the buffer holds a third entry");
    assert_eq!(parse(cut, base).len(), 2);
}

fn this_entry() -> super::ProcessEntry {
    let me = std::process::id();
    super::table()
        .expect("the table is read")
        .into_iter()
        .find(|entry| entry.pid == me)
        .expect("this process is in the table")
}

#[test]
fn the_pid_helper_the_facts_and_the_table_agree_on_a_start_time() {
    let me = std::process::id();
    let helper = super::start_time(me).expect("a start time");
    let facts = crate::container::process_facts(me).start;
    assert_eq!(facts, Some(helper));
    assert_eq!(this_entry().start, Some(helper));
}

#[cfg(windows)]
#[test]
fn the_stored_start_value_is_unchanged() {
    let me = std::process::id();
    let start = super::start_time(me).expect("a start time");
    let unix_ms = start.unix_ms().expect("a time after 1970");
    assert_eq!(start.stored() / 10_000 - 11_644_473_600_000, unix_ms);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("the clock is after 1970")
        .as_millis();
    let age = now - u128::from(unix_ms);
    assert!(age < 3_600_000, "this process started {age} ms ago");
    assert_eq!(
        crate::pid::process_created(me),
        super::start_time(me).map(StartTime::stored)
    );
}

#[test]
fn the_table_lists_this_process() {
    let table = super::table().expect("the table is read");
    let me = this_entry();
    let exe = std::env::current_exe().expect("current_exe");
    let own_name = exe.file_name().and_then(|name| name.to_str());
    if cfg!(windows) {
        assert_eq!(me.name.as_deref(), own_name);
    } else {
        // Linux keeps the first 15 bytes of the name, macOS the first 31.
        let name = me.name.as_deref().expect("a name");
        assert!(name.len() >= 15, "{name}");
        assert!(own_name.is_some_and(|own| own.starts_with(name)), "{name}");
    }
    let parent = me.parent.expect("a parent");
    assert_ne!(parent, me.pid);
    let parent_entry = table
        .iter()
        .find(|entry| entry.pid == parent)
        .expect("the runner that started this test is in the table");
    assert!(parent_entry.start <= me.start, "{parent_entry:?} {me:?}");
}

#[test]
fn a_socket_fd_link_gives_its_inode() {
    assert_eq!(super::socket_inode("socket:[4242]"), Some(4242));
    assert_eq!(super::socket_inode("pipe:[17]"), None);
    assert_eq!(super::socket_inode("/home/a/socket:[5]"), None);
}
