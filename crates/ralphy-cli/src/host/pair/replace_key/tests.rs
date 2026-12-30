use std::cell::RefCell;
use std::rc::Rc;

use ralphy_daemon::peer::key::{current_public_line, ensure_peer_key};
use sha2::{Digest, Sha256};

mod keys_file;
mod proof;
mod record;

use super::super::tests::{as_the_host, linux_host, local, no_keygen, write_key, HOST_ID};
use super::*;
use crate::host::checks::tests::description;
use crate::host::ssh::tests::{out, FakeHost};
use crate::host::ssh::HostOutput;

const OPERATOR: &str = "ssh-ed25519 MINE me@laptop\n";
const OLD: &str = "ssh-ed25519 BODY ralphy-peer@anvil\n";
const NEW: &str = "ssh-ed25519 NEW1 ralphy-peer@anvil\n";
const FAILED_WRITE: &str = "a banner\nits whole new text is in /home/me/.ssh/good\n";

/// The hosts that the fake shells of one store reach. A host signs in only the keys
/// of its keys file, as `sshd` does.
struct Fleet {
    store: tempfile::TempDir,
    hosts: Rc<RefCell<Hosts>>,
}

#[derive(Default)]
struct Hosts {
    /// The keys file of each host, by its destination.
    keys: Vec<(String, String)>,
    /// The destinations that do not answer.
    offline: Vec<String>,
    /// The destination that takes the line of a new key, and does not accept the key.
    refuses_new: Option<String>,
    /// The key bodies in another file that `sshd` reads.
    other_file: Vec<String>,
    /// The lines that other people add, one after each time that a keys file is read.
    theirs: Vec<String>,
    /// How each write of a keys file fails: the exit code, and the text that it leaves.
    write_fails: Option<(i32, String)>,
    /// Each shell that was opened: its destination, and when it ends.
    limits: Vec<(String, Instant)>,
    /// How many points a run still passes before it stops there.
    left: Option<usize>,
    /// How many keys were made.
    made: usize,
}

impl Hosts {
    /// A stop of the process, before or after each thing that a run does.
    fn reached(&mut self) {
        if self.left == Some(0) {
            std::panic::resume_unwind(Box::new("stopped"));
        }
        self.left = self.left.map(|left| left - 1);
    }

    fn keys(&mut self, dest: &str) -> &mut String {
        let host = self.keys.iter_mut().find(|(name, _)| name == dest);
        &mut host.expect("a host of the fleet").1
    }

    /// Whether `sshd` at `dest` accepts the key `body`.
    fn accepts(&mut self, dest: &str, body: &str) -> bool {
        self.other_file.iter().any(|other| other == body)
            || self.keys(dest).contains(&format!(" {body} "))
    }
}

impl Fleet {
    /// A store whose peer key signs in to each of `names`.
    fn of(names: &[&str]) -> Fleet {
        let fleet = Fleet {
            store: tempfile::tempdir().unwrap(),
            hosts: Rc::default(),
        };
        ensure_peer_key(fleet.path(), |key| write_key(key, "BODY")).unwrap();
        for name in names {
            peer::write_descriptor(fleet.path(), &descriptor(name)).unwrap();
            fleet.has_keys(name, &format!("{OPERATOR}{OLD}"));
        }
        fleet
    }

    fn path(&self) -> &Path {
        self.store.path()
    }

    fn has_keys(&self, dest: &str, keys: &str) {
        let host = (dest.to_owned(), keys.to_owned());
        self.hosts.borrow_mut().keys.push(host);
    }

    fn keys(&self, dest: &str) -> String {
        self.hosts.borrow_mut().keys(dest).clone()
    }

    fn set_offline(&self, names: &[&str]) {
        self.hosts.borrow_mut().offline = names.iter().map(|&name| name.to_owned()).collect();
    }

    fn shell(&self, dest: &str) -> Shell {
        Shell {
            dest: dest.to_owned(),
            store: self.path().to_owned(),
            hosts: Rc::clone(&self.hosts),
            other: linux_host(super::super::tests::LINUX_PROBE, &description("linux")),
        }
    }

    /// A file that is there is only opened, as the real generator does.
    fn generate(&self, key: &NewKey<'_>) -> Result<()> {
        let mut hosts = self.hosts.borrow_mut();
        hosts.reached();
        if !key.path.exists() {
            hosts.made += 1;
            write_key(key, &format!("NEW{}", hosts.made))?;
        }
        hosts.reached();
        Ok(())
    }

    /// What one run prints.
    fn run(&self) -> String {
        self.try_run(Run::now(false)).unwrap()
    }

    fn try_run(&self, run: Run) -> Result<String> {
        let mut report = Report::text(Vec::new());
        let shell_for = |dest: &str, until| {
            self.hosts
                .borrow_mut()
                .limits
                .push((dest.to_owned(), until));
            Ok(self.shell(dest))
        };
        let generate = |key: &NewKey<'_>| self.generate(key);
        replace_key(self.path(), run, shell_for, generate, &mut report)?;
        Ok(String::from_utf8(report.into_inner())?)
    }

    /// What `ralphy host remove` prints.
    fn remove(&self, name: &str) -> Result<String> {
        let host = super::super::find_host(self.path(), name)?;
        let mut report = Report::text(Vec::new());
        let mut shell = self.shell(name);
        super::super::remove(
            &mut shell,
            self.path(),
            &host,
            super::super::Also::Nothing,
            &mut report,
        )?;
        Ok(String::from_utf8(report.into_inner())?)
    }

    /// `ralphy host add` of a host that refuses the operator's key.
    fn add(&self, dest: &str) -> PeerDescriptor {
        self.try_add(dest).unwrap()
    }

    fn try_add(&self, dest: &str) -> Result<PeerDescriptor> {
        super::super::add(
            &mut self.shell(dest),
            &local(self.path()),
            dest,
            None,
            None,
            no_keygen,
            |_| true,
            &as_the_host,
            &mut Report::text(Vec::new()),
        )
    }

    fn body_in_use(&self) -> String {
        let line = current_public_line(self.path()).unwrap().expect("a key");
        key_body(&line).unwrap().to_owned()
    }

    fn record(&self) -> Replacement {
        let record = Replacement::read(self.path()).unwrap();
        record.expect("a replacement that runs")
    }

    fn key_files(&self) -> usize {
        let names = std::fs::read_dir(self.path().join("ssh")).unwrap();
        names
            .filter(|item| {
                let name = item.as_ref().unwrap().file_name();
                name.to_str().unwrap().starts_with("peer_ed25519")
            })
            .count()
    }

    /// Every host has the new line only, and nothing of the old key is left here.
    fn assert_done(&self, names: &[&str], when: &str) {
        for name in names {
            assert_eq!(
                self.keys(name),
                format!("{OPERATOR}{NEW}"),
                "{when}: {name}"
            );
        }
        assert_eq!(self.body_in_use(), "NEW1", "{when}");
        assert_eq!(Replacement::read(self.path()).unwrap(), None, "{when}");
        assert_eq!(
            self.key_files(),
            3,
            "{when}: the key, its line, its passphrase"
        );
    }
}

fn descriptor(name: &str) -> PeerDescriptor {
    let mut d = description("linux");
    d.token = Some("host-tok".to_owned());
    d.name = Some(name.to_owned());
    d.daemon_id = Some(id_of(name));
    let mut host = peer::paired_descriptor(&d, name, 7402, None).unwrap();
    host.tunnel.as_mut().unwrap().uses_peer_key = true;
    host
}

/// `forge` is the host that [`description`] describes.
fn id_of(name: &str) -> String {
    let id = match name {
        "forge" => HOST_ID,
        "anvil" => "01ARZ3NDEKTSV4RRFFQ69G5FA0",
        _ => panic!("{name} has no id"),
    };
    id.to_owned()
}

/// The `ssh` to one host.
struct Shell {
    dest: String,
    store: PathBuf,
    hosts: Rc<RefCell<Hosts>>,
    /// What the host answers to the commands that are not about its keys file.
    other: FakeHost,
}

impl Shell {
    fn answer(&mut self, body: Option<&str>, command: &str, stdin: &[u8]) -> Result<HostOutput> {
        let mut hosts = self.hosts.borrow_mut();
        if hosts.offline.contains(&self.dest) {
            let why = format!(
                "ssh: connect to host {} port 22: Connection timed out",
                self.dest
            );
            return Ok(out(255, "", &why));
        }
        let refuses = hosts.refuses_new.as_ref() == Some(&self.dest) && body == Some("NEW1");
        if refuses || !body.is_some_and(|body| hosts.accepts(&self.dest, body)) {
            return Ok(out(255, "", "me@host: Permission denied (publickey)."));
        }
        let stdin = std::str::from_utf8(stdin)?;
        let reads = command.contains("cat .ssh/authorized_keys");
        let theirs = if reads { hosts.theirs.pop() } else { None };
        let write_fails = hosts.write_fails.clone();
        let keys = hosts.keys(&self.dest);
        if reads {
            let read = out(0, keys, "");
            keys.extend(theirs);
            return Ok(read);
        }
        if command.contains(r#"cat "$t" >> $k"#) {
            keys.push_str(stdin);
        } else if command.contains(r#"cat "$t" > $k"#) {
            let now = data_encoding::HEXLOWER.encode(&Sha256::digest(&*keys));
            if !command.contains(&now) {
                return Ok(out(3, "", ""));
            }
            if let Some((code, left)) = write_fails {
                *keys = left;
                return Ok(out(code, "", FAILED_WRITE));
            }
            stdin.clone_into(keys);
        } else {
            return self.other.run(None, command, stdin.as_bytes());
        }
        Ok(out(0, "", ""))
    }

    fn call(&mut self, body: Option<&str>, command: &str, stdin: &[u8]) -> Result<HostOutput> {
        self.hosts.borrow_mut().reached();
        let answer = self.answer(body, command, stdin);
        self.hosts.borrow_mut().reached();
        answer
    }
}

impl HostShell for Shell {
    /// Any file of the peer key means the key in use, as for the real `ssh`.
    fn run(&mut self, identity: Option<&Path>, command: &str, stdin: &[u8]) -> Result<HostOutput> {
        let line = match identity {
            Some(_) => current_public_line(&self.store)?,
            None => None,
        };
        self.call(line.as_deref().and_then(key_body), command, stdin)
    }

    fn run_with_key(&mut self, key: &PeerKey, command: &str) -> Result<HostOutput> {
        self.call(key_body(&key.public_line), command, b"")
    }

    fn accepts(&mut self, public_line: &str) -> Result<bool> {
        let body = key_body(public_line).context("a key body")?;
        let mut hosts = self.hosts.borrow_mut();
        Ok(hosts.accepts(&self.dest, body))
    }

    fn has_password(&self) -> bool {
        false
    }

    fn run_with_password(&mut self, _: &str, _: &[u8]) -> Result<HostOutput> {
        anyhow::bail!("no password was given")
    }

    fn set_options(&mut self, options: Vec<String>) {
        self.other.set_options(options);
    }

    fn knock(&mut self, _: &[String]) -> Result<HostOutput> {
        anyhow::bail!("a knock at a host with a name")
    }

    fn resolve(&mut self) -> Result<(String, u16)> {
        anyhow::bail!("an address was asked")
    }
}

#[test]
fn the_pointer_waits_for_every_host() {
    let fleet = Fleet::of(&["anvil", "forge"]);
    // The line is in its keys file, and a sign-in with the key does not work.
    fleet.hosts.borrow_mut().refuses_new = Some("forge".to_owned());
    let said = fleet.run();
    assert!(
        said.contains("forge does not have the new SSH key yet"),
        "{said}"
    );
    assert_eq!(fleet.body_in_use(), "BODY");
    let ready = |name: &str| fleet.record().hosts[&id_of(name)].proven.is_some();
    assert!(ready("anvil") && !ready("forge"));

    fleet.hosts.borrow_mut().refuses_new = None;
    let said = fleet.run();
    assert!(said.contains("is in use"), "{said}");
    fleet.assert_done(&["anvil", "forge"], "both accept the key");
}

/// The run is cut before and after each command on a host, and around the generator.
/// Each time, the key in use still signs in to every host.
#[test]
fn a_stopped_replacement_is_resumed() {
    let names = ["anvil", "forge"];
    let mut stops = 0;
    loop {
        let fleet = Fleet::of(&names);
        fleet.hosts.borrow_mut().left = Some(stops);
        let run = std::panic::AssertUnwindSafe(|| fleet.run());
        let stopped = std::panic::catch_unwind(run).is_err();
        fleet.hosts.borrow_mut().left = None;
        let when = format!("a stop at point {stops}");
        for name in names {
            let body = format!(" {} ", fleet.body_in_use());
            assert!(fleet.keys(name).contains(&body), "{when}: {name}");
        }
        // With nothing left to continue, a run starts another replacement.
        if stopped {
            fleet.run();
        }
        fleet.assert_done(&names, &when);
        if !stopped {
            break;
        }
        stops += 1;
    }
    // Two of the generator; per host, 4 commands add the line and 3 remove the old one.
    assert!(stops >= 2 + 2 * 2 * 7, "{stops}");
}

#[test]
fn an_offline_host_keeps_the_old_key() {
    let fleet = Fleet::of(&["anvil", "forge"]);
    fleet.set_offline(&["anvil"]);
    let said = fleet.run();
    assert!(
        said.contains("anvil does not have the new SSH key yet"),
        "{said}"
    );
    assert!(said.contains("stays in use"), "{said}");
    assert_eq!(fleet.body_in_use(), "BODY");
    assert_eq!(fleet.keys("forge"), format!("{OPERATOR}{OLD}{NEW}"));
    assert_eq!(fleet.key_files(), 6, "both keys");

    // The other one is offline now: it has the new line already.
    fleet.set_offline(&["forge"]);
    let said = fleet.run();
    assert_eq!(fleet.body_in_use(), "NEW1");
    assert!(!said.contains("does not have"), "{said}");
    assert!(
        said.contains("forge can still have the old key line"),
        "{said}"
    );
    fleet.set_offline(&[]);
    fleet.run();
    fleet.assert_done(&["anvil", "forge"], "both answered");
}

/// The operator limited the old key on this host.
#[test]
fn the_new_line_keeps_the_options() {
    let fleet = Fleet::of(&["anvil", "forge"]);
    let options = r#"from="10.0.0.0/8, 192.168.1.0/24",restrict,command="run \"a b\"" "#;
    *fleet.hosts.borrow_mut().keys("forge") = format!("{OPERATOR}{options}{OLD}");
    fleet.set_offline(&["anvil"]);
    fleet.run();
    assert_eq!(
        fleet.keys("forge"),
        format!("{OPERATOR}{options}{OLD}{options}{NEW}")
    );
    fleet.set_offline(&[]);
    fleet.run();
    assert_eq!(fleet.keys("forge"), format!("{OPERATOR}{options}{NEW}"));
    assert_eq!(fleet.keys("anvil"), format!("{OPERATOR}{NEW}"));
}

#[test]
fn a_host_added_meanwhile_gets_both_lines() {
    let fleet = Fleet::of(&["anvil"]);
    fleet.set_offline(&["anvil"]);
    fleet.run();
    fleet.has_keys("forge", &format!("{OPERATOR}{OLD}"));
    let added = fleet.add("forge");
    assert!(added.tunnel.unwrap().uses_peer_key);
    assert_eq!(fleet.keys("forge"), format!("{OPERATOR}{OLD}{NEW}"));
    let lines = fleet.record().hosts.remove(HOST_ID).expect("in the wait");
    assert!(
        lines.proven.is_some() && !lines.old_line_removed,
        "{lines:?}"
    );
}

#[test]
fn a_forgotten_host_stays_in_the_record() {
    let fleet = Fleet::of(&["anvil", "forge"]);
    fleet.set_offline(&["forge"]);
    fleet.run();
    let why = fleet.remove("forge").unwrap_err().to_string();
    assert!(
        why.contains("ssh-ed25519 BODY") && why.contains(NEW.trim()),
        "{why}"
    );
    let said = fleet.run();
    assert!(
        said.contains("forge was removed while it did not answer"),
        "{said}"
    );
    assert_eq!(fleet.body_in_use(), "NEW1", "it left the wait");
    let old = fleet.record().old_bodies;
    assert_eq!(old.len(), 1);
    assert_eq!(old[0].body, "BODY");
    let kept = &old[0].hosts;
    assert_eq!((kept[0].id.as_str(), kept.len()), (HOST_ID, 1));

    // It answers again, and the operator put the line of the key in use there.
    fleet.set_offline(&[]);
    fleet.hosts.borrow_mut().keys("forge").push_str(NEW);
    fleet.add("forge");
    fleet.assert_done(&["anvil", "forge"], "added again");
}

#[test]
fn a_removed_host_leaves_the_wait() {
    let fleet = Fleet::of(&["anvil", "forge"]);
    fleet.set_offline(&["forge"]);
    fleet.run();
    fleet.set_offline(&[]);
    // A run that stopped before the record can leave this line.
    fleet.hosts.borrow_mut().keys("forge").push_str(NEW);
    let said = fleet.remove("forge").unwrap();
    assert!(!said.contains("has no line"), "{said}");
    assert_eq!(fleet.keys("forge"), OPERATOR, "no line of this computer");
    let record = fleet.record();
    assert!(!record.knows(HOST_ID), "{record:?}");
    fleet.run();
    fleet.assert_done(&["anvil"], "one host left");
}
