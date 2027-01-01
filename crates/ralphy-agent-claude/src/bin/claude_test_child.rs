//! A fake `claude -p /usage` for the quota read-out tests (`tests/quota.rs`).
//! It writes its pid to `pid`, its `PATH` to `path`, and its argv (as a JSON array) and cwd to
//! `calls.log` in its working directory, then prints the file `reply.json` of
//! that directory. With a file `silent` there it prints nothing and never ends.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::Duration;

fn main() {
    let path = std::env::var_os("PATH").expect("the read-out sets a PATH");
    fs::write("path", path.as_encoded_bytes()).expect("the test child can write its PATH");
    fs::write("pid", std::process::id().to_string()).expect("the test child can write its pid");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cwd = std::env::current_dir().expect("the test child has a working directory");
    let args_json = serde_json::to_string(&args).expect("an argv serializes");
    let log = format!("argv {args_json}\ncwd {}\n", cwd.display());
    fs::write("calls.log", log).expect("the test child can write its log");
    if Path::new("silent").exists() {
        loop {
            std::thread::sleep(Duration::from_secs(60));
        }
    }
    let reply = fs::read_to_string("reply.json").expect("the test writes reply.json");
    let mut out = std::io::stdout().lock();
    out.write_all(reply.as_bytes())
        .expect("the test child can write stdout");
    out.flush().expect("the test child can flush stdout");
}
