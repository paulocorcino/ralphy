//! Test helper child of `tests/command_line.rs`: a fake browser. It writes its
//! arguments, one per line, to `args.txt` in the folder its `--user-data-dir=`
//! names, then exits.

use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let profile = args
        .iter()
        .find_map(|arg| arg.strip_prefix("--user-data-dir="))
        .map(PathBuf::from)
        .ok_or_else(|| std::io::Error::other("no --user-data-dir= argument"))?;
    std::fs::create_dir_all(&profile)?;
    std::fs::write(profile.join("args.txt"), args.join("\n"))
}
