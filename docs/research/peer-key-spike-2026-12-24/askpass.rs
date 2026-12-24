// Throwaway SSH_ASKPASS helper: logs each call and prints the passphrase from a file.
// Stands in for `ralphy` opening a sealed passphrase. Not product code.
use std::io::Write;

fn main() {
    let dir = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
    let prompt = std::env::args().nth(1).unwrap_or_default();
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("askpass.log"))
        .unwrap();
    writeln!(log, "askpass.exe called: {prompt}").unwrap();
    let pass = std::fs::read_to_string(dir.join("passphrase")).unwrap();
    println!("{}", pass.trim());
}
