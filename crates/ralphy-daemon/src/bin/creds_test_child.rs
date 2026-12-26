//! Test helper child: it stands in for `systemd-creds` in the tests of the store key.
//!
//! The words that start with `--fake-` come first, and the rest is what `systemd-creds` is
//! asked: `encrypt|decrypt --user --name=<name> - -`.
//! - `--fake-record=<file>` adds the arguments to the file, and the name of each argument or
//!   variable that holds the input. No value of the environment goes there.
//! - `--fake-hang` sleeps and never reads its input.
//! - `--fake-fail=<text>` writes the text on stderr and ends with an error.
//! - `--fake-tpm=<mask>` makes a credential that needs a TPM, tied to the PCRs of the mask.
//!
//! A credential is the base64 of its header, the name and the bytes with each byte changed, so it
//! opens only with the same name.

use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use data_encoding::BASE64;

/// The keys of a credential, as systemd names them: the host, and the host with a TPM.
const HOST: u128 = 0x55b9_ed1d_3859_4d43_a831_9d2e_bb33_2ac6;
const HOST_AND_TPM: u128 = 0xef4a_c136_79a9_480e_a7db_6889_7f9f_165d;
const MASK: u8 = 0x5a;

fn main() -> Result<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let split = args
        .iter()
        .take_while(|arg| arg.starts_with("--fake-"))
        .count();
    let (modes, real) = args.split_at(split);
    let mode = |name: &str| modes.iter().find_map(|word| word.strip_prefix(name));
    let is_on = |name: &str| modes.iter().any(|word| word == name);
    let file = mode("--fake-record=").map(Path::new);
    if let Some(file) = file {
        record(file, real.iter().map(|arg| format!("arg: {arg}")))?;
    }
    if is_on("--fake-hang") {
        std::thread::sleep(Duration::from_secs(3600));
    }
    if let Some(text) = mode("--fake-fail=") {
        writeln!(std::io::stderr(), "{text}")?;
        return Ok(ExitCode::FAILURE);
    }
    match real {
        [verb, user, name, from, to] if user == "--user" && from == "-" && to == "-" => {
            let name = name.strip_prefix("--name=").context("a name")?;
            let mut input = Vec::new();
            std::io::stdin().read_to_end(&mut input)?;
            if let Some(file) = file {
                record(file, leaks_of(&input).into_iter())?;
            }
            let header = match mode("--fake-tpm=") {
                Some(mask) => tpm_header(mask.parse().context("a mask")?),
                None => HOST.to_be_bytes().to_vec(),
            };
            credential(verb, name, &header, &input)
        }
        _ => bail!("the fake does not know {real:?}"),
    }
}

fn record(file: &Path, lines: impl Iterator<Item = String>) -> Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(file)?;
    for line in lines {
        writeln!(file, "{line}")?;
    }
    Ok(())
}

/// Each argument and each variable that holds `input`.
fn leaks_of(input: &[u8]) -> Vec<String> {
    let args = std::env::args_os().map(|arg| ("an argument".into(), arg));
    args.chain(std::env::vars_os())
        .filter(|(_, value)| {
            let value = value.as_encoded_bytes();
            value.windows(input.len().max(1)).any(|part| part == input)
        })
        .map(|(name, _)| format!("leak: {}", name.to_string_lossy()))
        .collect()
}

/// The header that systemd writes for `pcr_mask`, with an IV of zeros.
fn tpm_header(pcr_mask: u64) -> Vec<u8> {
    let sizes = [32u32, 16, 12, 16].map(u32::to_le_bytes).concat();
    let keys = HOST_AND_TPM.to_be_bytes();
    [&keys[..], &sizes, &[0; 16], &pcr_mask.to_le_bytes()].concat()
}

fn credential(verb: &str, name: &str, header: &[u8], input: &[u8]) -> Result<ExitCode> {
    let output = match verb {
        "encrypt" => {
            let bytes = [header, name.as_bytes(), b"\0", &masked(input)].concat();
            BASE64.encode(&bytes).into_bytes()
        }
        "decrypt" => match open(input, name) {
            Ok(plain) => plain,
            Err(reason) => {
                writeln!(std::io::stderr(), "{reason}")?;
                return Ok(ExitCode::FAILURE);
            }
        },
        _ => bail!("the fake does not know the verb {verb}"),
    };
    std::io::stdout().write_all(&output)?;
    Ok(ExitCode::SUCCESS)
}

fn masked(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().map(|byte| byte ^ MASK).collect()
}

fn open(credential: &[u8], name: &str) -> Result<Vec<u8>, &'static str> {
    let bytes = BASE64.decode(credential).unwrap_or_default();
    let header = if bytes.starts_with(&HOST_AND_TPM.to_be_bytes()) {
        tpm_header(0).len()
    } else {
        HOST.to_be_bytes().len()
    };
    let rest = bytes.get(header..).ok_or("Bad credential format")?;
    let rest = rest
        .strip_prefix(name.as_bytes())
        .and_then(|rest| rest.strip_prefix(b"\0"))
        .ok_or("Name in credential doesn't match")?;
    Ok(masked(rest))
}
